//! Text content, style runs and the glyph outlines cached by the writing program.

use super::{parts::*, *};
use crate::node::{
    AlignH, AlignV, Decoration, Font, Line, ListKind, Run, Style, TextBlock, TextCase,
    TextResize,
};
use std::sync::Arc;

/// Set one character attribute. Returns whether `key` is one.
pub fn apply_style(style: &mut Style, key: &str, value: &Value) -> bool {
    match key {
        "fontName" => {
            if let (Some(family), Some(face)) = (name_at(value, "family"), name_at(value, "style")) {
                style.font = Font { family: family.into(), style: face.into() };
            }
        }
        "fontSize" => style.size = num(value).filter(|s| *s > 0.0).unwrap_or(style.size),
        "lineHeight" => style.line_height = read_length(value).unwrap_or(style.line_height),
        "letterSpacing" => style.letter_spacing = read_length(value).unwrap_or(style.letter_spacing),
        "textCase" => style.case = name(value).and_then(TextCase::from_wire).unwrap_or_default(),
        "textDecoration" => {
            style.decoration = name(value).and_then(Decoration::from_wire).unwrap_or_default();
        }
        "hyperlink" => {
            style.link = name_at(value, "url").filter(|u| !u.is_empty()).map(Into::into);
        }
        "fontVariations" => {
            style.variations = items(value)
                .iter()
                .filter_map(|v| Some((v.get("axisTag")?.as_u32()?.to_be_bytes(), num_at(v, "value")?)))
                .collect();
        }
        _ => return false,
    }
    true
}

pub fn write_style(out: &mut Fields, before: &Style, after: &Style) {
    if before.font != after.font {
        let text = |t: &str| Value::Str(t.to_owned());
        out.insert(
            "fontName",
            object([
                ("family", text(&after.font.family)),
                ("style", text(&after.font.style)),
                ("postscript", text("")),
            ]),
        );
    }
    if before.size != after.size {
        out.insert("fontSize", Value::Float(after.size));
    }
    if before.line_height != after.line_height {
        out.insert("lineHeight", write_length(after.line_height));
    }
    if before.letter_spacing != after.letter_spacing {
        out.insert("letterSpacing", write_length(after.letter_spacing));
    }
    if before.case != after.case {
        out.insert("textCase", wire(after.case.wire()));
    }
    if before.decoration != after.decoration {
        out.insert("textDecoration", wire(after.decoration.wire()));
    }
    if before.link != after.link {
        let url = after.link.as_deref().unwrap_or_default().to_owned();
        out.insert("hyperlink", object([("url", Value::Str(url))]));
    }
    if before.variations != after.variations {
        let axes = after.variations.iter().map(|(tag, value)| {
            object([("axisTag", Value::Uint(u32::from_be_bytes(*tag))), ("value", Value::Float(*value))])
        });
        out.insert("fontVariations", Value::Array(axes.collect()));
    }
}

/// Paragraph and box attributes. Returns whether `key` is one.
pub fn apply_block(text: &mut TextBlock, key: &str, value: &Value) -> bool {
    match key {
        "textAutoResize" => text.resize = name(value).and_then(TextResize::from_wire).unwrap_or_default(),
        "textAlignHorizontal" => text.align = name(value).and_then(AlignH::from_wire).unwrap_or_default(),
        "textAlignVertical" => text.valign = name(value).and_then(AlignV::from_wire).unwrap_or_default(),
        "paragraphSpacing" => text.paragraph_spacing = num(value).unwrap_or(0.0),
        "paragraphIndent" => text.paragraph_indent = num(value).unwrap_or(0.0),
        "listSpacing" => text.list_spacing = num(value).unwrap_or(0.0),
        "textTruncation" => text.truncate = name(value) == Some("ENDING"),
        "maxLines" => text.max_lines = num(value).filter(|n| *n >= 1.0).map(|n| n as u32),
        "leadingTrim" => text.trim = name(value) == Some("CAP_HEIGHT"),
        _ => return false,
    }
    true
}

