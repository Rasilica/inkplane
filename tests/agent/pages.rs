use super::*;

fn request() -> Value {
    let mut source = brief();
    source["width"] = json!(1024);
    source["system"] = json!({"font":"serif","heading":52,"body":18,"buttonHeight":60});
    source["items"][0]["indent"] = json!(0);
    let items = json!([{"id":"hero","role":"heading","text":"새 소식"},{"id":"buy","role":"button","text":"예약 <script>"}]);
    json!({"reference":design(&source)["project"],"referenceFrame":1,
        "pages":[{"id":"home","items":items},{"id":"plans","prompt":"요금제"}]})
}
fn pages(b: &Value) -> Value {
    invoke("pages", &b.to_string(), true).remove(0)
}
fn reject(b: &Value) {
    assert!(invoke("pages", &b.to_string(), false)[0]["error"].is_string());
}

#[test]
fn shares_selected_style_without_copying_source() {
    let b = request();
    let r = pages(&b);
    assert_eq!(r["measured"], false);
    assert_eq!(r["warnings"], 0);
    assert_eq!(r["tokens"], brief()["variants"][1]);
    assert!(!r.to_string().contains("밤의 시장"));
    let book = &r["project"];
    assert_eq!(
        invoke("", &json!({"load":book}).to_string(), true)[0],
        *book
    );
    for (i, id) in ["home", "plans"].iter().enumerate() {
        let v = &r["views"][i];
        let f = &book["frames"][i];
        assert_eq!(v["id"], *id);
        assert_eq!(v["width"], 1440);
        assert_eq!(f["height"], v["height"]);
        assert_eq!(f["background"], "#17243c");
        let title = &f["layers"][i];
        assert_eq!(title["style"]["font"], "serif");
        assert_eq!(title["color"], "#ffffff");
        assert_eq!(title["h"], 52);
        assert_eq!(title["x"], 24);
        let button = &f["layers"][if i == 0 { 1 } else { 5 }];
        assert_eq!(button["color"], "#f7d66d");
        assert_eq!(button["h"], 60);
    }
    assert_eq!(r["views"][0]["layers"]["buy"], json!([1, 2]));
    assert!(
        r["views"][0]["html"]
            .as_str()
            .unwrap()
            .contains("&lt;script&gt;")
    );
    assert_eq!(book["frames"][1]["layers"][2]["h"], 18);
}

#[test]
fn up_to_eight_frames_and_no_partial_output() {
    let mut b = request();
    b["width"] = json!(320);
    b["pages"] = json!(
        (0..8)
            .map(|i| json!({"id":format!("p{i}"),"prompt":"workshop"}))
            .collect::<Vec<_>>()
    );
    let r = pages(&b);
    let book = &r["project"];
    assert_eq!(book["frames"].as_array().unwrap().len(), 8);
    assert_eq!(book["frames"][7]["width"], 320);
    assert_eq!(
        invoke("", &json!({"load":book}).to_string(), true)[0],
        *book
    );
    b["pages"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"p8","prompt":"shop"}));
    reject(&b);
    let input = request();
    for (path, val) in [
        ("/referenceFrame", json!(2)),
        ("/reference", json!({})),
        ("/pages", json!([])),
        ("/pages", json!([{"id":"home","prompt":"pricing"}])),
        ("/pages/1/id", json!("home")),
        ("/pages/1/id", json!("../p")),
        ("/pages/1", json!({"id":"a","prompt":"pricing","system":{}})),
        ("/pages/1", json!({"id":"a","prompt":"pricing","items":[]})),
        (
            "/pages/1",
            json!({"id":"a","items":[{"id":"i","text":"alt","role":"image","height":50,"src":"x"}]}),
        ),
        ("/pages/1/prompt", json!("no such preset")),
        ("/pages/0/items/1/id", json!("hero")),
    ] {
        let mut bad = input.clone();
        *bad.pointer_mut(path).unwrap() = val;
        reject(&bad);
    }
    for width in [319, 1921] {
        let mut bad = input.clone();
        bad["width"] = json!(width);
        reject(&bad)
    }
}

