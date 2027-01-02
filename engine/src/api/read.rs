//! A layer as JSON, in the vocabulary of Figma's plugin API. Defaults are left out, which
//! keeps what a language model has to read small.

use super::{ids, paint::*, value::*};
use crate::{
    doc::Document,
    edit::{definitions, variant_values},
    id::Id,
    node::*,
    scene::Scene,
};
use serde_json::{Value, json};

/// How much of a layer to describe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Detail {
    /// Identity, kind, name and box.
    Outline,
    /// Everything that can be set.
    Full,
}

pub fn type_name(node: &Node) -> &'static str {
    if node.component().is_some_and(|c| c.is_set) { "COMPONENT_SET" } else { node.kind.public() }
}

/// How a layer gets its size on one axis: `FIXED`, `HUG` or `FILL`.
pub fn sizing(node: &Node, parent: Option<&Node>, axis: usize) -> &'static str {
    let along = |stack: &Stack| usize::from(stack.axis == Axis::Vertical) == axis;
    if let Some(stack) = parent.and_then(|p| p.stack.as_ref()).filter(|_| !node.item.absolute)
        && if along(stack) { node.item.grow > 0.0 } else { node.item.align == SelfAlign::Stretch }
        && node.item.cell.is_none_or(|c| stack.axis != Axis::Grid || c.align[axis] == GridAlign::Auto)
    {
        return "FILL";
    }
    if let Some(stack) = &node.stack {
        return if if along(stack) { stack.hug_primary } else { stack.hug_counter } { "HUG" } else { "FIXED" };
    }
    match node.text().map(|t| t.resize) {
        Some(TextResize::WidthAndHeight) => "HUG",
        Some(TextResize::Height) if axis == 1 => "HUG",
        _ => "FIXED",
    }
}

pub fn node(doc: &Document, scene: &mut Scene, id: Id, detail: Detail) -> Option<Value> {
    let node = scene.node(doc, id)?;
    let mut out = Object::new();
    out.insert("id".into(), ids::show(scene, id).into());
    out.insert("type".into(), type_name(&node).into());
    out.insert("name".into(), node.name.to_string().into());
    let is_page = matches!(node.kind, Kind::Page | Kind::Document);
    if !is_page {
        out.insert("x".into(), round(node.transform.x() as f32));
        out.insert("y".into(), round(node.transform.y() as f32));
        out.insert("width".into(), round(node.size[0]));
        out.insert("height".into(), round(node.size[1]));
    }
    if !node.visible {
        out.insert("visible".into(), false.into());
    }
    if let Some(text) = node.text() {
        out.insert("characters".into(), text.characters.to_string().into());
    }
    if detail == Detail::Full {
        let parent = scene.parent(doc, id);
        let above = parent.and_then(|p| scene.node(doc, p));
        if let Some(parent) = parent {
            out.insert("parent".into(), ids::show(scene, parent).into());
        }
        basics(&mut out, &node);
        looks(&mut out, &node);
        layout(&mut out, &node, above.as_deref());
        shape(&mut out, &node);
        if let Some(text) = node.text() {
            letters(&mut out, text);
        }
        links(scene, &mut out, &node);
        // The stored layer knows what the shown one has already replaced by values.
        let stored = doc.get(id).cloned();
        if let Some(owner) = stored.as_ref().and_then(|_| crate::edit::owner_of(doc, id)) {
            out.insert("component".into(), owner.to_string().into());
        }
        let stored = stored.unwrap_or(node);
        bindings(&mut out, &stored);
        parts(doc, &mut out, &stored);
    }
    Some(out.into())
}

fn basics(out: &mut Object, node: &Node) {
    let mut put = |key: &str, value: Value| {
        out.insert(key.into(), value);
    };
    let turn = node.transform.rotation();
    if turn.abs() > 1e-4 {
        put("rotation", round(turn as f32));
    }
    if node.transform.is_flipped() {
        put("flipped", true.into());
    }
    if node.locked {
        put("locked", true.into());
    }
    if node.opacity != 1.0 {
        put("opacity", round(node.opacity));
    }
    if !matches!(node.blend, Blend::PassThrough) {
        put("blendMode", node.blend.public().into());
    }
    if let Some(mask) = node.mask {
        put("isMask", true.into());
        put("maskType", mask.public().into());
    }
    if let Some(page) = node.extra.page.as_ref().filter(|_| node.kind == Kind::Page) {
        put("background", show_color(page.background).into());
        if page.is_divider {
            put("isDivider", true.into());
        }
        if !page.guides.is_empty() {
            let guide = |(vertical, at): &(bool, f32)| json!({"axis": if *vertical { "X" } else { "Y" }, "offset": round(*at)});
            put("guides", page.guides.iter().map(guide).collect());
        }
    }
}

