//! Specs: frames that are written and read as Markdown. The text is not kept beside the layers.
//! It is made from them again, so a word changed on the canvas is changed in the Markdown too.

mod design;
mod look;
mod read;
pub(crate) use read::component;
#[cfg(test)]
mod tests;
mod words;
mod write;
mod yaml;

use crate::{
    api::{self, Args, Object},
    doc::{Document, Result},
    edit::{Editor, Tx},
    id::Id,
    node::*,
    own::Is,
    scene::Scene,
};
use read::Block;
use serde_json::{Value, json};
use write::Writer;

const WIDTH: f32 = 720.0;

/// What marks a frame as a spec. `front` is what stands above its text between two lines of dashes.
pub const SHAPE: Is = Is::Object(&[("design?", Is::Flag), ("front?", Is::Words(100_000))]);

/// What a layer in a spec stands for.
pub const BLOCK: Is = Is::Object(&[
    ("kind", Is::One(&["heading", "text", "list", "code", "raw", "rule", "quote", "label", "table", "picture", "instance", "tokens"])),
    ("level?", Is::Number(1.0, 6.0)),
    ("start?", Is::Number(0.0, 1e9)),
    ("language?", Is::Words(200)),
    ("tone?", Is::One(&["NOTE", "TIP", "IMPORTANT", "WARNING", "CAUTION"])),
    ("align?", Is::List(&Is::One(&["NONE", "LEFT", "CENTER", "RIGHT"]), 200)),
    ("alt?", Is::Words(2000)),
    ("collection?", Is::Words(200)),
]);

/// Front matter and body of a text.
fn split(text: &str) -> (Option<&str>, &str) {
    let text = text.trim_start_matches('\u{feff}');
    let Some(rest) = text.strip_prefix("---").and_then(|r| r.trim_start_matches([' ', '\t', '\r']).strip_prefix('\n')) else { return (None, text) };
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        if matches!(line.trim_end(), "---" | "...") {
            return (Some(&rest[..at]), &rest[at + line.len()..]);
        }
        at += line.len();
    }
    (None, text)
}

/// A text without its front matter.
pub fn body(text: &str) -> &str {
    split(text).1
}

struct Source {
    spec: Value,
    blocks: Vec<Block>,
    report: Object,
}

/// Read a text, and bring variables to what its front matter says when that describes a design.
fn source(tx: &mut Tx, text: &str, width: f32) -> Result<Source> {
    let text = text.replace("\r\n", "\n");
    let (front, body) = split(&text);
    let mut report = Object::new();
    let mut spec = json!({});
    if let Some(front) = front {
        spec["front"] = front.into();
        // The head of an ordinary file may be anything.
        let read = yaml::read(front);
        if read.as_ref().is_ok_and(design::is_design) {
            spec["design"] = true.into();
            report.insert("tokens".into(), design::apply(tx, &read?)?);
        } else if design::SECTIONS.iter().any(|name| front.contains(&format!("{name}:"))) {
            read?;
        }
    }
    let (blocks, missing) = read::read(tx, body, width - 2.0 * look::PADDING)?;
    if !missing.is_empty() {
        report.insert("missing".into(), missing.into());
    }
    Ok(Source { spec, blocks, report })
}

fn first_heading(blocks: &[Block]) -> Option<&str> {
    let is_heading = |b: &&Block| b.layer.get("block").is_some_and(|v| v["kind"] == "heading");
    blocks.iter().find(is_heading).and_then(|b| b.layer.get("characters")?.as_str()).map(str::trim).filter(|t| !t.is_empty())
}

pub fn create(tx: &mut Tx, args: Args, page: Id) -> Result<Value> {
    new(tx, args.text("markdown")?, args, page)
}

