//! Layers as clipboard text, in the form Figma uses, so that they can go from one document to
//! another with the components, styles and variables they need.

mod letters;
mod pictures;

use crate::{
    api,
    blobs::Blobs,
    doc::{Document, Result},
    edit::{Editor, Tx, copies_as_instance},
    fig::{self, Opened, Translate},
    id::Id,
    kiwi::{Fields, Value},
    library::{Found, shared_top},
    node::*,
    recolor,
    scene::{Library, text_limits},
    text::Layout,
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use kurbo::{Affine, Point, Rect};
use letters::Letters;
use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::json;
use std::sync::Arc;

/// Layers copied at once, with what they need.
const MOST: usize = 100_000;
/// Bytes of pictures that travel along. In the same document they are there already.
const PICTURES: usize = 24 << 20;
/// Bytes of clipboard text that is read.
const LARGEST: usize = 256 << 20;
/// Figma ignores pages with numbers other than its own ones.
const PAGE: Id = Id::new(0, 1);
const SHARED: Id = Id::new(20_000_125, 2);

/// What a layer needs in the clipboard besides itself.
struct Copying<'a, 'o> {
    doc: &'a Document,
    library: &'a Library,
    state: &'a str,
    found: Found,
    text: Option<(Arc<TextBlock>, Arc<Layout>)>,
    key: Option<Text>,
    is_style: bool,
    pictures: Option<&'a mut pictures::Sending<'o>>,
    letters: &'a mut Letters,
}

impl Translate for Copying<'_, '_> {
    fn node(&mut self, id: Id) -> Id {
        self.found.node(id)
    }

    fn picture(&mut self, hash: &[u8]) {
        if self.pictures.is_none() {
            self.found.picture(hash);
        }
    }

    /// Figma finds variables by key only.
    fn target(&mut self, to: &VarRef) -> Option<VarRef> {
        let node = self.library.find(self.doc, to)?;
        self.found.nodes.push(node.id);
        variable_key(node, self.state).map(VarRef::Key)
    }

    fn finish(&mut self, record: &mut Fields, blobs: &mut Blobs) {
        if let Some((text, layout)) = &self.text {
            let letters = self.letters.stored(text, layout, record, blobs);
            record.insert("derivedTextData", letters);
        }
        if let Some(key) = &self.key {
            record.insert("key", Value::Str(key.to_string()));
        } else if self.is_style && record.get("key").and_then(Value::as_str).is_none_or(str::is_empty) {
            // Local style references use ids. A second paste in another file needs a stable key too.
            record.insert("key", Value::Str(sum_of(&format!("{} {record:?}", self.state))));
        }
        if let Some(pictures) = &mut self.pictures {
            pictures.attach(record, blobs);
        }
    }
}

/// The key a variable or collection has or gets.
fn variable_key(node: &Node, state: &str) -> Option<Text> {
    let is_named = matches!(node.kind, Kind::Variable | Kind::VariableSet);
    is_named.then(|| key_of(node).unwrap_or_else(|| sum_of(&format!("{state} {}", node.id)).into()))
}

/// Differs once any variable changed. Figma keeps the values it has got with a key before, so the
/// changed ones need other keys, and those that refer to them too.
fn state_of(doc: &Document, token: &str) -> String {
    let mut all: Vec<_> = doc.nodes().filter(|n| matches!(n.kind, Kind::Variable | Kind::VariableSet)).collect();
    all.sort_unstable_by_key(|n| n.id);
    let one = |n: &Arc<Node>| format!("{} {} {:?} {:?}\n", n.id, n.name, n.extra.variable, n.extra.variable_set);
    sum_of(&format!("{token}\n{}", all.into_iter().map(one).collect::<String>()))
}

fn sum_of(text: &str) -> String {
    use sha1::{Digest, Sha1};
    Sha1::digest(text).iter().map(|b| format!("{b:02x}")).collect()
}

/// Copy layers. `token` names the document, so that pasting there finds its components again.
pub fn copy(ed: &mut Editor, ids: &[Id], token: &str) -> Result<String> {
    if ids.iter().any(|id| id.is_virtual()) {
        // Layers of an instance do not exist on their own.
        let mut fork = ed.fork();
        let page = ed.doc.pages().next().map_or(Id::ROOT, |p| p.id);
        // The copy numbers the layers of instances anew.
        let ids: Vec<Id> = ids
            .iter()
            .map(|id| api::find(&fork.doc, &mut fork.scene, &api::show(&ed.scene, *id)))
            .collect::<Result<_>>()?;
        let real = fork.edit("Copy", |tx| {
            ids.iter()
                .map(|id| {
                    let world = tx.world(*id);
                    let copy = if id.is_virtual() { tx.duplicate(*id, page, 0)? } else { *id };
                    tx.update(copy, |n| n.transform = Matrix::from_affine(world)).map(|()| copy)
                })
                .collect::<Result<Vec<_>>>()
        })?;
        return copy(&mut fork, &real, token);
    }
    let tops = ed.edit("Copy", |tx| tx.tops(ids))?;
    if tops.iter().any(|id| ed.doc.get(*id).is_none_or(|n| matches!(n.kind, Kind::Page | Kind::Document))) {
        return Err("choose layers to copy; pages are duplicated instead".into());
    }
    let Editor { doc, scene, origin, .. } = ed;
    let mut nodes = vec![Node { id: Id::ROOT, ..Node::new(Kind::Document, "Document") }];
    nodes[0].extra_mut().profile = doc.profile();
    for (id, internal, order) in [(PAGE, false, "a"), (SHARED, true, "b")] {
        let mut page = Node { id, parent: Id::ROOT, order: order.into(), visible: !internal, ..Node::new(Kind::Page, "Clipboard") };
        page.extra_mut().page = Some(Arc::new(PageInfo { internal, ..PageInfo::default() }));
        nodes.push(page);
    }
    let mut blobs = Blobs::default();
    let mut taken: FxHashSet<Id> = FxHashSet::default();
    let mut waiting: Vec<(Id, Id)> = tops.iter().map(|id| (*id, PAGE)).collect();
    let mut old = std::mem::take(&mut doc.blobs);
    let mut pictures = pictures::Sending::new(origin);
    // Older schemas without Image.dataBlob use a separate HTML span.
    let mut images: Vec<String> = Vec::new();
    let (mut letters, state) = (Letters::default(), state_of(doc, token));
    while let Some((top, page)) = waiting.pop() {
        for id in doc.subtree(top) {
            if !taken.insert(id) {
                continue;
            }
            if taken.len() > MOST {
                doc.blobs = old;
                return Err(format!("more than {MOST} layers cannot be copied at once"));
            }
            let Some(node) = doc.get(id) else { continue };
            let shown = scene.node(doc, id).filter(|n| n.kind == Kind::Text && n.extra.style_kind == StyleKind::None);
            let text = shown.as_ref().and_then(|n| n.text().map(|block| (block.clone(), scene.texts.layout(block, text_limits(n, block)))));
            let key = variable_key(node, &state);
            let is_style = node.extra.style_kind != StyleKind::None;
            let mut needs = Copying {
                doc, library: &scene.library, state: &state, found: Found::default(), text, key, is_style,
                pictures: pictures.as_mut(), letters: &mut letters,
            };
            let mut copy = origin.carry(node, &mut old, origin, &mut blobs, &mut needs);
            let found = needs.found;
            if id == top {
                copy.parent = page;
                if page == PAGE {
                    copy.transform = Matrix::from_affine(scene.world(doc, id));
                }
            }
            images.extend(found.pictures);
            for id in found.nodes {
                if let Some(needed) = shared_top(doc, id).filter(|id| !taken.contains(id)) {
                    waiting.insert(0, (needed, SHARED));
                }
            }
            nodes.push(copy);
        }
    }
    doc.blobs = old;
    let (mut clip, _) = Document::from_nodes(nodes.into_iter().map(Arc::new).collect(), blobs)?;
    let canvas = origin.clipboard_canvas(&mut clip)?;
    images.sort_unstable();
    images.dedup();
    let mut room = PICTURES;
    let mut pictures = serde_json::Map::new();
    for hash in images {
        let Some(bytes) = origin.image(&hash).filter(|b| b.len() <= room) else { continue };
        room -= bytes.len();
        pictures.insert(hash, BASE64_STANDARD.encode(bytes).into());
    }
    let meta = json!({"fileKey": token, "pasteID": 1, "dataType": "scene"}).to_string();
    let part = |name: &str, data: &[u8]| format!("<!--({name}){}(/{name})-->", BASE64_STANDARD.encode(data));
    let pictures = if pictures.is_empty() { String::new() } else { format!("<span data-pictures=\"{}\"></span>", part("inkplane", &serde_json::to_vec(&pictures).unwrap_or_default())) };
    Ok(format!(
        "<meta charset='utf-8'><span data-metadata=\"{}\"></span><span data-buffer=\"{}\"></span>{pictures}",
        part("figmeta", meta.as_bytes()),
        part("figma", &canvas)
    ))
}

/// Whether clipboard text holds layers.
pub fn holds_layers(html: &str) -> bool {
    between(html, "figma").is_some()
}

fn between<'a>(html: &'a str, name: &str) -> Option<&'a str> {
    let (open, close) = (format!("({name})"), format!("(/{name})"));
    let start = html.find(&open)? + open.len();
    Some(html[start..start + html[start..].find(&close)?].trim())
}

