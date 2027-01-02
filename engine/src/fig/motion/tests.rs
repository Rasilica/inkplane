use super::super::{Contents, Origin, TEMPLATE, container, open, open_canvas};
use crate::{
    api::{Session, session_for_tests, tests_round::reopened},
    fields::{name, name_at, object, read_color, read_id, wire, write_id},
    id::Id,
    kiwi::{self, Fields, Value, decode_message, encode_message},
    text::Fonts,
};
use serde_json::json;
use std::{f32::consts::FRAC_PI_2, sync::Arc};

const SHARED: Id = Id::new(2, 20_000_001);

fn id(n: u32) -> Id {
    Id::new(1, n)
}

fn record<const N: usize>(at: Id, kind: &'static str, (parent, order): (Id, &str), more: [(&str, Value); N]) -> Fields {
    let place = object([("guid", write_id(parent)), ("position", Value::Str(order.into()))]);
    let own = [("guid", write_id(at)), ("type", wire(kind)), ("phase", wire("CREATED")), ("name", Value::Str(kind.into())), ("parentIndex", place)];
    own.into_iter().chain(more).collect()
}

fn float(n: f32) -> Value {
    object([("value", object([("floatValue", Value::Float(n))])), ("dataType", wire("FLOAT")), ("resolvedDataType", wire("FLOAT"))])
}

fn color(r: f32, b: f32) -> Value {
    object([("r", Value::Float(r)), ("g", Value::Float(0.0)), ("b", Value::Float(b)), ("a", Value::Float(1.0))])
}

fn vector(x: f32, y: f32) -> Value {
    object([("x", Value::Float(x)), ("y", Value::Float(y))])
}

fn by(track: u32) -> Value {
    object([("value", object([("manual", object([("keyframeTrackId", object([("guid", write_id(id(track)))]))]))])), ("type", wire("MANUAL"))])
}

/// The calculation that a track moves a value with.
fn moved(still: Value, parameters: Vec<Value>, kind: &'static str) -> Value {
    let data = "KEYFRAME_TRACK_PARAMETER_DATA";
    let by = object([("value", object([("keyframeTrackParameterValue", object([("parameters", Value::Array(parameters))]))])), ("dataType", wire(data)), ("resolvedDataType", wire(data))]);
    let made = object([("expressionFunction", wire("KEYFRAME")), ("expressionArguments", Value::Array(vec![still, by]))]);
    object([("value", object([("expressionValue", made)])), ("dataType", wire("EXPRESSION")), ("resolvedDataType", wire(kind))])
}

fn entry(field: &'static str, data: Value) -> Value {
    object([("variableField", wire(field)), ("variableData", data)])
}

fn eased(kind: &'static str, curve: Option<[f32; 4]>) -> Value {
    let Some([a, b, c, d]) = curve.map(|c| c.map(Value::Float)) else { return object([("easingType", wire(kind))]) };
    object([("easingType", wire(kind)), ("easingValue", object([("bezierEasing", object([("p1x", a), ("p1y", b), ("p2x", c), ("p2y", d)]))]))])
}

/// A track and its keyframes: millionths of a second, a value, and how it gets there.
fn track<const N: usize>(at: u32, more: &[(&str, Value)], keys: [(i64, &str, Value, Option<Value>); N]) -> Vec<Fields> {
    let mut head = record(id(at), "KEYFRAME_TRACK", (SHARED, "!"), []);
    head.extend(more.iter().cloned());
    let mut out = vec![head];
    for (n, (time, kind, value, easing)) in (1..).zip(keys) {
        let type_name = match kind {
            "floatValue" => "FLOAT",
            "colorValue" => "COLOR",
            _ => "VECTOR",
        };
        let mut key = record(id(at + n), "KEYFRAME", (id(at), &char::from(32 + n as u8).to_string()), [("keyframeValue", object([("value", object([(kind, value)])), ("valueType", wire(type_name))]))]);
        if time != 0 {
            key.insert("timelinePosition", Value::Int64(time));
        }
        key.extend(easing.map(|e| ("easingData", e)));
        out.push(key);
    }
    out
}

