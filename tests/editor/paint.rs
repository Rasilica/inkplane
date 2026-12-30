use super::*;

#[test]
fn layer_color_roundtrip_preserves_case_and_rejects_malformed_edits() {
    let mut e = Editor::default();
    let escaped = json!({"open":sheet()})
        .to_string()
        .replace("#312810", r"\u0023aB9cF0");
    e.apply(&escaped).unwrap();
    assert_eq!(
        serde_json::to_value(e.document()).unwrap()["layers"][0]["color"],
        "#aB9cF0"
    );
    assert!(send(&mut e, json!({"remove":1})));
    let current = e.document().clone();
    for color in [
        json!(""),
        json!("aB9cF0"),
        json!("#1122334"),
        json!("#1234gf"),
        json!(" #11223"),
        json!("#123가"),
        json!(123),
        json!([35, 48, 48, 48, 48, 48, 48]),
    ] {
        let mut bad = sheet();
        bad["layers"][0]["color"] = color;
        assert!(!send(&mut e, json!({"open":bad})));
        assert_eq!(e.document(), &current);
    }
    assert!(send(&mut e, json!("undo")));
    assert_eq!(
        serde_json::to_value(e.document()).unwrap()["layers"][1]["color"],
        "#aB9cF0"
    );
}

#[test]
fn sparse_style_output_preserves_explicit_opacity_and_required_zeroes() {
    let old = json!({
        "rotation":0,"flipX":false,"flipY":false,"opacity":null,"mask":"",
        "gradient":null,"shadow":0,"blur":0,"font":"","tracking":0,
        "leading":null,"fontSize":null,"alignText":"","radius":0
    });
    let zero = json!({
        "opacity":0,"radius":1,"glass":{"blur":0,"refraction":0,"highlight":0,"tint":0},
        "gradient":{"kind":"linear","angle":0,"end":"#000000","stops":[],"startOpacity":0}
    });
    let styled = json!({
        "rotation":-10,"flipX":true,"flipY":true,"opacity":100,"mask":"diamond",
        "shadow":7,"blur":9,"font":"serif","tracking":-2,"leading":125,
        "fontSize":13,"alignText":"right"
    });
    let mut editor = Editor::default();
    for (input, expected) in [
        (old, json!({})),
        (zero.clone(), zero),
        (styled.clone(), styled),
    ] {
        let mut frame = sheet();
        frame["layers"][0]["style"] = input;
        assert!(send(&mut editor, json!({"open":frame})));
        let saved = serde_json::to_value(editor.document()).unwrap();
        assert_eq!(saved["layers"][0]["style"], expected);
        assert!(saved["layers"][1].get("style").is_none());
        let original = editor.document().clone();
        assert!(send(&mut editor, json!({"open":saved})));
        assert_eq!(editor.document(), &original);
    }
    let mut bad = sheet();
    bad["layers"][0]["style"] = json!({"blur":0,"shadowX":0});
    assert!(!send(&mut editor, json!({"open":bad})));
}

#[test]
fn mixed_frame_rejects_gpu_batch_before_growing_output() {
    let mut p = inkplane::Project::default();
    let mut frame = sheet();
    let base = frame["layers"][0].clone();
    let mut last = base.clone();
    last["style"] = json!({"radius":12});
    let mut layers = vec![base; 2500];
    layers.push(last);
    frame["layers"] = json!(layers);
    p.apply(&json!({"open":frame}).to_string()).unwrap();
    let mut bytes = vec![0xab; 16];
    let capacity = bytes.capacity();
    assert!(!p.batch(0, &mut bytes));
    assert!(bytes.is_empty());
    assert_eq!(
        bytes.capacity(),
        capacity,
        "unsupported frame assembled a partial GPU batch"
    );
    frame["layers"][2500]["hidden"] = json!(true);
    p.apply(&json!({"open":frame}).to_string()).unwrap();
    assert!(p.batch(0, &mut bytes));
    assert_eq!(bytes.len(), 2500 * 20);
    assert_eq!(&bytes[16..20], &[49, 40, 16, 0]);
    assert!(!p.batch(99, &mut bytes));
    assert!(bytes.is_empty());
}

