use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn invoke(mode: &str, data: &str, success: bool) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_inkplane-agent"))
        .args(mode.split_whitespace())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(data.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.success(), success);
    if !success {
        assert!(output.stdout.is_empty())
    }
    String::from_utf8(if success {
        output.stdout
    } else {
        output.stderr
    })
    .unwrap()
    .lines()
    .map(|s| serde_json::from_str(s).unwrap())
    .collect()
}
fn brief() -> Value {
    json!({"width":320,"height":480,"variants":[{"background":"#ffffff","ink":"#eeeeee","accent":"#eeeeee","padding":16,"gap":4},{"background":"#17243c","ink":"#ffffff","accent":"#f7d66d","padding":24,"gap":16}],"items":[{"id":"title","role":"heading","text":"밤의 시장","indent":12},{"id":"date","role":"body","text":"<script> &"},{"id":"buy","role":"button","text":"예약하기"},{"id":"more","role":"button","text":"더 보기"}]})
}
fn design(b: &Value) -> Value {
    invoke("design", &b.to_string(), true).remove(0)
}
#[test]
fn rank_repair_reuse_and_edit() {
    let mut b = brief();
    let a = design(&b);
    assert_eq!(a["best"], 1);
    b["repair"] = json!(true);
    let r = design(&b);
    assert_eq!(r["reports"][0]["before"], a["reports"][0]["issues"]);
    assert_eq!(r["reports"][0]["before"].as_array().unwrap().len(), 4);
    assert_eq!(r["reports"][0]["issues"], json!([]));
    assert_eq!(r["reports"][0]["layers"]["buy"], json!([2, 3]));
    let layers = &r["project"]["frames"][0]["layers"];
    assert!(layers[2]["group"].is_number());
    assert_eq!(layers[2]["group"], layers[3]["group"]);
    assert_ne!(layers[2]["group"], layers[4]["group"]);
    assert!(r["html"].as_str().unwrap().contains("&lt;script&gt; &amp;"));
    let input = format!(
        "{}\n{}",
        json!({"load":r["project"]}),
        json!({"move":[[0],10,0]})
    );
    assert_eq!(
        invoke("", &input, true)[0]["frames"][0]["layers"][0]["x"],
        26
    );
    b["reference"] = r["project"].clone();
    b["variants"] = json!([]);
    assert_eq!(design(&b)["tokens"][0], r["tokens"][0]);
}
#[test]
fn report_unresolved_and_reject_bad_briefs() {
    let mut b = brief();
    b["height"] = json!(64);
    b["repair"] = json!(true);
    b["items"][0]["text"] = json!("W".repeat(120));
    let r = design(&b);
    let warnings = r["reports"][0]["issues"].as_array().unwrap();
    assert!(
        warnings.contains(&json!("title.text_width")) && warnings.contains(&json!("buy.bounds"))
    );
    for (path, value) in [
        ("/items/0/id", json!("buy")),
        ("/width", json!(0)),
        ("/variants/0/ink", json!("'red")),
        ("/items/0/text", json!("\n")),
        ("/items/0/role", json!("script")),
        ("/variants/0/gap", json!(129)),
    ] {
        let mut bad = b.clone();
        *bad.pointer_mut(path).unwrap() = value;
        assert!(invoke("design", &bad.to_string(), false)[0]["error"].is_string());
    }
    assert_eq!(
        invoke("", "\"copyframe\"\n{\"frame\":9}", false)[0]["line"],
        2
    );
}
#[test]
fn mcp_session_recovers() {
    let mut input = String::from("not-json\n");
    for method in [
        "initialize",
        "notifications/initialized",
        "ping",
        "tools/list",
        "missing",
        "tools/call",
        "tools/call",
    ] {
        let mut request = json!({"jsonrpc":"2.0","id":1,"method":method});
        if method.starts_with("notifications") {
            request.as_object_mut().unwrap().remove("id");
        }
        if method == "tools/call" {
            request["params"] = json!({"name":"inkplane_design","arguments":if input.contains("inkplane_design"){brief()}else{json!({})}});
        }
        input += &format!("{request}\n");
    }
    let out = invoke("mcp", &input, true);
    assert_eq!(out.len(), 7);
    assert_eq!(out[0]["error"]["code"], -32700);
    assert_eq!(out[3]["result"]["tools"][0]["name"], "inkplane_design");
    let schema = &out[3]["result"]["tools"][0]["inputSchema"]["properties"];
    assert_eq!(schema["system"]["properties"]["columns"]["maximum"], 4);
    assert_eq!(
        schema["items"]["items"]["properties"]["role"]["enum"][3],
        "card"
    );
    assert_eq!(out[4]["error"]["code"], -32601);
    assert_eq!(out[5]["result"]["isError"], true);
    assert_eq!(out[6]["result"]["isError"], false);
}

