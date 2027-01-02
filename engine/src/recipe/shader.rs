//! Shader code that gives each pixel its color.
//!
//! The code becomes a list of steps on single numbers, with functions written out and loops
//! unrolled, which is then run for many pixels at once.

use super::{color, to_bytes};
use crate::api::value::show_color;
use parse::{Expr, Function, Kind, Program, Step, Type, What};
use rustc_hash::FxHashMap;
use serde_json::{Map, Value as Json, json};
use std::sync::Arc;

use super::parse;

const LARGEST: usize = 32 << 10;
/// Steps after unrolling, and statements looked at on the way there.
const MOST_OPS: usize = 60_000;
const MOST_WORK: usize = 2_000_000;
const DEEPEST_CALL: usize = 24;
/// Pixels worked out together.
const LANES: usize = 64;

pub struct Shader {
    pub code: String,
    /// What the uniforms of the code are set to.
    pub values: Map<String, Json>,
    program: Arc<Program>,
}

impl Clone for Shader {
    fn clone(&self) -> Self {
        Self { code: self.code.clone(), values: self.values.clone(), program: self.program.clone() }
    }
}

impl PartialEq for Shader {
    fn eq(&self, other: &Self) -> bool {
        self.code == other.code && self.values == other.values
    }
}

impl std::fmt::Debug for Shader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shader").field("code", &self.code).field("values", &self.values).finish_non_exhaustive()
    }
}

type Read<T> = Result<T, String>;

/// Uniforms that are the size of the layer.
fn is_size(name: &str) -> bool {
    matches!(name, "size" | "resolution" | "iResolution" | "u_resolution")
}

impl Shader {
    pub fn from_json(value: &Json) -> Read<Self> {
        let code = value.get("code").and_then(Json::as_str).ok_or("a shader needs its code as text")?.to_owned();
        if code.len() > LARGEST {
            return Err(format!("the code of a shader can have at most {} KB", LARGEST >> 10));
        }
        let program = Arc::new(parse::program(&code)?);
        let mut values = Map::new();
        if let Some(given) = value.get("values").filter(|v| !v.is_null()) {
            for (name, value) in given.as_object().ok_or("the values of a shader are an object")? {
                // One left over from code that had more is of no use.
                if program.uniforms.iter().any(|u| u.1 == *name) {
                    values.insert(name.clone(), value.clone());
                }
            }
        }
        let shader = Self { code, values, program };
        shader.compile([100.0; 2])?;
        Ok(shader)
    }

    pub fn to_json(&self) -> Json {
        json!({"code": self.code, "values": self.values})
    }

    /// What can be set, with its type and what it is now.
    pub fn uniforms(&self) -> Vec<Json> {
        let list = self.program.uniforms.iter().filter(|u| !is_size(&u.1));
        list.map(|(ty, name, first)| {
            let mut value = self.values.get(name).cloned();
            if value.is_none() {
                value = first.as_ref().and_then(|e| Compiler::new(&self.program, [1.0; 2]).constant(e, *ty)).map(|v| shown(*ty, name, &v));
            }
            let type_name = match (ty.kind, ty.parts) {
                (Kind::Bool, _) => "BOOLEAN",
                (Kind::Int, 1) => "INTEGER",
                (_, 1) => "NUMBER",
                (Kind::Float, 3 | 4) if is_color(name, value.as_ref()) => "COLOR",
                _ => "NUMBERS",
            };
            json!({"name": name, "type": type_name, "count": ty.parts, "value": value.unwrap_or_else(|| shown(*ty, name, &vec![0.0; ty.parts]))})
        })
        .collect()
    }

    pub fn draw(&self, size: [f64; 2], width: usize, height: usize) -> Vec<u8> {
        let mut out = vec![0; width * height * 4];
        let Ok(code) = self.compile(size) else { return out };
        let mut regs = vec![[0.0; LANES]; code.count];
        let step = [size[0] / width.max(1) as f64, size[1] / height.max(1) as f64];
        for (y, row) in out.chunks_exact_mut(width.max(1) * 4).enumerate() {
            for (part, pixels) in row.chunks_mut(LANES * 4).enumerate() {
                let x = |lane: usize| (((part * LANES + lane) as f64 + 0.5) * step[0]) as f32;
                code.run(&mut regs, std::array::from_fn(x), ((y as f64 + 0.5) * step[1]) as f32);
                for (lane, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    *pixel = to_bytes(code.gives.map(|r| regs[r as usize][lane]));
                }
            }
        }
        out
    }

    fn compile(&self, size: [f64; 2]) -> Read<Code> {
        let mut c = Compiler::new(&self.program, size.map(|v| v as f32));
        for (ty, name, first) in &self.program.uniforms {
            let value = match self.values.get(name) {
                _ if is_size(name) => c.size(ty.parts),
                Some(given) => numbers(given, *ty).ok_or_else(|| format!("the value of “{name}” does not fit its type"))?,
                None => match first {
                    Some(e) => c.constant(e, *ty).ok_or_else(|| format!("the first value of “{name}” has to be a constant of its type"))?,
                    None => vec![0.0; ty.parts],
                },
            };
            let regs = value.into_iter().map(|v| c.fixed(v)).collect();
            c.scopes[0].push((name.clone(), Var { ty: *ty, regs }));
        }
        c.steps(&self.program.globals)?;
        let gives = c.start()?;
        Ok(c.finish(gives))
    }
}

