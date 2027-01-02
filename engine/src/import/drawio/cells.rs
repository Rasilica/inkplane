//! The cells of one page, put where their parents are.

use super::super::{
    diagram::*,
    drawing::{Drawing, MOST},
    labels,
};
use super::{shapes, unpack};
use serde_json::{Value, json};
use std::collections::HashMap;

const DEEPEST: usize = 64;

#[derive(Default, Clone)]
pub struct Cell {
    pub parent: String,
    pub value: String,
    pub style: HashMap<String, String>,
    pub vertex: bool,
    pub edge: bool,
    pub hidden: bool,
    pub source: String,
    pub target: String,
    /// x, y, width, height.
    pub area: [f64; 4],
    pub relative: bool,
    pub offset: Option<Point>,
    pub from: Option<Point>,
    pub to: Option<Point>,
    pub way: Vec<Point>,
}

impl Cell {
    pub fn get(&self, key: &str) -> &str {
        self.style.get(key).map_or("", String::as_str)
    }
    pub fn number(&self, key: &str, or: f64) -> f64 {
        self.get(key).parse().ok().filter(|v: &f64| v.is_finite()).map_or(or, |v| v.clamp(-1e6, 1e6))
    }
}

fn style(text: &str) -> HashMap<String, String> {
    let pair = |part: &str| match part.split_once('=') {
        Some((key, value)) => (key.to_owned(), value.to_owned()),
        // A bare word names the kind of the cell.
        None => (if part == "html" { "html" } else { "kind" }.to_owned(), part.to_owned()),
    };
    let mut out = HashMap::new();
    for (key, value) in text.split(';').filter(|p| !p.is_empty()).map(pair) {
        out.entry(key).or_insert(value);
    }
    out
}

type Element<'a, 'b> = usvg::roxmltree::Node<'a, 'b>;

fn number(node: Element, key: &str) -> f64 {
    node.attribute(key).and_then(|v| v.parse().ok()).filter(|v: &f64| v.is_finite()).map_or(0.0, |v| v.clamp(-1e7, 1e7))
}

fn geometry(cell: &mut Cell, node: Element) {
    cell.area = ["x", "y", "width", "height"].map(|k| number(node, k));
    cell.relative = node.attribute("relative") == Some("1");
    for child in node.children().filter(Element::is_element) {
        let point = (number(child, "x"), number(child, "y"));
        match child.attribute("as") {
            Some("offset") => cell.offset = Some(point),
            Some("sourcePoint") => cell.from = Some(point),
            Some("targetPoint") => cell.to = Some(point),
            Some("points") => {
                cell.way = child.children().filter(|p| p.has_tag_name("mxPoint")).take(1000).map(|p| (number(p, "x"), number(p, "y"))).collect();
            }
            _ => {}
        }
    }
}

/// A cell and its id. `object` and `UserObject` wrap a cell to give it a label.
fn cell(node: Element) -> Option<(String, Cell)> {
    let inner = if node.has_tag_name("mxCell") { node } else { node.children().find(|c| c.has_tag_name("mxCell"))? };
    let text = |n: Element, k: &str| n.attribute(k).unwrap_or_default().to_owned();
    let value = if inner == node { text(node, "value") } else { text(node, "label") };
    let mut cell = Cell {
        value,
        parent: text(inner, "parent"),
        style: style(inner.attribute("style").unwrap_or_default()),
        vertex: inner.attribute("vertex") == Some("1"),
        edge: inner.attribute("edge") == Some("1"),
        hidden: inner.attribute("visible") == Some("0"),
        source: text(inner, "source"),
        target: text(inner, "target"),
        ..Cell::default()
    };
    if let Some(shape) = inner.children().find(|c| c.has_tag_name("mxGeometry")) {
        geometry(&mut cell, shape);
    }
    Some((text(node, "id"), cell))
}

pub struct Page {
    pub cells: HashMap<String, Cell>,
    pub children: HashMap<String, Vec<String>>,
}