pub fn write_block(out: &mut Fields, before: &TextBlock, after: &TextBlock) {
    if before.resize != after.resize {
        out.insert("textAutoResize", wire(after.resize.wire()));
    }
    if before.align != after.align {
        out.insert("textAlignHorizontal", wire(after.align.wire()));
    }
    if before.valign != after.valign {
        out.insert("textAlignVertical", wire(after.valign.wire()));
    }
    for (key, a, b) in [
        ("paragraphSpacing", before.paragraph_spacing, after.paragraph_spacing),
        ("paragraphIndent", before.paragraph_indent, after.paragraph_indent),
        ("listSpacing", before.list_spacing, after.list_spacing),
    ] {
        if a != b {
            out.insert(key, Value::Float(b));
        }
    }
    if before.truncate != after.truncate {
        out.insert("textTruncation", wire(if after.truncate { "ENDING" } else { "DISABLED" }));
    }
    if before.max_lines != after.max_lines {
        out.insert("maxLines", Value::Int(after.max_lines.unwrap_or(0) as i32));
    }
    if before.trim != after.trim {
        out.insert("leadingTrim", wire(if after.trim { "CAP_HEIGHT" } else { "NONE" }));
    }
}

/// Characters, runs and lists. `text.style` must already be up to date.
pub fn apply_data(text: &mut TextBlock, data: &Value) {
    let Some(characters) = name_at(data, "characters") else { return };
    text.characters = characters.into();
    text.lines = data.get("lines").map_or(&[][..], items).iter().map(read_line).collect();
    text.runs = read_runs(&text.style, characters, data);
}

fn read_line(value: &Value) -> Line {
    Line {
        list: name_at(value, "lineType").and_then(ListKind::from_wire).unwrap_or_default(),
        indent: num_at(value, "indentationLevel").unwrap_or(0.0).clamp(0.0, 32.0) as u32,
    }
}

/// Files have one style for every code point, while runs start at an offset in UTF-16.
fn read_runs(base: &Arc<Style>, characters: &str, data: &Value) -> Arc<[Run]> {
    let ids = data.get("characterStyleIDs").map_or(&[][..], items);
    let table = data.get("styleOverrideTable").map_or(&[][..], items);
    if ids.iter().all(|id| id.as_u32().unwrap_or(0) == 0) {
        return Arc::from([]);
    }
    let mut runs: Vec<Run> = Vec::new();
    let mut last = None;
    // Characters past the end of the list have the base style.
    let ids = ids.iter().map(|id| id.as_u32().unwrap_or(0)).chain([0]);
    let starts = characters.chars().scan(0, |at, c| Some(std::mem::replace(at, *at + c.len_utf16() as u32)));
    for (at, id) in starts.zip(ids) {
        if last == Some(id) {
            continue;
        }
        last = Some(id);
        let entry = table.iter().find(|t| t.get("styleID").and_then(Value::as_u32) == Some(id));
        let style = match entry {
            Some(Value::Object(fields)) if id != 0 => {
                let mut style = Style::clone(base);
                for (key, value) in fields.iter() {
                    if key == "fillPaints" {
                        style.fills = Some(paint::read_paints(value));
                    } else {
                        apply_style(&mut style, key, value);
                    }
                }
                Arc::new(style)
            }
            _ => base.clone(),
        };
        runs.push(Run { start: at, style });
    }
    runs.into()
}

/// After the base style changed, carry the change into runs that did not override it.
pub fn rebase(runs: &Arc<[Run]>, old: &Style, new: &Style) -> Arc<[Run]> {
    if runs.is_empty() || old == new {
        return runs.clone();
    }
    let mut difference = Fields::new();
    write_style(&mut difference, old, new);
    runs.iter()
        .map(|run| {
            let mut own = Fields::new();
            write_style(&mut own, old, &run.style);
            let mut style = Style::clone(&run.style);
            for (key, value) in difference.iter().filter(|(key, _)| !own.contains_key(key)) {
                apply_style(&mut style, key, value);
            }
            Run { start: run.start, style: Arc::new(style) }
        })
        .collect()
}

