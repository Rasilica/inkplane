//! Boxes: how elements become auto layout frames, and how they are sized and spaced.

use super::grid::{self, Cell, justify};
use super::look::{self, get, len};
use super::space::{Item, Line, spaced};
use super::sizing::{extent, grows, padding, pinned, sides, size};
use super::value::{Units, px};
use super::{Page, fit, float, replaced, text};
use crate::import::diagram::width_of;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq)]
pub enum Flow {
    Row,
    Column,
    Grid,
}

/// What a parent tells its children.
#[derive(Clone, Copy)]
pub struct Place {
    pub flow: Flow,
    /// Inner width of the parent, when known.
    pub full: Option<f32>,
    pub stretch: bool,
    /// The parent is as wide as what is in it, up to this.
    pub hug: Option<f32>,
    /// A flex box or grid, in which every child is a box of its own.
    pub blocks: bool,
}

/// The cells of the children of a grid, and how wide they are.
pub type Cells = HashMap<usize, (Cell, Option<f32>)>;

const INLINE: &[&str] = &["span", "b", "strong", "i", "em", "u", "s", "a", "code", "small", "mark", "br", "sub", "sup", "label", "abbr", "cite", "time", "q", "kbd", "del", "ins", "font", "samp", "var", "tt", "big", "strike", "nobr", "bdi", "bdo", "dfn", "acronym", "data", "output", "ruby", "rb", "rt", "wbr",
    "math", "semantics", "mrow", "mstyle", "mi", "mo", "mn", "mtext", "msub", "msup", "msubsup", "mfrac", "msqrt"];

pub fn display<'a>(page: &'a Page, node: usize) -> &'a str {
    let tag = page.dom.nodes[node].tag.as_str();
    match get(&page.styles[node], "display") {
        "" if tag.is_empty() || INLINE.contains(&tag) => "inline",
        "" if matches!(tag, "img" | "svg" | "progress") => "inline-block",
        "" => "block",
        d => d,
    }
}

pub fn hidden(page: &Page, node: usize) -> bool {
    let n = &page.dom.nodes[node];
    !n.tag.is_empty() && (display(page, node) == "none" || n.attr("hidden").is_some() || n.tag == "input" && n.attr("type") == Some("hidden"))
}

pub fn boxed(page: &Page, node: usize) -> bool {
    let style = &page.styles[node];
    let u = look::units(style, page.viewport, None);
    look::seen(style, "background-color").is_some() && get(style, "background-clip") != "text"
        || !matches!(get(style, "background-image"), "" | "none") && get(style, "background-clip") != "text"
        || look::borders(style, u).iter().any(|b| *b > 0.0)
        || ["padding-top", "padding-right", "padding-bottom", "padding-left"].iter().any(|k| len(style, k, u) > 0.0)
        || !matches!(get(style, "box-shadow"), "" | "none")
}

/// Whether a node can be part of one text layer.
fn words_only(page: &Page, node: usize) -> bool {
    let n = &page.dom.nodes[node];
    if n.tag.is_empty() || hidden(page, node) {
        return true;
    }
    let positioned = matches!(get(&page.styles[node], "position"), "absolute" | "fixed");
    display(page, node) == "inline" && !positioned && float::side(page, node).is_none() && !boxed(page, node) && n.kids.iter().all(|&k| words_only(page, k))
}

/// Counts what is left out, once per element that asks for it.
pub fn unsupported(page: &mut Page) {
    for style in &page.styles {
        for key in ["clip-path", "mask-image", "columns", "text-shadow", "animation"] {
            if !matches!(get(style, key), "" | "none") {
                page.drawing.skip(&format!("css property {key}"));
            }
        }
        if get(style, "position") == "relative" && !matches!(get(style, "z-index"), "" | "auto") {
            page.drawing.skip("css z-index in the flow");
        }
        if matches!(get(style, "position"), "sticky" | "fixed") {
            page.drawing.skip("css position sticky or fixed");
        }
    }
}

fn name(page: &Page, node: usize) -> String {
    let n = &page.dom.nodes[node];
    let meant = |c: &&str| c.len() > 2 && c.chars().all(|c| c.is_ascii_alphabetic() || c == '-' || c == '_');
    let found = n.attr("aria-label").or_else(|| n.attr("id")).or_else(|| n.attr("class").and_then(|c| c.split_whitespace().find(meant)));
    found.filter(|f| !f.is_empty()).unwrap_or(&n.tag).chars().take(80).collect()
}