fn decoded(html: &str, name: &str) -> Option<Vec<u8>> {
    BASE64_STANDARD.decode(between(html, name)?).ok()
}

/// Where pasted layers go.
#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub parent: Id,
    pub index: Option<usize>,
    /// Middle of the layers on the page. Without it they go where they were.
    pub center: Option<Point>,
}

/// Paste clipboard text into a document named `token`.
pub fn paste(ed: &mut Editor, html: &str, token: &str, place: Place) -> Result<Vec<Id>> {
    if html.len() > LARGEST {
        return Err("the clipboard holds too much to paste".into());
    }
    let canvas = decoded(html, "figma").ok_or("the clipboard holds no layers")?;
    let mut clip = fig::open_clip(&canvas)?;
    let meta: serde_json::Value = decoded(html, "figmeta").and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let is_home = !token.is_empty() && meta["fileKey"] == token;
    recolor::document(&mut clip.document, ed.doc.profile())?;
    let keys = clip.document.nodes().filter_map(|n| Some((key_of(n)?, n.id))).collect();
    let (ids, pictures) = ed.edit("Paste", |tx| {
        let mut paster = Paster { keys, is_home, ..Paster::default() };
        let ids = paster.run(tx, &mut clip, place)?;
        let pictures = paster.pictures.resolve(html, &clip.document.blobs, tx.origin)?;
        Ok((ids, pictures))
    })?;
    for bytes in pictures {
        ed.origin.add_image(&bytes);
    }
    Ok(ids)
}