impl Page {
    /// Where the children of a cell start from.
    pub fn origin(&self, id: &str) -> Point {
        let (mut x, mut y, mut at) = (0.0, 0.0, id);
        for _ in 0..DEEPEST {
            let Some(cell) = self.cells.get(at) else { break };
            if cell.vertex {
                x += cell.area[0];
                y += cell.area[1];
            }
            at = &cell.parent;
        }
        (x, y)
    }

    pub fn area(&self, id: &str) -> Option<[f64; 4]> {
        let cell = self.cells.get(id).filter(|c| c.vertex)?;
        let (x, y) = self.origin(&cell.parent);
        let [mut left, mut top, w, h] = cell.area;
        // A vertex on an edge or with relative geometry is placed by parts of its parent.
        if cell.relative
            && let Some(parent) = self.cells.get(&cell.parent).filter(|p| p.vertex)
        {
            let shift = cell.offset.unwrap_or_default();
            (left, top) = (left * parent.area[2] + shift.0, top * parent.area[3] + shift.1);
        }
        Some([x + left, y + top, w, h])
    }

    fn layer(&self, id: &str, depth: usize, out: &mut Drawing, made: &mut usize) -> Result<Option<Value>, String> {
        let Some(cell) = self.cells.get(id) else { return Ok(None) };
        *made += 1;
        if *made > MOST / 4 || depth > DEEPEST {
            return Err("the diagram has too many layers or is nested too deeply".into());
        }
        let mut parts = Vec::new();
        if cell.edge {
            parts = shapes::edge(self, id, cell, out);
        } else if let Some(area) = self.area(id) {
            parts = shapes::vertex(cell, area, out);
        }
        for child in self.children.get(id).into_iter().flatten() {
            // Labels of an edge are drawn with it.
            if !(cell.edge && self.cells.get(child).is_some_and(|c| c.vertex)) {
                parts.extend(self.layer(child, depth + 1, out, made)?);
            }
        }
        if parts.is_empty() {
            return Ok(None);
        }
        let mut name: String = labels::read(&cell.value).text.replace('\n', " ").chars().take(80).collect();
        if cell.edge {
            let end = |id: &str| self.cells.get(id).map(|c| labels::read(&c.value).text.replace('\n', " "));
            if let (Some(a), Some(b)) = (end(&cell.source), end(&cell.target)) {
                name = format!("{a} → {b}");
            }
        }
        let mut layer = group(&name, parts);
        if cell.hidden {
            layer["visible"] = json!(false);
        }
        Ok(Some(layer))
    }
}

pub fn page(model: &str, out: &mut Drawing, made: &mut usize) -> Result<Vec<Value>, String> {
    let document = unpack::parse(model)?;
    let mut page = Page { cells: HashMap::new(), children: HashMap::new() };
    let root = document.root_element().children().find(|n| n.has_tag_name("root"));
    let mut order = Vec::new();
    for (id, cell) in root.into_iter().flat_map(|r| r.children()).filter_map(cell) {
        if page.cells.len() >= MOST {
            return Err("the diagram has too many cells".into());
        }
        if let std::collections::hash_map::Entry::Vacant(slot) = page.cells.entry(id) {
            order.push((slot.key().clone(), cell.parent.clone()));
            slot.insert(cell);
        }
    }
    let mut tops = Vec::new();
    for (id, parent) in order {
        if page.cells.contains_key(&parent) && parent != id {
            page.children.entry(parent).or_default().push(id);
        } else {
            tops.push(id);
        }
    }
    let mut layers = Vec::new();
    for top in tops {
        // The root cell only holds the layers of the diagram, which become groups.
        for id in page.children.get(&top).into_iter().flatten() {
            // An unnamed layer that shows needs no group of its own.
            if page.cells.get(id).is_some_and(|c| c.value.is_empty() && !c.hidden && !c.vertex && !c.edge) {
                for child in page.children.get(id).into_iter().flatten() {
                    layers.extend(page.layer(child, 1, out, made)?);
                }
            } else {
                layers.extend(page.layer(id, 0, out, made)?);
            }
        }
    }
    Ok(layers)
}