#[test]
fn gpu_batch_encodes_all_channels_and_preserves_order() {
    let mut frame = sheet();
    frame["layers"] = json!(
        (0..512u32)
            .map(|i| {
                let v=i%256;
                let color = format!("#{v:02X}{:02x}{:02X}", 255 - v, (v * 7) % 256);
                json!({
                    "kind":if i%2==0 {"ellipse"} else {"rect"},
                    "x":i as i32-10,"y":5,"w":11,"h":13,
                    "color":if i<256 { color } else { format!("#{v:02x}{:02X}{:02x}",255-v,(v*7)%256) }
                })
            })
            .collect::<Vec<_>>()
    );
    let mut p = inkplane::Project::default();
    p.apply(&json!({"open":frame}).to_string()).unwrap();
    let mut out = vec![];
    assert!(p.batch(0, &mut out));
    assert_eq!(out.len(), 512 * 20);
    for i in 0..512usize {
        let row = &out[i * 20..(i + 1) * 20];
        assert_eq!(row[..4], (i as f32 - 10.).to_le_bytes());
        assert_eq!(row[4..8], 5f32.to_le_bytes());
        assert_eq!(row[8..12], 11f32.to_le_bytes());
        assert_eq!(row[12..16], 13f32.to_le_bytes());
        assert_eq!(
            row[16..],
            [
                i as u8,
                255 - i as u8,
                (i * 7) as u8,
                if i % 2 == 0 { 255 } else { 0 }
            ]
        );
    }
}

fn outline(align: &str) -> Value {
    json!({"color":"#cCeE77","width":9,"opacity":80,"align":align})
}

#[test]
fn border_hit_area_follows_alignment_transform_and_mask() {
    let mut doc = sheet();
    doc["layers"].as_array_mut().unwrap().truncate(1);
    let mut l = doc["layers"][0].clone();
    l["x"] = json!(40);
    l["y"] = json!(60);
    l["h"] = json!(40);
    let mut e = Editor::default();
    assert!(send(&mut e, json!({"open":doc})));
    for (align, outset) in [("inside", 0.), ("center", 4.5), ("outside", 9.)] {
        l["style"] = json!({"border":outline(align)});
        assert!(send(&mut e, json!({"set":[0,l]})), "{align}");
        assert_eq!(e.hit(40. - outset, 80.), Some(0));
        assert_eq!(e.hit(40. - outset - 0.1, 80.), None);
        assert_eq!(e.hit(40. - outset, 60. - outset), Some(0));
        assert_eq!(e.hit(80., 80.), Some(0));
    }
    l["style"]["radius"] = json!(20);
    assert!(send(&mut e, json!({"set":[0,l]})));
    assert_eq!(e.hit(31., 51.), None);
    assert_eq!(e.hit(31., 80.), Some(0));
    l["style"]["rotation"] = json!(90);
    assert!(send(&mut e, json!({"set":[0,l]})));
    assert_eq!(e.hit(90., 22.), Some(0));
    assert_eq!(e.hit(90., 20.), None);
    l["style"]["mask"] = json!("ellipse");
    assert!(send(&mut e, json!({"set":[0,l]})));
    assert_eq!(e.hit(90., 22.), None);
    l["kind"] = json!("ellipse");
    l["style"] = json!({"border":outline("outside")});
    assert!(send(&mut e, json!({"set":[0,l]})));
    assert_eq!(e.hit(90., 51.), Some(0));
    assert_eq!(e.hit(40., 60.), None);
    l["kind"] = json!("image");
    l["image"] = json!({"id":1,"zoom":100,"fx":50,"fy":50});
    assert!(send(&mut e, json!({"set":[0,l]})));
    assert_eq!(e.hit(32., 80.), Some(0));
    l["hidden"] = json!(true);
    assert!(send(&mut e, json!({"set":[0,l]})));
    assert_eq!(e.hit(32., 80.), None);
}

