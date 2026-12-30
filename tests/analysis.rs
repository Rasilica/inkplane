#[path = "analysis/appearance.rs"]
mod appearance;

use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};
fn run(mode: &str, input: String) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_inkplane-agent"))
        .arg(mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    String::from_utf8(result.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}
fn draft() -> Value {
    let brief = json!({"width":360,"height":480,"system":{"font":"serif","heading":38,"body":18},"items":[{"id":"h","role":"heading","text":"북클럽"},{"id":"b","role":"body","text":"설명"},{"id":"go","role":"button","text":"신청"},{"id":"again","role":"button","text":"신청"}]});
    run("design", brief.to_string())[0]["project"].clone()
}
fn session(commands: &[(usize, Value)]) -> Vec<Value> {
    let input=commands.iter().enumerate().map(|(id,(revision,command))|format!("{}\n",json!({"jsonrpc":"2.0","method":"tools/call","id":id,"params":{"name":"inkplane_edit","arguments":{"revision":revision,"command":command}}}))).collect();
    run("mcp", input)
        .iter()
        .map(|r| {
            let result = &r["result"];
            let body = result["content"][0]["text"].as_str().unwrap();
            if result["isError"] == true {
                json!({"error":body})
            } else {
                serde_json::from_str(body).unwrap()
            }
        })
        .collect()
}
#[test]
fn roles_and_reusable_profile() {
    let mut book = draft();
    let layers = book["frames"][0]["layers"].as_array_mut().unwrap();
    let mut hidden = layers[0].clone();
    hidden["hidden"] = json!(true);
    hidden["color"] = json!("#ff0000");
    hidden["h"] = json!(80);
    layers.insert(0, hidden);
    layers.swap(1, 2);
    let r = session(&[
        (0, json!({"load":book})),
        (1, json!({"outline":{"role":"button","limit":1}})),
        (1, json!({"outline":{"role":"button","start":6}})),
        (1, json!("analyze")),
        (1, json!("snapshot")),
        (1, json!({"outline":{"role":"bad"}})),
    ]);
    assert_eq!(r[1]["layers"][0]["index"], 4, "{r:?}");
    assert_eq!(r[1]["layers"][0]["members"], 2);
    assert_eq!(r[1]["layers"][0]["bounds"], json!([24, 112, 312, 48]));
    assert_eq!(r[1]["next"], 6);
    assert_eq!(r[2]["layers"][0]["index"], 6);
    let info = &r[3];
    assert_eq!(info["roles"]["heading"], 1);
    assert_eq!(info["roles"]["button"], 2);
    assert_eq!(info["groups"], 2);
    assert_eq!(info["system"]["font"], "serif");
    assert_eq!(info["system"]["heading"], 38);
    assert_eq!(info["system"]["body"], 18);
    assert_eq!(info["variants"][0]["gap"], 16);
    assert_eq!(info["variants"][0]["ink"], "#151515");
    assert!(!info.to_string().contains("신청"));
    assert!(!info.to_string().contains("#ff0000"));
    assert_eq!(r[4]["project"], book);
    assert!(r[5]["error"].is_string());
    let b = json!({"width":360,"height":320,"items":[{"id":"h","role":"heading","text":"새 제목"}],"system":info["system"],"variants":info["variants"]});
    let made = run("design", b.to_string());
    assert_eq!(made[0]["project"]["frames"][0]["layers"][0]["h"], 38);
    let mut b = b;
    b.as_object_mut().unwrap().remove("variants");
    b["reference"] = book;
    assert_eq!(run("design", b.to_string())[0]["tokens"], info["variants"]);
}
#[test]
fn guarded_patch_is_atomic() {
    let book = draft();
    let changes = json!([{"index":5,"field":"text","from":"신청","to":"예약"},{"index":4,"field":"color","from":"#164ec8","to":"#334455"}]);
    let mut bad = changes.clone();
    bad[1]["to"] = json!("red");
    let mut stale = changes.clone();
    stale[1]["from"] = json!("#aaaaaa");
    let r = session(&[
        (0, json!({"load":book})),
        (1, json!({"patch":{"changes":changes,"preview":true}})),
        (1, json!({"patch":{"changes":bad}})),
        (1, json!({"patch":{"changes":stale}})),
        (1, json!({"patch":{"changes":[changes[0],changes[0]]}})),
        (1, json!("snapshot")),
        (1, json!({"patch":{"changes":changes}})),
        (1, json!({"patch":{"changes":changes}})),
        (2, json!("snapshot")),
        (2, json!("undo")),
        (3, json!("snapshot")),
        (3, json!("redo")),
        (4, json!("snapshot")),
    ]);
    assert_eq!(r[1]["revision"], 1);
    assert_eq!(r[1]["changes"], changes);
    for i in [2, 3, 4, 7] {
        assert!(r[i]["error"].is_string())
    }
    assert_eq!(r[5]["project"], book);
    let mut expected = book.clone();
    expected["frames"][0]["layers"][5]["text"] = json!("예약");
    expected["frames"][0]["layers"][4]["color"] = json!("#334455");
    assert_eq!(r[8]["project"], expected);
    assert_eq!(r[10]["project"], book);
    assert_eq!(r[12]["project"], expected);
}
#[test]
fn audit_and_correct_only_solid_text() {
    let mut book = draft();
    let l = &mut book["frames"][0]["layers"];
    l[0]["color"] = json!("#eeeeee");
    l[1]["h"] = json!(10);
    l[1]["x"] = json!(-10);
    l[3]["color"] = l[2]["color"].clone();
    l[4]["style"] = json!({"opacity":50});
    let r = session(&[
        (0, json!({"load":book})),
        (1, json!("audit")),
        (1, json!("audit")),
    ]);
    assert_eq!(r[1], r[2]);
    assert_eq!(r[1]["counts"]["contrast"], 2, "{:?}", r[1]);
    assert_eq!(r[1]["counts"]["small"], 1);
    assert_eq!(r[1]["counts"]["bounds"], 1);
    assert_eq!(r[1]["unknownContrast"], 1);
    let changes = &r[1]["changes"];
    assert_eq!(changes.as_array().unwrap().len(), 2);
    let after = session(&[
        (0, json!({"load":book})),
        (1, json!({"patch":{"changes":changes}})),
        (2, json!("audit")),
        (2, json!("undo")),
        (3, json!("audit")),
    ]);
    assert_eq!(after[2]["counts"]["contrast"], 0);
    assert_eq!(after[2]["changes"], json!([]));
    assert_eq!(after[4]["counts"], r[1]["counts"]);
}

#[test]
fn ungrouped_path_button_is_an_inference_not_a_new_group() {
    let book: Value = serde_json::from_str(include_str!("../docs/intro.inkplane.json")).unwrap();
    let r = session(&[
        (0, json!({"load":book})),
        (
            1,
            json!({"outline":{"text":"무료 다운로드","role":"button"}}),
        ),
        (1, json!("analyze")),
        (1, json!({"frame":2})),
        (
            2,
            json!({"outline":{"text":"무료 다운로드","role":"button"}}),
        ),
    ]);
    for i in [1, 4] {
        assert_eq!(r[i]["layers"][0]["members"], 1);
        assert!(
            r[i]["layers"][0]["evidence"]
                .as_str()
                .unwrap()
                .contains("inferred")
        );
    }
    assert_eq!(r[2]["variants"][0]["accent"], "#5744E8");
}
#[test]
fn rejects_linked_unsafe_and_oversized_changes() {
    let mut book = draft();
    book["frames"][0]["layers"][0]["link"] = json!(["color", "main"]);
    let invalid = [
        json!([{"index":0,"field":"text","from":"북클럽","to":"예약"}]),
        json!([{"index":1,"field":"text","from":"설명","to":" "}]),
        json!([{"index":1,"field":"text","from":"설명","to":"a".repeat(1025)}]),
        json!([{"index":1,"field":"text","from":"설명","to":"설명"}]),
        json!([{"index":1,"field":"text","from":"설명","to":"two\nlines"}]),
        json!([{"index":2,"field":"text","from":"","to":"bad"}]),
        json!([{"index":2,"field":"style","from":"","to":"bad"}]),
        json!([{"index":999,"field":"text","from":"x","to":"bad"}]),
        json!([[1, "text", "설명", "bad"]]),
        json!([]),
        json!(vec![
            json!({"index":1,"field":"text","from":"설명","to":"bad"});
            33
        ]),
    ];
    let mut inputs = vec![(0, json!({"load":book}))];
    inputs.extend(
        invalid
            .iter()
            .map(|changes| (1, json!({"patch":{"changes":changes}}))),
    );
    inputs.push((1, json!("snapshot")));
    let r = session(&inputs);
    for (i, row) in r[1..r.len() - 1].iter().enumerate() {
        assert!(row["error"].is_string(), "{i} {row}")
    }
    assert_eq!(r.last().unwrap()["project"], book);
}
#[test]
fn automatic_contrast_batches_are_bounded_and_stop_when_clean() {
    let mut book = draft();
    let mut text = book["frames"][0]["layers"][0].clone();
    text["color"] = json!("#eeeeee");
    text["h"] = json!(14);
    let layers: Vec<_> = (0..35)
        .map(|i| {
            let mut l = text.clone();
            l["y"] = json!(14 * i);
            l
        })
        .collect();
    book["frames"][0]["layers"] = json!(layers);
    let r = session(&[
        (0, json!({"load":book})),
        (1, json!("repairContrast")),
        (1, json!("repairContrast")),
        (2, json!("repairContrast")),
        (3, json!("repairContrast")),
        (3, json!("undo")),
        (4, json!("undo")),
        (5, json!("snapshot")),
    ]);
    assert_eq!(r[1]["fixed"], 32);
    assert_eq!(r[1]["before"]["contrast"], 35);
    assert_eq!(r[1]["after"]["counts"]["contrast"], 3);
    assert!(r[2]["error"].is_string());
    assert_eq!(r[3]["fixed"], 3);
    assert_eq!(r[4]["fixed"], 0);
    assert_eq!(r[4]["revision"], 3);
    assert_eq!(r[7]["project"], book);
}
#[test]
fn shape_only_reference_can_supply_accent() {
    let mut book = draft();
    let mut swatch = book["frames"][0]["layers"][2].clone();
    swatch.as_object_mut().unwrap().remove("group");
    swatch["color"] = json!("#992233");
    book["frames"][0]["layers"] = json!([swatch]);
    let r = session(&[(0, json!({"load":book})), (1, json!("analyze"))]);
    assert_eq!(r[1]["variants"][0]["accent"], "#992233");
}
#[test]
fn geometry_patch_targets_one_group_member_and_keeps_undo_atomic() {
    let mut book = draft();
    book["frames"][0]["layers"][3]["name"] = json!("Button / Label");
    let layer = &book["frames"][0]["layers"][3];
    assert!(layer["group"].is_number());
    let fields = ["name", "x", "y", "w", "h"];
    let values: serde_json::Map<_, _> = fields
        .iter()
        .map(|k| (k.to_string(), layer[k].clone()))
        .collect();
    let changes: Vec<_> = [
        ("x", json!(-32768)),
        ("y", json!(32768)),
        ("w", json!(1)),
        ("h", json!(1024)),
        ("text", json!("예약")),
    ]
    .into_iter()
    .map(|(key, to)| json!({"index":3,"field":key,"from":layer[key],"to":to}))
    .collect();
    let mut inputs = vec![
        (0, json!({"load":book})),
        (
            1,
            json!({"outline":{"name":"Button / Label","fields":fields}}),
        ),
        (1, json!({"patch":{"preview":true,"changes":changes}})),
        (1, json!("snapshot")),
    ];
    for (field, to) in [
        ("x", json!(-32769)),
        ("y", json!(32769)),
        ("w", json!(0)),
        ("h", json!(1025)),
        ("x", json!(1.25)),
        ("w", json!("9")),
        ("y", Value::Null),
        ("h", json!(false)),
    ] {
        inputs.push((1,json!({"patch":{"changes":[changes[4],{"index":3,"field":field,"from":layer[field],"to":to}]}})));
    }
    let size = |h| json!({"patch":{"preview":true,"changes":[{"index":2,"field":"h","from":book["frames"][0]["layers"][2]["h"],"to":h}]}});
    inputs.push((1, size(16385)));
    let at = inputs.len();
    inputs.extend([
        (1, json!("snapshot")),
        (1, json!({"patch":{"changes":changes}})),
        (2, json!({"patch":{"changes":changes}})),
        (2, json!("snapshot")),
        (2, json!("undo")),
        (3, json!("snapshot")),
        (3, json!("redo")),
        (4, json!("snapshot")),
    ]);
    inputs.push((4, size(16384)));
    let r = session(&inputs);
    assert_eq!(r.last().unwrap()["revision"], 4);
    assert_eq!(r[1]["layers"][0]["values"], json!(values), "{}", r[1]);
    assert_eq!(r[2]["revision"], 1);
    assert_eq!(r[3]["project"], book);
    assert!(r[4..at].iter().all(|v| v["error"].is_string()));
    assert_eq!(r[at]["project"], book);
    assert_eq!(r[at + 1]["revision"], 2);
    assert!(r[at + 2]["error"].is_string());
    assert_eq!(r[at + 5]["project"], book);
    for c in changes {
        book["frames"][0]["layers"][3][c["field"].as_str().unwrap()] = c["to"].clone();
    }
    for i in [at + 3, at + 7] {
        assert_eq!(r[i]["project"], book);
    }
}

#[test]
fn spacing_uses_layout_then_local_gaps() {
    let mut book = draft();
    let f = &mut book["frames"][0];
    f["layers"].as_array_mut().unwrap().truncate(2);
    f["layout"] = json!({"axis":"row","gap":11,"padding":9});
    f["layers"][0]["x"] = json!(9);
    f["layers"][0]["y"] = json!(9);
    f["layers"][1]["x"] = json!(332);
    f["layers"][1]["y"] = json!(9);
    let mut inputs = vec![(0, json!({"load":book})), (1, json!("analyze"))];
    for k in ["x", "y", "w", "h"] {
        let old = &book["frames"][0]["layers"][0][k];
        for preview in [true, false] {
            inputs.push((1,json!({"patch":{"preview":preview,"changes":[{"index":0,"field":k,"from":old,"to":22}]}})));
        }
    }
    let r = session(&inputs);
    assert!(r[2..].iter().all(|v| v["error"].is_string()));
    assert_eq!(r[1]["variants"][0]["gap"], 11);
    assert_eq!(r[1]["variants"][0]["padding"], 9);
    let intro: Value = serde_json::from_str(include_str!("../docs/intro.inkplane.json")).unwrap();
    let r = session(&[(0, json!({"load":intro})), (1, json!("analyze"))]);
    assert_eq!(r[1]["variants"][0]["padding"], 96);
    assert!(r[1]["variants"][0]["gap"].as_i64().unwrap() <= 48);
}

#[test]
fn complex_backdrops_need_visual_contrast_measurements() {
    for style in [
        json!({"radius":8}),
        json!({"glass":{"blur":0,"tint":0,"refraction":60,"highlight":90}}),
        json!({"blend":"multiply"}),
        json!({"gradient":{"kind":"linear","angle":35,"end":"#abc123","stops":[]}}),
    ] {
        let mut book = draft();
        let l = &mut book["frames"][0]["layers"];
        l[2]["style"] = style;
        l[3]["color"] = l[2]["color"].clone();
        let r = session(&[(0, json!({"load":book})), (1, json!("audit"))]);
        assert_eq!(r[1]["unknownContrast"], 1, "{:?}", r[1]);
        assert_eq!(r[1]["counts"]["contrast"], 0);
    }
}

fn frost() -> Value {
    json!({"blur":16,"refraction":30,"highlight":80,"tint":20})
}

#[test]
fn effects_projection_is_opt_in_and_keeps_original_indices() {
    let mut book = draft();
    let layers = &mut book["frames"][0]["layers"];
    layers[2]["style"] = json!({"glass":frost(),"radius":12});
    layers[4]["style"] = json!({"glass":frost()});
    layers[4]["hidden"] = json!(true);
    layers[5]["hidden"] = json!(true);
    let q = json!({"outline":{"fields":["glass","radius","opacity","blend"],"effect":"glass","limit":1}});
    let mut q2 = q.clone();
    q2["outline"]["start"] = json!(4);
    let r = session(&[
        (0, json!({"load":book})),
        (1, q),
        (1, q2),
        (1, json!({"outline":{"effect":"radius"}})),
        (
            1,
            json!({"outline":{"role":"button","text":"신청","fields":["opacity"]}}),
        ),
    ]);
    assert_eq!(r[1]["next"], 4, "{:?}", r[1]);
    assert_eq!(
        r[1]["layers"],
        json!([{"index":2,"kind":"rect","linked":false,"hidden":false,
        "values":{"glass":frost(),"radius":12,"opacity":100,"blend":null}}])
    );
    assert_eq!(r[2]["next"], Value::Null);
    assert_eq!(r[2]["layers"][0]["hidden"], true);
    assert_eq!(r[2]["layers"][0]["values"]["radius"], 0);
    assert_eq!(r[3]["layers"].as_array().unwrap().len(), 1);
    assert_eq!(r[3]["layers"][0]["style"]["radius"], 12);
    assert_eq!(r[4]["layers"][0]["index"], 3);
    assert!(!r[4].to_string().contains("신청"));
}

#[test]
fn effects_patch_checks_final_state_and_undoes_in_one_step() {
    let mut book = draft();
    book["frames"][0]["layers"][2]["style"] = json!({"blur":4,"flipX":true});
    let grad = json!({"kind":"linear","angle":45,"startOpacity":0,"endOpacity":35,"end":"#789abc","stops":[{"at":30,"color":"#2468ac","opacity":50}]});
    let changes = json!([
        {"index":2,"field":"glass","from":null,"to":frost()},
        {"index":2,"field":"blur","from":4,"to":0},
        {"index":2,"field":"radius","from":0,"to":22},
        {"index":2,"field":"rotation","from":0,"to":-10},
        {"index":2,"field":"shadow","from":0,"to":6},
        {"index":4,"field":"gradient","from":null,"to":grad},
        {"index":4,"field":"blend","from":null,"to":"multiply"},
        {"index":4,"field":"opacity","from":100,"to":60},
        {"index":4,"field":"stroke","from":0,"to":2}]);
    let clear = json!([{"index":2,"field":"stroke","from":0,"to":1},{"index":2,"field":"glass","from":frost(),"to":null},
        {"index":4,"field":"blend","from":"multiply","to":null},{"index":4,"field":"gradient","from":grad,"to":null}]);
    let q = json!({"outline":{"fields":["glass","blur","shadow","rotation","radius","gradient","blend","opacity","stroke"]}});
    let r = session(&[
        (0, json!({"load":book})),
        (1, json!("snapshot")),
        (1, json!({"patch":{"preview":true,"changes":changes}})),
        (1, json!("snapshot")),
        (1, json!({"patch":{"changes":changes}})),
        (2, q.clone()),
        (2, json!("snapshot")),
        (2, json!("undo")),
        (3, json!("snapshot")),
        (3, json!("redo")),
        (4, json!("snapshot")),
        (4, json!({"patch":{"changes":clear}})),
        (5, q),
    ]);
    assert_eq!(r[2]["revision"], 1, "{:?}", r[2]);
    assert_eq!(r[3], r[1]);
    assert_eq!(r[4]["revision"], 2);
    for c in changes.as_array().unwrap() {
        let i = c["index"].as_u64().unwrap() as usize;
        assert_eq!(
            r[5]["layers"][i]["values"][c["field"].as_str().unwrap()],
            c["to"]
        );
    }
    assert_eq!(
        r[6]["project"]["frames"][0]["layers"][2]["style"]["flipX"],
        true
    );
    assert_eq!(r[1]["project"], r[8]["project"]);
    assert_eq!(r[6]["project"], r[10]["project"]);
    assert_eq!(r[11]["revision"], 5);
    assert_eq!(r[12]["layers"][2]["values"]["stroke"], 1);
    for (i, field) in [(2, "glass"), (4, "blend"), (4, "gradient")] {
        assert_eq!(r[12]["layers"][i]["values"][field], Value::Null);
    }
}

#[test]
fn effects_reject_unsafe_or_ambiguous_input_without_mutating_a_draft() {
    let book = draft();
    let mut commands = vec![(0, json!({"load":book}))];
    for q in [
        json!({"fields":[]}),
        json!({"fields":["radius","radius"]}),
        json!({"fields":["asset"],"text":"absent"}),
        json!({"fields":null}),
        json!({"effect":"other"}),
        json!({"effect":null}),
        json!({"effect":""}),
    ] {
        commands.push((1, json!({"outline":q})));
    }
    for (i, field, from, to) in [
        (2, "glass", Value::Null, json!([16, 30, 80, 20])),
        (2, "glass", Value::Null, json!({"blur":2})),
        (
            2,
            "glass",
            Value::Null,
            json!({"blur":2,"refraction":5,"tint":101,"highlight":4}),
        ),
        (2, "blend", Value::Null, json!("normal")),
        (
            2,
            "gradient",
            Value::Null,
            json!({"kind":"linear","angle":45}),
        ),
        (
            2,
            "gradient",
            Value::Null,
            json!({"kind":"linear","angle":45,"end":"#aabbcc","endOpacity":101,"stops":[]}),
        ),
        (2, "opacity", json!(100), json!(null)),
        (2, "opacity", json!(100), json!(101)),
        (2, "radius", json!(0), json!(8193)),
        (2, "radius", json!(0), json!("7")),
        (2, "rotation", json!(0), json!(4.1)),
        (2, "stroke", json!(0), json!(-1)),
        (2, "blur", json!(0), json!(65)),
        (2, "shadow", json!(1), json!(24)),
        (2, "opacity", json!(100), json!(100)),
        (5, "radius", json!(0), json!(5)),
        (5, "glass", Value::Null, frost()),
    ] {
        commands.push((
            1,
            json!({"patch":{"changes":[{"index":4,"field":"opacity","from":100,"to":55},
            {"index":i,"field":field,"from":from,"to":to}]}}),
        ));
    }
    commands.push((1, json!("snapshot")));
    let r = session(&commands);
    for (i, result) in r.iter().enumerate().take(r.len() - 1).skip(1) {
        assert!(result["error"].is_string(), "{:?}", commands[i]);
    }
    assert_eq!(r.last().unwrap()["project"], book);
}

#[test]
fn named_outline_and_patch_keep_text_and_indices_independent() {
    let mut book = draft();
    for i in [0, 3, 5] {
        book["frames"][0]["layers"][i]["name"] = json!("Dial / 바늘");
    }
    let rename = json!({"index":3,"field":"name","from":"Dial / 바늘","to":"Main"});
    let r = session(&[
        (0, json!({"load":book})),
        (1, json!({"outline":{"name":"바늘","limit":1}})),
        (
            1,
            json!({"outline":{"start":3,"name":"Dial","text":"신청","role":"button","fields":["name","text"]}}),
        ),
        (1, json!({"outline":{"name":"dial"}})),
        (1, json!({"outline":{"name":""}})),
        (1, json!({"outline":{"name":"X".repeat(81)}})),
        (1, json!({"outline":{"name":"a\tb"}})),
        (1, json!({"patch":{"preview":true,"changes":[rename]}})),
        (1, json!({"patch":{"changes":[rename]}})),
        (2, json!({"patch":{"changes":[rename]}})),
        (2, json!({"outline":{"name":"Main"}})),
        (
            2,
            json!({"patch":{"changes":[{"index":3,"field":"name","from":"Main","to":null}]}}),
        ),
        (3, json!({"outline":{"start":3,"limit":1}})),
        (3, json!("undo")),
        (4, json!({"outline":{"name":"Main","fields":["name"]}})),
        (
            4,
            json!({"patch":{"changes":[{"index":1,"field":"name","from":null,"to":"Body"}]}}),
        ),
        (
            5,
            json!({"outline":{"name":"Body","fields":["name","text"]}}),
        ),
    ]);
    assert_eq!(r[0]["revision"], 1, "{}", r[0]);
    assert_eq!(r[1]["next"], 3);
    assert_eq!(r[1]["layers"][0]["name"], "Dial / 바늘");
    assert_eq!(r[2]["layers"].as_array().unwrap().len(), 2);
    assert_eq!(r[2]["layers"][0]["index"], 3);
    assert_eq!(
        r[2]["layers"][0]["values"],
        json!({"name":"Dial / 바늘","text":"신청"})
    );
    assert_eq!(r[3]["layers"], json!([]));
    for i in [4, 5, 6, 9] {
        assert!(r[i]["error"].is_string(), "{i} {}", r[i]);
    }
    assert_eq!(r[7]["revision"], 1);
    assert_eq!(r[8]["revision"], 2);
    assert_eq!(r[10]["layers"][0]["text"], "신청");
    assert_eq!(r[11]["revision"], 3);
    assert!(r[12]["layers"][0].get("name").is_none());
    assert_eq!(r[14]["layers"][0]["values"], json!({"name":"Main"}));
    assert_eq!(
        r[16]["layers"][0]["values"],
        json!({"name":"Body","text":"설명"})
    );
}

#[test]
fn effects_schema_and_filters_match_the_editor() {
    let list = run(
        "mcp",
        format!(
            "{}\n",
            json!({"jsonrpc":"2.0","method":"tools/list","id":5})
        ),
    );
    let edit = list[0]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["name"] == "inkplane_edit")
        .unwrap();
    let commands = &edit["inputSchema"]["properties"]["command"]["oneOf"][1]["properties"];
    let copy = &commands["copyStyle"]["properties"];
    assert_eq!(copy["to"]["minItems"], 1);
    assert_eq!(copy["to"]["maxItems"], 32);
    assert_eq!(copy["to"]["uniqueItems"], true);
    assert_eq!(copy["from"]["minimum"], 0);
    assert_eq!(copy["preview"]["default"], false);
    let outline = &commands["outline"]["properties"];
    let patch = &commands["patch"]["properties"]["changes"]["items"]["properties"];
    assert_eq!(outline["fields"]["items"]["enum"], patch["field"]["enum"]);
    let fields = patch["field"]["enum"].as_array().unwrap();
    assert_eq!(fields.len(), 18);
    for field in ["x", "y", "w", "h"] {
        assert!(fields.contains(&json!(field)));
    }
    assert!(fields.contains(&json!("name")));
    assert_eq!(outline["name"]["maxLength"], 80);
    assert!(fields.contains(&json!("innerShadow")));
    assert_eq!(outline["fields"]["maxItems"], fields.len());
    assert_eq!(outline["fields"]["uniqueItems"], true);
    let mut book = draft();
    book["frames"][0]["layers"][2]["style"] = json!({"gradient":"#ffaa00","blend":"multiply","shadow":1,"blur":3,
            "innerShadow":{"color":"#226688","opacity":70,"x":0,"y":7,"blur":3,"spread":1}});
    let mut commands = vec![(0, json!({"load":book}))];
    for effect in ["gradient", "blend", "shadow", "blur", "innerShadow"] {
        assert!(
            outline["effect"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!(effect))
        );
        commands.push((1, json!({"outline":{"effect":effect,"fields":[effect]}})));
    }
    let r = session(&commands);
    for page in &r[1..] {
        assert_eq!(page["layers"].as_array().unwrap().len(), 1);
        assert_eq!(page["layers"][0]["index"], 2);
    }
    assert_eq!(r[1]["layers"][0]["values"]["gradient"], "#ffaa00");
}

