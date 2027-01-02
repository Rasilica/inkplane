//! Commands that make notes, shapes with a text, connectors and mind maps.

use super::{args::Args, create, ids, text::title, value::*};
use crate::{
    board::{self, Connector, Joint, Side},
    doc::{Document, Result},
    edit::{Tx, shaped},
    id::Id,
    node::*,
};
use kurbo::{BezPath, Point};
use serde_json::{Value, json};

/// Colors of notes and the first topics of a map, by the name people use for them.
pub const COLORS: [(&str, &str); 10] = [
    ("YELLOW", "#FFE8A3"),
    ("ORANGE", "#FFD3A8"),
    ("RED", "#FFC7C2"),
    ("PINK", "#F8C9EC"),
    ("VIOLET", "#D9CCFF"),
    ("BLUE", "#C2DBFF"),
    ("TEAL", "#BDECEB"),
    ("GREEN", "#CDF4D3"),
    ("GRAY", "#E6E6E6"),
    ("WHITE", "#FFFFFF"),
];
const INK: &str = "#1E1E1E";
const LINE: &str = "#6B6B6B";
const NOTE: f32 = 240.0;
const SHAPE: [f32; 2] = [200.0, 120.0];
/// Between a layer and the one that is added next to it.
const NEXT: f64 = 80.0;
/// Most topics one text makes.
const TOPICS: usize = 2_000;

fn paint(args: Args, key: &str, or: &str) -> Result<Value> {
    let given = args.maybe_text(key)?.unwrap_or(or);
    let named = COLORS.iter().find(|(name, _)| name.eq_ignore_ascii_case(given)).map(|(_, hex)| (*hex).into());
    named.map_or_else(|| color(&given.into(), key).map(|_| given.into()), Ok)
}

fn named(words: &str, or: &str) -> String {
    Some(title(words)).filter(|t| !t.is_empty()).unwrap_or_else(|| or.into())
}

/// A frame made from JSON, at `x` and `y` unless it stands in a flow, with the text in it.
fn holder(tx: &mut Tx, args: Args, page: Id, mut frame: Value, text: Value) -> Result<Id> {
    let parent = args.maybe_layer(tx, "parent")?.unwrap_or(page);
    for key in ["x", "y"] {
        if let Some(at) = args.maybe_number(key)? {
            frame[key] = at.into();
        }
    }
    frame["children"] = json!([text]);
    create::single(tx, object(&frame, "the frame")?, parent)
}

/// The text that a note, shape or topic holds.
pub fn text_of(doc: &Document, id: Id) -> Option<Id> {
    doc.children(id).iter().copied().find(|c| doc.get(*c).is_some_and(|n| n.kind == Kind::Text))
}

pub fn shown(tx: &Tx, id: Id) -> Value {
    json!({"id": ids::show(tx.scene, id), "text": text_of(tx.doc, id).map(|t| ids::show(tx.scene, t))})
}

pub fn sticky(tx: &mut Tx, args: Args, page: Id) -> Result<Id> {
    let words = args.maybe_text("text")?.unwrap_or_default();
    let size = |key: &str| args.maybe_number(key).map(|v| v.unwrap_or(NOTE).max(40.0));
    let frame = json!({
        "type": "FRAME", "name": named(words, "Sticky"), "board": {"kind": "STICKY"},
        "layoutMode": "VERTICAL", "layoutSizingVertical": "HUG", "width": size("width")?, "minHeight": size("height")?,
        "padding": 20, "cornerRadius": 2, "clipsContent": false, "fills": paint(args, "color", "YELLOW")?,
        "effects": [{"type": "DROP_SHADOW", "color": "#00000029", "offset": {"x": 0, "y": 4}, "radius": 12}],
    });
    holder(tx, args, page, frame, words_in("STICKY", words))
}

