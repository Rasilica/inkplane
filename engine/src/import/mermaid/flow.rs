//! Flowcharts: each subgraph is laid out by itself and then placed as one box.

use super::super::{diagram::*, drawing::Drawing};
use super::{draw, layout, parse, plain};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Node {
    pub(super) label: String,
    pub(super) shape: String,
    pub(super) classes: Vec<String>,
    pub(super) style: String,
    pub(super) group: usize,
    /// The subgraph this node stands for.
    pub(super) inner: Option<usize>,
    pub(super) center: Point,
    pub(super) size: (f64, f64),
}

#[derive(Default)]
pub(super) struct Chart {
    pub(super) nodes: Vec<Node>,
    pub(super) ids: HashMap<String, usize>,
    pub(super) links: Vec<(usize, usize, parse::Link, String)>,
    /// Each with the node that stands for it and its direction; 0 is the chart.
    pub(super) groups: Vec<(usize, String)>,
    pub(super) open: Vec<usize>,
    pub(super) classes: HashMap<String, String>,
    /// For each link, the group it was laid out in and the points it passes.
    pub(super) bends: HashMap<usize, (usize, Vec<Point>)>,
}

impl Chart {
    pub(super) fn node(&mut self, id: &str) -> usize {
        if let Some(at) = self.ids.get(id) {
            return *at;
        }
        let group = self.open.last().copied().unwrap_or(0);
        self.nodes.push(Node { label: id.into(), group, ..Node::default() });
        self.ids.insert(id.into(), self.nodes.len() - 1);
        self.nodes.len() - 1
    }

    fn members(&mut self, text: &str) -> Option<(Vec<usize>, usize)> {
        let mut rest = text;
        let mut members = Vec::new();
        loop {
            let (found, after) = parse::node(rest)?;
            let at = self.node(&found.id);
            let node = &mut self.nodes[at];
            if let Some(label) = found.label {
                node.label = label;
            }
            if let Some(shape) = found.shape {
                node.shape = shape;
            }
            node.classes.extend(found.class);
            members.push(at);
            rest = after.trim_start();
            match rest.strip_prefix('&') {
                Some(more) => rest = more,
                None => return Some((members, text.len() - rest.len())),
            }
        }
    }

    fn chain(&mut self, line: &str) -> bool {
        let Some((mut from, used)) = self.members(line) else { return false };
        let mut rest = &line[used..];
        while !rest.is_empty() {
            let Some((link, after)) = parse::link(rest) else { return false };
            let after = after.trim_start();
            let Some((to, used)) = self.members(after) else { return false };
            for a in &from {
                for b in &to {
                    if self.links.len() < 4_000 {
                        self.links.push((*a, *b, link.clone(), String::new()));
                    }
                }
            }
            (from, rest) = (to, &after[used..]);
        }
        true
    }

    pub(super) fn subgraph(&mut self, rest: &str) -> Result<(), String> {
        if self.open.len() >= 64 || self.groups.len() >= 500 {
            return Err("the diagram has too many subgraphs".into());
        }
        let (id, title) = match rest.split_once('[') {
            Some((id, title)) => (id.trim(), plain(title.trim_end_matches(']'))),
            None => (rest.trim(), plain(rest)),
        };
        let at = self.node(if id.is_empty() { "subgraph" } else { id });
        // A name used again would put a group inside itself.
        if self.nodes[at].inner.is_some() {
            return Err("two subgraphs have the same id".into());
        }
        let group = self.groups.len();
        let parent = self.open.last().copied().unwrap_or(0);
        (self.nodes[at].label, self.nodes[at].inner, self.nodes[at].group) = (title, Some(group), parent);
        self.groups.push((at, String::new()));
        self.open.push(group);
        Ok(())
    }

    fn statement(&mut self, line: &str, out: &mut Drawing) -> Result<(), String> {
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let (first, styles) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        match word {
            "subgraph" => self.subgraph(rest)?,
            "end" => drop(self.open.pop()),
            "direction" => {
                let group = self.open.last().copied().unwrap_or(0);
                self.groups[group].1 = rest.to_owned();
            }
            "classDef" => first.split(',').for_each(|name| drop(self.classes.insert(name.into(), styles.into()))),
            "class" => {
                for id in first.split(',') {
                    let at = self.node(id);
                    self.nodes[at].classes.push(styles.trim().into());
                }
            }
            "style" => {
                let at = self.node(first);
                self.nodes[at].style = styles.into();
            }
            "linkStyle" => {
                for (at, link) in self.links.iter_mut().enumerate() {
                    if first == "default" || first.split(',').any(|n| n.parse() == Ok(at)) {
                        link.3 = styles.into();
                    }
                }
            }
            "click" | "accTitle" | "accTitle:" | "accDescr" | "accDescr:" => {}
            _ => {
                if !self.chain(line) {
                    out.skip("statement that cannot be read");
                }
            }
        }
        Ok(())
    }

    /// Which member of `group` holds the node.
    pub(super) fn member_in(&self, mut node: usize, group: usize) -> Option<usize> {
        for _ in 0..=64 {
            let own = self.nodes[node].group;
            if own == group {
                return Some(node);
            }
            if own == 0 {
                break;
            }
            node = self.groups[own].0;
        }
        None
    }

