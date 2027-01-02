//! Components, styles and variables of other documents. They are copied to the hidden page when
//! they are used and remember their original, so a later state of the library can replace them
//! while instances and what those change stay.

use crate::{
    api::{Session, shared_page},
    blobs::Blobs,
    doc::{Document, Result},
    edit::{Editor, Tx, set_of},
    fig::{Origin, Translate, translate},
    id::Id,
    node::*,
    recolor::Recolor,
};
use crate::kiwi::Value;
use rustc_hash::{FxHashMap, FxHashSet};
use sha1::{Digest, Sha1};
use std::{
    collections::BTreeMap,
    fmt::Write,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

/// Layers one step may bring in.
const MOST: usize = 200_000;

/// An open document to take from. It is never changed.
pub struct Library {
    pub session: Session,
    versions: FxHashMap<Id, Text>,
}

/// Open libraries by name.
#[derive(Default, Clone)]
pub struct Libraries(BTreeMap<String, Arc<Mutex<Library>>>);

impl Libraries {
    /// Take from `session` under this name. A library of the same name is replaced.
    pub fn add(&mut self, name: &str, session: Session) -> Result<()> {
        if name.trim().is_empty() {
            return Err("a library needs a name".into());
        }
        let library = Library { session, versions: FxHashMap::default() };
        self.0.insert(name.to_owned(), Arc::new(Mutex::new(library)));
        Ok(())
    }

    pub fn add_font(&self, data: &[u8]) {
        for library in self.0.values() {
            let mut library = library.lock().unwrap_or_else(PoisonError::into_inner);
            let Editor { doc, scene, .. } = &mut library.session.ed;
            scene.texts.fonts.add(data.to_vec());
            scene.texts.clear();
            scene.recompute(doc);
        }
    }

    pub fn remove(&mut self, name: &str) -> bool {
        self.0.remove(name).is_some()
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    pub fn get(&self, name: &str) -> Result<MutexGuard<'_, Library>> {
        let found = self.0.get(name).ok_or_else(|| match self.0.is_empty() {
            true => format!("the library “{name}” is not open; no library is"),
            false => format!("the library “{name}” is not open; these are: {}", self.names().collect::<Vec<_>>().join(", ")),
        })?;
        Ok(found.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// What has to come along for a reference to `id`: a component with its set, a style, a variable.
pub(crate) fn shared_top(doc: &Document, id: Id) -> Option<Id> {
    let node = doc.get(id)?;
    if node.extra.style_kind != StyleKind::None || node.extra.fills_slot || matches!(node.kind, Kind::Variable | Kind::VariableSet) {
        return Some(id);
    }
    node.component()?;
    Some(set_of(doc, id).unwrap_or(id))
}

/// How the used parts of a library compare with the library as it is open now.
#[derive(Debug, Default, PartialEq)]
pub struct Standing {
    /// Shared things of the document whose original differs, by their original.
    pub outdated: Vec<(Id, Id)>,
    /// Those whose original is gone.
    pub missing: Vec<Id>,
}

/// What an update did.
#[derive(Debug, Default)]
pub struct Updated {
    pub changed: Vec<Id>,
    pub missing: Vec<Id>,
}

impl Library {
    /// Whether something belongs to this library rather than to one it uses itself.
    fn is_own(node: &Node) -> bool {
        node.extra.source.is_none()
    }

    /// A text that changes with the content of `top`.
    fn version(&mut self, top: Id) -> Text {
        if let Some(known) = self.versions.get(&top) {
            return known.clone();
        }
        let Editor { doc, origin, .. } = &mut self.session.ed;
        let mut blobs = std::mem::take(&mut doc.blobs);
        let mut sha = Sha1::new();
        for id in doc.subtree(top) {
            let Some(node) = doc.get(id) else { continue };
            let mut fields = origin.record(node, &mut blobs);
            if id == top {
                // Where it lies in the library does not matter.
                fields.shift_remove("parentIndex");
                fields.shift_remove("transform");
            }
            let mut value = Value::Object(fields);
            translate(&mut value, &mut Content { sha: &mut sha, blobs: &blobs });
            sha.update(crate::kiwi::encode_message("NodeChange", &value, &origin.schema).unwrap_or_default());
        }
        doc.blobs = blobs;
        let version = sha.finalize().iter().fold(String::new(), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        });
        let version = Text::from(version);
        self.versions.insert(top, version.clone());
        version
    }

    /// Compare what `doc` took from `from` with this library.
    pub fn standing(&mut self, doc: &Document, from: &str) -> Standing {
        let mut out = Standing::default();
        let mut linked: Vec<_> = doc.nodes().filter(|n| n.extra.source.as_ref().is_some_and(|s| *s.library == *from)).cloned().collect();
        linked.sort_unstable_by_key(|n| n.id);
        let mut seen = FxHashSet::default();
        for node in linked {
            let Some(source) = &node.extra.source else { continue };
            let original = self.session.ed.doc.get(source.id).filter(|n| (n.kind == Kind::Component) == (node.kind == Kind::Component));
            let Some(top) = original.and_then(|n| shared_top(&self.session.ed.doc, n.id)) else {
                out.missing.push(node.id);
                continue;
            };
            // Variants are compared with their set.
            let own = set_of(doc, node.id).unwrap_or(node.id);
            let same_place = doc.get(own).and_then(|n| n.extra.source.as_ref()).is_some_and(|s| s.id == top);
            let version = self.version(top);
            if !(same_place && doc.get(own).and_then(|n| n.extra.source.as_ref()).is_some_and(|s| s.version == version)) && seen.insert(top) {
                out.outdated.push((own, top));
            }
        }
        out
    }
}

/// Reads what records refer to by number.
struct Content<'a> {
    sha: &'a mut Sha1,
    blobs: &'a Blobs,
}

impl Translate for Content<'_> {
    fn blob(&mut self, at: u32) -> u32 {
        if let Some(bytes) = self.blobs.get(at) {
            self.sha.update(bytes);
        }
        0
    }
}

/// Collects what a record refers to.
#[derive(Default)]
pub(crate) struct Found {
    pub nodes: Vec<Id>,
    pub pictures: Vec<String>,
}

impl Translate for Found {
    fn node(&mut self, id: Id) -> Id {
        self.nodes.push(id);
        id
    }

    fn picture(&mut self, hash: &[u8]) {
        self.pictures.push(hash.iter().fold(String::new(), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        }));
    }
}