pub fn shape(tx: &mut Tx, args: Args, page: Id) -> Result<Id> {
    let words = args.maybe_text("text")?.unwrap_or_default();
    let name = args.maybe_text("shape")?.unwrap_or("SQUARE");
    if !board::shapes::NAMES.contains(&name) {
        return Err(format!("shape cannot be `{name}`; use one of {}", board::shapes::NAMES.join(", ")));
    }
    let size = |key: &str, axis: usize| args.maybe_number(key).map(|v| v.unwrap_or(SHAPE[axis]).max(24.0));
    let frame = json!({
        "type": "FRAME", "name": named(words, "Shape"), "board": {"kind": "SHAPE", "shape": name},
        "layoutMode": "VERTICAL", "layoutSizingVertical": "HUG", "width": size("width", 0)?, "minHeight": size("height", 1)?,
        "padding": 16, "primaryAxisAlignItems": "CENTER", "counterAxisAlignItems": "CENTER", "clipsContent": false,
        "cornerRadius": if name == "ROUNDED_RECTANGLE" { 16 } else { 0 },
        "fills": paint(args, "color", "WHITE")?, "strokes": paint(args, "strokeColor", INK)?, "strokeWeight": 2, "strokeAlign": "CENTER",
    });
    holder(tx, args, page, frame, words_in("SHAPE", words))
}

/// The text of a note or shape.
fn words_in(kind: &str, words: &str) -> Value {
    let is_note = kind == "STICKY";
    let (size, align) = if is_note { (20, "LEFT") } else { (16, "CENTER") };
    json!({"type": "TEXT", "characters": words, "fontSize": size, "fills": INK, "textAlignHorizontal": align, "layoutSizingHorizontal": "FILL"})
}

/// The text to write in for a layer of a board, which is made where there is none.
pub fn written(tx: &mut Tx, id: Id) -> Result<Id> {
    let kind = board::kind_of(tx.doc.need(id)?).ok_or("the layer has no text to write in")?;
    if kind == "CONNECTOR" {
        return empty_label(tx, id);
    }
    match text_of(tx.doc, id) {
        Some(text) => Ok(text),
        None => create::single(tx, object(&words_in(kind, ""), "the text")?, id),
    }
}

/// One end of a new connector: a layer, or a point on the page.
fn end(tx: &mut Tx, args: Args, key: &str, side: &str) -> Result<(Option<Joint>, Option<Point>)> {
    let given = args.need(key);
    if let Some(at) = given.as_object() {
        let part = |axis: &str| number(at.get(axis).unwrap_or(&Value::Null), key).map(f64::from);
        return Ok((None, Some(Point::new(part("x")?, part("y")?))));
    }
    let node = args.layer(tx, key)?;
    tx.real(node)?;
    let side = match args.maybe_text(side)? {
        None | Some("AUTO") => None,
        Some(name) => Some(Side::read(name).ok_or_else(|| format!("{side} cannot be `{name}`; use AUTO, TOP, RIGHT, BOTTOM or LEFT"))?),
    };
    Ok((Some(Joint { node, side }), None))
}

/// The container a line between two layers belongs to.
fn home(tx: &Tx, joints: [Option<Joint>; 2], page: Id) -> Id {
    let holds = |n: &Node| matches!(n.kind, Kind::Page | Kind::Section | Kind::Frame | Kind::Component);
    let above = |id: Id| tx.doc.ancestors(id).filter(|n| n.id != id && holds(n)).map(|n| n.id).collect::<Vec<_>>();
    match joints.map(|j| j.map(|j| above(j.node))) {
        [Some(a), Some(b)] => a.into_iter().find(|id| b.contains(id)).unwrap_or(page),
        [Some(a), None] | [None, Some(a)] => a.first().copied().unwrap_or(page),
        _ => page,
    }
}

/// How a new line runs and looks.
pub fn styled(args: Args) -> Result<(Connector, Value)> {
    let way = match args.maybe_text("line")? {
        None => board::route::Way::Elbow,
        Some(name) => board::way(name).ok_or_else(|| format!("line cannot be `{name}`; use STRAIGHT, ELBOWED or CURVED"))?,
    };
    let cap = |key: &str, or: Cap| args.get(key).map_or(Ok(or), |v| Cap::read(v, key));
    let caps = [cap("startCap", Cap::None)?, cap("endCap", Cap::LineArrow)?];
    let look = json!({"strokes": paint(args, "color", LINE)?, "strokeWeight": args.maybe_number("weight")?.unwrap_or(2.0)});
    Ok((Connector { way, caps, ..Connector::default() }, look))
}

pub fn connector(tx: &mut Tx, args: Args, page: Id) -> Result<Id> {
    let (from, start) = end(tx, args, "from", "fromSide")?;
    let (to, stop) = end(tx, args, "to", "toSide")?;
    if from.is_some() && from.map(|j| j.node) == to.map(|j| j.node) {
        return Err("a connector joins two different layers".into());
    }
    let (style, look) = styled(args)?;
    let line = Connector { ends: [from, to], ..style };
    let id = connect(tx, line, [start, stop], page, object(&look, "the look")?)?;
    if let Some(words) = args.maybe_text("label")?.filter(|t| !t.trim().is_empty()) {
        label(tx, id, words)?;
    }
    Ok(id)
}

