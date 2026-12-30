use super::*;

const PHOTO: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
fn feature_input() -> Value {
    let block = json!({"kind":"feature","id":"cover","src":PHOTO,"height":240,"alt":"a \"quote\" <tag>","title":"In print","body":"Made here"});
    let mut second = block.clone();
    second["id"] = json!("press");
    json!({"prompt":"workshop story","content":{"label":"INK","title":"Open","intro":"Make a print","sections":[block,second,{"kind":"action","id":"book","text":"Join"}]}})
}

#[test]
fn feature_layout_assets_and_reload() {
    let b = feature_input();
    let r = explore(&b);
    for (n, c) in r["candidates"].as_array().unwrap().iter().enumerate() {
        let book = &c["project"];
        assert_eq!(book["assets"].as_object().unwrap().len(), 2);
        assert_eq!(
            &invoke("", &json!({"load":book}).to_string(), true)[0],
            book
        );
        for (j, v) in c["views"].as_array().unwrap().iter().enumerate() {
            assert_eq!(v["issues"], json!([]));
            assert!(
                v["html"]
                    .as_str()
                    .unwrap()
                    .contains("a &quot;quote&quot; &lt;tag&gt;")
            );
            let mut seen = 0;
            for s in v["sections"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|s| s["kind"] == "feature")
            {
                let layers = &book["frames"][j]["layers"];
                let l = |i: usize| &layers[s["layers"][i].as_u64().unwrap() as usize];
                assert_eq!(s["layers"].as_array().unwrap().len(), 3);
                assert_eq!(l(0)["kind"], "image");
                assert_eq!(book["assets"][l(0)["image"]["id"].to_string()], PHOTO);
                assert_eq!(l(1)["text"], "In print");
                assert_eq!(l(2)["text"], "Made here");
                let right = (n == 0) ^ (seen == 1);
                assert_eq!(
                    s["layout"],
                    if j == 0 {
                        "above"
                    } else if right {
                        "right"
                    } else {
                        "left"
                    }
                );
                assert_eq!(s["quality"]["after"], 0);
                let x = |i| l(i)["x"].as_i64().unwrap();
                let y = |i| l(i)["y"].as_i64().unwrap();
                if j == 0 {
                    assert_eq!(x(0), x(1));
                    assert!(y(0) + 240 < y(1));
                } else {
                    assert_eq!(x(0) > x(1), right);
                    assert!(y(0) < y(1) && y(2) < y(0) + 240);
                }
                seen += 1;
            }
            assert_eq!(seen, 2);
        }
    }
}

#[test]
fn feature_measured_improvement_and_stale_data() {
    let mut b = feature_input();
    b["widths"] = json!([768]);
    let original = explore(&b);
    b["feedback"] = json!(feedback(&original));
    let sample = &mut b["feedback"][1]["samples"];
    sample["s-cover-body"]["em"] = json!(20);
    sample["s-press-body"]["em"] = json!(30);
    let r = explore(&b);
    let sections = &r["candidates"][1]["views"][0]["sections"];
    for (i, change) in ["widen", "stack"].iter().enumerate() {
        assert_eq!(sections[i]["quality"]["change"], *change);
        assert!(sections[i]["quality"]["before"].as_u64().unwrap() > 0);
        assert_eq!(sections[i]["quality"]["after"], 0);
    }
    assert_eq!(sections[1]["layout"], "above");
    for (field, value) in [
        ("src", json!(PHOTO.replace("Nk+A", "Nk+B"))),
        ("height", json!(220)),
        ("title", json!("New")),
    ] {
        let mut changed = b.clone();
        changed["content"]["sections"][0][field] = value;
        invoke("explore", &changed.to_string(), false);
    }
    b["feedback"][1]["samples"]["s-cover-body"]["em"] = json!(100);
    let r = explore(&b);
    assert!(r["candidates"][1]["warnings"].as_u64().unwrap() > 0);
    assert_ne!(r["best"], 1);
}

#[test]
fn feature_rejects_invalid_assets_and_copy() {
    for (key, val) in [
        ("src", json!("https://example.invalid/photo.png")),
        ("src", json!(PHOTO.to_owned() + &"A".repeat(1048576))),
        ("src", json!("data:image/png;base64,hello")),
        ("height", json!(119)),
        ("height", json!(641)),
        ("alt", json!(" ")),
        ("body", json!("a\nb")),
        ("unknown", json!("x")),
    ] {
        let mut b = feature_input();
        b["content"]["sections"][0][key] = val;
        invoke("explore", &b.to_string(), false);
    }
}

#[test]
fn feature_mcp_matches_cli() {
    let b = feature_input();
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
    assert!(
        tool["inputSchema"]["properties"]["content"]["properties"]["sections"]["items"]["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["properties"]["kind"]["const"] == "feature")
    );
    assert_eq!(content(&msgs[1]), explore(&b));
}

#[test]
fn feature_pixel_budget_is_shared_across_sections() {
    let mut b = feature_input();
    let header = PHOTO.replace("UgAAAAEAAAAB", "UgAAC7gAAAu4");
    for i in 0..2 {
        b["content"]["sections"][i]["src"] = json!(header);
    }
    let out = invoke("explore", &b.to_string(), false);
    assert_eq!(out[0]["error"], "image pixel budget exceeded");
}
