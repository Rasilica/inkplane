//! Editing a document so that everything depending on a change follows: auto layout, groups,
//! instances of an edited component and values cached for shared styles.

mod arrange;
mod graft;
mod inherit;
mod parts;
mod props;
mod settle;
mod structure;
mod vector;

use crate::{
    doc::{Change, Document, Result, Step, reversed},
    fig::{Opened, Origin},
    id::Id,
    library::Libraries,
    node::*,
    recolor::Recolor,
    scene::{Scene, text_limits},
    sync::{Edit, between, edits_for, merge_checked},
    text::Fonts,
};
use kurbo::Affine;
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

pub use arrange::{Edge, about};
pub use graft::Branch;
pub use parts::{called, copies_as_instance, definitions, instance_of, owner_of, set_of, slot_in, variant_values, variant_with};
pub use props::{property_of, renumber};
pub use structure::Shift;
pub use vector::shaped;

pub struct Editor {
    pub doc: Document,
    pub scene: Scene,
    pub origin: Arc<Origin>,
    /// Other documents that are open to take components, styles and variables from.
    pub libraries: Libraries,
}

/// One change of a transaction, in the order they were made.
pub(crate) struct Entry {
    pub change: Change,
    /// Made by a layout, which has already taken care of what is inside.
    pub laid: bool,
}

/// An open transaction.
pub struct Tx<'a> {
    pub doc: &'a mut Document,
    pub scene: &'a mut Scene,
    pub origin: &'a Origin,
    pub libraries: &'a Libraries,
    log: Vec<Entry>,
    pub(crate) copies: Copies,
}

/// Layers copied in this transaction, for links among them.
#[derive(Default)]
pub(crate) struct Copies {
    /// The last copy of each.
    pub of: FxHashMap<Id, Id>,
    pub made: FxHashSet<Id>,
}

impl Copies {
    pub fn add(&mut self, pairs: impl Iterator<Item = (Id, Id)>) {
        for (old, new) in pairs {
            self.of.insert(old, new);
            self.made.insert(new);
        }
    }
}

impl Editor {
    pub fn new(opened: Opened, mut fonts: Fonts) -> Self {
        crate::fig::letters::keep(&opened.document, &opened.origin, &mut fonts);
        let scene = Scene::new(&opened.document, fonts);
        let is_board = opened.origin.is_board;
        let mut ed = Self { doc: opened.document, scene, origin: Arc::new(opened.origin), libraries: Libraries::default() };
        if is_board {
            // What cannot be turned into layers stays in the document without being shown.
            _ = ed.quietly("Open", crate::board::native::convert);
        }
        ed
    }

    /// Edit without a step in the history.
    fn quietly<T>(&mut self, label: &str, edit: impl FnOnce(&mut Tx) -> Result<T>) -> Result<T> {
        self.doc.be_quiet(true);
        let result = self.edit(label, edit);
        self.doc.be_quiet(false);
        result
    }

    pub fn blank(fonts: Fonts) -> Self {
        let document = Document::new();
        Self::new(Opened { document, origin: Origin::blank(), repaired: Vec::new() }, fonts)
    }

    /// Run `edit` as one step that can be undone. On an error nothing changes.
    pub fn edit<T>(&mut self, label: &str, edit: impl FnOnce(&mut Tx) -> Result<T>) -> Result<T> {
        let Self { doc, scene, origin, libraries } = self;
        let mut undone = Vec::new();
        let result = doc.transact(label, |doc| {
            let mut tx = Tx { doc, scene, origin, libraries, log: Vec::new(), copies: Copies::default() };
            let result = edit(&mut tx).and_then(|value| tx.settle().map(|()| value));
            if result.is_err() {
                undone = reversed(&tx.doc.pending());
            }
            result
        });
        if result.is_err() {
            self.scene.update(&self.doc, &undone);
        }
        result
    }

    pub fn undo(&mut self) -> Option<Step> {
        if self.doc.is_shared() {
            return self.turn(false);
        }
        let step = self.doc.undo()?;
        self.scene.update(&self.doc, &reversed(&step.changes));
        Some(step)
    }

