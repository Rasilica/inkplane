use inkplane::Editor;
use serde_json::{Value, json};

fn sheet(widths: &[i32], width: u32) -> Value {
    let layers: Vec<_> = widths
        .iter()
        .map(|w| json!({"kind":"rect","x":0,"y":0,"w":w,"h":100,"color":"#312810"}))
        .collect();
    json!({"version":1,"width":width,"height":480,"background":"#FFFFFF","layers":layers})
}

fn open(doc: Value) -> Editor {
    let mut e = Editor::default();
    assert!(send(&mut e, json!({"open":doc})));
    e
}

fn send(e: &mut Editor, msg: Value) -> bool {
    e.apply(&msg.to_string()).is_ok()
}

fn saved(e: &Editor) -> Value {
    serde_json::to_value(e.document()).unwrap()
}

fn at(e: &Editor, key: &str) -> Vec<i64> {
    let doc = saved(e);
    let layers = doc["layers"].as_array().unwrap();
    layers.iter().map(|l| l[key].as_i64().unwrap()).collect()
}

#[test]
fn justify_reflows_with_undo_redo_and_reopen() {
    let mut e = open(sheet(&[100, 100], 300));
    let original = e.document().clone();
    let layout = json!({"layout":{"axis":"row","gap":10,"padding":10,"justify":"center"}});
    assert!(send(&mut e, layout));
    assert_eq!(at(&e, "x"), [45, 155]);
    assert!(send(&mut e, json!({"paper":[400,480,"#FFFFFF"]})));
    assert_eq!(at(&e, "x"), [95, 205]);
    assert!(send(&mut e, json!("undo")));
    assert_eq!(at(&e, "x"), [45, 155]);
    assert!(send(&mut e, json!("redo")));
    assert_eq!(at(&e, "x"), [95, 205]);
    let reopened = open(saved(&e));
    assert_eq!(reopened.document(), e.document());
    assert!(send(&mut e, json!("undo")));
    assert!(send(&mut e, json!("undo")));
    assert_eq!(e.document(), &original);
}

#[test]
fn justify_and_line_gap_apply_per_wrapped_line() {
    let mut e = open(sheet(&[100, 100, 100], 240));
    let mut layout = json!({"axis":"row","wrap":true,"gap":10,"padding":10,"justify":"end"});
    assert!(send(&mut e, json!({"layout":layout})));
    assert_eq!(at(&e, "x"), [20, 130, 130]);
    assert_eq!(at(&e, "y"), [10, 10, 120]);
    layout["lineGap"] = json!(3);
    assert!(send(&mut e, json!({"layout":layout})));
    assert_eq!(at(&e, "y"), [10, 10, 113]);
    layout["spread"] = json!(true);
    assert!(send(&mut e, json!({"layout":layout})));
    assert_eq!(at(&e, "x"), [10, 130, 10]);
}

#[test]
fn column_group_uses_inner_gap_and_align_even_when_hugging() {
    let mut e = open(sheet(&[100, 60], 640));
    assert!(send(&mut e, json!({"group":[0,1]})));
    let mut layout = json!({"axis":"column","inner":"column","hug":true,"gap":10,"padding":10,
        "innerGap":4,"innerAlign":"end","justify":"end"});
    assert!(send(&mut e, json!({"layout":layout})));
    assert_eq!(at(&e, "x"), [10, 50]);
    assert_eq!(at(&e, "y"), [10, 114]);
    assert_eq!(
        (saved(&e)["width"].clone(), saved(&e)["height"].clone()),
        (json!(120), json!(224))
    );
    layout["innerAlign"] = json!("center");
    assert!(send(&mut e, json!({"layout":layout})));
    assert_eq!(at(&e, "x"), [10, 30]);
    assert_eq!(open(saved(&e)).document(), e.document());
}

#[test]
fn column_justify_end_and_row_group_center() {
    let mut e = open(sheet(&[100, 60], 640));
    let layout = json!({"layout":{"axis":"column","gap":10,"padding":10,"justify":"end"}});
    assert!(send(&mut e, layout));
    assert_eq!(at(&e, "y"), [260, 370]);

    let mut doc = sheet(&[100, 60], 640);
    doc["layers"][1]["h"] = json!(40);
    let mut e = open(doc);
    assert!(send(&mut e, json!({"group":[0,1]})));
    let layout =
        json!({"layout":{"axis":"row","inner":"row","gap":10,"padding":10,"innerAlign":"center"}});
    assert!(send(&mut e, layout));
    assert_eq!(at(&e, "y"), [10, 40]);
}

#[test]
fn invalid_values_are_rejected_and_defaults_stay_unwritten() {
    let mut e = open(sheet(&[100, 100], 640));
    let base = json!({"axis":"row","gap":10,"padding":10});
    assert!(send(&mut e, json!({"layout":base})));
    let keys = saved(&e)["layout"].as_object().unwrap().clone();
    for key in ["innerGap", "innerAlign", "lineGap", "justify"] {
        assert!(!keys.contains_key(key), "{key}");
    }
    let before = e.document().clone();
    for (key, value) in [
        ("innerGap", json!(4097)),
        ("innerGap", json!(-1)),
        ("lineGap", json!(4097)),
        ("innerAlign", json!("middle")),
        ("justify", json!("between")),
        ("inner_gap", json!(1)),
    ] {
        let mut bad = base.clone();
        bad[key] = value;
        assert!(!send(&mut e, json!({"layout":bad})), "{key}");
        assert_eq!(e.document(), &before);
    }
}
