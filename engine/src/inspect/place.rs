//! Overlaps, layers outside their frame, uneven spacing, and what happens at other widths.

use super::{Inspector, Problem, Severity, check};
use crate::{edit::Editor, id::Id, node::*, render::Renderer};
use kurbo::Rect;
use serde_json::json;

/// Differences up to this look like a slip rather than a choice.
const SLIP: f64 = 2.0;
/// Widths tried by the responsive check, as parts of the current one.
const TRIED: [f64; 2] = [0.8, 1.25];

fn share_inside(inner: Rect, outer: Rect) -> f64 {
    if inner.area() <= 0.0 { 1.0 } else { inner.intersect(outer).area() / inner.area() }
}

fn is_opaque(node: &Node) -> bool {
    let solid = |p: &Paint| p.visible && p.opacity * p.color.0[3] > 0.9 && p.kind != PaintKind::Other;
    node.opacity > 0.9 && node.fills.iter().any(solid) && node.kind != Kind::Text
}

impl Inspector<'_> {
    /// How a layer stands to its parent and siblings.
    pub(super) fn surroundings(&mut self, index: usize) {
        self.inside_parent(index);
        let node = self.seen[index].node.clone();
        if matches!(node.kind, Kind::Frame | Kind::Component | Kind::Group | Kind::Instance) {
            self.texts_in_the_way(index);
            // Auto layout keeps its children in line by itself.
            if node.stack.is_none() && !self.seen[index].id.is_virtual() {
                self.lines(index);
            }
        }
    }

    fn inside_parent(&mut self, index: usize) {
        let seen = &self.seen[index];
        let (id, node, area) = (seen.id, seen.node.clone(), seen.area);
        let Some(parent) = seen.parent else { return };
        let above = &self.seen[parent];
        let (above_id, above_area) = (above.id, above.area);
        let is_frame = matches!(above.node.kind, Kind::Frame | Kind::Component | Kind::Instance);
        if !is_frame || node.kind == Kind::Slice || above.node.component().is_some_and(|c| c.is_set) {
            return;
        }
        let inside = share_inside(area, above_area);
        let is_flowing = above.node.stack.is_some() && !node.item.absolute;
        if inside <= 0.0 && above.node.clips {
            let message = "the layer is outside its frame and cannot be seen".into();
            self.report("outside", Severity::Error, id, &node, Some(above_id), message, None);
        } else if is_flowing && (area.x1 > above_area.x1 + 1.0 || area.y1 > above_area.y1 + 1.0) {
            // Scrolling frames are meant to hold more than they show.
            if above.node.extra.scroll == [false; 2] {
                let message = "the content of the auto layout does not fit its frame".into();
                self.report("overflow", Severity::Warning, id, &node, Some(above_id), message, None);
            }
        } else if inside < 0.98 && above.node.clips && node.kind == Kind::Text {
            let message = "a part of the text is cut off by its frame".into();
            self.report("outside", Severity::Error, id, &node, Some(above_id), message, None);
        }
    }

    /// Texts that lie under other siblings or across another text.
    fn texts_in_the_way(&mut self, index: usize) {
        let children = self.seen[index].children.clone();
        for (at, &below) in children.iter().enumerate() {
            let text = &self.seen[below];
            if text.node.kind != Kind::Text || text.node.text().is_none_or(|t| t.characters.trim().is_empty()) {
                continue;
            }
            let (id, node, area) = (text.id, text.node.clone(), text.area);
            // A box may be larger than its letters, so a little overlap is fine.
            let core = area.inset(-(area.height() * 0.2).min(4.0));
            for &over in &children[at + 1..] {
                let other = &self.seen[over];
                let covered = core.intersect(other.area).area() > core.area() * 0.1;
                if !covered || other.node.mask.is_some() {
                    continue;
                }
                if other.node.kind == Kind::Text {
                    let message = "two texts lie on top of each other".into();
                    self.report("covered-text", Severity::Error, id, &node, Some(other.id), message, None);
                    break;
                }
                if is_opaque(&other.node) {
                    let message = "another layer covers the text".into();
                    self.report("covered-text", Severity::Error, id, &node, Some(other.id), message, None);
                    break;
                }
            }
        }
    }

    /// Edges that almost meet a line of siblings, and gaps that are almost equal.
    fn lines(&mut self, index: usize) {
        let children: Vec<usize> =
            self.seen[index].children.iter().copied().filter(|c| self.seen[*c].node.transform.is_translation()).collect();
        if !(3..=200).contains(&children.len()) {
            return;
        }
        for axis in [0, 1] {
            let start = |c: usize| if axis == 0 { self.seen[c].area.x0 } else { self.seen[c].area.y0 };
            // Three or more that share an edge make a line.
            let mut fixes = Vec::new();
            for &c in &children {
                let off = start(c);
                let line = children.iter().map(|o| start(*o)).find(|edge| {
                    let far = (edge - off).abs();
                    far > 0.01 && far <= SLIP && children.iter().filter(|o| (start(**o) - edge).abs() < 0.01).count() >= 2
                });
                let own = children.iter().filter(|o| (start(**o) - off).abs() < 0.01).count();
                if let Some(line) = line.filter(|_| own == 1) {
                    fixes.push((c, line - off));
                }
            }
            for (c, by) in fixes {
                let (id, node) = (self.seen[c].id, self.seen[c].node.clone());
                let by_pair = if axis == 0 { json!([by, 0]) } else { json!([0, by]) };
                let fix = json!({"name": "move_node", "args": {"id": id.to_string(), "by": by_pair}});
                let side = if axis == 0 { "left" } else { "top" };
                let message = format!("its {side} edge misses the line of its siblings by {:.2}", by.abs());
                self.report("misaligned", Severity::Info, id, &node, None, message, Some(fix));
            }
            self.gaps(index, &children, axis);
        }
    }

    fn gaps(&mut self, index: usize, children: &[usize], axis: usize) {
        let span = |c: &usize| {
            let a = self.seen[*c].area;
            if axis == 0 { (a.x0, a.x1, a.y0, a.y1) } else { (a.y0, a.y1, a.x0, a.x1) }
        };
        let mut row: Vec<_> = children.iter().map(span).collect();
        row.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Only a single row or column has gaps to compare.
        let apart = row.windows(2).all(|w| w[1].0 >= w[0].1);
        let together = row.iter().all(|r| r.2 < row[0].3 && r.3 > row[0].2);
        if !apart || !together {
            return;
        }
        let gaps: Vec<f64> = row.windows(2).map(|w| w[1].0 - w[0].1).collect();
        let (least, most) = gaps.iter().fold((f64::MAX, 0.0_f64), |(a, b), g| (a.min(*g), b.max(*g)));
        if most - least > 0.1 && most - least <= SLIP * 2.0 {
            let (id, node) = (self.seen[index].id, self.seen[index].node.clone());
            let ids: Vec<_> = children.iter().map(|c| self.seen[*c].id.to_string()).collect();
            let name = if axis == 0 { "HORIZONTAL" } else { "VERTICAL" };
            let fix = json!({"name": "distribute", "args": {"ids": ids, "axis": name}});
            let message = format!("the distances between its layers differ: {least:.1} to {most:.1}");
            self.report("uneven-gap", Severity::Info, id, &node, None, message, Some(fix));
        }
    }
}

