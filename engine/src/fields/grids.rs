//! Layout guides of a frame.

use super::{items, name, name_at, num_at, parts::{read_color, write_color}, wire};
use crate::{
    kiwi::{Fields, Value},
    node::*,
};
use std::sync::Arc;

/// How the format says that a guide has as many sections as fit.
const AUTO: i32 = i32::MAX;

pub fn read(value: &Value) -> Arc<[LayoutGrid]> {
    items(value).iter().enumerate().filter_map(|(at, v)| one(v, at)).collect()
}

fn one(value: &Value, at: usize) -> Option<LayoutGrid> {
    let align = GuideAlign::from_wire(name_at(value, "type")?)?;
    let is_grid = name_at(value, "pattern") == Some("GRID");
    let kind = match value.get("axis").and_then(name) {
        _ if is_grid => GuideKind::Grid,
        Some("Y") => GuideKind::Rows,
        _ => GuideKind::Columns,
    };
    let or = LayoutGrid::default();
    Some(LayoutGrid {
        kind,
        align,
        visible: value.get("visible").and_then(Value::as_bool).unwrap_or(true),
        count: match num_at(value, "numSections") {
            Some(n) if n >= AUTO as f32 => None,
            Some(n) => Some(n.max(0.0) as u32),
            None => Some(1),
        },
        offset: num_at(value, "offset").unwrap_or(0.0),
        size: num_at(value, "sectionSize").unwrap_or(0.0).max(0.0),
        gutter: num_at(value, "gutterSize").unwrap_or(0.0).max(0.0),
        color: value.get("color").and_then(read_color).unwrap_or(or.color),
        origin: Slot::new(at, false),
    })
}

/// Guides this engine cannot read are carried over from the raw list.
pub fn write(after: &[LayoutGrid], raw: Option<&Value>) -> Value {
    let raw = raw.map_or(&[][..], items);
    let mut out: Vec<Value> = after.iter().map(|grid| record(grid, grid.origin.of(raw))).collect();
    out.extend(raw.iter().filter(|v| one(v, 0).is_none()).cloned());
    Value::Array(out)
}

fn record(grid: &LayoutGrid, raw: Option<&Value>) -> Value {
    let mut out = match raw {
        Some(Value::Object(fields)) => fields.clone(),
        _ => Fields::new(),
    };
    let old = raw.and_then(|v| one(v, 0));
    if old.as_ref() == Some(grid) {
        return Value::Object(out);
    }
    out.insert("type", wire(grid.align.wire()));
    out.insert("axis", wire(if grid.kind == GuideKind::Rows { "Y" } else { "X" }));
    out.insert("pattern", wire(if grid.kind == GuideKind::Grid { "GRID" } else { "STRIPES" }));
    out.insert("visible", Value::Bool(grid.visible));
    out.insert("color", write_color(grid.color));
    let old = old.unwrap_or(LayoutGrid { count: Some(u32::MAX), offset: f32::NAN, size: f32::NAN, gutter: f32::NAN, ..grid.clone() });
    // A number that was changed no longer comes from its variable.
    for (key, bound, value, was) in [
        ("offset", "offsetVar", grid.offset, old.offset),
        ("sectionSize", "sectionSizeVar", grid.size, old.size),
        ("gutterSize", "gutterSizeVar", grid.gutter, old.gutter),
    ] {
        if value != was {
            out.insert(key, Value::Float(value));
            out.shift_remove(bound);
        }
    }
    if grid.count != old.count {
        out.insert("numSections", Value::Int(grid.count.map_or(AUTO, |n| i32::try_from(n).unwrap_or(AUTO - 1))));
        out.shift_remove("numSectionsVar");
    }
    Value::Object(out)
}