/// Points references at the copies. Paths keep the ids of the library, which the copies know.
struct Links<'a>(&'a FxHashMap<Id, Id>);

impl Translate for Links<'_> {
    fn node(&mut self, id: Id) -> Id {
        self.0.get(&id).copied().unwrap_or(Id::NONE)
    }
}

/// Copy things of the library `name` into the document, unless they are here already, and say
/// where they are.
pub fn bring(tx: &mut Tx, name: &str, ids: &[Id]) -> Result<Vec<Id>> {
    let libraries = tx.libraries;
    let library = &mut *libraries.get(name)?;
    let mut copier = Copier::new(tx.doc, library, name, name);
    let mut tops = Vec::new();
    for id in ids {
        let top = shared_top(&copier.library.session.ed.doc, *id).ok_or_else(|| format!("{id} is no component, style or variable of the library “{name}”"))?;
        if copier.known(*id).is_none() && !tops.contains(&top) {
            tops.push(top);
        }
    }
    copier.run(tx, tops)?;
    ids.iter().map(|id| copier.known(*id).ok_or_else(|| format!("{id} could not be copied"))).collect()
}

/// Replace what the document took from the library `from` by how it is in `name` now.
pub fn update(tx: &mut Tx, name: &str, from: &str) -> Result<Updated> {
    let libraries = tx.libraries;
    let library = &mut *libraries.get(name)?;
    let Standing { outdated, missing } = library.standing(tx.doc, from);
    let mut tops: Vec<Id> = outdated.iter().map(|(_, top)| *top).collect();
    if from != name {
        // Everything belongs to the other library from now on.
        let of = |n: &&Arc<Node>| n.extra.source.as_ref().filter(|s| *s.library == *from).map(|s| s.id);
        let all: Vec<Id> = tx.doc.nodes().filter_map(|n| of(&n)).collect();
        tops.extend(all.into_iter().filter_map(|id| shared_top(&library.session.ed.doc, id)));
        tops.sort_unstable();
        tops.dedup();
    }
    let mut copier = Copier::new(tx.doc, library, name, from);
    let changed = copier.run(tx, tops)?;
    Ok(Updated { changed, missing })
}