pub fn write_data(text: &TextBlock) -> Value {
    let mut out = Fields::new();
    out.insert("characters", Value::Str(text.characters.to_string()));
    let line = |l: &Line| {
        object([("lineType", wire(l.list.wire())), ("indentationLevel", Value::Int(l.indent as i32))])
    };
    if text.lines.iter().any(|l| *l != Line::default()) {
        out.insert("lines", Value::Array(text.lines.iter().map(line).collect()));
    }
    if text.runs.iter().any(|r| r.style != text.style) {
        write_runs(&mut out, text);
    }
    Value::Object(out)
}

fn write_runs(out: &mut Fields, text: &TextBlock) {
    let mut styles: Vec<&Arc<Style>> = Vec::new();
    let mut ids = Vec::with_capacity(text.characters.len());
    let (mut runs, mut at, mut id) = (text.runs.iter().peekable(), 0, 0);
    for c in text.characters.chars() {
        while let Some(run) = runs.next_if(|run| run.start <= at) {
            id = if run.style == text.style {
                0
            } else {
                let known = styles.iter().position(|s| **s == run.style);
                known.unwrap_or_else(|| {
                    styles.push(&run.style);
                    styles.len() - 1
                }) + 1
            };
        }
        ids.push(Value::Uint(id as u32));
        at += c.len_utf16() as u32;
    }
    let table = styles.iter().enumerate().map(|(i, style)| {
        let mut entry = Fields::new();
        entry.insert("styleID", Value::Uint(i as u32 + 1));
        write_style(&mut entry, &text.style, style);
        if let Some(fills) = &style.fills {
            entry.insert("fillPaints", paint::write_paints(fills, None));
        }
        Value::Object(entry)
    });
    out.insert("styleOverrideTable", Value::Array(table.collect()));
    out.insert("characterStyleIDs", Value::Array(ids));
}

/// A glyph outline the writing program stored, in units of the font size with y up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StoredGlyph {
    pub blob: u32,
    pub at: [f32; 2],
    pub size: f32,
    /// Which character it draws, counted by code point.
    pub character: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StoredLine {
    pub at: [f32; 2],
    pub width: f32,
    pub top: f32,
    pub height: f32,
    pub ascent: f32,
    pub start: u32,
    pub end: u32,
}

/// Text layout as the writing program computed it. It stands in while a font is missing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StoredText {
    pub glyphs: Vec<StoredGlyph>,
    pub lines: Vec<StoredLine>,
    pub size: [f32; 2],
}

pub fn read_glyphs(derived: &Value) -> Option<StoredText> {
    let unit = |value: &Value, key| value.get(key).and_then(Value::as_u32).unwrap_or(0);
    let glyph = |g: &Value| {
        Some(StoredGlyph {
            blob: g.get("commandsBlob")?.as_u32()?,
            at: g.get("position").and_then(read_vector)?,
            size: num_at(g, "fontSize")?,
            character: unit(g, "firstCharacter"),
        })
    };
    let line = |b: &Value| {
        Some(StoredLine {
            at: b.get("position").and_then(read_vector)?,
            width: num_at(b, "width").unwrap_or(0.0),
            top: num_at(b, "lineY")?,
            height: num_at(b, "lineHeight")?,
            ascent: num_at(b, "lineAscent").unwrap_or(0.0),
            start: unit(b, "firstCharacter"),
            end: unit(b, "endCharacter"),
        })
    };
    let list = |key| derived.get(key).map_or(&[][..], items);
    Some(StoredText {
        glyphs: list("glyphs").iter().filter_map(glyph).collect(),
        lines: list("baselines").iter().filter_map(line).collect(),
        size: derived.get("layoutSize").and_then(read_vector)?,
    })
}
