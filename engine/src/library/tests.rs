use crate::{
    api::{Session, session_for_tests as session},
    fig::{self, Contents},
    id::Id,
    text::Fonts,
};
use serde_json::{Value, json};
use std::sync::Arc;

fn call(s: &mut Session, name: &str, args: Value) -> Value {
    s.call(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn id(v: &Value) -> String {
    v["id"].as_str().or(v["ids"][0].as_str()).unwrap_or_else(|| panic!("no id in {v}")).to_owned()
}

fn saved(s: &mut Session) -> Vec<u8> {
    let mut out = Vec::new();
    let origin = s.ed.origin.clone();
    origin.save(&mut s.ed.doc, None, Contents::Everything, &mut out).unwrap();
    out
}

/// Open the present state of `from` as the library `name` of `s`.
fn connect(s: &mut Session, name: &str, from: &mut Session) {
    let opened = fig::open(Arc::new(saved(from))).unwrap();
    s.ed.libraries.add(name, Session::new(opened, Fonts::new(false))).unwrap();
}

fn reopened(s: &mut Session) -> Session {
    Session::new(fig::open(Arc::new(saved(s))).unwrap(), Fonts::new(false))
}

struct Kit {
    s: Session,
    /// Set with the variants Default and Hover.
    button: String,
    hover: String,
    icon: String,
    brand: String,
}

/// A design system: a color with two modes, an icon, and a button set that uses both.
fn kit() -> Kit {
    let mut s = session();
    let colors = id(&call(&mut s, "create_collection", json!({"name": "Colors", "modes": ["Light", "Dark"]})));
    let brand = id(&call(&mut s, "create_variable", json!({"collection": colors, "name": "brand", "type": "COLOR", "values": {"Light": "#3355EE", "Dark": "#99AAFF"}})));
    let icon = id(&call(&mut s, "create_node", json!({
        "type": "COMPONENT", "name": "Icon", "width": 16, "height": 16,
        "children": [{"type": "ELLIPSE", "name": "Dot", "width": 16, "height": 16, "fills": "#112233"}],
    })));
    let mut variants = Vec::new();
    for name in ["Button/Default", "Button/Hover"] {
        let one = id(&call(&mut s, "create_node", json!({
            "type": "COMPONENT", "name": name, "layoutMode": "HORIZONTAL", "padding": 10, "itemSpacing": 4,
            "fills": [{"type": "SOLID", "color": "#3355EE", "variable": brand}],
            "children": [{"type": "TEXT", "name": "Label", "characters": "확인", "fontSize": 14, "fills": "#FFFFFF"}],
        })));
        call(&mut s, "create_instance", json!({"component": icon, "parent": one}));
        variants.push(one);
    }
    let button = id(&call(&mut s, "combine_variants", json!({"ids": variants})));
    let label = child(&mut s, &variants[0], "Label")["id"].clone();
    call(&mut s, "expose_property", json!({"id": label, "property": "characters", "name": "Text"}));
    Kit { s, button, hover: variants.remove(1), icon, brand }
}

fn child(s: &mut Session, id: &str, name: &str) -> Value {
    let found = call(s, "query_nodes", json!({"in": id, "name": name, "insideInstances": true, "full": true}));
    found["nodes"][0].clone()
}

/// A document with a button whose label says something else, and what it was made of.
fn user(kit: &mut Kit) -> (Session, String) {
    let mut s = session();
    // Ids of the library mean other layers here.
    for _ in 0..30 {
        call(&mut s, "create_node", json!({"type": "RECTANGLE"}));
    }
    connect(&mut s, "kit", &mut kit.s);
    let copy = id(&call(&mut s, "create_instance", json!({"library": "kit", "component": kit.button, "x": 300, "y": 20})));
    let label = child(&mut s, &copy, "Label")["id"].clone();
    call(&mut s, "update_node", json!({"id": label, "set": {"characters": "저장하기"}}));
    (s, copy)
}

fn picture(s: &mut Session, id: &str) -> Value {
    call(s, "render_node", json!({"id": id}))["data"].clone()
}

#[test]
fn an_instance_of_a_library_brings_everything_it_needs_once() {
    let mut kit = kit();
    let (mut s, copy) = user(&mut kit);
    let count = s.ed.doc.len();
    let second = id(&call(&mut s, "create_instance", json!({"library": "kit", "component": kit.button, "x": 500, "y": 20})));
    assert_eq!(s.ed.doc.len(), count + 1, "the component is here already");
    let original = id(&call(&mut kit.s, "create_instance", json!({"component": kit.button})));
    assert_eq!(picture(&mut s, &second), picture(&mut kit.s, &original));

    let components = call(&mut s, "get_components", json!({}))["components"].clone();
    let names: Vec<_> = components.as_array().unwrap().iter().map(|c| (c["name"].as_str().unwrap(), c["library"].as_str().unwrap())).collect();
    assert_eq!(names.len(), 2, "{components}");
    assert!(names.contains(&("Icon", "kit")) && names.contains(&("Button", "kit")), "{components}");
    let modes = call(&mut s, "get_variables", json!({}))["collections"][0].clone();
    assert_eq!(modes["modes"].as_array().map(Vec::len), Some(2));
    assert_eq!(modes["variables"][0]["values"], json!({"Light": "#3355EE", "Dark": "#99AAFF"}), "{modes}");
    assert_eq!(child(&mut s, &copy, "Label")["characters"], "저장하기");
    s.ed.doc.verify().unwrap();
}

#[test]
fn a_changed_library_reaches_instances_and_keeps_what_they_changed() {
    let mut kit = kit();
    let (mut s, copy) = user(&mut kit);
    let was = call(&mut s, "get_node", json!({"id": copy}));
    assert_eq!(call(&mut s, "get_libraries", json!({}))["libraries"][0]["outdated"], json!([]));

    // The library gets another color, more padding, another icon and a new layer.
    call(&mut kit.s, "set_variable", json!({"id": kit.brand, "value": "#00AA55"}));
    let first = call(&mut kit.s, "get_node", json!({"id": kit.button, "depth": 1}))["children"][0]["id"].clone();
    call(&mut kit.s, "update_node", json!({"id": first, "set": {"padding": 20}}));
    call(&mut kit.s, "create_node", json!({"type": "RECTANGLE", "name": "Badge", "parent": first, "index": 0, "width": 8, "height": 8}));
    let dot = child(&mut kit.s, &kit.icon.clone(), "Dot")["id"].clone();
    call(&mut kit.s, "update_node", json!({"id": dot, "set": {"fills": "#FF0000"}}));
    connect(&mut s, "kit", &mut kit.s);

    let state = call(&mut s, "get_libraries", json!({}))["libraries"][0].clone();
    assert_eq!(state["outdated"].as_array().map(Vec::len), Some(3), "{state}");
    let before = s.ed.doc.undo_depth();
    let done = call(&mut s, "update_library", json!({"library": "kit"}));
    assert_eq!(done["updated"].as_array().map(Vec::len), Some(3), "{done}");
    assert_eq!(s.ed.doc.undo_depth(), before + 1);
    s.ed.doc.verify().unwrap();

    assert_eq!(child(&mut s, &copy, "Label")["characters"], "저장하기");
    assert!(child(&mut s, &copy, "Dot")["fills"].to_string().contains("#FF0000"));
    assert_eq!(child(&mut s, &copy, "Badge")["width"], 8.0);
    let now = call(&mut s, "get_node", json!({"id": copy}));
    assert_eq!(now["height"].as_f64().unwrap(), was["height"].as_f64().unwrap() + 20.0, "it hugs its content");
    assert!(now["fills"].to_string().contains("#00AA55"), "{}", now["fills"]);
    // An instance made in the library with the same label looks the same.
    let original = id(&call(&mut kit.s, "create_instance", json!({"component": first})));
    let label = child(&mut kit.s, &original, "Label")["id"].clone();
    call(&mut kit.s, "update_node", json!({"id": label, "set": {"characters": "저장하기"}}));
    assert_eq!(picture(&mut s, &copy), picture(&mut kit.s, &original));

    assert_eq!(call(&mut s, "get_libraries", json!({}))["libraries"][0]["outdated"], json!([]));
    call(&mut s, "undo", json!({}));
    assert_eq!(call(&mut s, "get_node", json!({"id": copy})), was);
}

#[test]
fn links_to_the_library_survive_saving_and_pasting() {
    let mut kit = kit();
    let (mut s, copy) = user(&mut kit);
    let mut again = reopened(&mut s);
    assert_eq!(child(&mut again, &copy, "Label")["characters"], "저장하기");
    connect(&mut again, "kit", &mut kit.s);
    let state = call(&mut again, "get_libraries", json!({}))["libraries"][0].clone();
    assert_eq!((state["components"].as_u64(), &state["outdated"], &state["missing"]), (Some(2), &json!([]), &json!([])), "{state}");

    // Pasted into a third document the instance is still one of the library.
    let html = call(&mut again, "copy_nodes", json!({"id": copy}))["html"].clone();
    let mut third = session();
    for _ in 0..50 {
        call(&mut third, "create_node", json!({"type": "RECTANGLE"}));
    }
    connect(&mut third, "kit", &mut kit.s);
    let pasted = id(&call(&mut third, "paste_nodes", json!({"html": html})));
    assert_eq!(child(&mut third, &pasted, "Label")["characters"], "저장하기");
    let count = third.ed.doc.len();
    call(&mut third, "create_instance", json!({"library": "kit", "component": kit.hover}));
    assert_eq!(third.ed.doc.len(), count + 1);
    assert_eq!(call(&mut third, "get_libraries", json!({}))["libraries"][0]["outdated"], json!([]));
    let again = id(&call(&mut third, "paste_nodes", json!({"html": html})));
    assert_eq!(third.ed.doc.len(), count + 2, "its component is known by its library");
    assert_eq!(picture(&mut third, &again), picture(&mut s, &copy));
}

#[test]
fn what_the_library_dropped_stays_while_it_is_used() {
    let mut kit = kit();
    let (mut s, copy) = user(&mut kit);
    let hover = id(&call(&mut s, "create_instance", json!({"library": "kit", "component": kit.hover, "x": 600})));
    let main = call(&mut s, "get_node", json!({"id": hover}))["mainComponent"].clone();
    call(&mut kit.s, "delete_node", json!({"id": kit.hover}));
    connect(&mut s, "kit", &mut kit.s);
    call(&mut s, "update_library", json!({"library": "kit"}));
    assert_eq!(call(&mut s, "get_node", json!({"id": hover}))["mainComponent"], main);
    assert_eq!(child(&mut s, &hover, "Label")["characters"], "확인");

    // Without an instance the variant goes with the next update.
    call(&mut s, "delete_node", json!({"id": hover}));
    call(&mut kit.s, "update_node", json!({"id": kit.button, "set": {"name": "Action"}}));
    connect(&mut s, "kit", &mut kit.s);
    call(&mut s, "update_library", json!({"library": "kit"}));
    assert!(s.call("get_node", &json!({"id": main["id"].as_str().or(main.as_str())})).is_err());

    // A component that is gone altogether is reported and left alone.
    call(&mut kit.s, "delete_node", json!({"id": kit.button}));
    connect(&mut s, "kit", &mut kit.s);
    let done = call(&mut s, "update_library", json!({"library": "kit"}));
    assert!(done["missing"].to_string().contains("Action"), "{done}");
    assert_eq!(child(&mut s, &copy, "Label")["characters"], "저장하기");
    s.ed.doc.verify().unwrap();
}

#[test]
fn a_renamed_library_can_take_over() {
    let mut kit = kit();
    let (mut s, copy) = user(&mut kit);
    connect(&mut s, "kit 2", &mut kit.s);
    call(&mut s, "update_library", json!({"library": "kit 2", "from": "kit"}));
    let libraries = call(&mut s, "get_libraries", json!({}))["libraries"].clone();
    let used = |name: &str| libraries.as_array().unwrap().iter().find(|l| l["name"] == name).unwrap()["components"].as_u64();
    assert_eq!((used("kit"), used("kit 2")), (Some(0), Some(2)), "{libraries}");
    assert_eq!(child(&mut s, &copy, "Label")["characters"], "저장하기");
}

#[test]
fn a_component_that_became_a_variant_is_followed() {
    let mut lib = session();
    let made = |s: &mut Session, name: &str| id(&call(s, "create_node", json!({"type": "COMPONENT", "name": name, "width": 40, "height": 20, "fills": "#AA0000"})));
    let one = made(&mut lib, "Tag/A");
    let mut s = session();
    connect(&mut s, "tags", &mut lib);
    let copy = id(&call(&mut s, "create_instance", json!({"library": "tags", "component": one})));
    let two = made(&mut lib, "Tag/B");
    let set = id(&call(&mut lib, "combine_variants", json!({"ids": [one, two]})));
    call(&mut lib, "update_node", json!({"id": one, "set": {"fills": "#00BB00"}}));
    connect(&mut s, "tags", &mut lib);
    call(&mut s, "update_library", json!({"library": "tags"}));
    assert!(call(&mut s, "get_node", json!({"id": copy}))["fills"].to_string().contains("#00BB00"));
    let components = call(&mut s, "get_components", json!({}))["components"].clone();
    assert_eq!((components.as_array().map(Vec::len), components[0]["variants"].as_array().map(Vec::len)), (Some(1), Some(2)), "{components}");
    assert_eq!(call(&mut s, "get_libraries", json!({}))["libraries"][0]["outdated"], json!([]));
    drop(set);
}

#[test]
fn styles_and_pictures_come_along() {
    let mut lib = session();
    let png = crate::export::raster::encode_png(&image::RgbaImage::from_pixel(4, 4, image::Rgba([200, 10, 10, 255])), &crate::export::raster::Space::default()).unwrap();
    let hash = lib.take_image(&png).unwrap().0;
    let title = id(&call(&mut lib, "create_style", json!({"type": "TEXT", "name": "Title", "fontSize": 30})));
    let photo = id(&call(&mut lib, "create_node", json!({"type": "COMPONENT", "name": "Photo", "width": 40, "height": 40, "fills": [{"type": "IMAGE", "image": hash, "scaleMode": "FILL"}]})));
    let mut s = session();
    connect(&mut s, "shots", &mut lib);
    let seen = call(&mut s, "get_styles", json!({"library": "shots"}))["styles"].clone();
    assert_eq!(seen[0]["name"], "Title");
    let own = id(&call(&mut s, "import_from_library", json!({"library": "shots", "ids": [title]})));
    let text = id(&call(&mut s, "create_node", json!({"type": "TEXT", "characters": "제목"})));
    call(&mut s, "update_node", json!({"id": text, "set": {"textStyle": own}}));
    assert_eq!(call(&mut s, "get_node", json!({"id": text}))["fontSize"], 30.0);
    call(&mut lib, "update_node", json!({"id": title, "set": {"fontSize": 44}}));
    let copy = id(&call(&mut s, "create_instance", json!({"library": "shots", "component": photo})));
    assert_eq!(picture(&mut s, &copy), call(&mut s, "render_node", json!({"library": "shots", "id": photo}))["data"]);
    connect(&mut s, "shots", &mut lib);
    call(&mut s, "update_library", json!({"library": "shots"}));
    assert_eq!(call(&mut s, "get_node", json!({"id": text}))["fontSize"], 44.0);
    // The library itself never changes.
    assert!(s.call("import_from_library", &json!({"library": "other", "ids": [title]})).unwrap_err().contains("shots"));
    assert!(s.call("import_from_library", &json!({"library": "shots", "ids": ["0:1"]})).is_err());
}

#[test]
fn a_transaction_can_use_a_library() {
    let mut kit = kit();
    let mut s = session();
    connect(&mut s, "kit", &mut kit.s);
    let done = call(&mut s, "apply_transaction", json!({"commands": [
        {"name": "create_node", "args": {"type": "FRAME", "name": "Card", "width": 300, "height": 200, "ref": "card"}},
        {"name": "create_instance", "args": {"library": "kit", "component": kit.button, "parent": "$card", "x": 20, "y": 20}},
    ]}));
    assert_eq!(done["applied"], true, "{done}");
    assert_eq!(call(&mut s, "get_libraries", json!({}))["libraries"][0]["components"], 2);
}

#[test]
fn a_copy_lies_as_it_was_stored() {
    // Files of other programs hold places this layout would not choose.
    let mut kit = kit();
    let label: Id = id(&child(&mut kit.s, &kit.hover, "Label")).parse().unwrap();
    let moved = kit.s.ed.doc.get(label).unwrap().transform.0[5] + 3.0;
    kit.s.ed.doc.update(label, |n| n.transform.0[5] = moved).unwrap();
    let main: Id = kit.hover.parse().unwrap();
    let place = |s: &mut Session, id: Id| {
        let below = s.ed.doc.subtree(id);
        below.iter().find_map(|id| s.ed.doc.get(*id).filter(|n| *n.name == *"Label").map(|n| n.transform.0[5])).unwrap()
    };

    let mut s = session();
    connect(&mut s, "kit", &mut kit.s);
    let set = call(&mut s, "import_from_library", json!({"library": "kit", "ids": [kit.hover]}));
    let copy: Id = id(&set).parse().unwrap();
    assert_eq!(place(&mut s, copy), moved);

    let again: Id = id(&call(&mut kit.s, "duplicate_node", json!({"id": kit.hover}))).parse().unwrap();
    assert_ne!(again, main);
    assert_eq!(place(&mut kit.s, again), moved);

    let html = call(&mut kit.s, "copy_nodes", json!({"id": kit.hover}))["html"].clone();
    let mut other = session();
    let pasted: Id = id(&call(&mut other, "paste_nodes", json!({"html": html}))).parse().unwrap();
    let main = other.ed.doc.get(pasted).unwrap().instance().map_or(pasted, |i| i.main);
    assert_eq!(place(&mut other, main), moved);
}
