use super::*;
fn explore(input: &Value) -> Value {
    invoke("explore", &input.to_string(), true).remove(0)
}

#[test]
fn responsive_projects_keep_copy_groups_and_layer_ids() {
    let r = explore(
        &json!({"prompt":"밝은 잡지풍 워크숍 제목 \"종이와 잉크\" 소개 \"손으로 만드는 하루\" 버튼 \"예약하기\""}),
    );
    assert_eq!(r["intent"]["preferred"], "editorial");
    assert_eq!(r["intent"]["widths"], json!([390, 768, 1440]));
    assert_eq!(r["best"], 1);
    let candidates = r["candidates"].as_array().unwrap();
    assert_eq!(candidates.len(), 3);
    for c in candidates {
        let book = &c["project"];
        let loaded = invoke("", &json!({"load":book}).to_string(), true);
        assert_eq!(&loaded[0], book);
        assert_eq!(c["warnings"], 0);
        for (n, width) in [390, 768, 1440].iter().enumerate() {
            let view = &c["views"][n];
            let f = &book["frames"][n];
            assert_eq!(f["width"], *width);
            assert_eq!(f["height"], view["height"]);
            assert_eq!(view["width"], *width);
            assert_eq!(view["layers"]["option1"], json!([3, 4, 5, 6]));
            let layers = &f["layers"];
            assert_eq!(layers[1]["text"], "종이와 잉크");
            assert_eq!(layers[2]["text"], "손으로 만드는 하루");
            assert!(layers[6]["text"].as_str().unwrap().contains("예약하기"));
            assert_eq!(layers[3]["group"], layers[6]["group"]);
            assert_ne!(layers[3]["group"], layers[7]["group"]);
            for l in layers.as_array().unwrap() {
                assert!(l["x"].as_i64().unwrap() + l["w"].as_i64().unwrap() <= *width);
                assert!(
                    l["y"].as_i64().unwrap() + l["h"].as_i64().unwrap()
                        <= f["height"].as_i64().unwrap()
                );
            }
        }
        assert_eq!(c["views"][0]["columns"], 1);
        assert_eq!(c["views"][2]["columns"], 3);
    }
    assert_ne!(candidates[0]["project"], candidates[1]["project"]);
    assert_ne!(candidates[1]["project"], candidates[2]["project"]);
}

#[test]
fn prompt_scope_and_validation() {
    let a = explore(&json!({"prompt":"dark compact mobile shop \"Pricing <script> & light\""}));
    assert_eq!(a["best"], 2);
    assert_eq!(a["intent"]["widths"], json!([390]));
    assert_eq!(a["intent"]["dark"], true);
    assert!(
        a["candidates"][2]["views"][0]["html"]
            .as_str()
            .unwrap()
            .contains("&lt;script&gt; &amp;")
    );
    let b = explore(&json!({"prompt":"2열 대시보드","widths":[1440,320]}));
    assert_eq!(b["candidates"][0]["views"][0]["columns"], 2);
    assert_eq!(b["candidates"][0]["views"][1]["columns"], 1);
    for bad in [
        json!({"prompt":"dark light shop"}),
        json!({"prompt":"11열 워크숍"}),
        json!({"prompt":"compact editorial shop"}),
        json!({"prompt":"pricing workshop"}),
        json!({"prompt":"shop \"a\" \"b"}),
        json!({"prompt":"shop \" \""}),
        json!({"prompt":"pricing","widths":[320,320]}),
        json!({"prompt":"pricing","widths":[]}),
        json!({"prompt":"pricing","widths":[319]}),
        json!({"prompt":"pricing","widths":[1921]}),
        json!({"prompt":"pricing","widths":[320,375,768,1440]}),
        json!({"prompt":"pricing","url":"bad"}),
        json!({"prompt":"shop","feedback":[]}),
        json!({"prompt":"shop\n"}),
    ] {
        invoke("explore", &bad.to_string(), false);
    }
}

