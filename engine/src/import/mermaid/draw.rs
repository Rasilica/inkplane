//! Nodes and links of a laid out chart as layers.

use super::super::diagram::*;
use super::flow::{Chart, Node};
use super::parse;
use serde_json::{Value, json};
use std::collections::HashMap;

pub(super) fn size(node: &Node) -> (f64, f64) {
    let w = (width_of(&node.label, FONT) + 32.0).max(60.0);
    let h = height_of(&node.label, FONT) + 22.0;
    match node.shape.as_str() {
        "start" => (16.0, 16.0),
        "end" => (22.0, 22.0),
        "bar" => (70.0, 8.0),
        "choice" => (28.0, 28.0),
        "circle" | "double" | "circ" | "dbl-circ" => (w.max(h), w.max(h)),
        "diamond" | "diam" | "decision" => (w * 1.4, h * 1.6),
        "cylinder" | "cyl" | "database" => (w, h + 20.0),
        _ => (w, h),
    }
}

/// `#abc` and `#aabbcc` as the engine reads colors.
fn color(value: Option<&String>, or: &str) -> String {
    let Some(value) = value else { return or.into() };
    let digits = value.strip_prefix('#').filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()));
    match digits.map(str::len) {
        Some(3) => format!("#{}", digits.unwrap_or_default().chars().flat_map(|c| [c, c]).collect::<String>()),
        Some(6) => value.clone(),
        _ => or.into(),
    }
}

pub(super) fn shape(node: &Node, fill: &str, stroke: &str) -> Vec<Value> {
    let (w, h) = node.size;
    let (x, y) = (node.center.0 - w / 2.0, node.center.1 - h / 2.0);
    let rect = || boxed("RECTANGLE", x, y, w, h, fill, stroke);
    let rounded = |radius: f64| {
        let mut layer = rect();
        layer["cornerRadius"] = json!(radius);
        layer
    };
    let slant = (h / 2.0).min(w / 4.0);
    let poly = |points: &[Point]| vec![polygon(points, x, y, fill, stroke)];
    match node.shape.as_str() {
        "rounded" | "event" => vec![rounded(8.0)],
        "start" => vec![boxed("ELLIPSE", x, y, w, h, INK, INK)],
        "end" => vec![boxed("ELLIPSE", x, y, w, h, "#FFFFFF", INK), boxed("ELLIPSE", x + 5.0, y + 5.0, w - 10.0, h - 10.0, INK, INK)],
        "bar" => vec![boxed("RECTANGLE", x, y, w, h, INK, INK)],
        "choice" => poly(&[(w / 2.0, 0.0), (w, h / 2.0), (w / 2.0, h), (0.0, h / 2.0)]),
        "note" => vec![boxed("RECTANGLE", x, y, w, h, "#FEF9C3", "#CBD5E1")],
        "stadium" | "pill" | "terminal" => vec![rounded(h / 2.0)],
        "circle" | "circ" => vec![boxed("ELLIPSE", x, y, w, h, fill, stroke)],
        "double" | "dbl-circ" => vec![boxed("ELLIPSE", x, y, w, h, fill, stroke), boxed("ELLIPSE", x + 4.0, y + 4.0, w - 8.0, h - 8.0, fill, stroke)],
        "diamond" | "diam" | "decision" => poly(&[(w / 2.0, 0.0), (w, h / 2.0), (w / 2.0, h), (0.0, h / 2.0)]),
        "hexagon" | "hex" => poly(&[(slant, 0.0), (w - slant, 0.0), (w, h / 2.0), (w - slant, h), (slant, h), (0.0, h / 2.0)]),
        "lean-r" | "lean-right" => poly(&[(slant, 0.0), (w, 0.0), (w - slant, h), (0.0, h)]),
        "lean-l" | "lean-left" => poly(&[(0.0, 0.0), (w - slant, 0.0), (w, h), (slant, h)]),
        "trap" | "trap-b" => poly(&[(slant, 0.0), (w - slant, 0.0), (w, h), (0.0, h)]),
        "inv-trap" | "trap-t" => poly(&[(0.0, 0.0), (w, 0.0), (w - slant, h), (slant, h)]),
        "flag" | "odd" => poly(&[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h), (slant, h / 2.0)]),
        "subroutine" | "fr-rect" | "subprocess" => {
            let bar = |at: f64| line(&[(at, y), (at, y + h)], PLAIN, false, "Bar");
            vec![rect(), bar(x + 8.0), bar(x + w - 8.0)]
        }
        "cylinder" | "cyl" | "database" => {
            let data = format!("M0 8C0 -2.6 {w} -2.6 {w} 8L{w} {l}C{w} {b} 0 {b} 0 {l}ZM0 8C0 18.6 {w} 18.6 {w} 8", l = h - 8.0, b = h + 2.6);
            vec![path(data, x, y, fill, stroke)]
        }
        _ => vec![rect()],
    }
}

/// Where the line toward `toward` leaves a node.
fn leave(node: &Node, toward: Point) -> Point {
    let (dx, dy) = (toward.0 - node.center.0, toward.1 - node.center.1);
    let (u, v) = (dx.abs() / (node.size.0 / 2.0).max(1.0), dy.abs() / (node.size.1 / 2.0).max(1.0));
    let reach = match node.shape.as_str() {
        "circle" | "double" | "circ" | "dbl-circ" | "start" | "end" => u.hypot(v),
        "diamond" | "diam" | "decision" | "choice" => u + v,
        _ => u.max(v),
    };
    if reach <= 0.0 { node.center } else { (node.center.0 + dx / reach, node.center.1 + dy / reach) }
}