#[test]
fn linked_borders_preserve_fill_and_undo_as_a_unit() {
    let mut doc = sheet();
    doc["layers"][1]["kind"] = json!("rect");
    for layer in doc["layers"].as_array_mut().unwrap() {
        layer["style"] = json!({});
        layer["link"] = json!(["style", "Card"]);
    }
    let mut e = Editor::default();
    assert!(send(&mut e, json!({"open":doc})));
    let previous = e.document().clone();
    let mut l = doc["layers"][0].clone();
    l["style"] = json!({"radius":12,"gradient":"#111111","border":outline("center"),
     "glass":{"blur":0,"refraction":40,"tint":10,"highlight":85}});
    assert!(send(&mut e, json!({"set":[0,l]})));
    let result = serde_json::to_value(e.document()).unwrap();
    for layer in result["layers"].as_array().unwrap() {
        assert_eq!(layer["color"], "#312810");
        assert_eq!(layer["style"]["border"], outline("center"));
        assert_eq!(layer["style"]["glass"]["blur"], 0);
    }
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &previous);
    assert!(send(&mut e, json!("redo")));
    assert_eq!(serde_json::to_value(e.document()).unwrap(), result);
    assert!(send(&mut e, json!({"open":result})));
    l["style"]["border"] = Value::Null;
    assert!(send(&mut e, json!({"set":[0,l]})));
    let updated = serde_json::to_value(e.document()).unwrap();
    assert!(updated["layers"][1]["style"].get("border").is_none());
}

#[test]
fn invalid_borders_leave_content_and_history_untouched() {
    let mut e = Editor::default();
    let d = sheet();
    assert!(send(&mut e, json!({"open":d})));
    let before = e.document().clone();
    let mut l = d["layers"][0].clone();
    for (key, v) in [
        ("opacity", json!(0)),
        ("opacity", json!(101)),
        ("align", json!("top")),
        ("width", json!(0)),
        ("width", json!(129)),
        ("width", json!(1.2)),
        ("color", json!("#ffff")),
        ("other", json!(1)),
        ("opacity", Value::Null),
    ] {
        let mut b = outline("inside");
        b[key] = v;
        l["style"] = json!({"border":b});
        assert!(!send(&mut e, json!({"set":[0,l]})), "{key}");
    }
    for b in [
        json!({}),
        json!(["#000000", 1, 100, "inside"]),
        json!("red"),
    ] {
        l["style"] = json!({"border":b});
        assert!(!send(&mut e, json!({"set":[0,l]})));
    }
    l["style"] = json!({"border":outline("outside")});
    l["stroke"] = json!(1);
    assert!(!send(&mut e, json!({"set":[0,l]})));
    l["stroke"] = json!(0);
    l["kind"] = json!("text");
    l["text"] = json!("ABC");
    assert!(!send(&mut e, json!({"set":[0,l]})));
    assert!(!send(&mut e, json!("undo")));
    assert_eq!(e.document(), &before);
}

#[test]
fn edit_one_member_without_changing_group_structure() {
    let mut e = Editor::default();
    let mut doc = sheet();
    let group = json!(19);
    doc["layers"][0]["group"] = group.clone();
    doc["layers"][1]["group"] = group;
    let third = json!({"kind":"ellipse","x":50,"y":60,"w":80,"h":70,"color":"#BBDDEE"});
    doc["layers"].as_array_mut().unwrap().insert(1, third);
    assert!(send(&mut e, json!({"open":doc})));
    let before = serde_json::to_value(e.document()).unwrap();
    let mut after = before.clone();
    after["layers"][0]["x"] = json!(32);
    after["layers"][0]["style"] =
        json!({"radius":8,"border":{"color":"#112233","width":3,"opacity":35,"align":"inside"}});
    assert!(send(&mut e, json!({"set":[0,after["layers"][0]]})));
    let state = serde_json::to_value(e.document()).unwrap();
    assert_eq!(state["layers"][0]["style"]["radius"], 8);
    assert_eq!(state["layers"][0]["x"], 32);
    assert_eq!(state["layers"][0]["group"], 19);
    assert_eq!(state["layers"][1], before["layers"][1]);
    assert_eq!(state["layers"][2], before["layers"][2]);
    for (key, value) in [
        ("group", Value::Null),
        ("group", json!(3)),
        ("kind", json!("ellipse")),
        ("hidden", json!(true)),
        ("w", json!(0)),
    ] {
        let mut bad = state["layers"][0].clone();
        bad[key] = value;
        assert!(!send(&mut e, json!({"set":[0,bad]})));
    }
    let mut stray = state["layers"][1].clone();
    stray["group"] = json!(19);
    assert!(!send(&mut e, json!({"set":[1,stray]})));
    assert_eq!(state, serde_json::to_value(e.document()).unwrap());
    assert!(send(&mut e, json!("undo")));
    assert_eq!(before, serde_json::to_value(e.document()).unwrap());
    assert!(send(&mut e, json!("redo")));
    assert_eq!(state, serde_json::to_value(e.document()).unwrap());
}

