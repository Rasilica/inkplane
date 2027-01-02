//! Layers as Markdown. Blocks of a spec know what they are; in any other design the sizes of its
//! texts tell the headings from the rest.

use super::words::{self, Look, MONO, SOFT_LINE, Words, longest};
use crate::{
    doc::Document,
    fig::Origin,
    id::Id,
    node::*,
    scene::Scene,
    slides::in_rows,
    text::{attributes, edit::byte_at},
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde_json::Value;
use std::collections::BTreeMap;

/// Longest text that can be a heading only because it is large.
const HEADING: usize = 200;
/// How much larger than the common text a heading is.
const LARGER: f32 = 1.12;

pub struct Writer<'a> {
    pub doc: &'a Document,
    pub scene: &'a mut Scene,
    /// Where pictures are taken from when they are written into the text.
    pub pictures: Option<&'a Origin>,
    /// Font sizes of headings from the largest down, where layers do not say what they are.
    pub sizes: Vec<f32>,
    /// Drawings that have no words.
    pub omitted: usize,
}

/// Rough count of characters by font size, whose most common one is that of plain text.
pub fn heading_sizes(doc: &Document, scene: &mut Scene, within: &[Id]) -> Vec<f32> {
    let mut found: BTreeMap<u32, usize> = BTreeMap::new();
    let mut stack = within.to_vec();
    while let Some(id) = stack.pop() {
        let Some(node) = scene.node(doc, id).filter(|n| n.visible) else { continue };
        if let Some(text) = node.text() {
            *found.entry((text.style.size * 10.0) as u32).or_default() += text.characters.chars().count();
        }
        stack.extend(scene.children(doc, id));
    }
    let common = found.iter().max_by_key(|(_, count)| **count).map_or(0.0, |(size, _)| *size as f32);
    found.keys().rev().map(|size| *size as f32).filter(|size| *size > common * LARGER).map(|size| size / 10.0).collect()
}

/// The words of a text. `is_strong` where the block itself is bold already.
pub fn words_of(text: &TextBlock, is_strong: bool) -> Words {
    let look = |style: &Style| {
        let (weight, _, slant) = attributes(&style.font.style);
        Look {
            bold: weight.value() >= 600.0 && !is_strong,
            italic: slant != Default::default(),
            strike: style.decoration == Decoration::Strikethrough,
            code: *style.font.family == *MONO,
            link: style.link.as_deref().map(Into::into),
        }
    };
    let mut out = Words::default();
    if text.runs.is_empty() {
        out.push(&text.characters, &look(&text.style));
        return out;
    }
    let first = text.runs[0].start;
    out.push(&text.characters[..byte_at(&text.characters, first)], &look(&text.style));
    let ends = text.runs.iter().skip(1).map(|r| byte_at(&text.characters, r.start)).chain([text.characters.len()]);
    for (run, end) in text.runs.iter().zip(ends) {
        out.push(&text.characters[byte_at(&text.characters, run.start)..end], &look(&run.style));
    }
    out
}

/// Every line but the first further in.
fn hang(text: &str, by: usize) -> String {
    text.replace('\n', &format!("\n{}", " ".repeat(by)))
}

fn quoted(text: &str) -> String {
    text.lines().map(|line| if line.is_empty() { ">".to_owned() } else { format!("> {line}") }).collect::<Vec<_>>().join("\n")
}

/// Lines of a text: rows of plain ones are paragraphs, those with a mark are lists.
pub fn text(block: &TextBlock, start: Option<u64>) -> String {
    let mut lines = words_of(block, false).split(&['\n']);
    let mut kinds: Vec<Line> = (0..lines.len()).map(|at| block.lines.get(at).copied().unwrap_or_default()).collect();
    // A list that does not begin with 1 has its numbers in the text.
    let mut first = 1;
    if start.is_some() {
        for (at, line) in lines.iter_mut().enumerate().filter(|(at, _)| kinds[*at].list == ListKind::Plain).collect::<Vec<_>>() {
            let text = line.text();
            let Some((number, _)) = text.split_once(". ").and_then(|(n, rest)| Some((n.parse::<u32>().ok()?, rest))) else { continue };
            line.0.drain(..text.find(' ').map_or(0, |end| end + 1));
            kinds[at] = Line { list: ListKind::Ordered, indent: 1 };
            first = if at == 0 { number.into() } else { first };
        }
    }
    let kind = |index: usize| kinds[index];
    let mut out: Vec<String> = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let is_list = kind(index).list != ListKind::Plain;
        let same = |at: &usize| (kind(*at).list != ListKind::Plain) == is_list && (is_list || !lines[*at].is_blank());
        let end = (index..lines.len()).take_while(same).last().map_or(index, |last| last + 1);
        if end == index {
            index += 1;
            continue;
        }
        if is_list {
            let all: Vec<_> = (index..end).map(|at| (kind(at), &lines[at])).collect();
            out.push(list(&all, if index == 0 { first } else { 1 }));
        } else {
            let mut whole = Words::default();
            for line in &lines[index..end] {
                if !whole.0.is_empty() {
                    whole.push("\n", &Look::default());
                }
                whole.0.extend(line.clone().trim().0);
            }
            out.push(words::write(&whole));
        }
        index = end;
    }
    out.join("\n\n")
}

