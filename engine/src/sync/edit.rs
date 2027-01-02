//! What differs between two states of a layer, and the rules for putting it into a document that
//! has changed in the meantime.

use crate::{
    blobs::Blobs,
    doc::{Change, Document, MAX_DEPTH, Step, reversed},
    fields,
    fig::Origin,
    id::Id,
    node::*,
    order,
};
use crate::kiwi::{Fields, Value};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

/// Passes over moves that do not fit together. Batches made by a program need two or three.
const MOST_PASSES: usize = 32;

#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    /// A new layer with its whole record.
    Create(Id, Fields),
    Set(Id, Patch),
    /// A layer with everything inside it.
    Remove(Id),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Patch {
    pub fields: Fields,
    /// Changed fields of layers inside an instance, by their path.
    pub inner: Vec<(Arc<[Id]>, Fields)>,
}

impl Patch {
    /// Split off the fields that `other` sets too.
    pub(crate) fn take(&mut self, other: &Self) -> Self {
        let split = |from: &mut Fields, like: &Fields| {
            let (both, rest) = std::mem::take(from).into_iter().partition(|(key, _)| like.contains_key(key));
            *from = rest;
            both
        };
        let fields = split(&mut self.fields, &other.fields);
        let inner = self.inner.iter_mut().filter_map(|(path, set)| {
            let (_, like) = other.inner.iter().find(|(p, _)| p == path)?;
            Some((path.clone(), split(set, like)))
        });
        Self { fields, inner: inner.filter(|(_, set)| !set.is_empty()).collect() }
    }

    /// Whether it says only where a layer is and how large, as an edit around the layer can cause.
    pub(crate) fn only_arranges(&self) -> bool {
        self.inner.is_empty() && self.fields.keys().all(|key| matches!(key, "transform" | "size" | "derivedSymbolData"))
    }
}

impl Edit {
    pub fn id(&self) -> Id {
        match self {
            Self::Create(id, _) | Self::Set(id, _) | Self::Remove(id) => *id,
        }
    }

    /// Every field this writes, with the path inside an instance.
    pub fn keys(&self) -> Vec<(&[Id], &'static str)> {
        match self {
            Self::Set(_, patch) => {
                let inner = patch.inner.iter().flat_map(|(path, fields)| fields.keys().map(move |k| (&path[..], k)));
                patch.fields.keys().map(|k| (&[][..], k)).chain(inner).collect()
            }
            _ => Vec::new(),
        }
    }
}

/// The edit that turns one state of a layer into another. Blobs are named by their number.
pub fn between(before: Option<&Arc<Node>>, after: Option<&Arc<Node>>, origin: &Origin, blobs: &mut Blobs) -> Option<Edit> {
    match (before, after) {
        (None, None) => None,
        (Some(old), None) => Some(Edit::Remove(old.id)),
        (None, Some(new)) => Some(Edit::Create(new.id, origin.record(new, blobs))),
        (Some(old), Some(new)) => {
            if Arc::ptr_eq(old, new) {
                return None;
            }
            let mut fields = fields::diff(old, new, origin.raw_of(new).as_ref(), blobs);
            fields.shift_remove("guid");
            let inner = inside(old, new);
            if inner.is_some() {
                fields.shift_remove("symbolData");
            }
            let patch = Patch { fields, inner: inner.unwrap_or_default() };
            (!patch.fields.is_empty() || !patch.inner.is_empty()).then_some(Edit::Set(new.id, patch))
        }
    }
}