#[test]
fn transparent_ramps_are_optional_strict_and_preserved() {
    let mut e = Editor::default();
    let mut frame = sheet();
    for l in frame["layers"].as_array_mut().unwrap() {
        l["link"] = json!(["style", "rain"]);
        l["style"] = json!({"gradient":rainbow()});
    }
    assert!(send(&mut e, json!({"open":frame})));
    let plain = e.document().clone();
    let layers = |e: &Editor| serde_json::to_value(e.document()).unwrap()["layers"].clone();
    assert_eq!(layers(&e)[0]["style"]["gradient"], rainbow());
    let mut shape = frame["layers"][0].clone();
    for mut ramp in [
        rainbow(),
        json!({"kind":"radial","x":20,"y":80,"size":100,"end":"#ff3399"}),
        json!({"kind":"angular","x":50,"y":90,"angle":250,"end":"#ff3399"}),
    ] {
        ramp["startOpacity"] = json!(0);
        ramp["endOpacity"] = json!(100);
        ramp["stops"] = json!([{"at":15,"color":"#112233","opacity":37},{"at":45,"color":"#889966","opacity":0},{"at":75,"color":"#334455","opacity":100}]);
        shape["style"]["gradient"] = ramp.clone();
        assert!(send(&mut e, json!({"set":[0,shape]})));
        for i in 0..=1 {
            assert_eq!(layers(&e)[i]["style"]["gradient"], ramp);
        }
        assert!(send(&mut e, json!("undo")));
        assert_eq!(e.document(), &plain);
        assert!(send(&mut e, json!("redo")));
        assert_eq!(layers(&e)[1]["style"]["gradient"], ramp);
        let state = e.document().clone();
        for bad in [
            json!(null),
            json!(1.5),
            json!(101),
            json!(-1),
            json!("90"),
            json!([100]),
            json!(true),
        ] {
            for field in ["startOpacity", "endOpacity", "opacity"] {
                let mut invalid = shape.clone();
                let g = &mut invalid["style"]["gradient"];
                if field == "opacity" {
                    g["stops"][0][field] = bad.clone()
                } else {
                    g[field] = bad.clone()
                }
                assert!(!send(&mut e, json!({"set":[0,invalid]})));
                assert_eq!(e.document(), &state);
            }
        }
        let raw = json!({"set":[0,shape]}).to_string();
        for key in ["startOpacity", "endOpacity", "opacity"] {
            let needle = format!("\"{key}\":");
            let duplicate = raw.replacen(&needle, &format!("{needle}15,{needle}"), 1);
            assert_ne!(raw, duplicate);
            assert!(e.apply(&duplicate).is_err());
        }
        assert!(send(&mut e, json!("undo")));
    }
}