fn is_color(name: &str, value: Option<&Json>) -> bool {
    value.is_some_and(Json::is_string) || ["color", "colour", "tint"].iter().any(|w| name.to_ascii_lowercase().contains(w))
}

fn shown(ty: Type, name: &str, value: &[f32]) -> Json {
    match (ty.kind, value) {
        (Kind::Bool, [v]) => (*v != 0.0).into(),
        (_, [v]) => crate::api::value::round(*v),
        (Kind::Float, [r, g, b, rest @ ..]) if ty.parts < 5 && is_color(name, None) => {
            show_color(crate::node::Rgba([*r, *g, *b, rest.first().copied().unwrap_or(1.0)])).into()
        }
        _ => value.iter().map(|v| crate::api::value::round(*v)).collect(),
    }
}

/// A value for a uniform: a number, a list, a color or true and false.
fn numbers(value: &Json, ty: Type) -> Option<Vec<f32>> {
    let one = |v: &Json| v.as_f64().map(|v| v as f32).filter(|v| v.is_finite());
    let list = match value {
        Json::Bool(v) => vec![f32::from(u8::from(*v))],
        Json::Number(_) => vec![one(value)?],
        Json::Array(list) => list.iter().map(one).collect::<Option<_>>()?,
        Json::String(_) => color(value).ok()?.0[..ty.parts.min(4)].to_vec(),
        _ => return None,
    };
    let list: Vec<f32> = if ty.kind == Kind::Int { list.into_iter().map(f32::trunc).collect() } else { list };
    (list.len() == ty.parts).then_some(list)
}

// ── Steps ────────────────────────────────────────────────────────────────

type Reg = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum One { Neg, Not, Sin, Cos, Tan, Asin, Acos, Atan, Exp, Log, Exp2, Log2, Sqrt, Abs, Sign, Floor, Ceil, Round, Trunc }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Two { Add, Sub, Mul, Div, Pow, Min, Max, Atan, Less, AtMost, Same, And, Or }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Op {
    Fixed(u32),
    X,
    Y,
    One(One, Reg),
    Two(Two, Reg, Reg),
    Pick(Reg, Reg, Reg),
}

impl One {
    fn of(self, v: f32) -> f32 {
        match self {
            Self::Neg => -v,
            Self::Not => truth(v == 0.0),
            Self::Sin => v.sin(),
            Self::Cos => v.cos(),
            Self::Tan => v.tan(),
            Self::Asin => v.asin(),
            Self::Acos => v.acos(),
            Self::Atan => v.atan(),
            Self::Exp => v.exp(),
            Self::Log => v.ln(),
            Self::Exp2 => v.exp2(),
            Self::Log2 => v.log2(),
            Self::Sqrt => v.sqrt(),
            Self::Abs => v.abs(),
            Self::Sign => if v == 0.0 { 0.0 } else { v.signum() },
            Self::Floor => v.floor(),
            Self::Ceil => v.ceil(),
            Self::Round => v.round(),
            Self::Trunc => v.trunc(),
        }
    }
}

fn truth(is: bool) -> f32 {
    if is { 1.0 } else { 0.0 }
}

impl Two {
    fn of(self, a: f32, b: f32) -> f32 {
        match self {
            Self::Add => a + b,
            Self::Sub => a - b,
            Self::Mul => a * b,
            Self::Div => a / b,
            Self::Pow => a.powf(b),
            Self::Min => a.min(b),
            Self::Max => a.max(b),
            Self::Atan => a.atan2(b),
            Self::Less => truth(a < b),
            Self::AtMost => truth(a <= b),
            Self::Same => truth(a == b),
            Self::And => truth(a != 0.0 && b != 0.0),
            Self::Or => truth(a != 0.0 || b != 0.0),
        }
    }
}

struct Code {
    /// Each step with the place its result goes to.
    ops: Vec<(Op, Reg)>,
    count: usize,
    gives: [Reg; 4],
}

impl Code {
    fn run(&self, regs: &mut [[f32; LANES]], x: [f32; LANES], y: f32) {
        for (op, to) in &self.ops {
            let of = |r: Reg| regs[r as usize];
            let mut out = [0.0; LANES];
            match *op {
                Op::Fixed(bits) => out = [f32::from_bits(bits); LANES],
                Op::X => out = x,
                Op::Y => out = [y; LANES],
                Op::One(f, a) => out.iter_mut().zip(of(a)).for_each(|(o, a)| *o = f.of(a)),
                Op::Two(f, a, b) => {
                    let (a, b) = (of(a), of(b));
                    match f {
                        // The most common ones without a choice for every pixel.
                        Two::Add => out = std::array::from_fn(|i| a[i] + b[i]),
                        Two::Sub => out = std::array::from_fn(|i| a[i] - b[i]),
                        Two::Mul => out = std::array::from_fn(|i| a[i] * b[i]),
                        f => out = std::array::from_fn(|i| f.of(a[i], b[i])),
                    }
                }
                Op::Pick(test, a, b) => {
                    let (test, a, b) = (of(test), of(a), of(b));
                    out = std::array::from_fn(|i| if test[i] != 0.0 { a[i] } else { b[i] });
                }
            }
            regs[*to as usize] = out;
        }
    }
}

// ── From code to steps ───────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
struct Var {
    ty: Type,
    regs: Vec<Reg>,
}

/// What a function has done so far. Pixels take different ways, so each has its own answer.
struct Frame {
    /// Pixels for which the statements count.
    mask: Reg,
    returned: Reg,
    result: Var,
    /// Pixels that left each loop, and those that left its current turn.
    loops: Vec<(Reg, Reg)>,
}