/// How far a link stands aside from the others between the same two nodes. Their words need room too.
fn aside(chart: &Chart, at: usize) -> f64 {
    let ends = |l: &(usize, usize, parse::Link, String)| (l.0.min(l.1), l.0.max(l.1));
    let mine = ends(&chart.links[at]);
    let same: Vec<_> = (0..chart.links.len()).filter(|i| ends(&chart.links[*i]) == mine && !chart.links[*i].2.hidden).collect();
    let nth = same.iter().position(|i| *i == at).unwrap_or(0) as f64;
    if mine.0 == mine.1 {
        return nth * 14.0;
    }
    let (a, b) = (chart.nodes[mine.0].center, chart.nodes[mine.1].center);
    let is_upright = (a.1 - b.1).abs() > (a.0 - b.0).abs();
    let words = same.iter().map(|i| width_of(&chart.links[*i].2.label, FONT) + 12.0).fold(28.0, f64::max);
    (nth - (same.len() - 1) as f64 / 2.0) * if is_upright { words } else { 28.0 }
}

fn route(chart: &Chart, at: usize) -> Vec<Point> {
    let (from, to, ..) = &chart.links[at];
    let (a, b) = (&chart.nodes[*from], &chart.nodes[*to]);
    let aside = aside(chart, at);
    if from == to {
        let (x, y) = (a.center.0 + a.size.0 / 2.0, a.center.1);
        let out = x + 28.0 + aside;
        return vec![(x, y - 8.0), (out, y - 16.0 - aside / 2.0), (out, y + 16.0 + aside / 2.0), (x, y + 8.0)];
    }
    let mut bends = chart.bends.get(&at).map(|b| b.1.clone()).unwrap_or_default();
    if bends.is_empty() && aside != 0.0 {
        // Measured from the lower node to the higher one, so that both directions agree.
        let (low, high) = if from < to { (a, b) } else { (b, a) };
        let (low, high) = (leave(low, high.center), leave(high, low.center));
        let (dx, dy) = (high.0 - low.0, high.1 - low.1);
        let length = dx.hypot(dy).max(1.0);
        bends.push(((low.0 + high.0) / 2.0 - dy / length * aside, (low.1 + high.1) / 2.0 + dx / length * aside));
    }
    let first = leave(a, bends.first().copied().unwrap_or(b.center));
    let last = leave(b, bends.last().copied().unwrap_or(a.center));
    [vec![first], bends, vec![last]].concat()
}

fn edge(chart: &Chart, at: usize) -> Vec<Value> {
    let (_, _, link, style) = &chart.links[at];
    let points = route(chart, at);
    let name = name_of(chart, at);
    let sign = |head: char| match head {
        '<' | '>' => FILLED,
        'o' => "CIRCLE_FILLED",
        _ => "NONE",
    };
    let mut layer = bent(&points, link.heads.map(sign), &name);
    if link.thick {
        layer["strokeWeight"] = json!(3.0);
    }
    if link.dashed {
        layer["dashPattern"] = json!([4, 4]);
    }
    if let Some(stroke) = style.split(',').find_map(|p| p.trim().strip_prefix("stroke:")) {
        layer["strokes"] = json!(color(Some(&stroke.to_owned()), LINE));
    }
    let mut parts = vec![layer];
    for (head, end) in link.heads.iter().zip([points[0], points[points.len() - 1]]) {
        if *head == 'x' {
            parts.push(path("M0 0L8 8M8 0L0 8".into(), end.0 - 4.0, end.1 - 4.0, "none", LINE));
        }
    }
    if !link.label.is_empty() {
        let k = points.len() / 2;
        let middle = match points.len() % 2 {
            0 => ((points[k - 1].0 + points[k].0) / 2.0, (points[k - 1].1 + points[k].1) / 2.0),
            _ => points[k],
        };
        parts.extend(tag(&link.label, middle));
    }
    parts
}

fn name_of(chart: &Chart, at: usize) -> String {
    let (from, to, ..) = &chart.links[at];
    format!("{} → {}", chart.nodes[*from].label, chart.nodes[*to].label).replace('\n', " ")
}

pub(super) fn draw(chart: &Chart, group: usize, inside: &HashMap<usize, Vec<usize>>) -> Vec<Value> {
    let mut layers = Vec::new();
    for node in chart.nodes.iter().filter(|n| n.group == group) {
        let css = chart.css(node);
        let (w, h) = node.size;
        if let Some(inner) = node.inner {
            let (x, y) = (node.center.0 - w / 2.0, node.center.1 - h / 2.0);
            let fill = color(css.get("fill"), "#F8FAFC");
            let mut parts = vec![boxed("RECTANGLE", x, y, w, h, &fill, &color(css.get("stroke"), "#CBD5E1")), label(&node.label, (node.center.0, y + 16.0))];
            parts.extend(draw(chart, inner, inside));
            layers.push(group_of(&node.label, parts));
            continue;
        }
        let mut parts = shape(node, &color(css.get("fill"), "#FFFFFF"), &color(css.get("stroke"), LINE));
        if !node.label.is_empty() {
            let mut words = label(&node.label, node.center);
            words["fills"] = json!(color(css.get("color"), INK));
            parts.push(words);
        }
        layers.push(group_of(&node.label, parts));
    }
    // Links lie in front of the boxes of the group that holds both ends.
    for &at in inside.get(&group).into_iter().flatten() {
        let link = &chart.links[at].2;
        if !link.hidden {
            let name = name_of(chart, at);
            layers.push(group_of(&name, edge(chart, at)));
        }
    }
    layers
}

fn group_of(name: &str, parts: Vec<Value>) -> Value {
    group(&name.replace('\n', " "), parts)
}

