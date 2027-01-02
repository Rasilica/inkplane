use super::Desk;
use crate::{api::Session, fig, text::Fonts};
use serde_json::{Value, json};
use std::{io::Cursor, sync::Arc};

fn blank() -> Desk {
    let mut fonts = Fonts::new(false);
    fonts.add(include_bytes!("../../assets/fonts/Inter.ttf").to_vec());
    Desk::new(Session::blank(fonts))
}

/// A copy of the document in an engine of its own, ready for a script.
fn copy(desk: &mut Desk) -> Desk {
    let lent = desk.script_step("lend", b"").unwrap();
    let ed = &mut desk.session.ed;
    let file = ed.origin.clone().save(&mut ed.doc, None, fig::Contents::Everything, Cursor::new(Vec::new())).unwrap().into_inner();
    let mut out = Desk::new(Session::new(fig::open(Arc::new(file)).unwrap(), desk.fonts()));
    out.script_step("begin", &lent).unwrap();
    out
}

fn bring(desk: &mut Desk, copy: &mut Desk, label: &str) -> usize {
    let changes = copy.script_step("changes", b"").unwrap();
    let out = desk.script_step("take", &[label.as_bytes(), b"\n", &changes].concat()).unwrap();
    serde_json::from_slice::<Value>(&out).unwrap()["changed"].as_u64().unwrap() as usize
}

fn made(desk: &mut Desk, args: Value) -> String {
    desk.ask("create_node", &args).unwrap()["id"].as_str().unwrap().to_owned()
}

fn seen(desk: &mut Desk, id: &str) -> Value {
    let mut out = desk.ask("get_node", &json!({"id": id, "depth": 9})).unwrap();
    forget_origins(&mut out);
    out
}

/// Where a paint was in the file it was read from, which a copy has and a new layer has not.
fn forget_origins(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            fields.remove("origin");
            fields.values_mut().for_each(forget_origins);
        }
        Value::Array(list) => list.iter_mut().for_each(forget_origins),
        _ => {}
    }
}

#[test]
fn what_a_script_changed_arrives_as_one_step() {
    let mut desk = blank();
    let card = made(&mut desk, json!({"type": "FRAME", "name": "Card", "layoutMode": "VERTICAL", "padding": 8, "children": [{"type": "TEXT", "characters": "Hi"}]}));
    let gone = made(&mut desk, json!({"type": "ELLIPSE", "width": 10, "height": 10}));
    let depth = desk.session.ed.doc.undo_depth();

    let mut work = copy(&mut desk);
    for n in 0..3 {
        made(&mut work, json!({"type": "TEXT", "parent": card, "characters": format!("Line {n}"), "fontSize": 20}));
    }
    work.ask("update_node", &json!({"id": card, "set": {"itemSpacing": 4, "fills": [{"type": "SOLID", "color": "#FF0000"}]}})).unwrap();
    work.ask("delete_node", &json!({"id": gone})).unwrap();

    assert_eq!(bring(&mut desk, &mut work, "Rows"), 5);
    assert_eq!(seen(&mut desk, &card), seen(&mut work, &card));
    assert!(desk.ask("get_node", &json!({"id": gone})).is_err());
    assert_eq!(desk.session.ed.doc.undo_depth(), depth + 1);
    assert_eq!(&*desk.session.ed.doc.last_step().unwrap().label, "Rows");

    desk.ask("undo", &Value::Null).unwrap();
    assert_eq!(seen(&mut desk, &card)["children"].as_array().unwrap().len(), 1);
    assert_eq!(seen(&mut desk, &gone)["type"], "ELLIPSE");
}

#[test]
fn work_done_meanwhile_stays() {
    let mut desk = blank();
    let one = made(&mut desk, json!({"type": "RECTANGLE", "name": "One", "width": 10, "height": 10}));
    let two = made(&mut desk, json!({"type": "RECTANGLE", "name": "Two", "width": 10, "height": 10}));
    let mut work = copy(&mut desk);
    let new = made(&mut work, json!({"type": "RECTANGLE", "name": "From the script"}));
    work.ask("update_node", &json!({"ids": [one, two], "set": {"opacity": 0.5}})).unwrap();

    let mine = made(&mut desk, json!({"type": "RECTANGLE", "name": "Mine"}));
    desk.ask("update_node", &json!({"id": one, "set": {"name": "Named meanwhile"}})).unwrap();
    desk.ask("delete_node", &json!({"id": two})).unwrap();

    assert_ne!(mine, new);
    assert_eq!(bring(&mut desk, &mut work, "Script"), 2);
    assert_eq!([&seen(&mut desk, &one)["name"], &seen(&mut desk, &one)["opacity"]], [&json!("Named meanwhile"), &json!(0.5)]);
    assert_eq!(seen(&mut desk, &mine)["name"], "Mine");
    assert_eq!(seen(&mut desk, &new)["name"], "From the script");
    assert!(desk.ask("get_node", &json!({"id": two})).is_err());
}