/// A frame with a box, and what moves it, as Figma saves them.
fn file(frame: Vec<(&str, Value)>, bound: Vec<Value>, paint: Option<Value>, rest: Vec<Fields>) -> Vec<u8> {
    let mut solid = vec![("type", wire("SOLID")), ("color", color(1.0, 0.0)), ("opacity", Value::Float(1.0)), ("visible", Value::Bool(true)), ("blendMode", wire("NORMAL"))];
    solid.extend(paint.map(|p| ("colorVar", p)));
    let mut scene = record(id(10), "FRAME", (Id::new(0, 1), "!"), [("size", vector(400.0, 300.0))]);
    scene.extend(frame);
    let square = [
        ("size", vector(80.0, 80.0)),
        ("opacity", Value::Float(1.0)),
        ("fillPaints", Value::Array(vec![Value::Object(solid.into_iter().collect())])),
        ("parameterConsumptionMap", object([("entries", Value::Array(bound))])),
    ];
    let mut document = record(Id::ROOT, "DOCUMENT", (Id::ROOT, ""), []);
    document.shift_remove("parentIndex");
    let mut all = vec![
        document,
        record(Id::new(0, 1), "CANVAS", (Id::ROOT, "!"), []),
        record(SHARED, "CANVAS", (Id::ROOT, "\""), [("internalOnly", Value::Bool(true))]),
        scene,
        record(id(11), "ROUNDED_RECTANGLE", (id(10), "!"), square),
    ];
    all.extend(rest);
    let origin = Origin::blank();
    let message = object([("type", wire("NODE_CHANGES")), ("nodeChanges", Value::Array(all.into_iter().map(Value::Object).collect())), ("blobs", Value::Array(Vec::new()))]);
    let message = encode_message("Message", &message, &origin.schema).unwrap();
    container::write(&origin.container, &message, &[]).unwrap()
}

fn session(canvas: &[u8]) -> Session {
    Session::new(open_canvas(canvas).unwrap(), Fonts::new(false))
}

/// The records a document is saved as.
fn saved(s: &mut Session) -> Vec<Fields> {
    let canvas = s.ed.origin.clone().canvas(&mut s.ed.doc).unwrap();
    let (_, bytes) = container::read(&canvas).unwrap();
    let Value::Object(mut message) = decode_message("Message", &bytes, &s.ed.origin.schema).unwrap() else { panic!() };
    let Some(Value::Array(all)) = message.shift_remove("nodeChanges") else { panic!() };
    all.into_iter().map(|v| if let Value::Object(fields) = v { fields } else { panic!() }).collect()
}

fn of_kind<'a>(all: &'a [Fields], kind: &str) -> Vec<&'a Fields> {
    all.iter().filter(|f| f.get("type").and_then(name) == Some(kind)).collect()
}

fn motion(s: &mut Session, at: u32) -> serde_json::Value {
    s.call("get_node", &json!({"id": id(at).to_string()})).unwrap()["motion"].clone()
}

/// The id of a new layer in a new frame.
fn inside(s: &mut Session, mut layer: serde_json::Value) -> serde_json::Value {
    layer["parent"] = s.call("create_node", &json!({"type": "FRAME", "width": 300, "height": 200})).unwrap()["id"].clone();
    s.call("create_node", &layer).unwrap()["id"].clone()
}

