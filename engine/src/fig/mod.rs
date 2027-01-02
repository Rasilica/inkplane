//! Opening and saving `.fig` files.
//!
//! What this engine does not understand is written back as it was read: the schema chunk, fields
//! of the message, fields of each node, blobs and archive entries. A node nobody edited keeps
//! its original bytes.

pub mod archive;
mod container;
pub(crate) mod letters;
mod motion;
mod translate;

use crate::{
    blobs::Blobs,
    doc::Document,
    fields,
    id::Id,
    kiwi::{self, ByteWriter, Decoder, Fields, Schema, Value},
    node::{Kind, Node, Raw, Text, VarRef},
};
pub use archive::Source;
pub(crate) use translate::{Same, Translate, translate};
use archive::Archive;
use container::Container;
use rustc_hash::FxHashMap;
use std::{
    io::Write,
    ops::Range,
    sync::{Arc, Mutex},
};

/// Schema and header for documents that were not opened from a file.
const TEMPLATE: &[u8] = include_bytes!("../../assets/template.fig-kiwi");

/// Everything about the opened file that is not a node.
pub struct Origin {
    container: Container,
    /// Made by FigJam or Figma Slides, whose layers are of other kinds.
    pub is_board: bool,
    pub schema: Schema,
    /// The message without its nodes and blobs.
    message: Fields,
    /// Nodes in the order the file had them, as they were read.
    sequence: Vec<Arc<Node>>,
    /// Where entries that are not the canvas come from. The first archive that has one wins.
    archives: Vec<Archive>,
    added: Mutex<FxHashMap<Text, Arc<[u8]>>>,
}

pub struct Opened {
    pub document: Document,
    pub origin: Origin,
    /// Layers whose parent was missing, now on the first page.
    pub repaired: Vec<Id>,
}

/// Notes the blobs that are still referred to.
#[derive(Default)]
struct Used(rustc_hash::FxHashSet<u32>);

impl Translate for Used {
    fn blob(&mut self, at: u32) -> u32 {
        self.0.insert(at);
        at
    }
}

fn kiwi_error(error: impl std::fmt::Display) -> String {
    format!("cannot decode the document: {error}")
}

pub fn open(source: Arc<dyn Source>) -> Result<Opened, String> {
    let archive = Archive::open(source)?;
    let mut opened = open_canvas(&archive.canvas()?)?;
    opened.origin.archives = vec![archive];
    Ok(opened)
}

/// Open a file saved with [`Contents::Changes`] on top of the file it was made from.
pub fn open_over(source: Arc<dyn Source>, base: Arc<dyn Source>) -> Result<Opened, String> {
    let mut opened = open(source)?;
    opened.origin.archives.push(Archive::open(base)?);
    Ok(opened)
}

/// What a saved file holds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Contents {
    Everything,
    /// All but the pictures the file opened with, which can be hundreds of megabytes.
    Changes,
}

/// Open a bare `canvas.fig` without its archive.
pub fn open_canvas(canvas: &[u8]) -> Result<Opened, String> {
    read_canvas(canvas, false)
}

/// Read a canvas from the clipboard, which may lack the document and page around its layers.
pub fn open_clip(canvas: &[u8]) -> Result<Opened, String> {
    read_canvas(canvas, true)
}

fn read_canvas(canvas: &[u8], is_part: bool) -> Result<Opened, String> {
    let (mut container, bytes) = container::read(canvas)?;
    let is_board = container::leave_board(&mut container);
    let schema = Schema::read(&container::inflate_schema(&container.schema)?).map_err(kiwi_error)?;
    let most = (canvas.len() as u64).saturating_mul(256) + (1 << 20);
    let message = read_message(&bytes, &schema, most).map_err(kiwi_error)?;
    drop(bytes);
    assemble(Origin { container, is_board, schema, message: Fields::new(), sequence: Vec::new(), archives: Vec::new(), added: Mutex::default() }, message, is_part)
}

