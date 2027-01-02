//! Boxes with compartments and the relations between them, for class and ER diagrams.

use super::super::diagram::*;
use super::layout;
use serde_json::{Value, json};
use std::collections::HashMap;

const ROW: f64 = 20.0;

#[derive(Default)]
pub struct Card {
    pub title: String,
    pub annotation: String,
    /// Compartments of rows of columns.
    pub sections: Vec<Vec<Vec<String>>>,
}

pub struct Relation {
    pub ends: [usize; 2],
    pub marks: [&'static str; 2],
    pub counts: [String; 2],
    pub label: String,
    pub dashed: bool,
}

#[derive(Default)]
pub struct Sheet {
    pub cards: Vec<Card>,
    pub ids: HashMap<String, usize>,
    pub relations: Vec<Relation>,
    pub direction: String,
    /// Compartments every new card gets.
    pub compartments: usize,
}

fn columns(card: &Card) -> Vec<f64> {
    let mut wide: Vec<f64> = Vec::new();
    for row in card.sections.iter().flatten() {
        wide.resize(wide.len().max(row.len()), 0.0);
        for (w, cell) in wide.iter_mut().zip(row) {
            *w = w.max(if cell.is_empty() { 0.0 } else { width_of(cell, FONT) + 16.0 });
        }
    }
    wide
}

fn size(card: &Card) -> (f64, f64) {
    let title = width_of(&card.title, FONT).max(width_of(&card.annotation, FONT)) + 32.0;
    let head = if card.annotation.is_empty() { 32.0 } else { 50.0 };
    let body: f64 = card.sections.iter().map(|s| s.len() as f64 * ROW + 8.0).sum();
    (title.max(columns(card).iter().sum::<f64>() + 8.0).max(100.0), head + body)
}

fn draw(card: &Card, center: Point) -> Value {
    let (w, h) = size(card);
    let (x, mut y) = (center.0 - w / 2.0, center.1 - h / 2.0);
    let mut parts = vec![boxed("RECTANGLE", x, y, w, h, "#FFFFFF", LINE)];
    if !card.annotation.is_empty() {
        parts.push(label(&card.annotation, (center.0, y + 14.0)));
        y += 18.0;
    }
    parts.push(label(&card.title, (center.0, y + 16.0)));
    y += 32.0;
    let wide = columns(card);
    for section in &card.sections {
        parts.push(line(&[(x, y), (x + w, y)], PLAIN, false, "Rule"));
        y += 4.0;
        for row in section {
            let mut left = x + 4.0;
            for (cell, column) in row.iter().zip(&wide) {
                if !cell.is_empty() {
                    let mut words = text(cell, (left + column / 2.0, y + ROW / 2.0), *column, FONT);
                    words["textAlignHorizontal"] = json!("LEFT");
                    parts.push(words);
                }
                left += column;
            }
            y += ROW;
        }
        y += 4.0;
    }
    group(&card.title, parts)
}

/// The sign at one end of a line, drawn from the end `tip` toward `next`.
fn mark(kind: &str, tip: Point, next: Point) -> Vec<Value> {
    let length = (next.0 - tip.0).hypot(next.1 - tip.1).max(1.0);
    let u = ((next.0 - tip.0) / length, (next.1 - tip.1) / length);
    let at = |a: f64, b: f64| (tip.0 + u.0 * a - u.1 * b, tip.1 + u.1 * a + u.0 * b);
    let stroke = |points: &[(f64, f64)], closed: bool, fill: &str| {
        let points: Vec<_> = points.iter().map(|p| at(p.0, p.1)).collect();
        let low = points.iter().fold((f64::MAX, f64::MAX), |l, p| (l.0.min(p.0), l.1.min(p.1)));
        let steps: Vec<_> = points.iter().enumerate().map(|(i, p)| format!("{}{:.2} {:.2}", if i == 0 { "M" } else { "L" }, p.0 - low.0, p.1 - low.1)).collect();
        path(format!("{}{}", steps.join(" "), if closed { "Z" } else { "" }), low.0, low.1, fill, LINE)
    };
    let bar = |a: f64| stroke(&[(a, -7.0), (a, 7.0)], false, "none");
    let ring = |a: f64| boxed("ELLIPSE", at(a, 0.0).0 - 4.0, at(a, 0.0).1 - 4.0, 8.0, 8.0, "#FFFFFF", LINE);
    let crow = || stroke(&[(0.0, 7.0), (12.0, 0.0), (0.0, -7.0)], false, "none");
    let diamond = |fill| stroke(&[(0.0, 0.0), (9.0, 6.0), (18.0, 0.0), (9.0, -6.0)], true, fill);
    match kind {
        "triangle" => vec![stroke(&[(0.0, 0.0), (14.0, 8.0), (14.0, -8.0)], true, "#FFFFFF")],
        "diamond" => vec![diamond("#FFFFFF")],
        "composition" => vec![diamond(LINE)],
        "arrow" => vec![stroke(&[(10.0, 6.0), (0.0, 0.0), (10.0, -6.0)], false, "none")],
        "one" => vec![bar(7.0), bar(13.0)],
        "zeroOne" => vec![bar(7.0), ring(16.0)],
        "oneMany" => vec![crow(), bar(16.0)],
        "zeroMany" => vec![crow(), ring(17.0)],
        _ => Vec::new(),
    }
}

impl Sheet {
    pub fn card(&mut self, id: &str) -> usize {
        if let Some(at) = self.ids.get(id) {
            return *at;
        }
        let sections = vec![Vec::new(); self.compartments];
        self.cards.push(Card { title: id.into(), sections, ..Card::default() });
        self.ids.insert(id.into(), self.cards.len() - 1);
        self.cards.len() - 1
    }

