//! Grouping, copying and ordering layers.

use super::Tx;
use crate::{
    doc::Result,
    id::Id,
    node::*,
    order,
};
use kurbo::{Affine, Rect};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

/// Most layers one copy may make.
const MAX_COPY: usize = 200_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shift {
    Front,
    Forward,
    Backward,
    Back,
}

impl Tx<'_> {
    /// The layers without those inside another one of the list, from back to front.
    pub fn tops(&mut self, ids: &[Id]) -> Result<Vec<Id>> {
        if let [id] = ids {
            self.node(*id)?;
            return Ok(vec![*id]);
        }
        let chosen: FxHashSet<Id> = ids.iter().copied().collect();
        // Siblings already have a back-to-front order. No ancestor paths are needed.
        if let Some(parent) = ids.first().and_then(|id| self.doc.get(*id)).map(|n| n.parent)
            && !parent.is_none()
            && ids.iter().all(|id| self.doc.get(*id).is_some_and(|n| n.parent == parent))
        {
            return Ok(self.doc.children(parent).iter().copied().filter(|id| chosen.contains(id)).collect());
        }
        let mut places: FxHashMap<Id, FxHashMap<Id, usize>> = FxHashMap::default();
        let mut out: Vec<(Vec<usize>, Id)> = Vec::new();
        for id in ids {
            self.node(*id)?;
            let mut path = Vec::new();
            let mut at = *id;
            let mut inside = false;
            while let Some(parent) = self.scene.parent(self.doc, at) {
                inside |= chosen.contains(&parent);
                let among = places.entry(parent).or_insert_with(|| self.children(parent).into_iter().zip(0..).collect());
                path.push(among.get(&at).copied().unwrap_or(0));
                at = parent;
            }
            path.reverse();
            if !inside {
                out.push((path, *id));
            }
        }
        out.sort();
        out.dedup();
        Ok(out.into_iter().map(|(_, id)| id).collect())
    }

    /// Put layers into `parent` in their order, directly behind `under` or in front of everything.
    pub fn put(&mut self, ids: &[Id], parent: Id, under: Option<Id>) -> Result<()> {
        let children = self.doc.children(parent);
        let end = under.and_then(|u| children.iter().position(|c| *c == u)).unwrap_or(children.len());
        // Dropping a run back into its own slot must not allocate new order keys.
        if children[..end].ends_with(ids) {
            return Ok(());
        }
        for id in ids {
            let others = || self.doc.children(parent).iter().filter(|c| *c != id);
            let at = under.and_then(|u| others().position(|c| *c == u)).unwrap_or(usize::MAX);
            if self.doc.get(*id).is_some_and(|n| n.parent == parent) {
                self.place(*id, parent, at)?;
            } else {
                self.reparent(*id, parent, at)?;
            }
        }
        Ok(())
    }

    /// Box around layers in page coordinates.
    pub fn bounds(&mut self, ids: &[Id]) -> Result<Rect> {
        let boxes: Vec<Rect> = ids.iter().map(|id| self.scene.bounds(self.doc, *id)).collect();
        boxes.into_iter().reduce(|a, b| a.union(b)).ok_or_else(|| "nothing is selected".into())
    }

    /// Put layers into a new container that takes the place of the topmost one.
    pub fn wrap(&mut self, ids: &[Id], mut node: Node) -> Result<Id> {
        let ids = self.tops(ids)?;
        let top = *ids.last().ok_or("nothing is selected")?;
        ids.iter().try_for_each(|id| self.real(*id))?;
        let parent = self.doc.need(top)?.parent;
        if self.doc.need(parent)?.kind == Kind::Document {
            return Err("a page cannot be grouped".into());
        }
        let place = self.world(parent);
        let bounds = place.inverse().transform_rect_bbox(self.bounds(&ids)?);
        node.parent = parent;
        node.transform = Matrix::at(bounds.x0, bounds.y0);
        node.size = [bounds.width() as f32, bounds.height() as f32];
        let index = self.doc.children(parent).iter().position(|c| *c == top).unwrap_or(0) + 1;
        node.order = self.doc.order_at(parent, index, None);
        if self.doc.need(parent)?.stack.is_some() {
            // In a flow the container stands where its first layer was.
            let item = self.doc.need(top)?.item.clone();
            node.item = Arc::new(Item { cell: item.cell, ..Item::default() });
        }
        let id = self.insert(node)?;
        for (index, child) in ids.into_iter().enumerate() {
            self.reparent(child, id, index)?;
        }
        Ok(id)
    }

    pub fn group(&mut self, ids: &[Id]) -> Result<Id> {
        self.wrap(ids, Node::new(Kind::Group, "Group"))
    }

    pub fn frame(&mut self, ids: &[Id]) -> Result<Id> {
        self.wrap(ids, Node::new(Kind::Frame, "Frame"))
    }

    pub fn combine(&mut self, ids: &[Id], op: BooleanOp) -> Result<Id> {
        let ids = self.tops(ids)?;
        if let [only] = ids[..]
            && self.doc.need(only)?.kind == Kind::Boolean
        {
            self.update(only, |n| n.shape = Shape::Boolean(op))?;
            return Ok(only);
        }
        if ids.len() < 2 {
            return Err("select at least two layers to combine".into());
        }
        // The result looks like the bottom layer for subtraction and like the top one otherwise.
        let model = if op == BooleanOp::Subtract { ids[0] } else { ids[ids.len() - 1] };
        let model = self.node(model)?;
        let name = match op {
            BooleanOp::Union => "Union",
            BooleanOp::Subtract => "Subtract",
            BooleanOp::Intersect => "Intersect",
            BooleanOp::Exclude => "Exclude",
        };
        let node = Node {
            shape: Shape::Boolean(op),
            fills: model.fills.clone(),
            strokes: model.strokes.clone(),
            stroke: model.stroke.clone(),
            effects: model.effects.clone(),
            ..Node::new(Kind::Boolean, name)
        };
        self.wrap(&ids, node)
    }

    /// Replace containers by their children. Returns the children.
    pub fn ungroup(&mut self, ids: &[Id]) -> Result<Vec<Id>> {
        let mut out = Vec::new();
        for id in self.tops(ids)? {
            self.real(id)?;
            let node = self.doc.need(id)?.clone();
            if !node.is_container() || matches!(node.kind, Kind::Page | Kind::Document) || node.component().is_some() {
                continue;
            }
            let at = self.doc.children(node.parent).iter().position(|c| *c == id).unwrap_or(0);
            for (index, child) in self.doc.children(id).to_vec().into_iter().enumerate() {
                self.reparent(child, node.parent, at + index)?;
                if node.opacity < 1.0 {
                    self.update(child, |n| n.opacity *= node.opacity)?;
                }
                out.push(child);
            }
            // An empty group removes itself; a frame does not.
            if self.doc.get(id).is_some() {
                self.remove(id)?;
            }
        }
        if out.is_empty() {
            return Err("the selection has no group or frame to take apart".into());
        }
        Ok(out)
    }

    /// Copy a layer with everything inside it, directly above the original when `parent` is its own.
    pub fn duplicate(&mut self, id: Id, parent: Id, index: usize) -> Result<Id> {
        self.real(parent)?;
        if id.is_virtual() {
            return self.materialize(id, parent, index);
        }
        let ids = self.doc.subtree(id);
        if ids.len() > MAX_COPY {
            return Err("too many layers to copy at once".into());
        }
        let props = |id: &Id| self.doc.get(*id).and_then(|n| n.component()).map_or_else(Vec::new, |c| c.props.iter().map(|p| p.id).collect());
        let named: Vec<Id> = ids.iter().copied().chain(ids.iter().flat_map(props)).collect();
        let fresh: FxHashMap<Id, Id> = named.into_iter().map(|old| (old, self.doc.new_id())).collect();
        for old in &ids {
            let source = self.doc.need(*old)?.clone();
            let mut node = Node::clone(&source);
            node.id = fresh[old];
            if *old == id {
                node.parent = parent;
                node.order = self.doc.order_at(parent, index, None);
            } else {
                node.parent = fresh[&source.parent];
            }
            renew(&mut node, &fresh, *old);
            crate::board::relink(&mut node, |id| Some(fresh.get(&id).copied().unwrap_or(id)))?;
            super::renumber(std::iter::once(&mut node), &fresh);
            self.insert_copy(node)?;
        }
        self.copies.add(ids.iter().map(|old| (*old, fresh[old])));
        Ok(fresh[&id])
    }

    /// Make real layers out of one shown inside an instance.
    pub(super) fn materialize(&mut self, id: Id, parent: Id, index: usize) -> Result<Id> {
        let mut made = FxHashMap::default();
        let top = self.materialize_into(id, parent, index, &mut made)?;
        for copy in made.values() {
            let mut node = Node::clone(self.doc.need(*copy)?);
            crate::board::relink(&mut node, |id| Some(made.get(&id).copied().unwrap_or(id)))?;
            self.write(*copy, true, |doc| doc.update(*copy, |n| *n = node))?;
        }
        self.copies.add(made.into_iter());
        Ok(top)
    }

    fn materialize_into(&mut self, id: Id, parent: Id, index: usize, copies: &mut FxHashMap<Id, Id>) -> Result<Id> {
        let source = self.scene.provenance(id).and_then(|from| from.path.last().copied()).unwrap_or(id);
        let shown = self.node(id)?;
        let children = if shown.kind == Kind::Instance { Vec::new() } else { self.children(id) };
        let nested = shown.kind == Kind::Instance && id.is_virtual();
        let mut node = Node::clone(&shown);
        if nested {
            self.collect_overrides(id, &mut node)?;
        }
        node.id = self.doc.new_id();
        node.parent = parent;
        node.order = self.doc.order_at(parent, index, None);
        node.raw = None;
        let extra = node.extra_mut();
        (extra.override_key, extra.prop_refs) = (None, Arc::from([]));
        let made = self.insert(node)?;
        copies.insert(source, made);
        for (index, child) in children.into_iter().enumerate() {
            self.materialize_into(child, made, index, copies)?;
        }
        Ok(made)
    }

    pub fn reorder(&mut self, ids: &[Id], shift: Shift) -> Result<()> {
        let mut by_parent: Vec<(Id, Vec<Id>)> = Vec::new();
        for id in self.tops(ids)? {
            self.real(id)?;
            let parent = self.doc.need(id)?.parent;
            match by_parent.iter_mut().find(|(p, _)| *p == parent) {
                Some((_, list)) => list.push(id),
                None => by_parent.push((parent, vec![id])),
            }
        }
        for (parent, list) in by_parent {
            let now = self.doc.children(parent).to_vec();
            let mut next: Vec<Id> = now.iter().copied().filter(|id| !list.contains(id)).collect();
            let first = now.iter().take_while(|id| !list.contains(id)).count();
            let last = now.iter().rposition(|id| list.contains(id)).unwrap_or(0);
            let below = now[..=last].iter().filter(|id| !list.contains(id)).count();
            let at = match shift {
                Shift::Front => next.len(),
                Shift::Back => 0,
                Shift::Forward => (below + 1).min(next.len()),
                Shift::Backward => first.saturating_sub(1),
            };
            next.splice(at..at, list.iter().copied());
            if next == now {
                continue;
            }
            for (index, id) in next.iter().enumerate().filter(|(_, id)| list.contains(id)) {
                let below = index.checked_sub(1).map(|i| next[i]);
                let others = self.doc.children(parent).iter().filter(|c| *c != id);
                let at = below.and_then(|b| others.clone().position(|c| *c == b)).map_or(0, |at| at + 1);
                self.place(*id, parent, at)?;
            }
        }
        Ok(())
    }

    /// Move layers on the page. `by` is in page units.
    pub fn nudge(&mut self, ids: &[Id], by: [f64; 2]) -> Result<()> {
        for id in self.tops(ids)? {
            self.real(id)?;
            let parent = self.doc.need(id)?.parent;
            let place = self.world(parent);
            // Only the direction matters, not where the parent stands.
            let [a, b, c, d, _, _] = place.inverse().as_coeffs();
            let (dx, dy) = (a * by[0] + c * by[1], b * by[0] + d * by[1]);
            self.update(id, |n| n.transform = n.transform.moved_to(n.transform.x() + dx, n.transform.y() + dy))?;
        }
        Ok(())
    }

    /// Transform layers in page coordinates, for rotating and flipping a selection.
    pub fn turn(&mut self, ids: &[Id], by: Affine) -> Result<()> {
        for id in self.tops(ids)? {
            self.real(id)?;
            let parent = self.doc.need(id)?.parent;
            let place = self.world(parent);
            let local = place.inverse() * by * place;
            self.update(id, |n| n.transform = Matrix::from_affine(local * n.transform.affine()))?;
        }
        Ok(())
    }

    /// Grow or shrink layers with everything in them, borders and type included.
    pub fn scale(&mut self, id: Id, by: f32) -> Result<()> {
        if !(by.is_finite() && by > 0.0) {
            return Err("the scale has to be more than zero".into());
        }
        self.real(id)?;
        for inner in self.doc.subtree(id) {
            self.update(inner, |n| {
                let place = n.transform;
                crate::scene::scale(n, by);
                if inner == id {
                    n.transform = place;
                }
                if let Some(instance) = n.extra_mut().instance.as_mut() {
                    let instance = Arc::make_mut(instance);
                    instance.scale *= by;
                    instance.derived = Arc::from([]);
                }
            })?;
        }
        Ok(())
    }

    /// Give `count` new children keys in one go, which stays fast for long lists.
    pub fn orders(&self, parent: Id, count: usize) -> Vec<Text> {
        let last = self.doc.children(parent).last().and_then(|id| self.doc.get(*id)).map(|n| n.order.clone());
        order::spread(last.as_deref(), None, count).into_iter().map(Text::from).collect()
    }
}

/// Give a copy an identity of its own and point its links at the other copies.
fn renew(node: &mut Node, fresh: &FxHashMap<Id, Id>, old: Id) {
    node.raw = None;
    let extra = &node.extra;
    if extra.component.is_none() && extra.reactions.is_empty() && extra.override_key.is_none() && node.instance().is_none() {
        return;
    }
    let to = |id: Id| fresh.get(&id).copied().unwrap_or(id);
    let extra = node.extra_mut();
    extra.override_key = None;
    if let Some(component) = extra.component.as_mut() {
        // The copy is another component and has not been published.
        Arc::make_mut(component).key = "".into();
    }
    if let Some(instance) = extra.instance.as_mut() {
        let own = |path: &Arc<[Id]>| -> Arc<[Id]> { path.iter().map(|id| if *id == old { to(old) } else { *id }).collect() };
        let instance = Arc::make_mut(instance);
        instance.main = to(instance.main);
        instance.overrides = instance.overrides.iter().map(|o| Override { path: own(&o.path), fields: o.fields.clone() }).collect();
    }
    let link = |r: &Reaction| Reaction { target: r.target.map(to), ..r.clone() };
    extra.reactions = extra.reactions.iter().map(link).collect();
}
