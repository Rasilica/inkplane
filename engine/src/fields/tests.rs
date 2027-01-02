//! Bindings to variables, as files written by Figma hold them.

use super::{parts::{write_alias, write_id}, *};
use crate::{blobs::Blobs, fig::Origin, id::Id, network, node::*};
use kurbo::Point;
use serde_json::json;
use std::sync::Arc;

const NUMBER: Id = Id::new(1, 4);
const FLAG: Id = Id::new(1, 5);
const SCALED: Id = Id::new(1, 6);

fn alias(id: Id) -> Value {
    write_alias(&VarRef::Id(id), "FLOAT")
}

fn made(function: &'static str, arguments: Vec<Value>) -> Value {
    let made = object([("expressionFunction", wire(function)), ("expressionArguments", Value::Array(arguments))]);
    object([("value", object([("expressionValue", made)])), ("dataType", wire("EXPRESSION"))])
}

fn entry(field: &'static str, data: Value) -> Value {
    object([("variableData", data), ("variableField", wire(field))])
}

fn map(entries: Vec<Value>) -> Value {
    object([("entries", Value::Array(entries))])
}

/// The data of each entry of a map, by its property.
fn entries<'a>(record: &'a Fields, key: &str) -> Vec<(&'a str, Option<&'a Value>)> {
    let entries = items(record.get(key).unwrap().get("entries").unwrap());
    entries.iter().map(|e| (name_at(e, "variableField").unwrap(), e.get("variableData"))).collect()
}

fn bound(node: &Node) -> Vec<(&str, Id)> {
    let id = |var: &VarRef| match var { VarRef::Id(id) => *id, VarRef::Key(_) => Id::NONE };
    node.extra.bindings.iter().map(|(field, var)| (&**field, id(var))).collect()
}

#[test]
fn a_changed_binding_leaves_the_others_as_the_file_has_them() {
    let (origin, mut blobs) = (Origin::blank(), Blobs::default());
    let two = object([("value", object([("floatValue", Value::Float(2.0))])), ("dataType", wire("FLOAT"))]);
    let prop = object([("value", object([("propRefValue", object([("defId", write_id(Id::new(1, 9)))]))])), ("dataType", wire("PROP_REF"))]);
    let shown = made("IS_TRUTHY", vec![alias(FLAG)]);
    let wide = made("MULTIPLY", vec![two, alias(SCALED)]);
    let mut record = Fields::new();
    record.insert("guid", write_id(Id::new(1, 7)));
    record.insert("type", wire("TEXT"));
    record.insert(BINDINGS, map(vec![entry("OPACITY", alias(NUMBER)), entry("WIDTH", alias(SCALED)), entry("HEIGHT", alias(NUMBER))]));
    record.insert(NEWER_BINDINGS, map(vec![
        entry("OPACITY", alias(NUMBER)), entry("VISIBLE", shown.clone()), entry("WIDTH", wide.clone()),
        entry("FONT_SIZE", made("KEYFRAME", vec![alias(NUMBER), alias(FLAG)])),
        object([("variableField", wire("HEIGHT"))]), entry("TEXT_DATA", prop.clone()),
    ]));

    let node = origin.node(&record, &blobs);
    // The newer map wins: a scaled width keeps its stored value, and the height is free.
    assert_eq!(bound(&node), [("OPACITY", NUMBER), ("VISIBLE", FLAG), ("FONT_SIZE", NUMBER)]);
    assert_eq!(node.extra.prop_refs.len(), 1);
    assert_eq!(origin.record(&node, &mut blobs), origin.raw_of(&node).unwrap());

    let mut after = node.clone();
    let kept = node.extra.bindings.iter().filter(|(f, _)| **f != *"OPACITY").cloned();
    after.extra_mut().bindings = kept.chain([("CORNER_RADIUS".into(), VarRef::Id(NUMBER))]).collect();
    let saved = origin.record(&after, &mut blobs);
    let newer = entries(&saved, NEWER_BINDINGS);
    for (field, data) in [("VISIBLE", Some(&shown)), ("WIDTH", Some(&wide)), ("TEXT_DATA", Some(&prop)), ("OPACITY", None)] {
        assert!(newer.contains(&(field, data)), "{field}");
    }
    for key in [BINDINGS, NEWER_BINDINGS] {
        let all = entries(&saved, key);
        assert!(all.iter().any(|(f, data)| *f == "CORNER_RADIUS" && data.is_some()));
        assert_eq!(all.iter().filter(|(f, _)| *f == "OPACITY").collect::<Vec<_>>(), [&("OPACITY", None)]);
    }
    let again = origin.node(&saved, &blobs);
    let sorted = |node: &Node| { let mut all = bound(node).into_iter().map(|(f, id)| (f.to_owned(), id)).collect::<Vec<_>>(); all.sort(); all };
    assert_eq!(sorted(&again), sorted(&after));
    assert_eq!(again.extra.prop_refs, node.extra.prop_refs);
    // What another person receives leads to the same layer.
    let patch = diff(&node, &after, None, &mut blobs);
    for patched in [origin.patched(&node, &patch, &mut blobs), { let mut out = node.clone(); apply(&mut out, &patch, &blobs); out }] {
        assert_eq!(sorted(&patched), sorted(&after));
    }
}