fn feedback(result: &Value) -> Vec<Value> {
    result["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let frame = &c["project"]["frames"][0];
            let mut samples = json!({});
            for (id, indices) in c["views"][0]["layers"].as_object().unwrap() {
                for (i, index) in indices.as_array().unwrap().iter().enumerate() {
                    let l = &frame["layers"][index.as_u64().unwrap() as usize];
                    if l["kind"] != "text" {
                        continue;
                    }
                    let key = if id.starts_with("option") {
                        format!("{id}.{}", ["heading", "body", "", "button"][i])
                    } else {
                        id.clone()
                    };
                    samples[key] = json!({"text":l["text"],"em":3.0,"contrast":10.0});
                }
            }
            json!({"key":c["views"][0]["key"],"samples":samples})
        })
        .collect()
}
#[test]
fn measured_warnings_override_preference_and_stale_input_is_rejected() {
    let mut input = json!({"prompt":"compact pricing","widths":[390]});
    let r = explore(&input);
    assert_eq!(r["best"], 2);
    input["feedback"] = json!(feedback(&r));
    input["feedback"][2]["samples"]["title"]["contrast"] = Value::Null;
    input["feedback"][0]["samples"]["title"]["em"] = json!(21);
    let after = explore(&input);
    assert_ne!(after["best"], 2);
    assert_eq!(
        after["candidates"][2]["views"][0]["issues"],
        json!(["title.clipped"])
    );
    assert!(
        after["candidates"][0]["project"]["frames"][0]["layers"][1]["h"]
            .as_u64()
            .unwrap()
            < 20
    );
    for ptr in [
        "/feedback/0/key",
        "/feedback/0/samples/title/text",
        "/feedback/0/samples/title/em",
    ] {
        let mut bad = input.clone();
        *bad.pointer_mut(ptr).unwrap() = json!("bad");
        invoke("explore", &bad.to_string(), false);
    }
    input["widths"] = json!([392]);
    invoke("explore", &input.to_string(), false);
}
#[test]
fn mcp_matches_cli_without_overwriting_the_current_draft() {
    let b = json!({"prompt":"tablet and desktop workshop"});
    let req = rpc(
        1,
        "inkplane_review",
        json!({"revision":0,"input":{"prompt":"pricing"}}),
    ) + &rpc(
        2,
        "inkplane_edit",
        json!({"revision":1,"command":"snapshot"}),
    ) + &rpc(3, "inkplane_explore", b.clone())
        + &rpc(
            4,
            "inkplane_edit",
            json!({"revision":1,"command":"snapshot"}),
        );
    let replies = invoke("mcp", &req, true);
    assert_eq!(content(&replies[1]), content(&replies[3]));
    assert_eq!(replies[2]["result"]["isError"], false);
    let result = content(&replies[2]);
    assert_eq!(result["intent"]["widths"], json!([768, 1440]));
    assert_eq!(result, explore(&b));
}

#[test]
fn wide_headers_keep_editable_art_clear_of_copy() {
    let r = explore(&json!({"prompt":"desktop workshop"}));
    for c in r["candidates"].as_array().unwrap() {
        let view = &c["views"][0];
        let art = view["layers"]["art"].as_array().expect("editable art");
        assert!(art.len() >= 3);
        let frame = &c["project"]["frames"][0];
        let first = &frame["layers"][art[0].as_u64().unwrap() as usize];
        let title = &frame["layers"][1];
        assert!(
            title["x"].as_i64().unwrap() + title["w"].as_i64().unwrap()
                <= first["x"].as_i64().unwrap()
        );
        assert!(view["html"].as_str().unwrap().contains("aria-hidden"));
        assert_eq!(
            invoke("", &json!({"load":c["project"]}).to_string(), true)[0],
            c["project"]
        );
    }
}
#[test]
fn ai_copy_can_replace_the_presets_without_evaluating_markup() {
    let mut input = json!({"prompt":"어두운 태블릿 전시 일정","content":{"label":"EXHIBITION","title":"빛과 물","intro":"세 전시를 만나보세요.","cards":[
      {"name":"반사","description":"첫째 방","action":"예매"},
      {"name":"<img onerror=bad>","description":"둘째 방","action":"도슨트"},
      {"name":"흔적","description":"셋째 방","action":"예약"}
    ]}});
    let r = explore(&input);
    for c in r["candidates"].as_array().unwrap() {
        let l = &c["project"]["frames"][0]["layers"];
        assert_eq!(l[1]["text"], "빛과 물");
        assert_eq!(l[7]["text"], "<img onerror=bad>");
        assert!(!c["views"][0]["html"].as_str().unwrap().contains("<img"));
    }
    input["content"]["cards"][0]["action"] = json!("");
    invoke("explore", &input.to_string(), false);
    input["content"]["cards"] = json!([]);
    invoke("explore", &input.to_string(), false);
}