/// Problems that appear when a frame gets narrower or wider.
pub fn responsive(ed: &mut Editor, renderer: &mut Renderer, ids: &[Id]) -> Vec<Problem> {
    let mut frames = Vec::new();
    for id in ids {
        let Some(node) = ed.doc.get(*id) else { continue };
        if matches!(node.kind, Kind::Page | Kind::Section) {
            frames.extend(ed.doc.children(*id).iter().copied());
        } else {
            frames.push(*id);
        }
    }
    frames.retain(|id| ed.doc.get(*id).is_some_and(|n| matches!(n.kind, Kind::Frame | Kind::Component) && n.visible));
    let mut out: Vec<Problem> = Vec::new();
    for frame in frames.into_iter().take(50) {
        let known: Vec<_> = check(ed, renderer, &[frame], &[]).iter().map(Problem::identity).collect();
        for part in TRIED {
            let mut trial = ed.fork();
            let Some(size) = trial.doc.get(frame).map(|n| n.size) else { continue };
            let width = (f64::from(size[0]) * part).round() as f32;
            if trial.edit("try a width", |tx| tx.resize(frame, [width, size[1]])).is_err() {
                continue;
            }
            let found = check(&mut trial, renderer, &[frame], &[]);
            let new = found.into_iter().filter(|p| {
                matches!(p.check, "text-cut" | "covered-text" | "outside" | "overflow") && p.severity != Severity::Info && !known.contains(&p.identity())
            });
            for problem in new {
                if out.iter().any(|p| p.id == problem.id && p.other == problem.other) {
                    continue;
                }
                let message = format!("at a width of {width}: {}", problem.message);
                out.push(Problem { check: "responsive", severity: Severity::Warning, message, fix: None, ..problem });
            }
        }
    }
    out
}
