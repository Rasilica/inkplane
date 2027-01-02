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
fn layer_names_are_per_instance_and_checked_before_edits() {
    let mut e = Editor::default();
    let mut d = sheet();
    let name = "음".repeat(79) + "🎛";
    d["layers"][0]["name"] = json!(name);
    d["layers"][0]["link"] = json!(["component", "Dial"]);
    assert!(send(&mut e, json!({"open":d})));
    assert!(send(&mut e, json!({"duplicate":[0]})));
    let layers = |e: &Editor| serde_json::to_value(e.document()).unwrap()["layers"].clone();
    let mut peer = layers(&e)[2].clone();
    assert_eq!(peer["name"], name);
    peer["name"] = json!("인스턴스 <2>");
    peer["color"] = json!("#FFee22");
    assert!(send(&mut e, json!({"set":[2,peer]})));
    let before = layers(&e);
    assert_eq!(before[0]["name"], name);
    assert_eq!(before[0]["color"], "#FFee22");
    assert_eq!(before[2]["name"], "인스턴스 <2>");
    assert!(before[1].get("name").is_none());
    for bad in [
        json!(""),
        json!("  "),
        json!(" left"),
        json!("right "),
        json!("a\nb"),
        json!("a\u{2028}b"),
        json!("a\u{2029}b"),
        json!("a\u{0001}b"),
        json!(name.clone() + "a"),
        json!([1]),
        json!(1),
    ] {
        peer["name"] = bad.clone();
        assert!(!send(&mut e, json!({"set":[2,peer]})), "{bad:?}");
        d["layers"][0]["name"] = bad;
        assert!(!send(&mut e, json!({"open":d})));
        assert_eq!(layers(&e), before);
    }
    peer["name"] = Value::Null;
    assert!(send(&mut e, json!({"set":[2,peer]})));
    assert!(layers(&e)[2].get("name").is_none());
    assert!(send(&mut e, json!("undo")));
    assert_eq!(layers(&e), before);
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

#[test]
fn glass_and_rounding_are_editable_bounded_and_reversible() {
    let mut e = Editor::default();
    let mut d = sheet();
    d["layers"].as_array_mut().unwrap().truncate(1);
    let mut layer = d["layers"][0].clone();
    let glass = json!({"blur":8,"refraction":50,"highlight":65,"tint":20});
    assert!(send(&mut e, json!({"open":d})));
    let old = e.document().clone();
    layer["style"] = json!({"radius":8192,"glass":glass});
    assert!(send(&mut e, json!({"set":[0,layer]})));
    let new = e.document().clone();
    assert_eq!(e.hit(11., 21.), None);
    assert_eq!(e.hit(60., 21.), Some(0));
    let saved = serde_json::to_value(&new).unwrap();
    assert_eq!(saved["layers"][0]["style"]["glass"], glass);
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &old);
    assert!(send(&mut e, json!("redo")));
    assert_eq!(e.document(), &new);
    for (field, value) in [
        ("blur", 65),
        ("refraction", 101),
        ("tint", -1),
        ("highlight", 101),
        ("other", 0),
    ] {
        let mut bad = layer.clone();
        bad["style"]["glass"][field] = json!(value);
        assert!(!send(&mut e, json!({"set":[0,bad]})));
    }
    for style in [
        json!({"radius":8193}),
        json!({"radius":-1}),
        json!({"glass":{}}),
        json!({"glass":glass,"blur":2}),
    ] {
        let mut bad = layer.clone();
        bad["style"] = style;
        assert!(!send(&mut e, json!({"set":[0,bad]})));
    }
    layer["stroke"] = json!(3);
    assert!(!send(&mut e, json!({"set":[0,layer]})));
    assert_eq!(e.document(), &new);
    layer["style"] = json!({"radius":25,"rotation":90});
    assert!(send(&mut e, json!({"set":[0,layer]})));
    assert_eq!(e.hit(11., 21.), None);
    assert_eq!(e.hit(60., 21.), Some(0));
    assert_eq!(e.hit(60., 24.), None);
    layer["style"] = json!({"rotation":15});
    assert!(send(&mut e, json!({"set":[0,layer]})));
    let serialized = serde_json::to_value(e.document()).unwrap();
    for key in ["radius", "glass"] {
        assert!(serialized["layers"][0]["style"].get(key).is_none())
    }
}

