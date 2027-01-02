//! Node to fields: only what differs between two versions of a node.

use super::{paint::*, parts::*, text::*, *};
use crate::{blobs::Blobs, id::Id, network, node::*};
use std::sync::Arc;

/// The fields that turn `before` into `after`. `raw` is the record `before` was read from;
/// list entries keep the parts of it this engine does not know.
pub fn diff(before: &Node, after: &Node, raw: Option<&Fields>, blobs: &mut Blobs) -> Fields {
    let mut out = Fields::new();
    basic(&mut out, before, after);
    look(&mut out, before, after, raw);
    layout(&mut out, before, after);
    shape(&mut out, before, after, blobs);
    text_fields(&mut out, before, after);
    if !Arc::ptr_eq(&before.extra, &after.extra) {
        styles(&mut out, &before.extra, &after.extra, after.kind == Kind::Component);
        components(&mut out, before, after, raw);
        variables(&mut out, &before.extra, &after.extra);
        page(&mut out, before, after);
        prototype(&mut out, &before.extra, &after.extra, raw);
    }
    out
}

fn put(out: &mut Fields, changed: bool, key: &str, value: impl FnOnce() -> Value) {
    if changed {
        out.insert(key, value());
    }
}

fn basic(out: &mut Fields, a: &Node, b: &Node) {
    put(out, a.id != b.id, "guid", || write_id(b.id));
    put(out, (a.parent, &a.order) != (b.parent, &b.order) && !b.parent.is_none(), "parentIndex", || {
        object([("guid", write_id(b.parent)), ("position", Value::Str(b.order.to_string()))])
    });
    let is_new = a.id != b.id;
    put(out, (is_new || a.kind != b.kind) && b.kind != Kind::Other, "type", || {
        // The format has no group type of its own: a group is a frame that fits its content.
        wire(if b.kind == Kind::Group { "FRAME" } else { b.kind.wire() })
    });
    put(out, (a.kind == Kind::Group) != (b.kind == Kind::Group), "resizeToFit", || {
        Value::Bool(b.kind == Kind::Group)
    });
    put(out, is_new || a.name != b.name, "name", || Value::Str(b.name.to_string()));
    put(out, is_new || a.visible != b.visible, "visible", || Value::Bool(b.visible));
    put(out, a.locked != b.locked, "locked", || Value::Bool(b.locked));
    put(out, is_new || a.opacity != b.opacity, "opacity", || Value::Float(b.opacity));
    put(out, a.blend != b.blend, "blendMode", || wire(b.blend.wire()));
    let placed = !matches!(b.kind, Kind::Document | Kind::Variable | Kind::VariableSet);
    put(out, placed && (is_new && b.kind != Kind::Page || a.size != b.size), "size", || {
        vector(b.size[0], b.size[1])
    });
    put(out, placed && (is_new || a.transform != b.transform), "transform", || write_matrix(b.transform));
    let framed = matches!(b.kind, Kind::Frame | Kind::Group | Kind::Component | Kind::Instance);
    // Reading a new type resets this.
    put(out, framed && (is_new || a.kind != b.kind || a.clips != b.clips), "frameMaskDisabled", || Value::Bool(!b.clips));
    put(out, a.mask != b.mask, "mask", || Value::Bool(b.mask.is_some()));
    if a.mask != b.mask
        && let Some(kind) = b.mask
    {
        out.insert("maskType", wire(kind.wire()));
    }
}