struct Copier<'a> {
    library: &'a mut Library,
    name: &'a str,
    /// Copies in the document by library and original.
    here: FxHashMap<(Text, Id), Id>,
    /// Layers of the library in the document.
    map: FxHashMap<Id, Id>,
}

impl<'a> Copier<'a> {
    fn new(doc: &Document, library: &'a mut Library, name: &'a str, from: &str) -> Self {
        let here = doc.nodes().filter_map(|n| {
            let source = n.extra.source.as_ref()?;
            let library = if *source.library == *from { name.into() } else { source.library.clone() };
            Some(((library, source.id), n.id))
        });
        Self { here: here.collect(), library, name, map: FxHashMap::default() }
    }

    /// Where something of the library comes from. A library can pass on what it took from another.
    fn source(&self, node: &Node) -> Source {
        node.extra.source.as_deref().cloned().unwrap_or_else(|| Source { library: self.name.into(), id: node.id, version: "".into() })
    }

    /// The copy the document has.
    fn known(&mut self, id: Id) -> Option<Id> {
        if let Some(own) = self.map.get(&id) {
            return Some(*own);
        }
        let node = self.library.session.ed.doc.get(id)?;
        let source = self.source(node);
        let own = *self.here.get(&(source.library, source.id))?;
        self.map.insert(id, own);
        Some(own)
    }

    /// Copy these and what they need. Copies the document has are replaced.
    fn run(&mut self, tx: &mut Tx, mut tops: Vec<Id>) -> Result<Vec<Id>> {
        self.collect(tx.origin, &mut tops)?;
        if tops.is_empty() {
            return Ok(Vec::new());
        }
        let page = shared_page(tx)?;
        let mut stale = FxHashSet::default();
        for top in &tops {
            self.name_layers(tx.doc, *top, &mut stale);
        }
        for top in &tops {
            self.write(tx, *top, page)?;
        }
        let written: FxHashSet<Id> = self.map.values().copied().collect();
        stale.retain(|id| !written.contains(id));
        clear(tx, stale)?;
        Ok(tops.iter().map(|top| self.map[top]).collect())
    }

    /// Add to `tops` what they refer to and the document lacks, and take the pictures along.
    fn collect(&mut self, to: &Origin, tops: &mut Vec<Id>) -> Result<()> {
        let mut taken: FxHashSet<Id> = tops.iter().copied().collect();
        let (mut at, mut count) = (0, 0);
        while let Some(top) = tops.get(at).copied() {
            at += 1;
            let ed = &mut self.library.session.ed;
            let mut blobs = std::mem::take(&mut ed.doc.blobs);
            let mut found = Found::default();
            for id in ed.doc.subtree(top) {
                count += 1;
                if let Some(node) = ed.doc.get(id) {
                    translate(&mut Value::Object(ed.origin.record(node, &mut blobs)), &mut found);
                }
            }
            ed.doc.blobs = blobs;
            if count > MOST {
                return Err(format!("more than {MOST} layers cannot be taken from a library at once"));
            }
            for hash in found.pictures {
                if to.image(&hash).is_none()
                    && let Some(bytes) = ed.origin.image(&hash)
                {
                    to.add_image(&bytes);
                }
            }
            for id in found.nodes {
                if let Some(top) = shared_top(&self.library.session.ed.doc, id)
                    && !taken.contains(&top)
                    && self.known(id).is_none()
                {
                    taken.insert(top);
                    tops.push(top);
                }
            }
        }
        Ok(())
    }