#[test]
fn pictures_and_outlines_come_along() {
    let mut desk = blank();
    let mut work = copy(&mut desk);
    let pixel = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
    let hash = work.ask("add_image", &json!({"data": pixel})).unwrap()["image"].clone();
    let shape = made(&mut work, json!({"type": "VECTOR", "svgPath": "M0 0L40 0L20 30Z", "fills": [{"type": "IMAGE", "image": hash, "scaleMode": "FILL"}]}));
    bring(&mut desk, &mut work, "Script");
    assert_eq!(seen(&mut desk, &shape), seen(&mut work, &shape));
    assert_eq!(desk.ask("get_vector", &json!({"id": shape})).unwrap(), work.ask("get_vector", &json!({"id": shape})).unwrap());
    assert!(desk.session.ed.origin.image(hash.as_str().unwrap()).is_some());
}

#[test]
fn nothing_changed_is_no_step_and_a_viewer_cannot_begin() {
    let mut desk = blank();
    let mut work = copy(&mut desk);
    made(&mut work, json!({"type": "RECTANGLE"}));
    work.ask("undo", &Value::Null).unwrap();
    assert_eq!(bring(&mut desk, &mut work, "Script"), 0);
    assert_eq!(desk.session.ed.doc.undo_depth(), 0);
    assert!(desk.script_step("changes", b"").unwrap_err().contains("no script"));
    assert!(desk.script_step("take", b"Script\n\x01\x02").is_err());
    desk.session.ed.doc.freeze(true);
    assert!(desk.script_step("lend", b"").unwrap_err().contains("only view"));
}

#[test]
fn a_script_learns_where_layers_are_and_keeps_its_own_data() {
    let mut desk = blank();
    let frame = made(&mut desk, json!({"type": "FRAME", "name": "Frame", "x": 100, "y": 50, "width": 200, "height": 200}));
    let box_ = made(&mut desk, json!({"type": "RECTANGLE", "name": "Box", "parent": frame, "x": 10, "y": 20, "width": 30, "height": 40, "effects": [{"type": "DROP_SHADOW", "color": "#000", "offset": {"x": 0, "y": 0}, "radius": 4}]}));
    let group = desk.ask("group", &json!({"ids": [box_]})).unwrap()["id"].as_str().unwrap().to_owned();
    desk.ask("update_node", &json!({"id": box_, "set": {"visible": false, "pluginData": {"a": "1", "space/b": "2"}}})).unwrap();
    assert_eq!(desk.ask("inside", &json!({"id": frame})).unwrap(), json!([[group, "GROUP", "Group", true]]));
    assert_eq!(desk.ask("inside", &json!({"id": group})).unwrap(), json!([[box_, "RECTANGLE", "Box", false]]));
    desk.ask("update_node", &json!({"id": box_, "set": {"visible": true}})).unwrap();
    let placed = desk.ask("placed", &json!({"id": box_})).unwrap();
    assert_eq!([&placed["world"], &placed["local"], &placed["box"]], [&json!([1.0, 0.0, 0.0, 1.0, 110.0, 70.0]), &json!([1.0, 0.0, 0.0, 1.0, 10.0, 20.0]), &json!([110, 70, 30, 40])]);
    assert!(placed["ink"][2].as_f64().unwrap() > 30.0);
    let styles = desk.ask("font_styles", &json!({"family": "Inter"})).unwrap();
    assert!(styles[0]["styles"].as_array().unwrap().contains(&json!("Bold")), "{styles}");
    assert!(!desk.ask("font_styles", &json!({})).unwrap().as_array().unwrap().is_empty());

    let paint = desk.ask("create_style", &json!({"type": "FILL", "name": "Brand", "fills": "#FF0000"})).unwrap()["id"].clone();
    desk.ask("update_node", &json!({"id": paint, "set": {"description": "For buttons"}})).unwrap();
    let again = &mut crate::api::tests_round::reopened(&mut desk.session);
    let node = |s: &mut Session, id: &Value| s.call("get_node", &json!({"id": id})).unwrap();
    assert_eq!(node(again, &paint)["description"], "For buttons");
    assert_eq!(node(again, &json!(box_))["pluginData"], json!({"a": "1", "space/b": "2"}));
    assert!(desk.ask("update_node", &json!({"id": box_, "set": {"pluginData": {"a": 1}}})).is_err());
}