fn looks(out: &mut Object, node: &Node) {
    let mut put = |key: &str, value: Value| {
        out.insert(key.into(), value);
    };
    for (key, _) in node.extra.own.iter() {
        // A key another version wrote is kept but not shown.
        if let Some(value) = node.own(key).filter(|_| crate::own::KEYS.iter().any(|(k, _)| **k == **key)) {
            put(key, value);
        }
    }
    if let Some(status) = crate::status::of(node) {
        put("status", status.into());
    }
    if node.extra.lens != Lens::default() {
        let Lens { magnification, saturation } = node.extra.lens;
        put("backdrop", json!({"magnification": round(magnification), "saturation": round(saturation)}));
    }
    if !node.fills.is_empty() {
        put("fills", show_paints(&node.fills));
    }
    if !node.strokes.is_empty() {
        let stroke = &node.stroke;
        put("strokes", show_paints(&node.strokes));
        put("strokeWeight", round(stroke.weight));
        put("strokeAlign", stroke.align.public().into());
        if let Some([top, right, bottom, left]) = stroke.sides {
            put("strokeWeights", json!([round(top), round(right), round(bottom), round(left)]));
        }
        if stroke.cap != Cap::None {
            put("strokeCap", stroke.cap.public().into());
        }
        if stroke.join != Join::Miter {
            put("strokeJoin", stroke.join.public().into());
        }
        if stroke.miter != Stroke::default().miter {
            put("strokeMiterLimit", round(stroke.miter));
        }
        if !stroke.dash.is_empty() {
            put("dashPattern", stroke.dash.iter().map(|v| round(*v)).collect());
        }
        if stroke.takes_space {
            put("strokesIncludedInLayout", true.into());
        }
    }
    if !node.effects.is_empty() {
        put("effects", show_effects(&node.effects));
    }
    if !node.extra.grids.is_empty() {
        put("layoutGrids", super::grids::show(&node.extra.grids));
    }
    let [a, b, c, d] = node.corners;
    if a == b && b == c && c == d {
        if a != 0.0 {
            put("cornerRadius", round(a));
        }
    } else {
        put("cornerRadius", json!([round(a), round(b), round(c), round(d)]));
    }
    if node.smoothing != 0.0 {
        put("cornerSmoothing", round(node.smoothing));
    }
    if matches!(node.kind, Kind::Frame | Kind::Component | Kind::Instance) {
        put("clipsContent", node.clips.into());
    }
}

fn layout(out: &mut Object, node: &Node, parent: Option<&Node>) {
    let mut put = |key: &str, value: Value| {
        out.insert(key.into(), value);
    };
    let flows = parent.is_some_and(|p| p.stack.is_some());
    if let Some(stack) = &node.stack {
        put("layoutMode", stack.axis.public().into());
        let [top, right, bottom, left] = stack.padding;
        put("padding", if top == right && right == bottom && bottom == left { round(top) } else {
            json!([round(top), round(right), round(bottom), round(left)])
        });
        if let Some(grid) = stack.grid.as_ref().filter(|_| stack.axis == Axis::Grid) {
            let track = |t: &Track| match t.max {
                (TrackKind::Fixed, size) => round(size),
                (TrackKind::Hug, _) => "HUG".into(),
                (TrackKind::Flex, 1.0) => "FLEX".into(),
                (TrackKind::Flex, parts) => format!("{parts}fr").into(),
            };
            put("gridColumns", grid.columns.iter().map(track).collect());
            put("gridRows", grid.rows.iter().map(track).collect());
            put("gridColumnGap", round(grid.column_gap));
            put("gridRowGap", round(grid.row_gap));
        } else {
            put("itemSpacing", round(stack.gap));
            put("primaryAxisAlignItems", stack.justify.public().into());
            put("counterAxisAlignItems", stack.align.public().into());
            if stack.wrap {
                put("layoutWrap", "WRAP".into());
                put("counterAxisSpacing", round(stack.counter_gap.unwrap_or(stack.gap)));
            }
        }
        if stack.reverse_z {
            put("itemReverseZIndex", true.into());
        }
    }
    if node.stack.is_some() || flows || node.kind == Kind::Text {
        put("layoutSizingHorizontal", sizing(node, parent, 0).into());
        put("layoutSizingVertical", sizing(node, parent, 1).into());
    }
    if flows && node.item.absolute {
        put("layoutPositioning", "ABSOLUTE".into());
    }
    if let Some(cell) = node.item.cell.filter(|_| flows) {
        let grid = parent.and_then(|p| p.stack.as_ref()).and_then(|s| s.grid.clone());
        let place = |list: &[Track], id: Id| list.iter().position(|t| t.id == id);
        if let Some(grid) = grid {
            put("gridColumn", json!(place(&grid.columns, cell.column)));
            put("gridRow", json!(place(&grid.rows, cell.row)));
            if cell.column_span > 1 {
                put("gridColumnSpan", cell.column_span.into());
            }
            if cell.row_span > 1 {
                put("gridRowSpan", cell.row_span.into());
            }
            for (key, align) in ["gridChildHorizontalAlign", "gridChildVerticalAlign"].into_iter().zip(cell.align) {
                if align != GridAlign::Auto {
                    put(key, align.public().into());
                }
            }
        }
    }
    for (keys, limit) in [(["minWidth", "minHeight"], node.item.min), (["maxWidth", "maxHeight"], node.item.max)] {
        for (key, value) in keys.into_iter().zip(limit) {
            if let Some(value) = value {
                put(key, round(value));
            }
        }
    }
    if node.item.aspect.is_some() {
        put("lockAspectRatio", true.into());
    }
    let free = parent.is_some_and(|p| matches!(p.kind, Kind::Frame | Kind::Component | Kind::Group)) && (!flows || node.item.absolute);
    if free && node.constraints != [Constraint::Min; 2] {
        put("constraints", json!({"horizontal": node.constraints[0].public(), "vertical": node.constraints[1].public()}));
    }
}

