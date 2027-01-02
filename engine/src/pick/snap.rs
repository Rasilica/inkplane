//! Lining a moving box up with what is around it.

use crate::{edit::Editor, id::Id, node::*};
use kurbo::Rect;
use rustc_hash::FxHashSet;

/// Neighbours looked at. More would slow a drag down without helping.
const MOST: usize = 400;

/// A line to show while snapping: `at` on the axis, reaching from `from` to `to` on the other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub vertical: bool,
    pub at: f64,
    pub from: f64,
    pub to: f64,
    /// The line marks one of several equal gaps.
    pub gap: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snap {
    /// Distance to add to the movement.
    pub by: [f64; 2],
    pub lines: Vec<Line>,
}

/// Edges and centers around a drag, gathered once when it begins.
#[derive(Debug, Clone, Default)]
pub struct Snapper {
    boxes: Vec<Rect>,
    guides: Vec<(bool, f64)>,
}

fn span(area: Rect, axis: usize) -> (f64, f64) {
    if axis == 0 { (area.x0, area.x1) } else { (area.y0, area.y1) }
}

/// Edges of the layout guides of an upright frame, on the page.
fn laid_over(ed: &mut Editor, frame: Id) -> Vec<(bool, f64)> {
    let Some(node) = ed.scene.node(&ed.doc, frame).filter(|n| !n.extra.grids.is_empty()) else { return Vec::new() };
    let [a, b, c, d, x, y] = ed.scene.world(&ed.doc, frame).as_coeffs();
    if b.abs() > 1e-6 || c.abs() > 1e-6 {
        return Vec::new();
    }
    let stripes = node.extra.grids.iter().filter(|g| g.visible).flat_map(|g| g.stripes(node.size));
    let place = |across: bool, at: f32| if across { (true, a * f64::from(at) + x) } else { (false, d * f64::from(at) + y) };
    stripes.flat_map(|(across, start, end)| [place(across, start), place(across, end)]).collect()
}

impl Snapper {
    /// `view` is the visible part of the page. Layers outside it do not attract, and neither do
    /// the guides of the page and the layout guides of the frames unless they are `shown`.
    pub fn new(ed: &mut Editor, page: Id, moving: &[Id], view: Rect, shown: [bool; 2]) -> Self {
        let mut out = Self::default();
        let mut parents: Vec<Id> = Vec::new();
        for id in moving {
            if let Some(parent) = ed.scene.parent(&ed.doc, *id)
                && !parents.contains(&parent)
            {
                parents.push(parent);
            }
        }
        if parents.is_empty() {
            parents.push(page);
        }
        let moving: FxHashSet<Id> = moving.iter().copied().collect();
        for parent in parents {
            let is_page = ed.doc.get(parent).is_some_and(|n| n.kind == Kind::Page);
            if !is_page && let Some(area) = placed(ed, parent) {
                out.boxes.push(area);
            }
            if shown[1] {
                out.guides.extend(laid_over(ed, parent));
            }
            for child in ed.scene.children(&ed.doc, parent) {
                if out.boxes.len() >= MOST {
                    break;
                }
                let shows = ed.scene.node(&ed.doc, child).is_some_and(|n| n.visible);
                if !shows || moving.contains(&child) {
                    continue;
                }
                if let Some(area) = placed(ed, child).filter(|a| a.intersect(view).area() > 0.0) {
                    out.boxes.push(area);
                }
            }
        }
        if shown[0] && let Some(info) = ed.doc.get(page).and_then(|p| p.extra.page.clone()) {
            out.guides.extend(info.guides.iter().map(|(vertical, at)| (*vertical, f64::from(*at))));
        }
        out
    }

    /// Move `area` onto the nearest lines within `reach`. `edges` limits which sides may snap,
    /// for a resize: left, right, top, bottom. Centers snap only when all four are free.
    pub fn snap(&self, area: Rect, reach: f64, edges: [bool; 4]) -> Snap {
        let mut out = Snap::default();
        for axis in [0, 1] {
            let (start, end) = span(area, axis);
            let own: Vec<f64> = match (edges[axis * 2], edges[axis * 2 + 1]) {
                (true, true) => vec![start, (start + end) / 2.0, end],
                (true, false) => vec![start],
                (false, true) => vec![end],
                (false, false) => continue,
            };
            let mut best = f64::MAX;
            for target in self.targets(axis) {
                for at in &own {
                    let by = target - at;
                    if by.abs() <= reach && by.abs() < best.abs() - 1e-9 {
                        best = by;
                    }
                }
            }
            if let Some(by) = self.even_gap(area, axis, reach).filter(|by| own.len() == 3 && by.abs() < best.abs() - 1e-9) {
                best = by;
            }
            if best != f64::MAX {
                out.by[axis] = best;
            }
        }
        let moved = if edges == [true; 4] {
            area + kurbo::Vec2::new(out.by[0], out.by[1])
        } else {
            let shift = |on: bool, by: f64| if on { by } else { 0.0 };
            Rect::new(
                area.x0 + shift(edges[0], out.by[0]),
                area.y0 + shift(edges[2], out.by[1]),
                area.x1 + shift(edges[1], out.by[0]),
                area.y1 + shift(edges[3], out.by[1]),
            )
        };
        out.lines = self.lines(moved, edges);
        out
    }

