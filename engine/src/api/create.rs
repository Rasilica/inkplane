//! Making layers from JSON, whole trees at a time.

use super::{args::Args, boards, ids, inset::{self, Inset}, text::title, value::*, write};
use crate::{doc::Result, edit::Tx, icons, id::Id, import::{legacy, svg}, node::*};
use kurbo::{Point, Size};
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc};

/// Layers one command may make.
const MOST: usize = 20_000;
const GRAY: Rgba = Rgba([0.851, 0.851, 0.851, 1.0]);
/// Keys that place a new layer rather than describe it.
const PLACING: [&str; 9] = ["type", "parent", "index", "children", "ref", "overrides", "inset", "shift", LOCK];
const LOCK: &str = "lockAspectRatio";

/// What a command made.
pub struct Made {
    /// Ids by the `ref` a layer was given.
    pub refs: Object,
    pub count: usize,
    pub most: usize,
    /// Changes inside instances that lead to no layer.
    pub lost: usize,
    /// Layers to place by the sides of what is around them, once everything is made.
    pub insets: Vec<Inset>,
    /// Frames that fill what is around them, and hug what is in them until that has its size.
    pub filling: Vec<(Id, [bool; 2])>,
    /// Layers whose parts were placed for the size that was given, and that get another one from
    /// what is around them.
    pub stretching: Vec<(Id, Object)>,
    /// Layers that keep the proportions they have in the end.
    pub locked: Vec<Id>,
}

impl Default for Made {
    fn default() -> Self {
        Self { refs: Object::new(), count: 0, most: MOST, lost: 0, insets: Vec::new(), filling: Vec::new(), stretching: Vec::new(), locked: Vec::new() }
    }
}

impl Made {
    /// The id of a layer made before, for `$ref`.
    fn known(&self, name: &str) -> Result<&str> {
        self.refs.get(name).and_then(Value::as_str).ok_or_else(|| format!("no layer made before has the ref “{name}”"))
    }

    /// Give everything the size and place that depend on the rest.
    pub fn finish(&self, tx: &mut Tx) -> Result<()> {
        if !self.filling.is_empty() || !self.stretching.is_empty() {
            tx.settle()?;
        }
        for (id, sizing) in &self.stretching {
            write::set(tx, *id, sizing)?;
        }
        for (id, axes) in &self.filling {
            tx.update(*id, |n| hug(n, *axes, false))?;
        }
        inset::apply(tx, &self.insets)?;
        if !self.locked.is_empty() {
            tx.settle()?;
        }
        let lock = Object::from_iter([(LOCK.into(), true.into())]);
        self.locked.iter().try_for_each(|id| write::set(tx, *id, &lock))
    }
}

/// Make one layer or tree in front of what is in `parent`.
pub fn single(tx: &mut Tx, given: &Object, parent: Id) -> Result<Id> {
    let mut made = Made::default();
    let id = create(tx, given, parent, None, &mut made)?;
    made.finish(tx)?;
    Ok(id)
}

/// Take out what stretches a layer that was also given a size.
fn stretches(given: &Object, props: &mut Object) -> Object {
    let sides = [("layoutSizingHorizontal", "width"), ("layoutSizingVertical", "height")];
    let is_stretched = |(sizing, size): &(&str, &str)| given.contains_key(*size) && given.get(*sizing).is_some_and(|v| v == "FILL");
    sides.into_iter().filter(is_stretched).filter_map(|(key, _)| props.shift_remove_entry(key)).collect()
}

pub fn create(tx: &mut Tx, given: &Object, parent: Id, index: Option<usize>, made: &mut Made) -> Result<Id> {
    made.count += 1;
    if made.count > made.most {
        return Err(format!("one command can make at most {} layers", made.most));
    }
    let id = match text(given.get("type").unwrap_or(&Value::Null), "type")? {
        "INSTANCE" => instance(tx, given, parent, index, made)?,
        "COMPONENT_SET" => variants(tx, given, parent, index, made)?,
        "STICKY" | "SHAPE_WITH_TEXT" | "CONNECTOR" => on_board(tx, given, parent, index, made)?,
        "PAGE" | "DOCUMENT" | "VARIABLE" | "VARIABLE_SET" | "OTHER" => return Err("use create_page, create_variable or create_collection".into()),
        "SVG" => drawing(tx, given, text(given.get("svg").unwrap_or(&Value::Null), "svg")?, "SVG", parent, index, made)?,
        "ICON" => icon(tx, given, parent, index, made)?,
        kind => layer(tx, kind, given, parent, index, made)?,
    };
    if given.get(LOCK).map_or(Ok(false), |v| flag(v, LOCK))? {
        made.locked.push(id);
    }
    if let Some(name) = given.get("ref") {
        made.refs.insert(text(name, "ref")?.into(), ids::show(tx.scene, id).into());
    }
    Ok(id)
}

