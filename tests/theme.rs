use inkplane::Editor;
use serde_json::{Value, json};

fn send(e: &mut Editor, msg: Value) -> bool {
    e.apply(&msg.to_string()).is_ok()
}

fn doc(e: &Editor) -> Value {
    serde_json::to_value(e.document()).unwrap()
}

fn rect(x: i32, color: &str) -> Value {
    json!({"kind":"rect","x":x,"y":10,"w":100,"h":40,"color":color})
}

fn sheet() -> Value {
    let mut ink = rect(10, "#111111");
    ink["link"] = json!(["color", "Ink"]);
    let mut hidden = ink.clone();
    hidden["x"] = json!(120);
    hidden["hidden"] = json!(true);
    let mut button = rect(10, "#222222");
    button["link"] = json!(["component", "Button"]);
    button["name"] = json!("OK");
    button["group"] = json!(1);
    let mut second = button.clone();
    second["x"] = json!(230);
    second["name"] = json!("Cancel");
    let plain = rect(340, "#111111");
    json!({"version":1,"width":640,"height":480,"background":"#FFFFFF",
        "layers":[ink,hidden,button,second,plain]})
}

fn color(name: &str, value: &str) -> Value {
    json!({"color":[name,value]})
}

fn component(name: &str, value: Value) -> Value {
    json!({"component":[name,value]})
}

#[test]
fn theme_updates_linked_layers_and_undoes_in_one_step() {
    let mut e = Editor::default();
    assert!(send(&mut e, json!({"open":sheet()})));
    let before = doc(&e);
    let mut source = rect(0, "#445566");
    source["w"] = json!(140);
    source["name"] = json!("Library button");
    assert!(send(
        &mut e,
        json!({"theme":[color("Ink", "#001122"), component("Button", source), color("Unused", "#000000")]})
    ));
    let mut expected = before.clone();
    for i in [0, 1] {
        expected["layers"][i]["color"] = json!("#001122");
    }
    for i in [2, 3] {
        expected["layers"][i]["color"] = json!("#445566");
        expected["layers"][i]["w"] = json!(140);
    }
    let after = doc(&e);
    assert_eq!(after, expected);
    assert!(send(&mut e, json!("undo")));
    assert_eq!(doc(&e), before);
    assert!(send(&mut e, json!("redo")));
    assert_eq!(doc(&e), after);
}

#[test]
fn bad_or_unchanged_themes_change_nothing() {
    let mut e = Editor::default();
    assert!(send(&mut e, json!({"open":sheet()})));
    let before = doc(&e);
    let ink = color("Ink", "#001122");
    let source = |key: &str, value: Value| {
        let mut l = rect(0, "#445566");
        l[key] = value;
        component("Unused", l)
    };
    for bad in [
        json!([]),
        json!(vec![ink.clone(); 129]),
        json!([ink, color("Ink", "#334455")]),
        json!([ink, color("U", "#000000"), color("U", "#000000")]),
        json!([ink, color(" ", "#000000")]),
        json!([ink, color("a\nb", "#000000")]),
        json!([ink, color(&"a".repeat(81), "#000000")]),
        json!([ink, color("Unused", "red")]),
        json!([ink, {"style":["S","#000000"]}]),
        json!([ink, {"color":["S","#000000"],"extra":1}]),
        json!([ink, source("style", json!({"opacity":101}))]),
        json!([ink, source("group", json!(1))]),
        json!([ink, source("link", json!(["component", "X"]))]),
        json!([color("Ink", "#111111")]),
        json!([color("Missing", "#001122")]),
    ] {
        assert!(!send(&mut e, json!({"theme":bad})), "{bad}");
        assert_eq!(doc(&e), before, "{bad}");
    }
    assert!(!send(&mut e, json!("undo")));
}

#[test]
fn reflows_layout_and_rolls_back_an_oversized_frame() {
    let mut e = Editor::default();
    let mut d = sheet();
    d["layers"] = json!([d["layers"][2], d["layers"][3]]);
    // A group moves as one layout unit, so stack the instances ungrouped.
    for layer in d["layers"].as_array_mut().unwrap() {
        layer.as_object_mut().unwrap().remove("group");
    }
    assert!(send(&mut e, json!({"open":d})));
    assert!(send(
        &mut e,
        json!({"layout":{"axis":"column","gap":5,"padding":10,"hug":true}})
    ));
    let before = doc(&e);
    let mut tall = rect(0, "#445566");
    tall["h"] = json!(3000);
    assert!(!send(
        &mut e,
        json!({"theme":[component("Button", tall.clone())]})
    ));
    assert_eq!(doc(&e), before);
    tall["h"] = json!(80);
    assert!(send(&mut e, json!({"theme":[component("Button", tall)]})));
    assert_eq!(doc(&e)["height"], 185);
    assert!(send(&mut e, json!("undo")));
    assert_eq!(doc(&e), before);
}
