//! Notes, shapes and lines with the pointer.

use super::Desk;
use crate::api::session_for_tests;
use serde_json::{Value, json};

fn ok(d: &mut Desk, name: &str, args: Value) -> Value {
    d.ask(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn drag(d: &mut Desk, mut start: Value, moves: &[Value]) -> Value {
    start["view"] = json!([-1000, -1000, 4000, 4000]);
    ok(d, "drag", start);
    for to in moves {
        ok(d, "drag_to", to.clone());
    }
    ok(d, "drag_end", json!({"keep": true}))
}

fn steps(d: &mut Desk) -> u64 {
    ok(d, "state", json!({}))["undo"].as_u64().unwrap()
}

/// Two notes, 400 apart.
fn notes(d: &mut Desk) -> [Value; 2] {
    [0, 400].map(|x| ok(d, "create_sticky", json!({"text": "Note", "x": x, "y": 0}))["id"].clone())
}

fn ends(d: &mut Desk, line: &Value) -> Value {
    ok(d, "get_node", json!({"id": line}))["connector"].clone()
}

#[test]
fn a_line_is_drawn_from_one_layer_to_another_as_one_step() {
    let mut d = Desk::new(session_for_tests());
    let [a, b] = notes(&mut d);
    let before = steps(&mut d);
    ok(&mut d, "drag", json!({"kind": "CONNECT", "at": [120, 120], "view": [-1000, -1000, 4000, 4000], "set": {"line": "CURVED"}}));
    // Over the layer it begins at nothing is drawn; elsewhere it ends at the pointer.
    assert_eq!(ok(&mut d, "drag_to", json!({"at": [150, 120]})), json!({"lines": [], "target": null}));
    assert_eq!(ok(&mut d, "drag_to", json!({"at": [320, 300]}))["join"], Value::Null);
    let shown = ok(&mut d, "drag_to", json!({"at": [520, 120]}));
    assert_eq!(shown["join"], json!({"id": b, "box": [400, 0, 240, 240], "side": null}));
    assert_eq!(ok(&mut d, "drag_to", json!({"at": [522, 5]}))["join"]["side"], "TOP");
    let line = ok(&mut d, "drag_end", json!({"keep": true}))["id"].clone();
    assert_eq!(steps(&mut d), before + 1);
    let is = ends(&mut d, &line);
    assert_eq!((&is["start"], &is["end"], &is["line"]), (&json!({"node": a, "side": "AUTO"}), &json!({"node": b, "side": "TOP"}), &json!("CURVED")));
    let state = ok(&mut d, "state", json!({}));
    assert_eq!((&state["selection"], &state["outlines"][0]["board"]), (&json!([line]), &json!("CONNECTOR")));
    let drawn = state["outlines"][0]["lines"][0].as_array().unwrap();
    assert_eq!(drawn.last().unwrap(), &json!([520.0, 0.0]));
    // A press without a move draws nothing.
    let at = steps(&mut d);
    assert_eq!(drag(&mut d, json!({"kind": "CONNECT", "at": [120, 120]}), &[])["id"], Value::Null);
    assert_eq!(steps(&mut d), at);
}

#[test]
fn an_end_of_a_line_moves_to_another_layer_or_is_let_go() {
    let mut d = Desk::new(session_for_tests());
    let [a, b] = notes(&mut d);
    let c = ok(&mut d, "create_shape", json!({"shape": "ELLIPSE", "x": 400, "y": 400}))["id"].clone();
    let line = ok(&mut d, "create_connector", json!({"from": a, "to": b}))["id"].clone();
    ok(&mut d, "set_selection", json!({"ids": [line]}));
    let made = drag(&mut d, json!({"kind": "END", "hold": [1, 0], "at": [400, 120]}), &[json!({"at": [450, 300]}), json!({"at": [500, 460]})]);
    assert_eq!((&made["id"], &ends(&mut d, &line)["end"]["node"]), (&line, &c));
    drag(&mut d, json!({"kind": "END", "hold": [-1, 0], "at": [240, 120]}), &[json!({"at": [-200, 300]})]);
    let is = ends(&mut d, &line);
    assert_eq!((&is["start"], &is["end"]["node"]), (&Value::Null, &c));
    let first = ok(&mut d, "boxes", json!({"ids": [line]}))[0]["lines"][0][0].clone();
    assert_eq!(first, json!([-200.0, 300.0]));
    // Both ends at one layer: it stays as it was.
    drag(&mut d, json!({"kind": "END", "hold": [-1, 0], "at": [-200, 300]}), &[json!({"at": [500, 460]})]);
    assert_eq!(ends(&mut d, &line), is);
    ok(&mut d, "set_selection", json!({"ids": [a]}));
    assert!(d.ask("drag", &json!({"kind": "END", "hold": [1, 0], "at": [0, 0], "view": [0, 0, 1, 1]})).is_err());
}

#[test]
fn a_note_is_drawn_written_on_and_grabbed_as_one_thing() {
    let mut d = Desk::new(session_for_tests());
    let clicked = drag(&mut d, json!({"kind": "CREATE", "at": [500, 500], "set": {"type": "STICKY", "color": "GREEN"}}), &[])["id"].clone();
    let spot = |d: &mut Desk, id: &Value| {
        let n = ok(d, "get_node", json!({"id": id}));
        [&n["x"], &n["y"], &n["width"], &n["height"]].map(|v| v.as_f64().unwrap())
    };
    assert_eq!(spot(&mut d, &clicked), [380.0, 380.0, 240.0, 240.0]);
    let drawn = drag(&mut d, json!({"kind": "CREATE", "at": [0, 0], "set": {"type": "SHAPE", "shape": "DIAMOND"}}), &[json!({"at": [20, 10]}), json!({"at": [300, 200]})])["id"].clone();
    assert_eq!(spot(&mut d, &drawn), [0.0, 0.0, 300.0, 200.0]);
    // A click means the whole note, also the second one, and a frame dropped on it stays beside it.
    ok(&mut d, "set_selection", json!({"ids": []}));
    for enter in [false, true] {
        let found = ok(&mut d, "pick", json!({"at": [150, 100], "enter": enter}));
        assert_eq!((&found["id"], &found["outline"]["board"]), (&drawn, &json!("SHAPE")));
        ok(&mut d, "set_selection", json!({"ids": [drawn]}));
    }
    let other = drag(&mut d, json!({"kind": "CREATE", "at": [100, 90], "set": {"type": "RECTANGLE"}}), &[json!({"at": [150, 120]})])["id"].clone();
    assert_eq!(ok(&mut d, "get_node", json!({"id": other}))["parent"], ok(&mut d, "state", json!({}))["page"]);
    ok(&mut d, "marquee", json!({"area": [-10, 50, 60, 60]}));
    assert_eq!(ok(&mut d, "state", json!({}))["selection"], json!([drawn]));
    assert_eq!(ok(&mut d, "labels", json!({})), json!([]));
    let text = ok(&mut d, "write_on", json!({"id": drawn}));
    assert_eq!((&text["kind"], &text["made"]), (&json!("SHAPE"), &json!(false)));
    // Its text can be made again.
    ok(&mut d, "delete_node", json!({"id": text["text"]}));
    let again = ok(&mut d, "write_on", json!({"id": drawn}));
    ok(&mut d, "type_text", json!({"id": again["text"], "start": 0, "end": 0, "text": "Yes"}));
    ok(&mut d, "gesture_end", json!({"keep": true}));
    assert_eq!((&again["made"], &ok(&mut d, "get_node", json!({"id": again["text"]}))["characters"]), (&json!(true), &json!("Yes")));
}

#[test]
fn a_line_gets_a_label_that_is_gone_when_nothing_is_typed() {
    let mut d = Desk::new(session_for_tests());
    let [a, b] = notes(&mut d);
    let line = ok(&mut d, "create_connector", json!({"from": a, "to": b}))["id"].clone();
    let before = (steps(&mut d), ends(&mut d, &line));
    let made = ok(&mut d, "write_on", json!({"id": line}));
    assert_eq!((&made["kind"], &made["made"]), (&json!("CONNECTOR"), &json!(true)));
    ok(&mut d, "gesture_end", json!({"keep": false}));
    assert_eq!((steps(&mut d), ends(&mut d, &line)), before);
    let made = ok(&mut d, "write_on", json!({"id": line}));
    ok(&mut d, "type_text", json!({"id": made["text"], "start": 0, "end": 0, "text": "then"}));
    ok(&mut d, "gesture_end", json!({"keep": true}));
    assert_eq!((steps(&mut d), &ends(&mut d, &line)["label"]), (before.0 + 1, &made["text"]));
    assert_eq!(ok(&mut d, "write_on", json!({"id": line}))["made"], false);
    let plain = ok(&mut d, "create_node", json!({"type": "RECTANGLE"}))["id"].clone();
    assert!(d.ask("write_on", &json!({"id": plain})).is_err());
}
