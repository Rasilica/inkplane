use super::*;
use crate::{
    api::{Session, session_for_tests},
    id::Id,
    node::{Kind, Rgba},
};
use serde_json::json;

fn call(s: &mut Session, name: &str, args: serde_json::Value) -> serde_json::Value {
    s.call(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// A frame of 200 by 100 with a red square of 20 at (10, 40).
fn scene() -> (Session, String, String) {
    let mut s = session_for_tests();
    let made = call(&mut s, "create_node", json!({"type": "FRAME", "name": "Screen", "width": 200, "height": 100, "fills": "#FFFFFF", "children": [{"type": "RECTANGLE", "ref": "box", "name": "Box", "x": 10, "y": 40, "width": 20, "height": 20, "fills": "#FF0000"}]}));
    let id = |v: &serde_json::Value| v.as_str().unwrap().to_owned();
    (s, id(&made["id"]), id(&made["refs"]["box"]))
}

fn values(s: &mut Session, id: &str, time: f64) -> serde_json::Value {
    call(s, "get_motion", json!({"id": id, "time": time}))["layers"][0]["values"].clone()
}

#[test]
fn values_go_from_keyframe_to_keyframe_by_the_easing_of_the_later() {
    let keys = read_keys(Field::X, &json!([{"time": 2, "value": 10, "easing": "LINEAR"}, {"time": 1, "value": 0}, {"time": 3, "value": 50, "easing": "HOLD"}, {"time": 4, "value": 90, "easing": [0.0, 0.0, 1.0, 1.0]}]), "keys").unwrap();
    let track = Track { field: Field::X, keys };
    let at = |t: f64| track.at(t).number().unwrap();
    // Before the first and after the last nothing changes; on a keyframe it has just that value.
    assert_eq!([at(0.0), at(1.0), at(2.0), at(3.0), at(9.0)], [0.0, 0.0, 10.0, 50.0, 90.0]);
    assert!((at(1.25) - 2.5).abs() < 1e-3 && (at(3.5) - 70.0).abs() < 1e-3);
    assert_eq!(at(2.999), 10.0);
    // Halfway through a color both are mixed.
    let mut fade = Track { field: Field::named("fills/0/color").unwrap(), keys: Vec::new() };
    fade.put(read_keys(fade.field, &json!([{"time": 0, "value": "#000000"}, {"time": 1, "value": "#FF0000"}]), "keys").unwrap());
    assert_eq!(fade.at(0.5), Val::Color(Rgba([0.5, 0.0, 0.0, 1.0])));
}

#[test]
fn paths_turn_into_each_other_when_they_have_the_same_parts() {
    let track = |a: &str, b: &str| Track { field: Field::Path, keys: read_keys(Field::Path, &json!([{"time": 0, "value": a}, {"time": 1, "value": b, "easing": "LINEAR"}]), "keys").unwrap() };
    let at = |track: &Track, t: f64| track.at(t).show();
    assert_eq!(at(&track("M0 0L10 0L10 10Z", "M0 0L20 0L20 20Z"), 0.5), json!("M0,0 L15,0 L15,15 Z"));
    // A line and a curve meet as curves.
    let bent = track("M0 0L10 0", "M0 0C0 10 10 10 10 0");
    assert_eq!(at(&bent, 0.5), json!("M0,0 C0,5 10,5 10,0"));
    // Others change at the end.
    let other = track("M0 0L10 0", "M0 0L10 0L10 10");
    assert_eq!((at(&other, 0.9), at(&other, 1.0)), (json!("M0,0 L10,0"), json!("M0,0 L10,0 L10,10")));
}

#[test]
fn a_layer_moves_turns_and_grows_about_its_center() {
    let mut node = Node::new(Kind::Rectangle, "Box");
    (node.size, node.transform) = ([20.0, 10.0], crate::node::Matrix::at(100.0, 50.0));
    let track = |name: &str, value: f64| { let field = Field::named(name).unwrap(); Track { field, keys: read_keys(field, &json!([{"time": 0, "value": value}]), "k").unwrap() } };
    let corner = |tracks: &[Track], x: f64, y: f64| { let p = posed(&node, tracks, 0.0).transform.affine() * kurbo::Point::new(x, y); [p.x.round(), p.y.round()] };
    assert_eq!(corner(&[track("x", 5.0), track("y", -5.0)], 0.0, 0.0), [105.0, 45.0]);
    assert_eq!(corner(&[track("scaleX", 2.0)], 0.0, 0.0), [90.0, 50.0]);
    // A quarter turn clockwise takes the top left corner to the top right.
    assert_eq!(corner(&[track("rotation", 90.0)], 0.0, 0.0), [115.0, 45.0]);
    assert_eq!(corner(&[track("rotation", 90.0), track("x", 10.0), track("scaleY", 0.0)], 20.0, 0.0), [120.0, 65.0]);
    // A layer that is turned already grows along the axes around it, as in Figma.
    node.transform = crate::node::Matrix::from_affine(kurbo::Affine::rotate_about(std::f64::consts::FRAC_PI_2, kurbo::Point::new(110.0, 55.0)) * kurbo::Affine::translate((100.0, 50.0)));
    let wide = posed(&node, &[track("scaleX", 2.0)], 0.0).transform.affine().transform_rect_bbox(kurbo::Rect::new(0.0, 0.0, 20.0, 10.0));
    assert_eq!([wide.width().round(), wide.height().round()], [20.0, 20.0]);
}

#[test]
fn keyframes_are_set_changed_and_taken_away() {
    let (mut s, frame, square) = scene();
    call(&mut s, "set_keyframes", json!({"id": square, "field": "opacity", "keyframes": [{"time": 0, "value": 0}, {"time": 1, "value": 1, "easing": "LINEAR"}]}));
    assert_eq!(values(&mut s, &frame, 0.25), json!({"opacity": 0.25}));
    // The same moment again takes the place of the first.
    call(&mut s, "set_keyframes", json!({"id": square, "field": "opacity", "keyframes": [{"time": 1, "value": 0.5}, {"time": 5, "value": 0}]}));
    let all = call(&mut s, "get_motion", json!({"id": square}));
    assert_eq!((&all["frame"], &all["duration"], &all["loop"]), (&json!(frame), &json!(5.0), &json!(true)));
    assert_eq!(all["layers"][0]["tracks"]["opacity"], json!([{"time": 0, "value": 0}, {"time": 1, "value": 0.5}, {"time": 5, "value": 0}]));
    // A frame that says how long it is grows with what is added, and not otherwise.
    call(&mut s, "update_node", json!({"id": frame, "set": {"timeline": {"duration": 1.5, "loop": false}}}));
    call(&mut s, "set_keyframes", json!({"id": square, "field": "x", "keyframes": [{"time": 0.5, "value": 3}]}));
    assert_eq!(call(&mut s, "get_motion", json!({"id": frame}))["duration"], json!(5.0));
    call(&mut s, "remove_keyframes", json!({"id": square, "field": "opacity", "times": [5]}));
    call(&mut s, "remove_keyframes", json!({"id": square, "field": "x"}));
    let all = call(&mut s, "get_motion", json!({"id": frame}));
    assert_eq!(all["layers"][0]["tracks"].as_object().unwrap().len(), 1);
    call(&mut s, "remove_keyframes", json!({"id": square}));
    assert_eq!(call(&mut s, "get_node", json!({"id": square})).get("motion"), None);
    // Each was a step.
    call(&mut s, "undo", json!({}));
    assert_eq!(values(&mut s, &frame, 0.0), json!({"opacity": 0}));
}

#[test]
fn what_cannot_move_is_said() {
    let (mut s, _, square) = scene();
    let alone = call(&mut s, "create_node", json!({"type": "RECTANGLE", "width": 10, "height": 10, "name": "Alone"}))["id"].clone();
    for (id, field, keys, says) in [
        (&json!(square), "colour", json!([]), "`colour` cannot be animated"),
        (&json!(square), "opacity", json!([{"time": 0, "value": 2}]), "keyframes[0].value has to be a number from 0 to 1"),
        (&json!(square), "opacity", json!([{"time": -1, "value": 1}]), "keyframes[0].time has to be seconds"),
        (&json!(square), "opacity", json!([{"time": 0, "value": 1, "easing": "SLOW"}]), "keyframes[0].easing cannot be `SLOW`"),
        (&json!(square), "opacity", json!([{"time": 0, "value": 1, "easing": [2, 0, 1, 1]}]), "x from 0 to 1"),
        (&json!(square), "fills/3/color", json!([{"time": 0, "value": "#FFF"}]), "“Box” has no fills/3/color that could change"),
        (&json!(square), "path", json!([{"time": 0, "value": "M0 0L1 1"}]), "has no path"),
        (&alone, "x", json!([{"time": 0, "value": 1}]), "“Alone” is in no frame"),
    ] {
        let error = s.call("set_keyframes", &json!({"id": id, "field": field, "keyframes": keys})).unwrap_err();
        assert!(error.contains(says), "{error}");
    }
}

#[test]
fn a_picture_shows_a_moment_and_leaves_the_document_alone() {
    let (mut s, frame, square) = scene();
    call(&mut s, "set_keyframes", json!({"id": square, "field": "x", "keyframes": [{"time": 0, "value": 0}, {"time": 1, "value": 160, "easing": "LINEAR"}]}));
    let red_at = |s: &mut Session, args: serde_json::Value| -> Vec<u32> {
        let mut all = json!({"id": frame, "format": "PNG"});
        all.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        let png = image::load_from_memory(&s.export(&all).unwrap().bytes).unwrap().to_rgba8();
        (0..png.width()).filter(|x| png.get_pixel(*x, 50).0 == [255, 0, 0, 255]).collect()
    };
    assert_eq!(red_at(&mut s, json!({"time": 0.5})), (90..110).collect::<Vec<_>>());
    assert_eq!(red_at(&mut s, json!({})), (10..30).collect::<Vec<_>>());
    assert!(s.ed.scene.posed().is_empty());
}

#[test]
fn every_common_movement_ends_where_the_layer_is() {
    let (mut s, frame, square) = scene();
    let id: Id = square.parse().unwrap();
    let still = s.ed.scene.node(&s.ed.doc, id).unwrap();
    for preset in presets::NAMES {
        call(&mut s, "animate", json!({"id": square, "preset": preset, "start": 0.5, "duration": 1, "times": 2}));
        let node = s.ed.scene.node(&s.ed.doc, id).unwrap();
        let tracks = tracks_of(&node);
        assert!(!tracks.is_empty() && tracks.iter().all(|t| t.keys[0].time == 0.5 && (t.end() - 1.5).abs() < SAME), "{preset}");
        if !preset.ends_with("OUT") && preset != "SPIN" {
            let mut end = posed(&still, &tracks, 2.0);
            end.extra_mut().trim = None;
            assert_eq!((end.transform, end.opacity), (still.transform, still.opacity), "{preset}");
        }
        call(&mut s, "undo", json!({}));
    }
    // One after the other.
    let other = call(&mut s, "duplicate_node", json!({"id": square}))["ids"][0].clone();
    call(&mut s, "animate", json!({"ids": [square, other], "preset": "MOVE_IN", "side": "LEFT", "stagger": 0.2}));
    let all = call(&mut s, "get_motion", json!({"id": frame, "time": 0.2}));
    assert_eq!(all["layers"][1]["values"], json!({"x": -40, "opacity": 0}));
    assert_eq!(all["layers"][1]["tracks"]["x"][1]["time"], json!(0.7));
}

#[test]
fn motion_is_saved_copied_and_shown_by_instances() {
    let (mut s, frame, square) = scene();
    call(&mut s, "animate", json!({"id": square, "preset": "SPIN"}));
    call(&mut s, "create_component", json!({"id": frame}));
    let copy = call(&mut s, "create_instance", json!({"component": frame, "x": 300, "y": 0}))["id"].as_str().unwrap().to_owned();
    assert_eq!(values(&mut s, &copy, 0.25), json!({"rotation": 90}));
    let mut back = crate::api::tests_round::reopened(&mut s);
    assert_eq!(values(&mut back, &frame, 0.25), json!({"rotation": 90}));
    assert_eq!(values(&mut back, &copy, 0.5), json!({"rotation": 180}));
    // An instance can move in its own way.
    let inside = call(&mut back, "get_motion", json!({"id": copy}))["layers"][0]["id"].clone();
    call(&mut back, "set_keyframes", json!({"id": inside, "field": "rotation", "keyframes": [{"time": 0, "value": 7}], "replace": true}));
    let mut again = crate::api::tests_round::reopened(&mut back);
    assert_eq!((values(&mut again, &copy, 0.0), values(&mut again, &frame, 0.0)), (json!({"rotation": 7}), json!({"rotation": 0})));
}

/// A rounded square with a line around it, two paints and a shadow.
fn rich(s: &mut Session) -> Id {
    let made = call(s, "create_node", json!({"type": "RECTANGLE", "x": 10, "y": 40, "width": 20, "height": 20, "cornerRadius": 2, "strokes": "#0000FF", "strokeWeight": 1,
        "fills": [{"type": "SOLID", "color": "#FF0000"}, {"type": "SOLID", "color": "#00FF00", "opacity": 0.5}],
        "effects": [{"type": "DROP_SHADOW", "color": "#00000080", "offset": {"x": 1, "y": 2}, "radius": 3, "spread": 0}]}));
    made["id"].as_str().unwrap().parse().unwrap()
}

#[test]
fn what_an_edit_changed_is_recorded_and_looks_the_same_at_that_moment() {
    let mut s = session_for_tests();
    let id = rich(&mut s);
    let before = s.ed.doc.get(id).unwrap().clone();
    call(&mut s, "update_node", json!({"id": id.to_string(), "set": {"x": 30, "rotation": 30, "width": 50, "height": 10, "opacity": 0.5, "cornerRadius": 4, "strokeWeight": 3,
        "fills": [{"type": "SOLID", "color": "#FFFF00"}, {"type": "SOLID", "color": "#00FF00", "opacity": 0.25}], "strokes": "#FFFFFF",
        "effects": [{"type": "DROP_SHADOW", "color": "#FF000080", "offset": {"x": 5, "y": 6}, "radius": 7, "spread": 8}]}}));
    let after = s.ed.doc.get(id).unwrap().clone();

    let made = record(&before, &after, &[], 1.0, false).unwrap();

    // The layer itself is as it was; its keyframes begin there and end at what the edit made.
    assert_eq!((&made.node.fills, &made.node.effects, made.node.size, made.node.opacity), (&before.fills, &before.effects, before.size, before.opacity));
    for (time, want) in [(0.0, &before), (1.0, &after)] {
        let now = posed(&made.node, &made.tracks, time);
        assert_eq!((now.size, now.opacity, now.corners, now.stroke.weight), (want.size, want.opacity, want.corners, want.stroke.weight));
        assert_eq!((&now.fills, &now.strokes, &now.effects), (&want.fills, &want.strokes, &want.effects));
        let (now, want) = (now.transform.affine().as_coeffs(), want.transform.affine().as_coeffs());
        assert!(now.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-3), "{time}: {now:?} {want:?}");
    }
    // Every one of them can be asked for what it is without a movement.
    for track in &made.tracks {
        assert!(base(&before, track.field).is_some(), "{:?}", track.field);
    }
}

#[test]
fn an_edit_that_cannot_move_is_left_as_an_edit() {
    let mut s = session_for_tests();
    let id = rich(&mut s);
    let before = s.ed.doc.get(id).unwrap().clone();
    let changed = |change: &dyn Fn(&mut Node)| {
        let mut after = Node::clone(&before);
        change(&mut after);
        record(&before, &after, &[], 1.0, false).is_some()
    };
    assert!(changed(&|n| n.opacity = 0.1));
    assert!(!changed(&|_| {}) && !changed(&|n| n.name = "Other".into()));
    assert!(!changed(&|n| n.parent = Id::default()));
    assert!(!changed(&|n| n.effects = Default::default()) && !changed(&|n| n.fills = Default::default()));
    // A mirrored layer cannot get there by turning.
    assert!(!changed(&|n| n.transform = crate::node::Matrix::from_affine(n.transform.affine() * kurbo::Affine::FLIP_X)));
}

#[test]
fn a_vector_has_its_path_as_what_it_is_without_movement() {
    let mut s = session_for_tests();
    let made = call(&mut s, "create_node", json!({"type": "VECTOR", "width": 10, "height": 10, "svgPath": "M0 0L10 0L10 10Z", "fills": "#000000"}));
    let node = s.ed.doc.get(made["id"].as_str().unwrap().parse().unwrap()).unwrap().clone();
    assert!(matches!(base(&node, Field::Path), Some(Val::Path(p)) if p.elements().len() >= 4));
    // One with a color of its own cannot be asked for that of a second paint.
    assert!(base(&node, Field::named("fills/3/color").unwrap()).is_none() && base(&node, Field::named("effects/0/radius").unwrap()).is_none());
}
