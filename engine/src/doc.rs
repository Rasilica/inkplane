//! The document: a tree of shared nodes, edited only through transactions.
//!
//! A transaction records the previous `Arc` of each node it touches, so undo costs memory only
//! for what changed and a failed edit leaves the document exactly as it was.

use crate::{
    blobs::Blobs,
    board::Connector,
    id::Id,
    node::{Kind, Node, PageInfo, Profile, Rgba, Text},
    order,
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicU64, Ordering},
};

/// Steps kept for undo.
const HISTORY: usize = 500;
/// Layers the kept steps may have changed altogether, about 200 MB of them.
const HISTORY_CHANGES: usize = 500_000;
/// Deepest nesting an edit may create. Recursion over the tree relies on it.
pub const MAX_DEPTH: usize = 256;

pub type Result<T, E = String> = std::result::Result<T, E>;

#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub id: Id,
    pub before: Option<Arc<Node>>,
    pub after: Option<Arc<Node>>,
}

/// The same changes taken back.
pub fn reversed(changes: &[Change]) -> Vec<Change> {
    changes.iter().rev().map(|c| Change { id: c.id, before: c.after.clone(), after: c.before.clone() }).collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub label: Text,
    pub changes: Vec<Change>,
    /// Version of the document after the step.
    pub version: u64,
}

/// Forks share the sequence. Only a file that reaches the end of a session needs a second index.
#[derive(Debug, Default)]
struct Issued {
    last: AtomicU64,
    reserved: OnceLock<FxHashSet<u32>>,
}

/// Ids that a copy of a document may give to what it makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Lent {
    session: u32,
    first: u64,
    /// Others change the document meanwhile.
    shared: bool,
}

/// How many ids a copy gets.
const LENT: u64 = 1 << 20;

#[derive(Debug, Default)]
pub struct Document {
    nodes: FxHashMap<Id, Arc<Node>>,
    children: FxHashMap<Id, Vec<Id>>,
    /// Lines that follow the layers they join.
    connectors: FxHashMap<Id, Arc<Connector>>,
    pub blobs: Blobs,
    session: u32,
    issued: Arc<Issued>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// Steps made before the first one of `undo`.
    dropped: usize,
    /// Undo depth and redo branch to restore if the gesture leaves no change.
    held: Option<(usize, Vec<Step>)>,
    open: Option<FxHashMap<Id, Option<Arc<Node>>>>,
    version: u64,
    touched: FxHashMap<Id, u64>,
    /// Others change the document too, so order keys made here must differ from theirs.
    is_shared: bool,
    /// Steps are not added to the history.
    is_quiet: bool,
    /// Only [`Document::accept`] may change anything.
    is_frozen: bool,
}

impl Document {
    /// One empty page.
    pub fn new() -> Self {
        let mut doc = Self { session: 1, ..Self::default() };
        let mut root = Node::new(Kind::Document, "Document");
        root.id = Id::ROOT;
        doc.link(Arc::new(root));
        let mut page = Node::new(Kind::Page, "Page 1");
        page.id = Id::new(0, 1);
        page.parent = Id::ROOT;
        page.order = order::between(None, None).into();
        page.extra_mut().page =
            Some(Arc::new(PageInfo { background: Rgba([0.96, 0.96, 0.96, 1.0]), ..PageInfo::default() }));
        doc.link(Arc::new(page));
        doc
    }

