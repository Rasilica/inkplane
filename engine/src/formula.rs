//! Calculations a variable takes its value from, such as `{space} * 2` or `if({dark}, #000, #FFF)`.
//!
//! They are kept as the format writes them ([`VarValue::Made`]), so a function only another
//! program knows stays in the file. What can be worked out here is read into a [`Calc`].

use crate::{
    fields::{object, read_value, write_value},
    kiwi::{Value, intern},
    node::{Rgba, VarKind, VarRef, VarValue},
    scene::{is_true, number_text},
};

/// Longest calculation taken in, and how deep it may nest.
const LONGEST: usize = 2_000;
const DEEPEST: usize = 40;
/// Signs before a value bind tighter than any between two.
const TIGHTEST: u8 = 6;

type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, PartialEq)]
pub enum Calc {
    /// A plain value or another variable.
    Is(VarValue),
    Do(Op, Vec<Calc>),
}

/// What is done with values, as the format names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Add,
    Subtract,
    Multiply,
    Divide,
    Equal,
    Differ,
    Less,
    AtMost,
    More,
    AtLeast,
    And,
    Or,
    Not,
    Negate,
    Text,
    Truthy,
    If,
}

/// Name in the format, how it is written, and how tightly it binds. Without a level it is a call.
const OPS: [(Op, &str, &str, Option<u8>); 17] = [
    (Op::Or, "OR", "or", Some(0)),
    (Op::And, "AND", "and", Some(1)),
    (Op::Equal, "EQUALS", "==", Some(2)),
    (Op::Differ, "NOT_EQUAL", "!=", Some(2)),
    (Op::AtMost, "LESS_THAN_OR_EQUAL", "<=", Some(3)),
    (Op::AtLeast, "GREATER_THAN_OR_EQUAL", ">=", Some(3)),
    (Op::Less, "LESS_THAN", "<", Some(3)),
    (Op::More, "GREATER_THAN", ">", Some(3)),
    (Op::Add, "ADDITION", "+", Some(4)),
    (Op::Subtract, "SUBTRACTION", "-", Some(4)),
    (Op::Multiply, "MULTIPLY", "*", Some(5)),
    (Op::Divide, "DIVIDE", "/", Some(5)),
    (Op::Not, "NOT", "not", Some(TIGHTEST)),
    (Op::Negate, "NEGATE", "-", Some(TIGHTEST)),
    (Op::Text, "STRINGIFY", "text", None),
    (Op::Truthy, "IS_TRUTHY", "truthy", None),
    (Op::If, "TERNARY", "if", None),
];