#[test]
fn inner_shadow_accepts_only_complete_objects_and_filled_shapes() {
    let mut e = Editor::default();
    let effect = json!({"color":"#123aBC","opacity":100,"x":-128,"y":128,"blur":64,"spread":64});
    let mut frame = sheet();
    for l in frame["layers"].as_array_mut().unwrap() {
        l["style"] = json!({"innerShadow":effect,"shadow":8});
    }
    assert!(send(&mut e, json!({"open":frame})));
    assert_eq!(e.hit(9., 22.), None);
    assert_eq!(e.hit(12., 22.), Some(0));
    let prior = e.document().clone();
    let mut layer = frame["layers"][0].clone();
    let set = |v: &Value| json!({"set":[0,v]});
    for (k, v) in [
        ("opacity", json!(0)),
        ("opacity", json!(101)),
        ("color", json!("#123")),
        ("x", json!(-129)),
        ("y", json!(129)),
        ("spread", json!(65)),
        ("blur", json!(-1)),
        ("blur", json!(65)),
        ("spread", json!(1.2)),
        ("zz", json!(0)),
    ] {
        let mut bad = layer.clone();
        bad["style"]["innerShadow"][k] = v;
        assert!(!send(&mut e, set(&bad)), "accepted {bad}");
    }
    for k in effect.as_object().unwrap().keys() {
        let mut bad = layer.clone();
        bad["style"]["innerShadow"]
            .as_object_mut()
            .unwrap()
            .remove(k);
        assert!(!send(&mut e, set(&bad)), "missing {k}");
    }
    let cmd = set(&layer).to_string();
    let duplicate = cmd.replacen("\"spread\":64", "\"spread\":0,\"spread\":64", 1);
    assert_ne!(duplicate, cmd);
    assert!(e.apply(&duplicate).is_err());
    for (key, value) in [("stroke", json!(1)), ("kind", json!("text"))] {
        let mut bad = layer.clone();
        bad[key] = value;
        assert!(!send(&mut e, set(&bad)));
    }
    layer["style"]["innerShadow"] = json!(["#123aBC", 100, -128, 128, 64, 64]);
    assert!(!send(&mut e, set(&layer)));
    assert_eq!(e.document(), &prior);
    layer["style"]["innerShadow"] = Value::Null;
    assert!(send(&mut e, set(&layer)));
    assert_eq!(
        serde_json::to_value(e.document()).unwrap()["layers"][0]["style"],
        json!({"shadow":8})
    );
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &prior);
}

#[test]
fn inner_shadow_links_to_other_shapes_and_images_keep_their_crop() {
    let mut e = Editor::default();
    let mut frame = sheet();
    for l in frame["layers"].as_array_mut().unwrap() {
        l["style"] = json!({});
        l["link"] = json!(["style", "Lens"]);
    }
    let effect = json!({"color":"#110023","opacity":1,"x":128,"y":-128,"blur":0,"spread":0});
    assert!(send(&mut e, json!({"open":frame})));
    let mut layer = frame["layers"][0].clone();
    layer["style"] =
        json!({"glass":{"blur":0,"tint":5,"refraction":2,"highlight":90},"innerShadow":effect});
    assert!(send(&mut e, json!({"set":[0,layer]})));
    let saved = serde_json::to_value(e.document()).unwrap();
    assert_eq!(saved["layers"][1]["style"], layer["style"]);
    assert!(send(&mut e, json!({"open":saved})));
    let mut frame = sheet();
    let image = json!({"id":1,"zoom":170,"fx":30,"fy":70});
    frame["layers"][0]["image"] = image.clone();
    frame["layers"][0]["kind"] = json!("image");
    frame["layers"][0]["style"] = json!({"innerShadow":effect,"radius":10});
    assert!(send(&mut e, json!({"open":frame})));
    let saved = serde_json::to_value(e.document()).unwrap();
    assert_eq!(saved["layers"][0]["image"], image);
    assert_eq!(saved["layers"][0]["style"]["innerShadow"], effect);
}