/// Add a line in front of what it joins. `free` are the ends that are at no layer, on the page.
pub fn connect(tx: &mut Tx, line: Connector, free: [Option<Point>; 2], page: Id, look: &Object) -> Result<Id> {
    let parent = home(tx, line.ends, page);
    let into = tx.world(parent).inverse();
    let mut points = [Point::ZERO; 2];
    for (i, point) in points.iter_mut().enumerate() {
        let layer = line.ends[i].map(|j| tx.bounds(&[j.node]).map(|b| b.center())).transpose()?;
        *point = into * layer.or(free[i]).ok_or("a connector needs two ends")?;
    }
    let mut node = Node::new(Kind::Vector, "Connector");
    node.parent = parent;
    node.item_mut().absolute = tx.doc.need(parent)?.stack.is_some();
    node.corners = [12.0; 4];
    let stroke = node.stroke_mut();
    (stroke.align, stroke.join, stroke.cap) = (StrokeAlign::Center, Join::Round, Cap::Round);
    node.set_own(board::CONNECTOR, &line.value())?;
    let id = tx.insert(shaped(node, &straight(points), false)?)?;
    super::write::set(tx, id, look)?;
    Ok(id)
}

/// Write on a connector, or take its text away.
fn label(tx: &mut Tx, id: Id, words: &str) -> Result<Option<Id>> {
    let line = tx.doc.connector(id).ok_or("the layer is not a connector")?;
    if words.trim().is_empty() {
        if let Some(old) = line.label.filter(|l| tx.doc.get(*l).is_some()) {
            tx.remove(old)?;
        }
        return Ok(None);
    }
    let text = empty_label(tx, id)?;
    super::commands::edit_text(tx, text, 0, u32::MAX, Some(words), None)?;
    Ok(Some(text))
}

/// The label of a connector, or a new one without words.
fn empty_label(tx: &mut Tx, id: Id) -> Result<Id> {
    let mut line = Connector::clone(tx.doc.connector(id).ok_or("the layer is not a connector")?);
    if let Some(label) = line.label.filter(|l| tx.doc.get(*l).is_some()) {
        return Ok(label);
    }
    let node = tx.doc.need(id)?.clone();
    let text = json!({"type": "TEXT", "characters": "", "fontSize": 14, "fills": INK, "textAlignHorizontal": "CENTER"});
    let made = create::single(tx, object(&text, "the label")?, node.parent)?;
    if node.item.absolute {
        tx.update(made, |n| n.item_mut().absolute = true)?;
    }
    line.label = Some(made);
    let mut own = Ok(());
    tx.update(id, |n| own = n.set_own(board::CONNECTOR, &line.value()))?;
    own.map(|()| made)
}

/// Move one end of a line to a layer, or to a point on the page.
pub fn move_end(tx: &mut Tx, id: Id, end: usize, joint: Option<Joint>, at: Point) -> Result<()> {
    let node = tx.doc.need(id)?.clone();
    let mut line = Connector::clone(tx.doc.connector(id).ok_or("the layer is not a connector")?);
    line.ends[end] = joint;
    let mut points = board::ends_of(&node).ok_or("the connector has no ends")?;
    points[end] = tx.world(node.parent).inverse() * at;
    let mut next = shaped(Node::clone(&node), &straight(points), false)?;
    next.set_own(board::CONNECTOR, &line.value())?;
    tx.update(id, |n| *n = next)
}

fn straight([from, to]: [Point; 2]) -> BezPath {
    let mut path = BezPath::new();
    path.move_to(from);
    // Both ends at one place would leave no line to remember them by.
    path.line_to(if from.distance(to) < 1.0 { to + (1.0, 0.0) } else { to });
    path
}

pub fn set_label(tx: &mut Tx, args: Args) -> Result<Value> {
    let id = args.layer(tx, "id")?;
    let made = label(tx, id, args.maybe_text("text")?.unwrap_or_default())?;
    Ok(json!({"id": ids::show(tx.scene, id), "text": made.map(|t| ids::show(tx.scene, t))}))
}

