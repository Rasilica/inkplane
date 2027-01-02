//! The part of YAML that heads of Markdown files are written in: maps, lists, and plain, quoted
//! and block texts. Anchors, tags and several documents in one are refused.

use crate::{api::Object, doc::Result};
use serde_json::Value;

const DEPTH: usize = 32;

struct Reader {
    lines: Vec<String>,
    at: usize,
}

pub fn read(text: &str) -> Result<Value> {
    let mut reader = Reader { lines: text.lines().map(|l| l.trim_end().to_owned()).collect(), at: 0 };
    let Some(indent) = reader.next()? else { return Ok(Value::Null) };
    let value = reader.block(indent, 0)?;
    match reader.next()? {
        None => Ok(value),
        Some(_) => Err(reader.wrong("this line does not belong to anything before it")),
    }
}

/// Text before a comment.
fn without_comment(text: &str) -> &str {
    let mut quote = None;
    let mut before = ' ';
    for (at, c) in text.char_indices() {
        match quote {
            Some(q) if c == q && !(q == '"' && before == '\\') => quote = None,
            None if matches!(c, '"' | '\'') && " [{,:".contains(before) => quote = Some(c),
            None if c == '#' && before.is_whitespace() => return text[..at].trim_end(),
            _ => {}
        }
        before = if before == '\\' && c == '\\' { ' ' } else { c };
    }
    text.trim_end()
}

/// The key of `key: value` and what follows it.
fn entry(line: &str) -> Option<(String, &str)> {
    let (key, rest) = match line.chars().next()? {
        quote @ ('"' | '\'') => {
            let end = line[1..].find(quote)? + 1;
            (line[1..end].to_owned(), &line[end + 1..])
        }
        _ => {
            let end = line.find(": ").or_else(|| line.strip_suffix(':').map(str::len))?;
            (line[..end].trim_end().to_owned(), &line[end..])
        }
    };
    let rest = rest.trim_start().strip_prefix(':')?;
    (rest.is_empty() || rest.starts_with(' ')).then(|| (key, rest.trim()))
}

fn scalar(text: &str) -> Value {
    match text {
        "" | "~" | "null" => return Value::Null,
        "true" => return true.into(),
        "false" => return false.into(),
        _ => {}
    }
    let digits = text.trim_start_matches('-');
    let is_number = digits.starts_with(|c: char| c.is_ascii_digit()) && digits.bytes().all(|b| b.is_ascii_digit() || b == b'.') && !(digits.len() > 1 && digits.starts_with('0') && !digits.starts_with("0."));
    match serde_json::from_str::<serde_json::Number>(text) {
        Ok(number) if is_number => Value::Number(number),
        _ => text.into(),
    }
}

impl Reader {
    fn wrong(&self, what: &str) -> String {
        format!("line {} of the front matter: {what}", self.at + 1)
    }

    /// Go to the next line that says something. Returns its indent.
    fn next(&mut self) -> Result<Option<usize>> {
        while let Some(line) = self.lines.get(self.at) {
            let inside = line.trim_start();
            if !inside.is_empty() && !inside.starts_with('#') {
                if inside.starts_with('\t') || line.starts_with('\t') {
                    return Err(self.wrong("use spaces, not tabs"));
                }
                return Ok(Some(line.len() - inside.len()));
            }
            self.at += 1;
        }
        Ok(None)
    }

    fn block(&mut self, indent: usize, depth: usize) -> Result<Value> {
        if depth > DEPTH {
            return Err(self.wrong("this is nested too deeply"));
        }
        let line = self.lines[self.at][indent..].to_owned();
        if line == "-" || line.starts_with("- ") {
            return self.list(indent, depth);
        }
        if !line.starts_with(['[', '{']) && entry(without_comment(&line)).is_some() {
            return self.map(indent, depth);
        }
        self.at += 1;
        self.value(&line, indent.saturating_sub(1), depth)
    }