#[test]
fn inkplane_border_projection_and_patch_preserve_fill_and_detect_overflow() {
    let book = draft();
    let border = json!({"align":"outside","width":26,"color":"#223344","opacity":91});
    let q = json!({"outline":{"fields":["border","color"],"effect":"border"}});
    let changes = json!([{"index":2,"field":"border","from":null,"to":border}]);
    let clear = json!([{"index":2,"field":"border","from":border,"to":null}]);
    let r = session(&[
        (0, json!({"load":book})),
        (1, json!({"patch":{"changes":changes,"preview":true}})),
        (1, q.clone()),
        (1, json!({"patch":{"changes":changes}})),
        (2, q.clone()),
        (2, json!("audit")),
        (2, json!({"patch":{"changes":changes}})),
        (2, json!({"patch":{"changes":clear}})),
        (3, q),
    ]);
    assert_eq!(r[1]["revision"], 1);
    assert_eq!(r[2]["layers"], json!([]));
    assert_eq!(
        r[4]["layers"][0]["values"],
        json!({"border":border,"color":"#164ec8"})
    );
    assert_eq!(r[5]["counts"]["bounds"], 1);
    assert_eq!(
        r[5]["unknownContrast"], 0,
        "the outer ring does not cover the inset label"
    );
    assert!(r[6]["error"].is_string());
    assert_eq!(r[7]["revision"], 3);
    assert_eq!(r[8]["layers"], json!([]));
}

