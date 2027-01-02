//! Aligning, distributing, flipping and switching auto layout on and off.

use super::Tx;
use crate::{doc::Result, id::Id, node::*};
use kurbo::{Affine, Point, Rect};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    CenterX,
    Right,
    Top,
    CenterY,
    Bottom,
}

impl Edge {
    fn axis(self) -> usize {
        usize::from(matches!(self, Edge::Top | Edge::CenterY | Edge::Bottom))
    }

    fn share(self) -> f64 {
        match self {
            Edge::Left | Edge::Top => 0.0,
            Edge::CenterX | Edge::CenterY => 0.5,
            Edge::Right | Edge::Bottom => 1.0,
        }
    }
}

fn span(rect: Rect, axis: usize) -> (f64, f64) {
    if axis == 0 { (rect.x0, rect.x1) } else { (rect.y0, rect.y1) }
}

fn along(axis: usize, by: f64) -> [f64; 2] {
    if axis == 0 { [by, 0.0] } else { [0.0, by] }
}

impl Tx<'_> {
    /// Align several layers with each other, or one with its parent.
    pub fn align(&mut self, ids: &[Id], edge: Edge) -> Result<()> {
        let ids = self.tops(ids)?;
        let to = match ids[..] {
            [] => return Err("nothing is selected".into()),
            [only] => {
                let parent = self.scene.parent(self.doc, only).ok_or("a page cannot be aligned")?;
                if self.node(parent)?.kind == Kind::Page {
                    return Ok(());
                }
                self.bounds(&[parent])?
            }
            _ => self.bounds(&ids)?,
        };
        let (axis, share) = (edge.axis(), edge.share());
        let at = |rect: Rect| {
            let (start, end) = span(rect, axis);
            start + (end - start) * share
        };
        for id in ids {
            let by = at(to) - at(self.bounds(&[id])?);
            if by.abs() > 1e-9 {
                self.nudge(&[id], along(axis, by))?;
            }
        }
        Ok(())
    }

    /// Make the gaps between layers equal, or exactly `gap` when given.
    pub fn distribute(&mut self, ids: &[Id], axis: usize, gap: Option<f64>) -> Result<()> {
        let mut boxes = Vec::new();
        for id in self.tops(ids)? {
            boxes.push((id, span(self.bounds(&[id])?, axis)));
        }
        if boxes.len() < 2 || (gap.is_none() && boxes.len() < 3) {
            return Err("select at least three layers to distribute".into());
        }
        boxes.sort_by(|a, b| a.1.0.total_cmp(&b.1.0));
        let taken: f64 = boxes.iter().map(|(_, (start, end))| end - start).sum();
        let first = boxes[0].1.0;
        let last = boxes.iter().map(|b| b.1.1).fold(f64::MIN, f64::max);
        let gap = gap.unwrap_or((last - first - taken) / (boxes.len() - 1) as f64);
        let mut at = first;
        for (id, (start, end)) in boxes {
            self.nudge(&[id], along(axis, at - start))?;
            at += end - start + gap;
        }
        Ok(())
    }

    pub fn flip(&mut self, ids: &[Id], axis: usize) -> Result<()> {
        let center = self.bounds(ids)?.center();
        let mirror = if axis == 0 { Affine::scale_non_uniform(-1.0, 1.0) } else { Affine::scale_non_uniform(1.0, -1.0) };
        self.turn(ids, about(center, mirror))
    }

    /// Turn layers clockwise around the middle of the selection.
    pub fn rotate(&mut self, ids: &[Id], degrees: f64) -> Result<()> {
        let center = self.bounds(ids)?.center();
        self.turn(ids, about(center, Affine::rotate(degrees.to_radians())))
    }

    /// Switch on auto layout, reading direction, gap and padding from where the children stand.
    pub fn stack(&mut self, id: Id, axis: Option<Axis>) -> Result<()> {
        let node = self.node(id)?;
        if !matches!(node.kind, Kind::Frame | Kind::Component | Kind::Instance) {
            return Err("only frames and components can have auto layout".into());
        }
        if let Some(stack) = &node.stack {
            let Some(axis) = axis.filter(|a| *a != stack.axis) else { return Ok(()) };
            let grid = (axis == Axis::Grid && stack.grid.is_none()).then(|| {
                let count = self.children(id).len();
                self.first_grid(count, stack.gap)
            });
            return self.update(id, |n| {
                let stack = Arc::make_mut(n.stack.get_or_insert_default());
                if grid.is_some() {
                    stack.grid = grid;
                }
                if stack.axis != Axis::Grid && axis != Axis::Grid {
                    (stack.hug_primary, stack.hug_counter) = (stack.hug_counter, stack.hug_primary);
                }
                stack.axis = axis;
            });
        }
        let mut boxes = Vec::new();
        for child in self.children(id) {
            let child_node = self.node(child)?;
            if child_node.visible {
                boxes.push((child, crate::layout::bounds(child_node.transform, child_node.size)));
            }
        }
        let mut stack = guess(&boxes.iter().map(|b| b.1).collect::<Vec<_>>(), node.rect(), axis);
        if stack.axis == Axis::Grid {
            stack.grid = Some(self.first_grid(boxes.len(), stack.gap));
        }
        let p = usize::from(stack.axis == Axis::Vertical);
        // The flow follows the order of the layers, so that has to match where they stand.
        if !id.is_virtual() && node.kind != Kind::Instance {
            boxes.sort_by(|a, b| span(a.1, p).0.total_cmp(&span(b.1, p).0));
            for (index, (child, _)) in boxes.iter().enumerate() {
                if self.doc.children(id).get(index) != Some(child) {
                    self.place(*child, id, index)?;
                }
            }
        }
        self.update(id, |n| n.stack = Some(Arc::new(stack)))
    }

    /// Two columns with room for `count` children.
    pub fn first_grid(&mut self, count: usize, gap: f32) -> Arc<Grid> {
        let mut tracks = |count: usize| -> Vec<Track> {
            let keys = crate::order::spread(None, None, count);
            keys.into_iter().map(|key| Track { id: self.doc.new_id(), order: key.into(), min: (TrackKind::Hug, 0.0), max: (TrackKind::Flex, 1.0) }).collect()
        };
        Arc::new(Grid { columns: tracks(2), rows: tracks(count.div_ceil(2).max(1)), column_gap: gap, row_gap: gap })
    }

    /// Switch auto layout off, leaving everything where it is.
    pub fn unstack(&mut self, id: Id) -> Result<()> {
        for child in self.children(id) {
            if self.node(child)?.item.absolute || self.node(child)?.item.grow != 0.0 {
                self.update(child, |n| {
                    let item = n.item_mut();
                    (item.absolute, item.grow, item.align) = (false, 0.0, SelfAlign::Auto);
                })?;
            }
        }
        self.update(id, |n| n.stack = None)
    }
}

