//! Words and inline elements as one text layer with styled ranges.

use super::Page;
use super::look::{self, get};
use super::value::{px, words};
use serde_json::{Map, Value, json};

fn family(style: &super::cascade::Style) -> String {
    let first = get(style, "font-family").split(',').next().unwrap_or("").trim().trim_matches(['"', '\'']);
    match first.to_ascii_lowercase().as_str() {
        "" | "sans-serif" | "serif" | "system-ui" | "-apple-system" | "blinkmacsystemfont" | "ui-sans-serif" | "cursive" | "fantasy" => "Inter".into(),
        "monospace" | "ui-monospace" => "Roboto Mono".into(),
        _ => first.chars().take(100).collect(),
    }
}

/// The text properties that a part of a text can have.
fn look(page: &mut Page, node: usize) -> Map<String, Value> {
    let style = &page.styles[node];
    let u = look::units(style, page.viewport, None);
    let weight = match get(style, "font-weight") {
        "bold" | "bolder" => 700,
        "lighter" => 300,
        w => w.parse::<f32>().map_or(400, |w| w.clamp(1.0, 1000.0) as u32),
    };
    let line = get(style, "line-height");
    let line = match line.parse::<f32>() {
        Ok(times) => json!(times * u.em),
        Err(_) => px(line, u).map_or_else(|| json!("AUTO"), |n| json!(n)),
    };
    let decoration = get(style, "text-decoration");
    let mut fills = vec![json!(look::ink(style))];
    if get(style, "background-clip") == "text" {
        fills = look::fills(style, u, page.drawing);
    }
    let mut out = Map::new();
    let mut set = |k: &str, v: Value| {
        out.insert(k.to_owned(), v);
    };
    set("fontFamily", json!(family(style)));
    set("fontSize", json!(u.em));
    set("fontWeight", json!(weight));
    set("italic", json!(matches!(get(style, "font-style"), "italic" | "oblique")));
    set("lineHeight", line);
    set("letterSpacing", json!(px(get(style, "letter-spacing"), u).unwrap_or(0.0)));
    set("textCase", json!(match get(style, "text-transform") { "uppercase" => "UPPER", "lowercase" => "LOWER", "capitalize" => "TITLE", _ => "ORIGINAL" }));
    set("textDecoration", json!(if decoration.contains("underline") { "UNDERLINE" } else if decoration.contains("line-through") { "STRIKETHROUGH" } else { "NONE" }));
    set("fills", json!(fills));
    out
}

#[derive(Default)]
struct Words {
    text: String,
    /// Where each run starts and ends in UTF-16 units, and the element it has its look from.
    runs: Vec<(usize, usize, usize)>,
    length: usize,
}

impl Words {
    fn push(&mut self, c: char, from: usize) {
        let start = self.length;
        self.text.push(c);
        self.length += c.len_utf16();
        match self.runs.last_mut() {
            Some(run) if run.2 == from => run.1 = self.length,
            _ => self.runs.push((start, self.length, from)),
        }
    }

    fn gather(&mut self, page: &Page, node: usize) {
        let n = &page.dom.nodes[node];
        if n.tag.is_empty() {
            let from = n.parent.unwrap_or(0);
            let keep = get(&page.styles[from], "white-space").starts_with("pre");
            for c in n.text.chars() {
                if keep || !c.is_ascii_whitespace() {
                    self.push(c, from);
                } else if !self.text.is_empty() && !self.text.ends_with([' ', '\n']) {
                    self.push(' ', from);
                }
            }
        } else if n.tag == "br" {
            self.push('\n', node);
        } else if get(&page.styles[node], "display") != "none" && n.attr("hidden").is_none() {
            n.kids.iter().for_each(|&k| self.gather(page, k));
        }
    }
}

/// One text layer for `nodes`, styled like the element `block`; nothing when there are no words.
pub fn layer(page: &mut Page, block: usize, nodes: &[usize], marker: &str) -> Option<Value> {
    let mut found = Words::default();
    marker.chars().for_each(|c| found.push(c, block));
    nodes.iter().for_each(|&n| found.gather(page, n));
    let keep = get(&page.styles[block], "white-space").starts_with("pre");
    let text = if keep { found.text.trim_end_matches('\n') } else { found.text.trim_end_matches([' ', '\n']) }.to_owned();
    if text.len() <= marker.trim_end().len() {
        return None;
    }
    let length = text.encode_utf16().count();
    let base = look(page, block);
    let mut ranges = Vec::new();
    for &(start, end, from) in &found.runs {
        let own = look(page, from);
        let mut changed: Map<String, Value> = own.into_iter().filter(|(k, v)| base.get(k) != Some(v)).collect();
        if let Some(link) = page.dom.nodes[from].attr("href").filter(|_| page.dom.nodes[from].tag == "a") {
            changed.insert("hyperlink".into(), json!(link));
        }
        if start < length && !changed.is_empty() {
            changed.insert("start".into(), json!(start));
            changed.insert("end".into(), json!(end.min(length)));
            ranges.push(Value::Object(changed));
        }
    }
    let style = &page.styles[block];
    let mut made = Value::Object(base);
    made["type"] = json!("TEXT");
    made["name"] = json!(text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect::<String>());
    made["characters"] = json!(text);
    made["textAlignHorizontal"] = json!(match get(style, "text-align") { "center" => "CENTER", "right" | "end" => "RIGHT", "justify" => "JUSTIFIED", _ => "LEFT" });
    let nowrap = matches!(get(style, "white-space"), "nowrap" | "pre");
    made["textAutoResize"] = json!(if nowrap { "WIDTH_AND_HEIGHT" } else { "HEIGHT" });
    if get(style, "text-overflow") == "ellipsis" {
        made["textTruncation"] = json!("ENDING");
    }
    if let Some(n) = words(get(style, "-webkit-line-clamp")).first().and_then(|n| n.parse::<u32>().ok()) {
        made["textTruncation"] = json!("ENDING");
        made["maxLines"] = json!(n);
    }
    if !ranges.is_empty() {
        made["styledRanges"] = json!(ranges);
    }
    Some(made)
}