#[test]
fn glass_optics_are_optional_bounded_integers() {
    let mut e = Editor::default();
    let mut l = sheet()["layers"][0].clone();
    assert!(send(&mut e, json!({"open":sheet()})));
    let base = json!({"blur":0,"refraction":100,"highlight":100,"tint":5});
    for angle in [0, 225, 359] {
        let mut glass = base.clone();
        glass["lightAngle"] = json!(angle);
        glass["magnification"] = json!(if angle == 359 { 300 } else { 100 });
        glass["saturation"] = json!(if angle == 0 { 0 } else { 200 });
        glass["dispersion"] = json!(if angle == 0 { 0 } else { 100 });
        l["style"] = json!({"glass":glass});
        assert!(send(&mut e, json!({"set":[0,l]})));
        let saved = serde_json::to_value(e.document()).unwrap();
        assert_eq!(saved["layers"][0]["style"]["glass"], glass);
        assert!(send(&mut e, json!({"open":saved})));
    }
    let before = e.document().clone();
    for (field, value) in [
        ("lightAngle", json!(360)),
        ("lightAngle", json!(-1)),
        ("lightAngle", json!(3.3)),
        ("dispersion", json!(101)),
        ("dispersion", json!(-1)),
        ("dispersion", Value::Null),
        ("magnification", json!(99)),
        ("magnification", json!(301)),
        ("magnification", json!(111.2)),
        ("magnification", Value::Null),
        ("saturation", json!(201)),
        ("saturation", json!(-1)),
        ("saturation", json!(0.5)),
        ("saturation", Value::Null),
        ("lightAngle", json!("90")),
    ] {
        l["style"]["glass"] = base.clone();
        l["style"]["glass"][field] = value;
        assert!(!send(&mut e, json!({"set":[0,l]})));
        assert_eq!(e.document(), &before);
    }
    l["style"]["glass"] = json!([0, 100, 100, 5, 225, 60]);
    assert!(!send(&mut e, json!({"set":[0,l]})));
    l["style"]["glass"] = base;
    let duplicate = json!({"set":[0,l]})
        .to_string()
        .replace("\"tint\":5", r#""tint":5,"lightAngle":30,"lightAngle":55"#);
    assert!(e.apply(&duplicate).is_err());
    let duplicate_zoom = duplicate
        .replace("lightAngle", "magnification")
        .replace(":30,", ":130,")
        .replace(":55", ":155");
    assert!(e.apply(&duplicate_zoom).is_err());
    assert!(
        e.apply(&duplicate.replace("lightAngle", "saturation"))
            .is_err()
    );
    assert_eq!(e.document(), &before);
}

fn appearance(to: Value) -> Value {
    json!({"appearance":{"to":to,"color":"#236CF0","stroke":0,"style":{
        "opacity":47,"gradient":"#fffEfF","shadow":8,"border":outline("inside"),"blend":"screen",
        "glass":{"blur":2,"refraction":90,"highlight":67,"tint":11,"lightAngle":12,"dispersion":77},
        "innerShadow":{"color":"#012345","blur":7,"x":2,"y":5,"spread":2,"opacity":32}
    }}})
}

#[test]
fn appearance_copies_one_snapshot_atomically_and_keeps_transforms() {
    let mut e = Editor::default();
    let mut d = sheet();
    let l = &mut d["layers"][0];
    l["name"] = json!("independent");
    l["jump"] = json!("next");
    l["style"] = json!({"rotation":85,"flipX":true,"mask":"ellipse","radius":37,"blur":6});
    assert!(send(&mut e, json!({"open":d})));
    let old = e.document().clone();
    let cmd = appearance(json!([1, 0]));
    assert!(send(&mut e, cmd.clone()));
    let painted = e.document().clone();
    let doc = serde_json::to_value(&painted).unwrap();
    assert_eq!(doc["layers"][0]["name"], "independent");
    assert_eq!(doc["layers"][0]["jump"], "next");
    for i in 0..2 {
        let l = &doc["layers"][i];
        assert_eq!(l["color"], "#236CF0");
        assert_eq!(l["kind"], d["layers"][i]["kind"]);
        assert_eq!(l["x"], d["layers"][i]["x"]);
        let mut style = cmd["appearance"]["style"].clone();
        if i == 0 {
            style["rotation"] = json!(85);
            style["flipX"] = json!(true);
            style["mask"] = json!("ellipse");
        }
        assert_eq!(l["style"], style);
    }
    assert!(!send(&mut e, cmd));
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &old);
    for ids in [
        json!([]),
        json!([1, 1]),
        json!([0, 2]),
        json!([-1]),
        json!([0, 0, 1]),
    ] {
        assert!(!send(&mut e, appearance(ids)));
        assert_eq!(&old, e.document());
    }
    assert!(send(&mut e, json!("redo")));
    assert_eq!(e.document(), &painted);
}

