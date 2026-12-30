use super::session;
use serde_json::{Value, json};

fn book(count: usize) -> Value {
    let mut layers =
        vec![json!({"kind":"rect","x":0,"y":10,"w":80,"h":80,"color":"#22AA66"}); count];
    layers[0]["style"] = json!({"glass":{"blur":1,"tint":12,"refraction":75,"highlight":90,"magnification":145},
        "border":{"align":"inside","width":2,"color":"#FEEEEE","opacity":90},"rotation":18});
    layers[0]["color"] = json!("#663311");
    layers[1]["name"] = json!("Panel");
    layers[1]["x"] = json!(120);
    layers[1]["style"] = json!({"rotation":90,"mask":"ellipse","blur":8});
    json!({"version":2,"active":0,"frames":[{"version":1,"width":640,"height":480,"background":"#ffffff","layers":layers}]})
}

#[test]
fn style_copy_uses_one_history_entry_and_a_small_receipt() {
    let load = book(3);
    let apply = json!({"copyStyle":{"from":0,"to":[2,1]}});
    let preview = json!({"copyStyle":{"from":0,"to":[2,1],"preview":true}});
    let r = session(&[
        (0, json!({"load":load})),
        (1, json!("snapshot")),
        (1, preview.clone()),
        (1, json!("snapshot")),
        (1, apply.clone()),
        (2, json!("snapshot")),
        (1, apply.clone()),
        (2, apply.clone()),
        (2, json!("undo")),
        (3, json!("snapshot")),
        (3, preview),
        (3, json!({"copyStyle":{"from":0,"to":[2,9]}})),
        (3, json!("redo")),
        (4, json!("snapshot")),
    ]);
    assert_eq!(r[0]["revision"], 1);
    assert_eq!(r[2], json!({"revision":1,"changed":[1,2],"preview":true}));
    assert_eq!(r[1], r[3]);
    assert_eq!(r[4], json!({"revision":2,"changed":[1,2],"preview":false}));
    let layers = &r[5]["project"]["frames"][0]["layers"];
    assert_eq!(layers[0], r[1]["project"]["frames"][0]["layers"][0]);
    assert_eq!(layers[1]["style"]["rotation"], 90);
    assert_eq!(layers[1]["style"]["mask"], "ellipse");
    assert_eq!(layers[1]["name"], "Panel");
    assert_eq!(layers[1]["x"], 120);
    for i in [1, 2] {
        assert_eq!(layers[i]["color"], "#663311");
        assert_eq!(layers[i]["style"]["glass"]["magnification"], 145);
        assert_eq!(layers[i]["style"]["border"], layers[0]["style"]["border"]);
        assert!(layers[i]["style"].get("blur").is_none());
    }
    for i in [6, 7, 11] {
        assert!(r[i]["error"].is_string(), "{:?}", r[i]);
    }
    assert_eq!(r[9]["project"], r[1]["project"]);
    assert_eq!(r[10]["revision"], 3);
    assert_eq!(r[13]["project"], r[5]["project"]);
    assert_eq!(r[13]["revision"], 4);
}

#[test]
fn style_copy_validates_the_whole_command_before_painting() {
    let mut project = book(38);
    let l = &mut project["frames"][0]["layers"];
    l[33]["hidden"] = json!(true);
    l[34]["link"] = json!(["color", "Accent"]);
    l[35]["kind"] = json!("text");
    l[35]["text"] = json!("Note");
    l[36]["group"] = json!(1);
    l[37]["group"] = json!(1);
    let mut requests = vec![(0, json!({"load":project})), (1, json!("snapshot"))];
    for to in [
        json!([]),
        json!([1, 0]),
        json!([1, 1]),
        json!([1, 33]),
        json!([1, 34]),
        json!([1, 35]),
        json!([1, 36]),
        json!([1, 38]),
        json!([1, -1]),
        json!([1, 1.5]),
        json!((1..=33).collect::<Vec<_>>()),
    ] {
        requests.push((1, json!({"copyStyle":{"from":0,"to":to}})));
    }
    for bad in [
        json!([0, [1], true]),
        json!({"from":0,"to":[1],"surprise":0}),
        json!({"from":33,"to":[1]}),
        json!({"from":38,"to":[1]}),
        json!({"from":0,"to":[1],"preview":null}),
    ] {
        requests.push((1, json!({"copyStyle":bad})));
    }
    let end = requests.len();
    requests.extend([
        (1, json!("snapshot")),
        (
            1,
            json!({"copyStyle":{"from":0,"to":(1..=32).collect::<Vec<_>>()}}),
        ),
        (2, json!({"copyStyle":{"from":0,"to":[36]}})),
        (3, json!({"copyStyle":{"from":0,"to":[37,36]}})),
    ]);
    let r = session(&requests);
    assert_eq!(r[0]["revision"], 1, "{:?}", r[0]);
    for i in 2..end {
        assert!(r[i]["error"].is_string(), "{:?} {:?}", requests[i], r[i]);
    }
    assert_eq!(r[1], r[end]);
    assert_eq!(r[end + 1]["changed"], json!((1..=32).collect::<Vec<_>>()));
    assert_eq!(r[end + 2]["changed"], json!([36]));
    assert_eq!(r[end + 3]["changed"], json!([37]));
}

