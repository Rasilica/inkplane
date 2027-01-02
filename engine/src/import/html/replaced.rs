//! Elements that are not made of their children: pictures, drawings, form fields and rules.

use super::Page;
use super::flow::{Flow, Place};
use super::sizing::{extent, grow};
use super::look::{self, get};
use serde_json::{Value, json};
use std::io::Cursor;

/// `None` for an ordinary element; a null layer for one that shows nothing.
pub fn layer(page: &mut Page, node: usize, at: Place) -> Option<Value> {
    let mut made = match page.dom.nodes[node].tag.as_str() {
        "img" => picture(page, node, at),
        "svg" => drawing(page, node, at),
        "input" | "textarea" | "select" => field(page, node, at),
        "hr" => rule(page, node, at),
        "progress" => progress(page, node),
        "video" | "canvas" | "iframe" | "audio" | "object" => {
            page.drawing.skip(&format!("element {}", page.dom.nodes[node].tag));
            Value::Null
        }
        _ => return None,
    };
    if !made.is_null() {
        let style = &page.styles[node];
        look::common(&mut made, style, look::units(style, page.viewport, at.full), page.drawing);
    }
    Some(made)
}

/// The size from the style, else from the attributes.
fn given(page: &Page, node: usize, key: &str, full: Option<f32>) -> Option<f32> {
    let attr = || page.dom.nodes[node].attr(key)?.trim_end_matches("px").parse::<f32>().ok().filter(|n| n.is_finite() && *n >= 0.0);
    extent(page, node, key, full).or_else(attr).map(|n| n.min(100_000.0))
}

fn picture(page: &mut Page, node: usize, at: Place) -> Value {
    let n = &page.dom.nodes[node];
    let url = n.attr("src").unwrap_or("").to_owned();
    let name = n.attr("alt").filter(|a| !a.is_empty()).unwrap_or("img").to_owned();
    let found = look::content(&url, page.drawing);
    if let Some((_, bytes)) = found.as_ref().filter(|(kind, _)| kind.starts_with("image/svg")) {
        return graphic(page, node, at, String::from_utf8_lossy(bytes).into_owned(), name);
    }
    let real = found.and_then(|(_, b)| image::ImageReader::new(Cursor::new(b)).with_guessed_format().ok()?.into_dimensions().ok()).filter(|d| d.0 > 0 && d.1 > 0);
    let (w, h) = (given(page, node, "width", at.full), given(page, node, "height", None));
    let ratio = real.map_or(1.0, |d| d.1 as f32 / d.0 as f32);
    let mut width = w.or_else(|| h.map(|h| h / ratio)).or_else(|| real.map(|d| d.0 as f32)).unwrap_or(150.0);
    if w.is_none() && h.is_none() {
        width = at.full.map_or(width, |f| width.min(f));
    }
    let fit = get(&page.styles[node], "object-fit").to_owned();
    let fill = look::picture(&url, &fit, page.drawing);
    let mut made = json!({"type": "RECTANGLE", "name": name, "width": width, "height": h.unwrap_or(width * ratio), "fills": [fill]});
    let style = &page.styles[node];
    let radius = look::len(style, "border-radius", look::units(style, page.viewport, Some(width)));
    if radius > 0.0 {
        made["cornerRadius"] = json!(radius);
    }
    made
}

fn drawing(page: &mut Page, node: usize, at: Place) -> Value {
    let n = &page.dom.nodes[node];
    let (svg, name) = (n.text.clone(), n.attr("aria-label").unwrap_or("svg").to_owned());
    graphic(page, node, at, svg, name)
}

/// An SVG, as large as the style says, or the drawing itself.
fn graphic(page: &mut Page, node: usize, at: Place, svg: String, name: String) -> Value {
    let inner = super::dom::parse(&svg);
    let attr = |name: &str| inner.nodes.get(1).and_then(|n| n.attr(name)).unwrap_or_default();
    let view: Vec<f32> = attr("viewbox").split([' ', ',']).filter_map(|v| v.parse().ok()).collect();
    let own = |name: &str, side: usize| attr(name).trim_end_matches("px").parse::<f32>().ok().or(view.get(side).copied()).filter(|n| n.is_finite() && *n > 0.0);
    let (width, height) = (given(page, node, "width", at.full), given(page, node, "height", None));
    let ratio = own("height", 3).zip(own("width", 2)).map(|(h, w)| h / w);
    // One side follows the other, as in a picture.
    let (width, height) = match (width, height, ratio) {
        (Some(w), None, Some(ratio)) => (w, w * ratio),
        (None, Some(h), Some(ratio)) => (h / ratio, h),
        _ => (width.or(own("width", 2)).unwrap_or(300.0), height.or(own("height", 3)).unwrap_or(150.0)),
    };
    json!({"type": "SVG", "name": name, "svg": svg, "width": width, "height": height})
}