    /// Build from loaded nodes. Orphans and cycles are attached to the first page
    /// instead of being dropped, and reported by id.
    pub fn from_nodes(nodes: Vec<Arc<Node>>, blobs: Blobs) -> Result<(Self, Vec<Id>)> {
        let mut doc = Self { blobs, ..Self::default() };
        for node in nodes {
            let id = node.id;
            if id.session >= Id::VIRTUAL {
                return Err(format!("node id {id} is reserved"));
            }
            doc.index_connector(&node);
            if doc.nodes.insert(id, node).is_some() {
                return Err(format!("two nodes have the id {id}"));
            }
        }
        if doc.nodes.get(&Id::ROOT).is_none_or(|n| n.kind != Kind::Document) {
            return Err("the file has no document node".into());
        }
        let repaired = doc.rebuild();
        // New nodes get their own session, so ids never collide with ones another copy creates.
        let last = doc.nodes.values().flat_map(|n| n.ids()).map(|id| id.session).filter(|s| *s < Id::VIRTUAL).max();
        doc.set_session(last.unwrap_or(0) + 1);
        Ok((doc, repaired))
    }

    /// Index the children and attach unreachable layers to the first page.
    fn rebuild(&mut self) -> Vec<Id> {
        self.index_children();
        let page = self.children(Id::ROOT).first().copied().unwrap_or(Id::ROOT);
        let mut reached: FxHashSet<Id> = self.subtree(Id::ROOT).into_iter().collect();
        let mut lost: Vec<Id> = self.nodes.keys().filter(|id| !reached.contains(id)).copied().collect();
        lost.sort_unstable();
        let mut repaired = Vec::new();
        for id in lost {
            if reached.contains(&id) {
                continue;
            }
            // Climb to the layer whose parent is missing, or once around a cycle.
            let mut top = id;
            let mut climbed = FxHashSet::default();
            while climbed.insert(top) && self.nodes.contains_key(&self.nodes[&top].parent) {
                top = self.nodes[&top].parent;
            }
            let mut node = Node::clone(&self.nodes[&top]);
            node.parent = page;
            self.link(Arc::new(node));
            reached.extend(self.subtree(top));
            repaired.push(top);
        }
        repaired
    }