/// The layer of one element, without its margins.
pub fn element(page: &mut Page, node: usize, at: Place, marker: &str) -> Option<Value> {
    let tag = page.dom.nodes[node].tag.clone();
    if let Some(mut made) = replaced::layer(page, node, at) {
        return Some(made.take()).filter(|m| !m.is_null());
    }
    let kids = page.dom.nodes[node].kids.clone();
    let plain = !display(page, node).contains("flex") && !display(page, node).contains("grid") && !matches!(tag.as_str(), "td" | "th" | "button")
        && !boxed(page, node) && extent(page, node, "height", None).is_none() && kids.iter().all(|&k| words_only(page, k));
    if plain && let Some(mut made) = text::layer(page, node, &[node], marker) {
        size(page, node, &mut made, at);
        if made["layoutSizingHorizontal"] == "FILL" && at.hug.is_some() {
            made["layoutSizingHorizontal"] = json!("HUG");
        }
        if made["layoutSizingHorizontal"] == "HUG" {
            one_line(&mut made, at);
        } else {
            made["textAutoResize"] = json!("HEIGHT");
        }
        // Words start at the top either way.
        if made["layoutSizingVertical"] == "FILL" {
            made["layoutSizingVertical"] = json!("HUG");
        }
        let style = &page.styles[node];
        look::common(&mut made, style, look::units(style, page.viewport, at.full), page.drawing);
        return Some(made);
    }
    let mut made = json!({"type": "FRAME", "name": name(page, node)});
    size(page, node, &mut made, at);
    let style = &page.styles[node];
    look::apply(&mut made, style, look::units(style, page.viewport, at.full), page.drawing);
    if !matches!(get(style, "overflow"), "" | "visible") {
        made["clipsContent"] = json!(true);
    }
    let known = made["width"].as_f64().map(|w| w as f32);
    let margin = sides(page, node, "margin", at.full);
    let outer = known.or_else(|| at.full.filter(|_| made["layoutSizingHorizontal"] == "FILL").map(|w| w - margin[1] - margin[3]));
    let outer = outer.map(|w| made["maxWidth"].as_f64().map_or(w, |m| w.min(m as f32)));
    let most = made["maxWidth"].as_f64().map_or(f32::INFINITY, |m| m as f32);
    // A block in a box that is as wide as its words is so too.
    let hugs = made["layoutSizingHorizontal"] == "HUG" || at.hug.is_some() && made["layoutSizingHorizontal"] == "FILL";
    let hug = hugs.then(|| at.hug.or(at.full).unwrap_or(f32::INFINITY).min(most));
    contents(page, node, &mut made, outer, hug, marker);
    Some(made)
}

/// A text as wide as its words, until it has no more room.
fn one_line(made: &mut Value, at: Place) {
    made["textAutoResize"] = json!("WIDTH_AND_HEIGHT");
    if let Some(most) = at.hug.or(at.full).filter(|w| w.is_finite() && *w >= 1.0 && made.get("maxWidth").is_none()) {
        made["maxWidth"] = json!(most);
    }
}

/// Children of a table, with the row groups taken away.
fn rows(page: &Page, node: usize) -> Vec<usize> {
    let kids = page.dom.nodes[node].kids.iter();
    kids.flat_map(|&k| match page.dom.nodes[k].tag.as_str() {
        "thead" | "tbody" | "tfoot" => page.dom.nodes[k].kids.clone(),
        _ => vec![k],
    }).collect()
}