    fn list(&mut self, indent: usize, depth: usize) -> Result<Value> {
        let mut out = Vec::new();
        while self.next()? == Some(indent) {
            let line = self.lines[self.at][indent..].to_owned();
            let Some(rest) = line.strip_prefix('-').filter(|r| r.is_empty() || r.starts_with(' ')) else { break };
            let inside = rest.trim_start();
            if without_comment(inside).is_empty() {
                self.at += 1;
                out.push(self.below(indent, depth, false)?);
                continue;
            }
            // What follows the dash is a block of its own, as far in as it stands.
            let far = indent + line.len() - inside.len();
            let is_plain = entry(without_comment(inside)).is_none() && !inside.starts_with("- ");
            self.lines[self.at] = format!("{}{inside}", " ".repeat(far));
            let text = inside.to_owned();
            if is_plain {
                self.at += 1;
                out.push(self.value(&text, indent, depth)?);
            } else {
                let far = far.min(self.lines[self.at].len());
                out.push(self.block(far, depth + 1)?);
            }
        }
        Ok(out.into())
    }

    fn map(&mut self, indent: usize, depth: usize) -> Result<Value> {
        let mut out = Object::new();
        while self.next()? == Some(indent) {
            let line = self.lines[self.at][indent..].to_owned();
            // The value is read with its comment, as a sign in a quote may look like one.
            let Some((key, rest)) = entry(without_comment(&line)).and_then(|_| entry(&line)) else { break };
            if out.contains_key(&key) {
                return Err(self.wrong(&format!("the key {key} is given twice")));
            }
            let rest = rest.to_owned();
            self.at += 1;
            let value = if without_comment(&rest).is_empty() || rest.starts_with('#') { self.below(indent, depth, true)? } else { self.value(&rest, indent, depth)? };
            out.insert(key, value);
        }
        match self.next()? {
            Some(more) if more > indent => Err(self.wrong("this line is further in than the ones before it")),
            Some(same) if same == indent && !self.lines[self.at][indent..].starts_with("- ") => Err(self.wrong("a key needs a colon after it")),
            _ => Ok(out.into()),
        }
    }

    /// What stands below a key or a dash, further in.
    fn below(&mut self, indent: usize, depth: usize, is_key: bool) -> Result<Value> {
        let Some(next) = self.next()? else { return Ok(Value::Null) };
        let is_list = is_key && next == indent && self.lines[self.at][indent..].starts_with('-');
        if next > indent || is_list { self.block(next, depth + 1) } else { Ok(Value::Null) }
    }

    /// A value that begins on the line of its key. The lines after it that are further in than
    /// `indent` can go on with it.
    fn value(&mut self, first: &str, indent: usize, depth: usize) -> Result<Value> {
        match first.chars().next() {
            Some('|' | '>') => return Ok(self.long(first, indent).into()),
            Some('&' | '*' | '!' | '@' | '`' | '%' | '}' | ']' | ',') => return Err(format!("line {} of the front matter: write texts that begin with {} in quotes", self.at, &first[..1])),
            _ => {}
        }
        let mut text = without_comment(first).to_owned();
        let is_open = |text: &str| match text.chars().next() {
            Some('[' | '{' | '"' | '\'') => Flow::new(text).whole(depth).is_none(),
            _ => false,
        };
        if !text.starts_with(['[', '{', '"', '\'']) {
            while let Some(next) = self.next()?.filter(|next| *next > indent) {
                let more = without_comment(&self.lines[self.at][next..]).to_owned();
                if entry(&more).is_some() {
                    return Err(self.wrong("this line is further in than the ones before it"));
                }
                text = format!("{text} {more}");
                self.at += 1;
            }
            return Ok(scalar(&text));
        }
        while is_open(&text) {
            let Some(more) = self.lines.get(self.at) else { return Err(self.wrong("a quote or a bracket is not closed")) };
            text = format!("{text} {}", without_comment(more.trim_start()));
            self.at += 1;
        }
        Flow::new(&text).whole(depth).unwrap_or_else(|| Err(self.wrong("a quote or a bracket is not closed")))
    }

    /// A text of several lines after `|`, or after `>` where lines are joined.
    fn long(&mut self, head: &str, indent: usize) -> String {
        let mut lines: Vec<String> = Vec::new();
        let mut own = None;
        while let Some(line) = self.lines.get(self.at) {
            let far = line.len() - line.trim_start().len();
            if !line.is_empty() && far <= indent {
                break;
            }
            let own = *own.get_or_insert(far.max(1));
            lines.push(line.get(own.min(far)..).unwrap_or_default().to_owned());
            self.at += 1;
        }
        let trailing = lines.iter().rev().take_while(|l| l.is_empty()).count();
        lines.truncate(lines.len() - trailing);
        let text = if head.starts_with('|') {
            lines.join("\n")
        } else {
            lines.split(String::is_empty).map(|part| part.join(" ")).collect::<Vec<_>>().join("\n")
        };
        if head.contains('-') || text.is_empty() { text } else { text + "\n" }
    }
}