    /// Lay out the members of a group around 0, 0 and give the size they take.
    fn arrange(&mut self, group: usize, direction: &str) -> (f64, f64) {
        let direction = if self.groups[group].1.is_empty() { direction.to_owned() } else { self.groups[group].1.clone() };
        let members: Vec<_> = (0..self.nodes.len()).filter(|n| self.nodes[*n].group == group).collect();
        for &at in &members {
            self.nodes[at].size = match self.nodes[at].inner {
                Some(inner) => {
                    let (w, h) = self.arrange(inner, &direction);
                    (w.max(width_of(&self.nodes[at].label, FONT) + 16.0) + 32.0, h + 56.0)
                }
                None => draw::size(&self.nodes[at]),
            };
        }
        let level = matches!(direction.as_str(), "LR" | "RL");
        let flip = |p: (f64, f64)| if level { (p.1, p.0) } else { p };
        let sizes: Vec<_> = members.iter().map(|n| flip(self.nodes[*n].size)).collect();
        let local: HashMap<_, _> = members.iter().enumerate().map(|(i, n)| (*n, i)).collect();
        let index = |n: usize| self.member_in(n, group).and_then(|m| local.get(&m).copied());
        let found = self.links.iter().enumerate().filter_map(|(at, l)| Some((at, (index(l.0)?, index(l.1)?, l.2.length))));
        let (which, links): (Vec<_>, Vec<_>) = found.filter(|(_, l)| l.0 != l.1).unzip();
        let sign = if matches!(direction.as_str(), "BT" | "RL") { -1.0 } else { 1.0 };
        let turn = |(a, b): Point| flip((a, b * sign));
        let (centers, bends) = layout::place(&sizes, &links, 56.0);
        let centers: Vec<_> = centers.into_iter().map(turn).collect();
        let bends: Vec<Vec<_>> = bends.into_iter().map(|b| b.into_iter().map(turn).collect()).collect();
        let (mut low, mut high) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
        for (&at, c) in members.iter().zip(&centers) {
            let (w, h) = self.nodes[at].size;
            low = (low.0.min(c.0 - w / 2.0), low.1.min(c.1 - h / 2.0));
            high = (high.0.max(c.0 + w / 2.0), high.1.max(c.1 + h / 2.0));
        }
        for p in bends.iter().flatten() {
            low = (low.0.min(p.0), low.1.min(p.1));
            high = (high.0.max(p.0), high.1.max(p.1));
        }
        if members.is_empty() {
            return (80.0, 20.0);
        }
        for (&at, c) in members.iter().zip(&centers) {
            self.nodes[at].center = (c.0 - (low.0 + high.0) / 2.0, c.1 - (low.1 + high.1) / 2.0);
        }
        for (at, points) in which.into_iter().zip(bends) {
            let points = points.iter().map(|p| (p.0 - (low.0 + high.0) / 2.0, p.1 - (low.1 + high.1) / 2.0)).collect();
            self.bends.insert(at, (group, points));
        }
        (high.0 - low.0, high.1 - low.1)
    }

    /// Move members from around 0, 0 to around their box.
    fn settle(&mut self, group: usize, to: Point) {
        for (_, points) in self.bends.values_mut().filter(|b| b.0 == group) {
            points.iter_mut().for_each(|p| *p = (p.0 + to.0, p.1 + to.1));
        }
        for at in 0..self.nodes.len() {
            if self.nodes[at].group != group {
                continue;
            }
            let center = (self.nodes[at].center.0 + to.0, self.nodes[at].center.1 + to.1);
            self.nodes[at].center = center;
            if let Some(inner) = self.nodes[at].inner {
                // Below the title.
                self.settle(inner, (center.0, center.1 + 12.0));
            }
        }
    }

    pub(super) fn finish(&mut self, direction: &str) -> Vec<Value> {
        self.arrange(0, direction);
        self.settle(0, (0.0, 0.0));
        let mut inside: HashMap<usize, Vec<usize>> = HashMap::new();
        for (at, (from, to, ..)) in self.links.iter().enumerate() {
            let mut group = self.nodes[*from].group;
            while group != 0 && self.member_in(*to, group).is_none() {
                group = self.nodes[self.groups[group].0].group;
            }
            inside.entry(group).or_default().push(at);
        }
        draw::draw(self, 0, &inside)
    }

    pub(super) fn css(&self, node: &Node) -> HashMap<String, String> {
        let classes = std::iter::once("default").chain(node.classes.iter().map(String::as_str));
        let all = classes.filter_map(|c| self.classes.get(c)).chain([&node.style]);
        all.flat_map(|s| s.split(',')).filter_map(|p| p.split_once(':')).map(|(k, v)| (k.trim().into(), v.trim().trim_end_matches(';').into())).collect()
    }
}

pub fn read(direction: &str, lines: &[String], out: &mut Drawing) -> Result<Vec<Value>, String> {
    let mut chart = Chart { groups: vec![(0, direction.to_owned())], ..Chart::default() };
    for line in lines {
        chart.statement(line, out)?;
        if chart.nodes.len() > 2_000 {
            return Err("the diagram has too many nodes".into());
        }
    }
    Ok(chart.finish(direction))
}