/// Gives `made` its auto layout and its children.
fn contents(page: &mut Page, node: usize, made: &mut Value, outer: Option<f32>, hug: Option<f32>, marker: &str) {
    let tag = page.dom.nodes[node].tag.clone();
    let shown = display(page, node).to_owned();
    let style = page.styles[node].clone();
    let flex = shown.contains("flex");
    let direction = get(&style, "flex-direction");
    let flow = match () {
        _ if shown.contains("grid") => Flow::Grid,
        _ if flex && !direction.starts_with("column") || tag == "tr" => Flow::Row,
        _ => Flow::Column,
    };
    let mut pad = padding(page, node, outer);
    let list = get(&style, "list-style-type");
    if matches!(tag.as_str(), "ul" | "ol") && list != "none" {
        // Browsers put the marks outside the words, and here they are the first of them.
        let mark = width_of(if list == "decimal" { "1. " } else { "• " }, get(&style, "font-size").trim_end_matches("px").parse().unwrap_or(16.0));
        pad[3] = (pad[3] - mark as f32 * 0.9).max(0.0);
    }
    let inner = outer.map(|w| (w - pad[1] - pad[3]).max(0.0));
    let u = look::units(&style, page.viewport, inner);
    let align = get(&style, "align-items");
    let stretch = if flex || flow == Flow::Grid { matches!(align, "" | "stretch" | "normal") } else { tag != "button" };
    let hug = hug.map(|w| (w - pad[1] - pad[3]).max(1.0));
    let at = Place { flow, full: inner, stretch, hug, blocks: flex || flow == Flow::Grid };
    let gap = [len(&style, "row-gap", u), len(&style, "column-gap", u)];
    let kids = if tag == "table" { rows(page, node) } else { page.dom.nodes[node].kids.clone() };
    let mut tracks = Vec::new();
    let mut cells = Cells::new();
    if flow == Flow::Grid {
        (tracks, cells) = arranged(page, node, &kids, inner, gap[1]);
    }
    let (mut items, mut pinned_ones) = gather(page, node, &kids, at, &cells, marker);
    if direction.ends_with("reverse") {
        items.reverse();
    }
    made["layoutMode"] = json!(match flow { Flow::Row => "HORIZONTAL", Flow::Column => "VERTICAL", Flow::Grid => "GRID" });
    let mut padding = pad;
    let children: Vec<Value> = if flow == Flow::Grid {
        made["gridRows"] = json!(rows_of(page, node, &items, gap[0]));
        made["gridColumns"] = json!(tracks);
        (made["gridRowGap"], made["gridColumnGap"]) = (json!(gap[0].max(0.0)), json!(gap[1].max(0.0)));
        items.into_iter().map(in_cell).collect()
    } else {
        let row = flow == Flow::Row;
        let between = gap[usize::from(row)];
        let wraps = row && get(&style, "flex-wrap").starts_with("wrap");
        if let Some(room) = inner.or(hug).filter(|r| row && !wraps && r.is_finite()) {
            fit::shrink(items.iter_mut().map(|i| (&mut i.layer, i.margin[1] + i.margin[3], i.rigid)).collect(), room, between);
        }
        let main = justify(get(&style, if flex { "justify-content" } else { "" }));
        let words = if flow == Flow::Column && !flex && hug.is_some() { get(&style, "text-align") } else { "" };
        let cross = match align { _ if words == "center" => "CENTER", _ if matches!(words, "right" | "end") => "MAX", "center" => "CENTER", "flex-end" | "end" => "MAX", "baseline" if row => "BASELINE", _ => "MIN" };
        let line = Line { row, adds: flex || tag == "tr", gap: between, cross };
        let (spacing, children) = spaced(page, items, line);
        made["itemSpacing"] = json!(spacing);
        made["primaryAxisAlignItems"] = json!(main);
        made["counterAxisAlignItems"] = json!(cross);
        if matches!(tag.as_str(), "button") && !flex {
            made["counterAxisAlignItems"] = json!("CENTER");
            made["primaryAxisAlignItems"] = json!("CENTER");
        }
        if wraps {
            made["layoutWrap"] = json!("WRAP");
            made["counterAxisSpacing"] = json!(gap[0]);
        }
        children
    };
    padding.iter_mut().for_each(|p| *p = p.max(0.0));
    made["padding"] = json!(padding);
    pinned_ones.sort_by_key(|p| p.0);
    let under = pinned_ones.iter().take_while(|p| p.0 < 0).count();
    let mut all: Vec<Value> = pinned_ones.into_iter().map(|p| p.1).collect();
    let over = all.split_off(under);
    all.extend(children);
    all.extend(over);
    // Nothing inside: as large as its padding.
    if !all.iter().any(|l| l["layoutPositioning"] != "ABSOLUTE") {
        for (size, sum) in [("width", padding[1] + padding[3]), ("height", padding[0] + padding[2])] {
            if made.get(size).is_none() {
                made[size] = json!(sum);
            }
        }
    }
    made["children"] = json!(all);
}