struct Compiler<'a> {
    program: &'a Program,
    size: [f32; 2],
    ops: Vec<Op>,
    known: FxHashMap<Op, Reg>,
    /// The first one holds what every function sees.
    scopes: Vec<Vec<(String, Var)>>,
    frames: Vec<Frame>,
    work: usize,
}

const FLOAT: Type = Type::new(Kind::Float, 1);
const BOOL: Type = Type::new(Kind::Bool, 1);

impl<'a> Compiler<'a> {
    fn new(program: &'a Program, size: [f32; 2]) -> Self {
        let mut c = Self { program, size, ops: Vec::new(), known: FxHashMap::default(), scopes: vec![Vec::new()], frames: Vec::new(), work: 0 };
        let (yes, no) = (c.fixed(1.0), c.fixed(0.0));
        c.frames.push(Frame { mask: yes, returned: no, result: Var { ty: Type::new(Kind::Void, 0), regs: Vec::new() }, loops: Vec::new() });
        c
    }

    fn size(&self, parts: usize) -> Vec<f32> {
        [self.size[0], self.size[1], 1.0, 0.0][..parts.min(4)].to_vec()
    }

    // Single steps, worked out right away where nothing depends on the pixel.

    fn put(&mut self, op: Op) -> Reg {
        if let Some(reg) = self.known.get(&op) {
            return *reg;
        }
        let reg = self.ops.len() as Reg;
        self.ops.push(op);
        self.known.insert(op, reg);
        reg
    }

    fn fixed(&mut self, value: f32) -> Reg {
        self.put(Op::Fixed(value.to_bits()))
    }

    fn known(&self, reg: Reg) -> Option<f32> {
        if let Op::Fixed(bits) = self.ops[reg as usize] { Some(f32::from_bits(bits)) } else { None }
    }

    fn one(&mut self, f: One, a: Reg) -> Reg {
        match self.known(a) {
            Some(a) => self.fixed(f.of(a)),
            None => self.put(Op::One(f, a)),
        }
    }

    fn two(&mut self, f: Two, a: Reg, b: Reg) -> Reg {
        let (ka, kb) = (self.known(a), self.known(b));
        match (f, ka, kb) {
            (_, Some(a), Some(b)) => self.fixed(f.of(a, b)),
            (Two::Add, Some(0.0), _) | (Two::Mul, Some(1.0), _) => b,
            (Two::Add | Two::Sub, _, Some(0.0)) | (Two::Mul | Two::Div, _, Some(1.0)) => a,
            (Two::And, Some(v), _) => if v == 0.0 { a } else { b },
            (Two::And, _, Some(v)) => if v == 0.0 { b } else { a },
            (Two::Or, Some(v), _) => if v == 0.0 { b } else { a },
            (Two::Or, _, Some(v)) => if v == 0.0 { a } else { b },
            _ => self.put(Op::Two(f, a, b)),
        }
    }

    fn pick(&mut self, test: Reg, a: Reg, b: Reg) -> Reg {
        match self.known(test) {
            _ if a == b => a,
            Some(v) => if v == 0.0 { b } else { a },
            None => self.put(Op::Pick(test, a, b)),
        }
    }

    fn not(&mut self, a: Reg) -> Reg {
        self.one(One::Not, a)
    }

    // Values.

    fn each(&mut self, f: One, a: &Var) -> Var {
        Var { ty: a.ty, regs: a.regs.iter().map(|r| self.one(f, *r)).collect() }
    }

    /// Number by number; a single one goes with all of the other's.
    fn both(&mut self, f: Two, a: &Var, b: &Var) -> Read<Var> {
        let parts = a.regs.len().max(b.regs.len());
        if a.regs.len() != b.regs.len() && a.regs.len() != 1 && b.regs.len() != 1 {
            return Err(format!("a value of {} parts does not go with one of {}", a.regs.len(), b.regs.len()));
        }
        let at = |v: &Var, i: usize| v.regs[if v.regs.len() == 1 { 0 } else { i }];
        let kind = match (a.ty.kind, b.ty.kind) {
            (Kind::Matrix, _) | (_, Kind::Matrix) => Kind::Matrix,
            (Kind::Int, Kind::Int) => Kind::Int,
            (Kind::Bool, Kind::Bool) => Kind::Bool,
            _ => Kind::Float,
        };
        Ok(Var { ty: Type::new(kind, parts), regs: (0..parts).map(|i| self.two(f, at(a, i), at(b, i))).collect() })
    }

    fn sum(&mut self, list: impl IntoIterator<Item = Reg>) -> Reg {
        let first = self.fixed(0.0);
        list.into_iter().fold(first, |sum, r| self.two(Two::Add, sum, r))
    }

    fn dot(&mut self, a: &Var, b: &Var) -> Read<Var> {
        let parts = self.both(Two::Mul, a, b)?.regs;
        Ok(Var { ty: FLOAT, regs: vec![self.sum(parts)] })
    }

    fn number(&mut self, value: f32) -> Var {
        Var { ty: FLOAT, regs: vec![self.fixed(value)] }
    }

    /// The same value as another type, where the language allows it.
    fn fit(&mut self, value: Var, ty: Type) -> Read<Var> {
        let ok = value.ty.parts == ty.parts && (value.ty.kind == ty.kind || matches!((value.ty.kind, ty.kind), (Kind::Int, Kind::Float) | (Kind::Float, Kind::Int)));
        if !ok {
            return Err("a value has another type than its place".into());
        }
        let regs = if value.ty.kind == Kind::Float && ty.kind == Kind::Int { self.each(One::Trunc, &value).regs } else { value.regs };
        Ok(Var { ty, regs })
    }

