use crate::api::Session;
use serde_json::{Value, json};

fn session() -> Session {
    let mut fonts = crate::text::Fonts::new(false);
    fonts.add(include_bytes!("../../assets/fonts/Inter.ttf").to_vec());
    Session::blank(fonts)
}

/// Checks that find something in a frame with these children, with the layer each names.
fn found(frame: Value, children: Value) -> Vec<(String, String)> {
    let mut s = session();
    let mut given = json!({"type": "FRAME", "name": "Screen", "width": 400, "height": 400, "children": children});
    given.as_object_mut().unwrap().extend(frame.as_object().unwrap().clone());
    s.call("create_node", &given).unwrap();
    let out = s.call("inspect_design", &json!({})).unwrap();
    let text = |v: &Value| v.as_str().unwrap().to_owned();
    out["problems"].as_array().unwrap().iter().map(|p| (text(&p["check"]), text(&p["layer"]))).collect()
}

fn has(list: &[(String, String)], check: &str, layer: &str) -> bool {
    list.iter().any(|(c, l)| c == check && l == layer)
}

#[test]
fn a_clean_design_has_no_problems() {
    let list = found(
        json!({"layoutMode": "VERTICAL", "padding": 24, "itemSpacing": 12}),
        json!([
            {"type": "TEXT", "characters": "Heading", "fontSize": 24, "fills": "#111111"},
            {"type": "FRAME", "name": "Button", "layoutMode": "HORIZONTAL", "padding": 16, "fills": "#1144CC",
                "children": [{"type": "TEXT", "characters": "Continue", "fontSize": 16, "fills": "#FFFFFF"}]},
        ]),
    );
    assert_eq!(list, []);
}

#[test]
fn each_mistake_is_found() {
    let list = found(
        json!({}),
        json!([
            {"type": "TEXT", "name": "cut", "characters": "This text is much longer than its box", "width": 40, "height": 14, "x": 10, "y": 10},
            {"type": "TEXT", "name": "below", "characters": "Hidden words", "x": 10, "y": 100, "fontSize": 20},
            {"type": "RECTANGLE", "name": "cover", "x": 0, "y": 90, "width": 200, "height": 50},
            {"type": "TEXT", "name": "faint", "characters": "Pale", "x": 10, "y": 200, "fills": "#E0E0E0"},
            {"type": "RECTANGLE", "name": "gone", "x": 900, "y": 0},
            {"type": "RECTANGLE", "name": "picture", "x": 10, "y": 250, "fills": [{"type": "IMAGE", "image": "00ff"}]},
            {"type": "TEXT", "name": "font", "characters": "Font", "x": 200, "y": 200, "fontFamily": "Nowhere Sans"},
            {"type": "FRAME", "name": "nothing", "x": 300, "y": 300, "width": 20, "height": 20},
        ]),
    );
    for (check, layer) in [
        ("text-cut", "cut"),
        ("covered-text", "below"),
        ("contrast", "faint"),
        ("outside", "gone"),
        ("missing-image", "picture"),
        ("missing-font", "font"),
        ("unneeded", "nothing"),
    ] {
        assert!(has(&list, check, layer), "{check} {layer}: {list:?}");
    }
}

#[test]
fn slips_in_a_row_come_with_a_fix() {
    let mut s = session();
    let boxes: Vec<Value> = [(10, 10.0), (120, 10.0), (231, 11.5), (340, 10.0)]
        .iter()
        .enumerate()
        .map(|(i, (x, y))| json!({"type": "RECTANGLE", "name": format!("b{i}"), "x": x, "y": y, "width": 100, "height": 50}))
        .collect();
    let frame = s.call("create_node", &json!({"type": "FRAME", "width": 500, "height": 100, "children": boxes})).unwrap();
    let checks = json!({"id": frame["id"], "checks": ["misaligned", "uneven-gap"]});
    let out = s.call("inspect_design", &checks).unwrap();
    assert_eq!(out["total"], 2, "{out}");
    for problem in out["problems"].as_array().unwrap() {
        s.call(problem["fix"]["name"].as_str().unwrap(), &problem["fix"]["args"]).unwrap();
    }
    assert_eq!(s.call("inspect_design", &checks).unwrap()["total"], 0);
}

#[test]
fn a_narrow_width_shows_what_does_not_adapt() {
    let mut s = session();
    let words = json!({"type": "TEXT", "characters": "A line of words that needs its width", "fontSize": 20});
    let fixed = json!({"type": "FRAME", "name": "Rigid", "width": 390, "height": 100, "children": [words]});
    let id = s.call("create_node", &fixed).unwrap()["id"].clone();
    let out = s.call("inspect_design", &json!({"id": id, "checks": ["responsive"]})).unwrap();
    assert!(out["total"].as_u64() > Some(0), "{out}");
    s.call("set_auto_layout", &json!({"id": id, "layoutMode": "VERTICAL"})).unwrap();
    let child = s.call("get_node", &json!({"id": id, "depth": 1})).unwrap()["children"][0]["id"].clone();
    s.call("update_node", &json!({"id": child, "set": {"layoutSizingHorizontal": "FILL"}})).unwrap();
    s.call("update_node", &json!({"id": id, "set": {"layoutSizingVertical": "HUG"}})).unwrap();
    let out = s.call("inspect_design", &json!({"id": id, "checks": ["responsive"]})).unwrap();
    assert_eq!(out["total"], 0, "{out}");
}

#[test]
fn colors_near_a_shared_one_are_pointed_out() {
    let mut s = session();
    s.call("create_style", &json!({"type": "FILL", "name": "Brand", "fills": "#3366FF"})).unwrap();
    let near = s.call("create_node", &json!({"type": "RECTANGLE", "fills": "#3367FE"})).unwrap();
    s.call("create_node", &json!({"type": "RECTANGLE", "fills": "#20AA44"})).unwrap();
    let out = s.call("inspect_design", &json!({"checks": ["off-style"]})).unwrap();
    assert_eq!((out["total"].clone(), out["problems"][0]["id"].clone()), (json!(1), near["id"].clone()));
    let fix = &out["problems"][0]["fix"];
    s.call(fix["name"].as_str().unwrap(), &fix["args"]).unwrap();
    assert_eq!(s.call("get_node", &json!({"id": near["id"]})).unwrap()["fills"][0]["color"], "#3366FF");
}