fn list(lines: &[(Line, &Words)], start: u64) -> String {
    let mut out = Vec::new();
    // For each depth how wide its marks are, and the number that comes next.
    let mut open: Vec<(usize, ListKind, u64)> = Vec::new();
    for (line, words) in lines {
        let depth = (line.indent.max(1) as usize).min(open.len() + 1);
        open.truncate(depth);
        if open.len() < depth || open[depth - 1].1 != line.list {
            open.truncate(depth - 1);
            open.push((2, line.list, if out.is_empty() { start } else { 1 }));
        }
        let before: usize = open[..depth - 1].iter().map(|o| o.0).sum();
        let last = &mut open[depth - 1];
        let mark = if line.list == ListKind::Ordered { format!("{}. ", last.2) } else { "- ".to_owned() };
        last.0 = mark.len();
        last.2 += 1;
        let text = words.text();
        let (task, words) = match text.chars().next() {
            Some(sign @ ('☐' | '☑')) => (if sign == '☑' { "[x] " } else { "[ ] " }, Words(words.0[1..].to_vec())),
            _ => ("", (*words).clone()),
        };
        out.push(format!("{}{mark}{task}{}", " ".repeat(before), hang(&words::write(&words), before + mark.len())));
    }
    out.join("\n")
}

impl Writer<'_> {
    fn children(&mut self, id: Id) -> Vec<Id> {
        let is_arranged = self.scene.node(self.doc, id).is_some_and(|n| n.stack.is_some());
        if is_arranged { self.scene.children(self.doc, id) } else { in_rows(self.doc, self.scene, id, |_| true) }
    }

    pub fn inside(&mut self, id: Id) -> String {
        let all: Vec<_> = self.children(id).into_iter().map(|id| self.layer(id)).filter(|text| !text.is_empty()).collect();
        all.join("\n\n")
    }

    /// The first text inside a layer.
    fn first_text(&mut self, id: Id) -> Option<std::sync::Arc<TextBlock>> {
        let node = self.scene.node(self.doc, id)?;
        node.text().cloned().or_else(|| self.scene.children(self.doc, id).into_iter().find_map(|id| self.first_text(id)))
    }

    pub fn layer(&mut self, id: Id) -> String {
        let Some(node) = self.scene.node(self.doc, id).filter(|n| n.visible) else { return String::new() };
        let block = node.own("block").unwrap_or_default();
        match block["kind"].as_str() {
            Some("heading") if node.text().is_some() => self.heading(&node, block["level"].as_u64().unwrap_or(1) as usize),
            Some("text" | "list") if node.text().is_some() => node.text().map_or_else(String::new, |t| text(t, block["start"].as_u64())),
            Some("code") => {
                let code = self.first_text(id).map_or_else(String::new, |t| t.characters.to_string());
                let fence = "`".repeat((longest(&code, '`') + 1).max(3));
                format!("{fence}{}\n{code}\n{fence}", block["language"].as_str().unwrap_or_default())
            }
            Some("raw") => self.first_text(id).map_or_else(String::new, |t| t.characters.trim_end().to_owned()),
            Some("rule") => "---".into(),
            Some("quote") => {
                let tone = block["tone"].as_str().map_or_else(String::new, |t| format!("[!{t}]\n"));
                quoted(&format!("{tone}{}", self.inside(id)))
            }
            Some("label") => String::new(),
            Some("table") => self.table(id, &block),
            Some("instance") if node.instance().is_some() => self.instance(&node),
            Some("tokens") => {
                let collection = block["collection"].as_str().map_or_else(String::new, |name| format!("collection={}", Value::from(name)));
                format!("::tokens{{{collection}}}")
            }
            _ => self.any(&node, id, block["alt"].as_str()),
        }
    }

    /// A layer that does not say what it is.
    fn any(&mut self, node: &Node, id: Id, alt: Option<&str>) -> String {
        if let Some(block) = node.text() {
            let rank = self.sizes.iter().position(|size| *size <= block.style.size + 0.05);
            let is_heading = block.characters.chars().count() <= HEADING && block.lines.iter().all(|l| l.list == ListKind::Plain);
            return match rank.filter(|_| is_heading) {
                Some(rank) => self.heading(node, rank + 1),
                None => text(block, None),
            };
        }
        if let Some(hash) = node.fills.iter().filter(|p| p.visible).find_map(|p| p.image.as_deref()) {
            return self.picture(hash, alt.unwrap_or(&node.name));
        }
        if self.scene.children(self.doc, id).is_empty() {
            self.omitted += usize::from(!matches!(node.kind, Kind::Frame | Kind::Section | Kind::Group));
            return String::new();
        }
        self.inside(id)
    }

    fn heading(&mut self, node: &Node, level: usize) -> String {
        let Some(text) = node.text() else { return String::new() };
        let one_line = words_of(text, true).0.into_iter().map(|(c, look)| (if ['\n', SOFT_LINE].contains(&c) { ' ' } else { c }, look));
        let words = Words(one_line.collect()).trim();
        if words.0.is_empty() { String::new() } else { format!("{} {}", "#".repeat(level.clamp(1, 6)), words::write(&words)) }
    }

    fn picture(&mut self, hash: &str, alt: &str) -> String {
        let bytes = self.pictures.and_then(|origin| origin.image(hash));
        let place = match bytes {
            Some(bytes) => {
                let kind = image::guess_format(&bytes).map_or("image/png", |f| f.to_mime_type());
                format!("data:{kind};base64,{}", BASE64_STANDARD.encode(&bytes))
            }
            None => format!("image:{hash}"),
        };
        let alt: String = alt.chars().filter(|c| !"[]\\\n\r`*_<>!".contains(*c)).collect();
        format!("![{alt}]({place})")
    }

    fn table(&mut self, id: Id, block: &Value) -> String {
        let mut rows: Vec<Vec<String>> = Vec::new();
        for row in self.children(id) {
            let mut cells = Vec::new();
            for cell in self.children(row) {
                let words = self.first_text(cell).map_or_else(Words::default, |t| words_of(&t, rows.is_empty()));
                cells.push(cell_text(&words));
            }
            rows.push(cells);
        }
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return String::new();
        }
        let line = |cells: &Vec<String>| {
            let all = (0..columns).map(|at| cells.get(at).map_or("", String::as_str));
            format!("|{}", all.map(|text| if text.is_empty() { "  |".to_owned() } else { format!(" {text} |") }).collect::<String>())
        };
        let side = |at: usize| match block["align"][at].as_str() {
            Some("LEFT") => " :-- |",
            Some("CENTER") => " :-: |",
            Some("RIGHT") => " --: |",
            _ => " --- |",
        };
        let mut out = vec![line(&rows[0]), format!("|{}", (0..columns).map(side).collect::<String>())];
        out.extend(rows[1..].iter().map(line));
        out.join("\n")
    }

    pub fn instance(&self, node: &Node) -> String {
        let Some(main) = node.instance().and_then(|i| self.doc.get(i.main)) else { return String::new() };
        let set = self.doc.get(main.parent).filter(|p| p.component().is_some_and(|c| c.is_set));
        let named = set.unwrap_or(main);
        let is_only = self.doc.nodes().filter(|n| n.component().is_some() && n.name == named.name).count() == 1;
        let mut out = format!("component={}", Value::from(&*named.name));
        if set.is_some_and(|set| self.doc.children(set.id).first() != Some(&main.id)) {
            out += &format!(" variant={}", Value::from(&*main.name));
        }
        if !is_only {
            out += &format!(" id=\"{}\"", main.id);
        }
        format!("::instance{{{out}}}")
    }
}

/// Words on the one line of a cell.
fn cell_text(words: &Words) -> String {
    let lines: Vec<_> = words.split(&['\n', SOFT_LINE]).iter().map(words::write).collect();
    let text = lines.join("<br>");
    let mut out = String::with_capacity(text.len());
    let mut slashes = 0;
    for c in text.chars() {
        if c == '|' && slashes % 2 == 0 {
            out.push('\\');
        }
        slashes = if c == '\\' { slashes + 1 } else { 0 };
        out.push(c);
    }
    out
}