/// Changes inside an instance, when they only add or replace values.
fn inside(old: &Node, new: &Node) -> Option<Vec<(Arc<[Id]>, Fields)>> {
    let (a, b) = (old.instance()?, new.instance()?);
    if (a.main, a.scale) != (b.main, b.scale) || a.overrides == b.overrides {
        return None;
    }
    let known: FxHashMap<&[Id], &Fields> = a.overrides.iter().map(|o| (&*o.path, &*o.fields)).collect();
    let mut out = Vec::new();
    let mut kept = 0;
    for change in b.overrides.iter() {
        let before = known.get(&*change.path);
        if before.is_some_and(|before| before.keys().any(|key| !change.fields.contains_key(key))) {
            return None;
        }
        kept += usize::from(before.is_some());
        let mut set = Fields::new();
        for (key, value) in change.fields.iter().filter(|(key, value)| before.and_then(|b| b.get(key)) != Some(*value)) {
            set.insert(key, value.clone());
        }
        if !set.is_empty() {
            out.push((change.path.clone(), set));
        }
    }
    (kept == a.overrides.len()).then_some(out)
}

fn patched(node: &Node, patch: &Patch, origin: &Origin, blobs: &mut Blobs) -> Node {
    let mut out = if patch.fields.is_empty() { node.clone() } else { origin.patched(node, &patch.fields, blobs) };
    if patch.inner.is_empty() || out.instance().is_none() {
        return out;
    }
    if let Some(instance) = out.extra_mut().instance.as_mut() {
        let instance = Arc::make_mut(instance);
        let mut list = instance.overrides.to_vec();
        for (path, set) in &patch.inner {
            match list.iter_mut().find(|o| o.path == *path) {
                Some(known) => {
                    let mut all = Fields::clone(&known.fields);
                    fields::lay_over(&mut all, set);
                    known.fields = Arc::new(all);
                }
                None => list.push(Override { path: path.clone(), fields: Arc::new(set.clone()) }),
            }
        }
        instance.overrides = list.into();
    }
    out
}

/// Put edits into a document and return what changed. What does not fit any more is left out:
/// edits of layers that are gone, new layers in such, and moves that would end in a circle.
/// The result depends only on the document and the edits, which is what keeps copies equal.
pub fn merge(doc: &mut Document, blobs: &mut Blobs, origin: &Origin, edits: &[Edit]) -> Vec<Change> {
    merge_checked(doc, blobs, origin, edits, |_, _| true)
}

/// [`merge`], asking before a layer goes with a removal. Without an answer for all of it, the
/// whole frame stays.
pub(crate) fn merge_checked(
    doc: &mut Document, blobs: &mut Blobs, origin: &Origin, edits: &[Edit],
    mut can_remove: impl FnMut(&Arc<Node>, &mut Blobs) -> bool,
) -> Vec<Change> {
    let mut stage = Stage { doc, made: FxHashMap::default(), order: Vec::new() };
    for edit in edits {
        match edit {
            Edit::Create(id, record) => stage.create(*id, record, origin, blobs),
            Edit::Set(id, patch) => {
                let Some(old) = stage.get(*id) else { continue };
                let node = patched(old, patch, origin, blobs);
                stage.put(*id, node);
            }
            Edit::Remove(_) => {}
        }
    }
    stage.fit();
    let Stage { doc, made, order } = stage;
    let mut changes: Vec<Change> = order
        .into_iter()
        .filter_map(|id| Some(Change { id, before: doc.get(id).cloned(), after: Some(made.get(&id)?.clone()) }))
        .collect();
    doc.accept(&changes);
    remove(doc, edits, &mut changes, |node| can_remove(node, blobs));
    open_loops(doc, &mut changes);
    changes
}

/// Two components put into each other at the same time would have no end, so what closes the
/// circle goes to the page.
fn open_loops(doc: &mut Document, changes: &mut [Change]) {
    let main = |node: &Node| node.instance().map(|i| i.main);
    for change in changes {
        let Some(node) = &change.after else { continue };
        let is_placed = change.before.as_ref().is_none_or(|old| old.parent != node.parent || main(old) != main(node));
        if !is_placed || doc.shown_in_itself(node.id).is_none() {
            continue;
        }
        let Some(page) = doc.page_of(node.id) else { continue };
        let last = doc.children(page).last().and_then(|id| doc.get(*id)).map(|n| n.order.clone());
        let mut moved = Node::clone(node);
        (moved.parent, moved.order) = (page, order::between(last.as_deref(), None).into());
        change.after = Some(Arc::new(moved));
        doc.accept(std::slice::from_ref(change));
    }
}