    pub fn redo(&mut self) -> Option<Step> {
        if self.doc.is_shared() {
            return self.turn(true);
        }
        let step = self.doc.redo()?;
        self.scene.update(&self.doc, &step.changes);
        Some(step)
    }

    /// Take back or repeat a step in a document others change too. Values that somebody else set
    /// since then stay, and so do the layers the step made that others worked on.
    fn turn(&mut self, redo: bool) -> Option<Step> {
        let step = self.doc.turn(redo)?;
        let changes = if redo { step.changes } else { reversed(&step.changes) };
        let mut blobs = std::mem::take(&mut self.doc.blobs);
        let mut edits = edits_for(changes.iter().map(|c| (c.before.as_ref(), c.after.as_ref())), &self.origin, &mut blobs);
        // The edits come in the order of the changes, except for removals, which are last.
        let mut expected = changes.iter();
        edits.retain_mut(|edit| {
            let Edit::Set(id, patch) = edit else { return true };
            let Some(change) = expected.find(|c| c.id == *id) else { return false };
            let Some(current) = self.doc.get(*id) else { return false };
            if let Some(Edit::Set(_, newer)) = between(change.before.as_ref(), Some(current), &self.origin, &mut blobs) {
                patch.take(&newer);
                patch.inner.retain(|(_, fields)| !fields.is_empty());
            }
            !patch.fields.is_empty() || !patch.inner.is_empty()
        });
        let removed: FxHashMap<_, _> = changes.iter().filter(|c| c.after.is_none()).map(|c| (c.id, c.before.as_ref())).collect();
        let done = merge_checked(&mut self.doc, &mut blobs, &self.origin, &edits, |node, blobs| {
            removed.get(&node.id).is_some_and(|old| match between(*old, Some(node), &self.origin, blobs) {
                Some(Edit::Set(_, patch)) => patch.only_arranges(),
                other => other.is_none(),
            })
        });
        self.doc.blobs = blobs;
        self.scene.update(&self.doc, &done);
        // The layers around may be others by now, so the places the step knew do not fit them.
        let place = |n: &Arc<Node>| (n.size, n.transform, n.parent, n.order.clone(), n.visible);
        let moved = done.iter().filter(|c| c.before.as_ref().map(place) != c.after.as_ref().map(place));
        let parents: Vec<Id> = moved.flat_map(|c| [&c.before, &c.after]).flatten().map(|n| n.parent).collect();
        // On an error they stay where the step put them.
        _ = self.lay_out_again(&parents);
        let changes = if redo { done } else { reversed(&done) };
        let step = Step { label: step.label, changes, version: self.doc.version() };
        self.doc.turned(step.clone(), redo);
        Some(step)
    }

    /// Continue with another document, keeping the fonts and libraries.
    pub fn replace(&mut self, opened: Opened) {
        let fonts = self.scene.texts.fonts.fork();
        let libraries = std::mem::take(&mut self.libraries);
        let mut next = Self { libraries, ..Self::new(opened, fonts) };
        next.doc.follow(&self.doc);
        *self = next;
    }

    /// Arrange what is in these layers anew. This is no step of the history.
    pub fn lay_out_again(&mut self, ids: &[Id]) -> Result<()> {
        self.quietly("Layout", |tx| tx.lay_out(ids))
    }

    /// A copy to try changes on. It shares every layer until one is edited.
    pub fn fork(&mut self) -> Self {
        let doc = self.doc.fork();
        let scene = Scene::new(&doc, self.scene.texts.fonts.fork());
        Self { doc, scene, origin: self.origin.clone(), libraries: self.libraries.clone() }
    }

    pub fn node_kind(&mut self, id: Id) -> Option<Kind> {
        self.scene.node(&self.doc, id).map(|n| n.kind)
    }

    /// Whether a layer keeps its proportions when it is resized.
    pub fn locks_ratio(&mut self, id: Id) -> bool {
        self.scene.node(&self.doc, id).is_some_and(|n| n.item.aspect.is_some())
    }

    /// Take the changes made on a fork as one step. Fails when a layer changed here since.
    pub fn adopt(&mut self, label: &str, mut fork: Self) -> Result<Vec<Change>> {
        self.adopt_from(label, &mut fork)
    }

