//! Files of other programs as new layers.

use super::{args::Args, create::{self, Made}, ids, session::Session, value::*};
use crate::{
    clipboard,
    doc::Result,
    edit::Tx,
    id::Id,
    node::Kind,
    import::{drawing::{self, Drawing}, drawio, html, lottie, mermaid, pen, pixso, sketch},
    text::Fonts,
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use kurbo::Rect;
use serde_json::{Value, json};

/// Width of the window a web page is laid out for.
const SCREEN: f32 = 1440.0;

/// The kinds of diagram a Mermaid text can begin with.
fn is_mermaid(text: &str) -> bool {
    let kinds = ["graph", "flowchart", "sequenceDiagram", "classDiagram", "stateDiagram", "erDiagram", "mindmap", "pie", "gantt", "journey", "gitGraph", "timeline", "quadrantChart", "C4Context"];
    // Its own front matter gives a title or settings, and comments begin with `%%`.
    let body = crate::spec::body(text);
    let first = body.lines().map(str::trim).find(|line| !line.is_empty() && !line.starts_with("%%")).unwrap_or_default();
    let word = first.split([' ', '-', ';', '\t']).next().unwrap_or_default();
    kinds.contains(&word) && first.split_whitespace().count() <= 6
}

/// The text of a file with JSX, which a web page cannot begin like.
fn as_jsx(bytes: &[u8]) -> Option<&str> {
    std::str::from_utf8(bytes).ok().filter(|text| crate::jsx::is_jsx(text))
}

/// The text of a Markdown file, which no other format looks like.
fn as_markdown(bytes: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(bytes).ok()?.trim_start_matches('\u{feff}');
    let is_other = text.trim_start().starts_with(['{', '<']) || bytes.starts_with(b"PK") || is_mermaid(text);
    (!is_other && !text.trim().is_empty()).then_some(text)
}

/// Read a file by what is in it. Diagrams are one picture, the others are whole documents.
fn read(bytes: &[u8], width: f32) -> Result<(Drawing, bool)> {
    if bytes.starts_with(b"PK") {
        let zip = drawing::archive(bytes)?;
        if lottie::is_archive(&zip) {
            return Ok((lottie::from_archive(zip)?, false));
        }
        return Ok((sketch::from_archive(zip)?, false));
    }
    if bytes.starts_with(b"\x89PNG") {
        return Ok((drawio::read(bytes)?, true));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "this kind of file is not known")?;
    if html::is_archive(text) {
        return Ok((html::read(text, width)?, false));
    }
    match text.trim_start_matches('\u{feff}').trim_start().chars().next() {
        Some('{') => Ok((if lottie::is_animation(text) { lottie::read(bytes)? } else { pen::read(bytes)? }, false)),
        Some('<') if drawio::is_diagram(text) => Ok((drawio::read(bytes)?, true)),
        Some('<') => Ok((html::read(text, width)?, false)),
        _ => Ok((mermaid::read(text)?, true)),
    }
}

pub fn command(tx: &mut Tx, args: Args, page: Id) -> Result<Value> {
    let bytes = match args.maybe_text("text")? {
        Some(text) => text.as_bytes().to_vec(),
        None => BASE64_STANDARD.decode(args.text("data")?.trim()).map_err(|e| format!("data is not base64: {e}"))?,
    };
    file(tx, &bytes, args, page)
}

/// Endings of files that [`Session::import`] reads. Pictures that hold a diagram have two.
/// Lottie animations also come as `.json`, which only their content tells from a document.
pub const ENDINGS: [&str; 16] = ["sketch", "pen", "pix", "lottie", "drawio", "dio", "drawio.svg", "drawio.png", "mmd", "mermaid", "html", "mhtml", "mht", "jsx", "md", "markdown"];

impl Session {
    /// A new document with what is in a file of another program, and what could not be kept.
    pub fn from_file(bytes: &[u8], name: &str, fonts: Fonts) -> Result<(Self, Value)> {
        if pixso::is_archive(bytes) {
            let pixso::Design { opened, pictures, skipped } = pixso::read(bytes)?;
            pictures.iter().for_each(|bytes| _ = opened.origin.add_image(bytes));
            return Ok((Self::new(opened, fonts), counted(skipped)));
        }
        let mut session = Self::blank(fonts);
        let out = session.import(bytes, &json!({"pages": true, "name": name}))?;
        session.ed.doc.forget();
        Ok((session, out["skipped"].clone()))
    }

    /// Read a file into the document, with the arguments of `import_file` but its data.
    pub fn import(&mut self, bytes: &[u8], params: &Value) -> Result<Value> {
        let args = object(params, "the arguments")?;
        let page = self.page;
        self.extend("import_file", |tx| file(tx, bytes, Args(args), page))
    }
}

fn file(tx: &mut Tx, bytes: &[u8], args: Args, page: Id) -> Result<Value> {
    if let Some(text) = as_markdown(bytes).filter(|text| !html::is_archive(text)) {
        return markdown(tx, text, args, page);
    }
    if let Some(text) = as_jsx(bytes) {
        return crate::jsx::create(tx, text, args, page);
    }
    if pixso::is_archive(bytes) {
        return document(tx, pixso::read(bytes)?, args, page);
    }
    let width = args.get("width").map_or(Ok(SCREEN), |v| positive(v, "width"))?;
    let (drawing, is_diagram) = read(bytes, width)?;
    place(tx, drawing, is_diagram, args, page)
}

fn markdown(tx: &mut Tx, text: &str, args: Args, page: Id) -> Result<Value> {
    let mut given = args.0.clone();
    if args.flag("pages")? {
        // The name is that of the file, and the spec has its heading.
        given.shift_remove("name");
    }
    let out = crate::spec::new(tx, text, Args(&given), page)?;
    let missing = out["missing"].as_array().map_or(0, Vec::len);
    let skipped = if missing > 0 { json!({"reference": missing}) } else { json!({}) };
    Ok(json!({"layers": out["blocks"], "skipped": skipped, "ids": [out["id"]], "tokens": out["tokens"]}))
}

fn counted(skipped: Vec<(String, usize)>) -> Value {
    Value::Object(skipped.into_iter().map(|(what, count)| (what, count.into())).collect())
}

/// Put the pages of another document into this one, or their layers under one parent.
fn document(tx: &mut Tx, read: pixso::Design, args: Args, page: Id) -> Result<Value> {
    let pixso::Design { mut opened, pictures, skipped } = read;
    let pages: Vec<_> = opened.document.pages().filter(|p| p.extra.page.as_ref().is_none_or(|info| !info.internal)).cloned().collect();
    if pages.iter().all(|p| opened.document.children(p.id).is_empty()) {
        return Err("there is nothing to show in this file".into());
    }
    let as_pages = args.get("pages").map_or(Ok(pages.len() > 1), |v| flag(v, "pages"))?;
    let parent = args.maybe_layer(tx, "parent")?.unwrap_or(page);
    let mut homes = Vec::new();
    if as_pages {
        let titles: Vec<&str> = pages.iter().map(|p| &*p.name).collect();
        homes = self::homes(tx, page, &titles, false)?;
        for (from, to) in pages.iter().zip(&homes) {
            tx.update(*to, |n| n.extra_mut().page = from.extra.page.clone())?;
        }
    }
    pictures.iter().for_each(|bytes| _ = tx.origin.add_image(bytes));
    let count = opened.document.nodes().filter(|n| !matches!(n.kind, Kind::Page | Kind::Document)).count();
    let to = pages.iter().map(|p| p.id).zip(homes.iter().copied()).collect();
    let ids = clipboard::adopt(tx, &mut opened, clipboard::Place { parent, index: None, center: None }, to)?;
    if !as_pages && args.get("x").or(args.get("y")).is_some() {
        let at = |key: &str| args.maybe_number(key).map(|v| f64::from(v.unwrap_or(0.0)));
        move_to(tx, &ids, [at("x")?, at("y")?])?;
    }
    let mut out = json!({"layers": count, "skipped": counted(skipped)});
    if as_pages {
        out["pages"] = homes.iter().map(Id::to_string).collect();
    } else {
        out["ids"] = ids.iter().map(|id| ids::show(tx.scene, *id)).collect();
    }
    Ok(out)
}

/// Put what was read into the document.
pub fn place(tx: &mut Tx, mut drawing: Drawing, is_diagram: bool, args: Args, page: Id) -> Result<Value> {
    let name = args.maybe_text("name")?.unwrap_or("Diagram").to_owned();
    let as_pages = args.get("pages").map_or(Ok(drawing.pages.len() > 1), |v| flag(v, "pages"))?;
    let parent = args.maybe_layer(tx, "parent")?.unwrap_or(page);
    let mut maker = Maker { made: Made { most: drawing::MOST, ..Made::default() }, pictures: Object::new() };
    for (key, bytes) in std::mem::take(&mut drawing.pictures) {
        maker.pictures.insert(key, tx.origin.add_image(&bytes).to_string().into());
    }
    let titles: Vec<&str> = drawing.pages.iter().map(|(title, _)| title.as_str()).collect();
    let homes = if as_pages { homes(tx, page, &titles, drawing.has_parts)? } else { Vec::new() };
    let mut ids = Vec::new();
    for (index, (_, layers)) in std::mem::take(&mut drawing.pages).into_iter().enumerate() {
        let home = homes.get(index).copied().unwrap_or(parent);
        let mut made = maker.layers(tx, layers, home, &mut drawing);
        if is_diagram && !as_pages && !made.is_empty() {
            // Texts have no size until they are laid out.
            tx.settle()?;
            let frame = tx.frame(&made)?;
            tx.update(frame, |n| n.name = name.as_str().into())?;
            made = vec![frame];
        }
        ids.extend(made);
    }
    if ids.is_empty() {
        return Err("there is nothing to show in this file".into());
    }
    maker.made.finish(tx)?;
    if let Some(parts) = homes.first().filter(|_| drawing.has_parts) {
        tx.settle()?;
        in_rows(tx, *parts)?;
    }
    if !as_pages && (is_diagram || args.get("x").or(args.get("y")).is_some()) {
        let at = |key: &str| args.maybe_number(key).map(|v| f64::from(v.unwrap_or(0.0)));
        move_to(tx, &ids, [at("x")?, at("y")?])?;
    }
    if maker.made.lost > 0 {
        drawing.skipped.push(("instance override".into(), maker.made.lost));
    }
    let mut out = json!({"layers": maker.made.count, "skipped": counted(drawing.skipped)});
    if as_pages {
        let (parts, rest) = homes.split_at(usize::from(drawing.has_parts));
        out["pages"] = rest.iter().chain(parts).map(Id::to_string).collect();
    } else {
        out["ids"] = ids.iter().map(|id| ids::show(tx.scene, *id)).collect();
    }
    Ok(out)
}

/// Put the top left corner of layers of one parent at a point there.
pub(crate) fn move_to(tx: &mut Tx, ids: &[Id], [x, y]: [f64; 2]) -> Result<()> {
    let mut area: Option<Rect> = None;
    for id in ids {
        let node = tx.doc.need(*id)?;
        let own = node.transform.affine().transform_rect_bbox(node.rect());
        area = Some(area.map_or(own, |area| area.union(own)));
    }
    let Some(area) = area else { return Ok(()) };
    for id in ids {
        tx.update(*id, |n| n.transform = n.transform.moved_to(n.transform.x() + x - area.x0, n.transform.y() + y - area.y0))?;
    }
    Ok(())
}

/// A page for each title. The current one is the first when nothing is on it yet, and a page of
/// components comes after the others.
fn homes(tx: &mut Tx, page: Id, titles: &[&str], has_parts: bool) -> Result<Vec<Id>> {
    let mut free = tx.doc.children(page).is_empty().then_some(page);
    let mut made = Vec::new();
    let shift = usize::from(has_parts).min(titles.len());
    for title in titles[shift..].iter().chain(&titles[..shift]) {
        made.push(match free.take() {
            Some(page) => {
                tx.update(page, |n| n.name = (*title).into())?;
                page
            }
            None => create::page(tx, Some(title), None)?,
        });
    }
    made.rotate_right(shift);
    Ok(made)
}

/// Put the layers of a page beside each other in rows.
fn in_rows(tx: &mut Tx, page: Id) -> Result<()> {
    const GAP: f64 = 80.0;
    const WIDEST: f64 = 2000.0;
    let (mut x, mut y, mut tallest) = (0.0, 0.0, 0.0f64);
    for id in tx.doc.children(page).to_vec() {
        let [width, height] = tx.doc.need(id)?.size.map(f64::from);
        if x > 0.0 && x + width > WIDEST {
            (x, y, tallest) = (0.0, y + tallest + GAP, 0.0);
        }
        tx.update(id, |n| n.transform = n.transform.moved_to(x, y))?;
        (x, tallest) = (x + width + GAP, tallest.max(height));
    }
    Ok(())
}

struct Maker {
    made: Made,
    /// Hashes of the pictures by their names in the file.
    pictures: Object,
}

impl Maker {
    /// Make layers from back to front. One that the document cannot have is left out.
    fn layers(&mut self, tx: &mut Tx, layers: Vec<Value>, parent: Id, drawing: &mut Drawing) -> Vec<Id> {
        let mut ids = Vec::new();
        for mut layer in layers {
            self.paint(&mut layer);
            let before = tx.doc.children(parent).to_vec();
            let made = object(&layer, "a layer").and_then(|layer| create::create(tx, layer, parent, None, &mut self.made));
            match made {
                Ok(id) => ids.push(id),
                Err(error) => {
                    drawing.skip(&format!("layer that cannot be made: {error}"));
                    for id in tx.doc.children(parent).to_vec().into_iter().filter(|id| !before.contains(id)) {
                        // Nothing else to do with a part that is left over.
                        let _ = tx.remove(id);
                    }
                }
            }
        }
        ids
    }

    /// Name the pictures of paints by their hashes, and leave out paints whose picture is missing.
    fn paint(&self, value: &mut Value) {
        match value {
            Value::Array(list) => {
                list.retain(|v| v["type"] != "IMAGE" || v["image"].as_str().is_some_and(|name| self.pictures.contains_key(name)));
                list.iter_mut().for_each(|v| self.paint(v));
            }
            Value::Object(map) => {
                if map.get("type").is_some_and(|v| v == "IMAGE")
                    && let Some(hash) = map.get("image").and_then(Value::as_str).and_then(|name| self.pictures.get(name))
                {
                    map.insert("image".into(), hash.clone());
                }
                map.values_mut().for_each(|v| self.paint(v));
            }
            _ => {}
        }
    }
}
