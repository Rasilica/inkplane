//! Setting properties of a layer from JSON.

use super::{
    ids,
    paint::*,
    read::{self, type_name},
    text::set_text,
    value::*,
};
use crate::{
    doc::Result,
    edit::Tx,
    id::Id,
    node::*,
};
use serde_json::Value;
use std::sync::Arc;

/// Properties that `read` reports for information and that cannot be set.
const READ_ONLY: &[&str] = &["id", "type", "parent", "component", "mainComponentName", "overrideCount", "vertexCount", "scaleFactor", "children", "childCount"];

/// Apply properties to a layer. The first problem is reported and the transaction undone.
pub fn set(tx: &mut Tx, id: Id, given: &Object) -> Result<()> {
    // Another component or variant comes first, and what is changed about the instance stays.
    let (picks, others): (Object, Object) = given.clone().into_iter().partition(|(key, _)| matches!(key.as_str(), "mainComponent" | "componentProperties"));
    if !picks.is_empty() && !others.is_empty() {
        set(tx, id, &picks)?;
        return set(tx, id, &others);
    }
    // Numbers are shown rounded. Writing back what was read must not change them.
    let shown = read::node(tx.doc, tx.scene, id, read::Detail::Full).unwrap_or_default();
    // One weight for all sides replaces those of each side.
    let differs = |key: &str| given.get(key).is_some_and(|v| shown.get(key) != Some(v) || key == "strokeWeight" && shown.get("strokeWeights").is_some());
    // A new size ends hugging and filling, unless they are asked for again.
    let sized = differs("width") || differs("height");
    // A turn moves a layer, unless its place is asked for as well.
    let turned = differs("rotation") || differs("flipped");
    let again = |key: &str| sized && key.starts_with("layoutSizing") || turned && matches!(key, "x" | "y");
    let mut changed: Vec<_> = given.iter().filter(|(k, _)| differs(k) || again(k)).collect();
    // New characters drop the styles of the old ones, and the whole text is styled before its parts.
    changed.sort_by_key(|(key, _)| match key.as_str() {
        "characters" => 0,
        "styledRanges" | "lists" => 2,
        _ => 1,
    });
    let given = &changed.into_iter().map(|(k, v)| (k.clone(), v.clone())).collect::<Object>();
    if given.is_empty() {
        return tx.node(id).map(|_| ());
    }
    // Other layout properties need auto layout to be there already.
    if let Some(mode) = given.get("layoutMode") {
        layout_mode(tx, id, text(mode, "layoutMode")?, mode)?;
    }
    let before = tx.node(id)?;
    let parent = tx.scene.parent(tx.doc, id).and_then(|p| tx.scene.node(tx.doc, p));
    let mut rest = Object::new();
    let mut outcome = Ok(());
    tx.update(id, |node| {
        for (key, value) in given.iter().filter(|(key, _)| *key != "layoutMode") {
            match simple(node, key, value) {
                Ok(true) => {}
                Ok(false) => {
                    rest.insert(key.clone(), value.clone());
                }
                Err(error) => {
                    outcome = Err(error);
                    return;
                }
            }
        }
    })?;
    outcome?;
    if let Some(status) = rest.remove("status") {
        crate::status::assign(tx, id, &status)?;
    }
    structure(tx, id, &mut rest)?;
    place(tx, id, &mut rest)?;
    if let Some(grow) = rest.remove("layoutGrow") {
        let grow = positive(&grow, "layoutGrow")?;
        tx.update(id, |n| n.item_mut().grow = grow)?;
    }
    if let Some(align) = rest.remove("layoutAlign") {
        let align = Named::read(&align, "layoutAlign")?;
        tx.update(id, |n| n.item_mut().align = align)?;
    }
    for (axis, key) in ["layoutSizingHorizontal", "layoutSizingVertical"].into_iter().enumerate() {
        if let Some(value) = rest.remove(key) {
            size_mode(tx, id, parent.as_deref(), axis, text(&value, key)?)?;
        }
    }
    instance(tx, id, &mut rest)?;
    match rest.keys().find(|key| !READ_ONLY.contains(&key.as_str())) {
        Some(key) => Err(format!("a {} has no property `{key}`", type_name(&before))),
        None => Ok(()),
    }
}

