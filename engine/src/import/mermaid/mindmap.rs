//! Mind maps: an indented tree with the root in the middle and branches on both sides.

use super::super::diagram::*;
use super::{draw, flow::Node, parse, pie::COLORS, plain};
use serde_json::{Value, json};

const BETWEEN: (f64, f64) = (48.0, 14.0);

struct Item {
    node: Node,
    children: Vec<usize>,
    /// Height of the node with everything under it.
    high: f64,
}

fn item(line: &str) -> Item {
    let line = line.split(":::").next().unwrap_or_default();
    // Shapes may come without an id: “((text))”.
    let named = if line.starts_with(['(', '[', '{', ')']) { format!("n{line}") } else { line.to_owned() };
    let shaped = parse::node(&named).filter(|(_, rest)| rest.trim().is_empty());
    let (label, shape) = match shaped {
        Some((found, _)) if found.label.is_some() => (found.label.unwrap_or_default(), found.shape.unwrap_or_default()),
        _ => (plain(line), "rounded".into()),
    };
    let mut node = Node { label, shape, ..Node::default() };
    node.size = draw::size(&node);
    Item { node, children: Vec::new(), high: 0.0 }
}

fn tree(lines: &[String]) -> Result<Vec<Item>, String> {
    let mut items: Vec<Item> = Vec::new();
    // The indent and place of each open ancestor.
    let mut open: Vec<(usize, usize)> = Vec::new();
    for line in lines {
        let indent = line.len() - line.trim_start().len();
        let words = line.trim();
        if words.starts_with("::") {
            continue;
        }
        while open.last().is_some_and(|o| o.0 >= indent) {
            open.pop();
        }
        match open.last() {
            Some(&(_, parent)) => {
                let at = items.len();
                items[parent].children.push(at);
            }
            None if !items.is_empty() => return Err("a mind map has one root".into()),
            None => {}
        }
        open.push((indent, items.len()));
        items.push(item(words));
        if items.len() > 2_000 || open.len() > 64 {
            return Err("the mind map is too large".into());
        }
    }
    if items.is_empty() {
        return Err("the diagram is empty".into());
    }
    Ok(items)
}

fn stack(items: &[Item], children: &[usize]) -> f64 {
    let total: f64 = children.iter().map(|c| items[*c].high + BETWEEN.1).sum();
    (total - BETWEEN.1).max(0.0)
}

/// Place a branch beside `edge`, going to the side `side` (1 right, -1 left).
fn spread(items: &mut [Item], children: &[usize], edge: f64, middle: f64, side: f64) {
    let mut top = middle - stack(items, children) / 2.0;
    for &at in children {
        let (w, high) = (items[at].node.size.0, items[at].high);
        items[at].node.center = (edge + side * (BETWEEN.0 + w / 2.0), top + high / 2.0);
        let below = items[at].children.clone();
        spread(items, &below, edge + side * (BETWEEN.0 + w), top + high / 2.0, side);
        top += high + BETWEEN.1;
    }
}

fn branch(items: &[Item], at: usize, color: &str, layers: &mut Vec<Value>) {
    let node = &items[at].node;
    for &child in &items[at].children {
        let to = &items[child].node;
        let side = (to.center.0 - node.center.0).signum();
        let (a, b) = ((node.center.0 + side * node.size.0 / 2.0, node.center.1), (to.center.0 - side * to.size.0 / 2.0, to.center.1));
        let middle = (a.0 + b.0) / 2.0;
        let mut link = line(&[a, (middle, a.1), (middle, b.1), b], PLAIN, false, &format!("{} → {}", node.label, to.label));
        link["strokes"] = json!(color);
        layers.push(link);
        branch(items, child, color, layers);
    }
    let mut parts = draw::shape(node, "#FFFFFF", color);
    parts.push(label(&node.label, node.center));
    layers.push(group(&node.label.replace('\n', " "), parts));
}

pub fn read(lines: &[String]) -> Result<Vec<Value>, String> {
    let mut items = tree(lines)?;
    for at in (0..items.len()).rev() {
        items[at].high = stack(&items, &items[at].children).max(items[at].node.size.1);
    }
    // Branches take the side that is shorter so far.
    let mut sides: [Vec<usize>; 2] = Default::default();
    for &child in &items[0].children {
        let side = usize::from(stack(&items, &sides[0]) > stack(&items, &sides[1]));
        sides[side].push(child);
    }
    let half = items[0].node.size.0 / 2.0;
    spread(&mut items, &sides[0], half, 0.0, 1.0);
    spread(&mut items, &sides[1], -half, 0.0, -1.0);
    let mut layers = Vec::new();
    for (nth, &child) in items[0].children.iter().enumerate() {
        let root = &items[0].node;
        let to = &items[child].node;
        let side = (to.center.0 - root.center.0).signum();
        let color = COLORS[nth % COLORS.len()];
        let mut link = line(&[root.center, (side * (half + BETWEEN.0 / 2.0), to.center.1), (to.center.0 - side * to.size.0 / 2.0, to.center.1)], PLAIN, false, "Branch");
        link["strokes"] = json!(color);
        layers.push(link);
        branch(&items, child, color, &mut layers);
    }
    let mut parts = draw::shape(&items[0].node, "#E2E8F0", LINE);
    parts.push(label(&items[0].node.label, items[0].node.center));
    layers.push(group(&items[0].node.label.replace('\n', " "), parts));
    Ok(layers)
}