#[test]
fn punctuation_and_unrelated_words_do_not_override_intent() {
    let r = explore(&json!({"prompt":"dark shop, highlight the products for desktop"}));
    assert_eq!(r["intent"]["dark"], true);
    assert_eq!(r["intent"]["widths"], json!([1440]));
    for bad in [
        json!({"prompt":"shop","feedback":null}),
        json!({"prompt":"shop","widths":null}),
        json!({"prompt":"shop","content":null}),
        json!({"prompt":"shop","content":[]}),
        json!({"prompt":"pricing 2 columns 3 columns"}),
    ] {
        invoke("explore", &bad.to_string(), false);
    }
}

#[test]
fn measurement_schema_requires_objects_and_all_fields() {
    let mut input = json!({"prompt":"mobile pricing"});
    let r = explore(&input);
    let mut rows = feedback(&r);
    let title = rows[0]["samples"]["title"].clone();
    rows[0]["samples"]["title"]
        .as_object_mut()
        .unwrap()
        .remove("contrast");
    input["feedback"] = json!(rows);
    invoke("explore", &input.to_string(), false);
    rows[0]["samples"]["title"] = json!([title["text"], 3.0, 10.0]);
    input["feedback"] = json!(rows);
    invoke("explore", &input.to_string(), false);
}

fn branded() -> Value {
    json!({"prompt":"따뜻한 워크숍 브랜드 이야기 “종이와 잉크”", "brand":{"name":"Paper Room","accent":"#96371C"}})
}

#[test]
fn brand_is_shared_and_editable_across_directions_and_widths() {
    let input = branded();
    let r = explore(&input);
    assert_eq!(r["intent"]["goal"], "story");
    assert_eq!(r["intent"]["tone"], "warm");
    assert_eq!(r["reason"], "goal");
    assert_eq!(r["best"], 1);
    assert_eq!(r["candidates"][1]["matches"], json!(["goal", "tone"]));
    for c in r["candidates"].as_array().unwrap() {
        let book = &c["project"];
        assert_eq!(
            invoke("", &json!({"load":book}).to_string(), true)[0],
            *book
        );
        for (n, view) in c["views"].as_array().unwrap().iter().enumerate() {
            let l = &book["frames"][n]["layers"];
            assert_eq!(l[0]["text"], "Paper Room · STUDIO   /   WORKSHOPS");
            assert_eq!(l[1]["text"], "종이와 잉크");
            assert_eq!(l[3]["group"], l[6]["group"]);
            assert_eq!(l[5]["color"], "#96371C");
            assert_eq!(view["tokens"]["accent"], "#96371C");
            assert_eq!(view["accentAdjusted"], false);
            assert!(!view["key"].as_str().unwrap().contains("Paper Room"));
        }
    }
    let mcp = invoke("mcp", &rpc(1, "inkplane_explore", input), true);
    assert_eq!(content(&mcp[0]), r);
}

#[test]
fn structured_intent_overrides_keywords_and_quoted_words_are_only_copy() {
    let mut b = json!({"prompt":"mobile shop “warm story compare bold”"});
    let plain = explore(&b);
    assert!(plain["intent"]["tone"].is_null());
    assert!(plain["intent"]["goal"].is_null());
    b["prompt"] = json!("mobile shop warm story");
    b["brand"] = json!({"name":"A <img> & B","accent":"#254137","tone":"precise"});
    b["goal"] = json!("convert");
    let r = explore(&b);
    assert_eq!(r["intent"]["tone"], "precise");
    assert_eq!(r["intent"]["goal"], "convert");
    assert_eq!(r["best"], 0);
    let v = &r["candidates"][0]["views"][0];
    assert!(
        v["html"]
            .as_str()
            .unwrap()
            .contains("A &lt;img&gt; &amp; B")
    );
    assert!(v["system"]["buttonHeight"].as_u64().unwrap() > 52);
    b["prompt"] = json!("mobile editorial shop");
    assert_eq!(explore(&b)["reason"], "style");
    assert_eq!(explore(&b)["best"], 1);
}

#[test]
fn purpose_and_tone_change_rendering_and_rank() {
    let a = explore(&json!({"prompt":"desktop shop"}));
    for (term, preferred, field) in [
        ("bold", 0, "tone"),
        ("따뜻한", 1, "tone"),
        ("precise", 2, "tone"),
        ("예약 유도", 0, "goal"),
        ("story", 1, "goal"),
        ("상품 비교", 2, "goal"),
    ] {
        let b = explore(&json!({"prompt":format!("desktop shop {term}")}));
        assert_eq!(b["best"], preferred);
        assert_eq!(b["reason"], field);
        assert_ne!(
            b["candidates"][preferred]["project"],
            a["candidates"][preferred]["project"]
        );
    }
}