/// The columns of a grid, and where its children go.
fn arranged(page: &Page, node: usize, kids: &[usize], full: Option<f32>, gap: f32) -> (Vec<Value>, Cells) {
    let flows = |kid: &&usize| !page.dom.nodes[**kid].tag.is_empty() && !hidden(page, **kid) && !matches!(get(&page.styles[**kid], "position"), "absolute" | "fixed");
    let mut kids: Vec<usize> = kids.iter().filter(flows).copied().collect();
    kids.sort_by_key(|&k| get(&page.styles[k], "order").parse().unwrap_or(0));
    let mut tracks = grid::tracks(page, node, "grid-template-columns", full, gap, kids.len());
    if tracks.is_empty() {
        tracks = vec![json!("FLEX"); grid::named_columns(get(&page.styles[node], "grid-template-areas")).clamp(1, 100)];
    }
    let widths = grid::widths(&tracks, full, gap);
    let wide = |cell: &Cell| widths[cell.at[0]..cell.at[0] + cell.span[0]].iter().copied().sum::<Option<f32>>().map(|w| w + gap * (cell.span[0] as f32 - 1.0));
    let cells = grid::cells(page, node, &kids, tracks.len());
    let cells = kids.into_iter().zip(cells).map(|(kid, cell)| (kid, (cell, wide(&cell)))).collect();
    (tracks, cells)
}

/// The rows of a grid: those that are given a height, and as many more as its children need.
fn rows_of(page: &Page, node: usize, items: &[Item], gap: f32) -> Vec<Value> {
    let height = extent(page, node, "height", None);
    let mut rows = grid::tracks(page, node, "grid-template-rows", height, gap, 1);
    if height.is_none() {
        // Parts of an unknown height are as high as what is in them.
        rows.iter_mut().filter(|r| r.is_string()).for_each(|r| *r = json!("HUG"));
    }
    let style = &page.styles[node];
    let more = px(get(style, "grid-auto-rows"), look::units(style, page.viewport, None)).map_or(json!("HUG"), |n| json!(n.max(0.0)));
    let last = |i: &Item| i.layer["gridRow"].as_u64().unwrap_or(0) + i.layer["gridRowSpan"].as_u64().unwrap_or(1);
    let count = items.iter().map(last).max().unwrap_or(1).max(1) as usize;
    if count > rows.len() {
        rows.resize(count, more);
    }
    rows
}

/// A child of a grid, in a frame of its own when it has margins.
pub fn in_cell(item: Item) -> Value {
    if item.margin.iter().all(|m| *m <= 0.0) {
        return item.layer;
    }
    let mut layer = item.layer;
    let mut around = json!({"type": "FRAME", "name": "Space", "fills": [], "layoutMode": "VERTICAL", "padding": item.margin.map(|m| m.max(0.0)),
        "layoutSizingHorizontal": layer["layoutSizingHorizontal"], "layoutSizingVertical": layer["layoutSizingVertical"]});
    for key in ["gridColumn", "gridRow", "gridColumnSpan", "gridRowSpan", "gridChildHorizontalAlign", "gridChildVerticalAlign"] {
        if let Some(value) = layer.as_object_mut().and_then(|l| l.shift_remove(key)) {
            around[key] = value;
        }
    }
    around["children"] = json!([layer]);
    around
}

/// The layers inside an element: those in the flow, and those placed on top with their z-index.
fn gather(page: &mut Page, node: usize, kids: &[usize], at: Place, cells: &Cells, marker: &str) -> (Vec<Item>, Vec<(i64, Value)>) {
    let floats = !at.blocks && at.flow == Flow::Column && kids.iter().any(|&k| float::side(page, k).is_some());
    if !floats {
        return flowing(page, node, kids, at, cells, marker);
    }
    let (mut items, mut pinned_ones, mut from) = (Vec::new(), Vec::new(), 0);
    while from < kids.len() {
        let first = kids[from..].iter().position(|&k| float::side(page, k).is_some()).map_or(kids.len(), |n| from + n);
        // Words before a float are in the same line.
        let words = kids[from..first].iter().rev().take_while(|&&k| first < kids.len() && float::inline(page, k)).count();
        let marker = if items.is_empty() { marker } else { "" };
        let (before, over) = flowing(page, node, &kids[from..first - words], at, cells, marker);
        let marker = if before.is_empty() { marker } else { "" };
        items.extend(before);
        pinned_ones.extend(over);
        from = kids.len();
        if first < kids.len() {
            let (band, over, next) = float::band(page, node, kids, first - words, at, marker);
            items.extend(band);
            pinned_ones.extend(over);
            from = next;
        }
    }
    (items, pinned_ones)
}

