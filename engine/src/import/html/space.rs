//! Margins as one spacing for all, and as see-through frames around the children that need more.

use super::Page;
use serde_json::{Value, json};

/// A child with what the parent needs to space it.
pub struct Item {
    pub layer: Value,
    /// Top, right, bottom, left.
    pub margin: [f32; 4],
    /// Which of them take what is left.
    pub auto: [bool; 4],
    pub order: i64,
    /// Keeps its width when there is too little room.
    pub rigid: bool,
}

impl Item {
    pub fn plain(layer: Value) -> Self {
        Self { layer, margin: [0.0; 4], auto: [false; 4], order: 0, rigid: false }
    }
}

/// Where a child goes between two margins that may take what is left.
fn side(start: bool, end: bool) -> Option<&'static str> {
    match (start, end) {
        (true, true) => Some("CENTER"),
        (true, false) => Some("MAX"),
        (false, true) => Some("MIN"),
        _ => None,
    }
}

/// How the parent lays out its children.
#[derive(Clone, Copy)]
pub struct Line<'a> {
    pub row: bool,
    /// Margins add up instead of falling together.
    pub adds: bool,
    pub gap: f32,
    /// Where children go across the line.
    pub cross: &'a str,
}

pub fn spaced(page: &mut Page, items: Vec<Item>, line: Line) -> (f32, Vec<Value>) {
    let Line { row, adds, gap, cross } = line;
    let (start, end) = if row { (3, 1) } else { (0, 2) };
    let gaps: Vec<f32> = items.windows(2).map(|p| {
        let (a, b) = (p[0].margin[end], p[1].margin[start]);
        if adds { a + b + gap } else { a.max(b) }
    }).collect();
    if gaps.iter().any(|g| *g < 0.0) || items.iter().any(|i| i.margin.iter().any(|m| *m < 0.0)) {
        page.drawing.skip("negative margin");
    }
    let spacing = gaps.iter().copied().reduce(f32::min).unwrap_or(0.0).max(0.0);
    let count = items.len();
    let along = if row { "layoutSizingHorizontal" } else { "layoutSizingVertical" };
    // A child that grows leaves nothing for margins.
    let free = adds && items.iter().all(|i| i.layer[along] != "FILL");
    let children = items.into_iter().enumerate().map(|(i, item)| {
        let mut pad = item.margin;
        pad[start] = if i == 0 { item.margin[start] } else { gaps[i - 1] - spacing };
        pad[end] = if i + 1 == count { item.margin[end] } else { 0.0 };
        let pad = pad.map(|p| p.max(0.0));
        let auto = item.auto;
        let [mut wide, mut tall] = [side(auto[3], auto[1]), side(auto[0], auto[2])];
        *(if row { &mut wide } else { &mut tall }) = if row { wide } else { tall }.filter(|_| free);
        // Across the line only a flex box has room above and below.
        tall = tall.filter(|_| adds);
        if wide.is_none() && tall.is_none() && pad.iter().all(|p| *p == 0.0) {
            return item.layer;
        }
        let mut layer = item.layer;
        let own = layer.as_object_mut().filter(|_| row).and_then(|l| l.shift_remove("layoutAlign"));
        let fills = |key: &str| layer[key] == "FILL";
        let sizing = |on: bool| if on { "FILL" } else { "HUG" };
        let mut around = json!({"type": "FRAME", "name": "Space", "fills": [], "layoutMode": "VERTICAL", "padding": pad,
            "counterAxisAlignItems": wide.unwrap_or(if row { "MIN" } else { cross }), "primaryAxisAlignItems": tall.unwrap_or("MIN"),
            "layoutSizingHorizontal": sizing(!row || wide.is_some() || fills("layoutSizingHorizontal")),
            "layoutSizingVertical": sizing(tall.is_some() || fills("layoutSizingVertical"))});
        if let Some(own) = own {
            around["layoutAlign"] = own;
        }
        around["children"] = json!([layer]);
        around
    }).collect();
    (spacing, children)
}
