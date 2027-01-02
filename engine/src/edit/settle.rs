//! Following a change through everything it affects, until nothing changes any more.

use super::{Entry, Round, Tx, inherit, text_limits};
use crate::{
    doc::{Change, Document, Result},
    id::Id,
    layout::{Host, Item, Tree},
    node::*,
    scene::{Scene, is_shared, only_moved, resize},
    text::Texts,
};
use kurbo::{Affine, Rect, Shape as _};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

/// Components nest, so a change may have to travel through several levels of instances.
const MAX_ROUNDS: usize = 40;

/// Why a layer has to be laid out again.
#[derive(Debug, Clone, Copy, Default)]
struct Dirt {
    /// Size its children were placed for, when the edit changed it.
    was: Option<[f32; 2]>,
    measure: bool,
    placed: bool,
    /// Already laid out in this round, or its content does not need it because it only moved.
    done: bool,
}

type Dirty = FxHashMap<Id, Dirt>;

fn arrange_again(dirty: &mut Dirty, id: Id) {
    dirty.entry(id).or_default().done = false;
}

impl Tx<'_> {
    pub(crate) fn settle(&mut self) -> Result<()> {
        for _ in 0..MAX_ROUNDS {
            let round = merge(std::mem::take(&mut self.log));
            if round.is_empty() {
                return Ok(());
            }
            self.drop_empty_groups(&round)?;
            self.refuse_cycles(&round)?;
            self.share_props(&round)?;
            if round.values().any(|e| reaches_far(&e.change)) {
                self.sync_bound()?;
            }
            self.forget_cached(&round)?;
            let mut dirty: Dirty = round.values().filter(|e| !e.laid).filter_map(|e| dirt(&e.change)).collect();
            self.touch_parents(&round, &mut dirty);
            self.instances(&round, &mut dirty)?;
            self.outlines(&round, &mut dirty)?;
            self.relayout(&mut dirty)?;
            self.keep_shapes(&round)?;
            self.keep_topics(&round)?;
            self.follow_lines(&round)?;
        }
        Err("the layout does not settle; a component may contain itself".into())
    }

    /// Arrange containers whose content was changed elsewhere.
    pub(super) fn lay_out(&mut self, ids: &[Id]) -> Result<()> {
        let is_container = |id: &&Id| self.doc.get(**id).is_some_and(|n| n.stack.is_some() || n.fits_children());
        let mut dirty: Dirty = ids.iter().filter(is_container).map(|id| (*id, Dirt::default())).collect();
        self.relayout(&mut dirty)
    }

    /// A group exists only as long as it holds something.
    fn drop_empty_groups(&mut self, round: &Round) -> Result<()> {
        let mut check: Vec<Id> = round.values().filter_map(|e| e.change.before.as_ref().map(|n| n.parent)).collect();
        while let Some(id) = check.pop() {
            let Some(node) = self.doc.get(id).filter(|n| n.fits_children()) else { continue };
            if self.doc.children(id).is_empty() {
                check.push(node.parent);
                self.remove(id)?;
            }
        }
        Ok(())
    }

    /// A component that shows itself would have no end.
    fn refuse_cycles(&self, round: &Round) -> Result<()> {
        for Entry { change, .. } in round.values() {
            let Some(node) = &change.after else { continue };
            let known = change.before.as_ref().is_some_and(|b| b.parent == node.parent && b.instance() == node.instance());
            if known || self.doc.get(node.id).is_none() {
                continue;
            }
            if let Some(main) = self.doc.shown_in_itself(node.id) {
                return Err(format!("the component “{}” cannot contain itself", main.name));
            }
        }
        Ok(())
    }

    /// Store what styles and variables are worth now, as the format caches it in every layer.
    fn sync_bound(&mut self) -> Result<()> {
        let ids: Vec<Id> = self.doc.nodes().map(|n| n.id).collect();
        ids.into_iter().try_for_each(|id| self.store_shown(id))
    }

    pub(super) fn store_shown(&mut self, id: Id) -> Result<()> {
        let Some(shown) = self.scene.node(self.doc, id) else { return Ok(()) };
        if self.doc.get(id).is_some_and(|n| !Arc::ptr_eq(n, &shown)) {
            self.write(id, false, |doc| doc.update(id, |n| *n = Node::clone(&shown)))?;
        }
        Ok(())
    }

    /// Sizes cached inside an instance are wrong once the instance itself changed.
    fn forget_cached(&mut self, round: &Round) -> Result<()> {
        for Entry { change, .. } in round.values() {
            let (Some(a), Some(b)) = (&change.before, &change.after) else { continue };
            let (Some(old), Some(new)) = (a.instance(), b.instance()) else { continue };
            let same = a.size == b.size && a.stack == b.stack && old == new;
            if !same && !new.derived.is_empty() {
                let clear = |n: &mut Node| {
                    if let Some(instance) = n.extra_mut().instance.as_mut() {
                        Arc::make_mut(instance).derived = Arc::from([]);
                    }
                };
                self.write(change.id, true, |doc| doc.update(change.id, clear))?;
            }
        }
        Ok(())
    }

    /// Containers whose content came, went or changed size.
    fn touch_parents(&self, round: &Round, dirty: &mut Dirty) {
        for Entry { change, laid } in round.values() {
            let sides = [&change.before, &change.after].map(|n| n.as_deref());
            let moved = match sides {
                [Some(a), Some(b)] => a.parent != b.parent || a.order != b.order || (!laid && affects_parent(a, b)),
                // Copied together with its parent.
                [None, Some(b)] if *laid && round.get(&b.parent).is_some_and(|e| e.laid) => false,
                _ => true,
            };
            for node in sides.into_iter().flatten().filter(|_| moved) {
                if self.doc.get(node.parent).is_some_and(|p| p.stack.is_some() || p.fits_children()) {
                    arrange_again(dirty, node.parent);
                }
            }
        }
    }

    /// Bring instances up to date with components changed in this round.
    fn instances(&mut self, round: &Round, dirty: &mut Dirty) -> Result<()> {
        let is_main = |id: &Id| self.doc.get(*id).is_some_and(|n| n.kind == Kind::Component);
        // Components to copy from, and components that are arranged anew.
        let (mut changed, mut touched) = (Vec::new(), FxHashSet::default());
        for change in round.values().map(|e| &e.change) {
            let sides = [&change.before, &change.after].map(|n| n.as_deref());
            // Instances do not show where their component is.
            let moved = matches!(sides, [Some(a), Some(b)] if only_moved(a, b));
            if !moved && is_main(&change.id) {
                changed.push(change);
            }
            let painted = matches!(sides, [Some(a), Some(b)] if a.parent == b.parent && a.order == b.order && a.extra == b.extra && dirt(change).is_none());
            for node in sides.into_iter().flatten().filter(|_| !painted) {
                let own = (!moved).then_some(node.id).into_iter().chain([node.parent]);
                let above = self.doc.ancestors(node.parent).map(|n| n.id);
                touched.extend(own.chain(above).filter(is_main));
            }
        }
        if changed.is_empty() && touched.is_empty() {
            return Ok(());
        }
        let mut users: FxHashMap<Id, Vec<Id>> = FxHashMap::default();
        for node in self.doc.nodes() {
            if let Some(instance) = node.instance() {
                users.entry(instance.main).or_default().push(node.id);
            }
        }
        for change in changed {
            let (Some(old), Some(new)) = (&change.before, &change.after) else { continue };
            for id in users.get(&change.id).into_iter().flatten() {
                self.write(*id, false, |doc| doc.update(*id, |n| inherit::follow(n, old, new)))?;
            }
        }
        // An instance that fits its content may need another size, also through nested ones.
        let mut queue: Vec<Id> = touched.iter().copied().collect();
        while let Some(main) = queue.pop() {
            for id in users.get(&main).into_iter().flatten() {
                let Some(node) = self.doc.get(*id) else { continue };
                if node.stack.as_ref().is_some_and(|s| s.hug_primary || s.hug_counter) {
                    arrange_again(dirty, *id);
                }
                let around = self.doc.ancestors(*id).filter(|n| n.kind == Kind::Component).map(|n| n.id);
                queue.extend(around.filter(|id| touched.insert(*id)));
            }
        }
        Ok(())
    }

    /// Results of boolean operations around changed layers.
    fn outlines(&mut self, round: &Round, dirty: &mut Dirty) -> Result<()> {
        let mut found: Vec<(usize, Id)> = Vec::new();
        for change in round.values().map(|e| &e.change) {
            for node in [&change.before, &change.after].into_iter().flatten() {
                let around = std::iter::once(node.id).chain([node.parent]).chain(self.doc.ancestors(node.parent).map(|n| n.id));
                for id in around {
                    if self.doc.get(id).is_some_and(|n| n.kind == Kind::Boolean) && found.iter().all(|f| f.1 != id) {
                        found.push((self.doc.ancestors(id).count(), id));
                    }
                }
            }
        }
        found.sort_unstable_by(|a, b| b.cmp(a));
        for (_, id) in found {
            // Its own new size is meant to scale the parts first.
            let resized = round.get(&id).is_some_and(|e| matches!((&e.change.before, &e.change.after), (Some(a), Some(b)) if a.size != b.size));
            if !resized && self.fit_boolean(id)? {
                arrange_again(dirty, id);
                if let Some(parent) = self.doc.get(id).map(|n| n.parent) {
                    arrange_again(dirty, parent);
                }
            }
        }
        Ok(())
    }

    /// Give a boolean group the box of its result. Returns whether it changed.
    fn fit_boolean(&mut self, id: Id) -> Result<bool> {
        let node = self.doc.need(id)?.clone();
        if node.extra.fill_outline.is_some() || node.extra.stroke_outline.is_some() {
            let clear = |n: &mut Node| {
                let extra = n.extra_mut();
                (extra.fill_outline, extra.stroke_outline) = (None, None);
            };
            self.write(id, true, |doc| doc.update(id, clear))?;
        }
        let areas = self.scene.areas(self.doc, id);
        let all = areas.iter().filter(|a| !a.path.is_empty()).map(|a| a.path.bounding_box()).reduce(|a, b| a.union(b));
        let Some(all) = all.filter(|b| b.is_finite()) else { return Ok(false) };
        if near(all, node.rect()) {
            return Ok(false);
        }
        let shift = Affine::translate((-all.x0, -all.y0));
        for child in self.doc.children(id).to_vec() {
            self.write(child, true, |doc| doc.update(child, |n| n.transform = Matrix::from_affine(shift * n.transform.affine())))?;
        }
        let place = Matrix::from_affine(node.transform.affine() * Affine::translate((all.x0, all.y0)));
        let size = [all.width() as f32, all.height() as f32];
        self.write(id, true, |doc| doc.update(id, |n| (n.transform, n.size) = (place, size)))?;
        Ok(true)
    }

    fn relayout(&mut self, dirty: &mut Dirty) -> Result<()> {
        // Layers above a changed one lead the layout to it.
        let mut path: FxHashSet<Id> = FxHashSet::default();
        let mut roots: Vec<(usize, Id)> = Vec::new();
        let mut known: FxHashSet<Id> = FxHashSet::default();
        for id in dirty.iter().filter(|(id, d)| !d.done && self.doc.get(**id).is_some()).map(|(id, _)| *id) {
            let root = self.layout_root(id, &mut path);
            if known.insert(root) {
                roots.push((self.doc.ancestors(root).count(), root));
            }
        }
        roots.sort_unstable_by(|a, b| b.cmp(a));
        for (_, root) in roots {
            let mut host = Source { doc: self.doc, scene: self.scene, dirty, path: &path };
            let Some(item) = host.item(root) else { continue };
            let mut tree = Tree { items: Vec::new(), host: &mut host };
            let index = tree.push(item);
            tree.arrange(index, [None, None]);
            let items = tree.items;
            for item in items {
                let same = item.size == item.node.size && item.transform == item.node.transform;
                if let Some(dirt) = dirty.get_mut(&item.node.id) {
                    *dirt = Dirt { placed: dirt.placed, done: true, ..Dirt::default() };
                }
                if same || item.node.id.is_virtual() {
                    continue;
                }
                let id = item.node.id;
                self.write(id, true, |doc| {
                    doc.update(id, |n| {
                        resize(n, item.size);
                        n.transform = item.transform;
                    })
                })?;
            }
        }
        Ok(())
    }

    /// The outermost layer whose size or arrangement depends on `id`.
    fn layout_root(&self, id: Id, path: &mut FxHashSet<Id>) -> Id {
        let mut top = id;
        path.insert(id);
        while let Some(node) = self.doc.get(top)
            && let Some(parent) = self.doc.get(node.parent)
            && (parent.fits_children() || parent.stack.is_some() && !node.item.absolute)
        {
            top = parent.id;
            path.insert(top);
        }
        top
    }
}

