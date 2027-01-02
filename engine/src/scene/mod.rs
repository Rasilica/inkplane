//! The document as it looks: instances expanded, styles and variables applied.
//!
//! Layers inside an instance exist only here, under ids of the session [`Id::VIRTUAL`] that stay
//! the same for the life of the scene. Everything is computed on demand and dropped when an edit
//! makes it wrong.

mod damage;
mod expand;
mod shapes;
mod values;

use crate::{
    doc::{Change, Document},
    id::Id,
    node::{Kind, Node},
    geometry::Area,
    text::{Fonts, Texts},
};
use kurbo::Affine;
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

pub use damage::Redraw;
pub(crate) use expand::assigned;
pub use expand::{adopt, merged, resize, scale};
pub use shapes::{Extent, as_rect, deviation, is_frame, keeps_axes, spread, text_limits, with_effects};
pub use values::{Library, Modes, differs, is_shared, set_characters};
pub(crate) use values::{is_true, number_text};

struct Virtual {
    node: Arc<Node>,
    children: Vec<Id>,
}

struct Expansion {
    children: Vec<Id>,
    all: Vec<Id>,
}

pub struct Scene {
    pub texts: Texts,
    pub library: Library,
    /// Layers whose bound values differ from the stored ones, or that were found unbound.
    resolved: FxHashMap<Id, Arc<Node>>,
    layers: FxHashMap<Id, Virtual>,
    expanded: FxHashMap<Id, Expansion>,
    ids: FxHashMap<(Id, Id), Id>,
    /// Owner and source of each virtual id, by its number.
    owners: Vec<(Id, Id)>,
    extents: FxHashMap<Id, Extent>,
    outlines: FxHashMap<Id, Arc<Vec<Area>>>,
    /// Instances whose expansion contains a component.
    users: FxHashMap<Id, FxHashSet<Id>>,
    /// Components edited since loading; sizes cached in the file no longer describe them.
    stale: FxHashSet<Id>,
    all_stale: bool,
    /// Set when a shared style or a variable changed, so texts may look unlike in the file.
    restyled: bool,
    damage: damage::Damage,
    /// Layers shown differently from what the document says, for a running prototype.
    poses: FxHashMap<Id, Arc<Node>>,
}

/// Where a layer inside an instance comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provenance {
    /// The instance in the document.
    pub instance: Id,
    /// Path below its main component, as overrides spell it.
    pub path: Vec<Id>,
    /// The layer of the component that is shown.
    pub source: Id,
}

impl Scene {
    pub fn new(doc: &Document, fonts: Fonts) -> Self {
        Self {
            texts: Texts::new(fonts),
            library: Library::new(doc),
            resolved: FxHashMap::default(),
            layers: FxHashMap::default(),
            expanded: FxHashMap::default(),
            ids: FxHashMap::default(),
            owners: Vec::new(),
            extents: FxHashMap::default(),
            outlines: FxHashMap::default(),
            users: FxHashMap::default(),
            stale: FxHashSet::default(),
            all_stale: false,
            restyled: false,
            damage: damage::Damage::default(),
            poses: FxHashMap::default(),
        }
    }

    /// A layer with its styles and variables applied.
    pub fn node(&mut self, doc: &Document, id: Id) -> Option<Arc<Node>> {
        if let Some(pose) = self.poses.get(&id) {
            return Some(pose.clone());
        }
        if id.is_virtual() {
            self.ensure(doc, id);
            return self.layers.get(&id).map(|l| l.node.clone());
        }
        let node = doc.get(id)?;
        if let Some(known) = self.resolved.get(&id) {
            return Some(known.clone());
        }
        let found = self.library.resolve(doc, node, || self.modes_at(doc, id));
        if !Arc::ptr_eq(&found, node) {
            self.resolved.insert(id, found.clone());
        }
        Some(found)
    }

    /// Show a layer as `node` until it is posed again. `None` shows it as it is.
    pub fn pose(&mut self, doc: &Document, id: Id, node: Option<Arc<Node>>) {
        match node {
            Some(node) => self.poses.insert(id, node),
            None => self.poses.remove(&id),
        };
        let mut at = Some(id);
        while let Some(id) = at {
            self.extents.remove(&id);
            self.outlines.remove(&id);
            at = self.parent(doc, id);
        }
    }

    pub fn posed(&self) -> Vec<Id> {
        self.poses.keys().copied().collect()
    }

    /// Children from back to front, including those inside instances.
    pub fn children(&mut self, doc: &Document, id: Id) -> Vec<Id> {
        if id.is_virtual() {
            self.ensure(doc, id);
            return self.layers.get(&id).map(|l| l.children.clone()).unwrap_or_default();
        }
        if doc.get(id).is_none_or(|n| n.kind != Kind::Instance) {
            return doc.children(id).to_vec();
        }
        if !self.expanded.contains_key(&id) {
            self.expand(doc, id);
        }
        self.expanded.get(&id).map(|e| e.children.clone()).unwrap_or_default()
    }

    /// An id from before an edit may belong to an expansion that has to be made again.
    fn ensure(&mut self, doc: &Document, id: Id) {
        if self.layers.contains_key(&id) {
            return;
        }
        let mut top = id;
        while top.is_virtual()
            && let Some((owner, _)) = self.owners.get(top.local as usize)
        {
            top = *owner;
        }
        if !top.is_virtual() && doc.get(top).is_some() && !self.expanded.contains_key(&top) {
            self.expand(doc, top);
        }
    }

    pub fn parent(&mut self, doc: &Document, id: Id) -> Option<Id> {
        let parent = if id.is_virtual() { self.node(doc, id)?.parent } else { doc.get(id)?.parent };
        (!parent.is_none()).then_some(parent)
    }