    pub(crate) fn check_draft(&self, fork: &mut Self) -> Result<()> {
        fork.doc.squash(0);
        let Some(step) = fork.doc.last_step() else { return Ok(()) };
        let changed = |c: &&Change| self.doc.get(c.id) != c.before.as_ref();
        if let Some(conflict) = step.changes.iter().find(changed) {
            let name = conflict.before.as_ref().or(conflict.after.as_ref()).map_or("", |n| &*n.name);
            return Err(format!("layer {} ({name}) was changed meanwhile; read it again and repeat the change", conflict.id));
        }
        // A parent link lives on the child, so deleting a parent and adding a child touch different nodes.
        let touched: FxHashSet<_> = step.changes.iter().map(|c| c.id).collect();
        let mut removed_page = false;
        for change in &step.changes {
            if change.after.is_none() {
                if self.doc.children(change.id).iter().any(|id| !touched.contains(id)) {
                    return Err(format!("the children of {} changed meanwhile; read them again", change.id));
                }
                removed_page |= change.before.as_ref().is_some_and(|n| n.kind == Kind::Page);
                continue;
            }
            for parent in fork.doc.ancestors(change.id).take_while(|p| !touched.contains(&p.id)) {
                if self.doc.get(parent.id).is_none_or(|n| n.parent != parent.parent || n.kind != parent.kind) {
                    return Err(format!("parent {} changed meanwhile; read it again", parent.id));
                }
            }
        }
        if removed_page && !fork.doc.pages().any(|p| {
            !p.extra.page.as_ref().is_some_and(|info| info.internal) && (touched.contains(&p.id) || self.doc.get(p.id).is_some())
        }) {
            return Err("a document needs at least one page".into());
        }
        Ok(())
    }

    pub(crate) fn adopt_from(&mut self, label: &str, fork: &mut Self) -> Result<Vec<Change>> {
        self.doc.check_open()?;
        self.check_draft(fork)?;
        let Some(step) = fork.doc.last_step().cloned() else { return Ok(Vec::new()) };
        let changes = self.doc.adopt(label, step.changes, &fork.doc.blobs);
        self.scene.update(&self.doc, &changes);
        Ok(changes)
    }

    /// Take over changes made elsewhere.
    pub fn accept(&mut self, changes: &[Change]) {
        if changes.is_empty() {
            return;
        }
        self.doc.accept(changes);
        self.scene.update(&self.doc, changes);
    }
}

