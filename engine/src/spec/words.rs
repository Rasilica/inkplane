//! Words inside a block: characters that are bold, links or code, from Markdown and back.

use crate::api::Object;
use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};
use serde_json::{Value, json};
use std::{ops::Range, rc::Rc};

/// The typeface of code.
pub const MONO: &str = "JetBrains Mono";
/// A new line inside an item of a list, where a plain one would start the next item.
pub const SOFT_LINE: char = '\u{2028}';

pub fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_GFM
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Look {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<Rc<str>>,
}

/// Characters with how each looks.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Words(pub Vec<(char, Look)>);

impl Words {
    pub fn push(&mut self, text: &str, look: &Look) {
        self.0.extend(text.chars().map(|c| (c, look.clone())));
    }

    pub fn text(&self) -> String {
        self.0.iter().map(|(c, _)| *c).collect()
    }

    pub fn is_blank(&self) -> bool {
        self.0.iter().all(|(c, _)| c.is_whitespace())
    }

    pub fn trim(mut self) -> Self {
        while self.0.last().is_some_and(|(c, _)| c.is_whitespace()) {
            self.0.pop();
        }
        let start = self.0.iter().take_while(|(c, _)| c.is_whitespace()).count();
        self.0.drain(..start);
        self
    }

    /// Without spaces at the ends of lines, where they mean nothing.
    pub fn tidy(self) -> Self {
        let is_line = |c: char| ['\n', SOFT_LINE].contains(&c);
        let mut out: Vec<(char, Look)> = Vec::with_capacity(self.0.len());
        for one in self.0 {
            if is_line(one.0) {
                while out.last().is_some_and(|(c, _)| *c == ' ') {
                    out.pop();
                }
            }
            if one.0 != ' ' || out.last().is_some_and(|(c, _)| !is_line(*c)) {
                out.push(one);
            }
        }
        Self(out)
    }

    /// Between characters that are one of `at`.
    pub fn split(&self, at: &[char]) -> Vec<Self> {
        self.0.split(|(c, _)| at.contains(c)).map(|part| Self(part.to_vec())).collect()
    }

    /// Ranges in UTF-16 units that differ from the rest, as `styledRanges`.
    pub fn ranges(&self) -> Vec<Value> {
        let (mut out, mut unit, mut at) = (Vec::new(), 0, 0);
        while at < self.0.len() {
            let look = &self.0[at].1;
            let end = at + self.0[at..].iter().take_while(|(_, other)| other == look).count();
            let units: usize = self.0[at..end].iter().map(|(c, _)| c.len_utf16()).sum();
            let mut one = look.style();
            if !one.is_empty() {
                one.insert("start".into(), unit.into());
                one.insert("end".into(), (unit + units).into());
                out.push(Value::Object(one));
            }
            (at, unit) = (end, unit + units);
        }
        out
    }
}

impl Look {
    fn style(&self) -> Object {
        let mut out = Object::new();
        let mut put = |on: bool, key: &str, value: Value| {
            if on {
                out.insert(key.into(), value);
            }
        };
        put(self.code, "fontFamily", MONO.into());
        put(self.code, "fills", "#9A3412".into());
        put(self.bold, "fontWeight", 700.into());
        put(self.italic, "italic", true.into());
        put(self.link.is_some(), "textDecoration", "UNDERLINE".into());
        put(self.strike, "textDecoration", "STRIKETHROUGH".into());
        if let Some(link) = &self.link {
            put(true, "hyperlink", json!(&**link));
            put(!self.code, "fills", "#0B63CE".into());
        }
        out
    }
}

/// Collects the words of one block from its events.
#[derive(Default)]
pub struct Gather {
    pub words: Words,
    /// Something that a text cannot show, such as a picture between words.
    pub is_odd: bool,
    open: Look,
    depth: [u32; 3],
    line: char,
}

impl Gather {
    pub fn new(line: char) -> Self {
        Self { line, ..Self::default() }
    }

    pub fn take(&mut self, event: &Event) {
        match event {
            Event::Text(text) => self.words.push(text, &self.open),
            Event::Code(text) => self.words.push(text, &Look { code: true, ..self.open.clone() }),
            Event::SoftBreak => self.words.push(" ", &self.open),
            Event::HardBreak => self.words.0.push((self.line, Look::default())),
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::InlineHtml(tag) => self.tag(tag),
            _ => self.is_odd = true,
        }
    }

    fn turn(&mut self, which: usize, on: bool) {
        self.depth[which] = if on { self.depth[which] + 1 } else { self.depth[which].saturating_sub(1) };
        let [bold, italic, strike] = self.depth.map(|d| d > 0);
        self.open = Look { bold, italic, strike, ..self.open.clone() };
    }