#[test]
fn pale_and_dark_accents_are_adjusted_and_feedback_is_scoped() {
    use inkplane::analysis::{contrast, lum};
    for (prompt, color) in [
        ("mobile pricing compare", "#FFFFFA"),
        ("mobile dark pricing compare", "#040404"),
    ] {
        let mut b = json!({"prompt":prompt,"brand":{"name":"Brand","accent":color,"tone":"warm"}});
        let r = explore(&b);
        for c in r["candidates"].as_array().unwrap() {
            let v = &c["views"][0];
            assert_eq!(v["accentAdjusted"], true);
            let button = lum(v["tokens"]["accent"].as_str().unwrap()).unwrap();
            assert!(
                contrast(
                    button,
                    lum(v["tokens"]["background"].as_str().unwrap()).unwrap()
                ) >= 3.
            );
            assert!(
                contrast(
                    button,
                    lum(c["project"]["frames"][0]["layers"][6]["color"]
                        .as_str()
                        .unwrap())
                    .unwrap()
                ) >= 4.5
            );
        }
        b["feedback"] = json!(feedback(&r));
        b["feedback"][2]["samples"]["title"]["contrast"] = Value::Null;
        let measured = explore(&b);
        assert_eq!(measured["best"], 1);
        assert_eq!(measured["reason"], "warnings");
        for (ptr, value) in [
            ("/brand/accent", "#333333"),
            ("/brand/name", "Different"),
            ("/brand/tone", "bold"),
            ("/prompt", "mobile pricing story"),
        ] {
            let mut stale = b.clone();
            *stale.pointer_mut(ptr).unwrap() = json!(value);
            invoke("explore", &stale.to_string(), false);
        }
    }
}

#[test]
fn rejects_invalid_or_ambiguous_brand_briefs() {
    for brand in [
        Value::Null,
        json!({}),
        json!(["X", "#123456"]),
        json!({"name":" ","accent":"#ffffff"}),
        json!({"name":"X","accent":"red"}),
        json!({"name":"X","accent":"#123456","tone":null}),
        json!({"name":"X","accent":"#123456","tone":"loud"}),
        json!({"name":"X","accent":"#123456","url":"x"}),
        json!({"name":"X".repeat(65),"accent":"#123456"}),
        json!({"name":"x\ny","accent":"#123456"}),
    ] {
        invoke(
            "explore",
            &json!({"prompt":"shop","brand":brand}).to_string(),
            false,
        );
    }
    for bad in [
        json!({"prompt":"shop","goal":null}),
        json!({"prompt":"shop","goal":"x"}),
        json!({"prompt":"bold warm shop"}),
        json!({"prompt":"compare story shop"}),
        json!({"prompt":"studio compact shop"}),
    ] {
        invoke("explore", &bad.to_string(), false);
    }
}

#[test]
fn brand_schema_and_styled_draft_are_available_in_one_session() {
    let input = branded();
    let requests = json!({"jsonrpc":"2.0","method":"tools/list","id":1}).to_string()
        + "\n"
        + &rpc(
            2,
            "inkplane_edit",
            json!({"revision":0,"command":{"load":design(&brief())["project"]}}),
        )
        + &rpc(
            3,
            "inkplane_edit",
            json!({"revision":1,"command":"snapshot"}),
        )
        + &rpc(4, "inkplane_explore", input.clone())
        + &rpc(
            5,
            "inkplane_edit",
            json!({"revision":1,"command":"snapshot"}),
        );
    let out = invoke("mcp", &requests, true);
    let tool = out[0]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "inkplane_explore")
        .unwrap();
    let fields = &tool["inputSchema"]["properties"];
    assert_eq!(fields["brand"]["required"], json!(["name", "accent"]));
    assert_eq!(
        fields["brand"]["properties"]["tone"]["enum"],
        json!(["bold", "warm", "precise"])
    );
    assert_eq!(
        fields["goal"]["enum"],
        json!(["convert", "story", "compare"])
    );
    assert_eq!(content(&out[2]), content(&out[4]));
    assert_eq!(content(&out[3]), explore(&input));
}