/// A document from records that another program wrote like those of a `.fig` file, of which only
/// what the schema of a new document knows is left.
pub(crate) fn open_records(records: Vec<Fields>, blobs: Vec<Vec<u8>>) -> Result<Opened, String> {
    let origin = Origin::blank();
    let (mut all, mut at) = (Vec::new(), Vec::with_capacity(records.len()));
    for record in records {
        let start = all.len();
        let fitted = origin.schema.fit_message("NodeChange", record);
        all.extend(kiwi::encode_message("NodeChange", &fitted, &origin.schema).map_err(kiwi_error)?);
        at.push(start..all.len());
    }
    let rest = origin.message.clone();
    assemble(origin, Message { records: at, all: all.into(), blobs: Blobs::new(blobs), rest }, true)
}

fn assemble(origin: Origin, message: Message, is_part: bool) -> Result<Opened, String> {
    let Message { records, all, mut blobs, rest } = message;
    let schema = &origin.schema;
    let entry = *schema.field("Message", "nodeChanges")?;
    let mut nodes = Vec::with_capacity(records.len());
    for range in records {
        let raw = Raw::part(&all, range);
        let Value::Object(fields) = Decoder::new(raw.bytes(), schema).entry(&entry).map_err(kiwi_error)? else { continue };
        let removed = fields.get("phase").and_then(fields::name) == Some("REMOVED");
        if !removed {
            nodes.push(read_node(&fields, Some(raw), &blobs));
        }
    }
    if is_part && !nodes.iter().any(|n| n.kind == Kind::Document) {
        nodes.push(Node { id: Id::ROOT, ..Node::new(Kind::Document, "Document") });
    }
    if is_part && !nodes.iter().any(|n| n.kind == Kind::Page && !n.extra.page.as_ref().is_some_and(|p| p.internal)) {
        nodes.push(Node { id: Id::new(0, u32::MAX - 1), parent: Id::ROOT, ..Node::new(Kind::Page, "Clipboard") });
    }
    motion::take(&mut nodes, schema, &mut blobs);
    let nodes: Vec<Arc<Node>> = nodes.into_iter().map(Arc::new).collect();
    let (document, repaired) = Document::from_nodes(nodes.clone(), blobs)?;
    let origin = Origin { message: rest, sequence: nodes, ..origin };
    Ok(Opened { document, origin, repaired })
}

/// The parts of a message.
struct Message {
    /// Where each node lies in `all`.
    records: Vec<Range<usize>>,
    all: Arc<[u8]>,
    blobs: Blobs,
    rest: Fields,
}

/// Take a message apart without decoding its nodes, which together take many times its size.
fn read_message(bytes: &[u8], schema: &Schema, most: u64) -> Result<Message, String> {
    let mut read = Decoder::within(bytes, schema, most);
    let (mut records, mut all, mut blobs, mut rest) = (None, 0..0, Vec::new(), Fields::new());
    while let Some(field) = read.next("Message")? {
        match field.name {
            "nodeChanges" => {
                let count = read.input.read_var_uint()? as usize;
                let first = read.input.pos();
                let mut found = Vec::with_capacity(count.min(read.input.remaining()));
                for _ in 0..count {
                    let start = read.input.pos();
                    read.skip(field)?;
                    found.push(start - first..read.input.pos() - first);
                }
                all = first..read.input.pos();
                records = Some(found);
            }
            "blobs" => {
                let count = read.input.read_var_uint()? as usize;
                blobs = Vec::with_capacity(count.min(read.input.remaining()));
                for _ in 0..count {
                    let Value::Object(mut blob) = read.entry(field)? else { return Err("a blob is damaged".into()) };
                    blobs.push(if let Some(Value::Bytes(bytes)) = blob.shift_remove("bytes") { bytes } else { Vec::new() });
                }
            }
            name => {
                rest.insert(name, read.value(field)?);
            }
        }
    }
    Ok(Message { records: records.ok_or("it has no nodes")?, all: bytes[all].into(), blobs: Blobs::new(blobs), rest })
}

fn read_node(fields: &Fields, raw: Option<Raw>, blobs: &Blobs) -> Node {
    // `type` decides defaults the other fields refine.
    let mut first = Fields::new();
    for key in ["guid", "type"] {
        if let Some(value) = fields.get(key) {
            first.insert(key, value.clone());
        }
    }
    let mut node = Node::default();
    fields::apply(&mut node, &first, blobs);
    fields::apply(&mut node, fields, blobs);
    node.raw = raw;
    node
}