/// The same without floats.
pub fn flowing(page: &mut Page, node: usize, kids: &[usize], at: Place, cells: &Cells, marker: &str) -> (Vec<Item>, Vec<(i64, Value)>) {
    let (mut items, mut pinned_ones, mut run) = (Vec::new(), Vec::new(), Vec::new());
    let closed = page.dom.nodes[node].tag == "details" && page.dom.nodes[node].attr("open").is_none();
    let (mut number, mut marker) = (0, marker.to_owned());
    let (mut made, shared) = if at.flow == Flow::Row { beside(page, node, kids, at) } else { (HashMap::new(), None) };
    for &kid in kids {
        let tag = page.dom.nodes[kid].tag.clone();
        if hidden(page, kid) || closed && tag != "summary" {
            continue;
        }
        let inline = tag.is_empty() || display(page, kid).starts_with("inline");
        let positioned = !tag.is_empty() && matches!(get(&page.styles[kid], "position"), "absolute" | "fixed");
        if !positioned && (tag.is_empty() || !at.blocks && inline) {
            run.push(kid);
            continue;
        }
        flush(page, node, &mut run, at, &mut marker, &mut items);
        let mut mark = String::new();
        let list = get(&page.styles[kid], "list-style-type");
        if tag == "li" && list != "none" {
            number += 1;
            mark = if list == "decimal" { format!("{number}. ") } else { "• ".to_owned() };
        }
        if mark.is_empty() && !positioned && items.is_empty() && !matches!(tag.as_str(), "ul" | "ol") {
            // The mark of a list item whose words are in a block of their own.
            mark = std::mem::take(&mut marker);
        }
        let cell = cells.get(&kid);
        let place = match cell {
            _ if positioned => over(page, kid, at),
            Some((_, wide)) => Place { full: *wide, ..at },
            None => at,
        };
        let layer = match made.remove(&kid) {
            Some(layer) => layer,
            None if at.flow == Flow::Row && !positioned => element(page, kid, Place { full: shared, ..place }, &mark),
            None => element(page, kid, place, &mark),
        };
        let Some(mut layer) = layer else { continue };
        if positioned {
            pinned(page, kid, &mut layer);
            let z = get(&page.styles[kid], "z-index").parse().unwrap_or(0);
            pinned_ones.push((z, layer));
            continue;
        }
        if let Some((cell, _)) = cell {
            (layer["gridColumn"], layer["gridRow"]) = (json!(cell.at[0]), json!(cell.at[1]));
            (layer["gridColumnSpan"], layer["gridRowSpan"]) = (json!(cell.span[0]), json!(cell.span[1]));
        }
        let margin = sides(page, kid, "margin", at.full);
        let style = &page.styles[kid];
        let auto = ["top", "right", "bottom", "left"].map(|s| get(style, &format!("margin-{s}")) == "auto");
        let order = get(style, "order").parse().unwrap_or(0);
        let rigid = get(style, "flex-shrink") == "0" || get(style, "white-space") == "nowrap";
        items.push(Item { layer, margin, auto, order, rigid });
    }
    flush(page, node, &mut run, at, &mut marker, &mut items);
    if at.flow != Flow::Grid {
        items.sort_by_key(|i| i.order);
    }
    (items, pinned_ones)
}

/// The children of a row that do not grow, and how wide each of the others gets.
fn beside(page: &mut Page, node: usize, kids: &[usize], at: Place) -> (HashMap<usize, Option<Value>>, Option<f32>) {
    let mut made = HashMap::new();
    let (mut free, mut growing) = (at.full, 0.0);
    let style = &page.styles[node];
    let gap = len(style, "column-gap", look::units(style, page.viewport, at.full));
    let in_flow = |page: &Page, k: usize| !page.dom.nodes[k].tag.is_empty() && !hidden(page, k) && !matches!(get(&page.styles[k], "position"), "absolute" | "fixed");
    let kids: Vec<usize> = kids.iter().copied().filter(|&k| in_flow(page, k)).collect();
    if !kids.iter().any(|&k| grows(page, k)) {
        return (made, at.full);
    }
    for &kid in &kids {
        let mut taken = gap;
        if grows(page, kid) {
            growing += 1.0;
        } else {
            let margin = sides(page, kid, "margin", at.full);
            let layer = element(page, kid, at, "");
            taken += margin[1] + margin[3] + layer.as_ref().map_or(0.0, fit::natural);
            made.insert(kid, layer);
        }
        free = free.map(|w| w - taken);
    }
    (made, free.map(|w| ((w + gap) / growing).max(1.0)))
}