    /// Plain numbers of an expression that does not depend on the pixel.
    fn constant(&mut self, e: &Expr, ty: Type) -> Option<Vec<f32>> {
        let value = self.eval(e).ok()?;
        let value = self.fit(value, ty).ok()?;
        value.regs.iter().map(|r| self.known(*r)).collect()
    }

    // Statements.

    /// The first function, with the place of the pixel.
    fn start(&mut self) -> Read<[Reg; 4]> {
        let (x, y) = (self.put(Op::X), self.put(Op::Y));
        let place = |x, y| Var { ty: Type::new(Kind::Float, 2), regs: vec![x, y] };
        if let Some(f) = self.program.functions.iter().find(|f| f.name == "mainImage") {
            // Counts from the bottom and gives its color to its first argument.
            for (name, value) in [("iResolution", self.size(3)), ("iTime", vec![0.0])] {
                if self.scopes[0].iter().all(|v| v.0 != name) {
                    let regs: Vec<Reg> = value.into_iter().map(|v| self.fixed(v)).collect();
                    self.scopes[0].push((name.into(), Var { ty: Type::new(Kind::Float, regs.len()), regs }));
                }
            }
            let height = self.fixed(self.size[1]);
            let up = self.two(Two::Sub, height, y);
            let empty = self.number(0.0);
            let color = Var { ty: Type::new(Kind::Float, 4), regs: vec![empty.regs[0]; 4] };
            let (_, out) = self.call(f, vec![color, place(x, up)])?;
            let [r, g, b, _] = out.first().and_then(|v| v.regs.as_slice().try_into().ok()).ok_or("mainImage gives a color of four parts")?;
            // What it leaves there as the opacity means nothing.
            return Ok([r, g, b, self.fixed(1.0)]);
        }
        let f = self.program.functions.iter().find(|f| f.name == "main").ok_or("the code needs a function “half4 main(float2 p)”")?;
        let given = if f.params.is_empty() { Vec::new() } else { vec![place(x, y)] };
        let (out, _) = self.call(f, given)?;
        match out.regs[..] {
            [r, g, b, a] if out.ty.kind == Kind::Float => Ok([r, g, b, a]),
            [r, g, b] => Ok([r, g, b, self.fixed(1.0)]),
            _ => Err("main gives a color of three or four parts".into()),
        }
    }

    fn frame(&mut self) -> &mut Frame {
        self.frames.last_mut().expect("there is always one")
    }

    /// Pixels for which the next statement counts.
    fn active(&mut self) -> Reg {
        let Frame { mask, returned, loops, .. } = self.frame();
        let (mut mask, mut gone) = (*mask, vec![*returned]);
        if let Some((left, skipped)) = loops.last() {
            gone.extend([*left, *skipped]);
        }
        for reg in gone {
            let here = self.not(reg);
            mask = self.two(Two::And, mask, here);
        }
        mask
    }

    fn steps(&mut self, steps: &[Step]) -> Read<()> {
        for step in steps {
            self.work += 1;
            if self.work > MOST_WORK || self.ops.len() > MOST_OPS {
                return Err("the code is too long once its loops are written out".into());
            }
            let mask = self.active();
            if self.known(mask) == Some(0.0) {
                return Ok(());
            }
            self.step(&step.what, mask).map_err(|e| if e.starts_with("line ") { e } else { format!("line {}: {e}", step.line) })?;
        }
        Ok(())
    }

    fn block(&mut self, steps: &[Step]) -> Read<()> {
        self.scopes.push(Vec::new());
        let done = self.steps(steps);
        self.scopes.pop();
        done
    }

    fn step(&mut self, what: &What, mask: Reg) -> Read<()> {
        match what {
            What::Declare(ty, list) => {
                for (name, first) in list {
                    let value = match first {
                        Some(e) => {
                            let value = self.eval(e)?;
                            self.fit(value, *ty)?
                        }
                        None => Var { ty: *ty, regs: vec![self.fixed(0.0); ty.parts] },
                    };
                    self.scopes.last_mut().expect("there is always one").push((name.clone(), value));
                }
            }
            What::Assign(target, op, e) => {
                let mut value = self.eval(e)?;
                if let Some(op) = op {
                    let old = self.eval(target)?;
                    value = self.binary(op, old, value)?;
                }
                self.assign(target, value, mask)?;
            }
            What::Run(e) => { self.eval(e)?; }
            What::Block(steps) => self.block(steps)?,
            What::If(test, then, other) => {
                let test = self.test(test)?;
                for (test, steps) in [(test, then), (self.not(test), other)] {
                    let was = self.frame().mask;
                    self.frame().mask = self.two(Two::And, was, test);
                    let done = self.block(steps);
                    self.frame().mask = was;
                    done?;
                }
            }
            What::For(first, test, next, body) => {
                self.scopes.push(Vec::new());
                let done = self.repeat(first, test, next, body);
                self.scopes.pop();
                done?;
            }
            What::Return(e) => {
                let ty = self.frame().result.ty;
                if let Some(e) = e {
                    let value = self.eval(e)?;
                    let value = self.fit(value, ty)?;
                    let old = self.frame().result.regs.clone();
                    self.frame().result.regs = value.regs.iter().zip(old).map(|(new, old)| self.pick(mask, *new, old)).collect();
                } else if ty.kind != Kind::Void {
                    return Err("a value has to be returned here".into());
                }
                let was = self.frame().returned;
                self.frame().returned = self.two(Two::Or, was, mask);
            }
            What::Break | What::Continue => {
                let Some((left, skipped)) = self.frame().loops.last().copied() else { return Err("this only means something in a loop".into()) };
                let new = if *what == What::Break { (self.two(Two::Or, left, mask), skipped) } else { (left, self.two(Two::Or, skipped, mask)) };
                *self.frame().loops.last_mut().expect("it is still there") = new;
            }
        }
        Ok(())
    }