impl Origin {
    /// For a new document.
    pub fn blank() -> Self {
        let opened = open_canvas(TEMPLATE).expect("the embedded template is valid");
        Self { sequence: Vec::new(), ..opened.origin }
    }

    pub fn image(&self, hash: &str) -> Option<Arc<[u8]>> {
        if let Some(found) = self.added.lock().ok()?.get(hash) {
            return Some(found.clone());
        }
        self.archives.iter().find_map(|a| a.image(hash)).map(Into::into)
    }

    /// Store image bytes once and return the hash paints refer to.
    pub fn add_image(&self, bytes: &[u8]) -> Text {
        use sha1::{Digest, Sha1};
        use std::fmt::Write;
        let mut hash = String::with_capacity(40);
        for byte in Sha1::digest(bytes) {
            let _ = write!(hash, "{byte:02x}");
        }
        let hash = Text::from(hash);
        if let Ok(mut added) = self.added.lock() {
            added.entry(hash.clone()).or_insert_with(|| bytes.into());
        }
        hash
    }

    /// Size of the pictures that came after the file was opened.
    pub fn added_bytes(&self) -> u64 {
        self.added.lock().map_or(0, |added| added.values().map(|b| b.len() as u64).sum())
    }

    pub fn image_names(&self) -> Vec<String> {
        self.archives.iter().flat_map(Archive::image_names).collect()
    }

    /// Decode a node's original record.
    pub fn raw_fields(&self, raw: &Raw) -> Option<Fields> {
        match kiwi::decode_message("NodeChange", raw.bytes(), &self.schema).ok()? {
            Value::Object(fields) => Some(fields),
            _ => None,
        }
    }

    /// A node's record: the original one with the edited fields replaced.
    pub fn record(&self, node: &Node, blobs: &mut Blobs) -> Fields {
        let raw = self.raw_of(node);
        let before = raw.as_ref().map_or_else(Node::default, |fields| {
            let mut before = read_node(fields, None, blobs);
            before.raw = node.raw.clone();
            before
        });
        let changed = fields::diff(&before, node, raw.as_ref(), blobs);
        let is_new = raw.is_none();
        let mut out = raw.unwrap_or_default();
        if is_new {
            out.insert("phase", Value::Enum("CREATED"));
        } else if !changed.is_empty() {
            drop_stale(&mut out, &changed);
        }
        fields::lay_over(&mut out, &changed);
        out
    }

    /// A node from a complete record.
    pub(crate) fn node(&self, record: &Fields, blobs: &Blobs) -> Node {
        let raw = kiwi::encode_message("NodeChange", &Value::Object(record.clone()), &self.schema).ok();
        read_node(record, raw.map(Raw::from), blobs)
    }

    /// A node with some fields replaced.
    pub(crate) fn patched(&self, node: &Node, set: &Fields, blobs: &mut Blobs) -> Node {
        if !set.keys().any(|key| fields::LISTS.contains(&key)) {
            let mut out = node.clone();
            fields::apply(&mut out, set, blobs);
            return out;
        }
        // Entries of these lists refer to the record, so both are written anew.
        let mut record = self.record(node, blobs);
        drop_stale(&mut record, set);
        fields::lay_over(&mut record, set);
        self.node(&record, blobs)
    }

    /// The original record of a node, if it has one.
    pub(crate) fn raw_of(&self, node: &Node) -> Option<Fields> {
        node.raw.as_ref().and_then(|raw| self.raw_fields(raw))
    }