#[test]
fn measured_pages_reject_foreign_or_stale_samples() {
    let mut b = request();
    b["pages"][1] = json!({"id":"news","items":b["pages"][0]["items"]});
    let r = pages(&b);
    let feedback:Vec<_>=r["views"].as_array().unwrap().iter().map(|v|json!({"key":v["key"],"samples":{
        "hero":{"text":"새 소식","em":4,"contrast":10},"buy":{"text":"예약 <script>","em":8,"contrast":10}}})).collect();
    b["feedback"] = json!(feedback);
    b["feedback"][1]["samples"]["hero"]["contrast"] = Value::Null;
    let measured = pages(&b);
    assert_eq!(measured["measured"], true);
    assert_eq!(measured["warnings"], 1);
    assert_eq!(measured["views"][1]["issues"], json!(["hero.clipped"]));
    for path in ["/feedback/0/key", "/feedback/1/samples/hero/text"] {
        let mut bad = b.clone();
        *bad.pointer_mut(path).unwrap() = json!("other");
        reject(&bad);
    }
    let mut bad = b.clone();
    bad["feedback"].as_array_mut().unwrap().swap(0, 1);
    reject(&bad);
    bad = b.clone();
    bad["feedback"].as_array_mut().unwrap().pop();
    reject(&bad);
    b["width"] = json!(891);
    reject(&b);
}

#[test]
fn mcp_preserves_draft_and_matches_cli() {
    let b = request();
    let snap = |i| {
        rpc(
            i,
            "inkplane_edit",
            json!({"revision":1,"command":"snapshot"}),
        )
    };
    let req = rpc(
        1,
        "inkplane_edit",
        json!({"revision":0,"command":{"load":b["reference"]}}),
    ) + &snap(2)
        + &rpc(3, "inkplane_pages", b.clone())
        + &rpc(4, "inkplane_pages", json!({}))
        + &snap(5);
    let out = invoke("mcp", &req, true);
    assert_eq!(content(&out[1]), content(&out[4]));
    assert_eq!(out[3]["result"]["isError"], true);
    assert_eq!(content(&out[2]), pages(&b));
}

#[test]
fn reference_images_are_not_included_and_only_object_feedback_is_allowed() {
    let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let mut input = request();
    input["referenceFrame"] = json!(0);
    input["reference"]=design(&json!({"width":400,"height":400,"items":[{"role":"image","text":"private","id":"art","height":80,"src":png}]}))["project"].take();
    input["pages"] = json!([{"id":"one","items":[{"id":"x","role":"body","text":"A"}]},{"id":"two","items":[{"id":"x","role":"body","text":"B"}]}]);
    let r = pages(&input);
    assert!(!r.to_string().contains("base64"));
    assert!(r["project"].get("assets").is_none());
    input["feedback"] = json!([[r["views"][0]["key"],{"x":{"text":"A","em":1,"contrast":10}}],[r["views"][1]["key"],{"x":{"text":"B","em":1,"contrast":10}}]]);
    reject(&input);
}

#[test]
fn narrow_body_wraps_as_one_editable_layer_without_hiding_the_button() {
    let mut b = request();
    let copy = "서울 연희동의 작은 인쇄 공방입니다. 손으로 찍고 엮는 첫 책을 함께 만듭니다.";
    b["width"] = json!(390);
    b["pages"][0]["items"][0] = json!({"id":"intro","role":"body","text":copy});
    let r = pages(&b);
    let v = &r["views"][0];
    let layers = &r["project"]["frames"][0]["layers"];
    assert_eq!(v["issues"], json!([]));
    let text = layers[0]["text"].as_str().unwrap();
    assert!(text.contains('\n'));
    assert_eq!(text.replace('\n', " "), copy);
    assert_eq!(layers[0]["style"]["fontSize"], 18);
    assert!(layers[1]["y"].as_u64().unwrap() >= 24 + layers[0]["h"].as_u64().unwrap() + 16);
    assert!(v["html"].as_str().unwrap().contains(text));
    assert_eq!(v["layers"]["intro"], json!([0]));
}

fn flat_set() -> Value {
    let mut b = request();
    let mut source = brief();
    source["system"] = json!({"heading":20,"body":18,"buttonHeight":40});
    source["items"][0]["indent"] = json!(0);
    b["reference"] = design(&source)["project"].take();
    let cards=(0..4).map(|n|json!({"id":format!("c{n}"),"role":"card","text":"수업","description":"서울","action":"신청"})).collect::<Vec<_>>();
    b["pages"][1] = json!({"id":"classes","items":cards});
    b
}

#[test]
fn audit_is_advisory_until_enabled() {
    let b = flat_set();
    let r = pages(&b);
    assert_eq!(r["warnings"], 0);
    assert_eq!(r["project"]["frames"][0]["layers"][0]["h"], 20);
    assert_eq!(r["quality"], json!({"refine":false,"before":11,"after":11}));
    let v = &r["views"][0]["quality"];
    assert_eq!(v["before"], v["after"]);
    assert_eq!(
        v["after"],
        json!([
       {"id":"hero","rule":"heading","actual":20,"target":27},
       {"id":"buy","rule":"buttonHeight","actual":40,"target":44}])
    );
    for val in [json!("true"), Value::Null, json!(1)] {
        let mut bad = b.clone();
        bad["refine"] = val;
        reject(&bad);
    }
}

