use inkplane::Editor;
use serde_json::{Value, json};

fn sheet() -> Value {
    let mut layer = json!({"kind":"rect","x":10,"y":20,"w":100,"h":100,"color":"#312810"});
    let bottom = layer.clone();
    layer["kind"] = json!("ellipse");
    json!({"version":1,"width":640,"height":480,"background":"#FFFFFF","layers":[bottom,layer]})
}

fn send(e: &mut Editor, msg: Value) -> bool {
    e.apply(&msg.to_string()).is_ok()
}

#[test]
fn snap_uses_visible_targets_and_screen_distance() {
    let mut e = Editor::default();
    let mut doc = sheet();
    doc["layers"][1]["x"] = json!(200);
    assert!(send(&mut e, json!({"open":doc})));
    let s = e.snap_targets(&[1, 0]);
    assert_eq!(s[0].snap(257, 1.), Some((260, 320.)));
    assert_eq!(s[1].snap(166, 1.), Some((170, 240.)));
    assert_eq!(s[0].snap(257, 2.), None);
    assert_eq!(s[0].snap(85, 1.), Some((90, 200.)));
    assert_eq!(s[0].snap(84, 1.), None);
    assert_eq!(s[0].snap(3, 1.), None);
    assert_eq!(s[1].snap(0, 1.), None);
    assert!(send(&mut e, json!({"visibility":1})));
    assert_eq!(e.snap_targets(&[1, 0])[0].snap(85, 1.), None);
    assert!(send(&mut e, json!({"visibility":1})));
    let both = e.snap_targets(&[1, 1]);
    assert_eq!(both[0].snap(161, 1.), Some((165, 320.)));
    assert_eq!(both[0].snap(85, 1.), None);
}

#[test]
fn image_crop_is_validated_and_reversible() {
    let mut e = Editor::default();
    let mut layer = sheet()["layers"][0].clone();
    layer["kind"] = json!("image");
    assert!(!send(&mut e, json!({"insert":[0,layer]})));
    layer["image"] = json!({"id":1,"zoom":100,"fx":50,"fy":50});
    assert!(send(&mut e, json!({"insert":[0,layer]})));
    let original = e.document().clone();
    for (k, v) in [
        ("zoom", 99),
        ("zoom", 501),
        ("fx", 101),
        ("fy", -1),
        ("id", 0),
    ] {
        let mut bad = layer.clone();
        bad["image"][k] = json!(v);
        assert!(!send(&mut e, json!({"set":[0,bad]})));
    }
    assert_eq!(e.document(), &original);
    layer["image"]["zoom"] = json!(200);
    assert!(send(&mut e, json!({"set":[0,layer]})));
    assert_eq!(e.hit(40., 40.), Some(0));
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &original);
}

#[test]
fn vector_merge_style_and_undo() {
    let mut e = Editor::default();
    assert!(send(&mut e, json!({"open":sheet()})));
    let before = e.document().clone();
    let mut path = sheet()["layers"][0].clone();
    path["kind"] = json!("path");
    path["points"] = json!([[0, 0, 0, 0], [10000, 0, 0, 0], [0, 10000, 0, 0]]);
    path["style"] = json!({"opacity":50,"mask":"ellipse"});
    assert!(send(&mut e, json!({"merge":[0,1,path]})));
    assert_eq!(e.hit(11., 21.), None);
    assert_eq!(e.hit(45., 55.), Some(0));
    assert_eq!(e.hit(85., 95.), None);
    for bad in [
        json!({"opacity":101}),
        json!({"blur":500}),
        json!({"font":"oops"}),
        json!({"gradient":"url(x)"}),
    ] {
        path["style"] = bad;
        assert!(!send(&mut e, json!({"set":[0,path]})));
    }
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &before);
    assert!(send(&mut e, json!("redo")));
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &before);
}