    fn index_children(&mut self) {
        self.children.clear();
        for node in self.nodes.values().filter(|n| n.id != Id::ROOT) {
            self.children.entry(node.parent).or_default().push(node.id);
        }
        let nodes = &self.nodes;
        for list in self.children.values_mut() {
            list.sort_unstable_by(|a, b| (&nodes[a].order, a).cmp(&(&nodes[b].order, b)));
        }
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// Count on from the document shown before, so nobody takes this one for it.
    pub fn follow(&mut self, before: &Self) {
        self.version = before.version + 1;
    }

    pub fn session(&self) -> u32 {
        self.session
    }

    /// Use a server-assigned session for new ids.
    pub fn set_session(&mut self, session: u32) {
        let session = session.clamp(1, Id::VIRTUAL - 1);
        let used = self.nodes.values().flat_map(|n| n.ids()).filter(|id| id.session == session).map(|id| id.local).max();
        if self.session != session {
            self.session = session;
            self.issued = Arc::default();
        }
        self.issued.last.fetch_max(u64::from(used.unwrap_or_default()), Ordering::Relaxed);
    }

    /// Set ids aside for a copy, so that nothing it makes is taken for something made here.
    pub fn lend_ids(&mut self) -> Lent {
        Lent { session: self.session, first: self.issued.last.fetch_add(LENT, Ordering::Relaxed), shared: self.is_shared }
    }

    /// Use the ids that the document this is a copy of has set aside.
    pub fn borrow_ids(&mut self, lent: Lent) {
        self.session = lent.session;
        self.issued = Arc::new(Issued { last: AtomicU64::new(lent.first), ..Issued::default() });
        self.is_shared = lent.shared;
    }

    /// Version at which a node last changed, 0 when it has not since loading.
    pub fn touched_at(&self, id: Id) -> u64 {
        self.touched.get(&id).copied().unwrap_or(0)
    }

    /// Layers changed after `version`, in the order of their ids.
    pub fn changed_since(&self, version: u64) -> Vec<Id> {
        if version >= self.version {
            return Vec::new();
        }
        let mut out: Vec<Id> = self.touched.iter().filter(|(_, at)| **at > version).map(|(id, _)| *id).collect();
        out.sort_unstable();
        out
    }

    /// Others are going to change this document too.
    pub fn share(&mut self) {
        self.is_shared = true;
    }

    /// Take or give back the right to edit, for people who may only look.
    pub fn freeze(&mut self, is_frozen: bool) {
        self.is_frozen = is_frozen;
    }

    pub fn check_open(&self) -> Result<()> {
        if self.is_frozen { Err("you may only view this document".into()) } else { Ok(()) }
    }

    pub fn is_shared(&self) -> bool {
        self.is_shared
    }

    /// The same layers without blobs and history.
    pub fn mirror(&self) -> Self {
        Self { nodes: self.nodes.clone(), children: self.children.clone(), connectors: self.connectors.clone(), session: self.session, issued: self.issued.clone(), ..Self::default() }
    }

    /// The same layers and blobs without history.
    pub fn snapshot(&self) -> Self {
        Self { blobs: self.blobs.clone(), ..self.mirror() }
    }

    pub fn get(&self, id: Id) -> Option<&Arc<Node>> {
        self.nodes.get(&id)
    }

    pub fn need(&self, id: Id) -> Result<&Arc<Node>> {
        self.nodes.get(&id).ok_or_else(|| format!("node {id} does not exist"))
    }

    /// Children from back to front.
    pub fn children(&self, id: Id) -> &[Id] {
        self.children.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn nodes(&self) -> impl Iterator<Item = &Arc<Node>> {
        self.nodes.values()
    }

    pub fn pages(&self) -> impl Iterator<Item = &Arc<Node>> {
        self.children(Id::ROOT).iter().filter_map(|id| self.get(*id)).filter(|n| n.kind == Kind::Page)
    }

    /// From the parent up to the root.
    pub fn ancestors(&self, id: Id) -> impl Iterator<Item = &Arc<Node>> {
        let mut at = self.get(id).map(|n| n.parent);
        std::iter::from_fn(move || {
            let node = self.get(at?)?;
            at = Some(node.parent);
            Some(node)
        })
        .take(MAX_DEPTH + 1)
    }

    pub fn page_of(&self, id: Id) -> Option<Id> {
        let node = self.get(id)?;
        if node.kind == Kind::Page {
            return Some(id);
        }
        self.ancestors(id).find(|n| n.kind == Kind::Page).map(|n| n.id)
    }

    /// `id` and everything below it, parents before children, back to front.
    pub fn subtree(&self, id: Id) -> Vec<Id> {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(id) = stack.pop() {
            out.push(id);
            stack.extend(self.children(id).iter().rev());
        }
        out
    }

    /// A component around `id` that a layer in `id` shows an instance of, directly or through
    /// other components.
    pub fn shown_in_itself(&self, id: Id) -> Option<&Arc<Node>> {
        let mut around = self.ancestors(id).filter(|n| n.kind == Kind::Component);
        around.find(|main| self.shows(id, main.id, &mut FxHashSet::default()))
    }

    fn shows(&self, id: Id, main: Id, seen: &mut FxHashSet<Id>) -> bool {
        self.subtree(id).into_iter().any(|id| {
            let Some(shown) = self.get(id).and_then(|n| n.instance()).map(|i| i.main) else { return false };
            shown == main || (seen.insert(shown) && self.shows(shown, main, seen))
        })
    }

    pub fn new_id(&mut self) -> Id {
        loop {
            let number = self.issued.last.fetch_add(1, Ordering::Relaxed) + 1;
            let id = Id::new(self.session, number as u32);
            if id.local == 0 || self.nodes.contains_key(&id) {
                continue;
            }
            if number > u64::from(u32::MAX) {
                let reserved = self.issued.reserved.get_or_init(|| {
                    self.nodes().flat_map(|n| n.ids()).filter(|i| i.session == self.session).map(|i| i.local).collect()
                });
                if reserved.contains(&id.local) {
                    continue;
                }
            }
            return id;
        }
    }

    /// Ids that no node has, for what exists only in a file.
    pub fn spare_ids(&self) -> impl Iterator<Item = Id> + '_ {
        let last = self.nodes.keys().filter(|id| id.session == self.session).map(|id| id.local).max().unwrap_or(0);
        (1..).map(move |n| Id::new(self.session, last.wrapping_add(n))).filter(|id| id.local != 0 && !self.nodes.contains_key(id))
    }

    // ── Transactions ──────────────────────────────────────────────────────

    /// Run `edit` as one undoable step. An error restores every node it changed.
    pub fn transact<T>(&mut self, label: &str, edit: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.open.is_some() {
            return edit(self);
        }
        self.check_open()?;
        self.open = Some(FxHashMap::default());
        let result = edit(self);
        let before = self.open.take().unwrap_or_default();
        match result {
            Err(error) => {
                self.restore(before);
                Err(error)
            }
            Ok(value) => {
                let changes = self.collect(before);
                if !changes.is_empty() {
                    self.commit(label, changes);
                }
                Ok(value)
            }
        }
    }

    /// Changes made so far in the open transaction.
    pub fn pending(&self) -> Vec<Change> {
        self.open.clone().map_or_else(Vec::new, |before| self.collect(before))
    }

    fn restore(&mut self, before: FxHashMap<Id, Option<Arc<Node>>>) {
        for (id, node) in &before {
            if node.is_none() {
                self.unlink(*id);
            }
        }
        for node in before.into_values().flatten() {
            self.link(node);
        }
    }

    fn collect(&self, before: FxHashMap<Id, Option<Arc<Node>>>) -> Vec<Change> {
        let mut changes: Vec<Change> = before
            .into_iter()
            .map(|(id, before)| Change { id, before, after: self.nodes.get(&id).cloned() })
            .filter(|c| c.before != c.after)
            .collect();
        changes.sort_unstable_by_key(|c| c.id);
        changes
    }

    fn commit(&mut self, label: &str, changes: Vec<Change>) {
        self.mark(&changes);
        if !self.is_quiet {
            self.push(label, changes);
        }
    }

    /// Whether edits stay out of the history.
    pub(crate) fn be_quiet(&mut self, on: bool) {
        self.is_quiet = on;
    }

    fn push(&mut self, label: &str, changes: Vec<Change>) {
        self.redo.clear();
        self.undo.push(Step { label: label.into(), changes, version: self.version });
        if self.held.is_none() {
            self.trim(HISTORY_CHANGES);
        }
    }

    /// Drop the oldest steps while there are too many. The last one always stays.
    fn trim(&mut self, most: usize) {
        let (mut kept, mut changes) = (0, 0);
        for step in self.undo.iter().rev() {
            changes += step.changes.len();
            if kept > 0 && (kept >= HISTORY || changes > most) {
                break;
            }
            kept += 1;
        }
        let gone = self.undo.len() - kept;
        self.undo.drain(..gone);
        self.dropped += gone;
    }

    /// Protect both sides of the history until [`Document::release`]. Returns the depth.
    pub fn hold(&mut self) -> usize {
        let depth = self.undo_depth();
        if self.held.as_ref().is_none_or(|(start, _)| *start != depth) {
            self.held = Some((depth, std::mem::take(&mut self.redo)));
        }
        depth
    }

    pub fn release(&mut self) {
        if let Some((depth, redo)) = self.held.take() {
            self.redo = if self.undo_depth() == depth { redo } else { Vec::new() };
        }
        self.trim(HISTORY_CHANGES);
    }

    fn mark(&mut self, changes: &[Change]) {
        self.version += 1;
        for change in changes {
            self.touched.insert(change.id, self.version);
        }
    }

    /// Merge every step after the first `depth` into one, for edits that arrive as a stream
    /// such as a drag or typing.
    pub fn squash(&mut self, depth: usize) {
        if self.undo_depth() < depth + 2 {
            return;
        }
        let tail = self.undo.split_off(depth.saturating_sub(self.dropped));
        let (label, version) = (tail[0].label.clone(), tail[tail.len() - 1].version);
        let mut merged: FxHashMap<Id, Change> = FxHashMap::default();
        for change in tail.into_iter().flat_map(|s| s.changes) {
            match merged.get_mut(&change.id) {
                Some(known) => known.after = change.after,
                None => {
                    merged.insert(change.id, change);
                }
            }
        }
        let mut changes: Vec<Change> = merged.into_values().filter(|c| c.before != c.after).collect();
        changes.sort_unstable_by_key(|c| c.id);
        if !changes.is_empty() {
            self.undo.push(Step { label, changes, version });
        }
    }

    /// Steps made so far, with the ones that can no longer be taken back.
    pub fn undo_depth(&self) -> usize {
        self.dropped + self.undo.len()
    }

    /// Steps that can be taken back, and repeated.
    pub fn kept(&self) -> (usize, usize) {
        let redo = match &self.held {
            Some((depth, saved)) if self.undo_depth() == *depth => saved,
            _ => &self.redo,
        };
        (self.undo.len(), redo.len())
    }

    pub fn last_step(&self) -> Option<&Step> {
        self.undo.last()
    }

    /// Steps made after a version, and those taken back after it.
    pub(crate) fn steps_since(&mut self, version: u64) -> [&mut [Step]; 2] {
        [&mut self.undo, &mut self.redo].map(|steps| {
            let first = steps.partition_point(|step| step.version <= version);
            &mut steps[first..]
        })
    }

    /// Take back the last step and return it.
    pub fn undo(&mut self) -> Option<Step> {
        let step = self.undo.pop()?;
        self.swap(&step.changes, |c| &c.before);
        self.redo.push(step.clone());
        Some(step)
    }

    pub fn redo(&mut self) -> Option<Step> {
        let step = self.redo.pop()?;
        self.swap(&step.changes, |c| &c.after);
        self.undo.push(step.clone());
        Some(step)
    }

    /// The step to take back next, or to repeat with `redo`. The caller applies it and hands
    /// what really changed to [`Document::turned`].
    pub fn turn(&mut self, redo: bool) -> Option<Step> {
        self.check_open().ok()?;
        if redo { self.redo.pop() } else { self.undo.pop() }
    }

    pub fn turned(&mut self, step: Step, redo: bool) {
        if redo { self.undo.push(step) } else { self.redo.push(step) }
    }

    /// Drop undo history, for example after loading.
    pub fn forget(&mut self) {
        self.held = None;
        self.undo.clear();
        self.redo.clear();
    }

    /// A copy with its own history. Ids it makes up stay clear of the ones made here.
    pub fn fork(&mut self) -> Self {
        Self { version: self.version, is_shared: self.is_shared, held: Some((0, Vec::new())), ..self.snapshot() }
    }

    /// Apply changes made on a fork as one step of this history. `blobs` are the fork's.
    pub fn adopt(&mut self, label: &str, mut changes: Vec<Change>, blobs: &Blobs) -> Vec<Change> {
        for change in &mut changes {
            if let Some(node) = &mut change.after {
                crate::fields::move_blobs(node, blobs, &mut self.blobs);
            }
        }
        self.swap(&changes, |c| &c.after);
        self.push(label, changes.clone());
        changes
    }

    /// Apply changes made elsewhere. They are not part of local history.
    pub fn accept(&mut self, changes: &[Change]) {
        self.swap(changes, |c| &c.after);
    }

    fn swap(&mut self, changes: &[Change], side: fn(&Change) -> &Option<Arc<Node>>) {
        for change in changes {
            if side(change).is_none() {
                self.unlink(change.id);
            }
        }
        for change in changes {
            if let Some(node) = side(change) {
                self.link(node.clone());
            }
        }
        self.mark(changes);
    }

    fn remember(&mut self, id: Id) {
        if let Some(open) = &mut self.open {
            let nodes = &self.nodes;
            open.entry(id).or_insert_with(|| nodes.get(&id).cloned());
        }
    }

    fn index_connector(&mut self, node: &Node) {
        match Connector::of(node) {
            Some(line) => _ = self.connectors.insert(node.id, Arc::new(line)),
            None if self.connectors.is_empty() => {}
            None => _ = self.connectors.remove(&node.id),
        }
    }

    pub fn connectors(&self) -> impl Iterator<Item = (Id, &Arc<Connector>)> {
        self.connectors.iter().map(|(id, line)| (*id, line))
    }

    pub fn connector(&self, id: Id) -> Option<&Arc<Connector>> {
        self.connectors.get(&id)
    }

    fn unlink(&mut self, id: Id) {
        self.connectors.remove(&id);
        if let Some(node) = self.nodes.remove(&id)
            && let Some(list) = self.children.get_mut(&node.parent)
            && let Some(at) = list.iter().position(|c| *c == id)
        {
            list.remove(at);
        }
        if self.children.get(&id).is_some_and(Vec::is_empty) {
            self.children.remove(&id);
        }
    }

    fn link(&mut self, node: Arc<Node>) {
        let id = node.id;
        self.index_connector(&node);
        if let Some(old) = self.nodes.get(&id) {
            if old.parent == node.parent && old.order == node.order {
                self.nodes.insert(id, node);
                return;
            }
            if let Some(list) = self.children.get_mut(&old.parent)
                && let Some(at) = list.iter().position(|c| *c == id)
            {
                list.remove(at);
            }
        }
        if id != Id::ROOT {
            let nodes = &self.nodes;
            let list = self.children.entry(node.parent).or_default();
            let key = (&node.order, id);
            let at = list.partition_point(|c| nodes.get(c).is_some_and(|n| (&n.order, *c) < key));
            list.insert(at, id);
        }
        self.nodes.insert(id, node);
    }

    fn check_place(&self, id: Id, parent: Id) -> Result<()> {
        let into = self.need(parent)?;
        let page_level = into.kind == Kind::Document;
        let kind = self.get(id).map(|n| n.kind);
        if !into.is_container() || (page_level && kind.is_some_and(|k| k != Kind::Page)) {
            return Err(format!("{parent} cannot contain other layers"));
        }
        if parent == id || self.ancestors(parent).any(|n| n.id == id) {
            return Err(format!("{id} cannot be moved into itself"));
        }
        if self.ancestors(parent).count() + 1 >= MAX_DEPTH {
            return Err("layers are nested too deeply".into());
        }
        Ok(())
    }

    /// Order key that places a node at `index` among the children of `parent`, not counting `moving`.
    pub fn order_at(&self, parent: Id, index: usize, moving: Option<Id>) -> Text {
        let mut others = self.children(parent).iter().filter(|c| Some(**c) != moving);
        let before = index.checked_sub(1).and_then(|i| others.clone().nth(i));
        let after = others.nth(index);
        let last = || self.children(parent).iter().rfind(|c| Some(**c) != moving);
        let before = before.or_else(|| if index > 0 { last() } else { None });
        let key = |id: Option<&Id>| id.and_then(|id| self.get(*id)).map(|n| n.order.clone());
        let mut out = order::between(key(before).as_deref(), key(after).as_deref());
        if self.is_shared {
            // Two people adding at the same place at once would make equal keys.
            out.push_str(&order::mark(self.session));
        }
        out.into()
    }

    /// Color space of everything in the document.
    pub fn profile(&self) -> Profile {
        self.get(Id::ROOT).map(|root| root.extra.profile).unwrap_or_default()
    }

    /// Add a node under `node.parent` with its own order key, or on top when the key is empty.
    pub fn insert(&mut self, mut node: Node) -> Result<Id> {
        if node.id.is_none() {
            node.id = self.new_id();
        }
        let id = node.id;
        if self.nodes.contains_key(&id) {
            return Err(format!("node {id} already exists"));
        }
        self.check_place(id, node.parent)?;
        if self.need(node.parent)?.kind == Kind::Document && node.kind != Kind::Page {
            return Err("only pages can be placed at the top level".into());
        }
        if node.order.is_empty() {
            node.order = self.order_at(node.parent, usize::MAX, None);
        }
        self.in_step("Insert", |doc| {
            doc.remember(id);
            doc.link(Arc::new(node));
            Ok(id)
        })
    }

    /// Remove a node and everything below it.
    pub fn remove(&mut self, id: Id) -> Result<()> {
        let node = self.need(id)?;
        if node.kind == Kind::Document {
            return Err("the document itself cannot be deleted".into());
        }
        if node.kind == Kind::Page && self.pages().count() < 2 {
            return Err("a document needs at least one page".into());
        }
        self.in_step("Delete", |doc| {
            for id in doc.subtree(id).into_iter().rev() {
                doc.remember(id);
                doc.unlink(id);
            }
            Ok(())
        })
    }

    /// Change one node. Moving it in the tree goes through [`Document::place`].
    pub fn update(&mut self, id: Id, edit: impl FnOnce(&mut Node)) -> Result<()> {
        let old = self.need(id)?.clone();
        let mut node = Node::clone(&old);
        edit(&mut node);
        node.id = id;
        node.parent = old.parent;
        node.order = old.order.clone();
        if node == *old {
            return Ok(());
        }
        self.in_step("Edit", |doc| {
            doc.remember(id);
            if node.extra.own != old.extra.own {
                doc.index_connector(&node);
            }
            doc.nodes.insert(id, Arc::new(node));
            Ok(())
        })
    }

    /// Put `node` in place of the one with its id, under the parent and with the order key it has.
    pub fn replace(&mut self, node: Node) -> Result<()> {
        let id = self.need(node.id)?.id;
        self.check_place(id, node.parent)?;
        self.in_step("Edit", |doc| {
            doc.remember(id);
            doc.link(Arc::new(node));
            Ok(())
        })
    }

    /// Move a node to `index` among the children of `parent`, keeping its local transform.
    pub fn place(&mut self, id: Id, parent: Id, index: usize) -> Result<()> {
        self.check_place(id, parent)?;
        let order = self.order_at(parent, index, Some(id));
        let mut node = Node::clone(self.need(id)?);
        node.parent = parent;
        node.order = order;
        self.in_step("Move", |doc| {
            doc.remember(id);
            doc.link(Arc::new(node));
            Ok(())
        })
    }

    fn in_step<T>(&mut self, label: &str, edit: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.transact(label, edit)
    }

    /// Check every structural rule. Used by tests and after loading.
    pub fn verify(&self) -> Result<()> {
        let mut count = 0;
        for (parent, list) in &self.children {
            for pair in list.windows(2) {
                let key = |id: Id| (self.nodes[&id].order.clone(), id);
                if key(pair[0]) >= key(pair[1]) {
                    return Err(format!("children of {parent} are out of order"));
                }
            }
            for id in list {
                let node = self.need(*id)?;
                if node.parent != *parent {
                    return Err(format!("{id} is listed under {parent} but belongs to {}", node.parent));
                }
                count += 1;
            }
        }
        if count + 1 != self.nodes.len() {
            return Err(format!("{} nodes but {} are listed", self.nodes.len(), count + 1));
        }
        match self.subtree(Id::ROOT).len() == self.nodes.len() {
            true => Ok(()),
            false => Err("some nodes cannot be reached from the root".into()),
        }
    }
}

#[cfg(test)]
mod tests;