/// Take the layers of another document along with what they need. `homes` are the pages here for
/// its pages; the layers of other pages go to `place`.
pub(crate) fn adopt(tx: &mut Tx, from: &mut Opened, place: Place, homes: FxHashMap<Id, Id>) -> Result<Vec<Id>> {
    recolor::document(&mut from.document, tx.doc.profile())?;
    let keys = from.document.nodes().filter_map(|n| Some((key_of(n)?, n.id))).collect();
    Paster { keys, homes, ..Paster::default() }.run(tx, from, place)
}

#[derive(Default)]
struct Paster {
    pictures: pictures::Receiving,
    /// Ids of the clipboard in the document.
    map: FxHashMap<Id, Id>,
    /// What overrides call these layers there, where that differs.
    steps: FxHashMap<Id, Id>,
    /// Ids of component properties there.
    props: FxHashMap<Id, Id>,
    /// What the clipboard names by key.
    keys: FxHashMap<Text, Id>,
    /// Pages here that get the layers of pages there.
    homes: FxHashMap<Id, Id>,
    is_home: bool,
}

impl Paster {
    fn run(&mut self, tx: &mut Tx, clip: &mut Opened, place: Place) -> Result<Vec<Id>> {
        let from = &clip.document;
        let pages: Vec<_> = from.pages().cloned().collect();
        let list = |internal: bool| -> Vec<Id> {
            let pages = pages.iter().filter(|p| p.extra.page.as_ref().is_some_and(|i| i.internal) == internal);
            pages.flat_map(|p| from.children(p.id).to_vec()).collect()
        };
        let (tops, shared) = (list(false), list(true));
        if tops.is_empty() {
            return Err("the clipboard holds no layers".into());
        }
        let mut new = Vec::new();
        for id in shared {
            if !self.known(tx, from, id) {
                new.push(id);
            }
        }
        // The components of this document are still here, unless they were cut.
        let is_linked = |id: &Id| self.is_home && copies_as_instance(from, *id, Id::NONE) && copies_as_instance(tx.doc, *id, place.parent);
        let linked: Vec<Id> = tops.iter().copied().filter(is_linked).collect();
        for id in new.iter().chain(tops.iter().filter(|id| !linked.contains(id))).flat_map(|top| from.subtree(*top)) {
            let fresh = tx.doc.new_id();
            self.map.insert(id, fresh);
            if from.get(id).is_some_and(|n| n.extra.override_key.is_none()) {
                self.steps.insert(id, fresh);
            }
        }
        self.name_props(tx, from);
        let area = tops.iter().filter_map(|id| from.get(*id)).map(|n| n.transform.affine().transform_rect_bbox(n.rect()));
        let area = area.reduce(|a, b| a.union(b)).unwrap_or(Rect::ZERO);
        let shift = place.center.map_or(Affine::IDENTITY, |c| Affine::translate((c - area.center()).round()));
        let inner = tx.world(place.parent).inverse() * shift;
        if !new.is_empty() {
            let page = api::shared_page(tx)?;
            for id in new {
                self.insert(tx, clip, id, page, None, None)?;
            }
        }
        let mut out = Vec::new();
        for (offset, id) in tops.into_iter().enumerate() {
            let index = place.index.map(|i| i + offset);
            out.push(if linked.contains(&id) {
                let transform = clip.document.need(id)?.transform.affine();
                tx.instance_at(id, place.parent, index, Matrix::from_affine(inner * transform))?
            } else {
                let page = clip.document.need(id)?.parent;
                match self.homes.get(&page).copied() {
                    Some(page) => self.insert(tx, clip, id, page, None, Some(Affine::IDENTITY))?,
                    None => self.insert(tx, clip, id, place.parent, index, Some(inner))?,
                }
            });
        }
        Ok(out)
    }