    /// A node as another document stores it, with the fields this program does not know. `ids`
    /// says what its references become there; blobs are taken along.
    pub(crate) fn carry(&self, node: &Node, blobs: &mut Blobs, to: &Self, into: &mut Blobs, ids: &mut impl Translate) -> Node {
        struct Moving<'a, T> {
            ids: &'a mut T,
            from: &'a Blobs,
            into: &'a mut Blobs,
        }
        impl<T: Translate> Translate for Moving<'_, T> {
            fn node(&mut self, id: Id) -> Id {
                self.ids.node(id)
            }
            fn step(&mut self, id: Id) -> Id {
                self.ids.step(id)
            }
            fn blob(&mut self, at: u32) -> u32 {
                self.from.get(at).map_or(at, |bytes| self.into.put(bytes))
            }
            fn picture(&mut self, hash: &[u8]) {
                self.ids.picture(hash);
            }
            fn target(&mut self, to: &VarRef) -> Option<VarRef> {
                self.ids.target(to)
            }
        }
        let mut record = self.record(node, blobs);
        // Whoever reads the copy lays its letters out.
        record.shift_remove("derivedTextData");
        ids.prepare(&mut record, blobs);
        let mut value = Value::Object(record);
        translate(&mut value, &mut Moving { ids: &mut *ids, from: blobs, into: &mut *into });
        let Value::Object(mut fields) = value else { return node.clone() };
        ids.finish(&mut fields, into);
        to.node(&fields, into)
    }

    fn message(&self, document: &mut Document, sequence: &[Arc<Node>], header: Fields) -> Result<Vec<u8>, String> {
        // Each node with whether it is as it was read, so that its record is too.
        let known = sequence.iter().filter_map(|first| document.get(first.id).map(|now| (first.id, Arc::ptr_eq(first, now))));
        let mut order: Vec<(Id, bool)> = known.collect();
        let known: rustc_hash::FxHashSet<Id> = order.iter().map(|(id, _)| *id).collect();
        order.extend(document.subtree(Id::ROOT).into_iter().filter(|id| !known.contains(id)).map(|id| (id, false)));

        let plan = motion::Plan::of(document, self);
        let number = |name: &str| self.schema.field("Message", name).map(|f| f.number);
        let head = kiwi::encode_message("Message", &Value::Object(header), &self.schema);
        let mut head = head.map_err(kiwi_error)?;
        // A message ends with a zero field number. The lists are appended before it.
        head.pop();
        let mut out = ByteWriter::after(head);
        out.write_var_uint(number("nodeChanges")?);
        out.write_var_uint((order.len() + plan.records.len()) as u32);
        let mut blobs = std::mem::take(&mut document.blobs);
        let mut used = Used::default();
        let written = order.iter().try_for_each(|(id, is_untouched)| {
            let node = document.need(*id)?;
            let is_planned = plan.concerns(*id);
            if let Some(raw) = node.raw.as_ref().filter(|_| *is_untouched && !is_planned) {
                out.write(raw.bytes());
                return Ok(());
            }
            let mut record = Value::Object(if is_planned { plan.record(self, node, &mut blobs)? } else { self.record(node, &mut blobs) });
            if blobs.has_new() {
                translate(&mut record, &mut used);
            }
            out.write(&kiwi::encode_message("NodeChange", &record, &self.schema).map_err(kiwi_error)?);
            Ok::<_, String>(())
        });
        document.blobs = blobs;
        written?;
        for record in plan.records {
            out.write(&kiwi::encode_message("NodeChange", &Value::Object(record), &self.schema).map_err(kiwi_error)?);
        }
        out.write_var_uint(number("blobs")?);
        out.write_var_uint(document.blobs.len() as u32);
        for (at, blob) in (0..).zip(document.blobs.iter()) {
            // Numbers must stay, but what edits have replaced since is not needed.
            let is_needed = !document.blobs.is_new(at) || used.0.contains(&at);
            out.write_byte_array(if is_needed { blob } else { &[] });
        }
        out.write_byte(0);
        Ok(out.into_bytes())
    }

    /// Write the canvas alone.
    pub fn canvas(&self, document: &mut Document) -> Result<Vec<u8>, String> {
        let message = self.message(document, &self.sequence, self.message.clone())?;
        container::write(&self.container, &message, &self.container.trailing)
    }

    /// Copy only the chosen layers and their dependencies. File metadata and extra chunks stay private.
    pub(crate) fn clipboard_canvas(&self, document: &mut Document) -> Result<Vec<u8>, String> {
        let header = [("type", Value::Enum("NODE_CHANGES"))].into_iter().collect();
        let message = self.message(document, &[], header)?;
        container::write(&self.container, &message, &[])
    }

    /// Write a complete file in one pass. `thumbnail` replaces the stored preview.
    pub fn save<W: Write>(
        &self,
        document: &mut Document,
        thumbnail: Option<Vec<u8>>,
        contents: Contents,
        out: W,
    ) -> Result<W, String> {
        let name = self.archives.last().map_or("canvas.fig", |a| &a.canvas_name).to_owned();
        let mut entries: Vec<(String, Arc<[u8]>)> = vec![(name, self.canvas(document)?.into())];
        if let Some(png) = thumbnail {
            entries.push(("thumbnail.png".into(), png.into()));
        }
        if self.archives.is_empty() {
            let meta = br#"{"client_meta":{"background_color":{"r":0.96,"g":0.96,"b":0.96,"a":1}},"file_name":"Untitled","developer_related_links":[]}"#;
            entries.push(("meta.json".into(), meta.as_slice().into()));
        }
        let mut added: Vec<_> = self.added.lock().map_err(|e| e.to_string())?.clone().into_iter().collect();
        added.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        entries.extend(added.into_iter().map(|(hash, bytes)| (format!("images/{hash}"), bytes)));
        let old = match contents {
            Contents::Everything => &self.archives[..],
            Contents::Changes => &self.archives[..self.archives.len().saturating_sub(1)],
        };
        archive::write(out, old, &entries)
    }
}