#[test]
fn keyframes_of_figma_move_the_layers_here() {
    let plays = object([("autoplay", Value::Bool(false)), ("mediaLoop", Value::Bool(false)), ("muted", Value::Bool(true))]);
    let frame = vec![("timelineDuration", Value::Uint64(3_000_000)), ("videoPlayback", plays)];
    let bound = vec![
        entry("OPACITY", moved(float(100.0), vec![by(20)], "FLOAT")),
        entry("MOTION_ROTATION", moved(float(0.0), vec![by(50)], "FLOAT")),
        entry("MOTION_TRANSLATION_XY", moved(float(0.0), vec![by(40)], "VECTOR")),
        entry("WIDTH", moved(float(80.0), vec![by(60)], "FLOAT")),
    ];
    let still = object([("value", object([("colorValue", color(1.0, 0.0))])), ("dataType", wire("COLOR")), ("resolvedDataType", wire("COLOR"))]);
    let tracks = [
        track(20, &[], [(0, "floatValue", Value::Float(0.0), None), (800_000, "floatValue", Value::Float(100.0), Some(eased("CUSTOM_CUBIC", Some([0.2, 0.0, 0.0, 1.0]))))]),
        track(30, &[], [(0, "colorValue", color(1.0, 0.0), None), (1_000_000, "colorValue", color(0.0, 1.0), None)]),
        track(40, &[], [(0, "vectorValue", vector(0.0, 5.0), None), (500_000, "vectorValue", vector(120.0, 0.0), Some(eased("HOLD", None)))]),
        track(50, &[], [(0, "floatValue", Value::Float(0.0), None), (1_000_000, "floatValue", Value::Float(FRAC_PI_2), Some(eased("SPRING_PRESET_TWO", None)))]),
        // Half as wide again, and then twice.
        track(60, &[("keyframeOperation", wire("SCALE"))], [(0, "floatValue", Value::Float(1.5), None), (1_000_000, "floatValue", Value::Float(2.0), Some(eased("EASE_IN", Some([0.42, 0.0, 1.0, 1.0]))))]),
    ];
    let canvas = file(frame, bound, Some(moved(still, vec![by(30)], "COLOR")), tracks.concat());
    let mut s = session(&canvas);
    let wanted = json!({
        "opacity": [{"time": 0, "value": 0}, {"time": 0.8, "value": 1, "easing": [0.2, 0.0, 0.0, 1.0]}],
        "fills/0/color": [{"time": 0, "value": "#FF0000"}, {"time": 1, "value": "#0000FF", "easing": [0.5, 0.0, 0.5, 1.0]}],
        "x": [{"time": 0, "value": 0}, {"time": 0.5, "value": 120, "easing": "HOLD"}],
        "y": [{"time": 0, "value": 5}, {"time": 0.5, "value": 0, "easing": "HOLD"}],
        "rotation": [{"time": 0, "value": 0}, {"time": 1, "value": 90, "easing": {"stiffness": 600, "damping": 15, "mass": 1}}],
        "width": [{"time": 0, "value": 120}, {"time": 1, "value": 160, "easing": "IN_CUBIC"}],
    });
    assert_eq!(motion(&mut s, 11), wanted);
    let scene = s.call("get_node", &json!({"id": id(10).to_string()})).unwrap();
    assert_eq!(scene["timeline"], json!({"duration": 3, "loop": false, "autoplay": false}));
    let node = s.call("get_node", &json!({"id": id(11).to_string()})).unwrap();
    assert_eq!((&node["opacity"], &node["fills"][0]["color"]), (&json!(null), &json!("#FF0000")), "{node}");
    assert!(s.ed.doc.nodes().all(|n| !n.name.starts_with("KEYFRAME")), "tracks are not layers");

    // Saved, each field is moved by a track again, and opening that gives the same.
    let all = saved(&mut s);
    assert_eq!((of_kind(&all, "KEYFRAME_TRACK").len(), of_kind(&all, "KEYFRAME").len()), (6, 12));
    let square = of_kind(&all, "ROUNDED_RECTANGLE")[0];
    assert!(square.get("pluginData").and_then(Value::as_array).is_none_or(Vec::is_empty), "nothing is said twice");
    let entries = square.get("parameterConsumptionMap").unwrap().get("entries").unwrap().as_array().unwrap();
    assert_eq!(entries.len(), 5);
    let scene = of_kind(&all, "FRAME")[0];
    assert_eq!(scene.get("timelineDuration"), Some(&Value::Uint64(3_000_000)));
    assert_eq!(scene.get("videoPlayback").and_then(|p| p.get("muted")), Some(&Value::Bool(true)), "the rest stays");
    let mut again = reopened(&mut s);
    assert_eq!(motion(&mut again, 11), wanted);
    assert_eq!(saved(&mut again).len(), all.len(), "saving again adds nothing");
}