#[test]
fn responsive_cards_share_styles_and_move_as_groups() {
    let mut b = json!({"width":800,"height":900,"system":{"heading":28,"body":18,"buttonHeight":52,"minColumn":240,"columns":3},"items":[
 {"id":"intro","role":"heading","text":"Events"},
 {"id":"a","role":"card","text":"One","description":"<script>","action":"Book"},
 {"id":"b","role":"card","text":"Two","description":"Fri","action":"View"},
 {"id":"c","role":"card","text":"Three","description":"Sat","action":"Join"},
 {"id":"end","role":"body","text":"End"}]});
    let wide = design(&b);
    let layers = &wide["project"]["frames"][0]["layers"];
    assert_eq!(layers[0]["h"], 28);
    assert_eq!(layers[1]["y"], layers[9]["y"]);
    assert_eq!(layers[5]["x"], 280);
    assert_eq!(layers[7]["h"], 52);
    assert_eq!(layers[6]["h"], 18);
    assert_eq!(wide["reports"][0]["layers"]["b"], json!([5, 6, 7, 8]));
    assert!(wide["html"].as_str().unwrap().contains("&lt;script&gt;"));
    assert_eq!(layers[1]["group"], layers[4]["group"]);
    assert_ne!(layers[1]["group"], layers[5]["group"]);
    let input = format!(
        "{}\n{}",
        json!({"load":wide["project"]}),
        json!({"move":[[1,2,3,4],10,0]})
    );
    assert_eq!(
        invoke("", &input, true)[0]["frames"][0]["layers"][4]["x"],
        50
    );
    b["width"] = json!(320);
    let narrow = design(&b);
    let l = &narrow["project"]["frames"][0]["layers"];
    assert_eq!(l[1]["x"], l[9]["x"]);
    assert!(l[13]["y"].as_i64() > l[12]["y"].as_i64());
    assert_eq!(narrow["reports"][0]["issues"], json!([]));
    for (path, value) in [
        ("/system/columns", json!(0)),
        ("/system/body", json!(44)),
        ("/items/1/action", json!("")),
        ("/items/1/description", json!("a\nb")),
    ] {
        let mut bad = b.clone();
        *bad.pointer_mut(path).unwrap() = value;
        invoke("design", &bad.to_string(), false);
    }
}

#[test]
fn raster_feedback_replaces_width_guess_and_requires_recheck() {
    let mut b = json!({"width":208,"height":160,"items":[{"id":"title","role":"heading","text":"WWWWWWWW"}]});
    assert_eq!(design(&b)["reports"][0]["issues"], json!([]));
    b["measurements"] = json!([{"title":{"text":"WWWWWWWW","em":7.55,"contrast":1.2}}]);
    let raw = design(&b);
    assert_eq!(
        raw["reports"][0]["issues"],
        json!(["title.pixel_contrast", "title.text_width"])
    );
    b["repair"] = json!(true);
    let fixed = design(&b);
    assert_eq!(fixed["project"]["frames"][0]["layers"][0]["h"], 21);
    assert_eq!(
        fixed["reports"][0]["issues"],
        json!(["title.pixel_contrast"])
    );
    b["measurements"][0]["title"]["contrast"] = json!(null);
    assert_eq!(design(&b)["reports"][0]["issues"], json!(["title.clipped"]));
    b["measurements"][0]["title"]["contrast"] = json!(12);
    assert_eq!(design(&b)["reports"][0]["issues"], json!([]));
    for (path, val) in [
        ("/measurements", json!([])),
        ("/measurements/0", json!({})),
        ("/measurements/0/title/em", json!(0)),
        ("/measurements/0/title/text", json!("old")),
        ("/measurements/0/title/contrast", json!(22)),
    ] {
        let mut bad = b.clone();
        *bad.pointer_mut(path).unwrap() = val;
        invoke("design", &bad.to_string(), false);
    }
}