/// Values in brackets and quotes.
struct Flow {
    chars: Vec<char>,
    at: usize,
}

impl Flow {
    fn new(text: &str) -> Self {
        Self { chars: text.chars().collect(), at: 0 }
    }

    /// `None` when the text ends too early.
    fn whole(mut self, depth: usize) -> Option<Result<Value>> {
        let value = self.value(depth, false)?;
        self.space();
        if value.is_ok() && self.at < self.chars.len() {
            return Some(Err("the front matter has something after a closed quote or bracket".into()));
        }
        Some(value)
    }

    fn space(&mut self) {
        while self.chars.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
    }

    fn value(&mut self, depth: usize, is_key: bool) -> Option<Result<Value>> {
        if depth > DEPTH {
            return Some(Err("the front matter is nested too deeply".into()));
        }
        self.space();
        match *self.chars.get(self.at)? {
            quote @ ('"' | '\'') => {
                self.at += 1;
                self.quoted(quote).map(|text| Ok(text.into()))
            }
            '[' => self.list(depth),
            '{' => self.map(depth),
            _ => {
                let start = self.at;
                while self.chars.get(self.at).is_some_and(|c| !",[]{}".contains(*c) && !(*c == ':' && (is_key || self.chars.get(self.at + 1) == Some(&' ')))) {
                    self.at += 1;
                }
                let text: String = self.chars[start..self.at].iter().collect();
                Some(Ok(scalar(text.trim())))
            }
        }
    }

    fn quoted(&mut self, quote: char) -> Option<String> {
        let mut out = String::new();
        loop {
            let c = *self.chars.get(self.at)?;
            self.at += 1;
            if c == quote {
                if quote == '\'' && self.chars.get(self.at) == Some(&'\'') {
                    self.at += 1;
                } else {
                    return Some(out);
                }
            }
            if c != '\\' || quote == '\'' {
                out.push(c);
                continue;
            }
            let next = *self.chars.get(self.at)?;
            self.at += 1;
            out.push(match next {
                'n' => '\n',
                't' => '\t',
                'u' => {
                    let digits: String = self.chars.get(self.at..self.at + 4)?.iter().collect();
                    self.at += 4;
                    u32::from_str_radix(&digits, 16).ok().and_then(char::from_u32).unwrap_or('\u{fffd}')
                }
                other => other,
            });
        }
    }

    fn list(&mut self, depth: usize) -> Option<Result<Value>> {
        self.at += 1;
        let mut out = Vec::new();
        loop {
            self.space();
            match self.chars.get(self.at)? {
                ']' => {
                    self.at += 1;
                    return Some(Ok(out.into()));
                }
                ',' => self.at += 1,
                '}' => return Some(Err("the front matter has a bracket that does not fit".into())),
                _ => match self.value(depth + 1, false)? {
                    Ok(value) => out.push(value),
                    error => return Some(error),
                },
            }
        }
    }

    fn map(&mut self, depth: usize) -> Option<Result<Value>> {
        self.at += 1;
        let mut out = Object::new();
        loop {
            self.space();
            match self.chars.get(self.at)? {
                '}' => {
                    self.at += 1;
                    return Some(Ok(out.into()));
                }
                ',' => {
                    self.at += 1;
                    continue;
                }
                '[' | ']' | '{' => return Some(Err("the front matter has a bracket that does not fit".into())),
                _ => {}
            }
            let start = self.at;
            let key = match self.value(depth + 1, true)? {
                Ok(Value::String(key)) => key,
                Ok(_) => self.chars[start..self.at].iter().collect::<String>().trim().to_owned(),
                error => return Some(error),
            };
            self.space();
            if *self.chars.get(self.at)? != ':' {
                return Some(Err(format!("the front matter needs a colon after {key}")));
            }
            self.at += 1;
            match self.value(depth + 1, false)? {
                Ok(value) => out.insert(key, value),
                error => return Some(error),
            };
        }
    }
}