#[test]
fn style_copy_ignores_source_transforms_and_never_relinks_assets() {
    let mut frame = book(4);
    let l = &mut frame["frames"][0]["layers"];
    l[2]["link"] = json!(["color", "Accent"]);
    l[2]["style"] = json!({"rotation":20,"flipY":true});
    l[3]["kind"] = json!("image");
    l[3]["image"] = json!({"id":1,"zoom":100,"fx":50,"fy":50});
    let mut p = inkplane::Project::default();
    p.apply(&json!({"load":frame}).to_string()).unwrap();
    let before = json!(p.snapshot());
    assert!(p.copy_style(3, vec![1], false).is_err());
    assert!(p.copy_style(2, vec![1, 3], false).is_err());
    assert_eq!(before, json!(p.snapshot()));
    assert_eq!(p.copy_style(2, vec![1], false), Ok(vec![1]));
    let after = json!(p.snapshot());
    let next = &after["frames"][0]["layers"][1];
    assert_eq!(next["style"], json!({"rotation":90,"mask":"ellipse"}));
    assert!(next.get("link").is_none());
    assert_eq!(next["name"], "Panel");
    assert!(p.copy_style(2, vec![1], false).is_err());
    assert_eq!(p.apply("\"undo\""), Ok(()));
    assert_eq!(before, json!(p.snapshot()));
}

#[test]
fn repair_bounds_safe_and_reversible() {
    let r = json!({"kind":"rect","x":-4,"y":95,"w":10,"h":20,"color":"#112233"});
    let mut huge = r.clone();
    huge["w"] = json!(120);
    let mut book = super::draft();
    book["frames"][0] =
        json!({"version":1,"width":100,"height":100,"background":"#ffffff","layers":[r,huge]});
    let out = session(&[
        (0, json!({"load":book})),
        (1, json!("audit")),
        (1, json!("repairBounds")),
        (2, json!("repairBounds")),
        (2, json!("undo")),
        (3, json!("audit")),
    ]);
    assert_eq!(
        out[1]["boundsChanges"].as_array().map(Vec::len),
        Some(2),
        "{out:?}"
    );
    assert_eq!(out[1]["boundsChanges"][0]["to"], 0);
    assert_eq!(out[1]["boundsChanges"][1]["to"], 80);
    assert_eq!(out[2]["after"]["counts"]["bounds"], 1);
    assert_eq!(out[3]["fixed"], 0);
    assert_eq!(out[5]["counts"]["bounds"], 2);
}

#[test]
fn bounds_batch_limit_skips_unsafe_moves() {
    let mut book = super::draft();
    let mut layers = vec![json!({"kind":"rect","x":-10,"y":0,"w":30,"h":30,"color":"#112233"}); 35];
    layers[0]["hidden"] = json!(true);
    layers[1]["style"] = json!({"rotation":15});
    layers[2]["link"] = json!(["color", "Accent"]);
    layers[34]["y"] = json!(-4);
    book["frames"][0] =
        json!({"version":1,"width":200,"height":200,"background":"#ffffff","layers":layers});
    let r = session(&[
        (0, json!({"load":book})),
        (1, json!("repairBounds")),
        (1, json!("repairBounds")),
        (2, json!("repairBounds")),
    ]);
    assert_eq!(r[1]["fixed"], 31, "{r:?}");
    assert_eq!(r[1]["after"]["boundsChanges"][0]["index"], 34);
    assert!(r[2]["error"].is_string());
    assert_eq!(r[3]["fixed"], 2);
    assert_eq!(r[3]["after"]["counts"]["bounds"], 2);
}

