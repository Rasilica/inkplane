//! Reads JSX whose values are plain data. Nothing in it runs: a variable, a call or an operator is
//! an error that names its line.

use crate::{api::Object, import::html::entities};
use serde_json::{Value, json};

/// Longest text that is read, and how deep layers and values may nest.
const LONGEST: usize = 32 << 20;
const DEEPEST: usize = 100;

type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    /// Empty for a fragment.
    pub name: String,
    pub props: Object,
    pub inside: Vec<Inside>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inside {
    Text(String),
    Element(Element),
}

/// The elements of a text, without the fragments at its top.
pub fn parse(text: &str) -> Result<Vec<Element>> {
    if text.len() > LONGEST {
        return Err("the JSX is too long".into());
    }
    let mut reader = Reader { text, at: 0, depth: 0, counted: (0, 1) };
    let mut out = Vec::new();
    loop {
        reader.space()?;
        if reader.rest().starts_with('<') {
            flat(reader.element()?, &mut out).map_err(|e| reader.wrong(&e))?;
        } else if reader.rest().is_empty() {
            break;
        } else {
            return Err(reader.wrong("only elements such as <Frame> can stand here"));
        }
    }
    if out.is_empty() { Err("the JSX has no elements".into()) } else { Ok(out) }
}

/// Put what is in fragments beside the other elements.
fn flat(element: Element, out: &mut Vec<Element>) -> Result<()> {
    if !element.name.is_empty() {
        out.push(element);
        return Ok(());
    }
    for inside in element.inside {
        match inside {
            Inside::Element(element) => flat(element, out)?,
            Inside::Text(_) => return Err("text has to be inside <Text>".into()),
        }
    }
    Ok(())
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    depth: usize,
    /// How far lines are counted, and the line there.
    counted: (usize, usize),
}

const fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$' || !c.is_ascii()
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn line(&self) -> usize {
        self.text[..self.at].matches('\n').count() + 1
    }

    fn wrong(&self, what: &str) -> String {
        format!("line {}: {what}", self.line())
    }

    fn eat(&mut self, token: &str) -> bool {
        let is_next = self.rest().starts_with(token);
        self.at += if is_next { token.len() } else { 0 };
        is_next
    }

    fn need(&mut self, token: &str) -> Result<()> {
        self.space()?;
        if self.eat(token) { Ok(()) } else { Err(self.wrong(&format!("“{token}” is missing"))) }
    }

    /// Everything up to `end`, which is skipped.
    fn until(&mut self, end: &str) -> Result<&'a str> {
        let found = self.rest().find(end).ok_or_else(|| self.wrong(&format!("“{end}” is missing")))?;
        let inside = &self.rest()[..found];
        self.at += found + end.len();
        Ok(inside)
    }

    /// Skip space and comments.
    fn space(&mut self) -> Result<()> {
        loop {
            let rest = self.rest();
            self.at += rest.len() - rest.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}').len();
            if self.eat("/*") {
                self.until("*/")?;
            } else if self.eat("//") {
                self.at += self.rest().find('\n').unwrap_or(self.rest().len());
            } else {
                return Ok(());
            }
        }
    }

    fn word(&mut self, more: &str) -> &'a str {
        let rest = self.rest();
        let end = rest.find(|c: char| !is_word(c) && !more.contains(c)).unwrap_or(rest.len());
        self.at += end;
        &rest[..end]
    }

    fn deeper<T>(&mut self, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.depth >= DEEPEST {
            return Err(self.wrong("this is nested too deeply"));
        }
        self.depth += 1;
        let out = read(self);
        self.depth -= 1;
        out
    }

    fn element(&mut self) -> Result<Element> {
        self.deeper(Self::tag)
    }

    fn tag(&mut self) -> Result<Element> {
        let (from, line) = self.counted;
        let line = line + self.text[from..self.at].matches('\n').count();
        self.counted = (self.at, line);
        self.need("<")?;
        self.space()?;
        let name = self.word(".-:").to_owned();
        let mut element = Element { name, props: Object::new(), inside: Vec::new(), line };
        loop {
            self.space()?;
            if self.eat("/>") {
                return Ok(element);
            }
            if self.eat(">") {
                break;
            }
            let (key, value) = self.attribute(&element.name)?;
            element.props.insert(key, value);
        }
        self.inside(&mut element)?;
        Ok(element)
    }

    fn attribute(&mut self, tag: &str) -> Result<(String, Value)> {
        let key = self.word("-:").to_owned();
        if key.is_empty() {
            let what = if self.rest().is_empty() { "the tag <{}> does not end" } else { "a property of <{}> cannot be read" };
            return Err(self.wrong(&what.replace("{}", tag)));
        }
        self.space()?;
        if !self.eat("=") {
            return Ok((key, Value::Bool(true)));
        }
        self.space()?;
        for quote in ["\"", "'"] {
            if self.eat(quote) {
                return Ok((key, entities(self.until(quote)?).into()));
            }
        }
        self.need("{")?;
        let value = self.value()?;
        self.need("}")?;
        Ok((key, value))
    }

    /// What stands between the tags, and the tag that ends it.
    fn inside(&mut self, element: &mut Element) -> Result<()> {
        loop {
            let rest = self.rest();
            let end = rest.find(['<', '{']).ok_or_else(|| self.wrong(&format!("<{}> in line {} is not closed", element.name, element.line)))?;
            push(&mut element.inside, folded(&entities(&rest[..end])));
            self.at += end;
            if self.eat("</") {
                self.space()?;
                let name = self.word(".-:");
                if name != element.name {
                    return Err(self.wrong(&format!("</{name}> does not close <{}> in line {}", element.name, element.line)));
                }
                return self.need(">");
            }
            if self.eat("{") {
                self.space()?;
                if self.eat("}") {
                    continue;
                }
                match self.value()? {
                    Value::String(text) => push(&mut element.inside, text),
                    Value::Number(number) => push(&mut element.inside, number.to_string()),
                    Value::Null | Value::Bool(_) => {}
                    _ => return Err(self.wrong("only a text or a number can stand between tags")),
                }
                self.need("}")?;
                continue;
            }
            let child = self.element()?;
            if !child.name.is_empty() {
                element.inside.push(Inside::Element(child));
                continue;
            }
            for inside in child.inside {
                match inside {
                    Inside::Text(text) => push(&mut element.inside, text),
                    child => element.inside.push(child),
                }
            }
        }
    }

    fn value(&mut self) -> Result<Value> {
        self.deeper(Self::literal)
    }

    fn literal(&mut self) -> Result<Value> {
        self.space()?;
        let first = self.rest().chars().next().ok_or_else(|| self.wrong("a value is missing"))?;
        match first {
            '{' => self.object(),
            '[' => self.array(),
            '"' | '\'' | '`' => self.string().map(Value::from),
            '-' | '+' | '.' | '0'..='9' => self.number(),
            '<' => Err(self.wrong("an element cannot be a value")),
            _ => self.named(),
        }
    }

    fn named(&mut self) -> Result<Value> {
        let word = self.word("");
        match word {
            "true" => return Ok(true.into()),
            "false" => return Ok(false.into()),
            "null" | "undefined" => return Ok(Value::Null),
            "variable" | "property" => {}
            _ => {
                let what = if word.is_empty() { self.rest().chars().take(1).collect() } else { word.to_owned() };
                return Err(self.wrong(&format!("“{what}” has to be a plain value, since code is not run")));
            }
        }
        self.need("(")?;
        let name = self.value()?;
        let name = name.as_str().ok_or_else(|| self.wrong(&format!("{word}() needs a name")))?;
        self.space()?;
        let more = if self.eat(",") { self.value()? } else { Value::Null };
        self.need(")")?;
        Ok(if word == "variable" { json!({"$variable": name}) } else { json!({"$property": name, "default": more}) })
    }

    fn array(&mut self) -> Result<Value> {
        self.need("[")?;
        let mut out = Vec::new();
        loop {
            self.space()?;
            if self.eat("]") {
                return Ok(out.into());
            }
            out.push(self.value()?);
            self.space()?;
            if !self.eat(",") {
                self.need("]")?;
                return Ok(out.into());
            }
        }
    }

    fn object(&mut self) -> Result<Value> {
        self.need("{")?;
        let mut out = Object::new();
        loop {
            self.space()?;
            if self.eat("}") {
                return Ok(out.into());
            }
            let key = if self.rest().starts_with(['"', '\'']) { self.string()? } else { self.word("").to_owned() };
            if key.is_empty() {
                return Err(self.wrong("the name of a value is missing"));
            }
            self.need(":")?;
            let value = self.value()?;
            out.insert(key, value);
            self.space()?;
            if !self.eat(",") {
                self.need("}")?;
                return Ok(out.into());
            }
        }
    }

    fn number(&mut self) -> Result<Value> {
        let rest = self.rest();
        let mut last = ' ';
        let is_part = |c: char| {
            // A sign belongs to a number at its start and after an exponent.
            let is_in = c.is_ascii_digit() || matches!(c, '.' | '_' | 'e' | 'E') || matches!(c, '-' | '+') && matches!(last, ' ' | 'e' | 'E');
            last = c;
            is_in
        };
        let word = &rest[..rest.len() - rest.trim_start_matches(is_part).len()];
        let value = word.trim_start_matches('+').replace('_', "").parse::<f64>().ok().filter(|v| v.is_finite());
        let value = value.ok_or_else(|| self.wrong(&format!("`{word}` is not a number")))?;
        self.at += word.len();
        Ok(if value.fract() == 0.0 && value.abs() < 1e15 { (value as i64).into() } else { value.into() })
    }

    fn string(&mut self) -> Result<String> {
        let quote = self.rest().chars().next().unwrap_or('"');
        self.at += quote.len_utf8();
        let mut out = String::new();
        loop {
            let Some(c) = self.rest().chars().next() else { return Err(self.wrong("a text has no end")) };
            if c == '\n' && quote != '`' {
                return Err(self.wrong("a text has no end"));
            }
            self.at += c.len_utf8();
            match c {
                c if c == quote => return Ok(out),
                '$' if quote == '`' && self.rest().starts_with('{') => return Err(self.wrong("a text cannot hold ${…}, since code is not run")),
                '\\' => self.escape(&mut out)?,
                c => out.push(c),
            }
        }
    }

    fn escape(&mut self, out: &mut String) -> Result<()> {
        let Some(c) = self.rest().chars().next() else { return Err(self.wrong("a text has no end")) };
        self.at += c.len_utf8();
        match c {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            '0' => out.push('\0'),
            'b' => out.push('\u{8}'),
            'f' => out.push('\u{c}'),
            'v' => out.push('\u{b}'),
            '\n' => {}
            'x' => out.push(self.code(2)?),
            'u' if self.eat("{") => {
                let digits = self.until("}")?;
                let found = u32::from_str_radix(digits, 16).ok().and_then(char::from_u32);
                out.push(found.ok_or_else(|| self.wrong("a letter is written in a way that cannot be read"))?);
            }
            'u' => {
                let found = self.unit()?;
                // A letter outside the first plane is written as two halves.
                let half = (0xD800..0xDC00).contains(&found) && self.eat("\\u");
                let units = if half { vec![found, self.unit()?] } else { vec![found] };
                out.extend(char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)));
            }
            other => out.push(other),
        }
        Ok(())
    }

    fn unit(&mut self) -> Result<u16> {
        let digits = self.rest().get(..4).and_then(|d| u16::from_str_radix(d, 16).ok());
        let found = digits.ok_or_else(|| self.wrong("a letter is written in a way that cannot be read"))?;
        self.at += 4;
        Ok(found)
    }

    fn code(&mut self, digits: usize) -> Result<char> {
        let found = self.rest().get(..digits).and_then(|d| u32::from_str_radix(d, 16).ok()).and_then(char::from_u32);
        let found = found.ok_or_else(|| self.wrong("a letter is written in a way that cannot be read"))?;
        self.at += digits;
        Ok(found)
    }
}