fn shape(out: &mut Object, node: &Node) {
    match &node.shape {
        Shape::Box => {}
        Shape::Arc([start, end, inner]) => {
            out.insert("arcData".into(), json!({"startingAngle": round(*start), "endingAngle": round(*end), "innerRadius": round(*inner)}));
        }
        Shape::Polygon(count) => {
            out.insert("pointCount".into(), (*count).into());
        }
        Shape::Star(count, inner) => {
            out.insert("pointCount".into(), (*count).into());
            out.insert("innerRadius".into(), round(*inner));
        }
        Shape::Boolean(op) => {
            out.insert("booleanOperation".into(), op.public().into());
        }
        // Points are long; `get_vector` returns them.
        Shape::Vector(net) => {
            out.insert("vertexCount".into(), net.vertices.len().into());
        }
    }
}

fn length(value: Length) -> Value {
    match value.unit {
        Unit::Pixels => round(value.value),
        Unit::Percent => format!("{}%", round(value.value)).into(),
        Unit::Raw => format!("{}%", round(value.value * 100.0)).into(),
    }
}

/// Style properties that differ from `base`, or all that matter when there is none.
pub fn style(style: &Style, base: Option<&Style>) -> Object {
    let mut out = Object::new();
    let mut put = |changed: bool, key: &str, value: Value| {
        if changed {
            out.insert(key.into(), value);
        }
    };
    let blank = Style::default();
    let from = base.unwrap_or(&blank);
    let first = base.is_none();
    put(first || style.font.family != from.font.family, "fontFamily", style.font.family.to_string().into());
    put(first || style.font.style != from.font.style, "fontStyle", style.font.style.to_string().into());
    put(first || style.size != from.size, "fontSize", round(style.size));
    let auto = style.line_height == Length::AUTO;
    put(style.line_height != from.line_height, "lineHeight", if auto { "AUTO".into() } else { length(style.line_height) });
    // Figma lays a text out without spacing when it is given in this unit.
    let spacing = |style: &Style| if style.letter_spacing.unit == Unit::Raw { Length::ZERO } else { style.letter_spacing };
    put(spacing(style) != spacing(from), "letterSpacing", length(spacing(style)));
    put(style.case != from.case, "textCase", style.case.public().into());
    put(style.decoration != from.decoration, "textDecoration", style.decoration.public().into());
    if style.fills != from.fills
        && let Some(fills) = &style.fills
    {
        put(true, "fills", show_paints(fills));
    }
    if style.link != from.link {
        put(true, "hyperlink", style.link.as_deref().map_or(Value::Null, Value::from));
    }
    if style.variations != from.variations {
        let axes = style.variations.iter().map(|(tag, v)| (String::from_utf8_lossy(tag).into_owned(), round(*v)));
        put(true, "fontVariations", Value::Object(axes.collect()));
    }
    out
}