    /// From layer to page coordinates.
    pub fn world(&mut self, doc: &Document, id: Id) -> Affine {
        let mut out = Affine::IDENTITY;
        let mut at = Some(id);
        while let Some(id) = at {
            let Some(node) = self.node(doc, id) else { break };
            if matches!(node.kind, Kind::Page | Kind::Document) {
                break;
            }
            out = node.transform.affine() * out;
            at = self.parent(doc, id);
        }
        out
    }

    pub fn provenance(&self, id: Id) -> Option<Provenance> {
        let mut path = Vec::new();
        let mut at = id;
        while at.is_virtual() {
            let (owner, source) = *self.owners.get(at.local as usize)?;
            path.push(source);
            at = owner;
        }
        path.reverse();
        Some(Provenance { instance: at, source: *path.last()?, path })
    }

    /// The virtual layer an instance shows for a path of component layers.
    pub fn at_path(&mut self, doc: &Document, instance: Id, path: &[Id]) -> Option<Id> {
        self.children(doc, instance);
        path.iter().try_fold(instance, |owner, step| self.ids.get(&(owner, *step)).copied())
    }

    /// Modes in effect for a layer of the document, innermost first.
    pub fn modes_at(&self, doc: &Document, id: Id) -> Modes {
        let mut out = Modes::new();
        if let Some(node) = doc.get(id) {
            self.library.own_modes(doc, node, &mut out);
        }
        for node in doc.ancestors(id) {
            self.library.own_modes(doc, node, &mut out);
        }
        out
    }

    /// Instances in the document whose content shows a component, directly or nested.
    /// Only those already expanded are known.
    pub fn users_of(&self, main: Id) -> Vec<Id> {
        self.users.get(&main).map(|set| set.iter().copied().collect()).unwrap_or_default()
    }

    /// Forget what `changes` made wrong. Call after every edit, undo and remote change.
    pub fn update(&mut self, doc: &Document, changes: &[Change]) {
        let mut everything = false;
        for change in changes {
            self.note(doc, change);
        }
        for change in changes {
            let sides = [&change.before, &change.after].map(|n| n.as_deref());
            everything |= sides.iter().flatten().any(|n| is_shared(n));
            everything |= match sides {
                [Some(a), Some(b)] => a.extra.modes != b.extra.modes || (a.parent != b.parent && self.has_modes(doc, id_pair(a, b))),
                _ => false,
            };
            self.resolved.remove(&change.id);
            if let [Some(a), Some(b)] = sides
                && (a.transform != b.transform || a.order != b.order)
                && same_content(a, b)
            {
                // A layer's box and outline are in its own coordinates.
                self.component_changed(doc, b, true);
                self.reshaped(doc, b.parent);
                continue;
            }
            self.drop_expansion(change.id);
            for node in sides.into_iter().flatten() {
                self.component_changed(doc, node, false);
                self.reshaped(doc, node.id);
                self.reshaped(doc, node.parent);
            }
        }
        if everything {
            self.restyled = true;
            self.recompute(doc);
        }
    }

    /// Start over without the sizes cached in the file.
    pub fn recompute(&mut self, doc: &Document) {
        self.damage_all();
        self.library = Library::new(doc);
        self.resolved.clear();
        self.extents.clear();
        self.outlines.clear();
        self.layers.clear();
        self.expanded.clear();
        self.users.clear();
        self.all_stale = true;
    }

    /// The boxes and outlines around a changed layer are no longer valid.
    fn reshaped(&mut self, doc: &Document, id: Id) {
        self.extents.remove(&id);
        self.outlines.remove(&id);
        for above in doc.ancestors(id) {
            let known = self.extents.remove(&above.id).is_some();
            self.outlines.remove(&above.id);
            // Nothing above an unknown box is known either.
            if !known && above.kind != Kind::Boolean {
                break;
            }
        }
    }

    fn has_modes(&self, doc: &Document, parents: [Id; 2]) -> bool {
        parents.iter().any(|id| !self.modes_at(doc, *id).is_empty())
    }

    /// Drop the expansions that show the component around `node`. They do not show where the
    /// component itself is.
    fn component_changed(&mut self, doc: &Document, node: &Node, moved: bool) {
        let mut around: Vec<Id> = Vec::new();
        if (node.kind == Kind::Component || self.users.contains_key(&node.id)) && !moved {
            around.push(node.id);
        }
        if let Some(parent) = doc.get(node.parent) {
            around.extend(std::iter::once(parent).chain(doc.ancestors(parent.id)).filter(|n| n.kind == Kind::Component || self.users.contains_key(&n.id)).map(|n| n.id));
        }
        for main in around {
            self.stale.insert(main);
            for user in self.users.remove(&main).unwrap_or_default() {
                if let Some(node) = doc.get(user) {
                    self.note_whole(node);
                }
                self.drop_expansion(user);
                self.reshaped(doc, user);
            }
        }
    }

    fn drop_expansion(&mut self, id: Id) {
        if let Some(old) = self.expanded.remove(&id) {
            for layer in old.all {
                self.layers.remove(&layer);
                self.extents.remove(&layer);
                self.outlines.remove(&layer);
            }
        }
    }
}

/// Whether a component or instance differs only by its place.
pub(crate) fn only_moved(a: &Node, b: &Node) -> bool {
    matches!(a.kind, Kind::Component | Kind::Instance) && same_content(a, b)
}

fn same_content(a: &Node, b: &Node) -> bool {
    a.parent == b.parent && *b == Node { order: b.order.clone(), transform: b.transform, ..a.clone() }
}

fn id_pair(a: &Node, b: &Node) -> [Id; 2] {
    [a.parent, b.parent]
}

#[cfg(test)]
mod tests;