#[test]
fn material_sync_and_shape_restrictions() {
    let mut e = Editor::default();
    let mut d = sheet();
    let effect = json!({"blur":0,"tint":0,"highlight":100,"refraction":100});
    d["layers"][1]["kind"] = json!("rect");
    for l in d["layers"].as_array_mut().unwrap() {
        l["link"] = json!(["style", "panel"]);
        l["style"] = json!({});
    }
    assert!(send(&mut e, json!({"open":d})));
    let mut first = d["layers"][0].clone();
    first["style"] = json!({"radius":18,"glass":effect});
    assert!(send(&mut e, json!({"set":[0,first]})));
    let saved = serde_json::to_value(e.document()).unwrap();
    assert_eq!(saved["layers"][1]["style"]["glass"], effect);
    assert_eq!(saved["layers"][1]["style"]["radius"], 18);
    assert!(send(&mut e, json!({"open":saved})));
    first["kind"] = json!("ellipse");
    first.as_object_mut().unwrap().remove("link");
    assert!(!send(&mut e, json!({"set":[0,first]})));
    first["style"] = json!({"glass":effect});
    assert!(send(&mut e, json!({"set":[0,first]})));
    first["kind"] = json!("text");
    first["text"] = json!("label");
    assert!(!send(&mut e, json!({"set":[0,first]})));
}

#[test]
fn prototype_jump_names_are_stable_and_validated() {
    let mut p = inkplane::Project::default();
    for (jump, expected) in [
        ("next", Some(2)),
        ("previous", Some(0)),
        ("last", Some(2)),
        ("frame1", Some(0)),
        ("frame2", None),
        ("frame3", Some(2)),
        ("frame8", None),
        ("first", Some(0)),
        ("", None),
    ] {
        let mut d = sheet();
        d["layers"][0]["jump"] = json!(jump);
        let book = json!({"version":2,"active":1,"frames":[sheet(),d,sheet()]});
        p.apply(&json!({"load":book}).to_string()).unwrap();
        assert_eq!(p.destination(1, 11., 21.), expected);
        let saved = serde_json::to_value(p.snapshot()).unwrap();
        assert_eq!(
            saved["frames"][1]["layers"][0]["jump"]
                .as_str()
                .unwrap_or(""),
            jump
        );
        d["layers"][0]["jump"] = json!(if jump.is_empty() {
            "frame9"
        } else {
            "elsewhere"
        });
        assert!(p.apply(&json!({"open":d}).to_string()).is_err());
        assert_eq!(serde_json::to_value(p.snapshot()).unwrap(), saved);
    }
}

fn rainbow() -> Value {
    json!({"kind":"linear","angle":0,"end":"#0000ff","stops":[{"at":50,"color":"#ffffff"}]})
}

#[test]
fn multi_stop_fills_and_blends_roundtrip_sync_and_undo() {
    let mut e = Editor::default();
    let mut d = sheet();
    for l in d["layers"].as_array_mut().unwrap() {
        l["link"] = json!(["style", "sun"]);
        l["style"] = json!({"gradient":"#FFEE33"});
    }
    assert!(send(&mut e, json!({"open":d})));
    let old = e.document().clone();
    let mut layer = d["layers"][0].clone();
    let mut max = rainbow();
    max["stops"] = json!([1, 5, 20, 60, 98, 99].map(|at| json!({"at":at,"color":"#aAbbCC"})));
    for g in [
        rainbow(),
        max,
        json!({"kind":"radial","x":100,"y":0,"size":200,"end":"#444444","stops":[]}),
        json!({"kind":"angular","angle":359,"x":0,"y":99,"end":"#abcdef","stops":[]}),
    ] {
        for b in [
            "multiply",
            "screen",
            "overlay",
            "darken",
            "lighten",
            "color-dodge",
            "color-burn",
            "hard-light",
            "soft-light",
            "difference",
            "exclusion",
            "hue",
            "saturation",
            "color",
            "luminosity",
        ] {
            layer["style"] = json!({"gradient":g,"blend":b});
            assert!(send(&mut e, json!({"set":[0,layer]})), "{g} {b}");
            let value = serde_json::to_value(e.document()).unwrap();
            for l in value["layers"].as_array().unwrap() {
                assert_eq!(l["style"]["gradient"], g);
                assert_eq!(l["style"]["blend"], b);
            }
            assert!(send(&mut e, json!("undo")));
            assert_eq!(e.document(), &old);
            assert!(send(&mut e, json!("redo")));
            assert_eq!(serde_json::to_value(e.document()).unwrap(), value);
            assert!(send(&mut e, json!("undo")));
        }
    }
    let initial = serde_json::to_value(e.document()).unwrap();
    assert_eq!(initial["layers"][1]["style"]["gradient"], "#FFEE33");
    assert!(initial["layers"][1]["style"].get("blend").is_none());
}