/// Set whether auto layout takes its size from its content on the axes that are asked for.
fn hug(node: &mut Node, axes: [bool; 2], on: bool) {
    let Some(stack) = node.stack.as_mut().map(Arc::make_mut) else { return };
    let vertical = stack.axis == Axis::Vertical;
    let (primary, counter) = if vertical { (axes[1], axes[0]) } else { (axes[0], axes[1]) };
    stack.hug_primary = if primary { on } else { stack.hug_primary };
    stack.hug_counter = if counter { on } else { stack.hug_counter };
}

/// What is given beside the keys that place a layer.
fn described(given: &Object, more: &[&str]) -> Object {
    given.iter().filter(|(key, _)| !PLACING.contains(&key.as_str()) && !more.contains(&key.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// A set of the components given as its children.
fn variants(tx: &mut Tx, given: &Object, parent: Id, index: Option<usize>, made: &mut Made) -> Result<Id> {
    let mut ids = Vec::new();
    let children = given.get("children").map_or(Ok(&[][..]), |c| list(c, "children"))?;
    for child in children {
        let child = object(child, "a child")?;
        if child.get("type").is_none_or(|kind| kind != "COMPONENT") {
            return Err("a COMPONENT_SET holds components".into());
        }
        ids.push(create(tx, child, parent, None, made)?);
    }
    tx.settle()?;
    let set = tx.combine_variants(&ids)?;
    if let Some(index) = index {
        tx.place(set, parent, index)?;
    }
    let mut props = Object::from_iter([("x".into(), 0.into()), ("y".into(), 0.into())]);
    props.extend(described(given, &[]));
    write::set(tx, set, &props)?;
    for (id, child) in ids.into_iter().zip(children) {
        let place = ["x", "y"].iter().filter_map(|key| child.get(*key).map(|v| ((*key).to_owned(), v.clone()))).collect();
        write::set(tx, id, &place)?;
    }
    made.insets.extend(inset::take(tx, given, set)?);
    Ok(set)
}

/// A note, a shape with a text or a line between layers that were made before.
fn on_board(tx: &mut Tx, given: &Object, parent: Id, index: Option<usize>, made: &mut Made) -> Result<Id> {
    const READ: [&str; 18] = [
        "text", "color", "strokeColor", "shape", "width", "height", "x", "y", "from", "to", "fromSide", "toSide", "line", "startCap", "endCap", "label", "weight", "boundVariables",
    ];
    let mut args = given.clone();
    args.shift_remove("parent");
    for key in ["from", "to"] {
        if let Some(name) = given.get(key).and_then(Value::as_str).and_then(|name| name.strip_prefix('$')) {
            args.insert(key.into(), made.known(name)?.into());
        }
    }
    let id = match given["type"].as_str() {
        Some("STICKY") => boards::sticky(tx, Args(&args), parent)?,
        Some("CONNECTOR") => boards::connector(tx, Args(&args), parent)?,
        _ => boards::shape(tx, Args(&args), parent)?,
    };
    if let Some(index) = index {
        tx.place(id, tx.doc.need(id)?.parent, index)?;
    }
    write::set(tx, id, &described(given, &READ))?;
    made.insets.extend(inset::take(tx, given, id)?);
    Ok(id)
}

/// Give properties of the component around a new layer, named as `$name`, by their ids.
fn follow(tx: &Tx, parent: Id, props: &mut Object) -> Result<()> {
    let Some(refs) = props.get_mut("componentPropertyReferences").and_then(Value::as_object_mut) else { return Ok(()) };
    for (field, id) in refs {
        let Some(name) = id.as_str().and_then(|name| name.strip_prefix('$')) else { continue };
        let around = tx.doc.get(parent).into_iter().chain(tx.doc.ancestors(parent)).find(|n| n.kind == Kind::Component);
        // A text and whether it shows can have one name.
        let kind = match field.as_str() {
            "visible" => PropKind::Bool,
            "mainComponent" => PropKind::Swap,
            "slot" => PropKind::Slot,
            _ => PropKind::Text,
        };
        let def = around.and_then(|n| n.component()?.props.iter().find(|p| *p.name == *name && p.kind == kind).map(|p| p.id));
        *id = def.ok_or_else(|| format!("no component around the layer has the property `{name}`"))?.to_string().into();
    }
    Ok(())
}

/// Name layers of `$ref` in the defaults of properties by their ids.
fn defaults(props: &mut Object, made: &Made) -> Result<()> {
    let list = props.get_mut("componentPropertyDefinitions").and_then(Value::as_array_mut);
    for def in list.into_iter().flatten().filter(|def| def["type"] == "INSTANCE_SWAP") {
        if let Some(name) = def["defaultValue"].as_str().and_then(|name| name.strip_prefix('$')) {
            def["defaultValue"] = made.known(name)?.into();
        }
    }
    Ok(())
}

fn layer(tx: &mut Tx, kind: &str, given: &Object, parent: Id, index: Option<usize>, made: &mut Made) -> Result<Id> {
    let top = tx.node(parent)?;
    let on_page = matches!(top.kind, Kind::Page | Kind::Section);
    let mut node = blank(kind, on_page)?;
    node.parent = parent;
    if let Some(index) = index {
        node.order = tx.doc.order_at(parent, index, None);
    }
    let mut props = described(given, &[]);
    follow(tx, parent, &mut props)?;
    defaults(&mut props, made)?;
    if let Some(mode) = props.shift_remove("layoutMode")
        && text(&mode, "layoutMode")? != "NONE"
    {
        let axis: Axis = Named::read(&mode, "layoutMode")?;
        let hugs = |size: &str, sizing: &str| axis != Axis::Grid && !given.contains_key(size) && !given.contains_key(sizing);
        let (wide, tall) = (hugs("width", "layoutSizingHorizontal"), hugs("height", "layoutSizingVertical"));
        let (hug_primary, hug_counter) = if axis == Axis::Vertical { (tall, wide) } else { (wide, tall) };
        let inside = given.get("children").and_then(Value::as_array).map_or(0, Vec::len);
        let grid = (axis == Axis::Grid).then(|| tx.first_grid(inside, 0.0));
        node.stack = Some(Arc::new(Stack { axis, hug_primary, hug_counter, grid, ..Stack::default() }));
    }
    if node.name.is_empty() {
        node.name = given.get("characters").and_then(Value::as_str).map_or_else(|| default_name(kind), title).into();
    }
    let mut id = tx.insert(node)?;
    if kind == "COMPONENT" {
        id = tx.componentize(id)?;
    }
    made.insets.extend(inset::take(tx, given, id)?);
    let children = given.get("children").map_or(Ok(&[][..]), |c| list(c, "children"))?;
    // A group or boolean gets its box from what is inside.
    let from_inside = matches!(kind, "GROUP" | "BOOLEAN_OPERATION");
    if from_inside && children.is_empty() {
        return Err(format!("a {kind} needs children"));
    }
    if !from_inside {
        let stretched = if children.is_empty() || tx.node(id)?.stack.is_some() { Object::new() } else { stretches(given, &mut props) };
        write::set(tx, id, &props)?;
        if !stretched.is_empty() {
            made.stretching.push((id, stretched));
        }
    }
    let fills = |sizing: &str, size: &str| given.get(sizing).is_some_and(|v| v == "FILL") && !given.contains_key(size);
    let filling = [fills("layoutSizingHorizontal", "width"), fills("layoutSizingVertical", "height")];
    if filling != [false; 2] && !children.is_empty() && tx.node(id)?.stack.is_some() {
        tx.update(id, |n| hug(n, filling, true))?;
        made.filling.push((id, filling));
    }
    for child in children {
        create(tx, object(child, "a child")?, id, None, made)?;
    }
    if from_inside {
        write::set(tx, id, &props)?;
    }
    Ok(id)
}

fn instance(tx: &mut Tx, given: &Object, parent: Id, index: Option<usize>, made: &mut Made) -> Result<Id> {
    let main = text(given.get("mainComponent").unwrap_or(&Value::Null), "mainComponent")?;
    let main = main.strip_prefix('$').map_or(Ok(main), |name| made.known(name))?.parse()?;
    // A set stands for its first variant.
    let is_set = tx.doc.get(main).is_some_and(|n| n.component().is_some_and(|c| c.is_set));
    let main = if is_set { *tx.doc.children(main).first().ok_or("the set has no variants")? } else { main };
    let id = tx.instantiate(main, parent, [0.0; 2])?;
    if let Some(index) = index {
        tx.place(id, parent, index)?;
    }
    let mut props = described(given, &["mainComponent", "slots"]);
    follow(tx, parent, &mut props)?;
    if given.contains_key("children") {
        return Err("an instance shows the layers of its component; change them with update_node".into());
    }
    write::set(tx, id, &props)?;
    for slot in given.get("slots").map_or(Ok(&[][..]), |v| list(v, "slots"))? {
        fill(tx, id, object(slot, "a slot")?, made)?;
    }
    made.insets.extend(inset::take(tx, given, id)?);
    if let Some(overrides) = given.get("overrides") {
        for one in list(overrides, "overrides")? {
            override_one(tx, id, object(one, "an override")?, made)?;
        }
    }
    Ok(id)
}

/// Put new layers into a slot of an instance.
fn fill(tx: &mut Tx, instance: Id, given: &Object, made: &mut Made) -> Result<()> {
    let name = text(given.get("name").unwrap_or(&Value::Null), "the name of a slot")?;
    let node = tx.node(instance)?;
    let main = node.instance().ok_or("only an instance has slots")?.main;
    let all = crate::edit::definitions(tx.doc, main);
    let def = all.iter().find(|d| d.kind == PropKind::Slot && crate::edit::called(&all, d) == name);
    let def = def.ok_or_else(|| format!("the component has no slot “{name}”"))?.id;
    let (size, stack) = crate::edit::slot_in(tx.doc, main, def).map(|n| (n.size, n.stack.clone())).unwrap_or_default();
    // The layers are arranged as the slot does it, in a frame the instance takes a copy of.
    let frame = tx.insert(Node { parent: node.parent, size, stack, ..Node::new(Kind::Frame, name) })?;
    let mut inside = Made { refs: made.refs.clone(), most: made.most - made.count, ..Made::default() };
    for child in given.get("children").map_or(Ok(&[][..]), |c| list(c, "children"))? {
        create(tx, object(child, "a child")?, frame, None, &mut inside)?;
    }
    inside.finish(tx)?;
    // The copy has the sizes that were worked out by then.
    tx.settle()?;
    made.count += inside.count;
    made.lost += inside.lost;
    tx.fill_slot(instance, def, frame)?;
    tx.remove(frame)
}

/// The layers of an SVG in a frame, which has its size unless another is given.
fn drawing(tx: &mut Tx, given: &Object, svg: &str, name: &str, parent: Id, index: Option<usize>, made: &mut Made) -> Result<Id> {
    let drawing = svg::read(svg, tx.origin, &mut tx.scene.texts)?;
    let frame = svg::frame(drawing, name);
    made.count += frame.count() - 1;
    let id = tx.graft(parent, index, vec![frame])?[0];
    let mut props = described(given, &["svg", "icon", "color", "iconStroke"]);
    // Its parts grow with it, and a side that is not given follows the other one.
    let size = tx.node(id)?.size;
    let mut scale = f32::INFINITY;
    for (key, own) in [("width", size[0]), ("height", size[1])] {
        if let Some(wanted) = props.get(key).filter(|_| own > 0.0) {
            scale = scale.min(positive(wanted, key)? / own);
        }
    }
    if scale.is_finite() && scale != 1.0 {
        tx.scale(id, scale)?;
    }
    let stretched = stretches(given, &mut props);
    write::set(tx, id, &props)?;
    if !stretched.is_empty() {
        made.stretching.push((id, stretched));
    }
    made.insets.extend(inset::take(tx, given, id)?);
    Ok(id)
}

/// One of the Lucide icons.
fn icon(tx: &mut Tx, given: &Object, parent: Id, index: Option<usize>, made: &mut Made) -> Result<Id> {
    let name = text(given.get("icon").unwrap_or(&Value::Null), "icon")?;
    let icon = icons::find(name).ok_or_else(|| format!("there is no icon “{name}”; find_icons looks for one"))?;
    let weight = given.get("iconStroke").map_or(Ok(2.0), |v| positive(v, "iconStroke"))?;
    let id = drawing(tx, given, &icon.svg("#000", weight), icon.name(), parent, index, made)?;
    for part in tx.doc.subtree(id).into_iter().skip(1) {
        let node = tx.node(part)?;
        // The drawing grows with the frame when that is resized or stretched.
        let mut set = Object::from_iter([("constraints".into(), json!({"horizontal": "SCALE", "vertical": "SCALE"}))]);
        for (key, paints) in [("fills", &node.fills), ("strokes", &node.strokes)] {
            if let Some(color) = given.get("color").filter(|_| !paints.is_empty()) {
                set.insert(key.into(), color.clone());
            }
        }
        write::set(tx, part, &set)?;
    }
    Ok(id)
}

/// Change a layer inside a new instance, which is named by the refs that lead to it.
fn override_one(tx: &mut Tx, instance: Id, given: &Object, made: &mut Made) -> Result<()> {
    let found = if let Some(names) = given.get("named") {
        named(tx, instance, text(names, "named")?).ok_or_else(String::new)
    } else {
        let path = text(given.get("layer").unwrap_or(&Value::Null), "layer")?;
        let steps = path.split('/').map(|name| made.known(name)).collect::<Result<Vec<_>>>();
        steps.and_then(|steps| ids::find(tx.doc, tx.scene, &format!("I{instance};{}", steps.join(";"))))
    };
    let Ok(found) = found else {
        made.lost += 1;
        return Ok(());
    };
    let mut set = object(given.get("set").unwrap_or(&Value::Null), "set")?.clone();
    if let Some(name) = set.get("mainComponent").and_then(Value::as_str).and_then(|v| v.strip_prefix('$')) {
        let id = made.known(name)?.to_owned();
        set.insert("mainComponent".into(), id.into());
    }
    write::set(tx, found, &set)
}

/// A layer inside an instance by the names that lead to it, such as `Row/Label`. `Label#2` is the
/// second beside another of that name.
fn named(tx: &mut Tx, parent: Id, path: &str) -> Option<Id> {
    let mut seen: BTreeMap<Text, usize> = BTreeMap::new();
    for id in tx.scene.children(tx.doc, parent) {
        let name = tx.scene.node(tx.doc, id)?.name.clone();
        let count = seen.entry(name.clone()).or_default();
        *count += 1;
        let numbered = format!("{name}#{count}");
        // A name may itself have a slash.
        for name in [numbered.as_str(), &name] {
            match path.strip_prefix(name) {
                Some("") => return Some(id),
                Some(rest) => {
                    if let Some(found) = rest.strip_prefix('/').and_then(|rest| named(tx, id, rest)) {
                        return Some(found);
                    }
                }
                None => {}
            }
        }
    }
    None
}

/// The plain name of a new layer: `Rounded rectangle` reads worse than `Rectangle`.
pub fn default_name(kind: &str) -> String {
    let words = kind.replace('_', " ").to_lowercase();
    let mut letters = words.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

fn blank(kind: &str, on_page: bool) -> Result<Node> {
    let sized = |kind: Kind| Node { size: [100.0; 2], ..Node::new(kind, "") };
    let filled = |kind: Kind| Node { fills: [Paint::solid(GRAY)].into(), ..sized(kind) };
    let lined = |mut node: Node| {
        node.strokes = [Paint::solid(Rgba::BLACK)].into();
        node.stroke_mut().align = StrokeAlign::Center;
        node
    };
    Ok(match kind {
        "FRAME" | "COMPONENT" => {
            // A frame on the page is a screen; inside another it only arranges.
            let fills = if on_page { Arc::from([Paint::solid(Rgba::WHITE)]) } else { Arc::from([]) };
            Node { fills, clips: on_page, ..sized(Kind::Frame) }
        }
        "SECTION" => Node { fills: [Paint::solid(Rgba::WHITE)].into(), ..sized(Kind::Section) },
        "GROUP" => sized(Kind::Group),
        "BOOLEAN_OPERATION" => Node { shape: Shape::Boolean(BooleanOp::Union), ..filled(Kind::Boolean) },
        "RECTANGLE" => filled(Kind::Rectangle),
        "ELLIPSE" => filled(Kind::Ellipse),
        "POLYGON" => Node { shape: Shape::Polygon(3), ..filled(Kind::Polygon) },
        "STAR" => Node { shape: Shape::Star(5, 0.382), ..filled(Kind::Star) },
        "LINE" => lined(Node { size: [100.0, 0.0], ..Node::new(Kind::Line, "") }),
        "ARROW" => lined(Node { size: [100.0, 0.0], shape: Shape::Vector(Arc::new(arrow())), ..Node::new(Kind::Vector, "Arrow") }),
        "VECTOR" => lined(sized(Kind::Vector)),
        "SLICE" => sized(Kind::Slice),
        "TEXT" => {
            let mut node = Node { fills: [Paint::solid(Rgba::BLACK)].into(), ..Node::new(Kind::Text, "") };
            let block = TextBlock { resize: TextResize::WidthAndHeight, ..TextBlock::default() };
            node.extra_mut().text = Some(Arc::new(block));
            node
        }
        other => {
            let names = "FRAME, SECTION, GROUP, COMPONENT, INSTANCE, RECTANGLE, ELLIPSE, POLYGON, STAR, LINE, ARROW, VECTOR, BOOLEAN_OPERATION, TEXT, SLICE, COMPONENT_SET, STICKY, SHAPE_WITH_TEXT, CONNECTOR, SVG, ICON";
            return Err(format!("type cannot be `{other}`; use one of {names}"));
        }
    })
}

/// A line whose far end has an arrow head.
fn arrow() -> Network {
    let vertex = |x: f64, style: u32| Vertex { at: Point::new(x, 0.0), style };
    Network {
        vertices: vec![vertex(0.0, 0), vertex(100.0, 1)],
        segments: vec![Segment { start: 0, end: 1, ..Segment::default() }],
        size: Size::new(100.0, 0.0),
        styles: vec![VectorStyle { id: 1, cap: Some(Cap::LineArrow), ..VectorStyle::default() }],
        ..Network::default()
    }
}

/// Put a drawing into a new frame.
pub fn svg(tx: &mut Tx, args: Args, page: Id) -> Result<Value> {
    let parent = args.maybe_layer(tx, "parent")?.unwrap_or(page);
    let drawing = svg::read(args.text("svg")?, tx.origin, &mut tx.scene.texts)?;
    let name = args.maybe_text("name")?.or(drawing.title.as_deref()).unwrap_or("SVG").to_owned();
    let skipped: Object = drawing.skipped.iter().map(|(what, count)| ((*what).to_owned(), (*count).into())).collect();
    let mut frame = svg::frame(drawing, &name);
    let at = |key: &str| args.maybe_number(key).map(|v| f64::from(v.unwrap_or(0.0)));
    frame.node.transform = Matrix::at(at("x")?, at("y")?);
    let layers = frame.count() - 1;
    let id = tx.graft(parent, args.count("index")?, vec![frame])?[0];
    Ok(json!({"id": ids::show(tx.scene, id), "layers": layers, "skipped": skipped}))
}

/// Add a design of the first Inkplane.
pub fn design(tx: &mut Tx, args: Args, page: Id) -> Result<Value> {
    let file = legacy::parse(args.need("document"))?;
    let parent = args.maybe_layer(tx, "parent")?.unwrap_or(page);
    let at = |key: &str| args.maybe_number(key).map(|v| f64::from(v.unwrap_or(0.0)));
    let made = legacy::place(tx, &file, parent, Point::new(at("x")?, at("y")?), args.maybe_text("name")?)?;
    let ids: Vec<_> = made.ids.iter().map(|id| ids::show(tx.scene, *id)).collect();
    Ok(json!({"ids": ids, "layers": made.layers}))
}

pub fn page(tx: &mut Tx, name: Option<&str>, index: Option<usize>) -> Result<Id> {
    let shown = tx.doc.pages().filter(|p| !internal(p)).count();
    let mut node = Node::new(Kind::Page, name.unwrap_or(&format!("Page {}", shown + 1)));
    node.parent = Id::ROOT;
    // The page that holds shared styles stays last.
    node.order = tx.doc.order_at(Id::ROOT, index.unwrap_or(shown).min(shown), None);
    node.extra_mut().page = Some(Arc::new(PageInfo { background: Rgba([0.96, 0.96, 0.96, 1.0]), ..PageInfo::default() }));
    tx.insert(node)
}

pub fn internal(page: &Node) -> bool {
    page.extra.page.as_ref().is_some_and(|p| p.internal)
}

/// The hidden page that holds styles and variables.
pub fn shared_page(tx: &mut Tx) -> Result<Id> {
    if let Some(page) = tx.doc.pages().find(|p| internal(p)) {
        return Ok(page.id);
    }
    let mut node = Node::new(Kind::Page, "Internal Only Canvas");
    node.parent = Id::ROOT;
    node.visible = false;
    node.extra_mut().page = Some(Arc::new(PageInfo { internal: true, ..PageInfo::default() }));
    tx.insert(node)
}
