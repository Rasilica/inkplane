//! How large a box is, how it follows its parent, and where it is pinned.

use super::{Page, grid};
use super::flow::{Flow, Place, display};
use super::look::{self, get, len};
use super::value::{call, commas, px, words};
use serde_json::{Value, json};

/// The sides of `margin`, `padding` and so on in px; percentages are of the parent's width.
pub fn sides(page: &Page, node: usize, key: &str, full: Option<f32>) -> [f32; 4] {
    let style = &page.styles[node];
    let u = look::units(style, page.viewport, full);
    ["top", "right", "bottom", "left"].map(|s| len(style, &format!("{key}-{s}"), u))
}

pub fn padding(page: &Page, node: usize, full: Option<f32>) -> [f32; 4] {
    let style = &page.styles[node];
    let border = look::borders(style, look::units(style, page.viewport, full));
    let pad = sides(page, node, "padding", full);
    std::array::from_fn(|i| pad[i].max(0.0) + border[i])
}

/// A width or height of the border box, `full` being what 100% means.
pub fn extent(page: &Page, node: usize, key: &str, full: Option<f32>) -> Option<f32> {
    let style = &page.styles[node];
    let n = px(get(style, key), look::units(style, page.viewport, full))?.max(0.0);
    if get(style, "box-sizing") == "border-box" {
        return Some(n);
    }
    let pad = padding(page, node, None);
    Some(n + if key.ends_with("width") { pad[1] + pad[3] } else { pad[0] + pad[2] })
}

pub fn grow(page: &Page, node: usize) -> f32 {
    get(&page.styles[node], "flex-grow").parse().unwrap_or(0.0)
}

/// Whether a child of a row takes a part of what is left.
pub fn grows(page: &Page, node: usize) -> bool {
    let cell = matches!(page.dom.nodes[node].tag.as_str(), "td" | "th");
    grow(page, node) > 0.0 && get(&page.styles[node], "width") != "100%" || cell && extent(page, node, "width", Some(1.0)).is_none()
}

/// Width, height and how each follows the parent.
pub fn size(page: &mut Page, node: usize, made: &mut Value, at: Place) {
    let style = &page.styles[node];
    let full = get(style, "width") == "100%";
    let mut width = extent(page, node, "width", at.full).filter(|_| !full);
    if at.flow == Flow::Row {
        width = width.or_else(|| extent(page, node, "flex-basis", at.full).filter(|w| *w > 0.0 && grow(page, node) == 0.0));
    }
    let height = extent(page, node, "height", None);
    let own = get(&page.styles[node], "align-self").to_owned();
    let own = own.as_str();
    if let Some(align) = (at.flow != Flow::Grid).then_some(own).and_then(|o| match o { "center" => Some("CENTER"), "start" | "flex-start" => Some("MIN"), "end" | "flex-end" => Some("MAX"), _ => None }) {
        made["layoutAlign"] = json!(align);
    }
    let at = Place { stretch: match own { "" | "auto" => at.stretch, o => o == "stretch" }, ..at };
    let shrinks = display(page, node).starts_with("inline") && !at.blocks;
    let cell = matches!(page.dom.nodes[node].tag.as_str(), "td" | "th");
    let wide = match (width, at.flow) {
        _ if full => "FILL",
        (Some(_), _) => "FIXED",
        (None, Flow::Row) if grow(page, node) > 0.0 || cell => "FILL",
        (None, Flow::Row) => "HUG",
        (None, Flow::Column) if !at.stretch || shrinks => "HUG",
        _ => "FILL",
    };
    let tall = match height {
        Some(_) => "FIXED",
        None if at.flow != Flow::Column && at.stretch => "FILL",
        None if at.flow == Flow::Column && grow(page, node) > 0.0 => "FILL",
        None => "HUG",
    };
    if at.flow != Flow::Grid && grow(page, node) > 0.0 && grow(page, node) != 1.0 {
        made["layoutGrow"] = json!(grow(page, node).min(1000.0));
    }
    let mut sizing = [wide, tall];
    if at.flow == Flow::Grid {
        for (axis, key) in ["gridChildHorizontalAlign", "gridChildVerticalAlign"].into_iter().enumerate() {
            let Some(align) = grid::in_cell(page, node, axis) else { continue };
            made[key] = json!(align);
            sizing[axis] = if sizing[axis] == "FILL" { "HUG" } else { sizing[axis] };
        }
    }
    made["layoutSizingHorizontal"] = json!(sizing[0]);
    made["layoutSizingVertical"] = json!(sizing[1]);
    for (key, value) in [("width", width), ("height", height)] {
        if let Some(v) = value {
            made[key] = json!(v);
        }
    }
    for (css, key) in [("min-width", "minWidth"), ("max-width", "maxWidth"), ("min-height", "minHeight"), ("max-height", "maxHeight")] {
        let base = at.full.filter(|_| css.ends_with("width"));
        if let Some(v) = extent(page, node, css, base) {
            made[key] = json!(v);
        }
    }
    if let Some((w, h)) = get(&page.styles[node], "aspect-ratio").split_once('/').map(|(w, h)| (w.trim().parse::<f32>(), h.trim().parse::<f32>())).and_then(|(w, h)| Some((w.ok()?, h.ok()?)))
        && let (Some(wide), None) = (width, height)
        && w > 0.0
    {
        made["height"] = json!(wide * h / w);
        made["layoutSizingVertical"] = json!("FIXED");
    }
}

/// Places a layer on top of its parent.
pub fn pinned(page: &mut Page, node: usize, made: &mut Value) {
    let style = &page.styles[node];
    let u = look::units(style, page.viewport, None);
    let side = |key: &str| {
        let v = get(style, key);
        match v.strip_suffix('%').and_then(|p| p.parse::<f32>().ok()) {
            Some(share) => json!({"share": share / 100.0}),
            None => json!(px(v, u)),
        }
    };
    let mut inset = ["top", "right", "bottom", "left"].map(side);
    if get(style, "width") == "100%" {
        (inset[1], inset[3]) = (json!(0.0), json!(0.0));
    }
    made["layoutPositioning"] = json!("ABSOLUTE");
    if made["type"] == "TEXT" && made.get("width").is_none() {
        made["textAutoResize"] = json!("WIDTH_AND_HEIGHT");
    }
    made["inset"] = json!(inset);
    for axis in ["layoutSizingHorizontal", "layoutSizingVertical"] {
        if made[axis] == "FILL" {
            made.as_object_mut().map(|o| o.remove(axis));
        }
    }
    let half = |v: &str| v.strip_suffix('%').and_then(|v| v.trim().parse::<f32>().ok()).map_or(0.0, |v| v / 100.0);
    for part in words(get(style, "transform")) {
        let shift = match call(part) {
            Some(("translate", a)) => commas(a).iter().map(|v| half(v)).collect(),
            Some(("translateX", a)) => vec![half(a), 0.0],
            Some(("translateY", a)) => vec![0.0, half(a)],
            _ => continue,
        };
        made["shift"] = json!([shift.first(), shift.get(1).copied().unwrap_or(0.0)]);
    }
}