/// A new spec from the text of a file, placed as `args` say.
pub fn new(tx: &mut Tx, markdown: &str, args: Args, page: Id) -> Result<Value> {
    let width = args.maybe_number("width")?.unwrap_or(WIDTH).clamp(200.0, 4000.0);
    let parent = args.maybe_layer(tx, "parent")?.unwrap_or(page);
    let mut source = source(tx, markdown, width)?;
    let name = args.maybe_text("name")?.or_else(|| first_heading(&source.blocks)).unwrap_or("Spec").to_owned();
    let place = |key: &str| args.maybe_number(key).map(|v| v.unwrap_or(0.0));
    let children: Vec<Value> = source.blocks.into_iter().map(|b| b.layer.into()).collect();
    let count = children.len();
    let frame = json!({
        "type": "FRAME", "name": name, "x": place("x")?, "y": place("y")?, "width": width, "fills": "#FFFFFF", "spec": source.spec,
        "layoutMode": "VERTICAL", "layoutSizingHorizontal": "FIXED", "layoutSizingVertical": "HUG", "padding": look::PADDING, "itemSpacing": 16, "children": children,
    });
    let id = api::create_layer(tx, frame.as_object().unwrap_or(&Object::new()), parent)?;
    source.report.insert("id".into(), api::show(tx.scene, id).into());
    source.report.insert("blocks".into(), count.into());
    Ok(source.report.into())
}

