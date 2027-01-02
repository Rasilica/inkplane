//! How the blocks of a spec look: each is a layer in the column of its frame.

use super::words::{MONO, Words};
use crate::api::Object;
use serde_json::{Value, json};

const TEXT: &str = "#1F2328";
const QUIET: &str = "#57606A";
const LINE: &str = "#D0D7DE";
const SHADE: &str = "#F6F8FA";
/// Font size and weight of the six headings.
const HEADINGS: [(f32, u16); 6] = [(32.0, 700), (24.0, 700), (20.0, 600), (17.0, 600), (15.0, 600), (14.0, 600)];
pub const SIZE: f32 = 15.0;
pub const PADDING: f32 = 48.0;
/// A tone of a quote with its color.
pub const TONES: [(&str, &str); 5] = [("NOTE", "#0969DA"), ("TIP", "#1A7F37"), ("IMPORTANT", "#8250DF"), ("WARNING", "#9A6700"), ("CAUTION", "#CF222E")];

pub fn layer(value: Value) -> Object {
    match value {
        Value::Object(map) => map,
        _ => Object::new(),
    }
}

/// A text as wide as the column.
fn text(words: &Words, size: f32, weight: u16, line: &str, block: Value) -> Object {
    let mut out = layer(json!({
        "type": "TEXT", "characters": words.text(), "fontSize": size, "fontWeight": weight, "lineHeight": line,
        "fills": TEXT, "textAutoResize": "HEIGHT", "layoutSizingHorizontal": "FILL",
    }));
    let ranges = words.ranges();
    if !ranges.is_empty() {
        out.insert("styledRanges".into(), ranges.into());
    }
    if !block.is_null() {
        out.insert("block".into(), block);
    }
    out
}

pub fn heading(words: &Words, level: usize) -> Object {
    let (size, weight) = HEADINGS[(level - 1).min(5)];
    let bare = Words(words.0.iter().map(|(c, look)| (*c, super::words::Look { bold: false, ..look.clone() })).collect());
    text(&bare, size, weight, "135%", json!({"kind": "heading", "level": level}))
}

pub fn paragraph(words: &Words) -> Object {
    text(words, SIZE, 400, "165%", json!({"kind": "text"}))
}

/// One text for a whole list, with the kind and depth of each line.
pub fn items(words: &Words, lines: Vec<Value>, start: Option<u64>) -> Object {
    let mut block = json!({"kind": "list"});
    if let Some(start) = start.filter(|n| *n != 1) {
        block["start"] = start.into();
    }
    let mut out = text(words, SIZE, 400, "165%", block);
    out.insert("lists".into(), lines.into());
    out
}

/// Text that is shown as it was written.
pub fn code(source: &str, name: &str, block: Value) -> Object {
    let mut inside = text(&Words::default(), 13.0, 400, "160%", Value::Null);
    inside.insert("characters".into(), source.into());
    inside.insert("fontFamily".into(), MONO.into());
    layer(json!({
        "type": "FRAME", "name": name, "block": block, "layoutMode": "VERTICAL", "padding": [12, 16, 12, 16], "cornerRadius": 6,
        "fills": SHADE, "layoutSizingHorizontal": "FILL", "layoutSizingVertical": "HUG", "children": [inside],
    }))
}

pub fn rule() -> Object {
    layer(json!({"type": "RECTANGLE", "name": "Rule", "height": 1, "fills": LINE, "layoutSizingHorizontal": "FILL", "block": {"kind": "rule"}}))
}

pub fn quote(tone: Option<&str>, mut children: Vec<Object>) -> Object {
    let mut block = json!({"kind": "quote"});
    let color = TONES.iter().find(|t| Some(t.0) == tone);
    if let Some((name, color)) = color {
        block["tone"] = (*name).into();
        let mut words = Words::default();
        words.push(&crate::api::default_name(name), &Default::default());
        let mut label = text(&words, 13.0, 600, "150%", json!({"kind": "label"}));
        label.insert("fills".into(), (*color).into());
        children.insert(0, label);
    } else {
        children.iter_mut().filter(|c| c.get("type").is_some_and(|t| t == "TEXT")).for_each(|c| {
            c.insert("fills".into(), QUIET.into());
        });
    }
    layer(json!({
        "type": "FRAME", "name": "Quote", "block": block, "layoutMode": "VERTICAL", "itemSpacing": 8, "padding": [2, 0, 2, 16], "fills": [],
        "strokes": color.map_or(LINE, |c| c.1), "strokeWeights": [0, 0, 0, 3], "strokeAlign": "INSIDE",
        "layoutSizingHorizontal": "FILL", "layoutSizingVertical": "HUG", "children": children,
    }))
}