fn near(a: Rect, b: Rect) -> bool {
    let close = |a: f64, b: f64| (a - b).abs() < 1e-3;
    close(a.x0, b.x0) && close(a.y0, b.y0) && close(a.x1, b.x1) && close(a.y1, b.y1)
}

/// The document as the layout asks for it.
struct Source<'a> {
    doc: &'a Document,
    scene: &'a mut Scene,
    dirty: &'a Dirty,
    path: &'a FxHashSet<Id>,
}

impl Source<'_> {
    fn item(&mut self, id: Id) -> Option<Item> {
        let node = self.scene.node(self.doc, id)?;
        let dirt = self.dirty.get(&id).copied();
        let folded = node.is_container() || node.kind == Kind::Instance;
        let was = dirt.and_then(|d| d.was).unwrap_or(node.size);
        let (measure, placed) = dirt.map_or((false, false), |d| (d.measure, d.placed));
        let dirty = match dirt {
            Some(dirt) => !dirt.done,
            None => self.path.contains(&id),
        };
        Some(Item { was, dirty, measure, placed, folded, ..Item::new(node) })
    }
}

impl Host for Source<'_> {
    fn texts(&mut self) -> &mut Texts {
        &mut self.scene.texts
    }

    fn children(&mut self, id: Id) -> Vec<Item> {
        let children = self.scene.children(self.doc, id);
        children.into_iter().filter_map(|child| self.item(child)).collect()
    }
}