/// Properties that only touch the node itself. Returns whether `key` was one of them.
fn simple(n: &mut Node, key: &str, v: &Value) -> Result<bool> {
    if look(n, key, v)? || flow(n, key, v)? || (n.text().is_some() && set_text(n, key, v)?) || link(n, key, v)? {
        return Ok(true);
    }
    match key {
        "name" => {
            let name = text(v, key)?;
            n.name = name.chars().take(500).collect::<String>().into();
        }
        "visible" => n.visible = flag(v, key)?,
        "locked" => n.locked = flag(v, key)?,
        "background" => {
            let color = color(v, key)?;
            Arc::make_mut(n.extra_mut().page.get_or_insert_default()).background = color;
        }
        "guides" => {
            let guide = |g: &Value| Ok((g.get("axis").and_then(Value::as_str) == Some("X"), number(g.get("offset").unwrap_or(&Value::Null), "a guide")?));
            let guides = list(v, key)?.iter().map(guide).collect::<Result<_>>()?;
            Arc::make_mut(n.extra_mut().page.get_or_insert_default()).guides = guides;
        }
        "arcData" => {
            let given = object(v, key)?;
            let mut arc = if let Shape::Arc(arc) = n.shape { arc } else { [0.0, std::f32::consts::TAU, 0.0] };
            for (part, name) in arc.iter_mut().zip(["startingAngle", "endingAngle", "innerRadius"]) {
                if let Some(value) = given.get(name) {
                    *part = number(value, name)?;
                }
            }
            n.shape = Shape::Arc(arc);
        }
        "pointCount" => {
            let count = positive(v, key)?.clamp(3.0, 60.0) as u32;
            n.shape = match n.shape {
                Shape::Star(_, inner) => Shape::Star(count, inner),
                _ if n.kind == Kind::Star => Shape::Star(count, 0.382),
                _ => Shape::Polygon(count),
            };
        }
        "innerRadius" if n.kind == Kind::Star => {
            let count = if let Shape::Star(count, _) = n.shape { count } else { 5 };
            n.shape = Shape::Star(count, share(v, key)?);
        }
        "booleanOperation" if n.kind == Kind::Boolean => n.shape = Shape::Boolean(Named::read(v, key)?),
        "description" if n.extra.style_kind != StyleKind::None => n.extra_mut().style_description = text(v, key)?.into(),
        "description" => {
            if let Some(component) = n.extra_mut().component.as_mut() {
                Arc::make_mut(component).description = text(v, key)?.into();
            }
        }
        key if crate::own::KEYS.iter().any(|(k, _)| *k == key) => n.set_own(key, v)?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn look(n: &mut Node, key: &str, v: &Value) -> Result<bool> {
    match key {
        "opacity" => n.opacity = share(v, key)?,
        "blendMode" => n.blend = Named::read(v, key)?,
        "isMask" => n.mask = flag(v, key)?.then(|| n.mask.unwrap_or_default()),
        "maskType" => n.mask = Some(Named::read(v, key)?),
        "fills" | "fill" => {
            let fills = read_paints(v, key)?;
            if let Some(text) = n.text_mut() {
                let plain = |s: &Arc<Style>| Arc::new(Style { fills: None, ..Style::clone(s) });
                text.style = plain(&text.style);
                text.runs = text.runs.iter().map(|r| Run { start: r.start, style: plain(&r.style) }).collect();
            }
            n.fills = fills;
        }
        "strokes" | "stroke" => n.strokes = read_paints(v, key)?,
        "strokeWeight" => {
            n.stroke_mut().weight = positive(v, key)?;
            n.stroke_mut().sides = None;
        }
        "strokeWeights" => n.stroke_mut().sides = Some(four(v, key)?),
        "strokeTopWeight" | "strokeRightWeight" | "strokeBottomWeight" | "strokeLeftWeight" => {
            let side = positive(v, key)?;
            let stroke = n.stroke_mut();
            stroke.sides.get_or_insert([stroke.weight; 4])[place_of(key, ["Top", "Right", "Bottom", "Left"])] = side;
        }
        "strokeAlign" => n.stroke_mut().align = Named::read(v, key)?,
        "strokeCap" => n.stroke_mut().cap = Named::read(v, key)?,
        "strokeJoin" => n.stroke_mut().join = Named::read(v, key)?,
        "strokeMiterLimit" => n.stroke_mut().miter = positive(v, key)?,
        "dashPattern" => n.stroke_mut().dash = list(v, key)?.iter().map(|d| positive(d, key)).collect::<Result<_>>()?,
        "strokesIncludedInLayout" => n.stroke_mut().takes_space = flag(v, key)?,
        "effects" => n.effects = read_effects(v)?,
        "layoutGrids" => n.extra_mut().grids = super::grids::read(v)?,
        "backdrop" => {
            let given = object(v, key)?;
            let part = |name: &str, or: f32| given.get(name).map_or(Ok(or), |v| positive(v, name));
            n.extra_mut().lens = Lens {
                magnification: part("magnification", 1.0)?.clamp(1.0, Lens::MOST),
                saturation: part("saturation", 1.0)?.min(2.0),
            };
        }
        "cornerRadius" => n.corners = four(v, key)?,
        "topLeftRadius" | "topRightRadius" | "bottomRightRadius" | "bottomLeftRadius" => {
            n.corners[place_of(key, ["topL", "topR", "bottomR", "bottomL"])] = positive(v, key)?;
        }
        "cornerSmoothing" => n.smoothing = share(v, key)?,
        "clipsContent" => n.clips = flag(v, key)?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// Which of the four sides or corners a property is about.
fn place_of(key: &str, names: [&str; 4]) -> usize {
    names.iter().position(|name| key.contains(name)).unwrap_or(0)
}

/// One number for all, or a list of four.
fn four(v: &Value, what: &str) -> Result<[f32; 4]> {
    match v {
        Value::Array(list) if list.len() == 4 => {
            let mut out = [0.0; 4];
            for (to, from) in out.iter_mut().zip(list) {
                *to = positive(from, what)?;
            }
            Ok(out)
        }
        Value::Array(_) => Err(format!("{what} has to be a number or a list of four")),
        one => Ok([positive(one, what)?; 4]),
    }
}

fn flow(n: &mut Node, key: &str, v: &Value) -> Result<bool> {
    let limit = |v: &Value| if v.is_null() { Ok(None) } else { positive(v, key).map(Some) };
    match key {
        "minWidth" => n.item_mut().min[0] = limit(v)?,
        "minHeight" => n.item_mut().min[1] = limit(v)?,
        "maxWidth" => n.item_mut().max[0] = limit(v)?,
        "maxHeight" => n.item_mut().max[1] = limit(v)?,
        "lockAspectRatio" => n.item_mut().aspect = flag(v, key)?.then_some(n.size),
        "layoutPositioning" => n.item_mut().absolute = text(v, key)? == "ABSOLUTE",
        "constraints" => {
            let given = object(v, key)?;
            for (axis, name) in ["horizontal", "vertical"].into_iter().enumerate() {
                if let Some(rule) = given.get(name) {
                    n.constraints[axis] = Named::read(rule, name)?;
                }
            }
        }
        "padding" | "paddingTop" | "paddingRight" | "paddingBottom" | "paddingLeft" | "itemSpacing" | "counterAxisSpacing"
        | "primaryAxisAlignItems" | "counterAxisAlignItems" | "layoutWrap" | "itemReverseZIndex" => {
            let stack = n.stack.as_mut().ok_or_else(|| format!("`{key}` needs auto layout; set layoutMode first"))?;
            let stack = Arc::make_mut(stack);
            match key {
                "padding" => stack.padding = four(v, key)?,
                "paddingTop" => stack.padding[0] = positive(v, key)?,
                "paddingRight" => stack.padding[1] = positive(v, key)?,
                "paddingBottom" => stack.padding[2] = positive(v, key)?,
                "paddingLeft" => stack.padding[3] = positive(v, key)?,
                "itemSpacing" => stack.gap = number(v, key)?,
                "counterAxisSpacing" => stack.counter_gap = Some(number(v, key)?),
                "primaryAxisAlignItems" => stack.justify = Named::read(v, key)?,
                "counterAxisAlignItems" => stack.align = Named::read(v, key)?,
                "layoutWrap" => stack.wrap = text(v, key)? == "WRAP",
                _ => stack.reverse_z = flag(v, key)?,
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn link(n: &mut Node, key: &str, v: &Value) -> Result<bool> {
    match key {
        "fillStyle" | "strokeStyle" | "textStyle" | "effectStyle" | "gridStyle" => {
            let target = read_var(v, key)?;
            let styles = Arc::make_mut(n.extra_mut().styles.get_or_insert_default());
            *match key {
                "fillStyle" => &mut styles.fill,
                "strokeStyle" => &mut styles.stroke,
                "textStyle" => &mut styles.text,
                "effectStyle" => &mut styles.effect,
                _ => &mut styles.grid,
            } = target;
        }
        "boundVariables" => {
            let mut bound = n.extra.bindings.to_vec();
            for (field, target) in object(v, key)? {
                let wire = bound_field(field)?;
                bound.retain(|(known, _)| *known != wire);
                if let Some(target) = read_var(target, field)? {
                    bound.push((wire, target));
                }
            }
            n.extra_mut().bindings = bound.into();
        }
        "variableModes" => {
            let mut modes = n.extra.modes.to_vec();
            for (set, mode) in object(v, key)? {
                let set = read_var(&Value::from(set.as_str()), key)?.ok_or("a collection is missing")?;
                modes.retain(|(known, _)| *known != set);
                if !mode.is_null() {
                    modes.push((set, text(mode, key)?.parse()?));
                }
            }
            n.extra_mut().modes = modes.into();
        }
        "styleType" => n.extra_mut().style_kind = Named::read(v, key)?,
        "isStartingPoint" => n.extra_mut().is_start = flag(v, key)?,
        "fixedWhenScrolling" => n.extra_mut().fixed = flag(v, key)?,
        "overlayPositionType" => n.extra_mut().overlay.place = Named::read(v, key)?,
        "overlayCloseOutside" => n.extra_mut().overlay.closes_outside = flag(v, key)?,
        "overlayBackground" => n.extra_mut().overlay.dim = if v.is_null() { None } else { Some(color(v, key)?) },
        "overflowDirection" => {
            n.extra_mut().scroll = match text(v, key)? {
                "NONE" => [false; 2],
                "HORIZONTAL" => [true, false],
                "VERTICAL" => [false, true],
                "BOTH" => [true; 2],
                other => return Err(format!("overflowDirection cannot be `{other}`; use NONE, HORIZONTAL, VERTICAL or BOTH")),
            };
        }
        "exportSettings" => {
            let one = |e: &Value| {
                Ok(Export {
                    format: Named::read(e.get("format").unwrap_or(&Value::Null), "format")?,
                    suffix: e.get("suffix").and_then(Value::as_str).unwrap_or("").into(),
                    scale: e.get("scale").map_or(Ok(1.0), |s| positive(s, "scale"))?.clamp(0.01, 32.0),
                    origin: Slot::NONE,
                })
            };
            n.extra_mut().exports = list(v, key)?.iter().map(one).collect::<Result<_>>()?;
        }
        "componentPropertyReferences" => {
            let mut refs = n.extra.prop_refs.to_vec();
            for (name, def) in object(v, key)? {
                let field = match name.as_str() {
                    "visible" => PropField::Visible,
                    "characters" => PropField::Text,
                    "mainComponent" => PropField::Swap,
                    "slot" => PropField::Slot,
                    other => return Err(format!("a property cannot control `{other}`; use visible, characters, mainComponent or slot")),
                };
                refs.retain(|r| r.field != field);
                if !def.is_null() {
                    refs.push(PropRef { def: text(def, name)?.parse()?, field });
                }
            }
            n.extra_mut().prop_refs = refs.into();
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn layout_mode(tx: &mut Tx, id: Id, name: &str, mode: &Value) -> Result<()> {
    if name == "NONE" {
        return tx.unstack(id);
    }
    let axis: Axis = Named::read(mode, "layoutMode")?;
    let is_new = tx.node(id)?.stack.is_none();
    tx.stack(id, Some(axis))?;
    if is_new && axis == Axis::Grid {
        tx.update(id, |n| {
            let stack = Arc::make_mut(n.stack.get_or_insert_default());
            (stack.hug_primary, stack.hug_counter) = (false, false);
        })?;
    }
    Ok(())
}

/// Properties that need the document: grid tracks, points, links between layers.
fn structure(tx: &mut Tx, id: Id, rest: &mut Object) -> Result<()> {
    let grid_keys = ["gridColumns", "gridRows", "gridColumnGap", "gridRowGap"];
    if grid_keys.iter().any(|key| rest.contains_key(*key)) {
        grid(tx, id, rest)?;
    }
    if ["gridColumn", "gridRow", "gridColumnSpan", "gridRowSpan", "gridChildHorizontalAlign", "gridChildVerticalAlign"].iter().any(|key| rest.contains_key(*key)) {
        cell(tx, id, rest)?;
    }
    if let Some(net) = rest.remove("vectorNetwork") {
        let node = tx.node(id)?;
        let old = if let Shape::Vector(net) = &node.shape { Some(net.clone()) } else { None };
        tx.set_network(id, read_network(&net, old.as_deref())?)?;
    }
    if let Some(path) = rest.remove("svgPath") {
        let path = kurbo::BezPath::from_svg(text(&path, "svgPath")?).map_err(|e| format!("svgPath cannot be read: {e}"))?;
        let is_even = match rest.remove("fillRule") {
            None => false,
            Some(rule) if rule == "NONZERO" => false,
            Some(rule) if rule == "EVENODD" => true,
            Some(_) => return Err("fillRule is NONZERO or EVENODD".into()),
        };
        let net = crate::geometry::network::from_path(&path, is_even);
        tx.set_network(id, net)?;
    }
    if let Some(reactions) = rest.remove("reactions") {
        let list = list(&reactions, "reactions")?.iter().map(|r| reaction(tx, r)).collect::<Result<_>>()?;
        tx.update(id, |n| n.extra_mut().reactions = list)?;
    }
    if let Some(defs) = rest.remove("componentPropertyDefinitions") {
        definitions(tx, id, &defs)?;
    }
    Ok(())
}

fn grid(tx: &mut Tx, id: Id, rest: &mut Object) -> Result<()> {
    let node = tx.node(id)?;
    let stack = node.stack.as_ref().filter(|s| s.axis == Axis::Grid).ok_or("grid properties need layoutMode GRID")?;
    let mut grid = stack.grid.as_deref().cloned().unwrap_or_default();
    for (key, columns) in [("gridColumns", true), ("gridRows", false)] {
        let Some(value) = rest.remove(key) else { continue };
        let old = std::mem::take(if columns { &mut grid.columns } else { &mut grid.rows });
        let sizes = match &value {
            Value::Number(count) => vec![Value::from("FLEX"); count.as_u64().unwrap_or(1).clamp(1, 100) as usize],
            other => list(other, key)?.to_vec(),
        };
        let keys = crate::order::spread(None, None, sizes.len());
        let mut tracks = Vec::with_capacity(sizes.len());
        for (index, (size, order)) in sizes.iter().zip(keys).enumerate() {
            let max = match size {
                Value::String(name) if name == "FLEX" => (TrackKind::Flex, 1.0),
                Value::String(name) if name == "HUG" => (TrackKind::Hug, 0.0),
                // Parts of what is left, such as 2fr.
                Value::String(name) if name.ends_with("fr") => {
                    let parts = name.trim_end_matches("fr").parse().ok().filter(|v: &f32| (0.0..=1000.0).contains(v));
                    (TrackKind::Flex, parts.ok_or_else(|| format!("`{key}` cannot read “{name}”"))?)
                }
                fixed => (TrackKind::Fixed, positive(fixed, key)?),
            };
            let min = if max.0 == TrackKind::Fixed { max } else { (TrackKind::Hug, 0.0) };
            let track = old.get(index).map_or_else(|| tx.doc.new_id(), |t| t.id);
            tracks.push(Track { id: track, order: order.into(), min, max });
        }
        *(if columns { &mut grid.columns } else { &mut grid.rows }) = tracks;
    }
    for (key, gap) in [("gridColumnGap", &mut grid.column_gap), ("gridRowGap", &mut grid.row_gap)] {
        if let Some(value) = rest.remove(key) {
            *gap = positive(&value, key)?;
        }
    }
    tx.update(id, |n| {
        if let Some(stack) = n.stack.as_mut() {
            Arc::make_mut(stack).grid = Some(Arc::new(grid));
        }
    })
}

fn cell(tx: &mut Tx, id: Id, rest: &mut Object) -> Result<()> {
    let parent = tx.scene.parent(tx.doc, id).ok_or("the layer has no parent")?;
    let above = tx.node(parent)?;
    let grid = above.stack.as_ref().and_then(|s| s.grid.clone()).ok_or("the parent has no grid")?;
    let old = tx.node(id)?.item.cell;
    let mut take = |key: &str| rest.remove(key).map(|v| positive(&v, key).map(|n| n as usize)).transpose();
    let track = |list: &[Track], index: Option<usize>, old: Option<Id>| match index {
        Some(index) => list.get(index).map(|t| t.id).ok_or_else(|| format!("the grid has no track {index}")),
        None => old.or_else(|| list.first().map(|t| t.id)).ok_or_else(|| "the grid has no tracks".into()),
    };
    let column = track(&grid.columns, take("gridColumn")?, old.map(|c| c.column))?;
    let row = track(&grid.rows, take("gridRow")?, old.map(|c| c.row))?;
    let column_span = take("gridColumnSpan")?.map_or(old.map_or(1, |c| c.column_span), |v| v.clamp(1, 100) as u32);
    let row_span = take("gridRowSpan")?.map_or(old.map_or(1, |c| c.row_span), |v| v.clamp(1, 100) as u32);
    let mut align = old.map_or_else(Default::default, |c| c.align);
    for (align, key) in align.iter_mut().zip(["gridChildHorizontalAlign", "gridChildVerticalAlign"]) {
        if let Some(value) = rest.remove(key) {
            *align = Named::read(&value, key)?;
        }
    }
    tx.update(id, |n| n.item_mut().cell = Some(Cell { column, row, column_span, row_span, align }))
}

fn reaction(tx: &mut Tx, value: &Value) -> Result<Reaction> {
    let mut out = Reaction { duration: 0.3, origin: Slot::NONE, ..Reaction::default() };
    for (key, v) in object(value, "a reaction")? {
        match key.as_str() {
            "trigger" => out.trigger = Named::read(v, key)?,
            "action" => out.connection = Named::read(v, key)?,
            "navigation" => out.navigation = Named::read(v, key)?,
            "target" => {
                out.target = Some(ids::find(tx.doc, tx.scene, text(v, key)?)?);
                out.connection = Connection::Node;
            }
            "url" => {
                let url = text(v, key)?;
                let safe = ["https://", "http://", "mailto:", "tel:"].iter().any(|start| url.starts_with(start));
                if !safe {
                    return Err("a link has to start with https://, http://, mailto: or tel:".into());
                }
                (out.url, out.connection) = (url.into(), Connection::Url);
            }
            "transition" => out.transition = Named::read(v, key)?,
            "duration" => out.duration = positive(v, key)?.min(10.0),
            "easing" => out.easing = Named::read(v, key)?,
            "delay" => out.delay = positive(v, key)?.min(600.0),
            other => return Err(format!("a reaction has no property `{other}`")),
        }
    }
    Ok(out)
}

fn place(tx: &mut Tx, id: Id, rest: &mut Object) -> Result<()> {
    let mut take = |key: &str| rest.remove(key).map(|v| number(&v, key)).transpose();
    let (x, y, width, height) = (take("x")?, take("y")?, take("width")?, take("height")?);
    let (rotation, flipped) = (take("rotation")?, rest.remove("flipped"));
    if width.is_some() || height.is_some() {
        let now = tx.node(id)?.size;
        tx.resize(id, [width.unwrap_or(now[0]), height.unwrap_or(now[1])])?;
    }
    if x.is_none() && y.is_none() && rotation.is_none() && flipped.is_none() {
        return Ok(());
    }
    if id.is_virtual() {
        return Err("layers inside an instance keep the place their component gives them".into());
    }
    let flipped = flipped.map(|v| flag(&v, "flipped")).transpose()?;
    tx.update(id, |n| {
        let middle = n.rect().center();
        let center = n.transform.affine() * middle;
        if rotation.is_some() || flipped.is_some() {
            let angle = rotation.map_or(n.transform.rotation(), f64::from).to_radians();
            let mirror = if flipped.unwrap_or(n.transform.is_flipped()) { -1.0 } else { 1.0 };
            let turn = kurbo::Affine::rotate(angle) * kurbo::Affine::scale_non_uniform(1.0, mirror);
            let shift = center - (turn * middle);
            n.transform = Matrix::from_affine(kurbo::Affine::translate(shift) * turn);
        }
        n.transform = n.transform.moved_to(x.map_or(n.transform.x(), f64::from), y.map_or(n.transform.y(), f64::from));
    })
}

fn size_mode(tx: &mut Tx, id: Id, parent: Option<&Node>, axis: usize, mode: &str) -> Result<()> {
    let node = tx.node(id)?;
    let flow = parent.and_then(|p| p.stack.as_ref()).filter(|_| !node.item.absolute);
    let along = |stack: &Stack| usize::from(stack.axis == Axis::Vertical) == axis;
    if mode == "HUG" && node.stack.is_none() && node.text().is_none() {
        return Err("only a layer with auto layout or a text can hug its content".into());
    }
    if mode == "FILL" && flow.is_none() {
        return Err("only a layer inside auto layout can fill it".into());
    }
    if !["FIXED", "HUG", "FILL"].contains(&mode) {
        return Err(format!("the sizing cannot be `{mode}`; use FIXED, HUG or FILL"));
    }
    let primary = flow.is_some_and(|s| along(s));
    let fills = mode == "FILL";
    tx.update(id, |n| {
        if flow.is_some() {
            let stretched = n.item.align == SelfAlign::Stretch;
            let item = n.item_mut();
            if let Some(cell) = item.cell.as_mut().filter(|_| fills) {
                cell.align[axis] = GridAlign::Auto;
            }
            if primary {
                item.grow = f32::from(u8::from(fills));
            } else if fills || stretched {
                item.align = if fills { SelfAlign::Stretch } else { SelfAlign::Auto };
            }
        }
        if let Some(stack) = n.stack.as_mut().map(Arc::make_mut) {
            let own = usize::from(stack.axis == Axis::Vertical) == axis;
            *(if own { &mut stack.hug_primary } else { &mut stack.hug_counter }) = mode == "HUG";
        }
        if let Some(text) = n.text_mut() {
            text.resize = match (axis, mode, text.resize) {
                (0, "HUG", _) => TextResize::WidthAndHeight,
                (0, _, TextResize::WidthAndHeight) => TextResize::Height,
                (1, "HUG", TextResize::None) => TextResize::Height,
                (1, "FIXED" | "FILL", _) => TextResize::None,
                (_, _, same) => same,
            };
        }
    })
}

fn instance(tx: &mut Tx, id: Id, rest: &mut Object) -> Result<()> {
    if let Some(main) = rest.remove("mainComponent") {
        let main = text(&main, "mainComponent")?.parse()?;
        tx.swap(id, main)?;
    }
    let Some(values) = rest.remove("componentProperties") else { return Ok(()) };
    // Another variant may have properties of its own, so what picks one comes first.
    let main = tx.node(id)?.instance().ok_or("only an instance has component properties")?.main;
    let picks: Vec<_> = crate::edit::definitions(tx.doc, main).into_iter().filter(|d| d.kind == PropKind::Variant).map(|d| d.name).collect();
    let mut values: Vec<_> = object(&values, "componentProperties")?.iter().collect();
    values.sort_by_key(|(name, _)| !picks.iter().any(|pick| **pick == ***name));
    for (name, value) in values {
        let node = tx.node(id)?;
        let main = node.instance().ok_or("only an instance has component properties")?.main;
        let definitions = crate::edit::definitions(tx.doc, main);
        let find = |d: &&PropDef| crate::edit::called(&definitions, d) == *name || d.id.to_string() == *name;
        let Some(def) = definitions.iter().find(find) else {
            let names: Vec<_> = definitions.iter().map(|d| crate::edit::called(&definitions, d)).collect();
            return Err(format!("the component has no property `{name}`; it has {}", names.join(", ")));
        };
        match def.kind {
            PropKind::Variant => {
                let wanted = text(value, name)?;
                let variant = crate::edit::variant_with(tx.doc, main, &def.name, wanted);
                tx.swap(id, variant.ok_or_else(|| format!("no variant has {wanted} for {name}"))?)?;
            }
            PropKind::Slot if !value.is_null() => tx.fill_slot(id, def.id, text(value, name)?.parse()?)?,
            kind => tx.assign(id, def.id, prop_value(kind, value, name)?)?,
        }
    }
    Ok(())
}

fn prop_value(kind: PropKind, value: &Value, name: &str) -> Result<PropValue> {
    Ok(match kind {
        PropKind::Bool => PropValue::Bool(flag(value, name)?),
        PropKind::Swap => PropValue::Swap(text(value, name)?.parse()?),
        PropKind::Slot => PropValue::slot(Id::NONE),
        PropKind::Text | PropKind::Variant => PropValue::Text(text(value, name)?.into()),
    })
}

/// Replace the list of properties a component offers.
fn definitions(tx: &mut Tx, id: Id, given: &Value) -> Result<()> {
    let node = tx.node(id)?;
    let component = node.component().ok_or("only a component has property definitions")?;
    let known = component.props.clone();
    let given = list(given, "componentPropertyDefinitions")?;
    let keys = crate::order::spread(None, None, given.len());
    // Those a variant has from its set are not listed, and stay.
    let mut out: Vec<PropDef> = known.iter().filter(|d| d.parent.is_some()).cloned().collect();
    for (def, order) in given.iter().zip(keys) {
        let def = object(def, "a property definition")?;
        let name = text(def.get("name").unwrap_or(&Value::Null), "the name of a property")?;
        let kind: PropKind = Named::read(def.get("type").unwrap_or(&Value::Null), "the type of a property")?;
        let same = |d: &&PropDef| match def.get("id").and_then(Value::as_str) {
            Some(id) => d.id.to_string() == id,
            None => *d.name == *name,
        };
        let old = known.iter().find(same);
        let value = def.get("defaultValue").filter(|v| !v.is_null()).map(|v| prop_value(kind, v, name)).transpose()?;
        let def = old.map_or_else(|| tx.doc.new_id(), |d| d.id);
        out.push(PropDef { id: def, name: name.into(), kind, value, order: order.into(), parent: old.and_then(|d| d.parent) });
    }
    tx.update(id, |n| {
        if let Some(component) = n.extra_mut().component.as_mut() {
            Arc::make_mut(component).props = out.into();
        }
    })
}