#[test]
fn react_round_trip_is_data_only() {
    let mut b = json!({"width":800,"height":480,"items":[{"id":"a","role":"card","text":"</script>{x}","description":"Fri","action":"Join"}]});
    assert!(design(&b).get("react").is_none());
    b["react"] = json!(true);
    let out = design(&b);
    let jsx = out["react"]["Screen.jsx"].as_str().unwrap();
    assert!(jsx.contains("@min-[752px]:grid-cols-3"));
    assert!(!jsx.contains("</script>"));
    let src = out["react"]["design.js"].as_str().unwrap();
    assert_eq!(design(&json!({"module":src}))["project"], out["project"]);
    let edited = src
        .replace("Fri", "토요일")
        .replace("#164ec8", "#123456")
        .replace("\"gap\": 16", "\"gap\": 22");
    let changed = design(&json!({"module":edited}));
    let layers = &changed["project"]["frames"][0]["layers"];
    assert_eq!(layers[1]["text"], "토요일");
    assert_eq!(layers[1]["y"], 78);
    assert_eq!(layers[2]["color"], "#123456");
    for bad in [
        json!({"module":format!("{src}alert(1)")}),
        json!({"module":src,"width":300}),
        json!({"module":"export default {};"}),
        json!({"module":src.replace("#164ec8","bad")}),
    ] {
        invoke("design", &bad.to_string(), false);
    }
    let mut fixed = brief();
    fixed["react"] = json!(true);
    fixed["repair"] = json!(true);
    let out = design(&fixed);
    assert!(
        out["react"]["Screen.jsx"]
            .as_str()
            .unwrap()
            .contains("absolute")
    );
    assert_eq!(
        design(&json!({"module":out["react"]["design.js"]}))["project"],
        out["project"]
    );
}

#[test]
fn repaired_cards_align_actions_within_each_row() {
    let card = |id: &str, text: &str| json!({"id":id,"role":"card","text":text,"description":"Sat","action":"Book"});
    let b = json!({"width":800,"height":680,"react":true,"repair":true,"items":[
        card("one","A much longer course"),card("two","B"),card("three","C"),
        card("four","D"),card("five","Another longer course"),
        {"id":"end","role":"button","text":"Done"}]});
    let out = design(&b);
    let l = &out["project"]["frames"][0]["layers"];
    assert_ne!(l[0]["h"], l[4]["h"]);
    for (a, b) in [(1, 5), (2, 6), (3, 11), (13, 17), (14, 18), (15, 19)] {
        assert_eq!(l[a]["y"], l[b]["y"]);
    }
    assert!(l[14]["y"].as_i64() > l[2]["y"].as_i64());
    assert!(l[20]["y"].as_i64() > l[14]["y"].as_i64());
}

#[test]
fn prompt_starters_are_editable_and_bounded() {
    let r = design(&json!({"prompt":"어두운 2열 워크숍 \"종이의 결\" 만들어 줘"}));
    let f = &r["project"]["frames"][0];
    assert_eq!(r["system"]["columns"], 2);
    assert_eq!(f["layers"][1]["text"], "종이의 결");
    assert_eq!(f["layers"][1]["style"]["font"], "system-ui");
    assert_eq!(f["layers"][3]["h"], 24);
    assert_eq!(f["layers"][6]["style"]["alignText"], "center");
    assert!(f["layers"][6]["text"].as_str().unwrap().ends_with('→'));
    let src = r["react"]["design.js"].as_str().unwrap();
    assert_eq!(design(&json!({"module":src}))["project"], r["project"]);
    let p = design(&json!({"prompt":"Light pricing page"}));
    assert_ne!(p["tokens"][0]["background"], r["tokens"][0]["background"]);
    assert!(p["html"].as_str().unwrap().contains("Pro"));
    for bad in [
        json!({"prompt":"unknown"}),
        json!({"prompt":"pricing","width":320}),
        json!({"prompt":"pricing workshop"}),
    ] {
        invoke("design", &bad.to_string(), false);
    }
}