#[test]
fn what_moves_here_is_saved_as_figma_keeps_it() {
    let mut s = session_for_tests();
    let frame = s.call("create_node", &json!({"type": "FRAME", "width": 300, "height": 200})).unwrap()["id"].clone();
    let made = s.call("create_node", &json!({"type": "RECTANGLE", "parent": frame, "width": 50, "height": 50, "fills": ["#FF0000"],
        "effects": [{"type": "DROP_SHADOW", "color": "#00000080", "offset": {"x": 0, "y": 4}, "radius": 8}]}));
    let square = made.unwrap()["id"].clone();
    let set = s.call("create_collection", &json!({"name": "Look"})).unwrap()["id"].clone();
    let share = s.call("create_variable", &json!({"collection": set, "name": "half", "type": "FLOAT", "value": 50})).unwrap()["id"].clone();
    s.call("update_node", &json!({"id": square, "set": {"boundVariables": {"opacity": share}}})).unwrap();
    for (field, from, to) in [
        ("x", json!(0), json!(40)),
        ("rotation", json!(0), json!(90)),
        ("opacity", json!(0.25), json!(1)),
        ("fills/0/opacity", json!(1), json!(0.5)),
        ("effects/0/radius", json!(8), json!(20)),
        ("effects/0/color", json!("#00000080"), json!("#FF0000")),
    ] {
        let keys = json!([{"time": 0, "value": from}, {"time": 2.5, "value": to, "easing": "OUT_BACK_CUBIC"}]);
        s.call("set_keyframes", &json!({"id": square, "field": field, "keyframes": keys})).unwrap();
    }
    let line = s.call("create_node", &json!({"type": "VECTOR", "parent": frame, "width": 10, "height": 10, "svgPath": "M0 0L10 10", "strokes": "#000000"})).unwrap()["id"].clone();
    let forms = json!([{"time": 0, "value": "M0 0L10 10"}, {"time": 1, "value": "M0 0L20 0"}]);
    s.call("set_keyframes", &json!({"id": line, "field": "path", "keyframes": forms})).unwrap();
    let before = s.call("get_motion", &json!({"id": frame})).unwrap();
    assert_eq!(before["duration"], json!(2.5));
    let all = saved(&mut s);
    let (tracks, keys) = (of_kind(&all, "KEYFRAME_TRACK"), of_kind(&all, "KEYFRAME"));
    assert_eq!((tracks.len(), keys.len()), (6, 12), "a path has no place in the format");
    let pages = of_kind(&all, "CANVAS");
    let shared = pages.iter().find(|p| p.get("internalOnly") == Some(&Value::Bool(true))).expect("a page for them");
    let parent = |f: &Fields| f.get("parentIndex").and_then(|p| read_id(p.get("guid")?));
    assert!(tracks.iter().all(|t| parent(t) == read_id(shared.get("guid").unwrap())));
    let last = keys.iter().find(|k| k.get("keyframeValue").unwrap().get("value").unwrap().get("floatValue") == Some(&Value::Float(FRAC_PI_2))).expect("in radians");
    assert_eq!(last.get("timelinePosition"), Some(&Value::Int64(2_500_000)));
    assert_eq!(name_at(last.get("easingData").unwrap(), "easingType"), Some("OUT_BACK_CUBIC"));
    let node = of_kind(&all, "ROUNDED_RECTANGLE")[0];
    let entries = node.get("parameterConsumptionMap").unwrap().get("entries").unwrap().as_array().unwrap();
    let opacity: Vec<_> = entries.iter().filter(|e| name_at(e, "variableField") == Some("OPACITY")).collect();
    let still = &opacity[0].get("variableData").unwrap().get("value").unwrap().get("expressionValue").unwrap().get("expressionArguments").unwrap().as_array().unwrap()[0];
    assert_eq!((opacity.len(), name_at(still, "dataType")), (1, Some("ALIAS")), "it still takes its value from the variable");
    assert_eq!(of_kind(&all, "FRAME")[0].get("timelineDuration"), Some(&Value::Uint64(2_500_000)));
    // Nobody needs more than the document to write the same again.
    let bytes = |s: &mut Session| s.ed.origin.clone().canvas(&mut s.ed.doc).unwrap();
    assert_eq!(bytes(&mut s), bytes(&mut s));

    let mut again = reopened(&mut s);
    assert_eq!(again.call("get_motion", &json!({"id": frame})).unwrap(), before);
    let shown = again.call("get_node", &json!({"id": square})).unwrap();
    assert_eq!(shown["boundVariables"]["opacity"], share, "{shown}");
    assert!(shown.get("timeline").is_none());
    // The frame still ends with its last keyframe.
    again.call("set_keyframes", &json!({"id": square, "field": "x", "keyframes": [{"time": 4, "value": 0}]})).unwrap();
    assert_eq!(again.call("get_motion", &json!({"id": frame})).unwrap()["duration"], json!(4.0));
    // Without movement no track is left.
    again.call("remove_keyframes", &json!({"id": square})).unwrap();
    assert_eq!(of_kind(&saved(&mut again), "KEYFRAME_TRACK").len(), 0);
}

