//! Which part of a page an edit made look different.

use super::Scene;
use crate::{
    doc::{Change, Document},
    id::Id,
    node::*,
};
use kurbo::Rect;
use rustc_hash::FxHashSet;

/// Changed places above which drawing everything again is cheaper than telling them apart.
const MOST: usize = 2000;

#[derive(Default)]
pub struct Damage {
    /// Everything may look different.
    all: bool,
    /// Where a layer was, in the coordinates of its parent then.
    spots: Vec<(Id, Rect)>,
    /// Of these, how many were added for a layer that is posed.
    spoiled: usize,
    /// Layers to measure where they are now.
    moved: FxHashSet<Id>,
}

/// Places to draw again.
#[derive(Debug, Clone, PartialEq)]
pub enum Redraw {
    Everything,
    /// Page and box in its coordinates.
    Boxes(Vec<(Id, Rect)>),
}

impl Scene {
    /// Remember where a layer was drawn. Runs before anything known about it is dropped.
    pub(super) fn note(&mut self, doc: &Document, change: &Change) {
        if self.damage.all {
            return;
        }
        for (is_after, node) in [(false, &change.before), (true, &change.after)] {
            let Some(node) = node else { continue };
            if node.kind == Kind::Page {
                let same = change.before.as_ref().map(|n| &n.extra.page) == change.after.as_ref().map(|n| &n.extra.page);
                self.damage.all |= !same;
                continue;
            }
            if is_after {
                self.damage.moved.insert(node.id);
            } else {
                self.spot(node);
            }
            // A mask or a part of a boolean decides what is seen of its neighbours.
            let mut inner = node.clone();
            while let Some(parent) = doc.get(inner.parent).filter(|p| inner.mask.is_some() || p.kind == Kind::Boolean) {
                self.note_whole(parent);
                inner = parent.clone();
            }
        }
        if self.damage.spots.len() + self.damage.moved.len() > MOST {
            self.damage_all();
        }
    }

    pub(super) fn note_whole(&mut self, node: &Node) {
        self.spot(node);
        self.damage.moved.insert(node.id);
    }

    pub(super) fn damage_all(&mut self) {
        self.damage = Damage { all: true, ..Damage::default() };
    }

    fn spot(&mut self, node: &Node) {
        // Between redraws only the first position was on screen.
        if self.damage.moved.contains(&node.id) {
            return;
        }
        // A layer whose box is not known has not been drawn since it last changed.
        let Some(extent) = self.extents.get(&node.id).filter(|e| node.visible && e.ink.area() > 0.0) else { return };
        self.damage.spots.push((node.parent, node.transform.affine().transform_rect_bbox(extent.ink)));
    }

    /// Draw everything of a layer again, wherever its parts are posed now.
    pub fn spoil(&mut self, doc: &Document, id: Id) {
        let Some(node) = self.node(doc, id).filter(|n| n.visible && !self.damage.all) else { return };
        let ink = self.extent(doc, id).ink;
        if ink.area() > 0.0 {
            self.damage.spots.push((node.parent, node.transform.affine().transform_rect_bbox(ink)));
            self.damage.spoiled += 1;
        }
    }

    /// Take the last [`Scene::spoil`] back, when nothing changed since.
    pub fn unspoil(&mut self) {
        if self.damage.spoiled > 0 && !self.damage.all {
            self.damage.spots.pop();
            self.damage.spoiled -= 1;
        }
    }

    /// What has to be drawn again since the last call.
    pub fn redraw(&mut self, doc: &Document) -> Redraw {
        let damage = std::mem::take(&mut self.damage);
        if damage.all {
            return Redraw::Everything;
        }
        let mut spots = damage.spots;
        for id in damage.moved {
            let Some(node) = doc.get(id).filter(|n| n.visible).cloned() else { continue };
            let ink = self.extent(doc, id).ink;
            if ink.area() > 0.0 {
                spots.push((node.parent, node.transform.affine().transform_rect_bbox(ink)));
            }
        }
        let mut boxes: Vec<(Id, Rect)> = Vec::with_capacity(spots.len());
        for (parent, area) in spots {
            // A layer that went with its parent was inside the box of the parent.
            let Some(page) = doc.page_of(parent) else { continue };
            let area = self.world(doc, parent).transform_rect_bbox(area);
            // Glass and background blur show what is around them.
            let reach = f64::from(self.extent(doc, page).backdrop.unwrap_or(0.0));
            boxes.push((page, area.inflate(reach + 1.0, reach + 1.0)));
        }
        Redraw::Boxes(boxes)
    }
}