#[test]
fn border_only_blocks_contrast_where_it_overlaps_text() {
    let mut book = draft();
    let mut commands = Vec::new();
    // The label begins 15px inside its button. Then move it 6px below.
    for (i, (align, width, y)) in [
        ("inside", 15, 127),
        ("inside", 16, 127),
        ("outside", 6, 166),
        ("outside", 7, 166),
        ("center", 13, 166),
    ]
    .into_iter()
    .enumerate()
    {
        let layers = &mut book["frames"][0]["layers"];
        layers.as_array_mut().unwrap().truncate(4);
        layers[3]["y"] = json!(y);
        layers[2]["style"] =
            json!({"border":{"align":align,"width":width,"color":"#bbddff","opacity":87}});
        commands.push((i, json!({"load":book})));
        commands.push((i + 1, json!("audit")));
    }
    let out = session(&commands);
    for (i, count) in [0, 1, 0, 1, 1].into_iter().enumerate() {
        assert_eq!(out[i * 2 + 1]["unknownContrast"], count, "case {i}");
    }
}

#[test]
fn inner_shadow_is_atomic_in_outline_patch_review_and_audit() {
    let s = json!({"color":"#142238","opacity":44,"x":4,"y":-2,"blur":6,"spread":18});
    let query = json!({"outline":{"fields":["innerShadow","shadow"],"effect":"innerShadow"}});
    let patch = json!([{"index":2,"field":"innerShadow","from":null,"to":s}]);
    let bad = json!([{"index":2,"field":"innerShadow","from":s,"to":null},{"index":3,"field":"innerShadow","from":null,"to":s}]);
    let clear = json!([{"index":2,"field":"innerShadow","from":s,"to":null}]);
    let r = session(&[
        (0, json!({"load":draft()})),
        (1, json!({"patch":{"changes":patch,"preview":true}})),
        (1, query.clone()),
        (1, json!({"patch":{"changes":patch}})),
        (2, query.clone()),
        (2, json!("audit")),
        (2, json!({"patch":{"changes":bad}})),
        (2, query.clone()),
        (2, json!({"patch":{"changes":clear}})),
        (3, query.clone()),
        (3, json!("undo")),
        (4, query),
    ]);
    assert_eq!(r[1]["revision"], 1, "{}", r[1]);
    assert_eq!(r[2]["layers"], json!([]));
    assert_eq!(
        r[4]["layers"][0]["values"],
        json!({"innerShadow":s,"shadow":0})
    );
    assert_eq!(r[5]["unknownContrast"], 1);
    assert_eq!(r[5]["counts"]["bounds"], 0);
    assert!(r[6]["error"].is_string());
    assert_eq!(r[4], r[7]);
    assert_eq!(r[9]["layers"], json!([]));
    assert_eq!(r[11]["layers"], r[4]["layers"]);
}

#[test]
fn glass_optics_patch_roundtrips_with_legacy_defaults() {
    let mut book = draft();
    book["frames"][0]["layers"][2]["style"] = json!({"glass":frost()});
    let q = json!({"outline":{"effect":"glass","fields":["glass"]}});
    let mut glass = frost();
    glass["lightAngle"] = json!(225);
    glass["dispersion"] = json!(0);
    glass["magnification"] = json!(200);
    glass["saturation"] = json!(0);
    let change = json!([{"index":2,"field":"glass","from":frost(),"to":glass}]);
    let r = session(&[
        (0, json!({"load":book})),
        (1, json!({"patch":{"preview":true,"changes":change}})),
        (1, q.clone()),
        (1, json!({"patch":{"changes":change}})),
        (2, q.clone()),
        (2, json!("undo")),
        (3, q.clone()),
        (3, json!("redo")),
        (4, q),
    ]);
    for (i, expected) in [(2, frost()), (4, glass.clone()), (6, frost()), (8, glass)] {
        assert_eq!(r[i]["layers"][0]["values"]["glass"], expected, "{:?}", r);
    }
}