#[test]
fn embedded_cover_and_fit_height() {
    let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let b = json!({"width":320,"height":64,"react":true,"system":{"fitHeight":true,"font":"serif","cardHeading":24},"items":[{"id":"cover","role":"image","text":"<cover>","src":png,"height":96},{"id":"go","role":"button","text":"Book","icon":"✓"}]});
    let r = design(&b);
    assert_eq!(r["project"]["assets"]["1"], png);
    let loaded = invoke("", &json!({"load":r["project"]}).to_string(), true);
    assert_eq!(loaded[0], r["project"]);
    let reuse = design(
        &json!({"reference":r["project"],"width":320,"height":120,"items":[{"id":"text","role":"body","text":"ok"}]}),
    );
    assert!(!reuse.to_string().contains("base64"));
    assert_eq!(r["project"]["frames"][0]["height"], 208);
    assert_eq!(r["project"]["frames"][0]["layers"][0]["kind"], "image");
    assert_eq!(r["reports"][0]["issues"], json!([]));
    assert!(r["html"].as_str().unwrap().contains("&lt;cover&gt;"));
    assert_eq!(
        design(&json!({"module":r["react"]["design.js"]}))["project"],
        r["project"]
    );
    for (path, value) in [
        ("/items/0/src", json!("https://invalid")),
        ("/items/0/height", json!(0)),
        ("/items/1/icon", json!("<")),
        ("/system/font", json!("bad;")),
        ("/system/cardHeading", json!(99)),
    ] {
        let mut bad = b.clone();
        *bad.pointer_mut(path).unwrap() = value;
        invoke("design", &bad.to_string(), false);
    }
}

#[test]
fn starter_languages_and_invalid_inputs() {
    for (prompt, title) in [
        ("밝은 요금제", "나에게 맞는 요금제"),
        ("dark workshop", "Summer workshops"),
    ] {
        let r = design(&json!({"prompt":prompt}));
        assert_eq!(r["project"]["frames"][0]["layers"][1]["text"], title);
    }
    for prompt in ["workshop \"broken", "pricing\nother"] {
        invoke("design", &json!({"prompt":prompt}).to_string(), false);
    }
    for src in [
        "data:image/png;base64,iVBORw0KGgo",
        "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAAAAAAAAAAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
    ] {
        let b = json!({"width":320,"height":200,"items":[{"id":"a","role":"image","text":"logo","src":src,"height":60}]});
        invoke("design", &b.to_string(), false);
    }
}