fn remove(doc: &mut Document, edits: &[Edit], changes: &mut Vec<Change>, mut allowed: impl FnMut(&Arc<Node>) -> bool) {
    let mut gone = Vec::new();
    for edit in edits {
        let Edit::Remove(id) = edit else { continue };
        let Some(node) = doc.get(*id) else { continue };
        let is_last = node.kind == Kind::Page && doc.pages().count() < 2;
        if *id == Id::ROOT || is_last {
            continue;
        }
        let subtree = doc.subtree(*id);
        if !subtree.iter().all(|id| doc.get(*id).is_some_and(&mut allowed)) {
            continue;
        }
        let list: Vec<Change> = subtree.into_iter().rev().map(|id| Change { id, before: doc.get(id).cloned(), after: None }).collect();
        doc.accept(&list);
        gone.extend(list);
    }
    if gone.is_empty() {
        return;
    }
    let at: FxHashMap<Id, usize> = changes.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
    for change in gone {
        match at.get(&change.id) {
            Some(i) => changes[*i].after = None,
            None => changes.push(change),
        }
    }
    changes.retain(|c| c.before.is_some() || c.after.is_some());
}

/// Take back what [`merge`] did.
pub(super) fn unmerge(doc: &mut Document, changes: &[Change]) {
    doc.accept(&reversed(changes));
}

struct Stage<'a> {
    doc: &'a mut Document,
    made: FxHashMap<Id, Arc<Node>>,
    order: Vec<Id>,
}

impl Stage<'_> {
    fn get(&self, id: Id) -> Option<&Arc<Node>> {
        self.made.get(&id).or_else(|| self.doc.get(id))
    }

    fn put(&mut self, id: Id, mut node: Node) {
        node.id = id;
        if id == Id::ROOT {
            (node.parent, node.kind) = (Id::NONE, Kind::Document);
        }
        if self.made.insert(id, Arc::new(node)).is_none() {
            self.order.push(id);
        }
    }

    fn create(&mut self, id: Id, record: &Fields, origin: &Origin, blobs: &mut Blobs) {
        if id.is_none() || id.is_virtual() {
            return;
        }
        let node = match self.get(id) {
            // Two people restored the same layer.
            Some(known) => origin.patched(known, record, blobs),
            None => origin.node(record, blobs),
        };
        if node.kind != Kind::Document {
            self.put(id, node);
        }
    }

    /// Undo moves that do not fit until all do.
    fn fit(&mut self) {
        for pass in 0.. {
            let mut is_done = true;
            for id in self.order.clone() {
                let moved = self.made.get(&id).is_some_and(|n| self.doc.get(id).is_none_or(|old| (old.parent, &old.order) != (n.parent, &n.order)));
                if !moved || (pass < MOST_PASSES && self.fits(id)) {
                    continue;
                }
                is_done = false;
                match self.doc.get(id).cloned() {
                    Some(old) => {
                        if let Some(node) = self.made.get_mut(&id) {
                            let node = Arc::make_mut(node);
                            (node.parent, node.order) = (old.parent, old.order.clone());
                        }
                    }
                    None => {
                        self.made.remove(&id);
                    }
                }
            }
            if is_done {
                return;
            }
        }
    }

    fn fits(&self, id: Id) -> bool {
        let Some(node) = self.made.get(&id) else { return true };
        if id == Id::ROOT {
            return true;
        }
        let Some(into) = self.get(node.parent) else { return false };
        if (into.kind == Kind::Document) != (node.kind == Kind::Page) {
            return false;
        }
        let mut at = node.parent;
        for _ in 0..MAX_DEPTH {
            if at == Id::ROOT {
                return true;
            }
            let Some(next) = self.get(at).filter(|_| at != id) else { return false };
            at = next.parent;
        }
        false
    }
}