fn look(out: &mut Fields, a: &Node, b: &Node, raw: Option<&Fields>) {
    let old = |key| raw.and_then(|r| r.get(key));
    put(out, a.fills != b.fills, "fillPaints", || write_paints(&b.fills, old("fillPaints")));
    put(out, a.strokes != b.strokes, "strokePaints", || write_paints(&b.strokes, old("strokePaints")));
    put(out, a.effects != b.effects, "effects", || write_effects(&b.effects, old("effects")));
    let is_new = a.id != b.id;
    if is_new || a.stroke != b.stroke {
        let (s, t) = (&a.stroke, &b.stroke);
        put(out, is_new || s.weight != t.weight, "strokeWeight", || Value::Float(t.weight));
        put(out, is_new || s.align != t.align, "strokeAlign", || wire(t.align.wire()));
        put(out, is_new || s.join != t.join, "strokeJoin", || wire(t.join.wire()));
        put(out, s.cap != t.cap, "strokeCap", || wire(t.cap.wire()));
        put(out, s.miter != t.miter, "miterLimit", || Value::Float(t.miter));
        put(out, s.dash != t.dash, "dashPattern", || {
            Value::Array(t.dash.iter().copied().map(Value::Float).collect())
        });
        put(out, is_new || s.takes_space != t.takes_space, "bordersTakeSpace", || {
            Value::Bool(t.takes_space)
        });
        if s.sides != t.sides {
            out.insert("borderStrokeWeightsIndependent", Value::Bool(t.sides.is_some()));
            let keys = ["borderTopWeight", "borderRightWeight", "borderBottomWeight", "borderLeftWeight"];
            for (key, side) in keys.into_iter().zip(t.sides.unwrap_or([t.weight; 4])) {
                out.insert(key, Value::Float(side));
            }
        }
    }
    if a.corners != b.corners {
        let even = b.corners.iter().all(|c| *c == b.corners[0]);
        out.insert("cornerRadius", Value::Float(if even { b.corners[0] } else { 0.0 }));
        out.insert("rectangleCornerRadiiIndependent", Value::Bool(!even));
        let keys = [
            "rectangleTopLeftCornerRadius",
            "rectangleTopRightCornerRadius",
            "rectangleBottomRightCornerRadius",
            "rectangleBottomLeftCornerRadius",
        ];
        for (key, corner) in keys.into_iter().zip(b.corners) {
            out.insert(key, Value::Float(corner));
        }
    }
    put(out, a.smoothing != b.smoothing, "cornerSmoothing", || Value::Float(b.smoothing));
}

fn sizing(hug: bool) -> Value {
    wire(if hug { "RESIZE_TO_FIT_WITH_IMPLICIT_SIZE" } else { "FIXED" })
}

fn limits(limit: [Option<f32>; 2], open: f32) -> Value {
    object([("value", vector(limit[0].unwrap_or(open), limit[1].unwrap_or(open)))])
}

fn layout(out: &mut Fields, a: &Node, b: &Node) {
    if a.stack != b.stack {
        stack(out, a.stack.as_deref(), b.stack.as_deref());
    }
    if a.item != b.item {
        let (s, t) = (&a.item, &b.item);
        put(out, s.grow != t.grow, "stackChildPrimaryGrow", || Value::Float(t.grow));
        put(out, s.align != t.align, "stackChildAlignSelf", || wire(t.align.wire()));
        put(out, s.absolute != t.absolute, "stackPositioning", || {
            wire(if t.absolute { "ABSOLUTE" } else { "AUTO" })
        });
        put(out, s.min != t.min, "minSize", || limits(t.min, 0.0));
        put(out, s.max != t.max, "maxSize", || limits(t.max, f32::MAX));
        put(out, s.aspect != t.aspect, "targetAspectRatio", || match t.aspect {
            Some([w, h]) => object([("value", vector(w, h))]),
            None => object([]),
        });
        if s.cell != t.cell
            && let Some(cell) = t.cell
        {
            out.insert("gridColumnAnchor", write_id(cell.column));
            out.insert("gridRowAnchor", write_id(cell.row));
            out.insert("gridColumnSpan", Value::Uint(cell.column_span));
            out.insert("gridRowSpan", Value::Uint(cell.row_span));
            out.insert("gridChildHorizontalAlign", wire(cell.align[0].wire()));
            out.insert("gridChildVerticalAlign", wire(cell.align[1].wire()));
        }
    }
    let [ax, ay] = a.constraints;
    let [bx, by] = b.constraints;
    put(out, ax != bx, "horizontalConstraint", || wire(bx.wire()));
    put(out, ay != by, "verticalConstraint", || wire(by.wire()));
}