#[test]
fn a_changed_component_property_leaves_the_others_as_the_file_has_them() {
    let (origin, mut blobs) = (Origin::blank(), Blobs::default());
    let (slot, count, label, shown) = (Id::new(9, 1), Id::new(9, 2), Id::new(9, 3), Id::new(9, 4));
    let given = |def, key, value| object([("defID", write_id(def)), (key, value)]);
    let data = |key, value, kind| object([("value", object([(key, value)])), ("dataType", wire(kind))]);
    let filled = given(slot, "varValue", data("slotContentIdValue", object([("guid", write_id(Id::new(1, 8)))]), "SLOT_CONTENT_ID"));
    let number = given(count, "value", object([("floatValue", Value::Float(3.0))]));
    let text = given(label, "varValue", data("textDataValue", object([("characters", Value::Str("저장".into()))]), "TEXT_DATA"));
    let flag = given(shown, "value", object([("boolValue", Value::Bool(true))]));
    let mut record = Fields::new();
    record.insert("guid", write_id(Id::new(1, 7)));
    record.insert("type", wire("INSTANCE"));
    record.insert("symbolData", object([("symbolID", write_id(Id::new(1, 2)))]));
    record.insert("componentPropAssignments", Value::Array(vec![filled.clone(), number.clone(), text.clone(), flag]));
    let node = origin.node(&record, &blobs);
    assert_eq!(node.instance().unwrap().assignments[0].value.slot_content(), Some(Id::new(1, 8)));

    let mut after = node.clone();
    give(&mut after, shown, PropValue::Bool(false));
    let saved = origin.record(&after, &mut blobs);
    assert_eq!(items(saved.get("componentPropAssignments").unwrap())[..3], [filled, number, text]);
    assert_eq!(origin.node(&saved, &blobs).instance(), after.instance());

    give(&mut after, slot, PropValue::slot(Id::NONE));
    let saved = origin.record(&after, &mut blobs);
    let again = origin.node(&saved, &blobs);
    assert_eq!((again.instance(), again.instance().unwrap().assignments[3].value.slot_content()), (after.instance(), None));
}

fn give(node: &mut Node, def: Id, value: PropValue) {
    let instance = std::sync::Arc::make_mut(node.extra_mut().instance.as_mut().unwrap());
    instance.assignments = crate::scene::merged(&instance.assignments, &[Assignment { def, value }]);
}

#[test]
fn a_calculated_value_of_a_variable_stays_when_another_mode_is_changed() {
    let (origin, mut blobs) = (Origin::blank(), Blobs::default());
    let (light, dark) = (Id::new(1, 10), Id::new(1, 11));
    let sum = made("MULTIPLY", vec![alias(NUMBER), alias(SCALED)]);
    let plain = object([("value", object([("floatValue", Value::Float(8.0))])), ("dataType", wire("FLOAT")), ("resolvedDataType", wire("FLOAT"))]);
    let value = |mode, data: &Value| object([("modeID", write_id(mode)), ("variableData", data.clone())]);
    let mut record = Fields::new();
    record.insert("guid", write_id(Id::new(1, 7)));
    record.insert("type", wire("VARIABLE"));
    let set = Node { id: Id::new(1, 8), ..Node::new(Kind::VariableSet, "크기") };
    record.insert("variableSetID", object([("guid", write_id(set.id))]));
    record.insert("variableResolvedType", wire("FLOAT"));
    record.insert("variableDataValues", map(vec![value(light, &plain), value(dark, &sum)]));
    let node = origin.node(&record, &blobs);

    let mut after = node.clone();
    let variable = std::sync::Arc::make_mut(after.extra_mut().variable.as_mut().unwrap());
    variable.values[0].1 = VarValue::Float(12.0);
    let saved = origin.record(&after, &mut blobs);
    let kept = items(saved.get("variableDataValues").unwrap().get("entries").unwrap());
    assert!(kept.contains(&value(dark, &sum)));

    // A layer in that mode shows what the file stored for it.
    let mut doc = crate::doc::Document::new();
    let page = doc.pages().next().unwrap().id;
    let mut layer = Node::new(Kind::Rectangle, "상자");
    (layer.parent, layer.corners) = (page, [5.0; 4]);
    layer.extra_mut().bindings = [("CORNER_RADIUS".into(), VarRef::Id(after.id))].into();
    after.parent = page;
    doc.insert(after.clone()).unwrap();
    doc.insert(Node { parent: page, ..set.clone() }).unwrap();
    let (library, layer) = (crate::scene::Library::new(&doc), std::sync::Arc::new(layer));
    let corner = |mode| library.resolve(&doc, &layer, || vec![(set.id, mode)]).corners[0];
    assert_eq!((corner(light), corner(dark)), (12.0, 5.0));
}