#[test]
fn appearance_rejects_incompatible_targets_and_invalid_inputs_as_a_whole() {
    let mut d = sheet();
    let mut e = Editor::default();
    for bad in [
        json!({"hidden":true}),
        json!({"link":["color","Accent"]}),
        json!({"kind":"text","text":"note"}),
        json!({"kind":"image","image":{"id":1,"zoom":100,"fx":50,"fy":50}}),
    ] {
        let mut l = sheet()["layers"][1].clone();
        l.as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        d["layers"][1] = l;
        assert!(send(&mut e, json!({"open":d})), "{d}");
        let old = e.document().clone();
        assert!(!send(&mut e, appearance(json!([0, 1]))));
        assert!(!send(&mut e, json!("undo")));
        assert_eq!(e.document(), &old);
    }
    assert!(send(&mut e, json!({"open":sheet()})));
    for (key, bad) in [
        ("stroke", json!(129)),
        ("color", json!("no")),
        ("style", json!({"radius":7})),
        ("style", json!({"blur":65})),
        ("extra", json!(1)),
    ] {
        let mut cmd = appearance(json!([0, 1]));
        cmd["appearance"][key] = bad;
        assert!(!send(&mut e, cmd));
    }
    assert!(!send(&mut e, json!("undo")));
    assert!(send(&mut e, json!({"group":[0,1]})));
    assert!(send(&mut e, appearance(json!([1]))));
    let v = serde_json::to_value(e.document()).unwrap();
    assert_eq!(v["layers"][0]["color"], "#312810");
    assert_eq!(v["layers"][1]["color"], "#236CF0");
}

#[test]
fn wrap_tracks_paper_and_undo() {
    let mut e = Editor::default();
    assert!(send(&mut e, json!({"open":sheet()})));
    assert!(send(&mut e, json!({"paper":[220,300,"#FFFFFF"]})));
    let layout = json!({"axis":"row","wrap":true,"gap":10,"padding":10});
    assert!(send(&mut e, json!({"layout":layout})));
    let coords = |e: &Editor| serde_json::to_value(e.document()).unwrap()["layers"][1].clone();
    assert_eq!(coords(&e)["y"], 120);
    let wrapped = e.document().clone();
    assert!(send(&mut e, json!({"paper":[230,300,"#FFFFFF"]})));
    assert_eq!(coords(&e)["x"], 120);
    assert_eq!(coords(&e)["y"], 10);
    assert!(send(&mut e, json!("undo")));
    assert_eq!(*e.document(), wrapped);
    assert!(!send(
        &mut e,
        json!({"layout":{"axis":"column","wrap":true,"gap":5,"padding":1,"hug":true}})
    ));
    assert_eq!(*e.document(), wrapped);
}

#[test]
fn hex_mask_and_opacity_batches() {
    let mut d = sheet();
    d["layers"].as_array_mut().unwrap().truncate(1);
    d["layers"][0]["style"] = json!({"mask":"hexagon"});
    let mut p = inkplane::Project::default();
    p.apply(&json!({"open":d}).to_string()).unwrap();
    assert_eq!(p.current().hit(12., 24.), None);
    assert_eq!(p.current().hit(60., 24.), Some(0));
    assert_eq!(p.current().hit(12., 70.), Some(0));
    let mut bytes = vec![];
    assert!(!p.batch(0, &mut bytes));
    for (kind, opacity, code) in [
        ("rect", 0, 100),
        ("rect", 75, 25),
        ("ellipse", 36, 191),
        ("ellipse", 100, 255),
    ] {
        d["layers"][0]["kind"] = json!(kind);
        d["layers"][0]["style"] = json!({"opacity":opacity});
        p.apply(&json!({"open":d}).to_string()).unwrap();
        assert!(p.batch(0, &mut bytes));
        assert_eq!(bytes[19], code);
    }
}