#[test]
fn picks_topmost_visible_shape() {
    let mut e = Editor::default();
    assert!(send(&mut e, json!({"open":sheet()})));
    assert_eq!(e.hit(60., 70.), Some(1));
    assert_eq!(e.hit(11., 21.), Some(0));
    assert_eq!(e.hit(5., 0.), None);
    let mut layer = sheet()["layers"][1].clone();
    layer["hidden"] = json!(true);
    assert!(send(&mut e, json!({"set":[1,layer]})));
    assert_eq!(e.hit(60., 70.), Some(0));
}

#[test]
fn edits_are_reversible_and_redo_branches() {
    let mut e = Editor::default();
    assert!(send(&mut e, json!({"open":sheet()})));
    let original = e.document().clone();
    let mut layer = sheet()["layers"][1].clone();
    layer["x"] = json!(180);
    assert!(send(&mut e, json!({"set":[1,layer]})));
    assert_eq!(e.hit(230., 70.), Some(1));
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &original);
    assert!(send(&mut e, json!("redo")));
    assert!(send(&mut e, json!("undo")));
    assert!(send(&mut e, json!({"remove":0})));
    assert!(!send(&mut e, json!("redo")));
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &original);
    assert!(send(&mut e, json!({"swap":[0,1]})));
    assert_eq!(e.hit(11., 21.), Some(1));
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &original);
}

#[test]
fn invalid_file_or_edit_keeps_work_and_history() {
    let mut e = Editor::default();
    assert!(send(&mut e, json!({"open":sheet()})));
    assert!(send(&mut e, json!({"remove":1})));
    let current = e.document().clone();
    for (field, val) in [
        ("version", json!(2)),
        ("width", json!(99999)),
        ("background", json!("red")),
    ] {
        let mut bad = sheet();
        bad[field] = val;
        assert!(!send(&mut e, json!({"open":bad})));
    }
    assert!(!send(&mut e, json!({"remove":99})));
    assert!(e.apply("not json").is_err());
    assert_eq!(e.document(), &current);
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.hit(60., 70.), Some(1));
}

#[test]
fn border_and_korean_text_roundtrip() {
    let mut e = Editor::default();
    let mut ring = sheet()["layers"][1].clone();
    ring["stroke"] = json!(5);
    assert!(send(&mut e, json!({"insert":[0,ring]})));
    assert_eq!(e.hit(60., 70.), None);
    assert_eq!(e.hit(60., 22.), Some(0));
    let mut text = sheet()["layers"][0].clone();
    text["kind"] = json!("text");
    text["text"] = json!("한글 <제목>");
    assert!(send(&mut e, json!({"insert":[1,text]})));
    assert!(send(&mut e, json!({"paper":[800,600,"#ffeecc"]})));
    let mut copy = Editor::default();
    assert!(send(&mut copy, json!({"open":e.document()})));
    assert_eq!(e.document(), copy.document());
    assert!(!send(&mut copy, json!("undo")));
    assert!(send(&mut e, json!("undo")));
    assert_ne!(e.document(), copy.document());
    assert!(send(&mut e, json!("redo")));
    assert_eq!(e.document(), copy.document());
}

#[test]
fn selection_edits_are_atomic_and_keep_stack_order() {
    let mut e = Editor::default();
    let mut doc = sheet();
    doc["layers"][1]["x"] = json!(300);
    let mut top = doc["layers"][0].clone();
    top["x"] = json!(500);
    doc["layers"].as_array_mut().unwrap().push(top);
    assert!(send(&mut e, json!({"open":doc})));
    let original = e.document().clone();
    assert!(send(&mut e, json!({"move":[[2,0],10,-5]})));
    let moved = e.document().clone();
    let value = serde_json::to_value(&moved).unwrap();
    assert_eq!(value["layers"][0]["y"], 15);
    assert_eq!(value["layers"][1]["x"], 300);
    assert_eq!(value["layers"][2]["x"], 510);
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &original);
    for bad in [
        json!({"move":[[0,2],32500,0]}),
        json!({"move":[[0],0,i32::MIN]}),
        json!({"move":[[0,0],1,0]}),
        json!({"delete":[0,3]}),
        json!({"duplicate":[]}),
        json!({"restore":[]}),
    ] {
        assert!(!send(&mut e, bad));
        assert_eq!(e.document(), &original);
    }
    assert!(send(&mut e, json!("redo")));
    assert_eq!(e.document(), &moved);
    assert!(send(&mut e, json!({"duplicate":[2,0]})));
    let copied = e.document().clone();
    let value = serde_json::to_value(&copied).unwrap();
    assert_eq!(value["layers"][3]["x"], 44);
    assert_eq!(value["layers"][4]["x"], 534);
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &moved);
    assert!(send(&mut e, json!("redo")));
    assert_eq!(e.document(), &copied);
    assert!(send(&mut e, json!({"delete":[2,0]})));
    let deleted = e.document().clone();
    assert_eq!(e.hit(295., 70.), None);
    assert_eq!(e.hit(350., 70.), Some(0));
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &copied);
    assert!(send(&mut e, json!("redo")));
    assert_eq!(e.document(), &deleted);
}