    fn start(&mut self, tag: &Tag) {
        match tag {
            Tag::Strong => self.turn(0, true),
            Tag::Emphasis => self.turn(1, true),
            Tag::Strikethrough => self.turn(2, true),
            Tag::Link { dest_url, link_type, .. } => {
                let mail = if *link_type == LinkType::Email { "mailto:" } else { "" };
                self.open.link = Some(format!("{mail}{dest_url}").into());
            }
            _ => self.is_odd = true,
        }
    }

    fn end(&mut self, tag: &TagEnd) {
        match tag {
            TagEnd::Strong => self.turn(0, false),
            TagEnd::Emphasis => self.turn(1, false),
            TagEnd::Strikethrough => self.turn(2, false),
            TagEnd::Link => self.open.link = None,
            _ => {}
        }
    }

    fn tag(&mut self, tag: &str) {
        match tag.to_ascii_lowercase().replace([' ', '/'], "").as_str() {
            "<br>" => self.words.0.push((self.line, Look::default())),
            "<b>" | "<strong>" => self.turn(0, !tag.contains('/')),
            "<i>" | "<em>" => self.turn(1, !tag.contains('/')),
            "<s>" | "<del>" => self.turn(2, !tag.contains('/')),
            _ => self.is_odd = true,
        }
    }
}

/// The words of Markdown that is one paragraph and nothing else.
fn paragraph(text: &str) -> Option<Words> {
    let mut events = Parser::new_ext(text, options());
    if !matches!(events.next()?, Event::Start(Tag::Paragraph)) {
        return None;
    }
    let mut gather = Gather::new('\n');
    loop {
        match events.next()? {
            Event::End(TagEnd::Paragraph) => break,
            event => gather.take(&event),
        }
    }
    (events.next().is_none() && !gather.is_odd).then_some(gather.words)
}

/// How much is done so that characters are not taken for marks.
#[derive(Clone, Copy, PartialEq)]
enum Care {
    None,
    Escapes,
    /// Tags of HTML in place of stars, which work next to any character.
    Tags,
}

/// Words as Markdown for the middle of a line. The least marked way that reads the same is taken.
pub fn write(words: &Words) -> String {
    let words = plain_ends(words);
    let whole = Words(words.0.iter().map(|(c, look)| (if *c == SOFT_LINE { '\n' } else { *c }, look.clone())).collect());
    for care in [Care::None, Care::Escapes] {
        let out = spell(&whole, care);
        if !is_directive(&out) && paragraph(&out).is_some_and(|read| read == whole) {
            return out;
        }
    }
    spell(&whole, Care::Tags)
}

/// A line that stands for something else than its words.
pub fn is_directive(text: &str) -> bool {
    text.starts_with("::") && text.ends_with('}')
}

/// Marks cannot begin before a space or end after one, nor go on in the next line.
fn plain_ends(words: &Words) -> Words {
    let mut out = words.clone().trim().0;
    let flags: [fn(&mut Look) -> &mut bool; 3] = [|l| &mut l.bold, |l| &mut l.italic, |l| &mut l.strike];
    for flag in flags {
        let is_space = |(c, _): &(char, Look)| c.is_whitespace();
        for index in 0..out.len() {
            // A space keeps a mark only between two characters that have it.
            if is_space(&out[index]) {
                let before = index > 0 && *flag(&mut out[index - 1].1);
                let after = out.iter().skip(index).position(|one| !is_space(one)).is_some_and(|n| *flag(&mut out[index + n].1));
                let on = flag(&mut out[index].1);
                *on = *on && before && after;
            }
        }
    }
    for (c, look) in &mut out {
        if ['\n', SOFT_LINE].contains(c) {
            *look = Look::default();
        }
    }
    // A mark that ended at a line begins again after its spaces.
    Words(out)
}

/// The marks of a look from the outside in.
fn marks(look: &Look, care: Care) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(link) = &look.link {
        let is_plain = !link.is_empty() && link.chars().all(|c| !c.is_whitespace() && !c.is_control() && !"()<>\\".contains(c));
        let place = if is_plain { link.to_string() } else { format!("<{}>", link.replace(['\n', '\r'], " ").replace('\\', "\\\\").replace('<', "\\<").replace('>', "\\>")) };
        out.push(("[".into(), format!("]({place})")));
    }
    let pair = |mark: &str, tag: &str| if care == Care::Tags { (format!("<{tag}>"), format!("</{tag}>")) } else { (mark.to_owned(), mark.to_owned()) };
    for (on, mark, tag) in [(look.bold, "**", "strong"), (look.italic, "*", "em"), (look.strike, "~~", "del")] {
        if on {
            out.push(pair(mark, tag));
        }
    }
    out
}

/// How many characters ahead are looked at for the order of marks.
const FAR: usize = 2000;