    /// Decide what the properties of the components are called there. Those of a library keep their ids.
    fn name_props(&mut self, tx: &mut Tx, from: &Document) {
        for (old, new) in &self.map {
            let Some((node, theirs)) = from.get(*old).and_then(|n| Some((n, n.component()?))) else { continue };
            let here = tx.doc.get(*new).and_then(|n| n.component()).map(|c| c.props.clone());
            match here {
                Some(ours) => self.props.extend(theirs.props.iter().zip(ours.iter()).map(|(a, b)| (a.id, b.id))),
                None if node.extra.source.is_none() => self.props.extend(theirs.props.iter().map(|p| (p.id, tx.doc.new_id()))),
                None => {}
            }
        }
    }

    /// Find a component, style or variable the document already has.
    fn known(&mut self, tx: &Tx, from: &Document, id: Id) -> bool {
        let Some(node) = from.get(id) else { return false };
        let same = |n: &Node| n.kind == node.kind && n.extra.style_kind == node.extra.style_kind;
        let own = tx.doc.get(id).filter(|n| self.is_home && same(n)).map(|n| n.id);
        let twin = |node: &Node| {
            tx.doc.nodes().find(|n| n.kind == node.kind && n.extra.style_kind == node.extra.style_kind && have_one_origin(n, node)).map(|n| n.id)
        };
        let Some(own) = own.or_else(|| twin(node)) else { return false };
        self.map.insert(id, own);
        if from.children(id).is_empty() {
            return true;
        }
        if self.is_home && own == id {
            for inner in from.subtree(id) {
                self.map.insert(inner, inner);
            }
            return true;
        }
        if node.extra.source.is_some() {
            // Copies of a library name their layers alike.
            let parts: Vec<_> = from.subtree(id).into_iter().filter_map(|id| from.get(id)).filter(|n| n.component().is_some()).collect();
            let found: Option<Vec<_>> = parts.iter().map(|part| Some((part.id, twin(part)?))).collect();
            let is_whole = found.is_some();
            match found {
                Some(found) => self.map.extend(found),
                None => _ = self.map.remove(&id),
            }
            return is_whole;
        }
        // Another copy of the component: its layers are found by their place in it.
        let (theirs, ours) = (from.subtree(id), tx.doc.subtree(own));
        if theirs.len() != ours.len() {
            self.map.remove(&id);
            return false;
        }
        let step = |doc: &Document, id: Id| doc.get(id).map_or(id, |n| n.step());
        self.steps.extend(theirs.iter().zip(&ours).map(|(a, b)| (step(from, *a), step(tx.doc, *b))));
        self.map.extend(theirs.into_iter().zip(ours));
        true
    }