/// Add an empty copy of a note or shape beside it, with a line between them.
pub fn next(tx: &mut Tx, args: Args) -> Result<Value> {
    let id = args.layer(tx, "id")?;
    let side = Side::read(args.maybe_text("side")?.unwrap_or("RIGHT")).ok_or("side has to be TOP, RIGHT, BOTTOM or LEFT")?;
    let node = tx.doc.need(id)?.clone();
    if !node.has_own(board::BOARD) {
        return Err("only a sticky note or a shape can be continued".into());
    }
    let above = tx.doc.children(node.parent).iter().position(|c| *c == id).map_or(usize::MAX, |at| at + 1);
    let made = tx.duplicate(id, node.parent, above)?;
    let words = args.maybe_text("text")?.unwrap_or_default();
    if let Some(text) = text_of(tx.doc, made) {
        super::commands::edit_text(tx, text, 0, u32::MAX, Some(words), None)?;
    }
    let least = node.item.min[1].unwrap_or(node.size[1]);
    let (out, size) = (side.out(), [f64::from(node.size[0]), f64::from(node.size[1].max(least))]);
    tx.update(made, |n| {
        n.name = named(words, if board::shape_of(n).is_some() { "Shape" } else { "Sticky" }).into();
        n.transform = n.transform.moved_to(n.transform.x() + out.x * (size[0] + NEXT), n.transform.y() + out.y * (size[1] + NEXT));
    })?;
    // It looks like the lines there are.
    let model = tx.doc.connectors().filter(|(_, line)| line.joins(id)).map(|(id, line)| (id, line.clone())).min_by_key(|(id, _)| *id);
    let line = Connector { ends: [id, made].map(|node| Some(Joint { node, side: None })), ..Connector::default() };
    let line = model.as_ref().map_or(line.clone(), |(_, m)| Connector { way: m.way, caps: m.caps, ..line });
    let made_line = connect(tx, line, [None; 2], node.parent, object(&json!({"strokes": LINE, "strokeWeight": 2}), "the look")?)?;
    if let Some(model) = model.and_then(|(id, _)| tx.doc.get(id).cloned()) {
        tx.update(made_line, |n| (n.strokes, n.stroke, n.corners) = (model.strokes.clone(), model.stroke.clone(), model.corners))?;
    }
    let mut out = shown(tx, made);
    out["connector"] = ids::show(tx.scene, made_line).into();
    Ok(out)
}

/// The frame of a topic. The deeper it is, the lighter it looks.
fn topic(tx: &mut Tx, words: &str, of: Option<(Id, usize, &str)>, parent: Id, at: [f64; 2]) -> Result<Id> {
    let (depth, tint) = of.map_or((0, INK), |(_, depth, tint)| (depth, tint));
    let (fills, ink, size) = match depth {
        0 => (json!(INK), "#FFFFFF", 18),
        1 => (json!(tint), INK, 16),
        _ => (json!([]), INK, 14),
    };
    let link = of.map_or(json!({}), |(id, ..)| json!({"of": id.to_string()}));
    let frame = json!({
        "type": "FRAME", "name": named(words, "Topic"), "topic": link, "x": at[0], "y": at[1],
        "layoutMode": "VERTICAL", "paddingLeft": 16, "paddingRight": 16, "paddingTop": 10, "paddingBottom": 10,
        "cornerRadius": 12, "clipsContent": false, "fills": fills,
        "children": [{"type": "TEXT", "characters": words, "fontSize": size, "fills": ink, "fontStyle": if depth == 0 { "Semi Bold" } else { "Regular" }, "maxWidth": 280}],
    });
    let id = create::single(tx, object(&frame, "the topic")?, parent)?;
    if let Some((of, ..)) = of {
        let caps = [Cap::None; 2];
        let line = Connector { ends: [of, id].map(|node| Some(Joint { node, side: None })), way: board::route::Way::Curve, caps, ..Connector::default() };
        let line = connect(tx, line, [None; 2], parent, object(&json!({"strokes": shade(tint), "strokeWeight": 2}), "the look")?)?;
        tx.reorder(&[line], crate::edit::Shift::Back)?;
    }
    Ok(id)
}

/// A stronger version of a color for a line.
fn shade(tint: &str) -> String {
    hex(tint).map_or_else(|| LINE.into(), |Rgba([r, g, b, a])| show_color(Rgba([r * 0.72, g * 0.72, b * 0.72, a])))
}