#[test]
fn duplicate_rejects_coordinate_or_count_overflow() {
    let mut e = Editor::default();
    let mut doc = sheet();
    doc["layers"][1]["x"] = json!(32768);
    for _ in 0..2 {
        assert!(send(&mut e, json!({"open":doc})));
        let original = e.document().clone();
        assert!(!send(&mut e, json!({"duplicate":[0,1]})));
        assert_eq!(e.document(), &original);
        assert!(!send(&mut e, json!("undo")));
        doc["layers"] = json!(vec![doc["layers"][0].clone(); 99999]);
    }
}

#[test]
fn groups_roundtrip_and_copies_are_independent() {
    let mut e = Editor::default();
    assert!(send(&mut e, json!({"open":sheet()})));
    let original = e.document().clone();
    assert!(send(&mut e, json!({"group":[1,0]})));
    let grouped = e.document().clone();
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &original);
    assert!(send(&mut e, json!("redo")));
    assert_eq!(e.document(), &grouped);
    let mut broken = serde_json::to_value(&grouped).unwrap();
    broken["layers"][0]["group"] = json!(2);
    for bad in [
        json!({"open":broken}),
        json!({"delete":[0]}),
        json!({"remove":1}),
        json!({"move":[[0],1,0]}),
        json!({"duplicate":[1]}),
        json!({"ungroup":[0]}),
        json!({"group":[0,1]}),
    ] {
        assert!(!send(&mut e, bad));
        assert_eq!(e.document(), &grouped);
    }
    assert!(send(&mut e, json!({"open":grouped})));
    assert!(send(&mut e, json!({"visibility":0})));
    assert_eq!(e.hit(60., 70.), None);
    assert!(send(&mut e, json!("undo")));
    assert!(send(&mut e, json!({"duplicate":[0,1]})));
    let copy = e.document().clone();
    let v = serde_json::to_value(&copy).unwrap();
    let l = &v["layers"];
    assert_eq!(l[0]["group"], l[1]["group"]);
    assert_eq!(l[2]["group"], l[3]["group"]);
    assert_ne!(l[0]["group"], l[2]["group"]);
    assert!(send(&mut e, json!({"ungroup":[2,3]})));
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &copy);
    assert!(send(&mut e, json!({"delete":[2,3]})));
    assert_eq!(e.document(), &grouped);
    assert!(send(&mut e, json!({"ungroup":[0,1]})));
    assert_eq!(e.document(), &original);
}

#[test]
fn history_and_input_are_bounded() {
    let mut e = Editor::default();
    for i in 1..=105 {
        assert!(send(&mut e, json!({"paper":[i,600,"#ffeecc"]})));
    }
    assert!(e.apply(&" ".repeat(4194305)).is_err());
    for _ in 0..100 {
        assert!(send(&mut e, json!("undo")));
    }
    assert!(!send(&mut e, json!("undo")));
    assert_eq!(serde_json::to_value(e.document()).unwrap()["width"], 5);
}