    fn insert(&mut self, tx: &mut Tx, clip: &mut Opened, top: Id, parent: Id, index: Option<usize>, moved: Option<Affine>) -> Result<Id> {
        let mut old = std::mem::take(&mut clip.document.blobs);
        let mut blobs = std::mem::take(&mut tx.doc.blobs);
        let mut copies: Vec<Node> = clip
            .document
            .subtree(top)
            .into_iter()
            .filter_map(|id| clip.document.get(id).cloned())
            .map(|node| clip.origin.carry(&node, &mut old, tx.origin, &mut blobs, self))
            .collect();
        clip.document.blobs = old;
        tx.doc.blobs = blobs;
        crate::edit::renumber(copies.iter_mut(), &self.props);
        for node in &mut copies {
            crate::board::relink(node, |id| self.map.get(&id).copied())?;
        }
        let mut made = None;
        for mut node in copies {
            if made.is_none() {
                made = Some(node.id);
                node.parent = parent;
                node.order = index.map_or_else(|| "".into(), |i| tx.doc.order_at(parent, i, None));
                if let Some(by) = moved {
                    node.transform = Matrix::from_affine(by * node.transform.affine());
                }
            }
            if moved.is_some() && node.component().is_some() {
                // A pasted main component is another one than the original.
                let mut own = Component::clone(node.component().unwrap_or(&Arc::default()));
                own.key = "".into();
                let extra = node.extra_mut();
                (extra.component, extra.source) = (Some(Arc::new(own)), None);
            }
            tx.insert_copy(node)?;
        }
        made.ok_or_else(|| "the clipboard holds no layers".into())
    }
}

impl Translate for Paster {
    fn prepare(&mut self, record: &mut Fields, blobs: &Blobs) {
        self.pictures.collect(record, blobs);
    }

    fn node(&mut self, id: Id) -> Id {
        match self.map.get(&id) {
            Some(own) => *own,
            None if self.is_home => id,
            // It would point at an unrelated layer here.
            None => Id::NONE,
        }
    }

    fn step(&mut self, id: Id) -> Id {
        self.steps.get(&id).copied().unwrap_or(id)
    }

    fn target(&mut self, to: &VarRef) -> Option<VarRef> {
        let VarRef::Key(key) = to else { return None };
        self.map.get(self.keys.get(key)?).copied().map(VarRef::Id)
    }
}

/// Whether two components, styles or variables were published as one.
fn have_one_origin(a: &Node, b: &Node) -> bool {
    let source = |n: &Node| n.extra.source.as_ref().map(|s| (s.library.clone(), s.id));
    let is_same = |a: Option<Text>, b| a.is_some() && a == b;
    is_same(key_of(a), key_of(b)) || (source(a).is_some() && source(a) == source(b))
}

/// The key a published component, style or variable has in every document.
fn key_of(node: &Node) -> Option<Text> {
    let extra = &node.extra;
    let variable = extra.variable.as_ref().map(|v| v.key.clone()).or_else(|| extra.variable_set.as_ref().map(|s| s.key.clone()));
    variable.or_else(|| extra.component.as_ref().map(|c| c.key.clone())).filter(|k| !k.is_empty())
}

#[cfg(test)]
mod tests;
