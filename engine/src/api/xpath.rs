//! XPath 1.0 over the layers of a document: elements are layers named by their kind, attributes
//! are the properties `get_node` shows. Namespaces, comments and variables do not exist here.

use super::{create::internal, read};
use crate::{doc::Result, edit::Editor, id::Id};
use rustc_hash::FxHashSet;
use serde_json::Value;
use std::iter::once;

/// Longest path taken in, and how deep expressions may nest.
const LONGEST: usize = 4000;
const DEEPEST: usize = 60;
/// Steps of work one path may take, so that a slow one ends with a message.
const EFFORT: usize = 20_000_000;

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Name(String),
    Number(f64),
    Text(String),
    Sign(&'static str),
}

const SIGNS: [&str; 22] = ["//", "::", "..", "!=", "<=", ">=", "/", "(", ")", "[", "]", "@", ",", "|", "+", "-", "=", "<", ">", "*", ".", "$"];

fn tokens(text: &str) -> Result<Vec<Token>> {
    let mut out = Vec::new();
    let mut rest = text.trim_start();
    while let Some(first) = rest.chars().next() {
        let taken = if first == '"' || first == '\'' {
            let end = rest[1..].find(first).ok_or("the XPath has a quote that does not end")?;
            out.push(Token::Text(rest[1..=end].into()));
            end + 2
        } else if first.is_ascii_digit() || (first == '.' && rest[1..].starts_with(|c: char| c.is_ascii_digit())) {
            let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
            out.push(Token::Number(rest[..end].parse().map_err(|_| format!("`{}` is not a number", &rest[..end]))?));
            end
        } else if first.is_alphabetic() || first == '_' {
            let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-')).unwrap_or(rest.len());
            out.push(Token::Name(rest[..end].into()));
            end
        } else {
            let sign = SIGNS.into_iter().find(|s| rest.starts_with(s)).ok_or_else(|| format!("the XPath cannot have “{first}”"))?;
            out.push(Token::Sign(sign));
            sign.len()
        };
        rest = rest[taken..].trim_start();
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Axis {
    Child,
    Descendant,
    DescendantOrSelf,
    Parent,
    Ancestor,
    AncestorOrSelf,
    Itself,
    Following,
    Preceding,
    Attribute,
}

fn axis(name: &str) -> Option<Axis> {
    Some(match name {
        "child" => Axis::Child,
        "descendant" => Axis::Descendant,
        "descendant-or-self" => Axis::DescendantOrSelf,
        "parent" => Axis::Parent,
        "ancestor" => Axis::Ancestor,
        "ancestor-or-self" => Axis::AncestorOrSelf,
        "self" => Axis::Itself,
        "following-sibling" => Axis::Following,
        "preceding-sibling" => Axis::Preceding,
        "attribute" => Axis::Attribute,
        _ => return None,
    })
}

#[derive(Debug, Clone)]
struct Step {
    axis: Axis,
    /// None takes everything, as `*` and `node()` do.
    name: Option<String>,
    tests: Vec<Expr>,
}

#[derive(Debug, Clone)]
enum Expr {
    Number(f64),
    Text(String),
    Path { absolute: bool, start: Option<Box<Expr>>, tests: Vec<Expr>, steps: Vec<Step> },
    Call(String, Vec<Expr>),
    Two(&'static str, Box<Expr>, Box<Expr>),
    Minus(Box<Expr>),
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
}

/// Operators from the weakest to the strongest.
const LEVELS: [&[&str]; 6] = [&["or"], &["and"], &["=", "!="], &["<", "<=", ">", ">="], &["+", "-"], &["*", "div", "mod"]];

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn is(&self, sign: &str) -> bool {
        matches!(self.peek(), Some(Token::Sign(s)) if *s == sign)
    }

    fn take(&mut self, sign: &str) -> bool {
        let found = self.is(sign);
        self.at += usize::from(found);
        found
    }

    fn need(&mut self, sign: &str) -> Result<()> {
        if self.take(sign) { Ok(()) } else { Err(format!("the XPath needs “{sign}” {}", self.place())) }
    }

    fn place(&self) -> String {
        match self.peek() {
            Some(Token::Name(name)) => format!("before `{name}`"),
            Some(Token::Number(n)) => format!("before {n}"),
            Some(Token::Text(text)) => format!("before '{text}'"),
            Some(Token::Sign(sign)) => format!("before `{sign}`"),
            None => "at the end".into(),
        }
    }

    fn operator(&mut self, level: usize) -> Option<&'static str> {
        let now = match self.peek()? {
            Token::Sign(sign) => sign,
            Token::Name(name) => name.as_str(),
            _ => return None,
        };
        let found = LEVELS[level].iter().find(|op| **op == now).copied()?;
        self.at += 1;
        Some(found)
    }

    fn expression(&mut self, level: usize) -> Result<Expr> {
        self.depth += 1;
        if self.depth > DEEPEST * LEVELS.len() {
            return Err("the XPath is nested too deeply".into());
        }
        let out = if level == LEVELS.len() { self.unary() } else { self.chain(level) };
        self.depth -= 1;
        out
    }

    fn chain(&mut self, level: usize) -> Result<Expr> {
        let mut left = self.expression(level + 1)?;
        while let Some(op) = self.operator(level) {
            left = Expr::Two(op, Box::new(left), Box::new(self.expression(level + 1)?));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr> {
        if self.take("-") {
            return Ok(Expr::Minus(Box::new(self.expression(LEVELS.len())?)));
        }
        let mut left = self.path()?;
        while self.take("|") {
            left = Expr::Two("|", Box::new(left), Box::new(self.path()?));
        }
        Ok(left)
    }

    fn path(&mut self) -> Result<Expr> {
        let start = match self.peek().cloned() {
            Some(Token::Number(n)) => Some(Expr::Number(n)),
            Some(Token::Text(text)) => Some(Expr::Text(text)),
            Some(Token::Sign("(")) => {
                self.at += 1;
                let inner = self.expression(0)?;
                self.need(")")?;
                return self.after(inner);
            }
            Some(Token::Name(name)) if self.tokens.get(self.at + 1) == Some(&Token::Sign("(")) && !matches!(name.as_str(), "node" | "text") => {
                self.at += 2;
                let mut given = Vec::new();
                while !self.take(")") {
                    if !given.is_empty() {
                        self.need(",")?;
                    }
                    given.push(self.expression(0)?);
                }
                return self.after(Expr::Call(name, given));
            }
            _ => None,
        };
        if let Some(start) = start {
            self.at += 1;
            return Ok(start);
        }
        let absolute = self.is("/") || self.is("//");
        let mut steps = Vec::new();
        if self.take("//") {
            steps.push(Step { axis: Axis::DescendantOrSelf, name: None, tests: Vec::new() });
        } else if self.take("/") && !self.starts_step() {
            return Ok(Expr::Path { absolute, start: None, tests: Vec::new(), steps });
        }
        self.steps(&mut steps)?;
        Ok(Expr::Path { absolute, start: None, tests: Vec::new(), steps })
    }

    /// Predicates and steps after a call or parentheses.
    fn after(&mut self, start: Expr) -> Result<Expr> {
        let tests = self.tests()?;
        let mut steps = Vec::new();
        if self.is("/") || self.is("//") {
            if self.take("//") {
                steps.push(Step { axis: Axis::DescendantOrSelf, name: None, tests: Vec::new() });
            } else {
                self.take("/");
            }
            self.steps(&mut steps)?;
        }
        if tests.is_empty() && steps.is_empty() {
            return Ok(start);
        }
        Ok(Expr::Path { absolute: false, start: Some(Box::new(start)), tests, steps })
    }

    fn starts_step(&self) -> bool {
        matches!(self.peek(), Some(Token::Name(_) | Token::Sign("*" | "@" | "." | "..")))
    }

    fn steps(&mut self, out: &mut Vec<Step>) -> Result<()> {
        loop {
            let step = self.step()?;
            out.push(step);
            if self.take("//") {
                out.push(Step { axis: Axis::DescendantOrSelf, name: None, tests: Vec::new() });
            } else if !self.take("/") {
                return Ok(());
            }
        }
    }

    fn step(&mut self) -> Result<Step> {
        for (sign, axis) in [("..", Axis::Parent), (".", Axis::Itself)] {
            if self.take(sign) {
                return Ok(Step { axis, name: None, tests: self.tests()? });
            }
        }
        let mut along = if self.take("@") { Axis::Attribute } else { Axis::Child };
        if let (Some(Token::Name(name)), Some(Token::Sign("::"))) = (self.peek().cloned(), self.tokens.get(self.at + 1)) {
            along = axis(&name).ok_or_else(|| format!("the XPath has no axis “{name}”"))?;
            self.at += 2;
        }
        let name = match self.peek().cloned() {
            Some(Token::Sign("*")) => None,
            Some(Token::Name(name)) if self.tokens.get(self.at + 1) == Some(&Token::Sign("(")) => {
                if name != "node" || self.tokens.get(self.at + 2) != Some(&Token::Sign(")")) {
                    return Err(format!("the XPath cannot use {name}() as a step; the characters of a text are @characters"));
                }
                self.at += 2;
                None
            }
            Some(Token::Name(name)) => Some(name),
            _ => return Err(format!("the XPath needs a layer kind or * {}", self.place())),
        };
        self.at += 1;
        Ok(Step { axis: along, name, tests: self.tests()? })
    }

    fn tests(&mut self) -> Result<Vec<Expr>> {
        let mut out = Vec::new();
        while self.take("[") {
            out.push(self.expression(0)?);
            self.need("]")?;
        }
        Ok(out)
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Item {
    Layer(Id),
    /// A property with its name.
    Attribute(Id, String, Value),
}

#[derive(Debug, Clone)]
enum Found {
    Items(Vec<Item>),
    Number(f64),
    Text(String),
    Bool(bool),
}

/// The item an expression is worked out for.
struct Here<'a> {
    item: &'a Item,
    position: usize,
    last: usize,
}

struct Search<'a> {
    ed: &'a mut Editor,
    root: Id,
    left: usize,
}

fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn to_number(text: &str) -> f64 {
    text.trim().parse().unwrap_or(f64::NAN)
}

fn show(n: f64) -> String {
    if n.is_nan() { "NaN".into() } else { n.to_string() }
}

fn compare(op: &str, a: f64, b: f64) -> bool {
    match op {
        "=" => a == b,
        "!=" => a != b,
        "<" => a < b,
        "<=" => a <= b,
        ">" => a > b,
        _ => a >= b,
    }
}

impl Search<'_> {
    fn work(&mut self, amount: usize) -> Result<()> {
        self.left = self.left.checked_sub(amount.max(1)).ok_or("the XPath takes too long; make it narrower")?;
        Ok(())
    }

    fn children(&mut self, id: Id) -> Vec<Id> {
        let mut out = self.ed.scene.children(&self.ed.doc, id);
        if id == Id::ROOT {
            out.retain(|c| self.ed.doc.get(*c).is_some_and(|p| !internal(p)));
        }
        out
    }

    fn parent(&mut self, id: Id) -> Option<Id> {
        if id == self.root { None } else { self.ed.scene.parent(&self.ed.doc, id) }
    }

    fn below(&mut self, id: Id, out: &mut Vec<Id>) -> Result<()> {
        let mut stack: Vec<Id> = self.children(id).into_iter().rev().collect();
        while let Some(id) = stack.pop() {
            self.work(1)?;
            out.push(id);
            stack.extend(self.children(id).into_iter().rev());
        }
        Ok(())
    }

    fn siblings(&mut self, id: Id, after: bool) -> Vec<Id> {
        let Some(parent) = self.parent(id) else { return Vec::new() };
        let all = self.children(parent);
        let at = all.iter().position(|c| *c == id).unwrap_or(0);
        if after { all[at + 1..].to_vec() } else { all[..at].iter().rev().copied().collect() }
    }

    fn attributes(&mut self, id: Id, name: Option<&str>) -> Vec<Item> {
        let Some(Value::Object(all)) = read::node(&self.ed.doc, &mut self.ed.scene, id, read::Detail::Full) else { return Vec::new() };
        match name {
            Some(name) => {
                let key = if name == "text" { "characters" } else { name };
                let value = all.get(key).cloned().or_else(|| match key {
                    // Defaults are left out of what is shown.
                    "visible" => Some(true.into()),
                    "locked" => Some(false.into()),
                    "opacity" => Some(1.into()),
                    "rotation" | "cornerRadius" => Some(0.into()),
                    _ => None,
                });
                value.map(|v| Item::Attribute(id, name.into(), v)).into_iter().collect()
            }
            None => all.into_iter().map(|(k, v)| Item::Attribute(id, k, v)).collect(),
        }
    }

    fn name(&mut self, item: &Item) -> String {
        match item {
            Item::Attribute(_, name, _) => name.clone(),
            Item::Layer(id) if *id == self.root => String::new(),
            Item::Layer(id) => self.ed.scene.node(&self.ed.doc, *id).map_or_else(String::new, |n| read::type_name(&n).into()),
        }
    }

    /// The characters of a layer and of everything in it.
    fn string(&mut self, item: &Item) -> Result<String> {
        let id = match item {
            Item::Attribute(_, _, value) => return Ok(plain(value)),
            Item::Layer(id) => *id,
        };
        let mut inside = vec![id];
        self.below(id, &mut inside)?;
        let texts = inside.into_iter().filter_map(|id| self.ed.scene.node(&self.ed.doc, id)?.text().map(|t| t.characters.to_string()));
        Ok(texts.collect())
    }

    fn step(&mut self, from: &Item, step: &Step) -> Result<Vec<Item>> {
        let Item::Layer(id) = from else {
            return Ok(match (step.axis, from) {
                (Axis::Itself, _) if step.name.is_none() => vec![from.clone()],
                (Axis::Parent, Item::Attribute(id, ..)) => vec![Item::Layer(*id)],
                _ => Vec::new(),
            });
        };
        let id = *id;
        let mut layers = Vec::new();
        match step.axis {
            Axis::Attribute => layers.clear(),
            Axis::Child => layers = self.children(id),
            Axis::Descendant => self.below(id, &mut layers)?,
            Axis::DescendantOrSelf => {
                layers.push(id);
                self.below(id, &mut layers)?;
            }
            Axis::Parent => layers.extend(self.parent(id)),
            Axis::Ancestor | Axis::AncestorOrSelf => {
                let mut at = if step.axis == Axis::Ancestor { self.parent(id) } else { Some(id) };
                while let Some(id) = at {
                    layers.push(id);
                    at = self.parent(id);
                }
            }
            Axis::Itself => layers.push(id),
            Axis::Following => layers = self.siblings(id, true),
            Axis::Preceding => layers = self.siblings(id, false),
        }
        self.work(layers.len())?;
        let mut found: Vec<Item> = if step.axis == Axis::Attribute {
            self.attributes(id, step.name.as_deref())
        } else {
            layers.into_iter().map(Item::Layer).collect()
        };
        if let Some(name) = step.name.as_ref().filter(|_| step.axis != Axis::Attribute) {
            found.retain(|item| self.name(item) == *name);
        }
        self.keep(found, &step.tests)
    }

    fn keep(&mut self, mut found: Vec<Item>, tests: &[Expr]) -> Result<Vec<Item>> {
        for test in tests {
            let last = found.len();
            let mut kept = Vec::new();
            for (index, item) in found.into_iter().enumerate() {
                let holds = match self.eval(test, &Here { item: &item, position: index + 1, last })? {
                    Found::Number(n) => n == (index + 1) as f64,
                    other => truth(&other),
                };
                if holds {
                    kept.push(item);
                }
            }
            found = kept;
        }
        Ok(found)
    }

    fn walk(&mut self, mut from: Vec<Item>, steps: &[Step]) -> Result<Vec<Item>> {
        for step in steps {
            let mut next = Vec::new();
            let mut seen: FxHashSet<Id> = FxHashSet::default();
            for item in &from {
                for found in self.step(item, step)? {
                    // An attribute is reached from its layer alone.
                    if !matches!(&found, Item::Layer(id) if !seen.insert(*id)) {
                        next.push(found);
                    }
                }
            }
            from = next;
        }
        Ok(from)
    }

    fn eval(&mut self, expr: &Expr, here: &Here) -> Result<Found> {
        self.work(1)?;
        Ok(match expr {
            Expr::Number(n) => Found::Number(*n),
            Expr::Text(text) => Found::Text(text.clone()),
            Expr::Minus(inner) => {
                let value = self.eval(inner, here)?;
                Found::Number(-self.number(&value)?)
            }
            Expr::Path { absolute, start, tests, steps } => {
                let from = match start {
                    Some(start) => match self.eval(start, here)? {
                        Found::Items(items) => self.keep(items, tests)?,
                        _ => return Err("the XPath takes a step from something that is no layer".into()),
                    },
                    None if *absolute => vec![Item::Layer(self.root)],
                    None => vec![here.item.clone()],
                };
                Found::Items(self.walk(from, steps)?)
            }
            Expr::Two(op, left, right) => self.two(op, left, right, here)?,
            Expr::Call(name, given) => self.call(name, given, here)?,
        })
    }

    fn two(&mut self, op: &str, left: &Expr, right: &Expr, here: &Here) -> Result<Found> {
        let a = self.eval(left, here)?;
        if matches!(op, "and" | "or") {
            let first = truth(&a);
            return Ok(Found::Bool(if first == (op == "or") { first } else { truth(&self.eval(right, here)?) }));
        }
        let b = self.eval(right, here)?;
        if op == "|" {
            let (Found::Items(mut a), Found::Items(b)) = (a, b) else { return Err("| joins layers only".into()) };
            for item in b {
                if !a.contains(&item) {
                    a.push(item);
                }
            }
            return Ok(Found::Items(a));
        }
        if matches!(op, "=" | "!=" | "<" | "<=" | ">" | ">=") {
            return self.compare(op, &a, &b).map(Found::Bool);
        }
        let (a, b) = (self.number(&a)?, self.number(&b)?);
        Ok(Found::Number(match op {
            "+" => a + b,
            "-" => a - b,
            "*" => a * b,
            "div" => a / b,
            _ => a % b,
        }))
    }

    /// Several items compare as true when one of them does.
    fn compare(&mut self, op: &str, a: &Found, b: &Found) -> Result<bool> {
        if let Found::Items(items) = a {
            if matches!(b, Found::Bool(_)) && !items.iter().any(|i| matches!(i, Item::Attribute(..))) {
                return Ok(compare(op, f64::from(u8::from(!items.is_empty())), self.number(b)?));
            }
            for item in items {
                let text = Found::Text(self.string(item)?);
                if self.compare(op, &text, b)? {
                    return Ok(true);
                }
            }
            return Ok(false);
        }
        if matches!(b, Found::Items(_)) {
            let turned = match op {
                "<" => ">",
                "<=" => ">=",
                ">" => "<",
                ">=" => "<=",
                same => same,
            };
            return self.compare(turned, b, a);
        }
        let texts = matches!((a, b), (Found::Text(_), Found::Text(_)));
        if texts && matches!(op, "=" | "!=") {
            return Ok((self.text(a)? == self.text(b)?) == (op == "="));
        }
        // A property such as `locked` is written as text.
        if let (Found::Text(text), Found::Bool(on)) | (Found::Bool(on), Found::Text(text)) = (a, b) {
            return Ok(((text == "true") == *on) == (op == "="));
        }
        Ok(compare(op, self.number(a)?, self.number(b)?))
    }

    fn number(&mut self, value: &Found) -> Result<f64> {
        Ok(match value {
            Found::Number(n) => *n,
            Found::Bool(on) => f64::from(u8::from(*on)),
            other => to_number(&self.text(other)?),
        })
    }

    fn text(&mut self, value: &Found) -> Result<String> {
        Ok(match value {
            Found::Text(text) => text.clone(),
            Found::Number(n) => show(*n),
            Found::Bool(on) => on.to_string(),
            Found::Items(items) => items.first().map_or_else(|| Ok(String::new()), |item| self.string(item))?,
        })
    }

    fn call(&mut self, name: &str, given: &[Expr], here: &Here) -> Result<Found> {
        let (least, most) = match name {
            "position" | "last" | "true" | "false" => (0, 0),
            "string" | "number" | "string-length" | "normalize-space" | "name" | "local-name" => (0, 1),
            "count" | "sum" | "not" | "boolean" | "floor" | "ceiling" | "round" | "lower-case" | "upper-case" => (1, 1),
            "contains" | "starts-with" | "ends-with" | "substring-before" | "substring-after" => (2, 2),
            "substring" => (2, 3),
            "translate" => (3, 3),
            "concat" => (2, 100),
            _ => return Err(format!("the XPath has no function {name}()")),
        };
        if !(least..=most).contains(&given.len()) {
            return Err(format!("{name}() takes {least} to {most} values, not {}", given.len()));
        }
        let mut values = given.iter().map(|e| self.eval(e, here)).collect::<Result<Vec<_>>>()?;
        if values.is_empty() && most == 1 {
            values.push(Found::Items(vec![here.item.clone()]));
        }
        match name {
            "position" => return Ok(Found::Number(here.position as f64)),
            "last" => return Ok(Found::Number(here.last as f64)),
            "true" | "false" => return Ok(Found::Bool(name == "true")),
            "not" => return Ok(Found::Bool(!truth(&values[0]))),
            "boolean" => return Ok(Found::Bool(truth(&values[0]))),
            "count" | "sum" | "name" | "local-name" => {
                let Found::Items(items) = &values[0] else { return Err(format!("{name}() takes layers")) };
                return Ok(match name {
                    "count" => Found::Number(items.len() as f64),
                    "sum" => {
                        let mut total = 0.0;
                        for item in items {
                            total += to_number(&self.string(item)?);
                        }
                        Found::Number(total)
                    }
                    _ => Found::Text(items.first().map_or_else(String::new, |item| self.name(item))),
                });
            }
            "number" | "floor" | "ceiling" | "round" => {
                let n = self.number(&values[0])?;
                return Ok(Found::Number(match name {
                    "floor" => n.floor(),
                    "ceiling" => n.ceil(),
                    "round" => (n + 0.5).floor(),
                    _ => n,
                }));
            }
            _ => {}
        }
        let texts = values.iter().map(|v| self.text(v)).collect::<Result<Vec<_>>>()?;
        self.words(name, &texts, &values)
    }

    fn words(&mut self, name: &str, texts: &[String], values: &[Found]) -> Result<Found> {
        let first = &texts[0];
        let second = texts.get(1).map_or("", String::as_str);
        Ok(match name {
            "contains" => Found::Bool(first.contains(second)),
            "starts-with" => Found::Bool(first.starts_with(second)),
            "ends-with" => Found::Bool(first.ends_with(second)),
            "string-length" => Found::Number(first.chars().count() as f64),
            "normalize-space" => Found::Text(first.split_whitespace().collect::<Vec<_>>().join(" ")),
            "lower-case" => Found::Text(first.to_lowercase()),
            "upper-case" => Found::Text(first.to_uppercase()),
            "substring-before" => Found::Text(first.split_once(second).map_or("", |(a, _)| a).into()),
            "substring-after" => Found::Text(first.split_once(second).map_or("", |(_, b)| b).into()),
            "translate" => {
                let to: Vec<char> = texts[2].chars().collect();
                let swap = |c: char| second.chars().position(|s| s == c).map_or(Some(c), |at| to.get(at).copied());
                Found::Text(first.chars().filter_map(swap).collect())
            }
            "substring" => {
                let from = (self.number(&values[1])? + 0.5).floor();
                let size = values.get(2).map(|v| self.number(v)).transpose()?.map_or(f64::INFINITY, |n| (n + 0.5).floor());
                let within = |at: usize| (at as f64) >= from && (at as f64) < from + size;
                Found::Text(first.chars().zip(1..).filter(|(_, at)| within(*at)).map(|(c, _)| c).collect())
            }
            "concat" => Found::Text(texts.concat()),
            _ => Found::Text(first.clone()),
        })
    }
}

fn truth(value: &Found) -> bool {
    match value {
        // `[@locked]` asks whether a layer is locked, not whether it could be.
        Found::Items(items) => items.iter().any(|i| !matches!(i, Item::Attribute(_, _, Value::Bool(false)))),
        Found::Number(n) => *n != 0.0 && !n.is_nan(),
        Found::Text(text) => !text.is_empty(),
        Found::Bool(on) => *on,
    }
}

/// The layers a path leads to, counted from `root`.
pub fn select(ed: &mut Editor, root: Id, path: &str) -> Result<Vec<Id>> {
    if path.len() > LONGEST {
        return Err("the XPath is too long".into());
    }
    let mut parser = Parser { tokens: tokens(path)?, at: 0, depth: 0 };
    let expr = parser.expression(0)?;
    if parser.peek().is_some() {
        return Err(format!("the XPath does not go on {}", parser.place()));
    }
    let mut search = Search { ed, root, left: EFFORT };
    let here = Item::Layer(root);
    let Found::Items(items) = search.eval(&expr, &Here { item: &here, position: 1, last: 1 })? else {
        return Err("the XPath gives a value, not layers".into());
    };
    let mut seen = FxHashSet::from_iter(once(root));
    let ids = items.into_iter().map(|item| match item {
        Item::Layer(id) | Item::Attribute(id, ..) => id,
    });
    Ok(ids.filter(|id| seen.insert(*id)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Session, session_for_tests as session};
    use serde_json::json;

    fn page() -> Session {
        let mut s = session();
        let card = |name: &str, price: &str, size: u32| {
            json!({"type": "FRAME", "name": name, "width": 200, "height": 100, "cornerRadius": 8, "children": [
                {"type": "TEXT", "name": "Title", "characters": name, "fontSize": 20},
                {"type": "GROUP", "name": "Row", "children": [{"type": "TEXT", "name": "Price", "characters": price, "fontSize": size}, {"type": "RECTANGLE", "name": "Dot", "width": 4, "height": 4, "locked": true}]},
            ]})
        };
        for one in [card("사과", "1000", 12), card("배", "2500", 16), card("귤", "300", 12)] {
            s.call("create_node", &one).unwrap();
        }
        s
    }

    fn names(s: &mut Session, path: &str) -> Vec<String> {
        let root = s.page;
        let found = select(&mut s.ed, root, path).unwrap_or_else(|e| panic!("{path}: {e}"));
        found.iter().map(|id| s.ed.doc.get(*id).unwrap().name.to_string()).collect()
    }

    #[test]
    fn paths_lead_to_layers() {
        let mut s = page();
        for (path, expected) in [
            ("/FRAME", &["사과", "배", "귤"][..]),
            ("//TEXT[@fontSize > 15 and @name = 'Price']", &["Price"]),
            ("//FRAME[.//TEXT[@name='Price'] >= 1000]", &["사과", "배"]),
            ("/FRAME[2]", &["배"]),
            ("/FRAME[last()]/TEXT", &["Title"]),
            ("/FRAME[position() < 3]", &["사과", "배"]),
            ("//RECTANGLE/ancestor::FRAME[1][@name='귤']", &["귤"]),
            ("//TEXT[contains(@characters, '사')]/following-sibling::*", &["Row"]),
            ("//GROUP/preceding-sibling::TEXT[@characters='배']/..", &["배"]),
            ("//FRAME[count(*) = 2][starts-with(@name, '사')]", &["사과"]),
            ("(//TEXT)[1] | //FRAME[@name='귤']", &["Title", "귤"]),
            ("//*[@locked = true()][1]", &["Dot", "Dot", "Dot"]),
            ("(//*[@locked])[2]", &["Dot"]),
            ("//GROUP/child::node()[@fontSize]", &["Price", "Price", "Price"]),
            ("//FRAME[not(contains(., '1000'))]", &["배", "귤"]),
            ("//FRAME[substring(@name, 1, 1) = '사' or string-length(@name) * 2 = 4]", &["사과"]),
            ("//TEXT[@fontSize div 4 = 4]/@fontSize", &["Price"]),
            ("//FRAME[@missing]", &[]),
            ("//TEXT[translate(@name, 'PT', 'pt') = 'price'][number(@characters) mod 1000 = 0]", &["Price"]),
        ] {
            assert_eq!(names(&mut s, path), expected, "{path}");
        }
    }

    #[test]
    fn mistakes_in_a_path_are_explained() {
        let mut s = page();
        let root = s.page;
        for (path, part) in [
            ("//FRAME[", "at the end"),
            ("//FRAME]", "before `]`"),
            ("//TEXT/text()", "@characters"),
            ("count(//TEXT)", "a value"),
            ("//FRAME[size() = 1]", "size()"),
            ("//FRAME['a]", "quote"),
            ("//a::b", "axis"),
            ("//FRAME[contains(@name)]", "2 to 2"),
            ("", "at the end"),
            ("#", "“#”"),
        ] {
            let error = select(&mut s.ed, root, path).unwrap_err();
            assert!(error.contains(part), "{path}: {error}");
        }
        assert!(select(&mut s.ed, root, &"(".repeat(3000)).unwrap_err().contains("deeply"));
        let slow = format!("//*{}", "[//*[//*]]".repeat(300));
        assert!(select(&mut s.ed, root, &slow).is_ok());
    }
}