#[test]
fn screen_presets() {
    for (prompt, title) in [
        ("SaaS", "Ship together"),
        ("대시보드", "이번 주 실적"),
        ("쇼핑몰", "책상 위의 도구"),
        ("dashboard", "Weekly overview"),
        ("shop", "Desk essentials"),
        ("서비스 소개", "팀의 일을 한곳에서"),
        ("shop \"Pricing\"", "Pricing"),
    ] {
        let r = design(&json!({"prompt":prompt}));
        assert_eq!(r["project"]["frames"][0]["layers"][1]["text"], title);
        assert_eq!(r["reports"][0]["issues"], json!([]));
    }
    invoke("design", r#"{"prompt":"shop dashboard"}"#, false);
}

#[test]
fn reusable_cards_and_reference() {
    let mut b = json!({"width":720,"height":480,"react":true,"repair":true,"optimize":true,"components":{"plan":{"role":"card","description":"Free","action":"Start"}},"items":[{"id":"one","use":"plan","text":"W".repeat(46)},{"id":"two","use":"plan","text":"Two","action":"Next"}],"reference":design(&brief())["project"],"referenceFrame":1});
    let r = design(&b);
    assert_eq!(r["tokens"][0]["background"], "#17243c");
    assert_eq!(r["system"]["columns"], 1);
    assert_eq!(r["reports"][0]["issues"], json!([]));
    assert!(r["html"].as_str().unwrap().contains("Next"));
    assert_eq!(
        design(&json!({"module":r["react"]["design.js"]}))["project"],
        r["project"]
    );
    for (ptr, v) in [
        ("/referenceFrame", json!(2)),
        ("/items/0/use", json!("missing")),
    ] {
        let mut bad = b.clone();
        *bad.pointer_mut(ptr).unwrap() = v;
        invoke("design", &bad.to_string(), false);
    }
    let mut nested = b.clone();
    nested["components"]["plan"]["use"] = json!("plan");
    invoke("design", &nested.to_string(), false);
    let mut role = b.clone();
    role["items"][0]["role"] = json!("body");
    invoke("design", &role.to_string(), false);
    assert_eq!(r["trials"][0]["warnings"], 1);
    b["reference"] = Value::Null;
    invoke("design", &b.to_string(), false);
}

#[test]
fn compose_rejects_untrusted_instructions_before_inference() {
    for b in [
        json!({"prompt":""}),
        json!({"prompt":"x","url":"https://invalid"}),
        json!({"prompt":"x".repeat(1025)}),
    ] {
        assert_eq!(
            invoke("compose", &b.to_string(), false)[0]["error"],
            "expected a single short prompt"
        );
    }
}

#[test]
fn layout_trials_count_repaired_colors_and_keep_viable_rows() {
    let mut b = json!({"width":960,"height":480,"system":{"fitHeight":true},"repair":true,"optimize":true,"variants":[brief()["variants"][0]],"items":[{"id":"a","role":"card","text":"One","description":"ok","action":"Go"}]});
    let r = design(&b);
    assert_eq!(r["trials"], json!([{"columns":3,"warnings":0}]));
    b["items"]=Value::Array((0..36).map(|n|json!({"id":n.to_string(),"role":"card","text":"W".repeat(120),"description":"ok","action":"Go"})).collect());
    assert_eq!(design(&b)["system"]["columns"], 3);
}

#[test]
fn guarded_copy_edits_are_atomic() {
    let b = json!({"width":800,"height":400,"react":true,"items":[
 {"id":"a","role":"card","text":"A","description":"Fri","action":"Join"},
 {"id":"b","role":"card","text":"B","description":"Fri","action":"Join"}]});
    let original = design(&b);
    let src = &original["react"]["design.js"];
    let edit = json!({"id":"b","field":"action","from":"Join","to":"<Go>"});
    let second = json!({"id":"a","field":"description","from":"Fri","to":"Sat"});
    let updated = design(&json!({"module":src,"edits":[edit,second]}));
    let mut expected = original["project"].clone();
    expected["frames"][0]["layers"][7]["text"] = json!("<Go>");
    expected["frames"][0]["layers"][1]["text"] = json!("Sat");
    assert_eq!(updated["project"], expected);
    assert!(updated["html"].as_str().unwrap().contains("&lt;Go&gt;"));
    assert_eq!(
        design(&json!({"module":updated["react"]["design.js"]})),
        updated
    );
    for edits in [
        json!([]),
        json!([edit, edit]),
        json!(vec![edit.clone(); 65]),
        json!([edit,{"id":"a","field":"description","from":"Mon","to":"Sat"}]),
        json!([{"id":"x","field":"text","from":"A","to":"B"}]),
        json!([{"id":"a","field":"role","from":"card","to":"body"}]),
        json!([{"id":"a","field":"text","from":"A","to":" "}]),
    ] {
        invoke(
            "design",
            &json!({"module":src,"edits":edits}).to_string(),
            false,
        );
    }
}

#[test]
fn edited_title_discards_old_measurements() {
    let b = json!({"react":true,"width":208,"height":160,"items":[{"id":"title","role":"heading","text":"Old"}],"measurements":[{"title":{"text":"Old","em":2.0,"contrast":1.2}}]});
    let src = design(&b)["react"]["design.js"].clone();
    let updated = design(
        &json!({"module":src,"edits":[{"id":"title","field":"text","from":"Old","to":"새 제목"}]}),
    );
    assert_eq!(updated["reports"][0]["issues"], json!([]));
    assert_eq!(
        updated["project"]["frames"][0]["layers"][0]["text"],
        "새 제목"
    );
    invoke(
        "design",
        &json!({"module":src,"edits":[{"id":"title","field":"action","from":"","to":"Bad"}]})
            .to_string(),
        false,
    );
}

#[test]
fn mcp_direct_edits_and_history() {
    let book = design(&json!({"prompt":"pricing"}))["project"].clone();
    let ops = [
        (0, json!("undo")),
        (0, json!({"load":book})),
        (1, json!({"move":[[3],12,0]})),
        (1, json!({"move":[[3,4,5,6],12,0]})),
        (1, json!("undo")),
        (2, json!("snapshot")),
        (2, json!({"load":{}})),
        (2, json!("undo")),
        (3, json!("snapshot")),
        (3, json!("redo")),
        (4, json!("snapshot")),
        (4, json!("undo")),
        (5, json!({"visibility":3})),
        (6, json!("redo")),
        (6, json!({"delete":[3,4,5,6]})),
        (6, json!("snapshot")),
        (6, json!({"swap":[0,1]})),
        (7, json!("undo")),
        (8, json!("snapshot")),
    ];
    let input=ops.iter().enumerate().map(|(i,(rev,cmd))|format!("{}\n",json!({"jsonrpc":"2.0","id":i,"method":"tools/call","params":{"name":"inkplane_edit","arguments":{"revision":rev,"command":cmd}}}))).collect::<String>();
    let replies = invoke("mcp", &input, true);
    let read = |i: usize| {
        serde_json::from_str::<Value>(replies[i]["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap()
    };
    for (i, r) in replies.iter().enumerate() {
        assert_eq!(
            r["result"]["isError"],
            [0, 2, 4, 6, 13, 14].contains(&i),
            "{i}"
        );
    }
    assert_eq!(read(3), json!({"revision":2}));
    let mut moved = book.clone();
    for i in 3..7 {
        let x = &mut moved["frames"][0]["layers"][i]["x"];
        *x = json!(x.as_i64().unwrap() + 12);
    }
    assert_eq!(read(5)["project"], moved);
    assert_eq!(read(8)["project"], book);
    assert_eq!(read(10)["project"], moved);
    assert_eq!(
        read(15)["project"]["frames"][0]["layers"][6]["hidden"],
        true
    );
    assert_eq!(read(18)["project"], read(15)["project"]);
}

fn rpc(i: usize, name: &str, args: Value) -> String {
    format!(
        "{}\n",
        json!({"jsonrpc":"2.0","id":i,"method":"tools/call","params":{"name":name,"arguments":args}})
    )
}
fn content(r: &Value) -> Value {
    serde_json::from_str(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[test]
fn review_commits_only_clean_current_drafts() {
    let review = |i, rev, input| rpc(i, "inkplane_review", json!({"revision":rev,"input":input}));
    let snap = rpc(
        4,
        "inkplane_edit",
        json!({"revision":0,"command":"snapshot"}),
    );
    let mut bad = brief();
    bad["items"][0]["text"] = json!("W".repeat(320));
    let input = review(0, 0, brief())
        + &review(1, 0, brief())
        + &review(2, 1, bad)
        + &snap
        + &rpc(
            5,
            "inkplane_edit",
            json!({"revision":1,"command":"preview"}),
        );
    let r = invoke("mcp", &input, true);
    assert_eq!(content(&r[0])["revision"], 1);
    assert_eq!(content(&r[0])["accepted"], true);
    assert_eq!(r[1]["result"]["isError"], true);
    assert_eq!(content(&r[2])["accepted"], false);
    assert_eq!(content(&r[2])["revision"], 1);
    let mut b = brief();
    b["repair"] = json!(true);
    assert_eq!(content(&r[3])["project"], design(&b)["project"]);
    assert_eq!(r[4]["result"]["isError"], true);
}

#[test]
fn component_source_and_system_roundtrip() {
    let b = json!({"react":true,"height":400,"width":720,"components":{"offer":{"role":"card","description":"Today","action":"Join"}},"items":[{"use":"offer","id":"a","text":"A"},{"use":"offer","id":"b","text":"B","action":"Buy"}]});
    let r = design(&b);
    let module = &r["react"]["design.js"];
    assert!(module.as_str().unwrap().contains("\"use\": \"offer\""));
    let edited = design(
        &json!({"module":module,"edits":[{"component":"offer","field":"action","from":"Join","to":"Start"}]}),
    );
    assert_eq!(edited["project"]["frames"][0]["layers"][3]["text"], "Start");
    assert_eq!(edited["project"]["frames"][0]["layers"][7]["text"], "Buy");
    assert_eq!(
        design(&json!({"module":edited["react"]["design.js"]}))["project"],
        edited["project"]
    );
    assert!(
        edited["react"]["Screen.jsx"]
            .as_str()
            .unwrap()
            .contains("onAction")
    );
    let reused = design(
        &json!({"width":720,"height":400,"library":edited["library"],"items":[{"use":"offer","id":"c","text":"C"}]}),
    );
    assert_eq!(reused["tokens"], edited["tokens"]);
    assert_eq!(reused["project"]["frames"][0]["layers"][3]["text"], "Start");
}

#[test]
fn library_rejects_invalid_defaults_even_when_overridden() {
    let b = json!({"react":true,"height":400,"width":720,"components":{"offer":{"role":"button","text":"Join"}},"items":[{"use":"offer","id":"a","text":"OK"}]});
    let r = design(&b);
    for value in [json!("\n"), json!({"key":"value"}), json!("x".repeat(1025))] {
        let mut bad = b.clone();
        bad["components"]["offer"]["text"] = value;
        invoke("design", &bad.to_string(), false);
    }
    for change in [
        json!({"component":"offer","id":"a","field":"text","from":"Join","to":"New"}),
        json!({"component":"offer","field":"text","from":"Old","to":"New"}),
    ] {
        invoke(
            "design",
            &json!({"module":r["react"]["design.js"],"edits":[change]}).to_string(),
            false,
        );
    }
    let conflict =
        json!({"library":r["library"],"components":{},"items":b["items"],"width":640,"height":300});
    invoke("design", &conflict.to_string(), false);
}

#[test]
fn outline_finds_text_moves_whole_card_and_preserves_revision() {
    let mut book = design(&json!({"prompt":"pricing"}))["project"].clone();
    book["frames"][0]["layers"][3]["text"] = json!("구독 기본");
    book["frames"][0]["layers"][4]["text"] = json!("구독 설명");
    let mut second = book["frames"][0].clone();
    second["layers"][3]["text"] = json!("다른 제목");
    book["frames"].as_array_mut().unwrap().push(second);
    let commands = [
        (0, json!({"outline":{}})),
        (0, json!({"load":book})),
        (1, json!({"outline":{"text":"구독","limit":1}})),
        (1, json!({"outline":{"text":"구독","start":4}})),
        (1, json!({"moveSelection":[4,12,-2]})),
        (1, json!({"moveSelection":[4,1,1]})),
        (2, json!("snapshot")),
        (2, json!("undo")),
        (3, json!("snapshot")),
        (3, json!({"frame":1})),
        (4, json!({"outline":{"text":"다른 제목"}})),
        (4, json!({"outline":{"text":"누락"}})),
        (4, json!({"outline":{"limit":0}})),
        (4, json!({"outline":{"limit":33}})),
        (4, json!({"outline":{"start":999999}})),
        (4, json!({"outline":{"text":"x".repeat(129)}})),
        (4, json!({"outline":{"foo":true}})),
        (4, json!({"outline":{},"visibility":0})),
        (4, json!({"moveSelection":[999,12,0]})),
        (4, json!({"moveSelection":[0,12,0]})),
        (5, json!({"outline":{"limit":1}})),
    ];
    let input = commands
        .iter()
        .enumerate()
        .map(|(i, (rev, cmd))| rpc(i, "inkplane_edit", json!({"revision":rev,"command":cmd})))
        .collect::<String>();
    let replies = invoke("mcp", &input, true);
    assert_eq!(replies.len(), commands.len());
    for (i, r) in replies.iter().enumerate() {
        assert_eq!(
            r["result"]["isError"],
            matches!(i, 0 | 5 | 12..=18),
            "{i} {r}"
        );
    }
    let page = content(&replies[2]);
    assert_eq!(page["next"], 4);
    assert_eq!(page["revision"], 1);
    assert_eq!(page["layers"][0]["text"], "구독 기본");
    assert_eq!(
        page["layers"][0]["group"],
        book["frames"][0]["layers"][3]["group"]
    );
    assert_eq!(page["layers"].as_array().unwrap().len(), 1);
    assert!(page.get("assets").is_none());
    let tail = content(&replies[3]);
    assert_eq!(tail["layers"][0]["index"], 4);
    assert_eq!(tail["next"], Value::Null);
    let mut expected = book.clone();
    for i in 3..7 {
        let layer = &mut expected["frames"][0]["layers"][i];
        layer["x"] = json!(layer["x"].as_i64().unwrap() + 12);
        layer["y"] = json!(layer["y"].as_i64().unwrap() - 2);
    }
    assert_eq!(content(&replies[6])["project"], expected);
    assert_eq!(content(&replies[8])["project"], book);
    assert_eq!(content(&replies[10])["frame"], 1);
    assert_eq!(content(&replies[10])["layers"][0]["index"], 3);
    assert_eq!(content(&replies[11])["layers"], json!([]));
    assert_eq!(
        content(&replies[20])["layers"][0]["x"],
        book["frames"][1]["layers"][0]["x"].as_i64().unwrap() + 12
    );
}

#[path = "agent/explore.rs"]
mod explore;

#[path = "agent/pages.rs"]
mod pages;