#[test]
fn branded_tablet_fits_short_cards_and_respects_explicit_pairs() {
    let mut b = branded();
    b["widths"] = json!([768]);
    for c in explore(&b)["candidates"].as_array().unwrap() {
        assert_eq!(c["views"][0]["columns"], 3);
        assert_eq!(c["warnings"], 0);
    }
    b["prompt"] = json!("2열 따뜻한 워크숍");
    for c in explore(&b)["candidates"].as_array().unwrap() {
        assert_eq!(c["views"][0]["columns"], 2);
    }
}

#[test]
fn sole_clean_candidate_wins_on_warnings_even_when_also_preferred() {
    let mut b = json!({"prompt":"mobile shop story"});
    let initial = explore(&b);
    b["feedback"] = json!(feedback(&initial));
    for i in [0, 2] {
        b["feedback"][i]["samples"]["intro"]["contrast"] = Value::Null;
    }
    let r = explore(&b);
    assert_eq!(r["best"], 1);
    assert_eq!(r["reason"], "warnings");
}

#[test]
fn chosen_brand_frame_can_seed_new_pages_without_old_content() {
    let r = explore(&branded());
    let chosen = &r["candidates"][r["best"].as_u64().unwrap() as usize];
    let input = json!({"reference":chosen["project"],"referenceFrame":1,"width":768,
        "pages":[{"id":"p1","prompt":"요금제"},{"id":"p2","prompt":"쇼핑몰"}]});
    let pages = invoke("pages", &input.to_string(), true).remove(0);
    assert!(!pages.to_string().contains("종이와 잉크"));
    for field in ["accent", "background", "ink"] {
        assert_eq!(pages["tokens"][field], chosen["views"][1]["tokens"][field]);
    }
    assert_eq!(pages["system"]["font"], "serif");
}

fn structured() -> Value {
    let cards: Vec<_> = (1..=4)
        .map(|n| json!({"name":format!("Book {n}"),"description":"Line","action":"Pick"}))
        .collect();
    json!({"prompt":"따뜻한 이야기 4열","widths":[320,768,1440],
    "content":{"label":"PRESS","title":"Paper","intro":"인쇄 수업","sections":[
    {"kind":"choices","id":"books","title":"Books","cards":cards},
    {"kind":"action","id":"join","text":"Join"},
    {"kind":"story","id":"about","title":"<Ink>","body":"Print by hand"},
    {"kind":"story","id":"more","title":"Tools","body":"Paper and type"}]}})
}

#[test]
fn sections_plan_and_reopen_across_devices() {
    let r = explore(&structured());
    assert_eq!(r["best"], 1);
    for (i, c) in r["candidates"].as_array().unwrap().iter().enumerate() {
        let book = &c["project"];
        assert_eq!(
            &invoke("", &json!({"load":book}).to_string(), true)[0],
            book
        );
        for (j, v) in c["views"].as_array().unwrap().iter().enumerate() {
            let plan = v["sections"].as_array().unwrap();
            let order: Vec<_> = plan.iter().map(|s| s["id"].as_str().unwrap()).collect();
            assert_eq!(
                order,
                [
                    ["join", "books", "about", "more"],
                    ["about", "more", "books", "join"],
                    ["books", "join", "about", "more"]
                ][i]
            );
            let cards = plan.iter().find(|s| s["id"] == "books").unwrap();
            assert_eq!(cards["layers"].as_array().unwrap().len(), 17);
            assert_eq!(cards["columns"], v["columns"]);
            if j != 1 {
                assert_eq!(v["columns"], if j == 0 { 1 } else { [2, 1, 4][i] });
            }
            let layers = book["frames"][j]["layers"].as_array().unwrap();
            let ids: Vec<_> = plan
                .iter()
                .flat_map(|s| s["layers"].as_array().unwrap())
                .map(|n| n.as_u64().unwrap())
                .collect();
            assert_eq!(ids, (3..26).collect::<Vec<_>>());
            assert!(v["html"].as_str().unwrap().contains("&lt;Ink&gt;"));
            assert_eq!(v["html"].as_str().unwrap().matches("<h1 ").count(), 1);
            assert_eq!(v["issues"], json!([]));
            if j == 2 {
                let art = &layers[26]["group"];
                assert!(layers[..26].iter().all(|l| l["group"] != *art));
            }
        }
    }
}

