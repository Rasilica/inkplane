//! Markdown as blocks, each with the layer that shows it.

use super::{look, words::*};
use crate::{
    api::Object,
    doc::{Document, Result},
    edit::Tx,
    id::Id,
    render::dimensions,
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use pulldown_cmark::{Alignment, BlockQuoteKind, CodeBlockKind, Event, Parser, Tag, TagEnd};
use serde_json::{Value, json};
use std::ops::Range;

/// Largest text that is read.
const LARGEST: usize = 5_000_000;
const DEPTH: usize = 16;
/// Rows that a list of variables shows.
const ROWS: usize = 300;

pub struct Block {
    pub source: String,
    pub layer: Object,
}

/// Directives that name something the document does not have.
pub type Missing = Vec<String>;

struct Reader<'a, 'b, 'c> {
    text: &'a str,
    events: Vec<(Event<'a>, Range<usize>)>,
    at: usize,
    tx: &'b mut Tx<'c>,
    width: f32,
    /// Lines such as `[label]: https://…`, which belong to no block.
    places: Vec<(String, String)>,
    missing: Missing,
}

pub fn read(tx: &mut Tx, text: &str, width: f32) -> Result<(Vec<Block>, Missing)> {
    if text.len() > LARGEST {
        return Err("the Markdown is too long".into());
    }
    let parser = Parser::new_ext(text, options()).into_offset_iter();
    let mut places: Vec<_> = parser.reference_definitions().iter().map(|(label, place)| (label.to_lowercase(), slice(text, &place.span).to_owned())).collect();
    places.sort_unstable();
    let mut reader = Reader { text, events: parser.collect(), at: 0, tx, width, places, missing: Vec::new() };
    let blocks = reader.blocks(0)?;
    Ok((blocks, reader.missing))
}

impl<'a> Reader<'a, '_, '_> {
    /// Blocks until the end of the one around them.
    fn blocks(&mut self, depth: usize) -> Result<Vec<Block>> {
        if depth > DEPTH {
            return Err("the Markdown is nested too deeply".into());
        }
        let mut out = Vec::new();
        while let Some((event, range)) = self.events.get(self.at).cloned() {
            self.at += 1;
            let layer = match event {
                Event::End(_) => break,
                Event::Rule => look::rule(),
                Event::Start(tag) => {
                    let start = self.at;
                    match self.block(&tag, &range, depth)? {
                        Some(layer) => layer,
                        None => {
                            self.at = start;
                            self.skip();
                            self.raw(&range, depth)
                        }
                    }
                }
                _ => continue,
            };
            out.push(Block { source: slice(self.text, &range).trim_start_matches('\n').to_owned(), layer });
        }
        Ok(out)
    }

    /// Go behind the end of what has just begun.
    fn skip(&mut self) {
        let mut depth = 1;
        while depth > 0 && self.at < self.events.len() {
            match self.events[self.at].0 {
                Event::Start(_) => depth += 1,
                Event::End(_) => depth -= 1,
                _ => {}
            }
            self.at += 1;
        }
    }

    /// What no layer can stand for is shown as it was written.
    fn raw(&self, range: &Range<usize>, depth: usize) -> Object {
        // Inside a quote each line begins with its marks.
        let strip = |line: &'a str| (0..depth).fold(line, |line, _| line.trim_start().strip_prefix('>').map_or(line, |l| l.strip_prefix(' ').unwrap_or(l)));
        let lines: Vec<_> = slice(self.text, range).lines().enumerate().map(|(i, line)| if i == 0 { line } else { strip(line) }).collect();
        // Places of links go to the end, also those that stand among the lines.
        let is_place = |line: &str| self.places.iter().any(|(_, place)| place == line.trim());
        let text = lines.into_iter().filter(|line| !is_place(line)).collect::<Vec<_>>().join("\n").trim_end().to_owned();
        let folded = text.to_lowercase();
        let used: Vec<_> = self.places.iter().filter(|(label, _)| folded.contains(&format!("[{label}]"))).map(|(_, line)| line.as_str()).collect();
        let text = if used.is_empty() { text } else { format!("{text}\n\n{}", used.join("\n")) };
        look::code(&text, "Markdown", json!({"kind": "raw"}))
    }

    /// The layer of a block, or nothing when it has something in it that no layer can show.
    fn block(&mut self, tag: &Tag<'a>, range: &Range<usize>, depth: usize) -> Result<Option<Object>> {
        Ok(match tag {
            Tag::Heading { level, .. } => self.words('\n').map(|words| look::heading(&words, *level as usize)),
            Tag::Paragraph => match self.alone(range) {
                Some(layer) => Some(layer),
                None => self.words('\n').map(|words| look::paragraph(&words)),
            },
            Tag::CodeBlock(kind) => {
                let mut code = String::new();
                while let Some((Event::Text(text), _)) = self.events.get(self.at) {
                    code += text;
                    self.at += 1;
                }
                self.at += 1;
                let language = match kind {
                    CodeBlockKind::Fenced(info) => info.trim(),
                    CodeBlockKind::Indented => "",
                };
                let name = if language.is_empty() { "Code" } else { language };
                Some(look::code(code.strip_suffix('\n').unwrap_or(&code), name, json!({"kind": "code", "language": language})))
            }
            Tag::BlockQuote(tone) => {
                let tone = tone.map(|tone| match tone {
                    BlockQuoteKind::Note => "NOTE",
                    BlockQuoteKind::Tip => "TIP",
                    BlockQuoteKind::Important => "IMPORTANT",
                    BlockQuoteKind::Warning => "WARNING",
                    BlockQuoteKind::Caution => "CAUTION",
                });
                let inside = self.blocks(depth + 1)?;
                Some(look::quote(tone, inside.into_iter().map(|b| b.layer).collect()))
            }
            Tag::List(start) => {
                let (mut words, mut lines) = (Words::default(), Vec::new());
                self.list(*start, 1, &mut words, &mut lines).then(|| look::items(&words, lines, *start))
            }
            Tag::Table(align) => {
                let align: Vec<_> = align.iter().map(|side| match side {
                    Alignment::None => "NONE",
                    Alignment::Left => "LEFT",
                    Alignment::Center => "CENTER",
                    Alignment::Right => "RIGHT",
                }).collect();
                self.rows().map(|rows| look::table(&rows, &align))
            }
            _ => None,
        })
    }

    /// Words up to the end of the block they are in.
    fn words(&mut self, line: char) -> Option<Words> {
        let mut gather = Gather::new(line);
        let mut depth = 0;
        while let Some((event, _)) = self.events.get(self.at) {
            self.at += 1;
            match event {
                Event::End(_) if depth == 0 => break,
                Event::Start(_) => depth += 1,
                Event::End(_) => depth -= 1,
                _ => {}
            }
            gather.take(event);
        }
        (!gather.is_odd).then(|| gather.words.tidy())
    }

    /// The lines of a list and of the lists in it. `false` when an item holds more than words.
    fn list(&mut self, start: Option<u64>, indent: u32, words: &mut Words, lines: &mut Vec<Value>) -> bool {
        let kind = if start.is_some() { "ORDERED" } else { "UNORDERED" };
        // Numbers of a list begin with 1. Those of another one are written out.
        let mut number = start.filter(|n| *n != 1 && indent == 1);
        while let Some((Event::Start(Tag::Item), _)) = self.events.get(self.at) {
            self.at += 1;
            if !lines.is_empty() {
                words.push("\n", &Look::default());
            }
            lines.push(if number.is_some() { json!({"type": "NONE", "indent": 0}) } else { json!({"type": kind, "indent": indent}) });
            if let Some(number) = &mut number {
                words.push(&format!("{number}. "), &Look::default());
                *number += 1;
            }
            if !self.item(indent, words, lines) {
                return false;
            }
        }
        self.at += 1;
        true
    }

    fn item(&mut self, indent: u32, words: &mut Words, lines: &mut Vec<Value>) -> bool {
        let mut gather = Gather::new(SOFT_LINE);
        let mut has_words = false;
        // Where the words of the item go when a list has come after them.
        let mut is_open = true;
        loop {
            let Some((event, _)) = self.events.get(self.at).cloned() else { return false };
            self.at += 1;
            match event {
                Event::End(TagEnd::Item) => break,
                Event::Start(Tag::List(start)) => {
                    if is_open {
                        words.0.extend(std::mem::take(&mut gather.words).tidy().trim().0);
                    }
                    is_open = false;
                    if indent >= 5 || !self.list(start, indent + 1, words, lines) {
                        return false;
                    }
                }
                Event::Start(Tag::Paragraph) => {
                    if has_words {
                        gather.words.0.push((SOFT_LINE, Look::default()));
                    }
                }
                Event::End(TagEnd::Paragraph) => has_words = true,
                Event::TaskListMarker(done) => gather.words.push(if done { "☑ " } else { "☐ " }, &Look::default()),
                event => gather.take(&event),
            }
            if gather.is_odd || !is_open && !gather.words.is_blank() {
                return false;
            }
        }
        if is_open {
            words.0.extend(gather.words.tidy().trim().0);
        }
        true
    }

    fn rows(&mut self) -> Option<Vec<Vec<Words>>> {
        let (mut rows, mut row) = (Vec::new(), Vec::new());
        loop {
            let (event, _) = self.events.get(self.at)?;
            self.at += 1;
            match event {
                Event::End(TagEnd::Table) => return Some(rows),
                Event::End(TagEnd::TableHead | TagEnd::TableRow) => rows.push(std::mem::take(&mut row)),
                Event::Start(Tag::TableCell) => row.push(self.words('\n')?),
                _ => {}
            }
        }
    }

    /// A paragraph that stands for something else: a picture, an instance or a list of variables.
    fn alone(&mut self, range: &Range<usize>) -> Option<Object> {
        let source = slice(self.text, range);
        let layer = if is_directive(source) {
            match self.directive(source) {
                Some(layer) => layer,
                None => {
                    self.missing.push(source.to_owned());
                    look::code(source, "Markdown", json!({"kind": "raw"}))
                }
            }
        } else {
            let Some((Event::Start(Tag::Image { dest_url, .. }), _)) = self.events.get(self.at).cloned() else { return None };
            let mut ahead = self.at + 1;
            let mut alt = String::new();
            while let Some((Event::Text(text), _)) = self.events.get(ahead) {
                alt += text;
                ahead += 1;
            }
            let is_alone = matches!(self.events.get(ahead)?.0, Event::End(TagEnd::Image)) && matches!(self.events.get(ahead + 1)?.0, Event::End(TagEnd::Paragraph));
            if !is_alone {
                return None;
            }
            let (hash, size) = self.picture(&dest_url)?;
            look::picture(&hash, &alt, size, self.width)
        };
        self.skip();
        Some(layer)
    }

    /// A picture that the text brings along, or one that the document has.
    fn picture(&mut self, url: &str) -> Option<(String, [u32; 2])> {
        let (hash, bytes) = match url.strip_prefix("image:") {
            Some(hash) => (hash.to_owned(), self.tx.origin.image(hash)?.to_vec()),
            None => {
                let bytes = BASE64_STANDARD.decode(url.strip_prefix("data:image/")?.split_once(";base64,")?.1).ok()?;
                (String::new(), bytes)
            }
        };
        let size = dimensions(&bytes)?;
        Some((if hash.is_empty() { self.tx.origin.add_image(&bytes).to_string() } else { hash }, size))
    }

    fn directive(&mut self, source: &str) -> Option<Object> {
        let (name, given) = source.strip_prefix("::")?.split_once('{')?;
        let given = attributes(given.strip_suffix('}')?)?;
        let part = |key: &str| given.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        match name.trim() {
            "instance" => {
                let main = component(self.tx.doc, part("id"), part("component"), part("variant"))?;
                Some(look::layer(json!({"type": "INSTANCE", "mainComponent": main.to_string(), "block": {"kind": "instance"}})))
            }
            "tokens" => {
                let rows = super::design::rows(self.tx.doc, part("collection"));
                (!rows.is_empty()).then(|| look::tokens(part("collection"), &rows[..rows.len().min(ROWS)]))
            }
            _ => None,
        }
    }
}

/// `key="value"` pairs, where the value is written like a text of JSON.
fn attributes(mut text: &str) -> Option<Vec<(String, String)>> {
    let mut out = Vec::new();
    loop {
        text = text.trim_start();
        if text.is_empty() {
            return Some(out);
        }
        let (key, rest) = text.split_once('=')?;
        let mut values = serde_json::Deserializer::from_str(rest).into_iter::<String>();
        let value = values.next()?.ok()?;
        out.push((key.trim().to_owned(), value));
        text = &rest[values.byte_offset()..];
    }
}

/// A component by its id, or by its name and variant.
pub(crate) fn component(doc: &Document, id: Option<&str>, name: Option<&str>, variant: Option<&str>) -> Option<Id> {
    let is_set = |id: Id| doc.get(id).and_then(|n| n.component().cloned()).map(|c| c.is_set);
    let first = |id: Id| match is_set(id)? {
        true => doc.children(id).iter().copied().find(|v| variant.is_none_or(|name| doc.get(*v).is_some_and(|n| *n.name == *name))),
        false => Some(id),
    };
    if let Some(found) = id.and_then(|id| id.parse().ok()).and_then(first) {
        return Some(found);
    }
    let named = doc.nodes().filter(|n| n.component().is_some() && Some(&*n.name) == name && is_set(n.parent) != Some(true));
    named.min_by_key(|n| n.id).and_then(|n| first(n.id))
}
