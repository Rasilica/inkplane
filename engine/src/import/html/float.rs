//! Floats: boxes at a side of their block, with what comes after them in between.

use super::flow::{Flow, Place, boxed, display, element, flowing, hidden, in_cell};
use super::look::{self, get};
use super::sizing::{extent, sides};
use super::space::{Item, Line, spaced};
use super::value::px;
use super::{Page, fit};
use serde_json::{Value, json};

/// With less room than this beside the floats, the rest goes below them.
const LEAST: f32 = 60.0;

/// The side an element floats to: 0 is left and 1 is right.
pub fn side(page: &Page, node: usize) -> Option<usize> {
    page.floats[node].side
}

/// What is asked about an element again and again.
#[derive(Clone, Copy, Default)]
pub struct Float {
    side: Option<usize>,
    /// Nothing is there to see or to keep room for.
    blank: bool,
}

/// Finds them from the innermost elements outwards.
pub fn find(page: &mut Page) {
    page.floats = vec![Float::default(); page.dom.nodes.len()];
    for node in (0..page.dom.nodes.len()).rev() {
        page.floats[node] = Float { side: floating(page, node), blank: empty(page, node) };
    }
}

fn floating(page: &Page, node: usize) -> Option<usize> {
    let (n, style) = (&page.dom.nodes[node], &page.styles[node]);
    if n.tag.is_empty() || matches!(get(style, "position"), "absolute" | "fixed") || get(style, "width") == "100%" || hidden(page, node) {
        return None;
    }
    match get(style, "float") {
        "left" | "inline-start" => Some(0),
        "right" | "inline-end" => Some(1),
        // A link around a float goes where the float goes.
        _ if display(page, node) == "inline" && !boxed(page, node) => {
            let mut inner = n.kids.iter().filter(|&&kid| !blank(page, kid)).map(|&kid| side(page, kid));
            inner.next().flatten().filter(|first| inner.all(|other| other == Some(*first)))
        }
        _ => None,
    }
}

fn empty(page: &Page, node: usize) -> bool {
    let n = &page.dom.nodes[node];
    if n.tag.is_empty() {
        return n.text.trim().is_empty();
    }
    matches!(n.tag.as_str(), "div" | "span" | "p") && n.kids.iter().all(|&kid| blank(page, kid)) && !boxed(page, node) && extent(page, node, "height", None).is_none()
}

fn blank(page: &Page, node: usize) -> bool {
    page.floats[node].blank
}

/// Whether an element, or the first thing in it, goes below the floats before it.
fn clears(page: &Page, node: usize) -> bool {
    let own = |node: usize| !matches!(get(&page.styles[node], "clear"), "" | "none");
    own(node) || page.dom.nodes[node].kids.first().is_some_and(|&kid| own(kid))
}

/// Words and what is among them.
pub fn inline(page: &Page, node: usize) -> bool {
    page.dom.nodes[node].tag.is_empty() || side(page, node).is_none() && display(page, node).starts_with("inline")
}

/// What a part of a block is made into, and where the next part starts.
type Band = (Vec<Item>, Vec<(i64, Value)>, usize);