#[test]
fn sections_validate_shape_and_feedback() {
    let mut b = structured();
    b["widths"] = json!([390]);
    let first = explore(&b);
    b["feedback"] = json!(feedback(&first));
    b["feedback"][1]["samples"]["title"]["contrast"] = Value::Null;
    assert_ne!(explore(&b)["best"], 1);
    b["content"]["sections"].as_array_mut().unwrap().swap(2, 3);
    invoke("explore", &b.to_string(), false);
    let mut a = structured();
    let action = json!({"kind":"action","id":"join","text":"Try"});
    for bad in [
        Value::Null,
        json!([]),
        json!([action, action]),
        json!([{"kind":"action","id":"<bad>","text":"x"}]),
        json!([{"kind":"story","id":"x","title":"Title","body":" "}]),
        json!([{"kind":"choices","id":"x","title":"Menu","cards":[]}]),
        json!([{"kind":"action","id":"x","text":"Try","url":"bad"}]),
        json!([["action", "x", "Try"]]),
        json!([{"kind":"other","id":"x"}]),
    ] {
        a["content"]["sections"] = bad;
        invoke("explore", &a.to_string(), false);
    }
    a["content"]["sections"] = json!([action]);
    assert_eq!(explore(&a)["candidates"][0]["views"][0]["columns"], 0);
    a["content"]["cards"] = json!([]);
    invoke("explore", &a.to_string(), false);
}

#[test]
fn section_schema_and_separate_grids() {
    let mut b = structured();
    b["widths"] = json!([1440]);
    let mut second = b["content"]["sections"][0].clone();
    second["id"] = json!("short");
    second["cards"].as_array_mut().unwrap().truncate(2);
    b["content"]["sections"]
        .as_array_mut()
        .unwrap()
        .push(second);
    let req = json!({"jsonrpc":"2.0","method":"tools/list","id":1}).to_string()
        + "\n"
        + &rpc(2, "inkplane_explore", b.clone());
    let msgs = invoke("mcp", &req, true);
    let tool = msgs[0]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "inkplane_explore")
        .unwrap();
    let schema = &tool["inputSchema"]["properties"]["content"];
    assert_eq!(schema["properties"]["sections"]["maxItems"], 6);
    assert_eq!(schema["oneOf"].as_array().unwrap().len(), 2);
    let r = content(&msgs[1]);
    assert_eq!(r, explore(&b));
    let compact = &r["candidates"][2];
    let v = &compact["views"][0];
    assert_eq!(v["sections"][1]["columns"], 2);
    let layers = &compact["project"]["frames"][0]["layers"];
    let last = &layers[v["layers"]["option-short-2"][0].as_u64().unwrap() as usize];
    assert_eq!(
        last["x"].as_i64().unwrap() + last["w"].as_i64().unwrap(),
        1440 - v["tokens"]["padding"].as_i64().unwrap()
    );
}

#[test]
fn four_choices_balance_at_three_column_breakpoint() {
    let mut b = structured();
    b["widths"] = json!([768]);
    b["brand"] = json!({"name":"P","accent":"#4432CD"});
    let r = explore(&b);
    let v = &r["candidates"][2]["views"][0];
    assert_eq!(v["sections"][0]["columns"], 2);
    assert_eq!(v["html"].as_str().unwrap().matches("<h3 ").count(), 4);
}

#[test]
fn section_limits_and_missing_measurements() {
    let mut b = structured();
    b["widths"] = json!([390]);
    let actions: Vec<_> = (0..6)
        .map(|i| json!({"id":format!("cta{i}"),"kind":"action","text":"More"}))
        .collect();
    b["content"]["sections"] = json!(actions);
    let r = explore(&b);
    assert_eq!(
        r["candidates"][1]["views"][0]["sections"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
    let mut missing = b.clone();
    missing["feedback"] = json!(feedback(&r));
    missing["feedback"][0]["samples"]
        .as_object_mut()
        .unwrap()
        .remove("s-cta0-action");
    invoke("explore", &missing.to_string(), false);
    b["content"]["sections"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"seven","kind":"action","text":"X"}));
    invoke("explore", &b.to_string(), false);
    let mut bad = structured();
    bad["content"]["sections"][0]["cards"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"Five","description":"Extra","action":"Pick"}));
    invoke("explore", &bad.to_string(), false);
    let mut quoted = structured();
    quoted["prompt"] = json!("shop \"title\"");
    invoke("explore", &quoted.to_string(), false);
}

#[path = "feature.rs"]
mod feature;