/// Top keys of a map with their lines as they are written. Lines before the first key have none.
pub fn parts(text: &str) -> Vec<(Option<String>, String)> {
    let mut out: Vec<(Option<String>, String)> = Vec::new();
    for line in text.lines() {
        let key = Some(line).filter(|l| !l.starts_with([' ', '#', '-'])).and_then(|l| entry(without_comment(l))).map(|e| e.0);
        match out.last_mut() {
            Some((_, lines)) if key.is_none() => *lines += &format!("{line}\n"),
            _ => out.push((key, format!("{line}\n"))),
        }
    }
    out
}

fn word(text: &str) -> String {
    // Such as `8px`, but nothing that another reader takes for a number or a date.
    let is_size = || {
        let unit = text.trim_start_matches('-').trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
        ["px", "em", "rem", "%"].contains(&unit) && !text.starts_with("--")
    };
    let is_plain = (text.starts_with(|c: char| c.is_alphabetic()) || is_size())
        && text.chars().all(|c| c.is_alphanumeric() || " _-./%()".contains(c))
        && !text.ends_with(' ')
        && matches!(scalar(text), Value::String(_))
        && !["yes", "no", "on", "off", "true", "false", "null"].contains(&text.to_lowercase().as_str());
    if is_plain { text.to_owned() } else { Value::from(text).to_string() }
}

/// A map as block YAML.
pub fn write(map: &Object, indent: usize) -> String {
    let space = " ".repeat(indent);
    let one = |(key, value): (&String, &Value)| {
        let is_number = key.bytes().all(|b| b.is_ascii_digit() || b == b'.');
        let key = if is_number && !key.is_empty() { format!("\"{key}\"") } else { word(key) };
        match value {
            Value::Object(inner) if !inner.is_empty() => format!("{space}{key}:\n{}", write(inner, indent + 2)),
            Value::String(text) => format!("{space}{key}: {}\n", word(text)),
            other => format!("{space}{key}: {other}\n"),
        }
    };
    map.iter().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn heads_of_files_are_read() {
        let text = r##"# comment
name: Daylight Prestige  # said here
version: alpha
empty:
colors:
  primary: "#1A1C1E"
  'on primary': '#FFF'
"quoted: key": it''s

typography:
  h1: { fontFamily: Public Sans, fontSize: 48px, lineHeight: 1.1, "a": [1, two, {b: c}] }
tags: [a, b,
  "c # d"]
steps:
- one
- name: two
  size: 2
-
  - deep
long: |
  first
    second

  third
joined: >-
  a
  b

  c
url: https://a.kr/x
over: one
  two
no: 0123
"##;
        let wanted = json!({
            "name": "Daylight Prestige", "version": "alpha", "empty": null,
            "colors": {"primary": "#1A1C1E", "on primary": "#FFF"},
            "quoted: key": "it''s",
            "typography": {"h1": {"fontFamily": "Public Sans", "fontSize": "48px", "lineHeight": 1.1, "a": [1, "two", {"b": "c"}]}},
            "tags": ["a", "b", "c # d"],
            "steps": ["one", {"name": "two", "size": 2}, ["deep"]],
            "long": "first\n  second\n\nthird\n", "joined": "a b\nc", "url": "https://a.kr/x", "over": "one two", "no": "0123",
        });
        assert_eq!(read(text).unwrap(), wanted);
        let parts = parts(text);
        assert_eq!(parts.iter().map(|(_, lines)| lines.as_str()).collect::<String>(), text);
        assert_eq!(parts.iter().filter_map(|(key, _)| key.as_deref()).nth(1), Some("version"));
    }

    #[test]
    fn what_is_written_reads_the_same() {
        let given = json!({"a": {"b": "#FFF", "c": "8px", "1": 1.5, "deep": {"x": "{colors.a}", "y": "yes", "z": "a: b"}}, "e": "", "f": "1.0", "g": true, "한글 이름": "값", "l": [1, "a"]});
        assert_eq!(read(&write(given.as_object().unwrap(), 0)).unwrap(), given);
    }

    #[test]
    fn mistakes_are_errors_and_never_hang() {
        for bad in ["a: 1\na: 2", "a: [1, 2", "a: \"x", "a: *b", "a: 1\n   b: 2", "\ta: 1", "a: }x", "a: {b}", "a: 1\nnothing", "- a\nb: 1", "a: [}"] {
            assert!(read(bad).is_err(), "{bad:?} -> {:?}", read(bad));
        }
        assert!(read(&"[".repeat(500)).is_err());
        assert!(read(&"- ".repeat(500)).is_err());
        assert_eq!(read("# only this\n").unwrap(), Value::Null);
    }
}