fn stack(out: &mut Fields, a: Option<&Stack>, b: Option<&Stack>) {
    let Some(t) = b else {
        out.insert("stackMode", wire("NONE"));
        return;
    };
    let blank = Stack::default();
    let s = a.unwrap_or(&blank);
    let is_new = a.is_none();
    put(out, is_new || s.axis != t.axis, "stackMode", || wire(t.axis.wire()));
    put(out, is_new || s.gap != t.gap, "stackSpacing", || Value::Float(t.gap));
    // Without a value of its own it follows the other gap, which the format cannot say.
    let counter = |s: &Stack| s.counter_gap.unwrap_or(s.gap);
    put(out, is_new || counter(s) != counter(t), "stackCounterSpacing", || {
        Value::Float(counter(t))
    });
    let keys = ["stackVerticalPadding", "stackPaddingRight", "stackPaddingBottom", "stackHorizontalPadding"];
    for (i, key) in keys.into_iter().enumerate() {
        put(out, is_new || s.padding[i] != t.padding[i], key, || Value::Float(t.padding[i]));
    }
    put(out, is_new || s.hug_primary != t.hug_primary, "stackPrimarySizing", || sizing(t.hug_primary));
    put(out, is_new || s.hug_counter != t.hug_counter, "stackCounterSizing", || sizing(t.hug_counter));
    put(out, is_new || s.justify != t.justify, "stackPrimaryAlignItems", || wire(t.justify.wire()));
    put(out, is_new || s.align != t.align, "stackCounterAlignItems", || wire(t.align.wire()));
    put(out, is_new || s.wrap != t.wrap, "stackWrap", || wire(if t.wrap { "WRAP" } else { "NO_WRAP" }));
    put(out, is_new || s.lines_between != t.lines_between, "stackCounterAlignContent", || {
        wire(if t.lines_between { "SPACE_BETWEEN" } else { "AUTO" })
    });
    put(out, is_new || s.reverse_z != t.reverse_z, "stackReverseZIndex", || Value::Bool(t.reverse_z));
    if s.grid != t.grid
        && let Some(grid) = &t.grid
    {
        for (order, sizes, list) in [
            ("gridColumns", "gridColumnsSizing", &grid.columns),
            ("gridRows", "gridRowsSizing", &grid.rows),
        ] {
            out.insert(order, tracks(list, |t| ("position", Value::Str(t.order.to_string()))));
            out.insert(sizes, tracks(list, |t| ("trackSize", track_size(t))));
        }
        out.insert("gridColumnGap", Value::Float(grid.column_gap));
        out.insert("gridRowGap", Value::Float(grid.row_gap));
    }
}