pub fn about(center: Point, turn: Affine) -> Affine {
    Affine::translate(center.to_vec2()) * turn * Affine::translate(-center.to_vec2())
}

fn guess(boxes: &[Rect], frame: Rect, axis: Option<Axis>) -> Stack {
    let Some(all) = boxes.iter().copied().reduce(|a, b| a.union(b)) else {
        return Stack { axis: axis.unwrap_or_default(), gap: 10.0, padding: [10.0; 4], ..Stack::default() };
    };
    let overlap = |axis: usize| {
        let mut spans: Vec<_> = boxes.iter().map(|b| span(*b, axis)).collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        spans.windows(2).map(|w| (w[0].1 - w[1].0).max(0.0)).sum::<f64>()
    };
    let axis = axis.unwrap_or(if overlap(1) < overlap(0) { Axis::Vertical } else { Axis::Horizontal });
    let p = usize::from(axis == Axis::Vertical);
    let mut spans: Vec<_> = boxes.iter().map(|b| span(*b, p)).collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut gaps: Vec<f64> = spans.windows(2).map(|w| w[1].0 - w[0].1).collect();
    gaps.sort_by(f64::total_cmp);
    let gap = gaps.get(gaps.len() / 2).copied().unwrap_or(10.0).max(0.0).round() as f32;
    let pad = |v: f64| v.max(0.0).round() as f32;
    let padding = [pad(all.y0 - frame.y0), pad(frame.x1 - all.x1), pad(frame.y1 - all.y1), pad(all.x0 - frame.x0)];
    let (start, end) = span(all, 1 - p);
    let near = |a: f64, b: f64| (a - b).abs() < 1.0;
    let lined = |pick: fn((f64, f64)) -> f64, to: f64| boxes.iter().all(|b| near(pick(span(*b, 1 - p)), to));
    let align = if lined(|s| s.0, start) {
        Align::Min
    } else if lined(|s| (s.0 + s.1) / 2.0, (start + end) / 2.0) {
        Align::Center
    } else if lined(|s| s.1, end) {
        Align::Max
    } else {
        Align::Min
    };
    Stack { axis, gap, padding, align, hug_primary: true, hug_counter: true, ..Stack::default() }
}