/// What an element on top of the others can expect from the box it is placed in.
fn over(page: &Page, node: usize, at: Place) -> Place {
    let style = &page.styles[node];
    let u = look::units(style, page.viewport, at.full);
    let ends = [px(get(style, "left"), u), px(get(style, "right"), u)];
    let full = match ends {
        [Some(left), Some(right)] => at.full.map(|w| (w - left - right).max(0.0)),
        _ => at.full,
    };
    Place { flow: Flow::Column, full, stretch: ends.iter().all(Option::is_some), hug: None, blocks: true }
}

/// Turns a run of inline nodes into a text, or into a wrapping row when boxes are among them.
fn flush(page: &mut Page, node: usize, run: &mut Vec<usize>, at: Place, marker: &mut String, items: &mut Vec<Item>) {
    let nodes = std::mem::take(run);
    if nodes.is_empty() {
        return;
    }
    if nodes.iter().all(|&n| words_only(page, n)) {
        if let Some(mut made) = text::layer(page, node, &nodes, &std::mem::take(marker)) {
            let fill = at.flow == Flow::Grid || at.flow == Flow::Column && at.stretch && at.hug.is_none() && made["textAutoResize"] == "HEIGHT";
            made["layoutSizingHorizontal"] = json!(if fill { "FILL" } else { "HUG" });
            if !fill && made["textAutoResize"] == "HEIGHT" {
                one_line(&mut made, at);
            }
            items.push(Item::plain(made));
        }
        return;
    }
    let inside = Place { flow: Flow::Row, stretch: false, ..at };
    let mut children = Vec::new();
    let mut words = Vec::new();
    for &n in nodes.iter().chain([&usize::MAX]) {
        if n != usize::MAX && words_only(page, n) {
            words.push(n);
            continue;
        }
        children.extend(text::layer(page, node, &std::mem::take(&mut words), "").map(|mut t| {
            one_line(&mut t, at);
            t
        }));
        if n != usize::MAX {
            children.extend(element(page, n, inside, ""));
        }
    }
    let center = get(&page.styles[node], "text-align") == "center";
    if children.len() == 1 && !center {
        items.extend(children.pop().map(Item::plain));
        return;
    }
    items.push(Item::plain(json!({"type": "FRAME", "name": "Line", "fills": [], "layoutMode": "HORIZONTAL", "layoutWrap": "WRAP",
        "itemSpacing": 4.0, "primaryAxisAlignItems": if center { "CENTER" } else { "MIN" }, "counterAxisAlignItems": "CENTER",
        "layoutSizingHorizontal": if at.flow == Flow::Column && at.hug.is_none() { "FILL" } else { "HUG" }, "layoutSizingVertical": "HUG", "children": children})));
}

/// The frame that stands for `body`.
pub fn root(page: &mut Page) -> Value {
    let mut made = json!({"type": "FRAME", "width": page.viewport.width, "clipsContent": false});
    let style = &page.styles[0];
    look::apply(&mut made, style, Units { full: Some(page.viewport.width), ..look::units(style, page.viewport, None) }, page.drawing);
    if made["fills"].as_array().is_none_or(Vec::is_empty) {
        made["fills"] = json!(["#FFFFFFFF"]);
    }
    let screen = Some(page.viewport.width);
    let mut margin = sides(page, 0, "margin", screen);
    let most = (page.viewport.width - margin[1] - margin[3]).max(0.0);
    let given = |key: &str| extent(page, 0, key, Some(most)).unwrap_or(f32::INFINITY);
    let outer = most.min(given("width")).min(given("max-width"));
    // The frame is the whole screen, and the room beside a narrow body is a part of its padding.
    let auto = ["margin-left", "margin-right"].map(|key| get(&page.styles[0], key) == "auto");
    let left = match auto {
        [true, true] => 0.5,
        [true, false] => 1.0,
        _ => 0.0,
    };
    margin[3] += (most - outer) * left;
    margin[1] += (most - outer) * (1.0 - left);
    contents(page, 0, &mut made, Some(outer), None, "");
    if let Some(pad) = made["padding"].as_array() {
        made["padding"] = json!(pad.iter().zip(margin).map(|(p, m)| p.as_f64().unwrap_or(0.0) + f64::from(m.max(0.0))).collect::<Vec<_>>());
    }
    made
}