fn tracks(list: &[Track], part: impl Fn(&Track) -> (&'static str, Value)) -> Value {
    let entries = list.iter().map(|t| object([("id", write_id(t.id)), part(t)]));
    object([("entries", Value::Array(entries.collect()))])
}

fn track_size(track: &Track) -> Value {
    let part = |(kind, value): (TrackKind, f32)| {
        object([("type", wire(kind.wire())), ("value", Value::Float(value))])
    };
    object([("minSizing", part(track.min)), ("maxSizing", part(track.max))])
}

fn text_fields(out: &mut Fields, a: &Node, b: &Node) {
    let Some(t) = b.text() else { return };
    let blank = Arc::default();
    let s = a.text().unwrap_or(&blank);
    let is_new = a.id != b.id;
    if !is_new && s == t {
        return;
    }
    write_style(out, &s.style, &t.style);
    write_block(out, s, t);
    if is_new {
        // Readers assume other defaults for these four, so a new text always states them.
        out.insert("fontSize", Value::Float(t.style.size));
        out.insert("lineHeight", write_length(t.style.line_height));
        out.insert("textAutoResize", wire(t.resize.wire()));
        // Texts that do not name these are laid out the way Figma did it years ago.
        out.insert("textUserLayoutVersion", Value::Uint(5));
        out.insert("textExplicitLayoutVersion", Value::Uint(1));
        out.insert("textBidiVersion", Value::Uint(1));
        write_style(out, &Style { font: Font { family: "".into(), style: "".into() }, ..Style::clone(&t.style) }, &t.style);
    }
    let rebased = rebase(&s.runs, &s.style, &t.style);
    if is_new || s.characters != t.characters || s.lines != t.lines || rebased != t.runs {
        out.insert("textData", write_data(t));
    }
}

fn paths(outline: Option<&Arc<Outline>>, blobs: &mut Blobs) -> Value {
    let list = outline.map_or(&[][..], |o| &o.paths);
    let path = |(odd, style, bytes): &(bool, u32, Arc<[u8]>)| {
        object([
            ("windingRule", wire(if *odd { "ODD" } else { "NONZERO" })),
            ("commandsBlob", Value::Uint(blobs.put(bytes))),
            ("styleID", Value::Uint(*style)),
        ])
    };
    Value::Array(list.iter().map(path).collect())
}

fn shape(out: &mut Fields, a: &Node, b: &Node, blobs: &mut Blobs) {
    if a.shape != b.shape {
        match &b.shape {
            Shape::Box => {}
            Shape::Arc([start, end, inner]) => {
                out.insert(
                    "arcData",
                    object([
                        ("startingAngle", Value::Float(*start)),
                        ("endingAngle", Value::Float(*end)),
                        ("innerRadius", Value::Float(*inner)),
                    ]),
                );
            }
            Shape::Polygon(count) => {
                out.insert("count", Value::Uint(*count));
            }
            Shape::Star(count, ratio) => {
                out.insert("count", Value::Uint(*count));
                out.insert("starInnerScale", Value::Float(*ratio));
            }
            Shape::Boolean(op) => {
                out.insert("booleanOperation", wire(op.wire()));
            }
            Shape::Vector(net) => {
                let mut data = Fields::new();
                data.insert("vectorNetworkBlob", Value::Uint(blobs.put(&network::encode(net))));
                data.insert("normalizedSize", vector(net.size.width as f32, net.size.height as f32));
                if !net.styles.is_empty() {
                    data.insert("styleOverrideTable", Value::Array(net.styles.iter().map(vector_style).collect()));
                }
                out.insert("vectorData", Value::Object(data));
            }
        }
    }
    let (s, t) = (&a.extra, &b.extra);
    put(out, s.fill_outline != t.fill_outline, "fillGeometry", || paths(t.fill_outline.as_ref(), blobs));
    put(out, s.stroke_outline != t.stroke_outline, "strokeGeometry", || {
        paths(t.stroke_outline.as_ref(), blobs)
    });
}

fn vector_style(style: &VectorStyle) -> Value {
    let mut out = Fields::new();
    out.insert("styleID", Value::Uint(style.id));
    if let Some(cap) = style.cap {
        out.insert("strokeCap", wire(cap.wire()));
    }
    if let Some(join) = style.join {
        out.insert("strokeJoin", wire(join.wire()));
    }
    if let Some(radius) = style.radius {
        out.insert("cornerRadius", Value::Float(radius));
    }
    if let Some(fills) = &style.fills {
        out.insert("fillPaints", write_paints(fills, None));
    }
    Value::Object(out)
}

/// The format has no way to say “no style”, only a reference to nothing.
fn reference(value: Option<&VarRef>) -> Value {
    value.map_or_else(|| write_ref(&VarRef::Id(Id::NONE)), write_ref)
}

fn styles(out: &mut Fields, a: &Extra, b: &Extra, is_component: bool) {
    let blank = Arc::default();
    let (s, t) = (a.styles.as_ref().unwrap_or(&blank), b.styles.as_ref().unwrap_or(&blank));
    for (key, old, new) in [
        ("styleIdForFill", &s.fill, &t.fill),
        ("styleIdForStrokeFill", &s.stroke, &t.stroke),
        ("styleIdForText", &s.text, &t.text),
        ("styleIdForEffect", &s.effect, &t.effect),
        ("styleIdForGrid", &s.grid, &t.grid),
    ] {
        put(out, old != new, key, || reference(new.as_ref()));
    }
    put(out, a.fills_slot != b.fills_slot, "isSlotContent", || Value::Bool(b.fills_slot));
    put(out, a.style_kind != b.style_kind, "styleType", || wire(b.style_kind.wire()));
    put(out, a.style_description != b.style_description, "styleDescription", || Value::Str(b.style_description.to_string()));
    put(out, a.override_key != b.override_key && b.override_key.is_some(), "overrideKey", || {
        write_id(b.override_key.unwrap_or(Id::NONE))
    });
    if a.source != b.source
        && let Some(new) = &b.source
    {
        let old = a.source.as_deref().cloned().unwrap_or_default();
        let version = if is_component { "sharedSymbolVersion" } else { "version" };
        put(out, old.library != new.library, "sourceLibraryKey", || Value::Str(new.library.to_string()));
        put(out, old.id != new.id, "publishID", || write_id(new.id));
        put(out, old.version != new.version, version, || Value::Str(new.version.to_string()));
    }
}

/// The value of a component property, which records spell twice: under `key` and in `varValue`.
fn write_prop_value(value: &PropValue, key: &str) -> Fields {
    let twice = |plain: Value, name: &str, value: Value, kind| [(key, plain), ("varValue", typed(name, value, kind))].into_iter().collect();
    match value {
        PropValue::Bool(flag) => twice(object([("boolValue", Value::Bool(*flag))]), "boolValue", Value::Bool(*flag), "BOOLEAN"),
        PropValue::Text(text) => {
            let text = object([("characters", Value::Str(text.to_string()))]);
            twice(object([("textValue", text.clone())]), "textDataValue", text, "TEXT_DATA")
        }
        PropValue::Swap(id) => {
            twice(object([("guidValue", write_id(*id))]), "symbolIdValue", object([("guid", write_id(*id))]), "SYMBOL_ID")
        }
        PropValue::Other(entry) => match &**entry {
            Value::Object(fields) => fields.clone(),
            _ => Fields::new(),
        },
    }
}

/// How an instance names the frame whose layers fill one of its slots.
pub(crate) fn write_slot(frame: Id) -> Value {
    object([("varValue", typed("slotContentIdValue", object([("guid", write_id(frame))]), "SLOT_CONTENT_ID"))])
}

/// An entry the file has for the same value stays as it is.
fn write_assignment(given: &Assignment, known: &[Value]) -> Value {
    if let Some(old) = known.iter().find(|v| super::read::components::assignment(v).as_ref() == Some(given)) {
        return old.clone();
    }
    let mut out = write_prop_value(&given.value, "value");
    out.insert("defID", write_id(given.def));
    Value::Object(out)
}

fn components(out: &mut Fields, a: &Node, b: &Node, raw: Option<&Fields>) {
    let (s, t) = (&a.extra, &b.extra);
    // Kept for older readers. `variables` writes what counts, and slots only there.
    put(out, s.prop_refs != t.prop_refs, "componentPropRefs", || {
        let entry = |r: &PropRef| {
            object([("defID", write_id(r.def)), ("componentPropNodeField", wire(r.field.wire()))])
        };
        Value::Array(t.prop_refs.iter().filter(|r| r.field != PropField::Slot).map(entry).collect())
    });
    if s.component != t.component
        && let Some(new) = &t.component
    {
        let blank = Arc::default();
        let old = s.component.as_ref().unwrap_or(&blank);
        put(out, old.key != new.key, "componentKey", || Value::Str(new.key.to_string()));
        put(out, old.description != new.description, "symbolDescription", || {
            Value::Str(new.description.to_string())
        });
        put(out, old.is_set != new.is_set, "isStateGroup", || Value::Bool(new.is_set));
        put(out, old.props != new.props, "componentPropDefs", || {
            let known = raw.and_then(|r| r.get("componentPropDefs")).map_or(&[][..], items);
            Value::Array(new.props.iter().map(|p| prop_def(p, known)).collect())
        });
        put(out, old.variant != new.variant, "variantPropSpecs", || {
            let entry = |(def, value): &(Id, crate::node::Text)| {
                object([("propDefId", write_id(*def)), ("value", Value::Str(value.to_string()))])
            };
            Value::Array(new.variant.iter().map(entry).collect())
        });
    }
    if s.instance != t.instance
        && let Some(new) = &t.instance
    {
        instance(out, s.instance.as_deref(), new, raw);
    }
}

fn prop_def(def: &PropDef, known: &[Value]) -> Value {
    if let Some(parent) = def.parent {
        // A variant only repeats that its set has the property. Figma ignores the set when there is more.
        return object([("id", write_id(def.id)), ("parentPropDefId", write_id(parent))]);
    }
    let old = known.iter().find(|v| v.get("id").and_then(read_id) == Some(def.id));
    let mut out = match old {
        Some(Value::Object(fields)) => fields.clone(),
        _ => Fields::new(),
    };
    out.insert("id", write_id(def.id));
    out.insert("name", Value::Str(def.name.to_string()));
    out.insert("type", wire(def.kind.wire()));
    out.insert("sortPosition", Value::Str(def.order.to_string()));
    let default = match &def.value {
        Some(value) => write_prop_value(value, "initialValue"),
        None if def.kind == PropKind::Slot => write_prop_value(&PropValue::slot(Id::NONE), "initialValue"),
        // Which variant is shown first is up to their order, so files hold an empty value.
        None if def.kind == PropKind::Variant => {
            let text = typed("textValue", Value::Str(String::new()), "STRING");
            [("initialValue", Value::Object(Fields::new())), ("varValue", text)].into_iter().collect()
        }
        None => Fields::new(),
    };
    out.extend(default);
    Value::Object(out)
}

fn instance(out: &mut Fields, old: Option<&Instance>, new: &Instance, raw: Option<&Fields>) {
    let blank = Instance::default();
    let old = old.unwrap_or(&blank);
    if (old.main, old.scale, &old.overrides) != (new.main, new.scale, &new.overrides) {
        let mut data = match raw.and_then(|r| r.get("symbolData")) {
            Some(Value::Object(fields)) => fields.clone(),
            _ => Fields::new(),
        };
        data.insert("symbolID", write_id(new.main));
        data.insert("uniformScaleFactor", Value::Float(new.scale));
        data.insert("symbolOverrides", Value::Array(new.overrides.iter().map(entry).collect()));
        out.insert("symbolData", Value::Object(data));
    }
    put(out, old.assignments != new.assignments, "componentPropAssignments", || {
        let known = raw.and_then(|r| r.get("componentPropAssignments")).map_or(&[][..], items);
        Value::Array(new.assignments.iter().map(|a| write_assignment(a, known)).collect())
    });
    // The cache holds sizes for the previous content. Without it readers lay the instance out.
    put(out, old.derived != new.derived, "derivedSymbolData", || {
        Value::Array(new.derived.iter().map(entry).collect())
    });
}

fn entry(change: &Override) -> Value {
    let mut fields = Fields::with_capacity(change.fields.len() + 1);
    let path = change.path.iter().map(|id| write_id(*id)).collect();
    fields.insert("guidPath", object([("guids", Value::Array(path))]));
    for (key, value) in change.fields.iter() {
        fields.insert(key, value.clone());
    }
    Value::Object(fields)
}

/// A value together with its kind, as variables and component properties hold it.
fn typed(name: &str, value: Value, kind: &'static str) -> Value {
    object([("value", object([(name, value)])), ("dataType", wire(kind)), ("resolvedDataType", wire(kind))])
}

/// The data of a variable for a value.
pub fn write_value(value: &VarValue, kind: VarKind) -> Value {
    match value {
        VarValue::Float(n) => typed("floatValue", Value::Float(*n), "FLOAT"),
        VarValue::Color(c) => typed("colorValue", write_color(*c), "COLOR"),
        VarValue::String(t) => typed("textValue", Value::Str(t.to_string()), "STRING"),
        VarValue::Boolean(b) => typed("boolValue", Value::Bool(*b), "BOOLEAN"),
        VarValue::Alias(var) => write_alias(var, kind.wire()),
        VarValue::Made(data) => Value::clone(data),
    }
}

/// Resolved type a binding to `field` has.
fn field_type(field: &str) -> &'static str {
    match field {
        "VISIBLE" => "BOOLEAN",
        "TEXT_DATA" | "FONT_FAMILY" | "FONT_STYLE" => "STRING",
        _ => "FLOAT",
    }
}