fn spell(words: &Words, care: Care) -> String {
    let mut out = String::new();
    let mut open: Vec<(String, String)> = Vec::new();
    let mut at = 0;
    while at < words.0.len() {
        let look = &words.0[at].1;
        let end = at + words.0[at..].iter().take_while(|(_, other)| other == look).count();
        let text: String = words.0[at..end].iter().map(|(c, _)| *c).collect();
        let mut wanted = marks(look, care);
        let same = open.iter().take_while(|mark| wanted.contains(mark)).count();
        open.drain(same..).rev().for_each(|(_, close)| out += &close);
        wanted.retain(|mark| !open.contains(mark));
        // What goes on longest is opened first, so it need not be closed for the others.
        let lasts = |mark: &(String, String)| words.0[at..].iter().take(FAR).take_while(|(_, look)| marks(look, care).contains(mark)).count();
        if wanted.len() > 1 {
            wanted.sort_by_cached_key(|mark| std::cmp::Reverse(lasts(mark)));
        }
        for mark in wanted {
            out += &mark.0;
            open.push(mark);
        }
        if look.code { code(&mut out, &text) } else { letters(&mut out, &text, care) }
        at = end;
    }
    open.into_iter().rev().for_each(|(_, close)| out += &close);
    out
}

fn code(out: &mut String, text: &str) {
    let text = text.replace('\n', " ");
    let fence = "`".repeat(longest(&text, '`') + 1);
    let gap = if text.starts_with('`') || text.ends_with('`') || text.starts_with(' ') && text.ends_with(' ') { " " } else { "" };
    *out += &format!("{fence}{gap}{text}{gap}{fence}");
}

/// Length of the longest row of one character.
pub fn longest(text: &str, of: char) -> usize {
    text.split(|c| c != of).map(str::len).max().unwrap_or(0) / of.len_utf8()
}

fn letters(out: &mut String, text: &str, care: Care) {
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            *out += "\\\n";
        }
        if care == Care::None {
            *out += line;
            continue;
        }
        let starts = out.is_empty() || out.ends_with('\n');
        let digits = line.bytes().take_while(u8::is_ascii_digit).count();
        for (at, c) in line.char_indices() {
            let is_first = starts && (at == 0 && "+-=:".contains(c) || digits > 0 && at == digits && ".)".contains(c));
            if is_first || "\\`*_[]<>~|#&!".contains(c) {
                out.push('\\');
            }
            out.push(c);
        }
    }
}

/// Where a block stands in the text, without what follows it.
pub fn slice<'a>(text: &'a str, range: &Range<usize>) -> &'a str {
    text.get(range.clone()).unwrap_or_default().trim_end()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_become_the_least_marked_markdown_that_reads_the_same() {
        for (given, wanted) in [
            ("plain snake_case and 2 * 3", "plain snake_case and 2 * 3"),
            ("a **b *c* d** ~~e~~", "a **b *c* d** ~~e~~"),
            ("see [the **docs**](https://a.kr/x) now", "see [the **docs**](https://a.kr/x) now"),
            ("run `npm i` or ``a`b``", "run `npm i` or ``a`b``"),
            ("**굵게**는 *기울임*도", "**굵게**는 *기울임*도"),
            ("one\\\ntwo<br>three", "one\\\ntwo\\\nthree"),
            ("\\# not a heading", "\\# not a heading"),
            ("1\\. not a list", "1\\. not a list"),
            ("\\*stars\\*", "\\*stars\\*"),
            ("<strong>(굵게)</strong>는", "<strong>(굵게)</strong>는"),
            ("*a **b***", "*a **b***"),
        ] {
            let read = paragraph(given).unwrap_or_else(|| panic!("{given}"));
            let out = write(&read);
            assert_eq!(paragraph(&out), Some(plain_ends(&read)), "{given} -> {out}");
            assert_eq!(out, wanted);
        }
    }

    #[test]
    fn any_mix_of_looks_and_signs_survives() {
        let signs: Vec<char> = "ab 가*_`[]<>~|#&!:-+=1.)(\\/\n".chars().collect();
        let mut seed = 7u32;
        let mut next = move |most: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) as usize % most
        };
        for _ in 0..4000 {
            let mut words = Words::default();
            for _ in 0..1 + next(5) {
                let mask = next(20);
                let link = (mask & 16 != 0).then(|| Rc::from("https://a.kr"));
                let look = Look { bold: mask & 1 != 0, italic: mask & 2 != 0, strike: mask & 4 != 0, code: mask == 8, link };
                let text: String = (0..1 + next(4)).map(|_| signs[next(signs.len())]).collect();
                words.push(&text, &look);
            }
            // Lines and rows of spaces are tidied before anything is written.
            let text = words.text();
            if text.trim() != text || text.contains("  ") || text.contains(" \n") || text.contains("\n ") || text.contains("\n\n") {
                continue;
            }
            let wanted = plain_ends(&words);
            if wanted.0.iter().any(|(c, look)| look.code && c.is_whitespace()) {
                continue;
            }
            let out = write(&words);
            assert_eq!(paragraph(&out).map(|w| w.text()), Some(wanted.text()), "{out:?} for {wanted:?}");
            assert_eq!(paragraph(&out), Some(wanted), "{out:?}");
        }
    }
}