impl Op {
    fn entry(self) -> &'static (Op, &'static str, &'static str, Option<u8>) {
        OPS.iter().find(|entry| entry.0 == self).expect("every operation is listed")
    }

    /// Kind of the result for these kinds of values, or what the operation needs.
    fn gives(self, kinds: &[VarKind]) -> Result<VarKind> {
        use VarKind::{Boolean, Color, Float, String};
        let found = match (self, kinds) {
            (Op::Add | Op::Subtract | Op::Multiply | Op::Divide, [Float, Float]) | (Op::Negate, [Float]) => Some(Float),
            (Op::Add, [a, b]) if (*a == String || *b == String) && *a != Color && *b != Color => Some(String),
            (Op::Equal | Op::Differ, [a, b]) if a == b && *a != Color => Some(Boolean),
            (Op::Less | Op::AtMost | Op::More | Op::AtLeast, [Float, Float]) => Some(Boolean),
            (Op::And | Op::Or, [Boolean, Boolean]) | (Op::Not, [Boolean]) => Some(Boolean),
            (Op::Text, [one]) if *one != Color => Some(String),
            (Op::Truthy, [one]) if *one != Color => Some(Boolean),
            (Op::If, [Boolean, a, b]) if a == b => Some(*a),
            _ => None,
        };
        found.ok_or_else(|| {
            let needs = match self {
                Op::Add => "numbers or text",
                Op::Equal | Op::Differ => "two numbers, two texts or two yes or no values",
                Op::And | Op::Or | Op::Not => "yes or no values",
                Op::Text | Op::Truthy => "one number, text, or yes or no value",
                Op::If => "a yes or no value and two values of the same kind",
                _ => "numbers",
            };
            format!("“{}” needs {needs}", self.entry().2)
        })
    }

    fn apply(self, given: &[VarValue]) -> Result<VarValue> {
        use VarValue::{Boolean, Float, String};
        Ok(match (self, given) {
            (Op::Add, [Float(a), Float(b)]) => Float(a + b),
            (Op::Add, [a, b]) => String(format!("{}{}", words(a), words(b)).into()),
            (Op::Subtract, [Float(a), Float(b)]) => Float(a - b),
            (Op::Multiply, [Float(a), Float(b)]) => Float(a * b),
            (Op::Divide, [_, Float(b)]) if *b == 0.0 => return Err("a number cannot be divided by zero".into()),
            (Op::Divide, [Float(a), Float(b)]) => Float(a / b),
            (Op::Negate, [Float(a)]) => Float(-a),
            (Op::Equal, [a, b]) => Boolean(a == b),
            (Op::Differ, [a, b]) => Boolean(a != b),
            (Op::Less, [Float(a), Float(b)]) => Boolean(a < b),
            (Op::AtMost, [Float(a), Float(b)]) => Boolean(a <= b),
            (Op::More, [Float(a), Float(b)]) => Boolean(a > b),
            (Op::AtLeast, [Float(a), Float(b)]) => Boolean(a >= b),
            (Op::And, [Boolean(a), Boolean(b)]) => Boolean(*a && *b),
            (Op::Or, [Boolean(a), Boolean(b)]) => Boolean(*a || *b),
            (Op::Not, [Boolean(a)]) => Boolean(!a),
            (Op::Text, [a]) => String(words(a).into()),
            (Op::Truthy, [a]) => Boolean(is_true(a).unwrap_or_default()),
            (Op::If, [Boolean(yes), a, b]) => if *yes { a.clone() } else { b.clone() },
            _ => return Err("the calculation does not fit its values".into()),
        })
    }
}

fn words(value: &VarValue) -> String {
    match value {
        VarValue::Float(n) => number_text(*n),
        VarValue::Boolean(on) => on.to_string(),
        VarValue::String(text) => text.to_string(),
        _ => String::new(),
    }
}

/// Kind of a plain value.
fn kind_of(value: &VarValue) -> Option<VarKind> {
    match value {
        VarValue::Float(_) => Some(VarKind::Float),
        VarValue::Color(_) => Some(VarKind::Color),
        VarValue::String(_) => Some(VarKind::String),
        VarValue::Boolean(_) => Some(VarKind::Boolean),
        VarValue::Alias(_) | VarValue::Made(_) => None,
    }
}

impl Calc {
    /// The calculation in the data of a variable, when every part of it is known here.
    pub fn read(data: &Value) -> Option<Self> {
        Self::read_part(data, 0)
    }

    fn read_part(data: &Value, depth: usize) -> Option<Self> {
        let VarValue::Made(_) = read_value(data)? else { return read_value(data).map(Calc::Is) };
        let made = data.get("value")?.get("expressionValue")?;
        let name = match made.get("expressionFunction")? {
            Value::Enum(name) => *name,
            _ => return None,
        };
        let op = OPS.iter().find(|(_, wire, ..)| *wire == name)?.0;
        let Value::Array(parts) = made.get("expressionArguments")? else { return None };
        if depth > DEEPEST {
            return None;
        }
        Some(Calc::Do(op, parts.iter().map(|part| Self::read_part(part, depth + 1)).collect::<Option<_>>()?))
    }

    /// Data as the format holds it. `kind` tells the kind of a variable.
    pub fn write(&self, kind: &dyn Fn(&VarRef) -> VarKind) -> Value {
        match self {
            Calc::Is(value) => {
                let kind = match value {
                    VarValue::Alias(var) => kind(var),
                    value => kind_of(value).unwrap_or_default(),
                };
                write_value(value, kind)
            }
            Calc::Do(op, parts) => {
                let parts = parts.iter().map(|part| part.write(kind)).collect();
                let made = object([("expressionFunction", Value::Enum(intern(op.entry().1))), ("expressionArguments", Value::Array(parts))]);
                let result = self.kind(kind).unwrap_or_default();
                object([
                    ("value", object([("expressionValue", made)])),
                    ("dataType", Value::Enum(intern("EXPRESSION"))),
                    ("resolvedDataType", Value::Enum(intern(result.wire()))),
                ])
            }
        }
    }