/// Text between tags as JSX takes it: lines are joined by a space, and the space around them goes.
fn folded(text: &str) -> String {
    if !text.contains('\n') {
        return text.to_owned();
    }
    let count = text.split('\n').count();
    let trimmed = text.split('\n').enumerate().map(|(i, line)| {
        let line = if i > 0 { line.trim_start() } else { line };
        if i + 1 < count { line.trim_end() } else { line }
    });
    trimmed.filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" ")
}

fn push(inside: &mut Vec<Inside>, text: String) {
    if text.is_empty() {
        return;
    }
    match inside.last_mut() {
        Some(Inside::Text(before)) => before.push_str(&text),
        _ => inside.push(Inside::Text(text)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str) -> Element {
        parse(text).unwrap_or_else(|e| panic!("{text}: {e}")).remove(0)
    }

    fn words(text: &str) -> String {
        let Inside::Text(text) = &one(text).inside[0] else { panic!("{text}") };
        text.clone()
    }

    #[test]
    fn values_are_read_as_data() {
        let found = one("<A a b='1 &amp; 2' c={-1.5} d={[1, .5, 1e3, +2, 1_000,]} e={{x: 1, 'y z': null, 이름: `여러\n줄`,}} f={undefined} data-g=\"\" h={variable('색/면')} i={property('Label', 'Hi')} />");
        assert_eq!(Value::Object(found.props), json!({
            "a": true, "b": "1 & 2", "c": -1.5, "d": [1, 0.5, 1000, 2, 1000], "e": {"x": 1, "y z": null, "이름": "여러\n줄"}, "f": null, "data-g": "",
            "h": {"$variable": "색/면"}, "i": {"$property": "Label", "default": "Hi"},
        }));
    }

    #[test]
    fn letters_in_texts_can_be_escaped() {
        let found = one(r#"<A a={"\n\t\"\\\x41\u00e9\u{1F600}\uD83D\uDE00\q"} />"#);
        assert_eq!(found.props["a"], "\n\t\"\\Aé😀😀q");
    }

    #[test]
    fn text_is_folded_as_jsx_does() {
        assert_eq!(words("<T>\n  Hello\n  there, \n\n  you\n</T>"), "Hello there, you");
        assert_eq!(words("<T>a{' '}{/* not this */}{'  b\\n'}{3}&lt;&nbsp;</T>"), "a   b\n3<\u{a0}");
        assert_eq!(words("<T> keeps its space </T>"), " keeps its space ");
    }

    #[test]
    fn elements_nest_and_fragments_dissolve() {
        let found = parse("// a comment\n<><A><B/><>{true}<C.Root>x</C.Root></></A></>\n/* the end */").unwrap();
        assert_eq!(found.len(), 1);
        let names: Vec<_> = found[0].inside.iter().map(|i| if let Inside::Element(e) = i { e.name.as_str() } else { "text" }).collect();
        assert_eq!(names, ["B", "C.Root"]);
        assert_eq!((found[0].line, parse("<A/>\n\n<B/>").unwrap()[1].line), (2, 3));
    }

    #[test]
    fn mistakes_name_their_line() {
        for (text, says) in [
            ("", "the JSX has no elements"),
            ("<></>", "the JSX has no elements"),
            ("<>a</>", "line 1: text has to be inside <Text>"),
            ("const a = 1", "line 1: only elements"),
            ("<A>\n<B>\n</A>", "line 3: </A> does not close <B> in line 2"),
            ("<A>\n<B/>", "line 2: <A> in line 1 is not closed"),
            ("<A b={\nc} />", "line 2: “c” has to be a plain value"),
            ("<A b={1 + 2} />", "line 1: “}” is missing"),
            ("<A b={days.map(d => d)} />", "line 1: “days” has to be a plain value"),
            ("<A b={`${c}`} />", "line 1: a text cannot hold ${…}"),
            ("<A b={<C/>} />", "line 1: an element cannot be a value"),
            ("<A b={'x} />", "line 1: a text has no end"),
            ("<A b={\"\\u12\"} />", "line 1: a letter is written"),
            ("<A b={1.2.3} />", "line 1: `1.2.3` is not a number"),
            ("<A b={} />", "line 1: “}” has to be a plain value"),
            ("<A b={variable(1)} />", "line 1: variable() needs a name"),
            ("<A b={{1: 2, : 3}} />", "line 1: the name of a value is missing"),
            ("<A {...b} />", "line 1: a property of <A> cannot be read"),
            ("<A b", "line 1: the tag <A> does not end"),
            ("<A>{[1]}</A>", "line 1: only a text or a number"),
            ("<A>{/* open", "line 1: “*/” is missing"),
        ] {
            let error = parse(text).unwrap_err();
            assert!(error.starts_with(says), "{text}: {error}");
        }
        let deep = "<A>".repeat(5_000);
        assert!(parse(&deep).unwrap_err().contains("nested too deeply"));
        assert!(parse(&format!("<A b={{{}", "[".repeat(5_000))).unwrap_err().contains("nested too deeply"));
        assert!(parse(&" ".repeat(LONGEST + 1)).unwrap_err().contains("too long"));
    }
}