impl Tx<'_> {
    /// A layer as it looks, inside instances too.
    pub fn node(&mut self, id: Id) -> Result<Arc<Node>> {
        self.scene.node(self.doc, id).ok_or_else(|| format!("layer {id} does not exist"))
    }

    pub fn children(&mut self, id: Id) -> Vec<Id> {
        self.scene.children(self.doc, id)
    }

    pub(crate) fn write<T>(&mut self, id: Id, laid: bool, edit: impl FnOnce(&mut Document) -> Result<T>) -> Result<T> {
        let before = self.doc.get(id).cloned();
        let out = edit(self.doc)?;
        self.record(id, before, laid);
        Ok(out)
    }

    fn record(&mut self, id: Id, before: Option<Arc<Node>>, laid: bool) {
        let after = self.doc.get(id).cloned();
        if before == after {
            return;
        }
        let change = Change { id, before, after };
        self.scene.update(self.doc, std::slice::from_ref(&change));
        self.log.push(Entry { change, laid });
    }

    /// Put `node` in place of the layer with its id, wherever it says it belongs. What is below
    /// it keeps its arrangement.
    pub fn replace(&mut self, node: Node) -> Result<()> {
        self.write(node.id, true, |doc| doc.replace(node))
    }

    /// Add a layer under `node.parent`, on top unless it has an order key.
    pub fn insert(&mut self, node: Node) -> Result<Id> {
        self.add(node, false)
    }

    /// Add a layer of a copied tree, whose layers already lie where they belong in it.
    pub fn insert_copy(&mut self, node: Node) -> Result<Id> {
        self.add(node, true)
    }

    fn add(&mut self, node: Node, laid: bool) -> Result<Id> {
        self.real(node.parent)?;
        let id = self.doc.insert(node)?;
        self.record(id, None, laid);
        Ok(id)
    }

    pub fn remove(&mut self, id: Id) -> Result<()> {
        if id.is_virtual() {
            // The format can only hide a layer of an instance.
            return self.update(id, |n| n.visible = false);
        }
        let gone: Vec<_> = self.doc.subtree(id).into_iter().filter_map(|id| self.doc.get(id).cloned()).collect();
        self.doc.remove(id)?;
        for node in gone.into_iter().rev() {
            self.record(node.id, Some(node), false);
        }
        Ok(())
    }

    /// Move a layer to `index` among the children of `parent`, keeping its local transform.
    pub fn place(&mut self, id: Id, parent: Id, index: usize) -> Result<()> {
        self.real(id)?;
        self.real(parent)?;
        self.write(id, false, |doc| doc.place(id, parent, index))
    }

    /// Move a layer into `parent` without moving it on the page.
    pub fn reparent(&mut self, id: Id, parent: Id, index: usize) -> Result<()> {
        self.real(id)?;
        let world = self.scene.world(self.doc, id);
        self.place(id, parent, index)?;
        let place = self.scene.world(self.doc, parent);
        self.update(id, |n| n.transform = Matrix::from_affine(place.inverse() * world))
    }

    /// Change a layer. Inside an instance the change is stored as an override.
    pub fn update(&mut self, id: Id, edit: impl FnOnce(&mut Node)) -> Result<()> {
        if id.is_virtual() {
            return self.override_layer(id, edit);
        }
        let before = self.doc.need(id)?.clone();
        let mut after = Node::clone(&before);
        edit(&mut after);
        release_styles(&before, &mut after);
        if before.kind == Kind::Instance {
            let root = before.instance().map_or(Id::NONE, |i| self.spelled(&[i.main])[0]);
            inherit::remember_root(&before, &mut after, root);
        }
        let is_linked = before.extra.bindings != after.extra.bindings || before.extra.styles != after.extra.styles;
        self.write(id, false, |doc| doc.update(id, |n| *n = after))?;
        if is_linked { self.store_shown(id) } else { Ok(()) }
    }

    /// Choose the color space of the document. Colors keep their look or their numbers. Gives the
    /// number of layers, styles and variables that changed.
    pub fn set_profile(&mut self, profile: Profile, keeps_look: bool) -> Result<usize> {
        let turn = Recolor::new(self.doc.profile(), profile).filter(|_| keeps_look);
        let mut changed = 0;
        if let Some(turn) = turn {
            let ids: Vec<Id> = self.doc.nodes().map(|n| n.id).collect();
            for id in ids {
                let before = self.doc.need(id)?.clone();
                let after = turn.node(&before);
                if after != *before {
                    changed += 1;
                    self.write(id, true, |doc| doc.update(id, |n| *n = after))?;
                }
            }
        }
        self.write(Id::ROOT, true, |doc| doc.update(Id::ROOT, |n| n.extra_mut().profile = profile))?;
        Ok(changed)
    }

    /// Set the size a user or program asked for. An axis that hugged its content or filled its parent becomes fixed.
    pub fn resize(&mut self, id: Id, size: [f32; 2]) -> Result<()> {
        if !size.iter().all(|v| v.is_finite()) {
            return Err("a size has to be a finite number".into());
        }
        let now = self.node(id)?.size;
        let changed = [(size[0] - now[0]).abs() > 1e-4, (size[1] - now[1]).abs() > 1e-4];
        let above = self.scene.parent(self.doc, id).and_then(|p| self.scene.node(self.doc, p));
        let along = above.and_then(|p| p.stack.as_ref().map(|s| usize::from(s.axis == Axis::Vertical)));
        self.update(id, |n| {
            let least = if n.kind == Kind::Line { 0.0 } else { crate::layout::MIN_SIZE };
            crate::scene::resize(n, size.map(|v| v.max(least)));
            fix(n, changed);
            let Some(along) = along.filter(|_| !n.item.absolute) else { return };
            if changed[along] && n.item.grow > 0.0 {
                n.item_mut().grow = 0.0;
            }
            if changed[1 - along] && n.item.align == SelfAlign::Stretch {
                n.item_mut().align = SelfAlign::Auto;
            }
        })
    }

    /// Fail for layers whose place in the tree belongs to a component.
    pub fn real(&self, id: Id) -> Result<()> {
        if id.is_virtual() {
            return Err("layers inside an instance cannot be moved; edit the main component or detach the instance".into());
        }
        self.doc.need(id).map(|_| ())
    }

    fn override_layer(&mut self, id: Id, edit: impl FnOnce(&mut Node)) -> Result<()> {
        let before = self.node(id)?;
        let from = self.scene.provenance(id).ok_or("the layer is no longer part of its instance")?;
        let mut after = Node::clone(&before);
        edit(&mut after);
        release_styles(&before, &mut after);
        (after.transform, after.parent, after.id) = (before.transform, before.parent, before.id);
        let holder = self.doc.need(from.instance)?.clone();
        let path = self.spelled(&from.path);
        let fields = crate::fields::diff(&before, &after, None, &mut self.doc.blobs);
        if fields.is_empty() {
            return Ok(());
        }
        let mut holder = Node::clone(&holder);
        inherit::add_override(&mut holder, &path, fields)?;
        self.write(from.instance, false, |doc| doc.update(from.instance, |n| *n = holder))
    }

    /// A path of layers as overrides write it.
    fn spelled(&self, path: &[Id]) -> Arc<[Id]> {
        path.iter().map(|id| self.doc.get(*id).map_or(*id, |n| n.step())).collect()
    }

    /// From layer to page coordinates.
    pub fn world(&mut self, id: Id) -> Affine {
        self.scene.world(self.doc, id)
    }
}