    /// Kind of the result, or why the parts do not go together.
    pub fn kind(&self, of: &dyn Fn(&VarRef) -> VarKind) -> Result<VarKind> {
        match self {
            Calc::Is(VarValue::Alias(var)) => Ok(of(var)),
            Calc::Is(value) => Ok(kind_of(value).unwrap_or_default()),
            Calc::Do(op, parts) => op.gives(&parts.iter().map(|part| part.kind(of)).collect::<Result<Vec<_>>>()?),
        }
    }

    /// Variables the calculation takes values from.
    pub fn uses(&self, out: &mut Vec<VarRef>) {
        match self {
            Calc::Is(VarValue::Alias(var)) => out.push(var.clone()),
            Calc::Is(_) => {}
            Calc::Do(_, parts) => parts.iter().for_each(|part| part.uses(out)),
        }
    }

    pub fn work_out(&self, get: &mut dyn FnMut(&VarRef) -> Option<VarValue>) -> Result<VarValue> {
        let value = match self {
            Calc::Is(VarValue::Alias(var)) => get(var).ok_or("a variable of the calculation has no value")?,
            Calc::Is(value) => value.clone(),
            Calc::Do(op, parts) => {
                let given = parts.iter().map(|part| part.work_out(get)).collect::<Result<Vec<_>>>()?;
                op.apply(&given)?
            }
        };
        match value {
            VarValue::Float(n) if !n.is_finite() => Err("the result of the calculation is too large".into()),
            value => Ok(value),
        }
    }

    /// The calculation as a person writes it. `name` gives what stands between the braces.
    pub fn show(&self, name: &dyn Fn(&VarRef) -> String) -> String {
        self.show_in(name, 0)
    }

    fn show_in(&self, name: &dyn Fn(&VarRef) -> String, around: u8) -> String {
        let (op, parts) = match self {
            Calc::Is(VarValue::Alias(var)) => return format!("{{{}}}", name(var)),
            Calc::Is(VarValue::String(text)) => return format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")),
            Calc::Is(VarValue::Color(color)) => return crate::api::show_color(*color),
            Calc::Is(VarValue::Float(n)) => return n.to_string(),
            Calc::Is(value) => return words(value),
            Calc::Do(op, parts) => (*op, parts),
        };
        let (_, _, sign, level) = op.entry();
        let Some(level) = *level else {
            let parts: Vec<_> = parts.iter().map(|part| part.show_in(name, 0)).collect();
            return format!("{sign}({})", parts.join(", "));
        };
        let text = match &parts[..] {
            [one] if op == Op::Negate => format!("-{}", one.show_in(name, TIGHTEST)),
            [one] => format!("{sign} {}", one.show_in(name, TIGHTEST)),
            // The right side keeps its braces at the same level: `a - (b - c)`.
            [a, b] => {
                let left = level + u8::from(is_single(level));
                format!("{} {sign} {}", a.show_in(name, left), b.show_in(name, level + 1))
            }
            _ => return String::new(),
        };
        if level < around { format!("({text})") } else { text }
    }

    /// Read what a person wrote. `find` gives the variable a name between braces stands for.
    pub fn parse(text: &str, find: &dyn Fn(&str) -> Result<VarRef>) -> Result<Self> {
        if text.len() > LONGEST {
            return Err("the calculation is too long".into());
        }
        let mut parser = Parser { rest: text, find, depth: 0 };
        let calc = parser.between(0)?;
        match parser.rest.trim_start().chars().next() {
            None => Ok(calc),
            Some(other) => Err(format!("“{other}” was not expected in the calculation")),
        }
    }
}

/// Whether operations of a level cannot follow one another, as in `a < b < c`.
fn is_single(level: u8) -> bool {
    matches!(level, 2 | 3)
}

fn missing(sign: char) -> String {
    format!("a “{sign}” is missing in the calculation")
}

struct Parser<'a> {
    rest: &'a str,
    find: &'a dyn Fn(&str) -> Result<VarRef>,
    depth: usize,
}