/// Topics as an indented text has them: their depth and words.
fn outline(text: &str) -> Vec<(usize, String)> {
    let mut indents: Vec<usize> = Vec::new();
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let indent = line.chars().take_while(|c| c.is_whitespace()).map(|c| if c == '\t' { 4 } else { 1 }).sum();
        while indents.last().is_some_and(|last| *last >= indent) {
            indents.pop();
        }
        indents.push(indent);
        let words = line.trim();
        let words = ["- ", "* ", "+ "].iter().find_map(|mark| words.strip_prefix(mark)).unwrap_or(words);
        out.push((indents.len() - 1, words.trim().to_owned()));
    }
    out
}

pub fn mind_map(tx: &mut Tx, args: Args, page: Id) -> Result<Value> {
    let parent = args.maybe_layer(tx, "parent")?.unwrap_or(page);
    let mut lines = outline(args.text("outline")?);
    if lines.is_empty() {
        return Err("outline has no topics".into());
    }
    if lines.len() > TOPICS {
        return Err(format!("a mind map can have at most {TOPICS} topics"));
    }
    if lines.iter().filter(|(depth, _)| *depth == 0).count() > 1 {
        // Several first lines belong to a topic that is still to be named.
        lines.iter_mut().for_each(|line| line.0 += 1);
        lines.insert(0, (0, args.maybe_text("title")?.unwrap_or("Topic").to_owned()));
    }
    let at = |key: &str| args.maybe_number(key).map(|v| f64::from(v.unwrap_or(0.0)));
    let at = [at("x")?, at("y")?];
    let mut path: Vec<(Id, &str)> = Vec::new();
    let mut made = Vec::new();
    for (row, (depth, words)) in lines.iter().enumerate() {
        path.truncate(*depth);
        let branch = made.iter().filter(|(d, _)| *d == 1).count();
        let tint = if *depth == 1 { COLORS[branch % 8].1 } else { path.last().map_or(INK, |(_, tint)| *tint) };
        // They are arranged in the order they stand in.
        let place = if *depth == 0 { at } else { [at[0] + 400.0 * *depth as f64, at[1] + row as f64] };
        let id = topic(tx, words, path.last().map(|(of, _)| (*of, *depth, tint)), parent, place)?;
        path.push((id, tint));
        made.push((*depth, id));
    }
    let ids: Vec<Id> = made.into_iter().map(|(_, id)| id).collect();
    Ok(json!({"id": ids::show(tx.scene, ids[0]), "topics": ids.iter().map(|id| ids::show(tx.scene, *id)).collect::<Vec<_>>()}))
}

/// Add a topic that belongs to another one, or stands after it.
pub fn add_topic(tx: &mut Tx, args: Args) -> Result<Value> {
    let words = args.maybe_text("text")?.unwrap_or_default();
    let (of, after) = match args.maybe_layer(tx, "after")? {
        Some(after) => match board::topic_of(&*tx.node(after)?).ok_or("the layer is not a topic")? {
            Some(of) => (of, Some(after)),
            None => (after, None),
        },
        None => (args.layer(tx, "to")?, None),
    };
    let node = tx.doc.need(of)?.clone();
    let root = tx.root_topic(of).ok_or("the layer is not a topic")?;
    let siblings: Vec<Id> = tx.doc.children(node.parent).iter().copied().filter(|id| tx.doc.get(*id).is_some_and(|n| board::topic_of(n) == Some(Some(of)))).collect();
    let mut depth = 1;
    let mut branch = of;
    while branch != root {
        let Some(up) = tx.doc.get(branch).and_then(|n| board::topic_of(n)).flatten() else { break };
        depth += 1;
        if up == root {
            break;
        }
        branch = up;
    }
    let tint = tx.doc.get(branch).filter(|_| depth > 1).and_then(|n| n.fills.first().map(|p| show_color(p.color)));
    let tint = tint.unwrap_or_else(|| COLORS[siblings.len() % 8].1.into());
    // Beside its siblings: on the side they are, below the one it follows.
    let model = after.or(siblings.last().copied()).and_then(|id| tx.doc.get(id).cloned());
    let is_left = tx.doc.get(root).is_some_and(|r| node.id != root && node.transform.x() < r.transform.x());
    let beside = node.transform.x() + if is_left { -1.0 } else { f64::from(node.size[0]) + 1.0 };
    let at = model.map_or([beside, node.transform.y()], |m| [m.transform.x(), m.transform.y() + f64::from(m.size[1]) / 2.0]);
    let id = topic(tx, words, Some((of, depth, &tint)), node.parent, at)?;
    Ok(shown(tx, id))
}