    fn targets(&self, axis: usize) -> impl Iterator<Item = f64> {
        let boxes = self.boxes.iter().flat_map(move |b| {
            let (start, end) = span(*b, axis);
            [start, (start + end) / 2.0, end]
        });
        boxes.chain(self.guides.iter().filter(move |(vertical, _)| *vertical == (axis == 0)).map(|(_, at)| *at))
    }

    /// Neighbours in the same row or column, in order.
    fn row(&self, area: Rect, axis: usize) -> Vec<Rect> {
        let (from, to) = span(area, 1 - axis);
        let mut row: Vec<Rect> = self
            .boxes
            .iter()
            .copied()
            .filter(|b| {
                let (start, end) = span(*b, 1 - axis);
                let (a, z) = span(*b, axis);
                // The box around everything is not a neighbour.
                start < to && end > from && !(a <= span(area, axis).0 && z >= span(area, axis).1)
            })
            .collect();
        row.sort_by(|a, b| span(*a, axis).0.total_cmp(&span(*b, axis).0));
        row
    }

    /// Movement that makes the gap beside the box equal to one between its neighbours.
    fn even_gap(&self, area: Rect, axis: usize, reach: f64) -> Option<f64> {
        let (start, end) = span(area, axis);
        let row = self.row(area, axis);
        let left = row.iter().rfind(|b| span(**b, axis).1 <= start + reach);
        let right = row.iter().find(|b| span(**b, axis).0 >= end - reach);
        let mut found: Vec<f64> = Vec::new();
        if let (Some(l), Some(r)) = (left, right) {
            found.push((span(*l, axis).1 + span(*r, axis).0 - end - start) / 2.0);
        }
        for pair in row.windows(2) {
            let gap = span(pair[1], axis).0 - span(pair[0], axis).1;
            if gap <= 0.0 {
                continue;
            }
            if let Some(l) = left {
                found.push(span(*l, axis).1 + gap - start);
            }
            if let Some(r) = right {
                found.push(span(*r, axis).0 - gap - end);
            }
        }
        found.into_iter().filter(|by| by.abs() <= reach).min_by(|a, b| a.abs().total_cmp(&b.abs()))
    }

    /// Lines through everything the box now meets.
    fn lines(&self, area: Rect, edges: [bool; 4]) -> Vec<Line> {
        let mut out: Vec<Line> = Vec::new();
        for axis in [0, 1] {
            let (start, end) = span(area, axis);
            let (low, high) = span(area, 1 - axis);
            let mut own = Vec::new();
            if edges[axis * 2] {
                own.push(start);
            }
            if edges[axis * 2 + 1] {
                own.push(end);
            }
            if own.len() == 2 {
                own.push((start + end) / 2.0);
            }
            for at in own {
                let mut line: Option<Line> = None;
                for other in &self.boxes {
                    let (a, z) = span(*other, axis);
                    if [a, (a + z) / 2.0, z].iter().any(|t| (t - at).abs() < 0.01) {
                        let (from, to) = span(*other, 1 - axis);
                        let known = line.map_or((low, high), |l| (l.from, l.to));
                        line = Some(Line { vertical: axis == 0, at, from: known.0.min(from), to: known.1.max(to), gap: false });
                    }
                }
                if self.guides.iter().any(|(vertical, g)| *vertical == (axis == 0) && (g - at).abs() < 0.01) && line.is_none() {
                    line = Some(Line { vertical: axis == 0, at, from: low, to: high, gap: false });
                }
                out.extend(line);
            }
            if edges == [true; 4] {
                self.equal_gaps(area, axis, &mut out);
            }
        }
        out
    }

    fn equal_gaps(&self, area: Rect, axis: usize, out: &mut Vec<Line>) {
        let mut row = self.row(area, axis);
        row.push(area);
        row.sort_by(|a, b| span(*a, axis).0.total_cmp(&span(*b, axis).0));
        let gaps: Vec<(f64, f64, f64)> = row
            .windows(2)
            .map(|w| {
                let middle = (span(w[0], 1 - axis).0.max(span(w[1], 1 - axis).0) + span(w[0], 1 - axis).1.min(span(w[1], 1 - axis).1)) / 2.0;
                (span(w[0], axis).1, span(w[1], axis).0, middle)
            })
            .collect();
        let own = row.iter().position(|b| *b == area).unwrap_or(0);
        let beside: Vec<f64> = [own.checked_sub(1), Some(own)].into_iter().flatten().filter_map(|i| gaps.get(i)).map(|g| g.1 - g.0).collect();
        for size in beside.into_iter().filter(|s| *s > 0.0) {
            let equal: Vec<_> = gaps.iter().filter(|g| (g.1 - g.0 - size).abs() < 0.01).collect();
            if equal.len() >= 2 {
                // A gap is marked by a line along the axis itself.
                let lines = equal.iter().map(|g| Line { vertical: axis == 1, at: g.2, from: g.0, to: g.1, gap: true });
                out.extend(lines.filter(|l| !out.contains(l)).collect::<Vec<_>>());
            }
        }
    }
}

fn placed(ed: &mut Editor, id: Id) -> Option<Rect> {
    let node = ed.scene.node(&ed.doc, id)?;
    Some(ed.scene.world(&ed.doc, id).transform_rect_bbox(node.rect()))
}