/// What a form field shows, and whether it is only a hint.
fn shown(page: &Page, node: usize) -> (String, bool) {
    let n = &page.dom.nodes[node];
    let inner = |id: usize| page.dom.nodes[id].kids.iter().map(|&k| page.dom.nodes[k].text.as_str()).collect::<String>().trim().to_owned();
    if n.tag == "select" {
        let options: Vec<usize> = n.kids.iter().copied().filter(|&k| page.dom.nodes[k].tag == "option").collect();
        let chosen = options.iter().find(|&&k| page.dom.nodes[k].attr("selected").is_some()).or(options.first());
        return (chosen.map(|&k| inner(k)).unwrap_or_default(), false);
    }
    let value = if n.tag == "textarea" { inner(node) } else { n.attr("value").unwrap_or("").to_owned() };
    let button = match n.attr("type") {
        Some("submit") => "Submit",
        Some("reset") => "Reset",
        _ => "",
    };
    match (value.is_empty(), n.attr("placeholder")) {
        (false, _) => (value, false),
        (true, Some(hint)) => (hint.to_owned(), true),
        (true, None) => (button.to_owned(), false),
    }
}

fn field(page: &mut Page, node: usize, at: Place) -> Value {
    let n = &page.dom.nodes[node];
    let kind = n.attr("type").unwrap_or("text").to_owned();
    if matches!(kind.as_str(), "checkbox" | "radio") {
        let checked = n.attr("checked").is_some();
        return json!({"type": "RECTANGLE", "name": kind, "width": 13.0, "height": 13.0, "cornerRadius": if kind == "radio" { 6.5 } else { 2.0 },
            "fills": [if checked { "#0A66FFFF" } else { "#FFFFFFFF" }], "strokes": ["#767676FF"], "strokeWeight": 1.0, "strokeAlign": "INSIDE"});
    }
    let (tag, button) = (n.tag.clone(), matches!(kind.as_str(), "submit" | "reset" | "button"));
    let (words, hint) = shown(page, node);
    let style = &page.styles[node];
    let u = look::units(style, page.viewport, at.full);
    let pad = ["top", "right", "bottom", "left"].map(|s| look::len(style, &format!("padding-{s}"), u).max(0.0));
    let color = if hint { "#757575FF".to_owned() } else { look::ink(style) };
    let lines = if tag == "textarea" { 2.0 } else { 1.0 };
    let given = extent(page, node, "height", None);
    let height = given.unwrap_or(u.em * 1.25 * lines + pad[0] + pad[2] + 2.0);
    let tall = if given.is_none() && at.flow == Flow::Row && at.stretch { "FILL" } else { "FIXED" };
    let fills = get(style, "width") == "100%" || at.flow == Flow::Row && grow(page, node) > 0.0 || at.flow == Flow::Grid && at.stretch || at.flow == Flow::Column && at.stretch && get(style, "display") == "block";
    let mut made = json!({"type": "FRAME", "name": tag, "layoutMode": "HORIZONTAL", "padding": pad, "height": height,
        "width": extent(page, node, "width", at.full).unwrap_or(170.0), "counterAxisAlignItems": if lines > 1.0 { "MIN" } else { "CENTER" },
        "layoutSizingHorizontal": if fills { "FILL" } else { "FIXED" }, "layoutSizingVertical": tall, "clipsContent": true});
    if button {
        made["primaryAxisAlignItems"] = json!("CENTER");
        if !fills && extent(page, node, "width", at.full).is_none() {
            made["layoutSizingHorizontal"] = json!("HUG");
            made.as_object_mut().map(|m| m.remove("width"));
        }
    }
    look::apply(&mut made, style, u, page.drawing);
    if !words.is_empty() {
        made["children"] = json!([{"type": "TEXT", "name": words, "characters": words, "fontSize": u.em, "fills": [color], "textAutoResize": "WIDTH_AND_HEIGHT"}]);
    }
    made
}

fn rule(page: &mut Page, node: usize, at: Place) -> Value {
    let style = &page.styles[node];
    let border = look::borders(style, look::units(style, page.viewport, at.full));
    let color = look::seen(style, "border-top-color").or_else(|| look::seen(style, "background-color"));
    let height = extent(page, node, "height", None).unwrap_or(0.0).max(border[0] + border[2]).max(1.0);
    let mut made = json!({"type": "RECTANGLE", "name": "hr", "height": height, "width": at.full.unwrap_or(100.0), "fills": color.into_iter().collect::<Vec<_>>()});
    if at.flow == Flow::Column {
        made["layoutSizingHorizontal"] = json!("FILL");
    }
    made
}

fn progress(page: &mut Page, node: usize) -> Value {
    let n = &page.dom.nodes[node];
    let number = |key: &str, other: f32| n.attr(key).and_then(|v| v.parse::<f32>().ok()).unwrap_or(other);
    let done = (number("value", 0.0) / number("max", 1.0).max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
    let width = given(page, node, "width", None).unwrap_or(160.0);
    json!({"type": "FRAME", "name": "progress", "width": width, "height": 16.0, "cornerRadius": 8.0, "fills": ["#E0E0E0FF"], "clipsContent": true,
        "children": [{"type": "RECTANGLE", "name": "value", "x": 0.0, "y": 0.0, "width": width * done, "height": 16.0, "fills": ["#0A66FFFF"]}]})
}