#[test]
fn refine_balances_cards_preserving_content_and_mcp_state() {
    let mut b = flat_set();
    let old = pages(&b);
    b["refine"] = json!(true);
    let r = pages(&b);
    assert_eq!(r["quality"], json!({"refine":true,"before":11,"after":0}));
    assert_eq!(r["warnings"], 0);
    let frames = &r["project"]["frames"];
    assert_eq!(frames[0]["layers"][0]["h"], 27);
    assert_eq!(frames[0]["layers"][1]["h"], 44);
    let cards = &frames[1]["layers"];
    assert_eq!(cards[0]["h"], 22);
    assert_eq!(cards[0]["y"], cards[4]["y"]);
    assert_ne!(cards[0]["y"], cards[8]["y"]);
    for n in 0..2 {
        assert_eq!(
            r["views"][n]["quality"]["before"],
            old["views"][n]["quality"]["after"]
        );
        assert_eq!(r["views"][n]["layers"], old["views"][n]["layers"]);
        for (i, l) in frames[n]["layers"].as_array().unwrap().iter().enumerate() {
            for key in ["text", "group", "color", "kind"] {
                assert_eq!(l[key], old["project"]["frames"][n]["layers"][i][key]);
            }
        }
    }
    assert_eq!(
        invoke("", &json!({"load":r["project"]}).to_string(), true)[0],
        r["project"]
    );
    assert_eq!(
        content(&invoke("mcp", &rpc(1, "inkplane_pages", b), true)[0]),
        r
    );
}

#[test]
fn refine_keeps_ties_marks_unresolved_and_isolates_feedback() {
    let mut b = request();
    b["pages"][1] = json!({"id":"next","items":b["pages"][0]["items"]});
    let r = pages(&b);
    b["refine"] = json!(true);
    assert_eq!(pages(&b)["project"], r["project"]);
    b["feedback"]=json!(r["views"].as_array().unwrap().iter().map(|v|json!({"key":v["key"],"samples":{
        "hero":{"text":"새 소식","em":4,"contrast":10},"buy":{"text":"예약 <script>","em":8,"contrast":10}}})).collect::<Vec<_>>());
    reject(&b);
    b.as_object_mut().unwrap().remove("feedback");
    b["width"] = json!(320);
    b["pages"][1]["items"][0]["text"] = json!("W".repeat(25));
    let r = pages(&b);
    assert_eq!(r["quality"]["after"], 1);
    assert_eq!(r["warnings"], 1);
    assert_eq!(r["views"][1]["quality"]["after"][0]["rule"], "heading");
}

#[test]
fn compare_preview_and_keep_a_fitting_grid_if_taller_trials_exceed_limit() {
    let mut b = flat_set();
    let old = pages(&b);
    b["refine"] = json!(true);
    let r = pages(&b);
    for i in 0..2 {
        let preview = &r["views"][i]["original"];
        assert_eq!(preview["html"], old["views"][i]["html"]);
        assert_eq!(preview["height"], old["views"][i]["height"]);
        assert_eq!(preview["width"], old["views"][i]["width"]);
    }
    let cards=(0..64).map(|n|json!({"id":format!("c{n}"),"role":"card","text":"수업","description":"서울","action":"신청"})).collect::<Vec<_>>();
    b["pages"][1]["items"] = json!(cards);
    let r = pages(&b);
    assert_eq!(r["quality"]["after"], 1);
    assert_eq!(r["views"][1]["quality"]["after"][0]["rule"], "lastRow");
    assert!(r["views"][1]["height"].as_u64().unwrap() <= 4096);
}

#[test]
fn wide_cards_restore_reference_body_and_label_sizes() {
    let mut b = request();
    b["width"] = json!(850);
    b["pages"][0]["items"] = json!([{"id":"a","role":"card","text":"A","description":"12345678901234567890123456","action":"123456789012345678901234"}]);
    b["refine"] = json!(true);
    let r = pages(&b);
    assert_eq!(r["quality"]["after"], 0);
    assert_eq!(r["views"][0]["quality"]["before"][0]["rule"], "body");
    assert_eq!(r["views"][0]["quality"]["before"][1]["rule"], "label");
    assert_eq!(r["project"]["frames"][0]["layers"][1]["h"], 18);
    assert_eq!(r["project"]["frames"][0]["layers"][3]["h"], 18);
}