/// Remove caches the edit made wrong, so readers compute them again.
fn drop_stale(record: &mut Fields, changed: &Fields) {
    let text = ["textData", "fontName", "fontSize", "lineHeight", "letterSpacing", "size", "textCase"];
    if text.iter().any(|key| changed.contains_key(key)) {
        record.shift_remove("derivedTextData");
    }
    let shape = ["size", "vectorData", "cornerRadius", "cornerSmoothing", "count", "starInnerScale", "arcData"];
    if shape.iter().any(|key| changed.contains_key(key)) && !changed.contains_key("fillGeometry") {
        record.shift_remove("fillGeometry");
        record.shift_remove("strokeGeometry");
    }
    let stroke = ["strokeWeight", "strokeAlign", "strokeCap", "strokeJoin", "dashPattern"];
    if stroke.iter().any(|key| changed.contains_key(key)) {
        record.shift_remove("strokeGeometry");
    }
}

/// Whether the engine lists this node as a layer or page in the editor.
pub fn is_layer(node: &Node) -> bool {
    !matches!(node.kind, Kind::Document | Kind::Variable | Kind::VariableSet)
}

#[test]
fn copying_a_layer_does_not_disclose_the_source_file_envelope() {
    use base64::{Engine as _, prelude::BASE64_STANDARD};
    use serde_json::json;
    let mut s = crate::api::session_for_tests();
    let id = s.call("create_node", &json!({"type": "RECTANGLE", "name": "selected"})).unwrap()["id"].clone();
    s.call("create_node", &json!({"type": "RECTANGLE", "name": "unselected"})).unwrap();
    let mut source = Origin::blank();
    source.message.insert("pasteFileKey", Value::Str("private-file-marker".into()));
    source.container.trailing.push(b"private-extension-marker".to_vec());
    s.ed.origin = Arc::new(source);
    let mut saved = crate::api::tests_round::reopened(&mut s);
    let private = |origin: &Origin| (
        origin.message.get("pasteFileKey").and_then(Value::as_str) == Some("private-file-marker"),
        origin.container.trailing.iter().any(|extra| extra == b"private-extension-marker"),
    );
    assert_eq!(private(&saved.ed.origin), (true, true), "a normal file save is lossless");
    let answer = saved.call("copy_nodes", &json!({"id": id})).unwrap();
    let html = answer["html"].as_str().unwrap();
    let body = html.split_once("(figma)").unwrap().1.split_once("(/figma)").unwrap().0;
    let clip = open_clip(&BASE64_STANDARD.decode(body).unwrap()).unwrap();
    assert_eq!(private(&clip.origin), (false, false));
    assert!(clip.origin.container.trailing.is_empty());
    assert_eq!(clip.origin.message.keys().collect::<Vec<_>>(), ["type"]);
    assert_eq!(clip.origin.message.get("type"), Some(&Value::Enum("NODE_CHANGES")));
    assert!(clip.document.nodes().any(|n| n.name.as_ref() == "selected"));
    assert!(!clip.document.nodes().any(|n| n.name.as_ref() == "unselected"));
    assert_eq!(private(&saved.ed.origin), (true, true), "copying must not mutate the opened file");
}