/// Pairs of equal entries, in order: the longest such row.
fn common(old: &[String], new: &[&str]) -> Vec<(usize, usize)> {
    let start = old.iter().zip(new).take_while(|(a, b)| a.as_str() == **b).count();
    let end = old[start..].iter().rev().zip(new[start..].iter().rev()).take_while(|(a, b)| a.as_str() == **b).count();
    let (a, b) = (&old[start..old.len() - end], &new[start..new.len() - end]);
    let mut out: Vec<_> = (0..start).map(|i| (i, i)).collect();
    // shortcut: beyond this many blocks the middle is made anew, which only costs what was changed on their layers by hand.
    if a.len() * b.len() <= 4_000_000 {
        let mut best = vec![vec![0u32; b.len() + 1]; a.len() + 1];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                best[i][j] = if a[i] == b[j] { best[i + 1][j + 1] + 1 } else { best[i + 1][j].max(best[i][j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < a.len() && j < b.len() {
            if a[i] == b[j] {
                out.push((start + i, start + j));
                (i, j) = (i + 1, j + 1);
            } else if best[i + 1][j] >= best[i][j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    out.extend((0..end).rev().map(|i| (old.len() - 1 - i, new.len() - 1 - i)));
    out
}

/// Give a spec another text. Blocks that say the same keep their layers, with whatever was changed
/// on them.
pub fn replace(tx: &mut Tx, args: Args) -> Result<Value> {
    let id = args.layer(tx, "id")?;
    let node = tx.doc.need(id)?.clone();
    if !node.has_own("spec") {
        return Err("this layer is not a spec; make one with create_spec".into());
    }
    let mut source = source(tx, args.text("markdown")?, node.size[0])?;
    let old_ids = tx.doc.children(id).to_vec();
    let mut writer = Writer { doc: tx.doc, scene: tx.scene, pictures: None, sizes: Vec::new(), omitted: 0 };
    let old: Vec<String> = old_ids.iter().map(|id| writer.block(*id)).collect();
    let new: Vec<&str> = source.blocks.iter().map(|b| b.source.as_str()).collect();
    // Lists of variables are drawn anew, since there may be others by now.
    let is_stale = |at: usize| old[at].starts_with("::tokens");
    let kept: Vec<_> = common(&old, &new).into_iter().filter(|(at, _)| !is_stale(*at)).collect();
    let title = first_heading(&source.blocks).map(str::to_owned);
    let old_title = old_ids.iter().find_map(|id| {
        let node = tx.doc.get(*id)?;
        (node.own("block")?["kind"] == "heading").then(|| node.text().map(|t| t.characters.trim().to_owned()))?
    });
    // Layers that say nothing, such as a drawing, stay behind the one before them.
    let is_silent = |at: usize| old[at].is_empty();
    for (at, old) in old_ids.iter().enumerate() {
        if !is_silent(at) && kept.iter().all(|(k, _)| *k != at) {
            tx.remove(*old)?;
        }
    }
    let mut places = kept.iter().peekable();
    let mut made = 0;
    for (index, block) in source.blocks.iter().enumerate() {
        if places.peek().is_some_and(|(_, new)| *new == index) {
            places.next();
            continue;
        }
        let next = places.peek().map(|(old, _)| old_ids[*old]);
        let count = tx.doc.children(id).len();
        let place = next.and_then(|next| tx.doc.children(id).iter().position(|c| *c == next)).unwrap_or(count);
        let layer = api::create_layer(tx, &block.layer, id)?;
        tx.place(layer, id, place)?;
        made += 1;
    }
    let name = title.filter(|_| old_title.as_deref() == Some(&*node.name));
    let mut outcome = Ok(());
    tx.update(id, |n| {
        outcome = n.set_own("spec", &source.spec);
        if let Some(name) = name {
            n.name = name.into();
        }
    })?;
    outcome?;
    source.report.insert("kept".into(), kept.len().into());
    source.report.insert("made".into(), made.into());
    Ok(source.report.into())
}

impl Writer<'_> {
    /// A layer directly in a spec, where an instance stands for itself and not for its words.
    fn block(&mut self, id: Id) -> String {
        match self.doc.get(id) {
            Some(node) if node.visible && node.kind == Kind::Instance => self.instance(node),
            _ => self.layer(id),
        }
    }
}

fn of_spec(writer: &mut Writer, id: Id, spec: &Value) -> String {
    let blocks: Vec<_> = writer.doc.children(id).iter().map(|id| writer.block(*id)).filter(|text| !text.is_empty()).collect();
    let own = spec["front"].as_str();
    let front = if spec["design"] == true { Some(design::front(writer.doc, own.unwrap_or_default())) } else { own.map(str::to_owned) };
    let head = front.map_or_else(String::new, |front| format!("---\n{front}---\n\n"));
    format!("{head}{}\n", blocks.join("\n\n"))
}

/// Layers as Markdown.
pub fn markdown(ed: &mut Editor, ids: &[Id], pictures: bool) -> Result<Value> {
    let sizes = write::heading_sizes(&ed.doc, &mut ed.scene, ids);
    let origin = ed.origin.clone();
    let mut writer = Writer { doc: &ed.doc, scene: &mut ed.scene, pictures: pictures.then_some(&*origin), sizes, omitted: 0 };
    let mut parts = Vec::new();
    for id in ids {
        let spec = writer.doc.get(*id).and_then(|n| n.own("spec"));
        let text = match &spec {
            Some(spec) => of_spec(&mut writer, *id, spec),
            None => writer.layer(*id) + "\n",
        };
        parts.push(text);
    }
    let omitted = writer.omitted;
    let mut out = json!({"markdown": parts.join("\n")});
    if omitted > 0 {
        out["omitted"] = omitted.into();
    }
    Ok(out)
}

fn design_frame(doc: &Document) -> Option<(Id, Value)> {
    let found = doc.nodes().filter_map(|n| Some((n.id, n.own("spec").filter(|s| s["design"] == true)?)));
    found.min_by_key(|(id, _)| *id)
}

/// The variables and text styles of the document as DESIGN.md, with the text of its spec if there
/// is one.
pub fn design_file(doc: &Document, scene: &mut Scene, name: &str) -> Value {
    let text = match design_frame(doc) {
        Some((id, spec)) => of_spec(&mut Writer { doc, scene, pictures: None, sizes: Vec::new(), omitted: 0 }, id, &spec),
        None => {
            let head = yaml::write(&Object::from_iter([("version".to_owned(), json!("alpha")), ("name".to_owned(), name.into())]), 0);
            format!("---\n{}---\n\n{}", design::front(doc, &head), design::body(doc, name))
        }
    };
    json!({"markdown": text, "omitted": design::left_out(doc)})
}
