//! Auto layout, constraints and text sizing over a tree of boxes.
//!
//! The boxes are a working copy: the caller decides which results go back into the document.

mod flow;
mod grid;
mod place;

pub use place::bounds;

use crate::{
    id::Id,
    node::{Kind, Matrix, Node, SelfAlign, TextResize},
    text::{Limits, Texts},
};
use std::sync::Arc;

/// Smallest size a layout may give a layer, as in Figma.
pub const MIN_SIZE: f32 = 0.01;

pub struct Item {
    pub node: Arc<Node>,
    /// Size the children were last arranged for.
    pub was: [f32; 2],
    pub size: [f32; 2],
    pub transform: Matrix,
    pub children: Vec<usize>,
    /// The layer itself or something inside it changed.
    pub dirty: bool,
    /// The text or its style changed, so its size has to be measured again.
    pub measure: bool,
    /// Known width of a text of one line, which its font would not give here.
    pub advance: Option<f32>,
    /// The edit itself put the layer here, so its constraints do not move it again.
    pub placed: bool,
    /// Children have not been asked for yet; see [`Host::children`].
    pub folded: bool,
}

impl Item {
    pub fn new(node: Arc<Node>) -> Self {
        let (size, transform) = (node.size, node.transform);
        Self { node, was: size, size, transform, children: Vec::new(), dirty: false, measure: false, advance: None, placed: false, folded: false }
    }
}

/// What a layout needs from outside its tree.
pub trait Host {
    fn texts(&mut self) -> &mut Texts;
    /// Children of a folded layer. Most of a document never changes size, so its layers are
    /// only looked up when they have to be arranged.
    fn children(&mut self, _id: Id) -> Vec<Item> {
        Vec::new()
    }
}

impl Host for Texts {
    fn texts(&mut self) -> &mut Texts {
        self
    }
}

pub struct Tree<'a> {
    pub items: Vec<Item>,
    pub host: &'a mut dyn Host,
}

/// A length `node` can have on an axis. A line has no height and a straight path may lack one.
fn limit(node: &Node, axis: usize, value: f32) -> f32 {
    if node.kind == Kind::Line && axis == 1 {
        return 0.0;
    }
    let least = if node.kind == Kind::Vector && node.size[axis] == 0.0 { 0.0 } else { MIN_SIZE };
    let (min, max) = (node.item.min[axis], node.item.max[axis]);
    value.min(max.unwrap_or(f32::MAX)).max(min.unwrap_or(0.0)).max(least)
}

impl Tree<'_> {
    pub fn push(&mut self, item: Item) -> usize {
        self.items.push(item);
        self.items.len() - 1
    }

    /// Lay out a layer. `want` fixes an axis from outside; `None` leaves the layer its own size.
    pub fn arrange(&mut self, i: usize, want: [Option<f32>; 2]) -> [f32; 2] {
        let item = &self.items[i];
        let node = item.node.clone();
        let limit = |axis: usize, value: f32| limit(&node, axis, value);
        let want = [want[0].map(|w| limit(0, w)), want[1].map(|h| limit(1, h))];
        let same = |axis: usize| want[axis].is_none_or(|w| (w - item.size[axis]).abs() < 1e-3);
        if !item.dirty && !item.measure && same(0) && same(1) {
            return item.size;
        }
        let stored = item.size;
        self.unfold(i);
        let want = locked_aspect(&node, want);
        let size = if node.kind == Kind::Text {
            self.text(i, want)
        } else if let Some(stack) = node.stack.clone() {
            match &stack.grid {
                Some(grid) if stack.axis == crate::node::Axis::Grid => self.grid(i, &stack, grid, want),
                _ => self.flow(i, &stack, want),
            }
        } else {
            [want[0].unwrap_or(limit(0, stored[0])), want[1].unwrap_or(limit(1, stored[1]))]
        };
        self.items[i].size = size;
        self.settle(i);
        if node.kind == Kind::Group && want == [None, None] {
            self.fit(i);
        }
        let size = self.items[i].size;
        self.items[i].was = size;
        self.items[i].dirty = false;
        self.items[i].measure = false;
        size
    }

    fn unfold(&mut self, i: usize) {
        if !std::mem::take(&mut self.items[i].folded) {
            return;
        }
        let children = self.host.children(self.items[i].node.id);
        let first = self.items.len();
        self.items[i].children = (first..first + children.len()).collect();
        self.items.extend(children);
    }

    fn text(&mut self, i: usize, want: [Option<f32>; 2]) -> [f32; 2] {
        let item = &self.items[i];
        let (node, size) = (item.node.clone(), item.size);
        let Some(block) = node.text() else { return size };
        let limit = |axis: usize, value: f32| limit(&node, axis, value);
        // A text that fills its parent wraps like one with a fixed width.
        let width = match (block.resize, want[0]) {
            (_, Some(width)) => Some(width),
            (TextResize::WidthAndHeight, None) => None,
            (_, None) => Some(size[0]),
        };
        let resized = width.is_some_and(|w| (w - size[0]).abs() > 1e-3);
        if block.resize == TextResize::None || !(item.measure || resized) {
            return [want[0].unwrap_or(size[0]), want[1].unwrap_or(size[1])];
        }
        // Figma gives such a box a whole size. A sum like 480.00003 is still 480.
        let whole = |size: [f32; 2]| size.map(|v| (v - 0.01).ceil());
        let mut found = whole(self.host.texts().layout(block, Limits { width, height: None }).size);
        if width.is_none() && let Some(advance) = item.advance {
            found[0] = (advance - 0.01).ceil().max(MIN_SIZE);
        }
        if width.is_none() && limit(0, found[0]) < found[0] {
            // Past its maximum width the text starts to wrap.
            found = whole(self.host.texts().layout(block, Limits { width: Some(limit(0, found[0])), height: None }).size);
        }
        [width.unwrap_or_else(|| limit(0, found[0])), want[1].unwrap_or_else(|| limit(1, found[1]))]
    }

    /// Children that take part in the flow, in order.
    fn flowing(&self, i: usize) -> Vec<usize> {
        let takes_part = |c: &usize| {
            let node = &self.items[*c].node;
            node.visible && !node.item.absolute
        };
        self.items[i].children.iter().copied().filter(takes_part).collect()
    }

    /// Distance from the top of a layer to the baseline of its first text, which is drawn on a
    /// whole number.
    fn baseline(&mut self, i: usize) -> f32 {
        let node = self.items[i].node.clone();
        let height = self.items[i].size[1];
        if let Some(block) = node.text() {
            let width = (block.resize != TextResize::WidthAndHeight).then_some(self.items[i].size[0]);
            let layout = self.host.texts().layout(block, Limits { width, height: None });
            return layout.lines.first().map_or(height, |line| line.baseline.round());
        }
        self.unfold(i);
        if node.stack.is_some()
            && let Some(first) = self.flowing(i).first().copied()
        {
            return self.items[first].transform.y() as f32 + self.baseline(first);
        }
        height
    }
}

/// A layer that keeps its proportions follows the axis that is imposed on it.
fn locked_aspect(node: &Node, want: [Option<f32>; 2]) -> [Option<f32>; 2] {
    let Some([w, h]) = node.item.aspect else { return want };
    if node.kind == Kind::Text {
        return want;
    }
    match want {
        [Some(width), None] => [Some(width), Some(width * h / w)],
        [None, Some(height)] => [Some(height * w / h), Some(height)],
        _ => want,
    }
}

/// Whether a child stretches across the parent's counter axis.
fn stretches(node: &Node) -> bool {
    node.item.align == SelfAlign::Stretch
}

#[cfg(test)]
mod tests;