#[test]
fn movement_that_is_not_known_here_stays_in_the_file() {
    let preset = object([("value", object([("animationPreset", object([("animationPresetId", object([("guid", write_id(id(70)))])), ("keyframeTrackId", object([("guid", write_id(id(30)))]))]))])), ("type", wire("ANIMATION_PRESET"))]);
    let bound = vec![
        entry("TRANSFORM_3D_ROTATION_X", moved(float(0.0), vec![by(20)], "FLOAT")),
        entry("MOTION_TRANSLATION_X", moved(float(0.0), vec![preset], "FLOAT")),
        entry("MOTION_TRANSLATION_Y", moved(float(0.0), vec![by(40)], "FLOAT")),
        entry("OPACITY", moved(float(100.0), vec![by(50)], "FLOAT")),
    ];
    let keys = |to: f32| [(0, "floatValue", Value::Float(0.0), None), (1_000_000, "floatValue", Value::Float(to), None)];
    let mut relative = track(40, &[], keys(10.0));
    relative[2].insert("timelinePositionType", wire("RELATIVE"));
    let tracks = [track(20, &[], keys(45.0)), track(30, &[], keys(100.0)), relative, track(50, &[], keys(50.0))].concat();
    let canvas = file(Vec::new(), bound, None, tracks);
    let mut s = session(&canvas);
    assert_eq!(motion(&mut s, 11).as_object().unwrap().keys().collect::<Vec<_>>(), ["opacity"]);
    s.call("set_keyframes", &json!({"id": id(11).to_string(), "field": "width", "keyframes": [{"time": 1, "value": 20}]})).unwrap();
    let all = saved(&mut s);
    // Three as they were, and the two that are known.
    assert_eq!(of_kind(&all, "KEYFRAME_TRACK").len(), 5);
    let square = of_kind(&all, "ROUNDED_RECTANGLE")[0];
    let entries = square.get("parameterConsumptionMap").unwrap().get("entries").unwrap().as_array().unwrap();
    let by = |field: &str| {
        let data = entries.iter().find(|e| name_at(e, "variableField") == Some(field)).unwrap().get("variableData").unwrap();
        let by = &data.get("value").unwrap().get("expressionValue").unwrap().get("expressionArguments").unwrap().as_array().unwrap()[1];
        let one = by.get("value").unwrap().get("keyframeTrackParameterValue").unwrap().get("parameters").unwrap().as_array().unwrap()[0].clone();
        let one = one.get("value").unwrap().clone();
        read_id(one.get("manual").or_else(|| one.get("animationPreset")).unwrap().get("keyframeTrackId").unwrap()).unwrap()
    };
    assert_eq!((by("TRANSFORM_3D_ROTATION_X"), by("MOTION_TRANSLATION_X"), by("MOTION_TRANSLATION_Y")), (id(20), id(30), id(40)));
    let guids: Vec<Id> = all.iter().filter_map(|f| read_id(f.get("guid")?)).collect();
    assert!(guids.contains(&by("OPACITY")) && guids.contains(&by("WIDTH")));
    let mut once = guids.clone();
    once.sort_unstable();
    once.dedup();
    assert_eq!(once.len(), guids.len(), "every node has an id of its own");
    let mut again = reopened(&mut s);
    assert_eq!(motion(&mut again, 11).as_object().unwrap().len(), 2);
}