#[test]
fn safe_repair_previews_commits_once_and_is_idempotent() {
    let mut book = super::draft();
    book["frames"][0] = json!({"version":1,"width":200,"height":200,"background":"#ffffff","layers":[
        {"kind":"rect","x":-10,"y":-5,"w":30,"h":30,"color":"#112233"},
        {"kind":"text","x":10,"y":100,"w":100,"h":20,"color":"#eeeeee","text":"Faint"}]});
    let r = session(&[
        (0, json!({"load":book})),
        (1, json!("snapshot")),
        (1, json!("previewRepair")),
        (1, json!("snapshot")),
        (0, json!("repairSafe")),
        (1, json!("repairSafe")),
        (2, json!("repairSafe")),
        (2, json!("undo")),
        (3, json!("snapshot")),
    ]);
    assert_eq!(r[1], r[3]);
    assert_eq!(r[2]["revision"], 1);
    assert_eq!(r[2]["changes"].as_array().map(Vec::len), Some(3), "{r:?}");
    assert_eq!(
        r[2]["before"]["counts"],
        json!({"bounds":1,"contrast":1,"small":0})
    );
    assert_eq!(
        r[2]["after"]["counts"],
        json!({"bounds":0,"contrast":0,"small":0})
    );
    assert!(r[4]["error"].is_string());
    assert_eq!(r[5]["revision"], 2);
    assert_eq!(r[5]["changes"], r[2]["changes"]);
    assert_eq!(r[6]["revision"], 2);
    assert_eq!(r[6]["changes"], json!([]));
    assert_eq!(r[6]["rounds"], 0);
    assert_eq!(r[8]["project"], r[1]["project"]);
}

#[test]
fn safe_repair_rejects_moves_that_hurt_text() {
    // Moving the panel either covers the text (contrast) or half covers it (unknown).
    for x in [15, 30] {
        let mut book = super::draft();
        book["frames"][0] = json!({"version":1,"width":100,"height":100,"background":"#ffffff","layers":[
            {"kind":"rect","x":-30,"y":0,"w":40,"h":40,"color":"#000000"},
            {"kind":"text","x":x,"y":10,"w":20,"h":20,"color":"#000000","text":"A"}]});
        let r = session(&[(0, json!({"load":book})), (1, json!("repairSafe"))]);
        assert_eq!(r[1]["changes"], json!([]), "{x} {r:?}");
        assert_eq!(r[1]["revision"], 1);
        assert_eq!(r[1]["before"], r[1]["after"]);
    }
}

#[test]
fn safe_repair_caps_fields_without_splitting_a_layer() {
    let mut book = super::draft();
    let mut layers =
        vec![json!({"kind":"rect","x":-10,"y":-10,"w":30,"h":30,"color":"#112233"}); 20];
    layers[0]["y"] = json!(0);
    book["frames"][0] =
        json!({"version":1,"width":200,"height":200,"background":"#ffffff","layers":layers});
    let r = session(&[(0, json!({"load":book})), (1, json!("repairSafe"))]);
    assert_eq!(r[1]["changes"].as_array().map(Vec::len), Some(31), "{r:?}");
    assert_eq!(r[1]["after"]["counts"]["bounds"], 4);
}

#[test]
fn safe_repair_cannot_trade_one_readable_label_for_another() {
    let mut book = super::draft();
    book["frames"][0] = json!({"version":1,"width":120,"height":60,"background":"#ffffff","layers":[
        {"kind":"rect","x":90,"y":0,"w":70,"h":40,"color":"#000000"},
        {"kind":"text","x":55,"y":10,"w":12,"h":20,"color":"#000000","text":"A","link":["color","Ink"]},
        {"kind":"text","x":70,"y":10,"w":12,"h":20,"color":"#ffffff","text":"B","link":["color","Brand"]}]});
    let r = session(&[(0, json!({"load":book})), (1, json!("previewRepair"))]);
    assert_eq!(r[1]["changes"], json!([]), "{r:?}");
}