/// Readers count characters by code point, and take a line height that is not stated for none at all.
#[test]
fn a_new_text_is_written_as_other_programs_read_it() {
    let mut s = crate::api::session_for_tests();
    let made = s.call("create_node", &json!({"type": "TEXT", "characters": "🙂가나다"})).unwrap()["id"].clone();
    s.call("set_text", &json!({"id": made, "start": 3, "end": 4, "style": {"fontWeight": 700}})).unwrap();
    let node = s.ed.doc.get(made.as_str().unwrap().parse().unwrap()).unwrap().clone();
    let record = s.ed.origin.record(&node, &mut Blobs::default());
    // Without it Figma puts the space of a line height below the letters instead of around them.
    assert_eq!(record.get("textUserLayoutVersion"), Some(&Value::Uint(5)));
    let height = record.get("lineHeight").unwrap();
    assert_eq!((num_at(height, "value"), name_at(height, "units")), (Some(100.0), Some("PERCENT")));
    let data = record.get("textData").unwrap();
    let ids: Vec<_> = items(data.get("characterStyleIDs").unwrap()).iter().map(|v| v.as_u32().unwrap()).collect();
    assert_eq!(ids, [0, 0, 1, 0], "one for every character, also outside the basic plane");

    let mut back = crate::node::TextBlock { style: node.text().unwrap().style.clone(), ..Default::default() };
    text::apply_data(&mut back, data);
    let bold: Vec<_> = back.runs.iter().map(|r| (r.start, r.style != back.style)).collect();
    assert_eq!(bold, [(0, false), (3, true), (4, false)]);
}

#[test]
fn a_side_without_a_width_of_its_own_has_no_border() {
    let mut node = Node::new(Kind::Frame, "Box");
    let fields: Fields = [
        ("strokeWeight", Value::Float(3.0)),
        ("borderStrokeWeightsIndependent", Value::Bool(true)),
        ("borderBottomWeight", Value::Float(1.0)),
    ].into_iter().collect();
    apply(&mut node, &fields, &Blobs::default());
    assert_eq!(node.stroke.sides, Some([0.0, 0.0, 1.0, 0.0]));
    let more: Fields = [("borderLeftWeight", Value::Float(2.0))].into_iter().collect();
    apply(&mut node, &more, &Blobs::default());
    assert_eq!(node.stroke.sides, Some([0.0, 0.0, 1.0, 2.0]));
}

#[test]
fn a_corner_that_is_left_out_is_square_when_corners_differ() {
    let fields: Fields = [
        ("cornerRadius", Value::Float(16.0)),
        ("rectangleCornerRadiiIndependent", Value::Bool(true)),
        ("rectangleTopRightCornerRadius", Value::Float(16.0)),
    ].into_iter().collect();
    let mut node = Node::new(Kind::Frame, "Box");
    apply(&mut node, &fields, &Blobs::default());
    assert_eq!(node.corners, [0.0, 16.0, 0.0, 0.0]);
    let all: Fields = [("cornerRadius", Value::Float(4.0)), ("rectangleCornerRadiiIndependent", Value::Bool(false))].into_iter().collect();
    apply(&mut node, &all, &Blobs::default());
    assert_eq!(node.corners, [4.0; 4]);
}

