//! Which children of a row give way when they do not fit. Browsers shrink them; auto layout has to
//! be told which ones share the room.

use crate::import::diagram::width_of;
use serde_json::{Value, json};

fn number(layer: &Value, key: &str) -> Option<f32> {
    layer[key].as_f64().map(|n| n as f32)
}

/// About how wide a layer is when nothing holds it back.
pub fn natural(layer: &Value) -> f32 {
    let hugs = layer["layoutSizingHorizontal"] == "HUG" || layer.get("width").is_none();
    if let Some(width) = number(layer, "width").filter(|_| !hugs) {
        return width;
    }
    let own = if let Some(text) = layer["characters"].as_str() {
        let size = layer["fontSize"].as_f64().unwrap_or(16.0);
        // The estimate is on the wide side.
        text.lines().map(|line| width_of(line, size)).fold(0.0, f64::max) as f32 * 0.9
    } else {
        let flowing = layer["children"].as_array().into_iter().flatten().filter(|c| c["layoutPositioning"] != "ABSOLUTE");
        let widths: Vec<f32> = flowing.map(natural).collect();
        let pad = |i: usize| layer["padding"][i].as_f64().unwrap_or(0.0) as f32;
        let inside = if layer["layoutMode"] == "HORIZONTAL" {
            widths.iter().sum::<f32>() + number(layer, "itemSpacing").unwrap_or(0.0) * widths.len().saturating_sub(1) as f32
        } else {
            widths.iter().copied().fold(0.0, f32::max)
        };
        inside + pad(1) + pad(3)
    };
    own.min(number(layer, "maxWidth").unwrap_or(f32::INFINITY)).max(number(layer, "minWidth").unwrap_or(0.0))
}

/// About how high a layer is that gets `room` across.
pub fn height(layer: &Value, room: f32) -> f32 {
    let text = layer["characters"].as_str();
    if let Some(height) = number(layer, "height").filter(|_| layer["layoutSizingVertical"] != "HUG" && text.is_none()) {
        return height;
    }
    let width = number(layer, "width").filter(|_| layer["layoutSizingHorizontal"] != "HUG").unwrap_or(room).max(1.0);
    if let Some(text) = text {
        let size = layer["fontSize"].as_f64().unwrap_or(16.0);
        let line = number(layer, "lineHeight").unwrap_or(size as f32 * 1.2);
        return text.lines().map(|l| (width_of(l, size) as f32 * 0.9 / width).ceil().max(1.0) * line).sum();
    }
    let pad = |i: usize| layer["padding"][i].as_f64().unwrap_or(0.0) as f32;
    let inner = (width - pad(1) - pad(3)).max(1.0);
    let flowing: Vec<&Value> = layer["children"].as_array().into_iter().flatten().filter(|c| c["layoutPositioning"] != "ABSOLUTE").collect();
    let inside = if layer["layoutMode"] == "VERTICAL" {
        flowing.iter().map(|c| height(c, inner)).sum::<f32>() + number(layer, "itemSpacing").unwrap_or(0.0) * flowing.len().saturating_sub(1) as f32
    } else {
        flowing.iter().map(|c| height(c, natural(c).min(inner))).fold(0.0, f32::max)
    };
    (inside + pad(0) + pad(2)).max(number(layer, "minHeight").unwrap_or(0.0))
}

/// Whether there are words in it that can go on in a new line.
fn wraps(layer: &Value) -> bool {
    layer["characters"].as_str().is_some_and(|t| t.trim().contains(char::is_whitespace)) || layer["children"].as_array().is_some_and(|c| c.iter().any(wraps))
}

/// Makes a layer take the room it is given, and the texts below it with it.
fn fill(layer: &mut Value) {
    layer["layoutSizingHorizontal"] = json!("FILL");
    if layer["type"] == "TEXT" {
        layer["textAutoResize"] = json!("HEIGHT");
        layer.as_object_mut().map(|l| l.remove("maxWidth"));
    }
    if layer["layoutMode"] != "VERTICAL" {
        return;
    }
    for child in layer["children"].as_array_mut().into_iter().flatten() {
        if child["type"] == "TEXT" && child["layoutPositioning"] != "ABSOLUTE" && child["layoutSizingHorizontal"] == "HUG" {
            fill(child);
        }
    }
}

/// Lets the widest children with words share the room when all together need more. `items` come
/// with the width of their margins and whether they keep their own.
pub fn shrink(items: Vec<(&mut Value, f32, bool)>, room: f32, gap: f32) {
    if items.iter().any(|(layer, ..)| layer["layoutSizingHorizontal"] == "FILL" && wraps(layer)) {
        return;
    }
    let count = items.len() as f32;
    let widths: Vec<f32> = items.iter().map(|(layer, margin, _)| natural(layer) + margin).collect();
    let free = room - gap * (count - 1.0);
    if widths.iter().sum::<f32>() <= free {
        return;
    }
    let widest = widths.iter().zip(&items).filter(|(_, i)| !i.2).map(|(w, _)| *w).fold(0.0, f32::max);
    for ((layer, _, rigid), width) in items.into_iter().zip(widths) {
        let gives = !rigid && layer["layoutSizingHorizontal"] == "HUG" && wraps(layer);
        if gives && (width > free / count || width == widest) {
            fill(layer);
        }
    }
}