/// What gives the properties of a layer their values: variables, and properties of its component.
/// Only what differs, as `lay_over` and the reader merge by property.
fn bindings(a: &Extra, b: &Extra) -> Vec<Value> {
    let field = |field: &str| ("variableField", Value::Enum(crate::kiwi::intern(field)));
    let bound = b.bindings.iter().filter(|bound| !a.bindings.contains(bound));
    let bound = bound.map(|(f, var)| object([("variableData", write_alias(var, field_type(f))), field(f)]));
    let tied = b.prop_refs.iter().filter(|link| !a.prop_refs.contains(link)).map(|link| {
        let kind = match link.field {
            PropField::Visible => "BOOLEAN",
            PropField::Text => "TEXT_DATA",
            PropField::Swap => "SYMBOL_ID",
            PropField::Slot => "SLOT_CONTENT_ID",
        };
        let value = object([("propRefValue", object([("defId", write_id(link.def))]))]);
        let data = object([("value", value), ("dataType", wire("PROP_REF")), ("resolvedDataType", wire(kind))]);
        object([("variableData", data), field(link.field.wire())])
    });
    let names = |x: &'_ Extra| -> Vec<crate::node::Text> {
        x.bindings.iter().map(|(f, _)| f.clone()).chain(x.prop_refs.iter().map(|link| link.field.wire().into())).collect()
    };
    let now = names(b);
    let gone = names(a).into_iter().filter(|f| !now.contains(f)).map(|f| object([field(&f)])).collect::<Vec<_>>();
    bound.chain(tied).chain(gone).collect()
}