/// Stop hugging or filling on the axes in `changed`.
fn fix(node: &mut Node, changed: [bool; 2]) {
    if let Some(stack) = &node.stack {
        let primary = usize::from(stack.axis == Axis::Vertical);
        if (changed[primary] && stack.hug_primary) || (changed[1 - primary] && stack.hug_counter) {
            let stack = Arc::make_mut(node.stack.as_mut().expect("checked above"));
            stack.hug_primary &= !changed[primary];
            stack.hug_counter &= !changed[1 - primary];
        }
    }
    let resize = node.text().map(|t| t.resize);
    let now = match (resize, changed) {
        (Some(TextResize::WidthAndHeight), [true, false]) => TextResize::Height,
        (Some(TextResize::WidthAndHeight | TextResize::Height), [_, true]) => TextResize::None,
        _ => return,
    };
    if let Some(text) = node.text_mut() {
        text.resize = now;
    }
}

/// A property set by hand no longer follows its shared style or variable.
fn release_styles(before: &Node, after: &mut Node) {
    let freed = |key: &str| match key {
        "CORNER_RADIUS" => before.corners != after.corners,
        _ => crate::scene::differs(before, after, key),
    };
    if before.extra.bindings == after.extra.bindings && before.extra.bindings.iter().any(|(k, _)| freed(k)) {
        let kept = before.extra.bindings.iter().filter(|(k, _)| !freed(k)).cloned().collect();
        after.extra_mut().bindings = kept;
    }
    let Some(styles) = after.extra.styles.clone().filter(|_| before.extra.styles == after.extra.styles) else { return };
    let mut now = StyleRefs::clone(&styles);
    if before.fills != after.fills {
        now.fill = None;
    }
    if before.strokes != after.strokes {
        now.stroke = None;
    }
    if before.effects != after.effects {
        now.effect = None;
    }
    if before.extra.grids != after.extra.grids {
        now.grid = None;
    }
    if before.text().map(|t| &t.style) != after.text().map(|t| &t.style) {
        now.text = None;
    }
    if now != *styles {
        after.extra_mut().styles = Some(Arc::new(now));
    }
}

/// Changes of a round merged per layer, and which of them a layout still has to follow.
pub(crate) type Round = FxHashMap<Id, Entry>;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ops;
#[cfg(test)]
mod tests_props;