    fn test(&mut self, e: &Expr) -> Read<Reg> {
        match self.eval(e)? {
            Var { ty: BOOL, regs } => Ok(regs[0]),
            _ => Err("a condition is either true or false".into()),
        }
    }

    fn repeat(&mut self, first: &[Step], test: &Expr, next: &[Step], body: &[Step]) -> Read<()> {
        self.steps(first)?;
        let no = self.fixed(0.0);
        self.frame().loops.push((no, no));
        let done = loop {
            // How often it runs is the same for all pixels, so that it can be written out.
            let more = self.test(test)?;
            match self.known(more) {
                Some(0.0) => break Ok(()),
                Some(_) => {}
                None => break Err("how often a loop runs cannot depend on the pixel; use a fixed count and “break”".to_owned()),
            }
            let run = self.block(body);
            if run.is_err() {
                break run;
            }
            self.frame().loops.last_mut().expect("it is still there").1 = no;
            let mask = self.active();
            if self.known(mask) == Some(0.0) {
                break Ok(());
            }
            let yes = self.fixed(1.0);
            for step in next {
                self.step(&step.what, yes)?;
            }
            self.work += 1;
            if self.work > MOST_WORK {
                break Err("the code is too long once its loops are written out".into());
            }
        };
        self.frame().loops.pop();
        done
    }

    fn find(&self, name: &str) -> Option<(usize, usize)> {
        let at = |s: usize| self.scopes[s].iter().rposition(|v| v.0 == name).map(|i| (s, i));
        (0..self.scopes.len()).rev().find_map(at)
    }

    /// Change a variable, or parts of one, for some of the pixels.
    fn assign(&mut self, target: &Expr, value: Var, mask: Reg) -> Read<()> {
        let (name, places) = self.places(target)?;
        let (scope, index) = self.find(name).ok_or_else(|| format!("“{name}” is not known"))?;
        let whole = self.scopes[scope][index].1.ty;
        if self.program.uniforms.iter().any(|u| u.1 == *name) && scope == 0 {
            return Err(format!("“{name}” is given from outside and cannot be changed"));
        }
        let ty = if places.len() == whole.parts { whole } else { Type::new(whole.kind, places.len()) };
        let value = if value.ty.parts == 1 && places.len() > 1 { return Err("one number cannot fill several places; write float2(1) for both".into()) } else { self.fit(value, ty)? };
        for (place, new) in places.into_iter().zip(value.regs) {
            let old = self.scopes[scope][index].1.regs[place];
            self.scopes[scope][index].1.regs[place] = self.pick(mask, new, old);
        }
        Ok(())
    }