#[test]
fn a_track_that_an_instance_names_too_is_kept() {
    let keys = [(0, "floatValue", Value::Float(0.0), None), (1_000_000, "floatValue", Value::Float(50.0), None)];
    let change = object([("guidPath", object([("guids", Value::Array(vec![write_id(id(11))]))])), ("parameterConsumptionMap", object([("entries", Value::Array(vec![entry("OPACITY", moved(float(100.0), vec![by(20)], "FLOAT"))]))]))]);
    let copy = record(id(12), "INSTANCE", (Id::new(0, 1), "#"), [("symbolData", object([("symbolID", write_id(id(10))), ("symbolOverrides", Value::Array(vec![change]))]))]);
    let mut rest = track(20, &[], keys);
    rest.push(copy);
    let mut s = session(&file(vec![("type", wire("SYMBOL"))], vec![entry("OPACITY", moved(float(100.0), vec![by(20)], "FLOAT"))], None, rest));
    assert!(motion(&mut s, 11)["opacity"].is_array());
    assert!(s.ed.doc.get(id(20)).is_some(), "the instance would name nothing");
}

#[test]
fn files_of_an_older_figma_keep_it_with_the_layer() {
    // A schema without keyframes: that of the template, where nothing is called so.
    let (_, message) = container::read(TEMPLATE).unwrap();
    let mut origin = open_canvas(TEMPLATE).unwrap().origin;
    let old = container::inflate_schema(&origin.container.schema).unwrap();
    let (from, to) = (b"keyframeValue\0", b"keyframeOther\0");
    let at = old.windows(from.len()).position(|w| w == from).expect("the template knows keyframes");
    let mut changed = old.clone();
    changed[at..at + to.len()].copy_from_slice(to);
    origin.schema = kiwi::Schema::read(&changed).unwrap();
    assert!(!message.is_empty());
    let mut s = session_for_tests();
    let frame = s.call("create_node", &json!({"type": "FRAME", "width": 300, "height": 200})).unwrap()["id"].clone();
    s.call("set_keyframes", &json!({"id": frame, "field": "opacity", "keyframes": [{"time": 0, "value": 0}, {"time": 1, "value": 1}]})).unwrap();
    s.ed.origin = Arc::new(origin);
    let canvas = s.ed.origin.clone().canvas(&mut s.ed.doc).unwrap();
    let (_, bytes) = container::read(&canvas).unwrap();
    let Value::Object(message) = decode_message("Message", &bytes, &s.ed.origin.schema).unwrap() else { panic!() };
    let all: Vec<Fields> = message.get("nodeChanges").unwrap().as_array().unwrap().iter().map(|v| if let Value::Object(f) = v { f.clone() } else { panic!() }).collect();
    assert!(of_kind(&all, "KEYFRAME_TRACK").is_empty());
    assert!(of_kind(&all, "FRAME")[0].get("pluginData").unwrap().as_array().is_some_and(|l| l.len() == 1));
}

#[test]
fn a_component_that_moves_takes_the_frames_of_its_copies_along() {
    let mut s = session_for_tests();
    let main = s.call("create_node", &json!({"type": "FRAME", "width": 100, "height": 100})).unwrap()["id"].clone();
    let dot = s.call("create_node", &json!({"type": "ELLIPSE", "parent": main, "width": 10, "height": 10})).unwrap()["id"].clone();
    s.call("set_keyframes", &json!({"id": dot, "field": "x", "keyframes": [{"time": 0, "value": 0}, {"time": 6, "value": 50}]})).unwrap();
    s.call("create_component", &json!({"id": main})).unwrap();
    let frame = s.call("create_node", &json!({"type": "FRAME", "width": 300, "height": 200, "name": "around"})).unwrap()["id"].clone();
    s.call("create_instance", &json!({"component": main, "parent": frame})).unwrap();
    let length = s.call("get_motion", &json!({"id": frame})).unwrap()["duration"].clone();
    assert_eq!(length, json!(6.0));
    let all = saved(&mut s);
    let around = all.iter().find(|f| f.get("name").and_then(name) == Some("around")).unwrap();
    assert_eq!(around.get("timelineDuration"), Some(&Value::Uint64(6_000_000)));
    let mut out = Vec::new();
    s.ed.origin.clone().save(&mut s.ed.doc, None, Contents::Everything, &mut out).unwrap();
    let mut again = Session::new(open(Arc::new(out)).unwrap(), Fonts::new(false));
    let node = again.call("get_node", &json!({"id": frame})).unwrap();
    assert!(node.get("timeline").is_none(), "it is as long as what moves in it: {node}");
}