#[test]
fn wrap_columns_keep_groups_and_distribute_each_line() {
    let mut e = Editor::default();
    let mut d = sheet();
    let tile = d["layers"][0].clone();
    d["layers"] = json!([tile, tile, tile, tile, tile]);
    assert!(send(&mut e, json!({"open":d})));
    assert!(send(&mut e, json!({"group":[0,1]})));
    assert!(send(&mut e, json!({"paper":[440,250,"#ffffff"]})));
    assert!(send(
        &mut e,
        json!({"layout":{"axis":"column","inner":"row","gap":10,"padding":10,"align":"end","wrap":true,"spread":true}})
    ));
    let d = serde_json::to_value(e.document()).unwrap();
    let coords: Vec<_> = d["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| json!([l["x"], l["y"]]))
        .collect();
    assert_eq!(
        json!(coords),
        json!([[10, 10], [120, 10], [120, 140], [230, 10], [230, 140]])
    );
    assert!(send(&mut e, json!({"open":d})));
    assert_eq!(serde_json::to_value(e.document()).unwrap(), d);
}

#[test]
fn exclusive_union_omits_overlap_and_survives_reopen() {
    let mut editor = Editor::default();
    let mut d = sheet();
    let contour = |x, end| {
        json!([
            [x, 0, 0, 0],
            [end, 0, 0, 0],
            [end, 10000, 0, 0],
            [x, 10000, 0, 0]
        ])
    };
    let mut layer = d["layers"][0].clone();
    layer["kind"] = json!("path");
    layer["points"] = contour(0, 7000);
    layer["boolean"] = json!(["xor", contour(3000, 10000)]);
    d["layers"] = json!([layer]);
    assert!(send(&mut editor, json!({"open":d})));
    for x in [25., 95.] {
        assert_eq!(editor.hit(x, 70.), Some(0));
    }
    assert_eq!(editor.hit(60., 70.), None);
    layer["boolean"][0] = json!("union");
    assert!(send(&mut editor, json!({"set":[0,layer]})));
    assert_eq!(editor.hit(60., 70.), Some(0));
    assert!(send(&mut editor, json!("undo")));
    let saved = serde_json::to_value(editor.document()).unwrap();
    assert!(send(&mut editor, json!({"open":saved})));
    assert_eq!(editor.hit(60., 70.), None);
}

#[test]
fn frame_constraints_are_reversible_and_reject_collapsed_layers() {
    let mut d = sheet();
    d["layers"][0]["style"] = json!({"pinX":"end","pinY":"center"});
    d["layers"][1]["style"] = json!({"pinX":"stretch","pinY":"end"});
    let mut e = Editor::default();
    assert!(send(&mut e, json!({"open":d})));
    let before = e.document().clone();
    let resize = json!({"paper":[741,559,"#ffffff"]});
    assert!(send(&mut e, resize));
    let current = e.document().clone();
    let a = serde_json::to_value(&current).unwrap()["layers"].clone();
    assert_eq!(a[0]["x"], 111);
    assert_eq!(a[0]["y"], 59);
    assert_eq!(a[1]["w"], 201);
    assert_eq!(a[1]["y"], 99);
    assert!(!send(&mut e, json!({"paper":[540,1,"#aaaabb"]})));
    assert_eq!(e.document(), &current);
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &before);
    assert!(send(&mut e, json!("redo")));
    assert_eq!(e.document(), &current);
    assert!(send(&mut e, json!({"paper":[640,480,"#FFFFFF"]})));
    assert_eq!(e.document(), &before);
    d["layers"][0]["style"]["pinX"] = json!("bad");
    assert!(!send(&mut e, json!({"open":d})));
}

#[test]
fn stretch_cannot_create_unreadable_text() {
    let mut d = sheet();
    let l = &mut d["layers"][0];
    l["kind"] = json!("text");
    l["text"] = json!("Title");
    l["style"] = json!({"pinY":"stretch"});
    let mut e = Editor::default();
    assert!(send(&mut e, json!({"open":d})));
    let before = e.document().clone();
    assert!(!send(&mut e, json!({"paper":[640,1500,"#ffffff"]})));
    assert_eq!(e.document(), &before);
}

#[test]
fn effect_batches_validate_all_targets_before_one_undo() {
    let mut e = Editor::default();
    assert!(send(&mut e, json!({"open":sheet()})));
    let original = json!(e.document());
    let first = json!([0,"#cc3300",0,{"shadow":15}]);
    for bad in [
        json!([1,"#335577",0,{"radius":4}]),
        first.clone(),
        json!([2, "#335577", 0, null]),
    ] {
        assert!(!send(&mut e, json!({"effects":[first,bad]})));
        assert_eq!(json!(e.document()), original);
        assert!(!send(&mut e, json!("undo")));
    }
    assert!(send(
        &mut e,
        json!({"effects":[first,[1,"#335577",0,{"rotation":10}]]})
    ));
    assert_eq!(json!(e.document())["layers"][0]["style"]["shadow"], 15);
    assert_eq!(json!(e.document())["layers"][1]["style"]["rotation"], 10);
    assert!(send(&mut e, json!("undo")));
    assert_eq!(json!(e.document()), original);
}