#[test]
fn malformed_fills_never_replace_or_partially_change_a_layer() {
    let mut e = Editor::default();
    let d = sheet();
    assert!(send(&mut e, json!({"open":d})));
    let saved = e.document().clone();
    let mut layer = d["layers"][0].clone();
    for gradient in [
        json!({}),
        json!(["linear", 0, "#abcdef", []]),
        json!({"kind":"linear","angle":15,"x":null,"end":"#ff0077","stops":[]}),
        json!({"kind":"radial","x":5,"y":0,"size":10,"angle":null,"end":"#ff0077","stops":[]}),
        json!({"kind":"linear","end":"#00ff00","stops":[]}),
        json!({"kind":"radial","x":101,"y":50,"size":40,"end":"#ff0000","stops":[]}),
        json!({"kind":"radial","x":0,"y":50,"size":0,"end":"#00ff00","stops":[]}),
        json!({"kind":"angular","x":0,"y":50,"angle":360,"end":"#00ff00","stops":[]}),
        json!({"kind":"angular","x":0,"y":50,"angle":10,"size":3,"end":"#00ff00","stops":[]}),
    ] {
        layer["style"] = json!({"gradient":gradient});
        assert!(!send(&mut e, json!({"set":[0,layer]})), "{gradient}");
    }
    for (key, bad) in [
        ("angle", json!(360)),
        ("angle", json!(-1)),
        ("x", json!(3)),
        ("kind", json!("texture")),
        ("end", json!("url(x)")),
        ("stops", json!([{"at":25,"color":"red"}])),
        ("stops", json!([[50, "#abcdef"]])),
        ("stops", json!([{"at":50.5,"color":"#abcdef"}])),
        ("stops", json!([{"at":50,"color":"#ffffff","extra":0}])),
    ] {
        let mut g = rainbow();
        g[key] = bad;
        layer["style"] = json!({"gradient":g});
        assert!(!send(&mut e, json!({"set":[0,layer]})), "{g}");
    }
    for ats in [
        vec![0],
        vec![100],
        vec![50, 50],
        vec![60, 40],
        vec![1, 2, 3, 4, 5, 6, 7],
    ] {
        let mut g = rainbow();
        g["stops"] = Value::Array(
            ats.into_iter()
                .map(|at| json!({"at":at,"color":"#eeeeee"}))
                .collect(),
        );
        layer["style"] = json!({"gradient":g});
        assert!(!send(&mut e, json!({"set":[0,layer]})), "{g}");
    }
    for blend in [
        json!(""),
        json!("source-in"),
        json!("unknown"),
        json!(42),
        json!({"multiply":null}),
    ] {
        layer["style"] = json!({"blend":blend});
        assert!(!send(&mut e, json!({"set":[0,layer]})), "{blend}");
    }
    layer["style"] = json!({"gradient":rainbow()});
    let raw = json!({"set":[0,layer]}).to_string();
    for (field, duplicate) in [
        (r#""angle":0"#, r#""angle":0,"angle":0"#),
        (r#""at":50"#, r#""at":50,"at":50"#),
    ] {
        assert!(raw.contains(field));
        assert!(e.apply(&raw.replace(field, duplicate)).is_err());
    }
    layer["kind"] = json!("image");
    layer["image"] = json!({"id":1,"zoom":100,"fx":50,"fy":50});
    assert!(!send(&mut e, json!({"set":[0,layer]})));
    assert_eq!(e.document(), &saved);
}

#[path = "editor/paint.rs"]
mod paint;

#[test]
fn asset_append_is_atomic_and_reversible() {
    let mut e = Editor::default();
    let layers = sheet()["layers"].clone();
    assert!(send(&mut e, json!({"open":sheet()})));
    let state = |e: &Editor| serde_json::to_value(e.document()).unwrap();
    let before = state(&e);
    let mut hidden = layers.clone();
    hidden[1]["hidden"] = json!(true);
    for bad in [json!([]), hidden] {
        assert!(!send(&mut e, json!({"append":bad})));
        assert_eq!(state(&e), before);
    }
    assert!(send(&mut e, json!({"append":layers})));
    let after = state(&e);
    assert!(after["layers"][2]["group"].is_number());
    assert_eq!(after["layers"][2]["group"], after["layers"][3]["group"]);
    assert!(send(&mut e, json!("undo")));
    assert_eq!(state(&e), before);
    assert!(send(&mut e, json!("redo")));
    assert_eq!(state(&e), after);
}
