//! Notes, shapes, connectors and slides as FigJam and Figma Slides keep them, turned into the
//! layers this editor has for them. Their parts are not layers there: a list of changes to a
//! hidden drawing says how the background (part 0), the text (part 1) and the name of who wrote
//! a note (part 2) look.

use super::{BOARD, CONNECTOR, Connector, Joint, Side, shapes};
use crate::{
    doc::Result,
    edit::Tx,
    fields::{items, lay_over, name_at, num_at, read_id, wire},
    kiwi::{Fields, Value},
    node::*,
};
use kurbo::BezPath;
use serde_json::json;
use std::sync::Arc;

/// Of the text in a shape, when the file says nothing.
const PADDING: f32 = 16.0;

/// Turn every such layer into one that can be shown and edited. Returns how many there were.
pub fn convert(tx: &mut Tx) -> Result<usize> {
    let others: Vec<Arc<Node>> = tx.doc.nodes().filter(|n| n.kind == Kind::Other).cloned().collect();
    let mut found: Vec<(Arc<Node>, Fields)> = others.into_iter().filter_map(|n| Some((n.clone(), tx.origin.raw_of(&n)?))).collect();
    // Slides first, as they hold the rest; lines last, as they need what they join.
    let rank = |kind: Option<&str>| match kind {
        Some("SLIDE") => 0,
        Some("STICKY" | "SHAPE_WITH_TEXT") => 1,
        Some("CONNECTOR") => 2,
        Some("SLIDE_ROW") => 3,
        Some("SLIDE_GRID") => 4,
        _ => 5,
    };
    found.sort_by_key(|(node, raw)| (rank(kind_of(raw)), node.id));
    let mut count = 0;
    for (node, raw) in &found {
        match kind_of(raw) {
            Some("SLIDE") => slide(tx, node, raw)?,
            Some("STICKY") => holder(tx, node, raw, None)?,
            Some("SHAPE_WITH_TEXT") => {
                let name = name_at_top(raw, "shapeWithTextType").unwrap_or("SQUARE");
                holder(tx, node, raw, Some(shapes::NAMES.iter().copied().find(|n| *n == name).unwrap_or("SQUARE")))?;
            }
            Some("CONNECTOR") => connector(tx, node, raw)?,
            // Only what arranged the slides is left of these.
            Some("SLIDE_ROW" | "SLIDE_GRID") if tx.doc.children(node.id).is_empty() => {
                tx.remove(node.id)?;
                continue;
            }
            _ => continue,
        }
        count += 1;
    }
    Ok(count)
}

fn kind_of(raw: &Fields) -> Option<&str> {
    name_at_top(raw, "type")
}

fn name_at_top<'a>(raw: &'a Fields, key: &str) -> Option<&'a str> {
    raw.get(key).and_then(crate::fields::name)
}

/// What the lists say about one part of the hidden drawing.
fn part(raw: &Fields, index: u32) -> Fields {
    let mut out = Fields::new();
    for list in ["nodeGenerationData", "derivedImmutableFrameData"] {
        for entry in raw.get(list).and_then(|v| v.get("overrides")).map(items).unwrap_or_default() {
            let path = entry.get("guidPath").and_then(|p| p.get("guids")).map(items).unwrap_or_default();
            if path.last().and_then(read_id).is_some_and(|id| id.local == index)
                && let Value::Object(fields) = entry
            {
                lay_over(&mut out, fields);
            }
        }
    }
    ["guidPath", "derivedTextData"].iter().for_each(|key| _ = out.shift_remove(key));
    out
}

/// A node of `kind` with these fields and the place of another one.
fn read(tx: &Tx, kind: &'static str, mut fields: Fields, like: &Node) -> Node {
    fields.insert("type", wire(kind));
    let mut node = tx.origin.node(&fields, &tx.doc.blobs);
    (node.id, node.parent, node.order, node.raw) = (like.id, like.parent, like.order.clone(), None);
    node
}

fn slide(tx: &mut Tx, old: &Node, raw: &Fields) -> Result<()> {
    let mut node = read(tx, "FRAME", raw.clone(), old);
    let page = tx.doc.page_of(old.id).ok_or("a slide is on no page")?;
    let place = tx.world(old.id);
    node.clips = true;
    let mut own = json!({});
    if raw.get("isSkippedSlide").and_then(Value::as_bool) == Some(true) {
        own["skipped"] = true.into();
    }
    if let Some(notes) = raw.get("slideSpeakerNotes").and_then(Value::as_str).filter(|n| !n.is_empty()) {
        own["notes"] = notes.chars().take(20_000).collect::<String>().into();
    }
    if own != json!({}) {
        node.set_own("slide", &own)?;
    }
    node.parent = page;
    node.order = tx.doc.order_at(page, usize::MAX, None);
    node.transform = Matrix::from_affine(place);
    tx.replace(node)
}