impl<'a> Parser<'a> {
    /// Take a sign or a word. A word ends where its letters do.
    fn take(&mut self, wanted: &str) -> bool {
        let rest = self.rest.trim_start();
        let Some(after) = rest.get(..wanted.len()).filter(|t| t.eq_ignore_ascii_case(wanted)).map(|_| &rest[wanted.len()..]) else { return false };
        if wanted.ends_with(|c: char| c.is_alphabetic()) && after.starts_with(|c: char| c.is_alphanumeric() || c == '_') {
            return false;
        }
        self.rest = after;
        true
    }

    fn operator(&mut self, level: u8) -> Option<Op> {
        let of_level = OPS.iter().filter(|(.., l)| *l == Some(level));
        let also = |op| match op { Op::And => "&&", Op::Or => "||", _ => "" };
        of_level.map(|entry| (entry.0, entry.2)).find(|(op, sign)| self.take(sign) || !also(*op).is_empty() && self.take(also(*op))).map(|f| f.0)
    }

    fn between(&mut self, level: u8) -> Result<Calc> {
        if level == TIGHTEST {
            return self.before();
        }
        self.depth += 1;
        if self.depth > DEEPEST * usize::from(TIGHTEST) {
            return Err("the calculation is nested too deeply".into());
        }
        let mut left = self.between(level + 1)?;
        while let Some(op) = self.operator(level) {
            left = Calc::Do(op, vec![left, self.between(level + 1)?]);
            if is_single(level) && self.operator(level).is_some() {
                return Err("comparisons cannot follow one another; join them with “and”".into());
            }
        }
        self.depth -= 1;
        Ok(left)
    }

    fn before(&mut self) -> Result<Calc> {
        let op = match () {
            () if self.take("-") => Op::Negate,
            () if self.take("not") || self.take("!") => Op::Not,
            () => return self.one(),
        };
        self.depth += 1;
        if self.depth > DEEPEST {
            return Err("the calculation is nested too deeply".into());
        }
        let inner = self.before()?;
        self.depth -= 1;
        Ok(match (op, inner) {
            (Op::Negate, Calc::Is(VarValue::Float(n))) => Calc::Is(VarValue::Float(-n)),
            (op, inner) => Calc::Do(op, vec![inner]),
        })
    }