    fn places<'e>(&mut self, target: &'e Expr) -> Read<(&'e str, Vec<usize>)> {
        match target {
            Expr::Name(name) => {
                let (scope, index) = self.find(name).ok_or_else(|| format!("“{name}” is not known"))?;
                Ok((name, (0..self.scopes[scope][index].1.regs.len()).collect()))
            }
            Expr::Field(inner, field) => {
                let (name, places) = self.places(inner)?;
                let list = swizzle(field, places.len())?;
                Ok((name, list.into_iter().map(|i| places[i]).collect()))
            }
            Expr::Index(inner, at) => {
                let is_matrix = self.eval(inner)?.ty.kind == Kind::Matrix;
                let at = self.eval(at)?;
                let (name, places) = self.places(inner)?;
                let at = self.known(at.regs[0]).ok_or("the place in brackets cannot depend on the pixel here")?;
                let side = if is_matrix { places.len().isqrt() } else { 1 };
                let part = places.chunks(side).nth(at as usize).filter(|_| at >= 0.0).ok_or("the place in brackets is beyond the end")?;
                Ok((name, part.to_vec()))
            }
            _ => Err("only a variable can be changed".into()),
        }
    }

    // Expressions.

    fn eval(&mut self, e: &Expr) -> Read<Var> {
        self.work += 1;
        Ok(match e {
            Expr::Number(value, kind) => Var { ty: Type::new(*kind, 1), regs: vec![self.fixed(*value)] },
            Expr::Name(name) => match self.find(name) {
                Some((scope, index)) => self.scopes[scope][index].1.clone(),
                None => return Err(format!("“{name}” is not known")),
            },
            Expr::Unary(sign, e) => {
                let value = self.eval(e)?;
                self.each(if *sign == '-' { One::Neg } else { One::Not }, &value)
            }
            Expr::Binary(..) => {
                // A long sum is a deep tree on its left side.
                let (mut first, mut rest) = (e, Vec::new());
                while let Expr::Binary(op, a, b) = first {
                    rest.push((op, b));
                    first = a;
                }
                let mut value = self.eval(first)?;
                for (op, b) in rest.into_iter().rev() {
                    let b = self.eval(b)?;
                    value = self.binary(op, value, b)?;
                }
                value
            }
            Expr::Pick(parts) => {
                let test = self.test(&parts[0])?;
                let (a, b) = (self.eval(&parts[1])?, self.eval(&parts[2])?);
                if a.regs.len() != b.regs.len() {
                    return Err("both sides of “:” have the same type".into());
                }
                let ty = if a.ty.kind == b.ty.kind { a.ty } else { Type::new(Kind::Float, a.ty.parts) };
                Var { ty, regs: a.regs.iter().zip(&b.regs).map(|(a, b)| self.pick(test, *a, *b)).collect() }
            }
            Expr::Field(e, field) => {
                let value = self.eval(e)?;
                if value.ty.kind == Kind::Matrix {
                    return Err("a matrix has no parts with names".into());
                }
                let regs: Vec<Reg> = swizzle(field, value.regs.len())?.into_iter().map(|i| value.regs[i]).collect();
                Var { ty: Type::new(value.ty.kind, regs.len()), regs }
            }
            Expr::Index(e, at) => {
                let (value, at) = (self.eval(e)?, self.eval(at)?);
                self.index(&value, at.regs[0])?
            }
            Expr::Call(name, list) => self.named(name, list)?,
        })
    }

    fn index(&mut self, value: &Var, at: Reg) -> Read<Var> {
        let side = if value.ty.kind == Kind::Matrix { value.regs.len().isqrt() } else { 1 };
        let kind = if value.ty.kind == Kind::Matrix { Kind::Float } else { value.ty.kind };
        let parts: Vec<&[Reg]> = value.regs.chunks(side).collect();
        if let Some(at) = self.known(at) {
            let part = parts.get(at as usize).filter(|_| at >= 0.0).ok_or("the place in brackets is beyond the end")?;
            return Ok(Var { ty: Type::new(kind, side), regs: part.to_vec() });
        }
        let mut out = parts[0].to_vec();
        for (i, part) in parts.iter().enumerate().skip(1) {
            let i = self.fixed(i as f32);
            let test = self.two(Two::Same, at, i);
            out = part.iter().zip(out).map(|(new, old)| self.pick(test, *new, old)).collect();
        }
        Ok(Var { ty: Type::new(kind, side), regs: out })
    }

    fn binary(&mut self, op: &str, a: Var, b: Var) -> Read<Var> {
        let is_whole = a.ty.kind == Kind::Int && b.ty.kind == Kind::Int;
        let compared = |v: Var| Var { ty: Type::new(Kind::Bool, v.regs.len()), regs: v.regs };
        Ok(match op {
            "+" => self.both(Two::Add, &a, &b)?,
            "-" => self.both(Two::Sub, &a, &b)?,
            "*" if a.ty.kind == Kind::Matrix && b.regs.len() > 1 || b.ty.kind == Kind::Matrix && a.regs.len() > 1 => self.product(&a, &b)?,
            "*" => self.both(Two::Mul, &a, &b)?,
            "/" => {
                let out = self.both(Two::Div, &a, &b)?;
                if is_whole { self.each(One::Trunc, &out) } else { out }
            }
            "%" => self.rest(&a, &b)?,
            "<" => compared(self.both(Two::Less, &a, &b)?),
            ">" => compared(self.both(Two::Less, &b, &a)?),
            "<=" => compared(self.both(Two::AtMost, &a, &b)?),
            ">=" => compared(self.both(Two::AtMost, &b, &a)?),
            "&&" => compared(self.both(Two::And, &a, &b)?),
            "||" => compared(self.both(Two::Or, &a, &b)?),
            _ => {
                // Equal, not equal and either.
                let same = self.both(Two::Same, &a, &b)?.regs;
                let yes = self.fixed(1.0);
                let all = same.into_iter().fold(yes, |all, r| self.two(Two::And, all, r));
                Var { ty: BOOL, regs: vec![if op == "==" { all } else { self.not(all) }] }
            }
        })
    }

    fn rest(&mut self, a: &Var, b: &Var) -> Read<Var> {
        let times = self.both(Two::Div, a, b)?;
        let times = self.each(One::Floor, &times);
        let whole = self.both(Two::Mul, b, &times)?;
        self.both(Two::Sub, a, &whole)
    }

    /// Matrices are kept column by column.
    fn product(&mut self, a: &Var, b: &Var) -> Read<Var> {
        let side = if a.ty.kind == Kind::Matrix { a.regs.len().isqrt() } else { b.regs.len().isqrt() };
        let is_fit = |v: &Var| v.regs.len() == side || v.regs.len() == side * side;
        if !is_fit(a) || !is_fit(b) {
            return Err("a matrix does not go with a value of this size".into());
        }
        let (rows, columns) = (if a.ty.kind == Kind::Matrix { side } else { 1 }, if b.ty.kind == Kind::Matrix { side } else { 1 });
        let mut regs = Vec::with_capacity(rows * columns);
        for column in 0..columns {
            for row in 0..rows {
                let parts: Vec<Reg> = (0..side).map(|k| self.two(Two::Mul, a.regs[k * rows + row], b.regs[column * side + k])).collect();
                regs.push(self.sum(parts));
            }
        }
        let kind = if rows > 1 && columns > 1 { Kind::Matrix } else { Kind::Float };
        Ok(Var { ty: Type::new(kind, regs.len()), regs })
    }

    fn named(&mut self, name: &str, list: &[Expr]) -> Read<Var> {
        let given = list.iter().map(|e| self.eval(e)).collect::<Read<Vec<_>>>()?;
        if let Some(ty) = Type::named(name) {
            return self.build(ty, &given);
        }
        let fits = |f: &&Function| f.name == name && f.params.len() == given.len() && f.params.iter().zip(&given).all(|(p, v)| p.ty.parts == v.ty.parts);
        let Some(f) = self.program.functions.iter().find(fits) else { return self.builtin(name, &given) };
        let (out, last) = self.call(f, given)?;
        let mask = self.active();
        for ((param, value), target) in f.params.iter().zip(last).zip(list) {
            if param.goes_out {
                self.assign(target, value, mask)?;
            }
        }
        Ok(out)
    }

    /// Write a function out here. Gives its result and what its arguments are in the end.
    fn call(&mut self, f: &Function, given: Vec<Var>) -> Read<(Var, Vec<Var>)> {
        if self.frames.len() > DEEPEST_CALL {
            return Err(format!("“{}” calls itself or is called too deeply", f.name));
        }
        if given.len() != f.params.len() {
            return Err(format!("“{}” takes {} arguments", f.name, f.params.len()));
        }
        let args = f.params.iter().zip(given).map(|(p, v)| Ok((p.name.clone(), self.fit(v, p.ty)?))).collect::<Read<Vec<_>>>()?;
        let (mask, no) = (self.active(), self.fixed(0.0));
        let kept = self.scopes.split_off(1);
        self.scopes.push(args);
        self.frames.push(Frame { mask, returned: no, result: Var { ty: f.gives, regs: vec![no; f.gives.parts] }, loops: Vec::new() });
        let done = self.steps(&f.body);
        let frame = self.frames.pop();
        let args = self.scopes.pop().unwrap_or_default().into_iter().take(f.params.len()).map(|v| v.1).collect();
        self.scopes.truncate(1);
        self.scopes.extend(kept);
        done?;
        Ok((frame.map_or_else(|| Var { ty: f.gives, regs: Vec::new() }, |f| f.result), args))
    }

    /// `float3(p, 0)` and the like.
    fn build(&mut self, ty: Type, given: &[Var]) -> Read<Var> {
        let mut regs: Vec<Reg> = given.iter().flat_map(|v| v.regs.iter().copied()).collect();
        if let [one] = given
            && one.regs.len() == 1
        {
            regs = vec![regs[0]; ty.parts];
            if ty.kind == Kind::Matrix {
                let (side, no) = (ty.parts.isqrt(), self.fixed(0.0));
                regs = (0..ty.parts).map(|i| if i % (side + 1) == 0 { regs[0] } else { no }).collect();
            }
        }
        if regs.len() < ty.parts || given.len() > 1 && regs.len() > ty.parts {
            return Err(format!("{} parts are needed, not {}", ty.parts, regs.len()));
        }
        regs.truncate(ty.parts);
        let out = Var { ty, regs };
        let was_whole = given.iter().all(|v| v.ty.kind != Kind::Float);
        Ok(match ty.kind {
            Kind::Int if !was_whole => self.each(One::Trunc, &out),
            Kind::Bool => {
                let no = self.each(One::Not, &out);
                self.each(One::Not, &no)
            }
            _ => out,
        })
    }

    fn builtin(&mut self, name: &str, given: &[Var]) -> Read<Var> {
        let one = match name {
            "sin" => One::Sin, "cos" => One::Cos, "tan" => One::Tan, "asin" => One::Asin, "acos" => One::Acos, "atan" => One::Atan,
            "exp" => One::Exp, "log" => One::Log, "exp2" => One::Exp2, "log2" => One::Log2, "sqrt" => One::Sqrt, "abs" => One::Abs,
            "sign" => One::Sign, "floor" => One::Floor, "ceil" => One::Ceil, "round" => One::Round, "trunc" => One::Trunc, "not" => One::Not,
            _ => return self.mixed(name, given),
        };
        match given {
            [a] => {
                let ty = if a.ty.kind == Kind::Int && matches!(one, One::Abs | One::Sign) || one == One::Not { a.ty } else { Type::new(Kind::Float, a.ty.parts) };
                Ok(Var { ty, ..self.each(one, a) })
            }
            [a, b] if one == One::Atan => self.both(Two::Atan, a, b),
            _ => Err(format!("“{name}” takes one argument")),
        }
    }

    fn mixed(&mut self, name: &str, given: &[Var]) -> Read<Var> {
        Ok(match (name, given) {
            ("min", [a, b]) => self.both(Two::Min, a, b)?,
            ("max", [a, b]) => self.both(Two::Max, a, b)?,
            ("pow", [a, b]) => self.both(Two::Pow, a, b)?,
            ("mod", [a, b]) => self.rest(a, b)?,
            ("dot", [a, b]) => self.dot(a, b)?,
            ("lessThan", [a, b]) => self.binary("<", a.clone(), b.clone())?,
            ("greaterThan", [a, b]) => self.binary(">", a.clone(), b.clone())?,
            ("step", [edge, v]) => {
                let is = self.both(Two::AtMost, edge, v)?;
                Var { ty: Type::new(Kind::Float, is.regs.len()), regs: is.regs }
            }
            ("clamp", [v, low, high]) => {
                let v = self.both(Two::Max, v, low)?;
                self.both(Two::Min, &v, high)?
            }
            ("saturate", [v]) => {
                let (low, high) = (self.number(0.0), self.number(1.0));
                self.mixed("clamp", &[v.clone(), low, high])?
            }
            ("fract", [v]) => {
                let whole = self.each(One::Floor, v);
                self.both(Two::Sub, v, &whole)?
            }
            ("inversesqrt", [v]) => {
                let (root, one) = (self.each(One::Sqrt, v), self.number(1.0));
                self.both(Two::Div, &one, &root)?
            }
            ("radians" | "degrees", [v]) => {
                let by = self.number(if name == "radians" { 1_f32.to_radians() } else { 1_f32.to_degrees() });
                self.both(Two::Mul, v, &by)?
            }
            ("mix", [a, b, t]) if t.ty.kind == Kind::Bool => {
                let regs = (0..a.regs.len()).map(|i| self.pick(t.regs[i.min(t.regs.len() - 1)], b.regs[i.min(b.regs.len() - 1)], a.regs[i])).collect();
                Var { ty: a.ty, regs }
            }
            ("mix", [a, b, t]) => {
                let way = self.both(Two::Sub, b, a)?;
                let way = self.both(Two::Mul, &way, t)?;
                self.both(Two::Add, a, &way)?
            }
            ("smoothstep", [a, b, v]) => {
                let (top, bottom) = (self.both(Two::Sub, v, a)?, self.both(Two::Sub, b, a)?);
                let t = self.both(Two::Div, &top, &bottom)?;
                let t = self.mixed("saturate", &[t])?;
                let (two, three) = (self.number(2.0), self.number(3.0));
                let twice = self.both(Two::Mul, &two, &t)?;
                let rest = self.both(Two::Sub, &three, &twice)?;
                let square = self.both(Two::Mul, &t, &t)?;
                self.both(Two::Mul, &square, &rest)?
            }
            ("length", [v]) => {
                let sum = self.dot(v, v)?;
                self.each(One::Sqrt, &sum)
            }
            ("distance", [a, b]) => {
                let way = self.both(Two::Sub, a, b)?;
                self.mixed("length", &[way])?
            }
            ("normalize", [v]) => {
                let length = self.mixed("length", std::slice::from_ref(v))?;
                self.both(Two::Div, v, &length)?
            }
            ("reflect", [v, n]) => {
                let (along, two) = (self.dot(n, v)?, self.number(2.0));
                let twice = self.both(Two::Mul, &two, &along)?;
                let way = self.both(Two::Mul, n, &twice)?;
                self.both(Two::Sub, v, &way)?
            }
            ("cross", [a, b]) if a.regs.len() == 3 && b.regs.len() == 3 => {
                let part = |c: &mut Self, i: usize, j: usize| {
                    let (x, y) = (c.two(Two::Mul, a.regs[i], b.regs[j]), c.two(Two::Mul, a.regs[j], b.regs[i]));
                    c.two(Two::Sub, x, y)
                };
                Var { ty: a.ty, regs: vec![part(self, 1, 2), part(self, 2, 0), part(self, 0, 1)] }
            }
            ("any" | "all", [v]) => {
                let (f, first) = if name == "any" { (Two::Or, self.fixed(0.0)) } else { (Two::And, self.fixed(1.0)) };
                Var { ty: BOOL, regs: vec![v.regs.iter().fold(first, |sum, r| self.two(f, sum, *r))] }
            }
            _ => return Err(format!("there is no function “{name}” for these arguments")),
        })
    }

    /// Keep only the steps the color needs and give places again once their value is used up.
    fn finish(self, gives: [Reg; 4]) -> Code {
        let uses = |op: &Op| match *op {
            Op::One(_, a) => [Some(a), None, None],
            Op::Two(_, a, b) => [Some(a), Some(b), None],
            Op::Pick(a, b, c) => [Some(a), Some(b), Some(c)],
            _ => [None; 3],
        };
        let mut last = vec![None; self.ops.len()];
        gives.iter().for_each(|r| last[*r as usize] = Some(usize::MAX));
        for (i, op) in self.ops.iter().enumerate().rev() {
            if last[i].is_some() {
                for r in uses(op).into_iter().flatten() {
                    last[r as usize].get_or_insert(i);
                }
            }
        }
        let (mut place, mut free, mut count) = (vec![0; self.ops.len()], Vec::new(), 0);
        let mut ops = Vec::new();
        for (i, op) in self.ops.iter().enumerate().filter(|(i, _)| last[*i].is_some()) {
            let at = |r: Reg| place[r as usize];
            let moved = match *op {
                Op::One(f, a) => Op::One(f, at(a)),
                Op::Two(f, a, b) => Op::Two(f, at(a), at(b)),
                Op::Pick(a, b, c) => Op::Pick(at(a), at(b), at(c)),
                other => other,
            };
            let mut done: Vec<Reg> = uses(op).into_iter().flatten().filter(|r| last[*r as usize] == Some(i)).collect();
            done.sort_unstable();
            done.dedup();
            free.extend(done.into_iter().map(|r| place[r as usize]));
            place[i] = free.pop().unwrap_or_else(|| {
                count += 1;
                count - 1
            });
            ops.push((moved, place[i]));
        }
        Code { ops, count: count as usize, gives: gives.map(|r| place[r as usize]) }
    }
}

/// Places named by letters, as in `p.xy` or `color.rgb`.
fn swizzle(field: &str, parts: usize) -> Read<Vec<usize>> {
    let place = |c: char| ["xyzw", "rgba", "stpq"].iter().find_map(|set| set.find(c)).filter(|i| *i < parts);
    let out: Option<Vec<usize>> = field.chars().map(place).collect();
    out.filter(|list| (1..=4).contains(&list.len())).ok_or_else(|| format!("“{field}” names no part of a value with {parts}"))
}