#[test]
fn a_slow_start_has_the_name_that_figma_gives_it_in_a_timeline() {
    let mut s = session_for_tests();
    let square = inside(&mut s, json!({"type": "RECTANGLE", "width": 20, "height": 20}));
    let keys = json!([{"time": 0, "value": 0}, {"time": 1, "value": 50, "easing": "IN_CUBIC"}]);
    s.call("set_keyframes", &json!({"id": square, "field": "x", "keyframes": keys})).unwrap();
    let all = saved(&mut s);
    let names: Vec<_> = of_kind(&all, "KEYFRAME").iter().filter_map(|k| name_at(k.get("easingData")?, "easingType")).collect();
    assert_eq!(names, ["EASE_IN"]);
    let back = reopened(&mut s).call("get_motion", &json!({"id": square})).unwrap();
    assert_eq!(back["layers"][0]["tracks"]["x"][1]["easing"], "IN_CUBIC");
}

/// Colors and how opaque they are, in the tracks that move paints.
fn tints(all: &[Fields]) -> Vec<Vec<[f32; 4]>> {
    let of = |track: &Fields| {
        let id = read_id(track.get("guid").unwrap());
        let keys = of_kind(all, "KEYFRAME").into_iter().filter(|k| read_id(k.get("parentIndex").unwrap().get("guid").unwrap()) == id);
        let colors = keys.filter_map(|k| read_color(k.get("keyframeValue")?.get("value")?.get("colorValue")?));
        colors.map(|c| c.0.map(|n| (n * 100.0).round() / 100.0)).collect::<Vec<_>>()
    };
    of_kind(all, "KEYFRAME_TRACK").into_iter().map(of).collect()
}

#[test]
fn colors_say_how_opaque_a_moving_paint_is() {
    let keys = |values: [serde_json::Value; 2], end: i32| json!([{"time": 0, "value": values[0]}, {"time": end, "value": values[1]}]);
    let (hues, shares) = ([json!("#FF0000"), json!("#0000FF")], [json!(1), json!(0.25)]);
    let paint = json!({"type": "SOLID", "color": "#FF0000", "opacity": 0.5});
    for (motion, wanted) in [
        (json!({"fills/0/opacity": keys(shares.clone(), 1)}), vec![vec![[1.0, 0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 0.25]]]),
        (json!({"fills/0/color": keys(hues.clone(), 1)}), vec![vec![[1.0, 0.0, 0.0, 0.5], [0.0, 0.0, 1.0, 0.5]]]),
        (json!({"fills/0/color": keys(hues.clone(), 1), "fills/0/opacity": keys(shares.clone(), 1)}), vec![vec![[1.0, 0.0, 0.0, 1.0], [0.0, 0.0, 1.0, 0.25]]]),
        // One that goes its own way has no place there and stays with the layer.
        (json!({"fills/0/color": keys(hues, 1), "fills/0/opacity": keys(shares, 2)}), vec![vec![[1.0, 0.0, 0.0, 0.5], [0.0, 0.0, 1.0, 0.5]]]),
    ] {
        let mut s = session_for_tests();
        let id = inside(&mut s, json!({"type": "RECTANGLE", "width": 20, "height": 20, "fills": [paint], "motion": motion}));
        assert_eq!(tints(&saved(&mut s)), wanted, "{motion}");
        let of = |s: &mut Session| s.call("get_node", &json!({"id": id})).unwrap()["motion"].clone();
        let before = of(&mut s);
        assert_eq!(of(&mut reopened(&mut s)), before);
    }
}