fn variables(out: &mut Fields, a: &Extra, b: &Extra) {
    if a.bindings != b.bindings || a.prop_refs != b.prop_refs {
        let entries = bindings(a, b);
        put(out, !entries.is_empty(), BINDINGS, || object([("entries", Value::Array(entries))]));
    }
    put(out, a.modes != b.modes, "variableModeBySetMap", || {
        let entry = |(set, mode): &(VarRef, Id)| {
            object([("variableSetID", write_ref(set)), ("variableModeID", write_id(*mode))])
        };
        object([("entries", Value::Array(b.modes.iter().map(entry).collect()))])
    });
    if a.variable != b.variable
        && let Some(new) = &b.variable
    {
        let blank = Arc::default();
        let old = a.variable.as_ref().unwrap_or(&blank);
        put(out, old.set != new.set, "variableSetID", || write_ref(&new.set));
        out.insert("variableResolvedType", wire(new.kind.wire()));
        put(out, old.values != new.values, "variableDataValues", || {
            let entry = |(mode, value): &(Id, VarValue)| {
                object([("modeID", write_id(*mode)), ("variableData", write_value(value, new.kind))])
            };
            object([("entries", Value::Array(new.values.iter().map(entry).collect()))])
        });
        put(out, old.order != new.order, "sortPosition", || Value::Str(new.order.to_string()));
        put(out, old.key != new.key, "key", || Value::Str(new.key.to_string()));
    }
    if a.variable_set != b.variable_set
        && let Some(new) = &b.variable_set
    {
        let mode = |(id, name, order): &(Id, crate::node::Text, crate::node::Text)| {
            object([
                ("id", write_id(*id)),
                ("name", Value::Str(name.to_string())),
                ("sortPosition", Value::Str(order.to_string())),
            ])
        };
        out.insert("variableSetModes", Value::Array(new.modes.iter().map(mode).collect()));
        put(out, !new.key.is_empty(), "key", || Value::Str(new.key.to_string()));
    }
}