/// The edits that turn some layers of a document into other states.
pub fn edits_for<'a>(
    pairs: impl Iterator<Item = (Option<&'a Arc<Node>>, Option<&'a Arc<Node>>)>,
    origin: &Origin,
    blobs: &mut Blobs,
) -> Vec<Edit> {
    let mut gone: FxHashMap<Id, Id> = FxHashMap::default();
    let mut out = Vec::new();
    for (old, new) in pairs {
        if let (Some(old), None) = (old, new) {
            gone.insert(old.id, old.parent);
        } else if let Some(edit) = between(old, new, origin, blobs) {
            out.push(edit);
        }
    }
    // Removing a layer takes along what is inside it.
    let mut tops: Vec<Id> = gone.iter().filter(|(_, parent)| !gone.contains_key(parent)).map(|(id, _)| *id).collect();
    tops.sort_unstable();
    out.extend(tops.into_iter().map(Edit::Remove));
    out
}

/// Changes of somebody else came below these steps, which are not confirmed yet. Taking the steps
/// back has to lead to what the other person made, not to what was there before both. Layers
/// whose creation was taken back return the same way.
pub(super) fn rebase([made, undone]: [&mut [Step]; 2], theirs: &[Change], origin: &Origin, blobs: &mut Blobs) {
    let mut patches: FxHashMap<Id, Patch> = FxHashMap::default();
    let mut gone: FxHashSet<Id> = FxHashSet::default();
    for change in theirs {
        match between(change.before.as_ref(), change.after.as_ref(), origin, blobs) {
            Some(Edit::Set(id, patch)) => _ = patches.insert(id, patch),
            Some(Edit::Remove(id)) => _ = gone.insert(id),
            _ => {}
        }
    }
    let steps = made.iter_mut().map(|s| (s, false)).chain(undone.iter_mut().map(|s| (s, true)));
    for (step, is_undone) in steps {
        if is_undone {
            step.changes = reversed(&step.changes);
        }
        // What both removed does not return.
        step.changes.retain(|c| c.after.is_some() || !gone.contains(&c.id));
        for change in &mut step.changes {
            let Some(before) = &mut change.before else { continue };
            let Some(patch) = patches.get_mut(&change.id) else { continue };
            let taken = match between(Some(before), change.after.as_ref(), origin, blobs) {
                Some(Edit::Set(_, mine)) if !is_undone => patch.take(&mine),
                Some(Edit::Remove(_)) => std::mem::take(patch),
                _ => continue,
            };
            *before = Arc::new(patched(before, &taken, origin, blobs));
        }
        // Layers made in a frame that the step removed went with it.
        let mut removed: FxHashSet<Id> = step.changes.iter().filter(|c| c.after.is_none()).map(|c| c.id).collect();
        for node in theirs.iter().filter(|c| c.before.is_none()).filter_map(|c| c.after.as_ref()) {
            if removed.contains(&node.parent) && removed.insert(node.id) {
                step.changes.push(Change { id: node.id, before: Some(node.clone()), after: None });
            }
        }
        if is_undone {
            step.changes = reversed(&step.changes);
        }
    }
}

/// Pictures that edits refer to, by hash.
pub(super) fn pictures(edits: &[Edit]) -> FxHashSet<String> {
    fn look(value: &Value, out: &mut FxHashSet<String>) {
        match value {
            Value::Array(list) => list.iter().for_each(|v| look(v, out)),
            Value::Object(fields) => {
                if let Some(hash) = fields.get("image").and_then(|i| i.get("hash")).and_then(fields::read_hash) {
                    out.insert(hash.to_string());
                }
                fields.values().for_each(|v| look(v, out));
            }
            _ => {}
        }
    }
    let mut out = FxHashSet::default();
    for edit in edits {
        let lists: Vec<&Fields> = match edit {
            Edit::Create(_, fields) => vec![fields],
            Edit::Set(_, patch) => std::iter::once(&patch.fields).chain(patch.inner.iter().map(|(_, f)| f)).collect(),
            Edit::Remove(_) => continue,
        };
        lists.into_iter().flat_map(Fields::values).for_each(|v| look(v, &mut out));
    }
    out
}