/// All of a style that matters.
pub fn plain_style(given: &Style) -> Object {
    style(given, None)
}

fn letters(out: &mut Object, text: &TextBlock) {
    let own = style(&text.style, None);
    let fills_on_layer = out.get("fills").cloned();
    out.extend(own);
    if let Some(fills) = fills_on_layer.filter(|_| text.style.fills.is_none()) {
        out.insert("fills".into(), fills);
    }
    let mut put = |changed: bool, key: &str, value: Value| {
        if changed {
            out.insert(key.into(), value);
        }
    };
    put(text.align != AlignH::Left, "textAlignHorizontal", text.align.public().into());
    put(text.valign != AlignV::Top, "textAlignVertical", text.valign.public().into());
    put(true, "textAutoResize", text.resize.public().into());
    put(text.paragraph_spacing != 0.0, "paragraphSpacing", round(text.paragraph_spacing));
    put(text.paragraph_indent != 0.0, "paragraphIndent", round(text.paragraph_indent));
    put(text.truncate, "textTruncation", "ENDING".into());
    put(text.max_lines.is_some(), "maxLines", text.max_lines.into());
    put(text.trim, "leadingTrim", "CAP_HEIGHT".into());
    if !text.runs.is_empty() {
        let end = text.characters.encode_utf16().count() as u32;
        let ends = text.runs.iter().skip(1).map(|r| r.start).chain([end]);
        let spans = text.runs.iter().zip(ends).filter_map(|(run, end)| {
            let mut span = style(&run.style, Some(&text.style));
            if span.is_empty() {
                return None;
            }
            span.insert("start".into(), run.start.into());
            span.insert("end".into(), end.into());
            Some(Value::Object(span))
        });
        let spans: Vec<Value> = spans.collect();
        put(!spans.is_empty(), "styledRanges", spans.into());
    }
    if text.lines.iter().any(|l| *l != Line::default()) {
        let line = |l: &Line| json!({"type": l.list.public(), "indent": l.indent});
        put(true, "lists", text.lines.iter().map(line).collect());
    }
}

fn links(scene: &Scene, out: &mut Object, node: &Node) {
    let extra = &node.extra;
    if !extra.reactions.is_empty() {
        let one = |r: &Reaction| {
            let mut out = json!({"trigger": r.trigger.public(), "action": r.connection.public()});
            if let Some(target) = r.target {
                out["target"] = ids::show(scene, target).into();
                out["navigation"] = r.navigation.public().into();
            }
            if !r.url.is_empty() {
                out["url"] = r.url.to_string().into();
            }
            if r.transition != Transition::Instant {
                out["transition"] = r.transition.public().into();
                out["duration"] = round(r.duration);
                out["easing"] = r.easing.public().into();
            }
            if r.delay != 0.0 {
                out["delay"] = round(r.delay);
            }
            out
        };
        out.insert("reactions".into(), extra.reactions.iter().map(one).collect());
    }
    if extra.is_start {
        out.insert("isStartingPoint".into(), true.into());
    }
    if extra.scroll != [false; 2] {
        let name = match extra.scroll {
            [true, true] => "BOTH",
            [true, false] => "HORIZONTAL",
            _ => "VERTICAL",
        };
        out.insert("overflowDirection".into(), name.into());
    }
    if extra.overlay.place != OverlayPlace::Center {
        out.insert("overlayPositionType".into(), extra.overlay.place.public().into());
    }
    if extra.overlay.closes_outside {
        out.insert("overlayCloseOutside".into(), true.into());
    }
    if let Some(dim) = extra.overlay.dim {
        out.insert("overlayBackground".into(), show_color(dim).into());
    }
    if extra.fixed {
        out.insert("fixedWhenScrolling".into(), true.into());
    }
    if !extra.exports.is_empty() {
        let one = |e: &Export| json!({"format": e.format.public(), "suffix": &*e.suffix, "scale": round(e.scale)});
        out.insert("exportSettings".into(), extra.exports.iter().map(one).collect());
    }
}