/// The name below a note, if it is shown.
fn author(tx: &Tx, note: &Node, raw: &Fields) -> Option<Node> {
    let words = part(raw, 2);
    let is_hidden = words.get("visible").and_then(Value::as_bool) == Some(false);
    let mut text = read(tx, "TEXT", words, &Node { parent: note.id, ..Node::default() });
    if is_hidden || text.text().is_none_or(|t| t.characters.trim().is_empty()) {
        return None;
    }
    text.name = "Author".into();
    text.item_mut().absolute = true;
    text.constraints = [Constraint::Min, Constraint::Max];
    Some(text)
}

/// A note, or a shape with a text.
fn holder(tx: &mut Tx, old: &Node, raw: &Fields, shape: Option<&'static str>) -> Result<()> {
    let (back, words) = (part(raw, 0), part(raw, 1));
    let mut look = raw.clone();
    let keep = ["fillPaints", "strokePaints", "strokeWeight", "strokeAlign", "strokeJoin", "cornerRadius", "dashPattern"];
    for (key, value) in back.iter().filter(|(key, _)| keep.contains(key)) {
        look.insert(key, value.clone());
    }
    let mut frame = read(tx, "FRAME", look, old);
    frame.clips = false;
    let own = shape.map_or(json!({"kind": "STICKY"}), |shape| json!({"kind": "SHAPE", "shape": shape}));
    frame.set_own(BOARD, &own)?;
    let at = |key: &str| words.get("transform").and_then(|t| num_at(t, key)).filter(|v| *v > 0.0).unwrap_or(PADDING);
    let (across, down) = (at("m02"), at("m12"));
    let mut text = read(tx, "TEXT", words, &Node { parent: old.id, ..Node::default() });
    let justify = match text.text().map(|t| t.valign) {
        _ if shape.is_some() => Justify::Center,
        Some(AlignV::Center) => Justify::Center,
        Some(AlignV::Bottom) => Justify::Max,
        _ => Justify::Min,
    };
    let down = if justify == Justify::Min { down } else { PADDING };
    let author = if shape.is_none() { author(tx, old, raw) } else { None };
    let below = author.as_ref().map_or(down, |name| (old.size[1] - name.transform.0[5]).max(down));
    frame.stack = Some(Arc::new(Stack {
        axis: Axis::Vertical,
        justify,
        align: Align::Center,
        hug_primary: true,
        padding: [down, across, below, across],
        ..Stack::default()
    }));
    frame.item_mut().min[1] = Some(frame.size[1]);
    text.name = crate::api::title(text.text().map_or("", |t| &t.characters)).into();
    text.transform = Matrix::default();
    text.visible = true;
    text.item_mut().align = SelfAlign::Stretch;
    text.size[0] = (frame.size[0] - across * 2.0).max(1.0);
    if let Some(block) = text.text_mut() {
        block.resize = TextResize::Height;
    }
    tx.replace(frame)?;
    tx.insert(text)?;
    if let Some(name) = author {
        tx.insert(name)?;
    }
    // Its outline is made as for one that was just drawn.
    tx.update(old.id, |n| n.visible = old.visible)?;
    shape.map_or(Ok(()), |name| tx.outline_shape(old.id, name))
}