    fn one(&mut self) -> Result<Calc> {
        for (op, _, name, level) in OPS {
            if level.is_none() && self.take(name) {
                return self.call(op, name);
            }
        }
        for (word, value) in [("true", true), ("false", false)] {
            if self.take(word) {
                return Ok(Calc::Is(VarValue::Boolean(value)));
            }
        }
        if self.take("(") {
            let inner = self.between(0)?;
            return if self.take(")") { Ok(inner) } else { Err(missing(')')) };
        }
        let rest = self.rest.trim_start();
        match rest.chars().next() {
            Some('{') => {
                let end = rest.find('}').ok_or_else(|| missing('}'))?;
                self.rest = &rest[end + 1..];
                Ok(Calc::Is(VarValue::Alias((self.find)(rest[1..end].trim())?)))
            }
            Some('"') => self.quoted(&rest[1..]),
            Some('#') => {
                let end = rest[1..].find(|c: char| !c.is_ascii_alphanumeric()).map_or(rest.len(), |at| at + 1);
                self.rest = &rest[end..];
                let color: Rgba = crate::api::hex(&rest[..end]).ok_or_else(|| format!("“{}” is not a color", &rest[..end]))?;
                Ok(Calc::Is(VarValue::Color(color)))
            }
            Some(c) if c.is_ascii_digit() || c == '.' => {
                let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len());
                self.rest = &rest[end..];
                let number: f32 = rest[..end].parse().map_err(|_| format!("“{}” is not a number", &rest[..end]))?;
                Ok(Calc::Is(VarValue::Float(number)))
            }
            Some(_) => {
                let end = rest.char_indices().find(|(at, c)| *at > 0 && !c.is_alphanumeric() && *c != '_').map_or(rest.len(), |f| f.0);
                Err(format!("“{}” is not known in a calculation; write a variable between braces and text in quotes", &rest[..end]))
            }
            None => Err("the calculation ends too early".into()),
        }
    }

    fn call(&mut self, op: Op, name: &str) -> Result<Calc> {
        let wrong = || format!("“{name}” takes its values in parentheses, with commas between them");
        if !self.take("(") {
            return Err(wrong());
        }
        let mut parts = vec![self.between(0)?];
        while self.take(",") {
            parts.push(self.between(0)?);
        }
        if self.take(")") { Ok(Calc::Do(op, parts)) } else { Err(wrong()) }
    }

    fn quoted(&mut self, rest: &'a str) -> Result<Calc> {
        let (mut out, mut letters) = (String::new(), rest.char_indices());
        while let Some((at, letter)) = letters.next() {
            match letter {
                '"' => {
                    self.rest = &rest[at + 1..];
                    return Ok(Calc::Is(VarValue::String(out.into())));
                }
                '\\' => out.extend(letters.next().map(|(_, c)| if c == 'n' { '\n' } else { c })),
                letter => out.push(letter),
            }
        }
        Err(missing('"'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::Id;

    const NAMES: [(&str, VarValue); 4] =
        [("space", VarValue::Float(8.0)), ("dark", VarValue::Boolean(true)), ("ink", VarValue::Color(Rgba::BLACK)), ("zero", VarValue::Float(0.0))];

    fn find(name: &str) -> Result<VarRef> {
        let at = NAMES.iter().position(|(n, _)| *n == name).ok_or_else(|| format!("no {name}"))?;
        Ok(VarRef::Id(Id::new(1, at as u32)))
    }

    fn at(var: &VarRef) -> usize {
        let VarRef::Id(id) = var else { panic!("ids only") };
        id.local as usize
    }

    fn kind(var: &VarRef) -> VarKind {
        kind_of(&NAMES[at(var)].1).unwrap()
    }

    fn work(text: &str) -> Result<VarValue> {
        let calc = Calc::parse(text, &find)?;
        calc.kind(&kind)?;
        // What is written and read back, as text and as data, is the same calculation.
        let shown = calc.show(&|var| NAMES[at(var)].0.to_owned());
        assert_eq!(Calc::parse(&shown, &find).as_ref(), Ok(&calc), "{shown}");
        assert_eq!(Calc::read(&calc.write(&kind)).as_ref(), Some(&calc), "{shown}");
        calc.work_out(&mut |var| Some(NAMES[at(var)].1.clone()))
    }

    #[test]
    fn numbers_words_and_choices_are_worked_out() {
        for (text, value) in [
            ("{space} * 2 + 1", 17.0), ("1 + 2 * 3", 7.0), ("(1 + 2) * 3", 9.0), ("10 - 4 - 3", 3.0), ("10 - (4 - 3)", 9.0), ("-{space} / 4", -2.0),
            ("--2", 2.0), ("if({dark} and not (1 > 2), 3, 4)", 3.0), ("if({space} >= 9 || false, 3, 4)", 4.0), (".5*4", 2.0),
        ] {
            assert_eq!(work(text), Ok(VarValue::Float(value)), "{text}");
        }
        assert_eq!(work("\"폭 \\\"\" + {space} + \"px\""), Ok(VarValue::String("폭 \"8px".into())));
        assert_eq!(work("text(1.5) == \"1.50\""), Ok(VarValue::Boolean(true)));
        assert_eq!(work("truthy(\"off\") != true"), Ok(VarValue::Boolean(true)));
        assert_eq!(work("IF({dark}, {ink}, #fff)"), Ok(VarValue::Color(Rgba::BLACK)));
    }

    #[test]
    fn mistakes_are_explained() {
        for (text, error) in [
            ("", "ends too early"), ("1 +", "ends too early"), ("1 2", "“2” was not expected"), ("(1", "“)” is missing"), ("{space", "“}” is missing"),
            ("\"a", "“\"” is missing"), ("space", "between braces"), ("{none}", "no none"), ("#12", "is not a color"), ("1.2.3", "is not a number"),
            ("1 < 2 < 3", "cannot follow one another"), ("1 + true", "“+” needs numbers or text"), ("{ink} + 1", "needs numbers"), ("if(1, 2, 3)", "“if” needs"),
            ("if 1", "in parentheses"), ("text()", "is not known"), ("1 / {zero}", "divided by zero"), ("{ink} == {ink}", "“==” needs"),
        ] {
            let said = work(text).unwrap_err();
            assert!(said.contains(error), "{text}: {said}");
        }
        assert!(work(&"(".repeat(1_000)).unwrap_err().contains("nested"));
        assert!(work(&"-".repeat(1_900)).unwrap_err().contains("nested"));
        assert!(work(&"1+".repeat(2_000)).unwrap_err().contains("too long"));
    }
}