/// One entry per layer: from its first state to its last.
fn merge(log: Vec<Entry>) -> Round {
    let mut out = Round::default();
    for entry in log {
        match out.get_mut(&entry.change.id) {
            Some(known) => {
                known.change.after = entry.change.after;
                known.laid &= entry.laid;
            }
            None => {
                out.insert(entry.change.id, entry);
            }
        }
    }
    out.retain(|_, e| e.change.before != e.change.after);
    out
}

/// Whether other layers show values this change replaced.
fn reaches_far(change: &Change) -> bool {
    let sides = [&change.before, &change.after];
    // A layer without modes of its own that comes or goes changes nothing for others.
    let modes = |n: &Option<Arc<Node>>| n.as_ref().map(|n| n.extra.modes.clone()).unwrap_or_default();
    sides.into_iter().flatten().any(|n| is_shared(n)) || modes(sides[0]) != modes(sides[1])
}

/// Changes a parent's arrangement answers to.
fn affects_parent(a: &Node, b: &Node) -> bool {
    a.size != b.size || a.transform != b.transform || a.visible != b.visible || a.item != b.item || a.text() != b.text()
}

fn dirt(change: &Change) -> Option<(Id, Dirt)> {
    let node = change.after.as_ref()?;
    let Some(old) = &change.before else {
        return Some((change.id, Dirt { was: None, measure: node.kind == Kind::Text, placed: true, done: false }));
    };
    let text = old.text() != node.text();
    let resized = old.size != node.size;
    let arranged = old.stack != node.stack
        || (node.stack.is_some() && (old.stroke != node.stroke || old.strokes != node.strokes))
        || old.instance() != node.instance()
        || old.item != node.item
        || old.visible != node.visible;
    let placed = old.transform != node.transform || resized;
    let wraps = node.text().is_some_and(|t| t.resize != TextResize::None && !text_limits(node, t).width.is_none());
    let done = !(text || resized || arranged || old.parent != node.parent);
    (!done || placed).then(|| (change.id, Dirt { was: resized.then_some(old.size), measure: text || resized && wraps, placed, done }))
}