/// The floats among `kids[start..]` up to the first block after them, and as much of what follows
/// as stands beside them.
pub fn band(page: &mut Page, node: usize, kids: &[usize], start: usize, at: Place, marker: &str) -> Band {
    let (mut words, mut ends) = (Vec::new(), [Vec::new(), Vec::new()]);
    let (mut taken, mut tall, mut next) = ([0.0_f32; 2], 0.0_f32, start);
    while let Some(&kid) = kids.get(next) {
        let to = side(page, kid);
        if next > start && clears(page, kid) || to.is_none() && !inline(page, kid) && !hidden(page, kid) && !blank(page, kid) {
            break;
        }
        next += 1;
        let Some(to) = to else {
            words.push(kid);
            continue;
        };
        let Some(layer) = element(page, kid, Place { flow: Flow::Row, stretch: false, blocks: true, ..at }, "") else { continue };
        let margin = sides(page, kid, "margin", at.full);
        let wide = fit::natural(&layer);
        taken[to] += wide + margin[1] + margin[3];
        tall = tall.max(fit::height(&layer, wide) + margin[0] + margin[2]);
        ends[to].push(Item { margin, rigid: true, ..Item::plain(layer) });
    }
    ends[1].reverse();
    let [left, right] = ends;
    let fits = at.full.is_none_or(|full| taken[0] + taken[1] <= full + 0.5);
    let room = at.full.map(|full| full - taken[0] - taken[1]);
    let words: Vec<usize> = if words.iter().all(|&w| blank(page, w)) { Vec::new() } else { words };
    let (mut between, mut pinned) = (Vec::new(), Vec::new());
    if fits && room.is_none_or(|r| r >= LEAST) {
        let inside = Place { full: room, hug: at.hug.map(|h| (h - taken[0] - taken[1]).max(1.0)), ..at };
        let mut high = 0.0;
        let mut add = |page: &mut Page, part: &[usize], marker: &str| {
            part.iter().for_each(|&kid| narrow(page, kid, at.full, taken));
            let (items, over) = flowing(page, node, part, inside, &Default::default(), marker);
            high += items.iter().map(|i| fit::height(&i.layer, room.unwrap_or(f32::INFINITY)) + i.margin[0].max(i.margin[2])).sum::<f32>();
            between.extend(items);
            pinned.extend(over);
            high < tall
        };
        let mut more = words.is_empty() || add(page, &words, marker);
        while more && next < kids.len() && !clears(page, kids[next]) && side(page, kids[next]).is_none() {
            let run = kids[next..].iter().take_while(|&&k| inline(page, k) && !clears(page, k)).count().max(1);
            more = add(page, &kids[next..next + run], if words.is_empty() { marker } else { "" });
            next += run;
        }
    }
    let below = if fits && room.is_none_or(|r| r >= LEAST) { (Vec::new(), Vec::new()) } else { flowing(page, node, &words, at, &Default::default(), marker) };
    let mut items = line(page, left, between, right, at, fits);
    items.extend(below.0);
    pinned.extend(below.1);
    (items, pinned, next)
}

/// Margins and widths of a block go by its parent, and the floats stand in its margins.
fn narrow(page: &mut Page, kid: usize, full: Option<f32>, taken: [f32; 2]) {
    if page.dom.nodes[kid].tag.is_empty() {
        return;
    }
    let margin = sides(page, kid, "margin", full);
    let width = px(get(&page.styles[kid], "width"), look::units(&page.styles[kid], page.viewport, full));
    let style = &mut page.styles[kid];
    for (key, own, float) in [("margin-left", margin[3], taken[0]), ("margin-right", margin[1], taken[1])] {
        if get(style, key) != "auto" {
            style.insert(key.into(), format!("{}px", if own > 0.0 { (own - float).max(0.0) } else { own }));
        }
    }
    if let Some(width) = width.filter(|_| get(style, "width") != "100%") {
        style.insert("width".into(), format!("{width}px"));
    }
}

/// One row of floats with the rest between them, or several rows when they need more room.
fn line(page: &mut Page, mut left: Vec<Item>, between: Vec<Item>, mut right: Vec<Item>, at: Place, fits: bool) -> Vec<Item> {
    let sizing = if at.hug.is_none() { "FILL" } else { "HUG" };
    let alone = between.is_empty();
    if let Some(first) = right.first_mut().filter(|_| alone && fits && at.hug.is_none()) {
        first.auto[3] = true;
    }
    if alone && left.len() + right.len() < 2 {
        left.append(&mut right);
        return left;
    }
    let mut made = json!({"type": "FRAME", "name": "Line", "fills": [], "layoutMode": "HORIZONTAL", "counterAxisAlignItems": "MIN",
        "layoutSizingHorizontal": sizing, "layoutSizingVertical": "HUG"});
    if !alone {
        let (spacing, children) = spaced(page, between, Line { row: false, adds: false, gap: 0.0, cross: "MIN" });
        left.push(Item::plain(json!({"type": "FRAME", "name": "Beside", "fills": [], "layoutMode": "VERTICAL", "itemSpacing": spacing,
            "layoutSizingHorizontal": sizing, "layoutSizingVertical": "HUG", "children": children})));
    }
    left.append(&mut right);
    if fits {
        let (spacing, children) = spaced(page, left, Line { row: true, adds: true, gap: 0.0, cross: "MIN" });
        (made["itemSpacing"], made["children"]) = (json!(spacing), json!(children));
    } else {
        made["layoutWrap"] = json!("WRAP");
        made["children"] = json!(left.into_iter().map(in_cell).collect::<Vec<_>>());
    }
    vec![Item::plain(made)]
}