/// Rows of cells that share the width. The first row is the head.
pub fn table(rows: &[Vec<Words>], align: &[&str]) -> Object {
    let cell = |(column, words): (usize, &Words), is_head: bool| {
        let mut inside = text(words, 14.0, if is_head { 600 } else { 400 }, "150%", Value::Null);
        if let Some(side @ ("CENTER" | "RIGHT")) = align.get(column).copied() {
            inside.insert("textAlignHorizontal".into(), side.into());
        }
        json!({
            "type": "FRAME", "name": "Cell", "layoutMode": "VERTICAL", "padding": [8, 12, 8, 12], "fills": if is_head { json!(SHADE) } else { json!([]) },
            "strokes": LINE, "strokeWeights": [0, if column + 1 < align.len() { 1 } else { 0 }, 0, 0], "strokeAlign": "INSIDE",
            "layoutSizingHorizontal": "FILL", "layoutSizingVertical": "FILL", "children": [inside],
        })
    };
    let row = |(index, cells): (usize, &Vec<Words>)| {
        json!({
            "type": "FRAME", "name": if index == 0 { "Head" } else { "Row" }, "layoutMode": "HORIZONTAL", "fills": [],
            "strokes": LINE, "strokeWeights": [if index == 0 { 0 } else { 1 }, 0, 0, 0], "strokeAlign": "INSIDE",
            "layoutSizingHorizontal": "FILL", "layoutSizingVertical": "HUG",
            "children": cells.iter().enumerate().map(|c| cell(c, index == 0)).collect::<Vec<_>>(),
        })
    };
    layer(json!({
        "type": "FRAME", "name": "Table", "block": {"kind": "table", "align": align}, "layoutMode": "VERTICAL", "fills": [], "cornerRadius": 6, "clipsContent": true,
        "strokes": LINE, "strokeWeight": 1, "strokeAlign": "INSIDE", "layoutSizingHorizontal": "FILL", "layoutSizingVertical": "HUG",
        "children": rows.iter().enumerate().map(row).collect::<Vec<_>>(),
    }))
}

/// A picture as large as it is, but no wider than the column.
pub fn picture(hash: &str, alt: &str, size: [u32; 2], width: f32) -> Object {
    let [w, h] = size.map(|v| v.max(1) as f32);
    let scale = (width / w).min(1.0);
    let name = if alt.is_empty() { "Picture" } else { alt };
    layer(json!({
        "type": "RECTANGLE", "name": name, "width": w * scale, "height": h * scale, "block": {"kind": "picture", "alt": alt},
        "fills": [{"type": "IMAGE", "image": hash, "scaleMode": "FILL"}],
    }))
}

/// A row for each variable: its color, which follows the variable, its name and its value.
pub fn tokens(collection: Option<&str>, rows: &[(String, String, Value)]) -> Object {
    let label = |words: &str, family: &str, color: &str| {
        json!({"type": "TEXT", "characters": words, "fontSize": 13, "fontFamily": family, "fills": color, "lineHeight": "150%", "textAutoResize": "HEIGHT", "layoutSizingHorizontal": "FILL"})
    };
    let row = |(id, name, value): &(String, String, Value)| {
        let shown = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
        let mut children = vec![label(name, "Inter", TEXT), label(&shown, MONO, QUIET)];
        if value.as_str().is_some_and(|v| v.starts_with('#')) {
            children.insert(0, json!({
                "type": "RECTANGLE", "name": "Color", "width": 24, "height": 24, "cornerRadius": 4, "fills": [{"type": "SOLID", "color": value, "variable": id}],
                "strokes": "#0000001F", "strokeWeight": 1, "strokeAlign": "INSIDE",
            }));
        }
        json!({
            "type": "FRAME", "name": name, "layoutMode": "HORIZONTAL", "itemSpacing": 12, "padding": [6, 0, 6, 0], "counterAxisAlignItems": "CENTER", "fills": [],
            "layoutSizingHorizontal": "FILL", "layoutSizingVertical": "HUG", "children": children,
        })
    };
    let mut block = json!({"kind": "tokens"});
    if let Some(name) = collection {
        block["collection"] = name.into();
    }
    layer(json!({
        "type": "FRAME", "name": "Tokens", "block": block, "layoutMode": "VERTICAL", "fills": [], "layoutSizingHorizontal": "FILL", "layoutSizingVertical": "HUG",
        "children": rows.iter().map(row).collect::<Vec<_>>(),
    }))
}