    fn relation(&self, at: usize, bends: &[Point], centers: &[Point]) -> Value {
        let r = &self.relations[at];
        let [from, to] = r.ends;
        let pair = |r: &Relation| (r.ends[0].min(r.ends[1]), r.ends[0].max(r.ends[1]));
        let same: Vec<_> = (0..self.relations.len()).filter(|i| pair(&self.relations[*i]) == pair(r)).collect();
        let aside = (same.iter().position(|i| *i == at).unwrap_or(0) as f64 - (same.len() - 1) as f64 / 2.0) * 36.0;
        // Leave a box at its border, toward a point.
        let leave = |card: usize, toward: Point| {
            let ((w, h), c) = (size(&self.cards[card]), centers[card]);
            let (dx, dy) = (toward.0 - c.0, toward.1 - c.1);
            let reach = (dx.abs() / (w / 2.0)).max(dy.abs() / (h / 2.0));
            if reach > 0.0 { (c.0 + dx / reach, c.1 + dy / reach) } else { c }
        };
        let points = if from == to {
            let (x, y) = (centers[from].0 + size(&self.cards[from]).0 / 2.0, centers[from].1);
            let out = x + 36.0 + aside.abs();
            vec![(x, y - 12.0), (out, y - 20.0), (out, y + 20.0), (x, y + 12.0)]
        } else {
            let mut middle = bends.to_vec();
            if middle.is_empty() && aside != 0.0 {
                let (a, b) = (centers[from.min(to)], centers[from.max(to)]);
                let length = (b.0 - a.0).hypot(b.1 - a.1).max(1.0);
                middle.push(((a.0 + b.0) / 2.0 - (b.1 - a.1) / length * aside, (a.1 + b.1) / 2.0 + (b.0 - a.0) / length * aside));
            }
            let first = leave(from, middle.first().copied().unwrap_or(centers[to]));
            let last = leave(to, middle.last().copied().unwrap_or(centers[from]));
            [vec![first], middle, vec![last]].concat()
        };
        let mut path = bent(&points, PLAIN, "Line");
        if r.dashed {
            path["dashPattern"] = json!([4, 4]);
        }
        let mut parts = vec![path];
        let n = points.len();
        for (end, (tip, next)) in [(points[0], points[1]), (points[n - 1], points[n - 2])].into_iter().enumerate() {
            parts.extend(mark(r.marks[end], tip, next));
            if !r.counts[end].is_empty() {
                let length = (next.0 - tip.0).hypot(next.1 - tip.1).max(1.0);
                let (ux, uy) = ((next.0 - tip.0) / length, (next.1 - tip.1) / length);
                // Beside the line, however wide it is.
                let (along, beside) = (14.0, 10.0 + (uy * width_of(&r.counts[end], FONT) / 2.0).abs());
                parts.push(label(&r.counts[end], (tip.0 + ux * along - uy * beside, tip.1 + uy * along + ux * beside)));
            }
        }
        if !r.label.is_empty() {
            let (a, b) = (points[(n - 1) / 2], points[n / 2]);
            parts.extend(tag(&r.label, ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)));
        }
        group(&format!("{} → {}", self.cards[from].title, self.cards[to].title), parts)
    }

    pub fn layers(&self) -> Vec<Value> {
        let level = matches!(self.direction.as_str(), "LR" | "RL");
        let sign = if matches!(self.direction.as_str(), "BT" | "RL") { -1.0 } else { 1.0 };
        let flip = |p: Point| if level { (p.1, p.0) } else { p };
        let turn = |p: Point| flip((p.0, p.1 * sign));
        let sizes: Vec<_> = self.cards.iter().map(|c| flip(size(c))).collect();
        let links: Vec<_> = self.relations.iter().map(|r| (r.ends[0], r.ends[1], 1)).collect();
        let (centers, bends) = layout::place(&sizes, &links, if self.relations.iter().all(|r| r.counts.iter().all(String::is_empty)) { 72.0 } else { 88.0 });
        let centers: Vec<_> = centers.into_iter().map(turn).collect();
        let mut layers: Vec<_> = self.cards.iter().zip(&centers).map(|(c, at)| draw(c, *at)).collect();
        for (at, points) in bends.into_iter().enumerate() {
            let points: Vec<_> = points.into_iter().map(turn).collect();
            layers.push(self.relation(at, &points, &centers));
        }
        layers
    }
}