fn connector(tx: &mut Tx, old: &Node, raw: &Fields) -> Result<()> {
    let (line, words) = (part(raw, 0), part(raw, 1));
    let mut look = raw.clone();
    for (key, value) in line.iter().filter(|(key, _)| !["size", "transform"].contains(key)) {
        look.insert(key, value.clone());
    }
    let mut node = read(tx, "VECTOR", look, old);
    if !matches!(&node.shape, Shape::Vector(net) if net.vertices.len() > 1) {
        // Without a path it runs across its box.
        let mut path = BezPath::new();
        path.move_to((0.0, 0.0));
        path.line_to((f64::from(node.size[0]).max(1.0), node.size[1].into()));
        let place = node.transform.affine();
        node = crate::edit::shaped(node, &path, false)?;
        node.transform = Matrix::from_affine(place);
    }
    node.stroke_mut().align = StrokeAlign::Center;
    let end = |key: &str| {
        let end = raw.get(key)?;
        let node = end.get("endpointNodeID").and_then(read_id)?;
        tx.doc.get(node)?;
        Some(Joint { node, side: name_at(end, "magnet").and_then(Side::read) })
    };
    let cap = |key: &str| name_at_top(raw, key).and_then(Cap::from_wire).unwrap_or_default();
    let way = name_at_top(raw, "connectorLineStyle").and_then(super::way).unwrap_or(super::route::Way::Elbow);
    let mut own = Connector { ends: [end("connectorStart"), end("connectorEnd")], way, caps: [cap("connectorStartCap"), cap("connectorEndCap")], ..Connector::default() };
    let is_labelled = words.get("textData").and_then(|t| t.get("characters")).and_then(Value::as_str).is_some_and(|t| !t.trim().is_empty());
    if is_labelled {
        let mut text = read(tx, "TEXT", words, &Node { parent: old.parent, ..Node::default() });
        text.name = crate::api::title(text.text().map_or("", |t| &t.characters)).into();
        text.transform = old.transform;
        if let Some(block) = text.text_mut() {
            block.resize = TextResize::WidthAndHeight;
        }
        own.label = Some(tx.insert(text)?);
    }
    node.set_own(CONNECTOR, &own.value())?;
    tx.replace(node)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::{Session, session_for_tests},
        fields::{object, vector},
        id::Id,
    };

    fn guid(id: Id) -> Value {
        object([("sessionID", Value::Uint(id.session)), ("localID", Value::Uint(id.local))])
    }

    fn text(words: &str) -> Value {
        object([("characters", Value::Str(words.into()))])
    }

    fn changes(index: u32, more: Vec<(&'static str, Value)>) -> Value {
        let path = object([("guids", Value::Array(vec![guid(Id::new(40_000_000, index))]))]);
        Value::Object(std::iter::once(("guidPath", path)).chain(more).collect())
    }

    fn list(entries: Vec<Value>) -> Value {
        object([("overrides", Value::Array(entries))])
    }

    fn paint(r: f32) -> Value {
        let color = object([("r", Value::Float(r)), ("g", Value::Float(0.0)), ("b", Value::Float(0.0)), ("a", Value::Float(1.0))]);
        Value::Array(vec![object([("type", wire("SOLID")), ("color", color), ("opacity", Value::Float(1.0)), ("visible", Value::Bool(true))])])
    }

    fn place(x: f32, y: f32) -> Value {
        let part = |v: f32| Value::Float(v);
        object([("m00", part(1.0)), ("m01", part(0.0)), ("m02", part(x)), ("m10", part(0.0)), ("m11", part(1.0)), ("m12", part(y))])
    }

    /// Add a layer of a kind this editor does not make.
    fn add(s: &mut Session, id: u32, kind: &'static str, parent: Id, at: [f32; 4], more: Vec<(&'static str, Value)>) -> Id {
        let id = Id::new(90, id);
        let own = [("guid", guid(id)), ("type", wire(kind)), ("name", Value::Str(kind.into())), ("transform", place(at[0], at[1])), ("size", vector(at[2], at[3]))];
        let fields: Fields = own.into_iter().chain(more).collect();
        s.ed.edit("Add", |tx| {
            let mut node = tx.origin.node(&fields, &tx.doc.blobs);
            node.parent = parent;
            assert_eq!(node.kind, Kind::Other);
            tx.insert(node)
        })
        .unwrap()
    }

    #[test]
    fn notes_shapes_and_lines_of_figjam_can_be_edited() {
        let mut s = session_for_tests();
        let page = s.ed.doc.pages().next().unwrap().id;
        let signed = changes(2, vec![("textData", text("Kim")), ("visible", Value::Bool(true)), ("transform", place(20.0, 204.0)), ("size", vector(35.0, 16.0))]);
        let looks = |r: f32, words: &str| list(vec![changes(0, vec![("fillPaints", paint(r))]), changes(1, vec![("fontSize", Value::Float(24.0)), ("textData", text(words))]), signed.clone()]);
        let spots = list(vec![changes(1, vec![("transform", place(20.0, 20.0)), ("size", vector(200.0, 36.0))])]);
        let note = add(&mut s, 1, "STICKY", page, [0.0, 0.0, 240.0, 240.0], vec![("nodeGenerationData", looks(1.0, "Think")), ("derivedImmutableFrameData", spots)]);
        let shape = add(&mut s, 2, "SHAPE_WITH_TEXT", page, [400.0, 40.0, 200.0, 160.0], vec![("shapeWithTextType", wire("DIAMOND")), ("nodeGenerationData", looks(0.5, "Yes?"))]);
        let end = |id: Id, side: &'static str| object([("endpointNodeID", guid(id)), ("magnet", wire(side))]);
        let drawn = list(vec![changes(0, vec![("strokePaints", paint(0.25)), ("strokeWeight", Value::Float(4.0))]), changes(1, vec![("textData", text("so"))])]);
        let more = vec![("connectorStart", end(note, "RIGHT")), ("connectorEnd", end(shape, "AUTO")), ("connectorLineStyle", wire("STRAIGHT")), ("connectorEndCap", wire("ARROW_LINES")), ("nodeGenerationData", drawn)];
        let line = add(&mut s, 3, "CONNECTOR", page, [240.0, 120.0, 160.0, 0.0], more);
        let odd = add(&mut s, 4, "STAMP", page, [0.0; 4], vec![]);
        assert_eq!(s.ed.edit("Convert", convert).unwrap(), 3);
        let mut get = |id: Id| s.call("get_node", &json!({"id": id.to_string(), "depth": 1})).unwrap();
        let (a, b, l) = (get(note), get(shape), get(line));
        assert_eq!((&a["type"], &a["board"]["kind"], &a["fills"][0]["color"], &a["height"], &a["padding"]), (&json!("FRAME"), &json!("STICKY"), &json!("#FF0000"), &json!(240), &json!([20, 20, 36, 20])));
        assert_eq!((&a["children"][1]["characters"], &a["children"][1]["y"], a["children"].as_array().unwrap().len()), (&json!("Kim"), &json!(204), 2));
        assert_eq!(b["children"].as_array().unwrap().len(), 2, "only notes are signed");
        assert_eq!((&a["children"][0]["characters"], &a["children"][0]["width"], &a["children"][0]["fontSize"]), (&json!("Think"), &json!(200), &json!(24)));
        assert_eq!((&b["board"]["shape"], &b["height"], &b["children"][0]["type"], &b["children"][1]["characters"]), (&json!("DIAMOND"), &json!(160), &json!("VECTOR"), &json!("Yes?")));
        assert_eq!((&l["connector"]["start"]["side"], &l["connector"]["line"], &l["strokeWeight"]), (&json!("RIGHT"), &json!("STRAIGHT"), &json!(4)));
        assert_eq!((&l["x"], &l["y"], &l["width"]), (&json!(240), &json!(120), &json!(160)));
        let label: Id = l["connector"]["label"].as_str().unwrap().parse().unwrap();
        assert_eq!(get(label)["characters"], json!("so"));
        assert_eq!(s.ed.doc.get(odd).unwrap().kind, Kind::Other, "what is not known stays as it is");
        // Saved, they are frames and vectors.
        let mut again = crate::api::tests_round::reopened(&mut s);
        let node = again.call("get_node", &json!({"id": note.to_string()})).unwrap();
        assert_eq!((&node["type"], &node["board"]["kind"]), (&json!("FRAME"), &json!("STICKY")));
        again.call("move_node", &json!({"id": note.to_string(), "by": [0, 50]})).unwrap();
        assert_eq!(again.call("get_node", &json!({"id": line.to_string()})).unwrap()["x"], json!(240));
    }

    #[test]
    fn slides_become_frames_of_the_page() {
        let mut s = session_for_tests();
        let page = s.ed.doc.pages().next().unwrap().id;
        let grid = add(&mut s, 1, "SLIDE_GRID", page, [100.0, 50.0, 4000.0, 1080.0], vec![]);
        s.ed.edit("Hold", |tx| tx.update(grid, |_| ())).unwrap();
        let slide = add(&mut s, 3, "SLIDE", page, [2160.0, 0.0, 1920.0, 1080.0], vec![("slideSpeakerNotes", Value::Str("Hello".into())), ("isSkippedSlide", Value::Bool(true)), ("fillPaints", paint(1.0))]);
        assert_eq!(s.ed.edit("Convert", convert).unwrap(), 1);
        assert!(s.ed.doc.get(grid).is_none());
        let all = s.call("get_slides", &json!({})).unwrap();
        assert_eq!((&all["slides"][0]["id"], &all["slides"][0]["notes"], &all["slides"][0]["skipped"]), (&json!(slide.to_string()), &json!("Hello"), &json!(true)));
    }
}
