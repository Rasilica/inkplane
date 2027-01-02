use super::Desk;
use crate::api::session_for_tests;
use serde_json::{Value, json};

fn desk() -> Desk {
    Desk::new(session_for_tests())
}

fn ok(d: &mut Desk, name: &str, args: Value) -> Value {
    d.ask(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn make(d: &mut Desk, args: Value) -> String {
    ok(d, "create_node", args)["id"].as_str().unwrap().to_owned()
}

fn boxed(d: &mut Desk, id: &str) -> Vec<f64> {
    let node = ok(d, "get_node", json!({"id": id}));
    ["x", "y", "width", "height"].iter().map(|k| node[k].as_f64().unwrap()).collect()
}

const VIEW: [i32; 4] = [-1000, -1000, 4000, 4000];

fn drag(d: &mut Desk, start: Value, moves: &[Value]) -> Value {
    let mut start = start;
    start["view"] = json!(VIEW);
    ok(d, "drag", start);
    for to in moves {
        ok(d, "drag_to", to.clone());
    }
    ok(d, "drag_end", json!({"keep": true}))
}

#[test]
fn a_font_that_was_lacking_can_follow_packed() {
    use std::io::Write as _;
    let mut d = desk();
    let id = make(&mut d, json!({"type": "TEXT", "characters": "简体 🙂"}));
    assert!(d.lacks_letters());
    for font in [&include_bytes!("../../assets/fonts/NotoSansSC-spare.ttf")[..], include_bytes!("../../assets/fonts/NotoColorEmoji.ttf")] {
        let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        packed.write_all(font).unwrap();
        d.add_font(packed.finish().unwrap()).unwrap();
    }
    ok(&mut d, "set_text", json!({"id": id, "text": "简体 🙂!"}));
    assert!(!d.lacks_letters());
    assert!(d.add_font(vec![0x1f, 0x8b, 1, 2]).is_err());
}

#[test]
fn a_dragged_layer_moves_snaps_and_becomes_one_step() {
    let mut d = desk();
    make(&mut d, json!({"type": "RECTANGLE", "x": 0, "y": 0, "width": 100, "height": 100}));
    let b = make(&mut d, json!({"type": "RECTANGLE", "x": 300, "y": 300, "width": 50, "height": 50}));
    ok(&mut d, "set_selection", json!({"ids": [b]}));
    let steps = ok(&mut d, "state", json!({}))["undo"].as_u64().unwrap();
    drag(&mut d, json!({"kind": "MOVE", "at": [320, 320]}), &[json!({"at": [400, 200]}), json!({"at": [323, 23]})]);
    // Its top is 3 units off the top of the other one and its left side touches nothing.
    assert_eq!(boxed(&mut d, &b), [303.0, 0.0, 50.0, 50.0]);
    assert_eq!(ok(&mut d, "state", json!({}))["undo"], steps + 1);
    ok(&mut d, "undo", json!({}));
    assert_eq!(boxed(&mut d, &b), [300.0, 300.0, 50.0, 50.0]);
}

#[test]
fn drawn_moved_and_resized_layers_stand_on_whole_numbers() {
    let mut d = desk();
    let place = |d: &mut Desk, id: &str| { let n = ok(d, "get_node", json!({"id": id})); ["x", "y", "width", "height"].map(|k| n[k].as_f64().unwrap()) };
    let id = drag(&mut d, json!({"kind": "CREATE", "set": {"type": "RECTANGLE"}, "at": [10.4, 20.6]}), &[json!({"at": [110.3, 80.2], "free": true})])["id"].clone();
    let id = id.as_str().unwrap();
    assert_eq!(place(&mut d, id), [10.0, 21.0, 100.0, 59.0]);
    drag(&mut d, json!({"kind": "MOVE", "at": [50.0, 50.0]}), &[json!({"at": [55.3, 48.4], "free": true})]);
    assert_eq!(place(&mut d, id), [15.0, 19.0, 100.0, 59.0]);
    drag(&mut d, json!({"kind": "RESIZE", "hold": [1, 1], "at": [114.7, 78.2]}), &[json!({"at": [120.1, 90.9]})]);
    assert_eq!(place(&mut d, id), [15.0, 19.0, 105.0, 72.0]);
}

#[test]
fn a_cancelled_drag_leaves_nothing() {
    let mut d = desk();
    let a = make(&mut d, json!({"type": "RECTANGLE", "x": 0, "y": 0, "width": 100, "height": 100}));
    ok(&mut d, "set_selection", json!({"ids": [a]}));
    let before = ok(&mut d, "state", json!({}))["undo"].clone();
    ok(&mut d, "drag", json!({"kind": "COPY", "at": [5, 5], "view": VIEW}));
    ok(&mut d, "drag_to", json!({"at": [500, 500]}));
    ok(&mut d, "drag_end", json!({"keep": false}));
    assert_eq!(ok(&mut d, "state", json!({}))["undo"], before);
    assert_eq!(ok(&mut d, "rows", json!({}))["total"], 1);
    assert!(d.ask("redo", &json!({})).is_err());
}

#[test]
fn a_cancelled_drag_preserves_the_previous_redo() {
    for shared in [false, true] {
        let mut d = desk();
        let id = make(&mut d, json!({"type": "RECTANGLE", "x": 5, "y": 5, "width": 50, "height": 50}));
        if shared {
            d.session.ed.doc.share();
        }
        ok(&mut d, "set_selection", json!({"ids": [id]}));
        ok(&mut d, "update_node", json!({"id": id, "set": {"x": 120}}));
        for (keep, end) in [(false, 80), (true, 5), (true, 80)] {
            ok(&mut d, "undo", json!({}));
            ok(&mut d, "drag", json!({"kind": "MOVE", "at": [5, 5], "view": VIEW}));
            for x in [10, 35, end] {
                ok(&mut d, "drag_to", json!({"at": [x, 5], "free": true}));
            }
            ok(&mut d, "drag_end", json!({"keep": keep}));
            if keep && end != 5 {
                assert_eq!(boxed(&mut d, &id)[0], 80.0);
                assert!(d.ask("redo", &json!({})).is_err());
            } else {
                assert_eq!(boxed(&mut d, &id)[0], 5.0);
                ok(&mut d, "redo", json!({}));
                assert_eq!(boxed(&mut d, &id)[0], 120.0);
            }
        }
    }
}

#[test]
fn selecting_goes_on_from_what_is_selected() {
    let mut d = desk();
    let made: Vec<String> = (0..2100).map(|i| make(&mut d, json!({"type": if i % 2 == 0 { "RECTANGLE" } else { "ELLIPSE" }, "x": i, "y": 0}))).collect();
    let chosen = |d: &mut Desk| ok(d, "get_selection", json!({}))["nodes"].as_array().unwrap().iter().map(|n| n["id"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    ok(&mut d, "update_node", json!({"id": made[5], "set": {"locked": true}}));
    assert_eq!(ok(&mut d, "select", json!({"what": "ALL"}))["count"], 2099, "locked layers stay out");
    ok(&mut d, "set_selection", json!({"ids": [made[0]]}));
    assert_eq!(ok(&mut d, "select", json!({"what": "ALIKE"}))["count"], 1050);
    ok(&mut d, "set_selection", json!({"ids": [made[4]]}));
    for (what, next) in [("NEXT", 6), ("PREVIOUS", 4), ("PREVIOUS", 3)] {
        ok(&mut d, "select", json!({"what": what}));
        assert_eq!(chosen(&mut d), [made[next].clone()], "{what}");
    }
    ok(&mut d, "set_selection", json!({"ids": [made[0]]}));
    ok(&mut d, "select", json!({"what": "PREVIOUS"}));
    assert_eq!(chosen(&mut d), [made[2099].clone()]);
    let group = ok(&mut d, "group", json!({"ids": [made[1], made[2]]}))["id"].clone();
    ok(&mut d, "set_selection", json!({"ids": [group]}));
    ok(&mut d, "select", json!({"what": "INSIDE"}));
    assert_eq!(chosen(&mut d), [made[1].clone(), made[2].clone()]);
    assert_eq!(ok(&mut d, "select", json!({"what": "INSIDE"}))["count"], 2, "nothing inside changes nothing");
}

#[test]
fn a_layer_dropped_on_a_frame_goes_into_it() {
    let mut d = desk();
    let frame = make(&mut d, json!({"type": "FRAME", "x": 500, "y": 0, "width": 400, "height": 400}));
    let a = make(&mut d, json!({"type": "RECTANGLE", "x": 0, "y": 0, "width": 100, "height": 100}));
    ok(&mut d, "set_selection", json!({"ids": [a]}));
    drag(&mut d, json!({"kind": "MOVE", "at": [50, 50]}), &[json!({"at": [677, 177], "free": false})]);
    let node = ok(&mut d, "get_node", json!({"id": a}));
    assert_eq!(node["parent"], frame);
    assert_eq!(boxed(&mut d, &a)[..2], [127.0, 127.0]);
    drag(&mut d, json!({"kind": "MOVE", "at": [677, 177]}), &[json!({"at": [77, 577]})]);
    assert_ne!(ok(&mut d, "get_node", json!({"id": a}))["parent"], frame);
}

#[test]
fn free_drag_keeps_each_parent_and_moves_each_selected_root_once() {
    let mut d = desk();
    let frame = |d: &mut Desk, x: i32| ok(d, "create_node", json!({
        "type": "FRAME", "x": x, "y": 0, "width": 120, "height": 100,
        "children": [{"type": "RECTANGLE", "ref": "child", "x": 10, "y": 20, "width": 10, "height": 10}]
    }));
    let (a, b) = (frame(&mut d, 0), frame(&mut d, 300));
    let child = |f: &Value| f["refs"]["child"].as_str().unwrap().to_owned();
    let (nested, moved) = (child(&a), child(&b));
    let fixed = make(&mut d, json!({"type": "RECTANGLE", "x": 50, "y": 50, "locked": true}));
    let ids = json!([a["id"], nested, moved, moved, fixed]);
    for keep in [false, true] {
        ok(&mut d, "set_selection", json!({"ids": ids}));
        ok(&mut d, "drag", json!({"kind": "MOVE", "at": [0, 0], "view": VIEW}));
        for x in [20, -10, 20] {
            ok(&mut d, "drag_to", json!({"at": [x, 3], "free": true}));
            assert_eq!(ok(&mut d, "get_node", json!({"id": moved}))["parent"], b["id"]);
            assert_eq!(boxed(&mut d, &moved)[..2], [f64::from(10 + x), 23.0]);
            assert_eq!(boxed(&mut d, &nested)[..2], [10.0, 20.0]);
            assert_eq!(boxed(&mut d, &fixed)[..2], [50.0, 50.0]);
        }
        ok(&mut d, "drag_end", json!({"keep": keep}));
        if keep {
            assert_eq!(ok(&mut d, "undo", json!({}))["layers"], 2);
        }
        assert_eq!(boxed(&mut d, &moved)[..2], [10.0, 20.0]);
        assert_eq!(boxed(&mut d, a["id"].as_str().unwrap())[..2], [0.0, 0.0]);
    }
}

#[test]
fn a_copy_dragged_off_stands_beside_its_original() {
    let mut d = desk();
    let kind = |d: &mut Desk, id: &Value| ok(d, "get_node", json!({"id": id}));
    let copied = |d: &mut Desk, id: &str, at: [f64; 2], to: [f64; 2]| {
        ok(d, "set_selection", json!({"ids": [id]}));
        drag(d, json!({"kind": "COPY", "at": at}), &[json!({"at": to})]);
        let made = ok(d, "state", json!({}))["selection"][0].clone();
        kind(d, &made)
    };
    // The pointer is still over the original when the copy is let go.
    let frame = make(&mut d, json!({"type": "FRAME", "width": 300, "height": 300}));
    let copy = copied(&mut d, &frame, [50.0, 50.0], [90.0, 90.0]);
    assert_eq!((&copy["type"], &copy["parent"]), (&json!("FRAME"), &kind(&mut d, &json!(frame))["parent"]));
    // A component gives instances, and one more variant within its set.
    let one = make(&mut d, json!({"type": "COMPONENT", "name": "One", "x": 1000, "width": 100, "height": 100}));
    let copy = copied(&mut d, &one, [1050.0, 50.0], [1050.0, 450.0]);
    assert_eq!((&copy["type"], &copy["mainComponent"], &copy["y"]), (&json!("INSTANCE"), &json!(one), &json!(400)));
    let two = make(&mut d, json!({"type": "COMPONENT", "name": "Two", "x": 1200, "width": 100, "height": 100}));
    let set = ok(&mut d, "combine_variants", json!({"ids": [one, two]}))["id"].clone();
    ok(&mut d, "update_node", json!({"id": set, "set": {"height": 600}}));
    ok(&mut d, "set_selection", json!({"ids": [one]}));
    let at: Vec<f64> = serde_json::from_value(ok(&mut d, "state", json!({}))["box"].clone()).unwrap();
    let copy = copied(&mut d, &one, [at[0] + 50.0, at[1] + 50.0], [at[0] + 50.0, at[1] + 400.0]);
    assert_eq!((&copy["type"], &copy["parent"]), (&json!("COMPONENT"), &set));
    let copy = copied(&mut d, &one, [at[0] + 50.0, at[1] + 50.0], [at[0] + 50.0, at[1] + 1500.0]);
    assert_eq!((&copy["type"], &copy["mainComponent"]), (&json!("INSTANCE"), &json!(one)));
}

#[test]
fn a_dragged_layer_snaps_to_the_guides_that_are_shown() {
    let mut d = desk();
    let a = make(&mut d, json!({"type": "RECTANGLE", "x": 0, "y": 0, "width": 50, "height": 50}));
    let page = ok(&mut d, "state", json!({}))["page"].clone();
    ok(&mut d, "update_node", json!({"id": page, "set": {"guides": [{"axis": "X", "offset": 200}, {"axis": "Y", "offset": -100}]}}));
    ok(&mut d, "set_selection", json!({"ids": [a]}));
    drag(&mut d, json!({"kind": "MOVE", "at": [10, 10], "guides": true}), &[json!({"at": [213, -93]})]);
    assert_eq!(boxed(&mut d, &a)[..2], [200.0, -100.0]);
    ok(&mut d, "undo", json!({}));
    drag(&mut d, json!({"kind": "MOVE", "at": [10, 10]}), &[json!({"at": [213, -93]})]);
    assert_eq!(boxed(&mut d, &a)[..2], [203.0, -103.0], "hidden guides do not attract");
}

#[test]
fn dragging_in_auto_layout_changes_the_order() {
    let mut d = desk();
    let made = ok(&mut d, "create_node", json!({
        "type": "FRAME", "x": 0, "y": 0, "layoutMode": "HORIZONTAL", "itemSpacing": 10,
        "children": [{"type": "RECTANGLE", "ref": "a", "width": 50, "height": 50}, {"type": "RECTANGLE", "ref": "b", "width": 50, "height": 50}, {"type": "RECTANGLE", "ref": "c", "width": 50, "height": 50}],
    }));
    let of = |n: &str| made["refs"][n].as_str().unwrap().to_owned();
    ok(&mut d, "set_selection", json!({"ids": [of("a")]}));
    drag(&mut d, json!({"kind": "MOVE", "at": [25, 25]}), &[json!({"at": [100, 25]})]);
    assert_eq!([boxed(&mut d, &of("a"))[0], boxed(&mut d, &of("b"))[0], boxed(&mut d, &of("c"))[0]], [60.0, 0.0, 120.0]);
    // Two at once keep their order.
    ok(&mut d, "set_selection", json!({"ids": [of("b"), of("a")]}));
    drag(&mut d, json!({"kind": "MOVE", "at": [25, 25]}), &[json!({"at": [169, 25]})]);
    assert_eq!([boxed(&mut d, &of("c"))[0], boxed(&mut d, &of("b"))[0], boxed(&mut d, &of("a"))[0]], [0.0, 60.0, 120.0]);
}

#[test]
fn dragging_a_run_to_its_own_slot_keeps_the_document_and_undo_history() {
    let mut d = desk();
    let children = ["a", "b", "c"].map(|name| json!({"type": "RECTANGLE", "ref": name, "width": 40, "height": 40}));
    let made = ok(&mut d, "create_node", json!({
        "type": "FRAME", "layoutMode": "HORIZONTAL", "width": 120, "height": 40,
        "children": children
    }));
    let ids = &made["refs"];
    let before = (d.session.ed.doc.version(), d.session.ed.doc.undo_depth());
    for selection in [json!([ids["b"], ids["a"]]), json!([ids["a"], ids["b"], ids["c"]])] {
        ok(&mut d, "set_selection", json!({"ids": selection}));
        drag(&mut d, json!({"kind": "MOVE", "at": [20, 20]}), &[json!({"at": [30, 20]})]);
        assert_eq!((d.session.ed.doc.version(), d.session.ed.doc.undo_depth()), before);
    }
}

#[test]
fn sides_and_corners_resize() {
    let mut d = desk();
    let a = make(&mut d, json!({"type": "RECTANGLE", "x": 0, "y": 0, "width": 100, "height": 50}));
    ok(&mut d, "set_selection", json!({"ids": [a]}));
    let from = |hold: [i32; 2], at: [i32; 2]| json!({"kind": "RESIZE", "hold": hold, "at": at});
    drag(&mut d, from([1, 1], [100, 50]), &[json!({"at": [150, 90]})]);
    assert_eq!(boxed(&mut d, &a), [0.0, 0.0, 150.0, 90.0]);
    drag(&mut d, from([-1, 0], [0, 40]), &[json!({"at": [50, 40]})]);
    assert_eq!(boxed(&mut d, &a), [50.0, 0.0, 100.0, 90.0]);
    drag(&mut d, from([1, 1], [150, 90]), &[json!({"at": [250, 90], "even": true})]);
    assert_eq!(boxed(&mut d, &a), [50.0, 0.0, 200.0, 180.0]);
    drag(&mut d, from([1, 0], [250, 90]), &[json!({"at": [200, 90], "centered": true})]);
    assert_eq!(boxed(&mut d, &a), [100.0, 0.0, 100.0, 180.0]);
}

#[test]
fn a_turned_layer_resizes_along_its_own_sides() {
    let mut d = desk();
    let a = make(&mut d, json!({"type": "RECTANGLE", "x": 0, "y": 0, "width": 100, "height": 50, "rotation": 90}));
    ok(&mut d, "set_selection", json!({"ids": [a]}));
    let before = ok(&mut d, "state", json!({}))["outlines"][0]["matrix"].clone();
    // Its width runs down the page.
    drag(&mut d, json!({"kind": "RESIZE", "hold": [1, 0], "at": [50, 75]}), &[json!({"at": [50, 115]})]);
    let node = ok(&mut d, "get_node", json!({"id": a}));
    assert_eq!([node["width"].as_f64(), node["height"].as_f64()], [Some(140.0), Some(50.0)]);
    let after = ok(&mut d, "state", json!({}))["outlines"][0]["matrix"].clone();
    for i in 4..6 {
        assert!((before[i].as_f64().unwrap() - after[i].as_f64().unwrap()).abs() < 1e-3, "{before} {after}");
    }
}

#[test]
fn several_layers_resize_together() {
    let mut d = desk();
    let a = make(&mut d, json!({"type": "RECTANGLE", "x": 0, "y": 0, "width": 50, "height": 50}));
    let b = make(&mut d, json!({"type": "ELLIPSE", "x": 150, "y": 50, "width": 50, "height": 50}));
    ok(&mut d, "set_selection", json!({"ids": [a, b]}));
    drag(&mut d, json!({"kind": "RESIZE", "hold": [1, 1], "at": [200, 100]}), &[json!({"at": [400, 200]})]);
    assert_eq!(boxed(&mut d, &a), [0.0, 0.0, 100.0, 100.0]);
    assert_eq!(boxed(&mut d, &b), [300.0, 100.0, 100.0, 100.0]);
}

#[test]
fn a_scaled_text_grows_with_its_type() {
    let mut d = desk();
    let a = make(&mut d, json!({"type": "TEXT", "x": 0, "y": 0, "characters": "크기", "fontSize": 20}));
    let [_, _, w, h] = boxed(&mut d, &a)[..] else { panic!() };
    ok(&mut d, "set_selection", json!({"ids": [a]}));
    drag(&mut d, json!({"kind": "SCALE", "hold": [1, 1], "at": [w, h]}), &[json!({"at": [w * 2.0, h * 2.0], "free": true})]);
    let node = ok(&mut d, "get_node", json!({"id": a}));
    assert!((node["fontSize"].as_f64().unwrap() - 40.0).abs() < 0.5, "{node}");
}

#[test]
fn turning_stops_at_steps_with_shift() {
    let mut d = desk();
    let a = make(&mut d, json!({"type": "RECTANGLE", "x": 0, "y": 0, "width": 100, "height": 100}));
    ok(&mut d, "set_selection", json!({"ids": [a]}));
    drag(&mut d, json!({"kind": "ROTATE", "at": [110, 50]}), &[json!({"at": [50, 111], "even": true})]);
    assert_eq!(ok(&mut d, "get_node", json!({"id": a}))["rotation"], 90);
}

#[test]
fn drawing_makes_one_layer_where_the_pointer_was() {
    let mut d = desk();
    let frame = make(&mut d, json!({"type": "FRAME", "x": 100, "y": 100, "width": 400, "height": 400}));
    let done = drag(&mut d, json!({"kind": "CREATE", "set": {"type": "RECTANGLE"}, "at": [150, 150]}), &[json!({"at": [170, 160]}), json!({"at": [250, 230]})]);
    let id = done["id"].as_str().unwrap().to_owned();
    assert_eq!(boxed(&mut d, &id), [50.0, 50.0, 100.0, 80.0]);
    assert_eq!(ok(&mut d, "get_node", json!({"id": id}))["parent"], frame);
    ok(&mut d, "undo", json!({}));
    assert!(d.ask("get_node", &json!({"id": id})).is_err(), "one step made it");
    let clicked = drag(&mut d, json!({"kind": "CREATE", "set": {"type": "ELLIPSE"}, "at": [700, 0]}), &[]);
    assert_eq!(boxed(&mut d, clicked["id"].as_str().unwrap()), [700.0, 0.0, 100.0, 100.0]);
    let line = drag(&mut d, json!({"kind": "CREATE", "set": {"type": "LINE"}, "at": [700, 0]}), &[json!({"at": [700, 60]})]);
    let line = ok(&mut d, "get_node", json!({"id": line["id"]}));
    assert_eq!((line["width"].as_f64(), line["rotation"].as_f64()), (Some(60.0), Some(90.0)));
}

#[test]
fn a_frame_drawn_around_layers_takes_them_in() {
    let mut d = desk();
    let a = make(&mut d, json!({"type": "RECTANGLE", "x": 20, "y": 20, "width": 50, "height": 50}));
    let done = drag(&mut d, json!({"kind": "CREATE", "set": {"type": "FRAME"}, "at": [0, 0]}), &[json!({"at": [200, 200]})]);
    assert_eq!(ok(&mut d, "get_node", json!({"id": a}))["parent"], done["id"]);
    assert_eq!(boxed(&mut d, &a), [20.0, 20.0, 50.0, 50.0]);
}

#[test]
fn a_web_frame_is_recognizable_in_the_layer_list_without_exposing_the_url() {
    let mut d = desk();
    let made = ok(&mut d, "import_web_page", json!({"html":"<p>First</p>", "url":"http://localhost:4000/test"}));
    let rows = ok(&mut d, "rows", json!({}));
    assert_eq!(rows["rows"][0]["webPage"], true);
    assert!(!rows.to_string().contains("localhost"));
    ok(&mut d, "update_node", json!({"id":made["id"], "set":{"webPage":null}}));
    assert!(ok(&mut d, "rows", json!({}))["rows"][0]["webPage"].is_null());
}

#[test]
fn rows_show_what_is_unfolded() {
    let mut d = desk();
    let made = ok(&mut d, "create_node", json!({"type": "FRAME", "name": "Outer", "width": 300, "height": 300, "children": [
        {"type": "FRAME", "name": "Inner", "ref": "inner", "width": 100, "height": 100, "children": [{"type": "RECTANGLE", "ref": "leaf", "name": "Leaf", "width": 10, "height": 10}]},
        {"type": "RECTANGLE", "name": "Above", "width": 10, "height": 10},
    ]}));
    assert_eq!(ok(&mut d, "rows", json!({}))["total"], 1);
    assert_eq!(ok(&mut d, "reveal", json!({"id": made["refs"]["leaf"]}))["row"], 3);
    let rows = ok(&mut d, "rows", json!({"start": 1, "count": 2}));
    let names: Vec<_> = rows["rows"].as_array().unwrap().iter().map(|r| (r["name"].clone(), r["depth"].clone())).collect();
    assert_eq!(names, [("Above".into(), 1.into()), ("Inner".into(), 1.into())]);
    ok(&mut d, "fold", json!({"id": made["refs"]["inner"], "open": false}));
    assert_eq!(ok(&mut d, "rows", json!({}))["total"], 3);
}

#[test]
fn clicks_go_one_level_at_a_time() {
    let mut d = desk();
    let made = ok(&mut d, "create_node", json!({"type": "FRAME", "x": 0, "y": 0, "width": 300, "height": 300, "fills": "#FFFFFF", "children": [
        {"type": "FRAME", "ref": "card", "x": 10, "y": 10, "width": 100, "height": 100, "fills": "#EEEEEE", "children": [
            {"type": "RECTANGLE", "ref": "leaf", "x": 10, "y": 10, "width": 50, "height": 50}, {"type": "RECTANGLE", "ref": "other", "x": 70, "y": 10, "width": 20, "height": 50}]},
    ]}));
    let refs = &made["refs"];
    let at = json!([30, 30]);
    assert_eq!(ok(&mut d, "pick", json!({"at": at}))["id"], refs["card"]);
    assert_eq!(ok(&mut d, "pick", json!({"at": at, "deep": true}))["id"], refs["leaf"]);
    ok(&mut d, "set_selection", json!({"ids": [refs["card"]]}));
    assert_eq!(ok(&mut d, "pick", json!({"at": at, "enter": true}))["id"], refs["leaf"]);
    ok(&mut d, "set_selection", json!({"ids": [refs["leaf"]]}));
    assert_eq!(ok(&mut d, "pick", json!({"at": [90, 30]}))["id"], refs["other"], "beside the selection");
    assert_eq!(ok(&mut d, "pick", json!({"at": [250, 250]}))["id"], made["id"], "the frame itself where it is empty");
    assert!(ok(&mut d, "pick", json!({"at": [900, 250]}))["id"].is_null());
}

#[test]
fn carets_follow_the_lines_of_a_text() {
    let mut d = desk();
    let id = make(&mut d, json!({"type": "TEXT", "x": 100, "y": 50, "characters": "가나다\n라마바사", "fontSize": 20}));
    let at = ok(&mut d, "caret", json!({"id": id, "start": 1, "end": 5}));
    assert_eq!(at["boxes"].as_array().unwrap().len(), 2);
    assert_eq!(at["matrix"][4], 100.0);
    let down = ok(&mut d, "caret_step", json!({"id": id, "index": 2, "to": "DOWN"}));
    assert_eq!(down["index"], 6);
    assert_eq!(ok(&mut d, "caret_step", json!({"id": id, "index": 6, "to": "LINE_START"}))["index"], 4);
    assert_eq!(ok(&mut d, "caret_step", json!({"id": id, "index": 5, "to": "LINE_END"}))["index"], 8);
    assert_eq!(ok(&mut d, "caret_at", json!({"id": id, "at": [101, 80]}))["index"], 4);
}

#[test]
fn only_what_changed_is_drawn_again() {
    let mut d = desk();
    let a = make(&mut d, json!({"type": "RECTANGLE", "x": 0, "y": 0, "width": 100, "height": 100}));
    make(&mut d, json!({"type": "RECTANGLE", "x": 1000, "y": 0, "width": 100, "height": 100}));
    ok(&mut d, "damage", json!({}));
    d.world("0:1".parse().unwrap());
    ok(&mut d, "update_node", json!({"id": a, "set": {"fills": "#FF0000"}}));
    let boxes = ok(&mut d, "damage", json!({}));
    let list = boxes.as_array().unwrap();
    assert!(!list.is_empty() && list.iter().all(|b| b[0].as_f64().unwrap() + b[2].as_f64().unwrap() < 200.0), "{boxes}");
    assert_eq!(ok(&mut d, "damage", json!({})), json!([]));
}

#[test]
fn where_a_layer_was_is_drawn_again_after_undo_and_while_dragging() {
    let covers = |boxes: &Value, x: f64, y: f64| {
        let has = |b: &Value| {
            let [left, top, w, h] = [0, 1, 2, 3].map(|i| b[i].as_f64().unwrap());
            (left..left + w).contains(&x) && (top..top + h).contains(&y)
        };
        boxes.as_array().unwrap().iter().any(has)
    };
    let mut d = desk();
    let a = make(&mut d, json!({"type": "RECTANGLE", "x": 0, "y": 0, "width": 100, "height": 100}));
    ok(&mut d, "set_selection", json!({"ids": [a]}));
    ok(&mut d, "drag", json!({"kind": "MOVE", "at": [50, 50], "view": VIEW}));
    ok(&mut d, "drag_to", json!({"at": [350, 350], "free": true}));
    ok(&mut d, "damage", json!({}));
    ok(&mut d, "drag_to", json!({"at": [650, 50], "free": true}));
    let boxes = ok(&mut d, "damage", json!({}));
    assert!(covers(&boxes, 350.0, 350.0) && covers(&boxes, 650.0, 50.0), "{boxes}");
    ok(&mut d, "drag_end", json!({"keep": true}));
    ok(&mut d, "damage", json!({}));
    ok(&mut d, "undo", json!({}));
    let boxes = ok(&mut d, "damage", json!({}));
    assert!(covers(&boxes, 650.0, 50.0) && covers(&boxes, 50.0, 50.0), "{boxes}");
}

#[test]
fn a_text_is_drawn_and_typed_in_one_step() {
    let mut d = desk();
    let before = ok(&mut d, "state", json!({}))["undo"].clone();
    ok(&mut d, "drag", json!({"kind": "CREATE", "set": {"type": "TEXT", "characters": ""}, "at": [10, 20], "view": VIEW}));
    let id = ok(&mut d, "drag_end", json!({"keep": true, "open": true}))["id"].clone();
    // A syllable is composed by replacing it again and again.
    for (start, end, text) in [(0, 0, "ㅎ"), (0, 1, "하"), (0, 1, "한"), (1, 1, "글")] {
        ok(&mut d, "type_text", json!({"id": id, "start": start, "end": end, "text": text}));
    }
    ok(&mut d, "gesture_end", json!({"keep": true}));
    let node = ok(&mut d, "get_node", json!({"id": id}));
    assert_eq!(node["characters"], "한글");
    assert_eq!((node["x"].as_f64(), node["y"].as_f64()), (Some(10.0), Some(20.0)));
    ok(&mut d, "undo", json!({}));
    assert_eq!(ok(&mut d, "state", json!({}))["undo"], before);
    ok(&mut d, "redo", json!({}));
    assert_eq!(ok(&mut d, "get_node", json!({"id": id}))["characters"], "한글");
}

#[test]
fn a_drawn_path_stays_where_it_was_drawn() {
    let mut d = desk();
    let frame = make(&mut d, json!({"type": "FRAME", "x": 100, "y": 50, "width": 400, "height": 400}));
    let made = ok(&mut d, "draw_path", json!({
        "set": {"strokes": "#000000", "strokeWeight": 2, "fills": []},
        "vectorNetwork": {"vertices": [{"x": 150, "y": 100}, {"x": 250, "y": 100}, {"x": 250, "y": 180}],
            "segments": [{"start": 0, "end": 1}, {"start": 1, "end": 2, "tangentStart": [30, 0], "tangentEnd": [0, -10]}]},
    }));
    let id = made["id"].as_str().unwrap().to_owned();
    assert_eq!(ok(&mut d, "get_node", json!({"id": id}))["parent"], frame);
    let at = ok(&mut d, "boxes", json!({"ids": [id]}))[0]["matrix"].clone();
    let net = ok(&mut d, "get_vector", json!({"id": id}));
    let on_page = |i: usize| [net["vertices"][i]["x"].as_f64().unwrap() + at[4].as_f64().unwrap(), net["vertices"][i]["y"].as_f64().unwrap() + at[5].as_f64().unwrap()];
    assert_eq!([on_page(0), on_page(1), on_page(2)], [[150.0, 100.0], [250.0, 100.0], [250.0, 180.0]]);
    // Moving a point keeps the others in place although the box of the layer changes.
    let mut moved = net.clone();
    moved["vertices"][0]["x"] = (-40).into();
    ok(&mut d, "update_node", json!({"id": id, "set": {"vectorNetwork": moved}}));
    let at = ok(&mut d, "boxes", json!({"ids": [id]}))[0]["matrix"].clone();
    let net = ok(&mut d, "get_vector", json!({"id": id}));
    assert_eq!(net["vertices"][2]["x"].as_f64().unwrap() + at[4].as_f64().unwrap(), 250.0);
    assert_eq!(net["vertices"][0]["x"].as_f64().unwrap() + at[4].as_f64().unwrap(), 110.0);
}

#[test]
fn the_window_learns_what_to_draw_around_layers() {
    let mut d = desk();
    assert_eq!(ok(&mut d, "page_box", json!({})), Value::Null);
    let a = make(&mut d, json!({"type": "FRAME", "name": "A", "width": 100, "height": 50}));
    let b = make(&mut d, json!({"type": "FRAME", "name": "B", "x": 200, "width": 100, "height": 50}));
    let button = make(&mut d, json!({"type": "RECTANGLE", "parent": a, "width": 20, "height": 10}));
    ok(&mut d, "update_node", json!({"id": button, "set": {"locked": true, "reactions": [{"trigger": "ON_CLICK", "target": b}]}}));
    assert_eq!(ok(&mut d, "page_box", json!({}))["box"], json!([0, 0, 300, 50]));
    let labels = ok(&mut d, "labels", json!({}));
    let mut names: Vec<_> = labels.as_array().unwrap().iter().map(|l| l["name"].as_str().unwrap()).collect();
    names.sort_unstable();
    assert_eq!(names, ["A", "B"]);
    let links = ok(&mut d, "links", json!({}));
    assert_eq!((&links[0]["id"], &links[0]["target"], links.as_array().unwrap().len()), (&json!(button), &json!(b), 1));
    assert_eq!(ok(&mut d, "siblings", json!({"id": a})), json!({"front": b, "back": null}));
    ok(&mut d, "set_selection", json!({"ids": [button]}));
    assert_eq!(ok(&mut d, "state", json!({}))["outlines"][0]["locked"], true);

    ok(&mut d, "marquee", json!({"area": [-5, -5, 110, 60]}));
    assert_eq!(ok(&mut d, "state", json!({}))["selection"], json!([a]));
    ok(&mut d, "marquee", json!({"area": [195, -5, 110, 60], "add": true, "with": [a]}));
    assert_eq!(ok(&mut d, "state", json!({}))["selection"], json!([a, b]));

    ok(&mut d, "update_node", json!({"id": button, "set": {"locked": false}}));
    ok(&mut d, "place_nodes", json!({"ids": [button], "parent": b}));
    assert_eq!(ok(&mut d, "get_node", json!({"id": button}))["parent"], json!(b));
}

#[test]
fn something_new_is_dropped_into_the_frame_there_as_one_step() {
    let mut d = desk();
    let plain = make(&mut d, json!({"type": "FRAME", "x": 100, "y": 100, "width": 200, "height": 200}));
    let flow = make(&mut d, json!({"type": "FRAME", "x": 400, "y": 0, "layoutMode": "HORIZONTAL", "itemSpacing": 10, "children": [
        {"type": "RECTANGLE", "name": "a", "width": 50, "height": 50}, {"type": "RECTANGLE", "name": "b", "width": 50, "height": 50}]}));
    let steps = |d: &mut Desk| ok(d, "state", json!({}))["undo"].as_u64().unwrap();
    let before = steps(&mut d);

    let new = make(&mut d, json!({"type": "ELLIPSE", "width": 40, "height": 20}));
    ok(&mut d, "drop_nodes", json!({"ids": [new], "at": [150, 150], "into": true}));
    assert_eq!(boxed(&mut d, &new), [30.0, 40.0, 40.0, 20.0]);
    assert_eq!(ok(&mut d, "get_node", json!({"id": new}))["parent"], plain.as_str());
    assert_eq!(steps(&mut d), before + 1);

    let between = make(&mut d, json!({"type": "ELLIPSE", "width": 10, "height": 10}));
    ok(&mut d, "drop_nodes", json!({"ids": [between], "at": [458, 20], "into": true}));
    let row = ok(&mut d, "get_page", json!({"id": flow, "depth": 1}));
    let names: Vec<_> = row["children"].as_array().unwrap().iter().map(|n| n["name"].as_str().unwrap().to_owned()).collect();
    assert_eq!(names, ["a", "Ellipse", "b"]);
    ok(&mut d, "undo", json!({}));
    assert!(d.ask("get_node", &json!({"id": between})).is_err(), "one step made it and placed it");

    // Without `into` it stays where it was made.
    let loose = make(&mut d, json!({"type": "ELLIPSE", "width": 40, "height": 20}));
    ok(&mut d, "drop_nodes", json!({"ids": [loose], "at": [150, 150]}));
    assert_eq!(boxed(&mut d, &loose), [130.0, 140.0, 40.0, 20.0]);
}

#[test]
fn instances_keep_the_sizes_of_the_file_until_the_layout_of_their_component_changes() {
    let mut d = desk();
    let icon = make(&mut d, json!({"type": "COMPONENT", "x": -500, "y": 0, "width": 16, "height": 16, "children": [{"type": "ELLIPSE", "width": 16, "height": 16, "fills": "#FFFFFF"}]}));
    let button = make(&mut d, json!({"type": "COMPONENT", "x": -300, "y": 0, "layoutMode": "HORIZONTAL", "itemSpacing": 6, "padding": 8, "layoutSizingHorizontal": "HUG", "layoutSizingVertical": "HUG", "fills": "#7B61FF", "children": [{"type": "TEXT", "characters": "확인", "fontSize": 13}]}));
    ok(&mut d, "create_instance", json!({"component": icon, "parent": button}));
    let used: Vec<String> = (0..3).map(|i| ok(&mut d, "create_instance", json!({"component": button, "x": i * 200, "y": 300}))["id"].as_str().unwrap().to_owned()).collect();
    let laid = boxed(&mut d, &used[0]);
    // The program that wrote the file measured the text a little wider.
    let ed = &mut d.session.ed;
    for id in &used {
        ed.doc.update(id.parse().unwrap(), |n| n.size[0] += 0.5).unwrap();
    }
    ed.scene.recompute(&ed.doc);
    ok(&mut d, "damage", json!({}));

    ok(&mut d, "set_selection", json!({"ids": [button]}));
    drag(&mut d, json!({"kind": "MOVE", "at": [-290, 5], "zoom": 1}), &[json!({"at": [-250, 40], "free": true})]);
    let boxes = ok(&mut d, "damage", json!({}));
    assert!(boxes.as_array().unwrap().iter().all(|b| b[1].as_f64().unwrap() < 200.0), "only the component is drawn again: {boxes}");
    assert_eq!(boxed(&mut d, &used[0])[2], laid[2] + 0.5);

    ok(&mut d, "set_selection", json!({"ids": [used[0]]}));
    drag(&mut d, json!({"kind": "MOVE", "at": [10, 310], "zoom": 1}), &[json!({"at": [20, 330], "free": true})]);
    assert_eq!(boxed(&mut d, &used[0]), [laid[0] + 10.0, laid[1] + 20.0, laid[2] + 0.5, laid[3]], "an instance that moves keeps its size too");

    ok(&mut d, "update_node", json!({"id": button, "set": {"fills": "#FF0000"}}));
    let node = ok(&mut d, "get_node", json!({"id": used[1]}));
    assert_eq!((node["fills"][0]["color"].as_str(), node["width"].as_f64()), (Some("#FF0000"), Some(laid[2] + 0.5)));

    ok(&mut d, "update_node", json!({"id": button, "set": {"itemSpacing": 10}}));
    assert_eq!(boxed(&mut d, &used[2])[2], laid[2] + 4.0);
}

#[test]
fn a_document_that_comes_back_gets_the_fonts_added_meanwhile() {
    let (mut kept, mut other) = (desk(), desk());
    make(&mut kept, json!({"type": "TEXT", "characters": "简体"}));
    let version = |d: &mut Desk| ok(d, "state", json!({}))["version"].as_u64().unwrap();
    let steps = ok(&mut kept, "state", json!({}))["undo"].clone();
    assert!(kept.lacks_letters());
    other.follow(&mut kept);
    assert!(version(&mut other) > version(&mut kept));
    other.add_font(include_bytes!("../../assets/fonts/NotoSansSC-spare.ttf").to_vec()).unwrap();
    kept.follow(&mut other);
    assert!(version(&mut kept) > version(&mut other));
    assert_eq!(ok(&mut kept, "state", json!({}))["undo"], steps);
    kept.picture(1.0, 0.0, 0.0, 64, 64);
    assert!(!kept.lacks_letters());
}

#[test]
fn layout_guides_are_shown_and_attract_what_moves_between_them() {
    let mut d = desk();
    let grid = json!([{"pattern": "COLUMNS", "alignment": "MIN", "count": 2, "sectionSize": 60, "gutterSize": 20, "offset": 30, "color": "#0088FF1A"}, {"pattern": "GRID", "sectionSize": 10, "visible": false}]);
    let frame = make(&mut d, json!({"type": "COMPONENT", "x": 1000, "y": 0, "width": 400, "height": 300, "children": [{"type": "FRAME", "name": "Inner", "x": 200, "width": 100, "height": 50, "layoutGrids": grid}]}));
    let copy = ok(&mut d, "create_instance", json!({"component": frame, "x": 0, "y": 0}))["id"].clone();
    let shown = ok(&mut d, "layout_grids", json!({}));
    assert_eq!(shown.as_array().unwrap().len(), 2, "also inside the instance: {shown}");
    assert_eq!(shown[0]["grids"], json!([{"color": "#0088FF1A", "stripes": [[0, 30.0, 90.0], [0, 110.0, 170.0]]}]));
    ok(&mut d, "delete_node", json!({"id": copy}));
    ok(&mut d, "update_node", json!({"id": frame, "set": {"layoutGrids": grid}}));
    let a = make(&mut d, json!({"type": "RECTANGLE", "parent": frame, "x": 0, "y": 100, "width": 13, "height": 13}));
    ok(&mut d, "set_selection", json!({"ids": [a]}));
    drag(&mut d, json!({"kind": "MOVE", "at": [1000, 100], "grids": true}), &[json!({"at": [1107, 137]})]);
    assert_eq!(boxed(&mut d, &a)[0], 110.0);
    ok(&mut d, "undo", json!({}));
    drag(&mut d, json!({"kind": "MOVE", "at": [1000, 100]}), &[json!({"at": [1107, 137]})]);
    assert_eq!(boxed(&mut d, &a)[0], 107.0, "hidden guides do not attract");
}

#[test]
fn a_model_in_the_window_learns_what_it_can_ask_for() {
    let mut d = desk();
    let all = ok(&mut d, "commands", json!({}));
    let one = |name: &str| all.as_array().unwrap().iter().find(|c| c["name"] == name).cloned();
    let make = one("create_node").unwrap();
    assert_eq!((&make["role"], &make["isTool"], &make["schema"]["type"]), (&json!("Edit"), &json!(true), &json!("object")));
    assert_eq!(one("get_node").unwrap()["schema"]["required"], json!(["id"]));
    assert_eq!(one("delete_node").unwrap()["schema"]["properties"]["ids"]["items"], json!({}));
    assert_eq!(one("rotate").unwrap()["isTool"], false);
    // A window has no open transactions.
    assert!(one("begin_transaction").is_none() && !all.to_string().contains("open transaction"));
}

#[test]
fn packed_font_does_not_keep_a_doubled_buffer() {
    use std::io::Write as _;
    let font = include_bytes!("../../assets/fonts/NotoSansKR.ttf");
    let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    packed.write_all(font).unwrap();
    let mut bytes = packed.finish().unwrap();
    let out = super::unpacked(bytes.clone()).unwrap();
    assert_eq!(out.as_slice(), font);
    assert!(out.capacity() <= out.len() + 1, "capacity {}", out.capacity());
    bytes.last_chunk_mut::<4>().unwrap().fill(255);
    assert!(super::unpacked(bytes).is_err());
}