#[test]
fn independent_frames() {
    let mut p = inkplane::Project::default();
    p.apply(&json!({"open":sheet()}).to_string()).unwrap();
    p.apply(r#"{"delete":[0]}"#).unwrap();
    p.apply(r#""addframe""#).unwrap();
    assert_eq!(
        serde_json::to_value(p.current().document()).unwrap()["layers"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    p.apply(r#"{"frame":0}"#).unwrap();
    p.apply(r#""undo""#).unwrap();
    assert_eq!(
        serde_json::to_value(p.current().document()).unwrap()["layers"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    p.apply(r#""copyframe""#).unwrap();
    assert!(p.apply(r#""undo""#).is_err());
    let before = serde_json::to_value(p.snapshot()).unwrap();
    let mut bad = before.clone();
    bad["frames"][0]["width"] = json!(0);
    assert!(p.apply(&json!({"load":bad}).to_string()).is_err());
    assert_eq!(serde_json::to_value(p.snapshot()).unwrap(), before);
    p.apply(&json!({"load":before}).to_string()).unwrap();
    assert_eq!(serde_json::to_value(p.snapshot()).unwrap(), before);
    for _ in 3..8 {
        p.apply(r#""addframe""#).unwrap();
    }
    assert!(p.apply(r#""addframe""#).is_err());
    assert!(p.apply(r#"{"frame":8}"#).is_err());
    for _ in 1..8 {
        p.apply(r#""dropframe""#).unwrap();
    }
    assert!(p.apply(r#""dropframe""#).is_err());
}

#[test]
fn layout_reflows_and_restores() {
    let mut e = Editor::default();
    assert!(send(&mut e, json!({"open":sheet()})));
    let original = e.document().clone();
    assert!(send(
        &mut e,
        json!({"layout":{"axis":"row","gap":5,"padding":10}})
    ));
    let layers = |e: &Editor| serde_json::to_value(e.document()).unwrap()["layers"].clone();
    assert_eq!(layers(&e)[1]["x"], 115);
    let mut l = layers(&e)[0].clone();
    l["w"] = json!(120);
    assert!(send(&mut e, json!({"set":[0,l]})));
    assert_eq!(layers(&e)[1]["x"], 135);
    assert!(!send(
        &mut e,
        json!({"layout":{"axis":"bad","gap":5,"padding":10}})
    ));
    assert!(send(&mut e, json!("undo")));
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &original);
    assert!(send(&mut e, json!("redo")));
    assert!(send(&mut e, json!({"layout":null})));
    assert!(send(&mut e, json!({"move":[[0],9,9]})));
}
#[test]
fn links_sync_and_detach() {
    for mode in ["component", "color", "style"] {
        let mut e = Editor::default();
        assert!(send(&mut e, json!({"open":sheet()})));
        let layers = |e: &Editor| serde_json::to_value(e.document()).unwrap()["layers"].clone();
        let mut l = layers(&e)[0].clone();
        l["link"] = json!([mode, "강조"]);
        assert!(send(&mut e, json!({"set":[0,l]})));
        assert!(send(&mut e, json!({"duplicate":[0]})));
        l["color"] = json!("#112233");
        l["w"] = json!(123);
        l["style"] = json!({"opacity":45});
        assert!(send(&mut e, json!({"set":[0,l]})));
        let other = layers(&e)[2].clone();
        assert_eq!(other["x"], 34);
        assert_eq!(other["color"], "#112233");
        assert_eq!(other["w"], if mode == "component" { 123 } else { 100 });
        assert_eq!(other["style"]["opacity"] == 45, mode != "color");
        assert!(send(&mut e, json!("undo")));
        assert_eq!(layers(&e)[2]["color"], "#312810");
        assert!(send(&mut e, json!("redo")));
        l["link"] = Value::Null;
        l["color"] = json!("#ffffff");
        assert!(send(&mut e, json!({"set":[0,l]})));
        assert_eq!(layers(&e)[2], other);
    }
}

#[test]
fn hug_and_overflow_are_atomic() {
    let mut e = Editor::default();
    assert!(send(&mut e, json!({"open":sheet()})));
    let old = e.document().clone();
    assert!(send(
        &mut e,
        json!({"layout":{"axis":"column","gap":5,"padding":10,"hug":true}})
    ));
    let snapshot = e.document().clone();
    let mut d = serde_json::to_value(&snapshot).unwrap();
    assert_eq!(
        (d["width"].as_u64(), d["height"].as_u64()),
        (Some(120), Some(225))
    );
    d["layers"][0]["h"] = json!(4096);
    assert!(!send(&mut e, json!({"set":[0,d["layers"][0]]})));
    assert_eq!(&snapshot, e.document());
    assert!(send(&mut e, json!("undo")));
    assert_eq!(&old, e.document());
    assert!(send(&mut e, json!("redo")));
    assert_eq!(&snapshot, e.document());
    assert!(send(&mut e, json!({"delete":[0]})));
    assert_eq!(serde_json::to_value(e.document()).unwrap()["height"], 120);
}

#[test]
fn prototype_is_read_only_and_batches_shapes() {
    let mut p = inkplane::Project::default();
    let mut d = sheet();
    d["layers"][0]["jump"] = json!("next");
    p.apply(&json!({"open":d}).to_string()).unwrap();
    p.apply(r#""addframe""#).unwrap();
    assert_eq!(p.destination(0, 11., 21.), Some(1));
    assert_eq!(p.destination(0, 60., 70.), None);
    assert_eq!(p.destination(9, 60., 70.), None);
    let mut bytes = Vec::new();
    assert!(p.batch(0, &mut bytes));
    assert_eq!(bytes.len(), 40);
    assert_eq!(&bytes[16..20], &[49, 40, 16, 0]);
    assert_eq!(bytes[39], 255);
    assert_eq!(p.current().document(), Editor::default().document());
    d["layers"][1]["hidden"] = json!(true);
    p.apply(&json!({"open":d}).to_string()).unwrap();
    assert!(p.batch(0, &mut bytes));
    assert_eq!(bytes.len(), 20);
    d["layers"][0]["stroke"] = json!(2);
    p.apply(&json!({"open":d}).to_string()).unwrap();
    assert!(!p.batch(0, &mut bytes));
}

#[test]
fn hundred_thousand_layers_round_trip() {
    let mut e = Editor::default();
    let mut doc = sheet();
    doc["layers"] = json!(vec![doc["layers"][0].clone(); 100000]);
    assert!(send(&mut e, json!({"open":doc})));
    let original = e.document().clone();
    let ids: Vec<_> = (0..100000).collect();
    assert!(send(&mut e, json!({"move":[ids,1,0]})));
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &original);
    let extra = doc["layers"][0].clone();
    doc["layers"].as_array_mut().unwrap().push(extra);
    assert!(!send(&mut e, json!({"open":doc})));
    assert_eq!(e.document(), &original);
}

#[test]
fn nested_responsive_layout() {
    let mut e = Editor::default();
    let mut d = sheet();
    let last = d["layers"][0].clone();
    d["layers"].as_array_mut().unwrap().push(last);
    assert!(send(&mut e, json!({"open":d})));
    assert!(send(&mut e, json!({"group":[0,1]})));
    let original = e.document().clone();
    assert!(send(
        &mut e,
        json!({"layout":{"axis":"row","inner":"column","align":"center","spread":true,"gap":10,"padding":10}})
    ));
    let coords = |e: &Editor| serde_json::to_value(e.document()).unwrap()["layers"].clone();
    let l = coords(&e);
    assert_eq!(
        (l[0]["y"].as_i64(), l[1]["y"].as_i64(), l[2]["x"].as_i64()),
        (Some(135), Some(245), Some(530))
    );
    assert!(send(&mut e, json!({"paper":[500,480,"#FFFFFF"]})));
    assert_eq!(coords(&e)[2]["x"], 390);
    assert!(send(&mut e, json!("undo")));
    assert_eq!(coords(&e), l);
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &original);
}