fn bindings(out: &mut Object, node: &Node) {
    let extra = &node.extra;
    if let Some(styles) = &extra.styles {
        for (key, style) in [
            ("fillStyle", &styles.fill),
            ("strokeStyle", &styles.stroke),
            ("textStyle", &styles.text),
            ("effectStyle", &styles.effect),
            ("gridStyle", &styles.grid),
        ] {
            if let Some(style) = style {
                out.insert(key.into(), var_name(style).into());
            }
        }
    }
    if !extra.bindings.is_empty() {
        let bound = extra.bindings.iter().map(|(field, var)| (bound_name(field), Value::from(var_name(var))));
        out.insert("boundVariables".into(), Value::Object(bound.collect()));
    }
    if !extra.modes.is_empty() {
        let modes = extra.modes.iter().map(|(set, mode)| (var_name(set), Value::from(mode.to_string())));
        out.insert("variableModes".into(), Value::Object(modes.collect()));
    }
    if extra.style_kind != StyleKind::None {
        out.insert("styleType".into(), extra.style_kind.public().into());
        if !extra.style_description.is_empty() {
            out.insert("description".into(), extra.style_description.to_string().into());
        }
    }
}

pub fn prop_value(value: &PropValue) -> Value {
    match value {
        PropValue::Bool(on) => (*on).into(),
        PropValue::Text(text) => text.to_string().into(),
        PropValue::Swap(id) => id.to_string().into(),
        PropValue::Other(_) => value.slot_content().map(|id| id.to_string()).into(),
    }
}

fn parts(doc: &Document, out: &mut Object, node: &Node) {
    if let Some(component) = node.component() {
        if !component.description.is_empty() {
            out.insert("description".into(), component.description.to_string().into());
        }
        // What a variant repeats of its set is listed there.
        let own: Vec<_> = component.props.iter().filter(|p| p.parent.is_none()).collect();
        if !own.is_empty() {
            let one = |p: &&PropDef| {
                let mut out = json!({"id": p.id.to_string(), "name": &*p.name, "type": p.kind.public()});
                if let Some(value) = &p.value {
                    out["defaultValue"] = prop_value(value);
                }
                out
            };
            out.insert("componentPropertyDefinitions".into(), own.iter().map(one).collect());
        }
    }
    if !node.extra.prop_refs.is_empty() {
        let name = |f: PropField| match f {
            PropField::Visible => "visible",
            PropField::Text => "characters",
            PropField::Swap => "mainComponent",
            PropField::Slot => "slot",
        };
        let main = doc.ancestors(node.id).find(|n| n.kind == Kind::Component).map_or(Id::NONE, |n| n.id);
        let def = |r: &PropRef| crate::edit::property_of(doc, main, r.def).to_string();
        let refs = node.extra.prop_refs.iter().map(|r| (name(r.field).to_string(), Value::from(def(r))));
        out.insert("componentPropertyReferences".into(), Value::Object(refs.collect()));
    }
    let Some(instance) = node.instance().cloned() else { return };
    out.insert("mainComponent".into(), instance.main.to_string().into());
    if let Some(main) = doc.get(instance.main) {
        out.insert("mainComponentName".into(), main.name.to_string().into());
    }
    if instance.scale != 1.0 {
        out.insert("scaleFactor".into(), round(instance.scale));
    }
    if !instance.overrides.is_empty() {
        out.insert("overrideCount".into(), instance.overrides.len().into());
    }
    let values = component_values(doc, node);
    if !values.is_empty() {
        out.insert("componentProperties".into(), Value::Object(values));
    }
}

/// The named properties of a component or variant, including an instance's overrides.
pub(crate) fn component_values(doc: &Document, node: &Node) -> Object {
    let mut out = Object::new();
    let main = node.instance().map_or(node.id, |instance| instance.main);
    let given = |def: &PropDef| {
        let instance = node.instance()?;
        let is_given = |a: &&Assignment| [a.def, crate::edit::property_of(doc, instance.main, a.def)].contains(&def.id);
        instance.assignments.iter().find(is_given).map(|a| a.value.clone())
    };
    let (definitions, variant) = (definitions(doc, main), variant_values(doc, main));
    for def in &definitions {
        let value = if def.kind == PropKind::Variant {
            variant.iter().find(|(name, _)| *name == *def.name).map(|(_, value)| Value::from(value.as_str()))
        } else {
            given(def).or_else(|| def.value.clone()).map(|v| prop_value(&v))
        };
        out.insert(crate::edit::called(&definitions, def), value.unwrap_or(Value::Null));
    }
    out
}

/// Points of a vector layer, in its own coordinates.
pub fn vector(doc: &Document, scene: &mut Scene, id: Id) -> Option<Value> {
    let node = scene.node(doc, id)?;
    match &node.shape {
        Shape::Vector(net) => Some(show_network(net, node.size)),
        _ => None,
    }
}