fn page(out: &mut Fields, a: &Node, b: &Node) {
    let (Some(new), old) = (&b.extra.page, a.extra.page.as_deref().cloned().unwrap_or_default()) else {
        return;
    };
    if old.background != new.background {
        out.insert("backgroundColor", write_color(new.background));
        out.insert("backgroundEnabled", Value::Bool(true));
        out.insert("backgroundOpacity", Value::Float(new.background.0[3]));
    }
    put(out, old.is_divider != new.is_divider, "isPageDivider", || Value::Bool(new.is_divider));
    put(out, old.internal != new.internal, "internalOnly", || Value::Bool(new.internal));
    put(out, old.guides != new.guides, "guides", || {
        let entry = |(x, offset): &(bool, f32)| {
            object([("axis", wire(if *x { "X" } else { "Y" })), ("offset", Value::Float(*offset))])
        };
        Value::Array(new.guides.iter().map(entry).collect())
    });
}

fn prototype(out: &mut Fields, a: &Extra, b: &Extra, raw: Option<&Fields>) {
    put(out, a.reactions != b.reactions, "prototypeInteractions", || {
        let known = raw.and_then(|r| r.get("prototypeInteractions")).map_or(&[][..], items);
        Value::Array(b.reactions.iter().map(|r| reaction(r, r.origin.of(known))).collect())
    });
    put(out, a.is_start != b.is_start, "prototypeStartingPoint", || {
        if b.is_start { object([("name", Value::Str("Flow 1".into())), ("position", Value::Str("!".into()))]) } else { object([]) }
    });
    put(out, a.dev_status != b.dev_status, "sectionStatusInfo", || object([("status", wire(b.dev_status.wire()))]));
    let (was, now) = (a.overlay, b.overlay);
    put(out, was.place != now.place, "overlayPositionType", || wire(now.place.wire()));
    put(out, was.closes_outside != now.closes_outside, "overlayBackgroundInteraction", || {
        wire(if now.closes_outside { "CLOSE_ON_CLICK_OUTSIDE" } else { "NONE" })
    });
    put(out, was.dim != now.dim, "overlayBackgroundAppearance", || match now.dim {
        Some(dim) => object([("backgroundType", wire("SOLID_COLOR")), ("backgroundColor", write_color(dim))]),
        None => object([("backgroundType", wire("NONE"))]),
    });
    put(out, a.scroll != b.scroll, "scrollDirection", || {
        wire(match b.scroll {
            [true, true] => "BOTH",
            [true, false] => "HORIZONTAL",
            [false, true] => "VERTICAL",
            _ => "NONE",
        })
    });
    put(out, a.fixed != b.fixed, "scrollBehavior", || {
        wire(if b.fixed { "FIXED_WHEN_CHILD_OF_SCROLLING_FRAME" } else { "SCROLLS" })
    });
    put(out, a.lens != b.lens || a.own != b.own, "pluginData", || {
        own::write(b, raw.and_then(|r| r.get("pluginData")).map_or(&[][..], items))
    });
    put(out, a.grids != b.grids, "layoutGrids", || super::grids::write(&b.grids, raw.and_then(|r| r.get("layoutGrids"))));
    put(out, a.profile != b.profile, "documentColorProfile", || wire(b.profile.wire()));
    put(out, a.exports != b.exports, "exportSettings", || {
        let known = raw.and_then(|r| r.get("exportSettings")).map_or(&[][..], items);
        Value::Array(b.exports.iter().map(|e| export(e, e.origin.of(known))).collect())
    });
}