/// Figma leaves out the region of one plain loop, and older files store boxes as networks.
#[test]
fn a_loop_without_a_region_is_filled() {
    let at = |x, y| Vertex { at: Point::new(x, y), style: 0 };
    let side = |start, end| Segment { start, end, ..Segment::default() };
    let whole = Network {
        vertices: vec![at(0.0, 0.0), at(8.0, 0.0), at(8.0, 4.0), at(0.0, 4.0)],
        segments: vec![side(0, 1), side(1, 2), side(2, 3), side(3, 0)],
        ..Network::default()
    };
    let open = Network { segments: whole.segments[..3].to_vec(), ..whole.clone() };
    let blobs = Blobs::new(vec![network::encode(&whole), network::encode(&open)]);
    let size = object([("x", Value::Float(8.0)), ("y", Value::Float(4.0))]);
    let read = |kind: &'static str, blob| {
        let fields: Fields = [
            ("type", Value::Enum(kind)),
            ("size", size.clone()),
            ("vectorData", object([("vectorNetworkBlob", Value::Uint(blob)), ("normalizedSize", size.clone())])),
        ].into_iter().collect();
        let mut node = Node::default();
        apply(&mut node, &fields, &blobs);
        node
    };
    let covered = |node: &Node| crate::geometry::areas(node).iter().any(|a| a.contains(Point::new(4.0, 2.0)));
    assert!(covered(&read("VECTOR", 0)) && !covered(&read("VECTOR", 1)));
    assert_eq!(read("RECTANGLE", 0).shape, Shape::Box);
}

/// Figma writes a property of shadows on every effect and starts it as true.
#[test]
fn only_shadows_can_show_behind_their_layer() {
    let effect = |kind: &'static str| {
        let fields: Fields = [("type", Value::Enum(kind)), ("showShadowBehindNode", Value::Bool(true))].into_iter().collect();
        paint::read_effects(&Value::Array(vec![Value::Object(fields)]))[0].behind
    };
    assert!(effect("DROP_SHADOW") && !effect("FOREGROUND_BLUR"));
}

#[test]
fn adjustments_of_a_picture_are_read_from_old_and_new_files() {
    let paint = |key: &'static str, name: &'static str| {
        let filter: Fields = [(name, Value::Float(0.3))].into_iter().collect();
        let fields: Fields = [("type", Value::Enum("IMAGE")), (key, Value::Object(filter))].into_iter().collect();
        Value::Object(fields)
    };
    let [new, old] = [paint("paintFilter", "contrast"), paint("filterColorAdjust", "tint")].map(|p| paint::read_paints(&Value::Array(vec![p]))[0].clone());
    assert_eq!((new.adjust.unwrap().contrast, old.adjust.unwrap().tint), (0.3, 0.3));
}

#[test]
fn overrides_taken_from_another_document_bring_their_outlines() {
    let from = Blobs::new(vec![vec![0], vec![1, 1], vec![2, 2]]);
    let mut to = Blobs::new(vec![vec![0], vec![9]]);
    let paths = |index| Value::Array(vec![object([("commandsBlob", Value::Uint(index))])]);
    let mut shape = Fields::new();
    shape.insert("fillGeometry", paths(1));
    shape.insert("strokeGeometry", paths(0));
    shape.insert("vectorData", object([("vectorNetworkBlob", Value::Uint(2))]));
    let mut plain = Fields::new();
    plain.insert("opacity", Value::Float(0.5));
    let change = |fields| Override { path: vec![NUMBER].into(), fields: Arc::new(fields) };
    let instance = Instance { overrides: vec![change(shape), change(plain)].into(), ..Instance::default() };
    let mut node = Node::new(Kind::Instance, "");
    node.extra_mut().instance = Some(Arc::new(instance));
    let mut node = Arc::new(node);
    move_blobs(&mut node, &from, &mut to);
    let overrides = &node.instance().unwrap().overrides;
    let index = |key: &str| items(overrides[0].fields.get(key).unwrap())[0].get("commandsBlob").unwrap().as_u32().unwrap();
    let network = overrides[0].fields.get("vectorData").unwrap().get("vectorNetworkBlob").unwrap().as_u32().unwrap();
    assert_eq!(index("strokeGeometry"), 0, "the same bytes in the same place stay");
    assert_eq!((&**to.get(index("fillGeometry")).unwrap(), &**to.get(network).unwrap()), (&[1u8, 1][..], &[2u8, 2][..]));
    assert_eq!(&**to.get(1).unwrap(), &[9], "what the document has is not touched");
    assert!(matches!(overrides[1].fields.get("opacity"), Some(Value::Float(v)) if *v == 0.5));
}
