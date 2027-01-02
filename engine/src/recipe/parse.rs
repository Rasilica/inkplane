//! Reading shader code, the part of SkSL and GLSL that describes one pixel.

/// Nesting of blocks and brackets.
const DEEPEST: usize = 32;
/// Values in one sum or product. More belong in several steps.
const LONGEST: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Float,
    Int,
    Bool,
    /// Columns of a square matrix.
    Matrix,
    Void,
}

/// `parts` counts the numbers it consists of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Type {
    pub kind: Kind,
    pub parts: usize,
}

impl Type {
    pub const fn new(kind: Kind, parts: usize) -> Self {
        Self { kind, parts }
    }

    pub fn named(name: &str) -> Option<Self> {
        let whole = match name {
            "void" => return Some(Self::new(Kind::Void, 0)),
            "mat2" | "mat2x2" | "float2x2" | "half2x2" => return Some(Self::new(Kind::Matrix, 4)),
            "mat3" | "mat3x3" | "float3x3" | "half3x3" => return Some(Self::new(Kind::Matrix, 9)),
            "vec2" => "float2",
            "vec3" => "float3",
            "vec4" => "float4",
            "ivec2" => "int2",
            "ivec3" => "int3",
            "ivec4" => "int4",
            "bvec2" => "bool2",
            "bvec3" => "bool3",
            "bvec4" => "bool4",
            other => other,
        };
        let (base, parts) = match whole.as_bytes().last()? {
            b @ b'2'..=b'4' => (&whole[..whole.len() - 1], usize::from(b - b'0')),
            _ => (whole, 1),
        };
        let kind = match base {
            "float" | "half" => Kind::Float,
            "int" | "short" | "uint" | "ushort" => Kind::Int,
            "bool" => Kind::Bool,
            _ => return None,
        };
        Some(Self::new(kind, parts))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Number(f32, Kind),
    Name(String),
    Call(String, Vec<Expr>),
    Unary(char, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    Pick(Box<[Expr; 3]>),
    Field(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Declare(Type, Vec<(String, Option<Expr>)>),
    /// A target, what to do with its old value, and the new one.
    Assign(Expr, Option<&'static str>, Expr),
    Run(Expr),
    If(Expr, Vec<Step>, Vec<Step>),
    For(Vec<Step>, Expr, Vec<Step>, Vec<Step>),
    Block(Vec<Step>),
    Return(Option<Expr>),
    Break,
    Continue,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub line: usize,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub ty: Type,
    pub name: String,
    /// The caller's variable takes the value it has at the end.
    pub goes_out: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub line: usize,
    pub gives: Type,
    pub name: String,
    pub params: Vec<Param>,
    pub body: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Program {
    /// Values given from outside, with what they are when nothing is given.
    pub uniforms: Vec<(Type, String, Option<Expr>)>,
    pub globals: Vec<Step>,
    pub functions: Vec<Function>,
}

// ── Words ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f32, Kind),
    Word(String),
    Sign(&'static str),
}

const SIGNS: [&str; 41] = [
    "<<=", ">>=", "++", "--", "+=", "-=", "*=", "/=", "%=", "==", "!=", "<=", ">=", "&&", "||", "^^", "<<", ">>", "+", "-", "*", "/", "%", "=", "<",
    ">", "!", "?", ":", ";", ",", ".", "(", ")", "[", "]", "{", "}", "&", "|", "~",
];

fn words(code: &str) -> Result<Vec<(Token, usize)>, String> {
    let (mut out, mut rest, mut line) = (Vec::new(), code, 1);
    while let Some(first) = rest.chars().next() {
        if first.is_whitespace() {
            line += usize::from(first == '\n');
            rest = &rest[first.len_utf8()..];
        } else if rest.starts_with("//") {
            rest = rest.find('\n').map_or("", |end| &rest[end..]);
        } else if rest.starts_with("/*") {
            let end = rest.find("*/").ok_or_else(|| format!("line {line}: a comment does not end"))?;
            line += rest[..end].matches('\n').count();
            rest = &rest[end + 2..];
        } else if first.is_ascii_digit() || first == '.' && rest[1..].starts_with(|c: char| c.is_ascii_digit()) {
            let (token, length) = number(rest).ok_or_else(|| format!("line {line}: a number cannot be read"))?;
            out.push((token, line));
            rest = &rest[length..];
        } else if first.is_ascii_alphabetic() || first == '_' {
            let length = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(rest.len());
            out.push((Token::Word(rest[..length].to_owned()), line));
            rest = &rest[length..];
        } else {
            let sign = SIGNS.into_iter().find(|s| rest.starts_with(s)).ok_or_else(|| format!("line {line}: “{first}” has no meaning here"))?;
            out.push((Token::Sign(sign), line));
            rest = &rest[sign.len()..];
        }
    }
    Ok(out)
}

fn number(text: &str) -> Option<(Token, usize)> {
    let bytes = text.as_bytes();
    let (mut at, mut kind) = (0, Kind::Int);
    while let Some(c) = bytes.get(at) {
        match c {
            b'0'..=b'9' => {}
            b'.' => kind = Kind::Float,
            b'e' | b'E' if bytes.get(at + 1).is_some_and(|c| c.is_ascii_digit() || matches!(c, b'+' | b'-')) => {
                kind = Kind::Float;
                at += 1;
            }
            _ => break,
        }
        at += 1;
    }
    let value = text[..at].parse().ok()?;
    let is_marked = matches!(bytes.get(at), Some(b'f' | b'F' | b'h' | b'H' | b'u' | b'U'));
    if matches!(bytes.get(at), Some(b'f' | b'F' | b'h' | b'H')) {
        kind = Kind::Float;
    }
    Some((Token::Number(value, kind), at + usize::from(is_marked)))
}

// ── Sentences ────────────────────────────────────────────────────────────

struct Reader {
    words: Vec<(Token, usize)>,
    at: usize,
    depth: usize,
}

type Read<T> = Result<T, String>;

pub fn program(code: &str) -> Read<Program> {
    let mut r = Reader { words: words(code)?, at: 0, depth: 0 };
    let mut out = Program::default();
    while r.at < r.words.len() {
        r.top(&mut out)?;
    }
    Ok(out)
}

/// Signs between two values, from the loosest to the tightest.
const BINARY: [&[&str]; 7] = [&["||"], &["^^"], &["&&"], &["==", "!="], &["<", ">", "<=", ">="], &["+", "-"], &["*", "/", "%"]];

impl Reader {
    fn line(&self) -> usize {
        self.words.get(self.at).or(self.words.last()).map_or(1, |w| w.1)
    }

    fn wrong<T>(&self, wanted: &str) -> Read<T> {
        let found = match self.words.get(self.at) {
            Some((Token::Word(word), _)) => format!("“{word}”"),
            Some((Token::Sign(sign), _)) => format!("“{sign}”"),
            Some((Token::Number(value, _), _)) => format!("“{value}”"),
            None => "the end".into(),
        };
        Err(format!("line {}: {wanted} is expected, not {found}", self.line()))
    }

    fn is(&self, sign: &str) -> bool {
        matches!(self.words.get(self.at), Some((Token::Sign(s), _)) if *s == sign)
    }

    fn take(&mut self, sign: &str) -> bool {
        let found = self.is(sign);
        self.at += usize::from(found);
        found
    }

    fn need(&mut self, sign: &str) -> Read<()> {
        if self.take(sign) { Ok(()) } else { self.wrong(&format!("“{sign}”")) }
    }

    fn peek_word(&self) -> Option<&str> {
        if let Some((Token::Word(word), _)) = self.words.get(self.at) { Some(word) } else { None }
    }

    fn take_word(&mut self, word: &str) -> bool {
        let found = self.peek_word() == Some(word);
        self.at += usize::from(found);
        found
    }

    fn name(&mut self) -> Read<String> {
        let Some(name) = self.peek_word().map(str::to_owned) else { return self.wrong("a name") };
        self.at += 1;
        Ok(name)
    }

    fn ty(&mut self) -> Read<Type> {
        while ["const", "highp", "mediump", "lowp", "in"].iter().any(|w| self.take_word(w)) {}
        let Some(ty) = self.peek_word().and_then(Type::named) else { return self.wrong("a type such as float or half4") };
        self.at += 1;
        Ok(ty)
    }

    fn starts_type(&self) -> bool {
        // `float2(1)` is a value.
        self.peek_word().is_some_and(|w| w == "const" || matches!(w, "highp" | "mediump" | "lowp") || Type::named(w).is_some())
            && !matches!(self.words.get(self.at + 1), Some((Token::Sign("("), _)))
    }

    /// Something outside of functions.
    fn top(&mut self, out: &mut Program) -> Read<()> {
        if self.take_word("precision") {
            while !self.take(";") {
                if self.at >= self.words.len() { return self.wrong("“;”") }
                self.at += 1;
            }
            return Ok(());
        }
        if self.take_word("uniform") {
            let (ty, name) = (self.ty()?, self.name()?);
            let value = if self.take("=") { Some(self.value()?) } else { None };
            out.uniforms.push((ty, name, value));
            return self.need(";");
        }
        let (line, start) = (self.line(), self.at);
        let (gives, name) = (self.ty()?, self.name()?);
        if !self.take("(") {
            self.at = start;
            let step = self.step()?;
            out.globals.push(step);
            return Ok(());
        }
        let params = self.params()?;
        if self.take(";") {
            // Only says that the function follows.
            return Ok(());
        }
        let body = self.block()?;
        out.functions.push(Function { line, gives, name, params, body });
        Ok(())
    }

    fn params(&mut self) -> Read<Vec<Param>> {
        let mut out = Vec::new();
        if self.take(")") {
            return Ok(out);
        }
        loop {
            let goes_out = self.take_word("out") || self.take_word("inout");
            let ty = self.ty()?;
            if ty.kind == Kind::Void && self.take(")") {
                return Ok(out);
            }
            out.push(Param { ty, name: self.name()?, goes_out });
            if self.take(")") {
                return Ok(out);
            }
            self.need(",")?;
        }
    }

    fn block(&mut self) -> Read<Vec<Step>> {
        self.need("{")?;
        let mut out = Vec::new();
        while !self.take("}") {
            out.push(self.step()?);
        }
        Ok(out)
    }

    /// One statement, or the ones in braces.
    fn body(&mut self) -> Read<Vec<Step>> {
        if self.is("{") { self.block() } else { Ok(vec![self.step()?]) }
    }

    fn step(&mut self) -> Read<Step> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return Err(format!("line {}: the code is nested too deeply", self.line()));
        }
        let line = self.line();
        let what = self.what()?;
        self.depth -= 1;
        Ok(Step { line, what })
    }

    fn what(&mut self) -> Read<What> {
        if self.is("{") {
            return self.block().map(What::Block);
        }
        if self.take(";") {
            return Ok(What::Block(Vec::new()));
        }
        if self.take_word("if") {
            self.need("(")?;
            let test = self.value()?;
            self.need(")")?;
            let then = self.body()?;
            let other = if self.take_word("else") { self.body()? } else { Vec::new() };
            return Ok(What::If(test, then, other));
        }
        if self.take_word("for") {
            return self.repeat();
        }
        if matches!(self.peek_word(), Some("while" | "do" | "switch")) {
            return self.wrong("“for” or “if”");
        }
        let what = self.plain()?;
        self.need(";")?;
        Ok(what)
    }

    fn repeat(&mut self) -> Read<What> {
        self.need("(")?;
        let line = self.line();
        let first = if self.is(";") { Vec::new() } else { vec![Step { line, what: self.plain()? }] };
        self.need(";")?;
        let test = if self.is(";") { Expr::Number(1.0, Kind::Bool) } else { self.value()? };
        self.need(";")?;
        let mut next = Vec::new();
        while !self.take(")") {
            next.push(Step { line, what: self.plain()? });
            if !self.is(")") {
                self.need(",")?;
            }
        }
        Ok(What::For(first, test, next, self.body()?))
    }

    /// A statement that ends with a semicolon.
    fn plain(&mut self) -> Read<What> {
        if self.take_word("return") {
            return Ok(What::Return(if self.is(";") { None } else { Some(self.value()?) }));
        }
        if self.take_word("break") {
            return Ok(What::Break);
        }
        if self.take_word("continue") {
            return Ok(What::Continue);
        }
        if self.starts_type() {
            let ty = self.ty()?;
            let mut list = Vec::new();
            loop {
                let name = self.name()?;
                list.push((name, if self.take("=") { Some(self.value()?) } else { None }));
                if !self.take(",") {
                    return Ok(What::Declare(ty, list));
                }
            }
        }
        let one = || Expr::Number(1.0, Kind::Int);
        for (sign, op) in [("++", "+"), ("--", "-")] {
            if self.take(sign) {
                return Ok(What::Assign(self.unary()?, Some(op), one()));
            }
        }
        let target = self.unary()?;
        for (sign, op) in [("=", None), ("+=", Some("+")), ("-=", Some("-")), ("*=", Some("*")), ("/=", Some("/")), ("%=", Some("%"))] {
            if self.take(sign) {
                return Ok(What::Assign(target, op, self.value()?));
            }
        }
        for (sign, op) in [("++", "+"), ("--", "-")] {
            if self.take(sign) {
                return Ok(What::Assign(target, Some(op), one()));
            }
        }
        if matches!(target, Expr::Call(..)) { Ok(What::Run(target)) } else { self.wrong("“=”") }
    }

    fn value(&mut self) -> Read<Expr> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return Err(format!("line {}: the code is nested too deeply", self.line()));
        }
        let test = self.binary(0)?;
        let out = if self.take("?") {
            let yes = self.value()?;
            self.need(":")?;
            Expr::Pick(Box::new([test, yes, self.value()?]))
        } else {
            test
        };
        self.depth -= 1;
        Ok(out)
    }

    fn binary(&mut self, level: usize) -> Read<Expr> {
        let Some(signs) = BINARY.get(level) else { return self.unary() };
        let mut left = self.binary(level + 1)?;
        let mut count = 0;
        while let Some(sign) = signs.iter().find(|s| self.is(s)) {
            self.at += 1;
            self.count(&mut count)?;
            left = Expr::Binary(sign, Box::new(left), Box::new(self.binary(level + 1)?));
        }
        Ok(left)
    }

    fn count(&self, count: &mut usize) -> Read<()> {
        *count += 1;
        if *count > LONGEST { Err(format!("line {}: this is too long; use several steps", self.line())) } else { Ok(()) }
    }

    fn unary(&mut self) -> Read<Expr> {
        let (mut signs, mut count) = (Vec::new(), 0);
        while let Some(sign) = ["-", "+", "!"].into_iter().find(|s| self.is(s)) {
            self.at += 1;
            self.count(&mut count)?;
            signs.push(sign);
        }
        let mut out = self.atom()?;
        loop {
            self.count(&mut count)?;
            if self.take(".") {
                out = Expr::Field(Box::new(out), self.name()?);
            } else if self.take("[") {
                out = Expr::Index(Box::new(out), Box::new(self.value()?));
                self.need("]")?;
            } else {
                break;
            }
        }
        for sign in signs.into_iter().rev().filter(|s| *s != "+") {
            out = Expr::Unary(if sign == "-" { '-' } else { '!' }, Box::new(out));
        }
        Ok(out)
    }

    fn atom(&mut self) -> Read<Expr> {
        if self.take("(") {
            let inner = self.value()?;
            self.need(")")?;
            return Ok(inner);
        }
        if let Some((Token::Number(value, kind), _)) = self.words.get(self.at) {
            let out = Expr::Number(*value, *kind);
            self.at += 1;
            return Ok(out);
        }
        let name = match self.peek_word() {
            Some(_) => self.name()?,
            None => return self.wrong("a value"),
        };
        if !self.take("(") {
            return Ok(match name.as_str() {
                "true" => Expr::Number(1.0, Kind::Bool),
                "false" => Expr::Number(0.0, Kind::Bool),
                _ => Expr::Name(name),
            });
        }
        let mut list = Vec::new();
        while !self.take(")") {
            list.push(self.value()?);
            if !self.is(")") {
                self.need(",")?;
            }
        }
        Ok(Expr::Call(name, list))
    }
}