fn fields_of(value: Option<&Value>) -> Fields {
    match value {
        Some(Value::Object(fields)) => fields.clone(),
        _ => Fields::new(),
    }
}

fn reaction(r: &Reaction, raw: Option<&Value>) -> Value {
    let mut out = fields_of(raw);
    let mut event = fields_of(raw.and_then(|v| v.get("event")));
    event.insert("interactionType", wire(r.trigger.wire()));
    event.insert("transitionTimeout", Value::Float(r.delay));
    let known = raw.and_then(|v| v.get("actions")).map_or(&[][..], items);
    let mut action = fields_of(known.first());
    action.insert("connectionType", wire(r.connection.wire()));
    match r.target {
        Some(id) => action.insert("transitionNodeID", write_id(id)),
        None => action.shift_remove("transitionNodeID"),
    };
    action.insert("connectionURL", Value::Str(r.url.to_string()));
    action.insert("navigationType", wire(r.navigation.wire()));
    action.insert("transitionType", wire(r.transition.wire()));
    action.insert("transitionDuration", Value::Float(r.duration));
    action.insert("easingType", wire(r.easing.wire()));
    let mut actions = vec![Value::Object(action)];
    actions.extend(known.iter().skip(1).cloned());
    out.insert("event", Value::Object(event));
    out.insert("actions", Value::Array(actions));
    Value::Object(out)
}

fn export(e: &Export, raw: Option<&Value>) -> Value {
    let mut out = fields_of(raw);
    out.insert("imageType", wire(e.format.wire()));
    out.insert("suffix", Value::Str(e.suffix.to_string()));
    let sized = raw.and_then(|v| v.get("constraint")).and_then(|c| name_at(c, "type"));
    if sized.is_none_or(|kind| kind == "CONTENT_SCALE") {
        out.insert(
            "constraint",
            object([("type", wire("CONTENT_SCALE")), ("value", Value::Float(e.scale))]),
        );
    }
    Value::Object(out)
}