    /// Decide which layer of the document each layer below `top` becomes. Layers of the old copy
    /// that may be left over go to `stale`.
    fn name_layers(&mut self, doc: &mut Document, top: Id, stale: &mut FxHashSet<Id>) {
        let mut old: FxHashMap<(Id, Id), Id> = FxHashMap::default();
        let components: Vec<Id> = self.library.session.ed.doc.subtree(top).into_iter().filter(|id| self.library.session.ed.doc.get(*id).is_some_and(|n| n.component().is_some())).collect();
        for own in components.into_iter().chain([top]).filter_map(|id| self.known(id)) {
            for id in doc.subtree(own).into_iter().filter(|id| stale.insert(*id)) {
                if let Some(node) = doc.get(id) {
                    old.insert((component_of(doc, id), node.step()), id);
                }
            }
        }
        for id in self.library.session.ed.doc.subtree(top) {
            if self.known(id).is_some() {
                continue;
            }
            let from = &self.library.session.ed.doc;
            let step = from.get(id).map_or(id, |n| n.step());
            let within = self.map.get(&component_of(from, id)).copied().unwrap_or(Id::NONE);
            let own = old.remove(&(within, step)).unwrap_or_else(|| doc.new_id());
            self.map.insert(id, own);
        }
    }

    fn write(&mut self, tx: &mut Tx, top: Id, page: Id) -> Result<()> {
        let version = match self.library.session.ed.doc.need(top)? {
            node if Library::is_own(node) => self.library.version(top),
            node => self.source(node).version,
        };
        for id in self.library.session.ed.doc.subtree(top) {
            let node = self.library.session.ed.doc.need(id)?.clone();
            let ed = &mut self.library.session.ed;
            let mut old = std::mem::take(&mut ed.doc.blobs);
            let mut copy = ed.origin.carry(&node, &mut old, tx.origin, &mut tx.doc.blobs, &mut Links(&self.map));
            ed.doc.blobs = old;
            if let Some(turn) = Recolor::new(ed.doc.profile(), tx.doc.profile()) {
                copy = turn.node(&copy);
            }
            let is_shared = node.component().is_some() || shared_top(&ed.doc, id).is_some();
            let source = is_shared.then(|| Source { version: if id == top { version.clone() } else { "".into() }, ..self.source(&node) });
            let extra = copy.extra_mut();
            extra.override_key = Some(node.step());
            extra.source = source.map(Arc::new);
            let here = tx.doc.get(copy.id).cloned();
            if id == top {
                copy.parent = page;
                copy.order = here.as_ref().filter(|n| n.parent == page).map_or_else(|| tx.doc.order_at(page, usize::MAX, None), |n| n.order.clone());
                (copy.transform.0[2], copy.transform.0[5]) = (0.0, 0.0);
            }
            match here {
                Some(_) => tx.replace(copy)?,
                None => tx.insert_copy(copy).map(|_| ())?,
            }
        }
        Ok(())
    }
}

/// The nearest component above a layer.
fn component_of(doc: &Document, id: Id) -> Id {
    doc.ancestors(id).find(|n| n.kind == Kind::Component).map_or(Id::NONE, |n| n.id)
}

/// Remove what the library no longer has. A component that still has instances stays.
fn clear(tx: &mut Tx, stale: FxHashSet<Id>) -> Result<()> {
    if stale.is_empty() {
        return Ok(());
    }
    let used: FxHashSet<Id> = tx.doc.nodes().filter_map(|n| n.instance()).map(|i| i.main).filter(|id| stale.contains(id)).collect();
    let around = |id: &Id| tx.doc.subtree(*id).into_iter().chain(tx.doc.ancestors(*id).map(|n| n.id));
    let kept: FxHashSet<Id> = used.iter().flat_map(around).collect();
    let mut gone: Vec<Id> = stale.into_iter().filter(|id| !kept.contains(id)).collect();
    gone.sort_unstable();
    for id in gone {
        if tx.doc.get(id).is_some() {
            tx.remove(id)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
