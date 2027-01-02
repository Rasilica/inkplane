use super::Desk;
use crate::api::session_for_tests;
use serde_json::{Value, json};

fn ok(d: &mut Desk, name: &str, args: Value) -> Value {
    d.ask(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// A frame with a red box that moves 100 to the right in a second.
fn scene() -> (Desk, Value, Value) {
    let mut d = Desk::new(session_for_tests());
    let made = ok(&mut d, "create_node", json!({"type": "FRAME", "name": "Screen", "width": 400, "height": 200, "fills": "#FFFFFF",
        "children": [{"type": "RECTANGLE", "name": "Box", "ref": "box", "x": 10, "y": 10, "width": 40, "height": 40, "fills": "#FF0000"}]}));
    let (frame, id) = (made["id"].clone(), made["refs"]["box"].clone());
    ok(&mut d, "set_keyframes", json!({"id": id, "field": "x", "keyframes": [{"time": 0, "value": 0}, {"time": 1, "value": 100, "easing": "LINEAR"}]}));
    (d, frame, id)
}

fn left(d: &mut Desk, id: &Value) -> f64 {
    ok(d, "boxes", json!({"ids": [id]}))[0]["matrix"][4].as_f64().unwrap_or_else(|| panic!("no box"))
}

#[test]
fn the_canvas_shows_a_moment_and_the_document_stays_as_it_is() {
    let (mut d, frame, id) = scene();
    ok(&mut d, "damage", json!({}));
    let version = ok(&mut d, "state", json!({}))["version"].clone();
    ok(&mut d, "motion_show", json!({"id": id, "time": 0.5}));
    assert_eq!(left(&mut d, &id), 60.0);
    assert_ne!(ok(&mut d, "damage", json!({})), json!([]), "what moved is drawn again");
    // Commands see the document, and reading it draws nothing.
    assert_eq!(ok(&mut d, "get_node", json!({"id": id}))["x"], 10);
    assert_eq!(ok(&mut d, "damage", json!({})), json!([]));
    assert_eq!(ok(&mut d, "state", json!({}))["version"], version);
    assert_eq!(left(&mut d, &id), 60.0);
    // An edit is shown at once, at the same moment.
    ok(&mut d, "update_node", json!({"id": id, "set": {"x": 20}}));
    assert_eq!(left(&mut d, &id), 70.0);
    ok(&mut d, "motion_show", json!({"id": null}));
    assert_eq!(left(&mut d, &id), 20.0);
    ok(&mut d, "motion_show", json!({"id": id, "time": 1}));
    ok(&mut d, "delete_node", json!({"id": frame}));
    assert!(ok(&mut d, "state", json!({}))["version"].is_number());
}

#[test]
fn shortening_the_timeline_clamps_the_pose_before_the_next_edit() {
    let (mut d, frame, id) = scene();
    ok(&mut d, "motion_show", json!({"id": id, "time": 1}));
    assert_eq!(left(&mut d, &id), 110.0);
    ok(&mut d, "update_node", json!({"id": frame, "set": {"timeline": {"duration": 0.25}}}));
    assert_eq!(left(&mut d, &id), 35.0);
    assert_eq!(ok(&mut d, "get_node", json!({"id": id}))["x"], 10);
    ok(&mut d, "undo", json!({}));
    assert_eq!(left(&mut d, &id), 35.0);
}

#[test]
fn edits_become_keyframes_of_the_moment_while_recording() {
    let (mut d, _, id) = scene();
    ok(&mut d, "motion_show", json!({"id": id, "time": 0.5, "record": true}));
    let undo = |d: &mut Desk| ok(d, "state", json!({}))["undo"].clone();
    ok(&mut d, "update_node", json!({"id": id, "set": {"x": 40, "opacity": 0.5, "fills": "#0000FF"}}));
    let tracks = ok(&mut d, "get_motion", json!({"id": id}))["layers"][0]["tracks"].clone();
    assert_eq!(tracks["x"], json!([{"time": 0, "value": 0}, {"time": 0.5, "value": 80}, {"time": 1, "value": 100, "easing": "LINEAR"}]));
    assert_eq!(tracks["opacity"], json!([{"time": 0, "value": 1}, {"time": 0.5, "value": 0.5}]));
    assert_eq!(tracks["fills/0/color"][1]["value"], "#0000FF");
    let node = ok(&mut d, "get_node", json!({"id": id}));
    assert_eq!((node["x"].clone(), node["fills"][0]["color"].clone()), (json!(10), json!("#FF0000")));
    assert_eq!(left(&mut d, &id), 90.0);
    // The edit and its keyframes are one step.
    assert_ne!(undo(&mut d), Value::Null);
    ok(&mut d, "undo", json!({}));
    assert_eq!(ok(&mut d, "get_motion", json!({"id": id}))["layers"][0]["tracks"].as_object().map(serde_json::Map::len), Some(1));
    assert_eq!(left(&mut d, &id), 60.0);
    // A change of the words is no motion.
    ok(&mut d, "update_node", json!({"id": id, "set": {"name": "Other"}}));
    assert_eq!(ok(&mut d, "get_node", json!({"id": id}))["name"], "Other");
}

#[test]
fn dragging_while_recording_goes_on_from_where_the_layer_is_seen() {
    let (mut d, _, id) = scene();
    ok(&mut d, "set_selection", json!({"ids": [id]}));
    ok(&mut d, "motion_show", json!({"id": id, "time": 1, "record": true}));
    ok(&mut d, "drag", json!({"kind": "MOVE", "at": [120, 20], "zoom": 1, "view": [0, 0, 400, 200]}));
    ok(&mut d, "drag_to", json!({"at": [150, 40]}));
    assert_eq!(left(&mut d, &id), 140.0);
    ok(&mut d, "drag_end", json!({"keep": true}));
    let tracks = ok(&mut d, "get_motion", json!({"id": id}))["layers"][0]["tracks"].clone();
    assert_eq!((tracks["x"][1]["value"].clone(), tracks["y"][1]["value"].clone()), (json!(130), json!(20)));
    assert_eq!(left(&mut d, &id), 140.0);
}
