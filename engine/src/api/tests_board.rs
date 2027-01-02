//! Notes, shapes, connectors and mind maps through the commands.

use super::{Session, session_for_tests, tests_round::reopened};
use serde_json::{Value, json};

fn call(s: &mut Session, name: &str, args: Value) -> Value {
    s.call(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn get(s: &mut Session, id: &Value) -> Value {
    call(s, "get_node", json!({"id": id, "depth": 2}))
}

fn sticky(s: &mut Session, x: i32, y: i32) -> Value {
    call(s, "create_sticky", json!({"text": "Note", "x": x, "y": y}))["id"].clone()
}

fn join(s: &mut Session, from: &Value, to: &Value, more: Value) -> Value {
    let mut args = json!({"from": from, "to": to});
    args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    call(s, "create_connector", args)["id"].clone()
}

/// Corners of a line on the page it is on.
fn way(s: &mut Session, id: &Value) -> Vec<(i64, i64)> {
    let node = get(s, id);
    let at = |v: &Value, axis: &str| (v[axis].as_f64().unwrap() + node[axis].as_f64().unwrap()).round() as i64;
    call(s, "get_vector", json!({"id": id}))["vertices"].as_array().unwrap().iter().map(|v| (at(v, "x"), at(v, "y"))).collect()
}

fn shift(s: &mut Session, id: &Value, by: [i32; 2]) {
    call(s, "move_node", json!({"id": id, "by": by}));
}

#[test]
fn a_connector_follows_the_layers_it_joins() {
    let mut s = session_for_tests();
    let (a, b) = (sticky(&mut s, 0, 0), sticky(&mut s, 400, 0));
    let line = join(&mut s, &a, &b, json!({}));
    assert_eq!(way(&mut s, &line), [(240, 120), (400, 120)]);
    shift(&mut s, &b, [0, 200]);
    assert_eq!(way(&mut s, &line), [(240, 120), (320, 120), (320, 320), (400, 320)]);
    // Below it the line leaves from the lower side.
    shift(&mut s, &b, [-400, 200]);
    assert_eq!(way(&mut s, &line), [(120, 240), (120, 400)]);
    call(&mut s, "undo", json!({}));
    assert_eq!(way(&mut s, &line).last(), Some(&(400, 320)));
    // A side that was chosen stays.
    call(&mut s, "update_node", json!({"id": line, "set": {"connector": {"start": {"node": a, "side": "TOP"}, "end": {"node": b}, "line": "STRAIGHT"}}}));
    assert_eq!(way(&mut s, &line), [(120, 0), (400, 224)]);
    // Moving the line alone changes nothing, as both ends hold it.
    shift(&mut s, &line, [50, 50]);
    assert_eq!(way(&mut s, &line)[0], (120, 0));
    let mut again = reopened(&mut s);
    call(&mut again, "move_node", json!({"id": a, "by": [10, 0]}));
    assert_eq!(way(&mut again, &line)[0], (130, 0));
}

#[test]
fn an_end_without_its_layer_stays_where_it_was() {
    let mut s = session_for_tests();
    let (a, b) = (sticky(&mut s, 0, 0), sticky(&mut s, 400, 0));
    let line = join(&mut s, &a, &b, json!({"label": "yes"}));
    call(&mut s, "delete_node", json!({"id": b}));
    let node = get(&mut s, &line);
    assert_eq!((&node["connector"]["end"], &node["connector"]["start"]["node"]), (&Value::Null, &a));
    assert_eq!(way(&mut s, &line).last(), Some(&(400, 120)));
    shift(&mut s, &a, [0, 40]);
    assert_eq!((way(&mut s, &line)[0], way(&mut s, &line).last().copied()), ((240, 160), Some((400, 120))));
    // Between two free ends it moves like any layer, and its label with it.
    call(&mut s, "delete_node", json!({"id": a}));
    let label = get(&mut s, &line)["connector"]["label"].clone();
    let before = get(&mut s, &label)["x"].as_f64().unwrap();
    shift(&mut s, &line, [100, 0]);
    assert_eq!(way(&mut s, &line).last(), Some(&(500, 120)));
    assert!((get(&mut s, &label)["x"].as_f64().unwrap() - before - 100.0).abs() < 0.01);
    call(&mut s, "delete_node", json!({"id": line}));
    assert!(s.call("get_node", &json!({"id": label})).is_err(), "the label goes with its line");
}

#[test]
fn a_label_opens_the_line_and_slides_along_it() {
    let mut s = session_for_tests();
    let (a, b) = (sticky(&mut s, 0, 0), sticky(&mut s, 640, 0));
    let line = join(&mut s, &a, &b, json!({"line": "STRAIGHT", "label": "go"}));
    let label = get(&mut s, &line)["connector"]["label"].clone();
    let middle = |s: &mut Session| {
        let text = get(s, &label);
        text["x"].as_f64().unwrap() + text["width"].as_f64().unwrap() / 2.0
    };
    assert!((middle(&mut s) - 440.0).abs() < 0.01);
    assert_eq!(way(&mut s, &line).len(), 4);
    shift(&mut s, &label, [100, 30]);
    assert!((middle(&mut s) - 540.0).abs() < 0.1, "{}", middle(&mut s));
    assert_eq!(get(&mut s, &line)["connector"]["labelAt"], json!(0.75));
    // Another text keeps its middle where it is.
    call(&mut s, "set_label", json!({"id": line, "text": "go there now"}));
    assert!((middle(&mut s) - 540.0).abs() < 0.1);
    call(&mut s, "set_label", json!({"id": line}));
    assert_eq!(way(&mut s, &line), [(240, 120), (640, 120)]);
    assert_eq!(get(&mut s, &line)["connector"]["label"], Value::Null);
}

#[test]
fn copies_join_copies() {
    let mut s = session_for_tests();
    let (a, b) = (sticky(&mut s, 0, 0), sticky(&mut s, 400, 0));
    let line = join(&mut s, &a, &b, json!({"label": "x"}));
    let label = get(&mut s, &line)["connector"]["label"].clone();
    let made = call(&mut s, "duplicate_node", json!({"ids": [a, b, line], "by": [0, 1000]}))["ids"].clone();
    let copy = get(&mut s, &made[2]);
    assert_eq!((&copy["connector"]["start"]["node"], &copy["connector"]["end"]["node"]), (&made[0], &made[1]));
    let own = &copy["connector"]["label"];
    assert!(own.is_string() && *own != label);
    assert_eq!(way(&mut s, &made[2])[0], (240, 1120));
    // A line copied alone is free, or it would lie on the first one.
    let alone = call(&mut s, "duplicate_node", json!({"id": line, "by": [0, 500]}))["ids"][0].clone();
    let node = get(&mut s, &alone);
    assert!(node["connector"].get("start").is_none() && node["connector"].get("end").is_none());
    assert_eq!(way(&mut s, &alone)[0], (240, 620));
    // In a component it stays with the layers beside it, also in one taken apart.
    let frame = call(&mut s, "frame_selection", json!({"ids": [a, b, line, label]}));
    let frame = frame["id"].clone();
    let main = call(&mut s, "create_component", json!({"id": frame}))["ids"][0].clone();
    let instance = call(&mut s, "create_node", json!({"type": "INSTANCE", "mainComponent": main, "x": 2000, "y": 0}))["id"].clone();
    let free = call(&mut s, "detach_instance", json!({"id": instance}));
    let free = free["ids"][0].clone();
    let inside = get(&mut s, &free)["children"].as_array().unwrap().clone();
    let line = inside.iter().find(|c| c.get("connector").is_some()).unwrap();
    assert!(inside.iter().any(|c| c["id"] == line["connector"]["start"]["node"]), "{line}");
}

#[test]
fn a_shape_keeps_its_outline_around_its_text() {
    let mut s = session_for_tests();
    let made = call(&mut s, "create_shape", json!({"shape": "DIAMOND", "text": "Is it so?", "color": "BLUE", "x": 0, "y": 0}));
    let (id, text) = (made["id"].clone(), made["text"].clone());
    let node = get(&mut s, &id);
    assert_eq!((&node["width"], &node["height"], &node["fills"]), (&json!(200), &json!(120), &Value::Null));
    let outline = &node["children"][0];
    assert_eq!((&outline["fills"][0]["color"], &outline["width"], &outline["height"]), (&json!("#C2DBFF"), &json!(200), &json!(120)));
    // A straight line ends at the outline, not at the frame.
    let far = sticky(&mut s, 400, 300);
    let line = join(&mut s, &id, &far, json!({"line": "STRAIGHT"}));
    let start = way(&mut s, &line)[0];
    assert!(start.0 < 165 && start.1 < 100, "{start:?}");
    // It grows with its text, and its outline with it.
    call(&mut s, "set_text", json!({"id": text, "text": "one two three four five six seven eight nine ten eleven twelve thirteen fourteen"}));
    let node = get(&mut s, &id);
    assert!(node["height"].as_f64().unwrap() > 130.0);
    assert_eq!(node["children"][0]["height"], node["height"]);
    // A height that is set is the least it has.
    call(&mut s, "update_node", json!({"id": id, "set": {"width": 400, "height": 300}}));
    let node = get(&mut s, &id);
    assert_eq!((&node["height"], &node["layoutSizingVertical"], &node["children"][0]["width"]), (&json!(300), &json!("HUG"), &json!(400)));
    call(&mut s, "update_node", json!({"id": id, "set": {"height": 180}}));
    assert_eq!(get(&mut s, &id)["height"], json!(180));
    // Another shape, and a color given to the frame.
    call(&mut s, "update_node", json!({"id": id, "set": {"fills": "#112233", "board": {"kind": "SHAPE", "shape": "ROUNDED_RECTANGLE"}}}));
    let node = get(&mut s, &id);
    assert_eq!((node["children"].as_array().unwrap().len(), &node["fills"][0]["color"]), (1, &json!("#112233")));
    call(&mut s, "update_node", json!({"id": id, "set": {"board": {"kind": "SHAPE", "shape": "ENG_DATABASE"}}}));
    let node = get(&mut s, &id);
    assert_eq!((&node["fills"], &node["children"][0]["fills"][0]["color"]), (&Value::Null, &json!("#112233")));
}

#[test]
fn notes_continue_beside_each_other() {
    let mut s = session_for_tests();
    let a = sticky(&mut s, 0, 0);
    let made = call(&mut s, "add_next", json!({"id": a, "side": "BOTTOM", "text": "Then"}));
    let node = get(&mut s, &made["id"]);
    assert_eq!((&node["x"], &node["y"], &node["name"]), (&json!(0), &json!(320), &json!("Then")));
    assert_eq!(way(&mut s, &made["connector"]), [(120, 240), (120, 320)]);
    assert!(s.call("add_next", &json!({"id": made["connector"]})).is_err());
}

#[test]
fn a_mind_map_keeps_its_topics_in_place() {
    let mut s = session_for_tests();
    let made = call(&mut s, "create_mind_map", json!({"outline": "Plan\n  Design\n    Colors\n    Type\n  Build\n- Test me not\n".replace("- Test me not\n", "  - Test\n")}));
    let topics = made["topics"].as_array().unwrap().clone();
    assert_eq!(topics.len(), 6);
    let spot = |s: &mut Session, id: &Value| {
        let n = get(s, id);
        let at = |k: &str| n[k].as_f64().unwrap();
        [at("x"), at("y") + at("height") / 2.0, at("width"), at("height")]
    };
    let at: Vec<_> = topics.iter().map(|t| spot(&mut s, t)).collect();
    let [plan, design, colors, kind, build, test] = at[..] else { panic!() };
    assert!((design[0] - (plan[0] + plan[2] + 72.0)).abs() < 0.01 && design[0] == build[0] && build[0] == test[0]);
    assert!(design[1] < build[1] && build[1] < test[1] && colors[1] < kind[1]);
    assert!((design[1] - (colors[1] + kind[1]) / 2.0).abs() < 0.01, "a topic is at the middle of those that belong to it");
    // A new one makes room among the others.
    let added = call(&mut s, "add_topic", json!({"after": topics[2], "text": "Space"}));
    let new = spot(&mut s, &added["id"]);
    let (colors, kind) = (spot(&mut s, &topics[2]), spot(&mut s, &topics[3]));
    assert!(colors[1] < new[1] && new[1] < kind[1] && new[1] - colors[1] >= colors[3]);
    // What belongs to a topic moves with it, and so do the lines.
    let lines = |s: &mut Session| call(s, "query_nodes", json!({"type": "VECTOR"}))["nodes"].as_array().unwrap().len();
    let count = lines(&mut s);
    assert_eq!(count, 6);
    shift(&mut s, &topics[1], [-900, 0]);
    let moved = spot(&mut s, &topics[2]);
    assert!((moved[0] - (colors[0] - 900.0)).abs() < 0.01);
    // On the other side of the first topic it is arranged there from now on.
    call(&mut s, "add_topic", json!({"to": topics[1], "text": "More"}));
    let (design, colors) = (spot(&mut s, &topics[1]), spot(&mut s, &topics[2]));
    assert!(colors[0] + colors[2] < design[0]);
    // It goes with everything below it.
    call(&mut s, "delete_node", json!({"id": topics[1]}));
    assert!(s.call("get_node", &json!({"id": topics[2]})).is_err());
    assert_eq!(lines(&mut s), 2);
    call(&mut s, "undo", json!({}));
    assert_eq!(lines(&mut s), 7);
}

#[test]
fn boards_say_what_they_cannot_do() {
    let mut s = session_for_tests();
    let a = sticky(&mut s, 0, 0);
    for (name, args, says) in [
        ("create_shape", json!({"shape": "BLOB"}), "shape cannot be `BLOB`"),
        ("create_sticky", json!({"color": "MAUVE"}), "color cannot be `MAUVE`"),
        ("create_connector", json!({"from": a, "to": a}), "two different layers"),
        ("create_connector", json!({"from": a}), "to"),
        ("create_connector", json!({"from": a, "to": {"x": 1, "y": 1}, "line": "WAVY"}), "line cannot be `WAVY`"),
        ("set_label", json!({"id": a, "text": "x"}), "not a connector"),
        ("add_topic", json!({"to": a}), "not a topic"),
        ("create_mind_map", json!({"outline": "  \n"}), "no topics"),
    ] {
        let error = s.call(name, &args).unwrap_err();
        assert!(error.contains(says), "{name}: {error}");
    }
    // A line cannot end at another one: that end becomes free.
    let b = sticky(&mut s, 400, 0);
    let first = join(&mut s, &a, &b, json!({}));
    call(&mut s, "update_node", json!({"id": first, "set": {"connector": {"start": {"node": first}, "end": {"node": b}, "line": "ELBOWED"}}}));
    assert!(get(&mut s, &first)["connector"].get("start").is_none());
}
