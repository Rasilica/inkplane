use crate::{
    api::{Session, session_for_tests as session},
    doc::Document,
    fig,
    id::Id,
    kiwi::{Fields, Value as Record},
    node::*,
};
use rustc_hash::FxHashMap;
use serde_json::{Value, json};

fn call(s: &mut Session, name: &str, args: Value) -> Value {
    s.call(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn first(v: &Value) -> String {
    v["ids"][0].as_str().or(v["id"].as_str()).unwrap().to_owned()
}

/// A document with a button component, a color variable, a style and an instance that changes the label.
fn library() -> (Session, String) {
    let mut s = session();
    s.token = "one".into();
    let colors = call(&mut s, "create_collection", json!({"name": "Colors", "modes": ["Light", "Dark"]}))["id"].clone();
    let brand = call(&mut s, "create_variable", json!({"collection": colors, "name": "brand", "type": "COLOR", "values": {"Light": "#3355EE", "Dark": "#112244"}}))["id"].clone();
    let button = call(&mut s, "create_node", json!({
        "type": "COMPONENT", "name": "Button", "layoutMode": "HORIZONTAL", "padding": 10, "fills": [{"type": "SOLID", "color": "#3355EE", "variable": brand}],
        "children": [{"type": "TEXT", "name": "Label", "characters": "확인", "fontSize": 14, "fills": "#FFFFFF"}],
    }))["id"].clone();
    let instance = first(&call(&mut s, "create_instance", json!({"component": button, "x": 200, "y": 40})));
    let label = call(&mut s, "get_node", json!({"id": instance, "depth": 1}))["children"][0]["id"].clone();
    call(&mut s, "update_node", json!({"id": label, "set": {"characters": "저장하기"}}));
    (s, instance)
}

fn label(s: &mut Session, id: &str) -> Value {
    call(s, "get_node", json!({"id": id, "depth": 1}))["children"][0]["characters"].clone()
}

#[test]
fn an_instance_pasted_at_home_keeps_its_component() {
    let (mut s, instance) = library();
    let html = call(&mut s, "copy_nodes", json!({"id": instance}))["html"].clone();
    let count = s.ed.doc.len();
    let copy = first(&call(&mut s, "paste_nodes", json!({"html": html, "at": [500, 300]})));
    assert_eq!(s.ed.doc.len(), count + 1, "only the instance is new");
    let shown = call(&mut s, "get_node", json!({"id": copy}));
    assert_eq!(shown["mainComponent"], call(&mut s, "get_node", json!({"id": instance}))["mainComponent"]);
    assert_eq!(label(&mut s, &copy), "저장하기");
    let middle = shown["x"].as_f64().unwrap() + shown["width"].as_f64().unwrap() / 2.0;
    assert!((middle - 500.0).abs() <= 1.0, "{shown}");
    call(&mut s, "undo", json!({}));
    assert_eq!(s.ed.doc.len(), count);
}

#[test]
fn a_component_pasted_at_home_becomes_an_instance_until_it_is_gone() {
    let (mut s, instance) = library();
    let button = call(&mut s, "get_node", json!({"id": instance}))["mainComponent"].clone();
    let html = call(&mut s, "copy_nodes", json!({"id": button}))["html"].clone();
    let kind = |s: &mut Session, id: &str| call(s, "get_node", json!({"id": id}))["type"].clone();
    let copy = first(&call(&mut s, "paste_nodes", json!({"html": html, "at": [500, 300]})));
    let shown = call(&mut s, "get_node", json!({"id": copy}));
    assert_eq!((&shown["type"], &shown["mainComponent"]), (&json!("INSTANCE"), &button), "{shown}");
    let middle = shown["x"].as_f64().unwrap() + shown["width"].as_f64().unwrap() / 2.0;
    assert!((middle - 500.0).abs() <= 1.0, "{shown}");
    // Beside another variant it is one more variant.
    let other = call(&mut s, "create_node", json!({"type": "COMPONENT", "name": "Other"}))["id"].clone();
    let set = first(&call(&mut s, "combine_variants", json!({"ids": [button, other]})));
    let variant = first(&call(&mut s, "paste_nodes", json!({"html": html, "parent": set})));
    assert_eq!(kind(&mut s, &variant), "COMPONENT");
    // What was cut comes back as it was.
    let html = call(&mut s, "copy_nodes", json!({"id": other}))["html"].clone();
    call(&mut s, "delete_node", json!({"id": other}));
    let back = first(&call(&mut s, "paste_nodes", json!({"html": html})));
    assert_eq!(kind(&mut s, &back), "COMPONENT");
    s.ed.doc.verify().unwrap();
}

#[test]
fn another_document_receives_the_component_and_its_variable_once() {
    let (mut s, instance) = library();
    let html = call(&mut s, "copy_nodes", json!({"id": instance}))["html"].clone();
    let mut other = session();
    other.token = "two".into();
    // Ids of the first document mean other layers here.
    for _ in 0..12 {
        call(&mut other, "create_node", json!({"type": "RECTANGLE"}));
    }
    let copy = first(&call(&mut other, "paste_nodes", json!({"html": html})));
    assert_eq!(label(&mut other, &copy), "저장하기");
    let shown = call(&mut other, "get_node", json!({"id": copy}));
    assert_eq!((shown["x"].as_f64(), shown["y"].as_f64()), (Some(200.0), Some(40.0)));
    let variables = call(&mut other, "get_variables", json!({}));
    assert_eq!(variables["collections"][0]["variables"][0]["name"], "brand", "{variables}");
    assert_eq!(variables["collections"][0]["variables"][0]["values"], json!({"Light": "#3355EE", "Dark": "#112244"}));
    // The color still follows the variable.
    call(&mut other, "set_variable", json!({"id": "brand", "value": "#00FF00"}));
    let shown = call(&mut other, "get_node", json!({"id": copy}));
    assert!(shown["fills"].to_string().contains("#00FF00"), "{}", shown["fills"]);
    // The next one finds it, and letters laid out for Figma stay behind.
    call(&mut other, "paste_nodes", json!({"html": html}));
    assert_eq!(other.ed.doc.nodes().filter(|n| n.kind == Kind::Variable).count(), 1);
    assert!(other.ed.doc.nodes().all(|n| other.ed.origin.raw_of(n).is_none_or(|r| !r.contains_key("derivedTextData"))));
    other.ed.doc.verify().unwrap();
}

/// Records of clipboard text by name, and its blobs.
fn records(html: &Value) -> (FxHashMap<String, Fields>, Document) {
    let clip = fig::open_clip(&super::decoded(html.as_str().unwrap(), "figma").unwrap()).unwrap();
    let list = clip.document.nodes().filter_map(|n| Some((n.name.to_string(), clip.origin.raw_of(n)?))).collect();
    (list, clip.document)
}

fn at<'a>(value: &'a Record, path: &str) -> &'a Record {
    path.split('.').fold(value, |v, key| v.get(key).unwrap_or_else(|| panic!("no {key} of {path} in {v:?}")))
}

#[test]
fn figma_finds_what_it_needs_in_the_clipboard() {
    let (mut s, instance) = library();
    s.ed.scene.texts.fonts.add(include_bytes!("../../assets/fonts/NotoColorEmoji.ttf").to_vec());
    let collection = call(&mut s, "get_variables", json!({}))["collections"][0]["id"].clone();
    let accent = call(&mut s, "create_variable", json!({"collection": collection, "name": "accent", "type": "COLOR", "value": {"alias": "brand"}}))["id"].clone();
    let text = call(&mut s, "create_node", json!({"type": "TEXT", "name": "Words", "characters": "가 나🙂", "fontSize": 20, "fills": [{"type": "SOLID", "color": "#000000", "variable": accent}]}))["id"].clone();
    call(&mut s, "set_text", json!({"id": text, "start": 2, "end": 3, "style": {"textDecoration": "UNDERLINE"}}));
    let (list, clip) = records(&call(&mut s, "copy_nodes", json!({"ids": [instance, text]}))["html"]);

    let pages: Vec<_> = clip.pages().map(|p| (p.id.to_string(), p.extra.page.as_ref().is_some_and(|i| i.internal))).collect();
    assert_eq!(pages, [("0:1".into(), false), ("20000125:2".into(), true)]);

    let field = |name: &str, path: &str| at(&Record::Object(list[name].clone()), path).clone();
    let key = field("brand", "key");
    assert_eq!(key.as_str().map(str::len), Some(40));
    assert_eq!(field("brand", "variableSetID.assetRef.key"), field("Colors", "key"));
    assert_eq!(field("brand", "variableSetID.assetRef.version"), Record::Str(String::new()), "Figma stops without it");
    let Record::Array(values) = field("accent", "variableDataValues.entries") else { panic!() };
    for value in &values {
        assert_eq!(at(value, "variableData.value.alias.assetRef.key"), &key);
        assert_eq!(at(value, "variableData.resolvedDataType"), &Record::Enum("COLOR"));
    }
    let Record::Array(fills) = field("Words", "fillPaints") else { panic!() };
    assert_eq!(at(&fills[0], "colorVar.value.alias.assetRef.key"), &field("accent", "key"));

    let Record::Array(glyphs) = field("Words", "derivedTextData.glyphs") else { panic!() };
    let first: Vec<_> = glyphs.iter().map(|g| at(g, "firstCharacter").as_u32().unwrap()).collect();
    assert_eq!(first, [0, 1, 2, 3]);
    let path = |g: &Record| {
        let (first, rest) = clip.blobs.get(at(g, "commandsBlob").as_u32().unwrap()).unwrap().split_first().unwrap();
        assert_eq!(*first, 0);
        crate::network::decode_commands(rest).unwrap()
    };
    let area = kurbo::Shape::bounding_box(&path(&glyphs[0]));
    assert!(area.height() > 0.6 && area.height() < 1.2 && area.y1 > 0.5, "in units of the font size, upwards: {area}");
    assert!(path(&glyphs[1]).elements().is_empty());
    assert_eq!(at(&glyphs[3], "emojiCodePoints"), &Record::Array(vec![Record::Uint(0x1F642)]));
    assert!(!path(&glyphs[3]).elements().is_empty(), "Figma shows no emoji without a place for it");
    let Record::Array(lines) = field("Words", "derivedTextData.decorations") else { panic!() };
    assert_eq!((lines.len(), at(&lines[0], "styleID").as_u32()), (1, Some(1)));

    // Figma keeps what it got with a key, so another value takes another one.
    let key_now = |s: &mut Session| at(&Record::Object(records(&call(s, "copy_nodes", json!({"ids": [text]}))["html"]).0["accent"].clone()), "key").clone();
    assert_eq!(key_now(&mut s), field("accent", "key"));
    call(&mut s, "set_variable", json!({"id": "brand", "value": "#000000"}));
    assert_ne!(key_now(&mut s), field("accent", "key"));
}

#[test]
fn variables_named_by_key_stay_in_their_collection() {
    let (mut s, instance) = library();
    let html = call(&mut s, "copy_nodes", json!({"id": instance}))["html"].clone();
    let canvas = super::decoded(html.as_str().unwrap(), "figma").unwrap();
    // A file of Figma refers to variables of a library like this, too.
    let mut file = Session::new(fig::open_clip(&canvas).unwrap(), crate::text::Fonts::new(false));
    let shown = call(&mut file, "get_variables", json!({}));
    assert_eq!(shown["collections"][0]["variables"][0]["name"], "brand", "{shown}");
    let frame = call(&mut file, "create_node", json!({"type": "FRAME"}))["id"].clone();
    let dark = &shown["collections"][0]["modes"][1]["id"];
    call(&mut file, "update_node", json!({"id": frame, "set": {"variableModes": {shown["collections"][0]["id"].as_str().unwrap(): dark}}}));
    let layer = file.ed.doc.nodes().find(|n| n.kind == Kind::Instance).unwrap().id;
    call(&mut file, "move_node", json!({"id": layer.to_string(), "parent": frame}));
    let fills = call(&mut file, "get_node", json!({"id": layer.to_string()}))["fills"].to_string();
    assert!(fills.contains("#112244"), "{fills}");
}

#[test]
fn what_fills_a_slot_travels_along_and_can_be_taken_out() {
    let mut s = session();
    s.token = "one".into();
    let card = call(&mut s, "create_node", json!({"type": "COMPONENT", "name": "Card", "children": [
        {"type": "FRAME", "name": "Slot", "children": [{"type": "TEXT", "name": "Own", "characters": "기본"}]},
    ]}))["id"].clone();
    let slot = call(&mut s, "get_node", json!({"id": card, "depth": 1}))["children"][0]["id"].clone();
    call(&mut s, "expose_property", json!({"id": slot, "property": "slot", "name": "Content"}));
    let frame = call(&mut s, "create_node", json!({"type": "FRAME", "children": [{"type": "TEXT", "name": "Label", "characters": "내용"}, {"type": "ELLIPSE"}]}))["id"].clone();
    let instance = first(&call(&mut s, "create_instance", json!({"component": card, "x": 200, "y": 40})));
    assert_eq!(call(&mut s, "get_node", json!({"id": instance}))["componentProperties"], json!({"Content": null}));
    call(&mut s, "update_node", json!({"id": instance, "set": {"componentProperties": {"Content": frame}}}));
    let shown = |s: &mut Session, id: &str| call(s, "get_node", json!({"id": id, "depth": 2}))["children"][0]["children"].clone();
    let inside = shown(&mut s, &instance);
    assert_eq!((inside.as_array().unwrap().len(), &inside[0]["characters"]), (2, &json!("내용")));
    call(&mut s, "update_node", json!({"id": inside[0]["id"], "set": {"characters": "바꾼 내용"}}));
    call(&mut s, "delete_node", json!({"id": frame}));
    assert_eq!(shown(&mut s, &instance)[0]["characters"], "바꾼 내용");

    let html = call(&mut s, "copy_nodes", json!({"id": instance}))["html"].clone();
    let mut other = session();
    other.token = "two".into();
    call(&mut other, "create_node", json!({"type": "FRAME", "children": [{"type": "STAR"}, {"type": "STAR"}, {"type": "STAR"}]}));
    let copy = first(&call(&mut other, "paste_nodes", json!({"html": html})));
    let inside = shown(&mut other, &copy);
    assert_eq!((inside.as_array().unwrap().len(), &inside[0]["characters"]), (2, &json!("바꾼 내용")));
    call(&mut other, "update_node", json!({"id": copy, "set": {"componentProperties": {"Content": null}}}));
    assert_eq!(shown(&mut other, &copy)[0]["characters"], "기본");
    other.ed.doc.verify().unwrap();
}

#[test]
fn pictures_masks_and_vectors_travel_along() {
    let mut s = session();
    let png = crate::export::raster::encode_png(&image::RgbaImage::from_pixel(4, 4, image::Rgba([200, 10, 10, 255])), &crate::export::raster::Space::default()).unwrap();
    let hash = s.take_image(&png).unwrap().0;
    let made = call(&mut s, "create_node", json!({"type": "FRAME", "x": 10, "children": [
        {"type": "ELLIPSE", "isMask": true, "fills": "#000000"},
        {"type": "RECTANGLE", "fills": [{"type": "IMAGE", "image": hash, "scaleMode": "FILL"}]},
        {"type": "VECTOR", "svgPath": "M0 0L20 0L10 20Z", "fills": "#123456", "strokes": []},
    ]}));
    let picture = |s: &mut Session, id: &str| call(s, "render_node", json!({"id": id}))["data"].clone();
    let before = picture(&mut s, made["id"].as_str().unwrap());
    let html = call(&mut s, "copy_nodes", json!({"ids": [made["id"]]}))["html"].clone();
    let mut other = session();
    let copy = first(&call(&mut other, "paste_nodes", json!({"html": html})));
    assert_eq!(picture(&mut other, &copy), before);
    let points = call(&mut other, "get_node", json!({"id": copy, "depth": 1}))["children"][2]["id"].clone();
    assert_eq!(call(&mut other, "get_vector", json!({"id": points}))["vertices"].as_array().map(Vec::len), Some(3));
}

#[test]
fn a_layer_inside_an_instance_is_copied_as_a_plain_one() {
    let (mut s, instance) = library();
    let inner = call(&mut s, "get_node", json!({"id": instance, "depth": 1}))["children"][0]["id"].clone();
    let html = call(&mut s, "copy_nodes", json!({"ids": [inner]}))["html"].clone();
    let copy = first(&call(&mut s, "paste_nodes", json!({"html": html})));
    let shown = call(&mut s, "get_node", json!({"id": copy}));
    assert_eq!((shown["type"].as_str(), shown["characters"].as_str()), (Some("TEXT"), Some("저장하기")));
    assert!(copy.parse::<Id>().is_ok());
}

fn photos() -> (Session, Value, Vec<u8>, String) {
    let mut s = session();
    let png = crate::export::raster::encode_png(&image::RgbaImage::from_pixel(3, 2, image::Rgba([36, 60, 188, 255])), &crate::export::raster::Space::default()).unwrap();
    let hash = s.take_image(&png).unwrap().0.to_string();
    let fill = json!([{"type": "IMAGE", "image": hash}]);
    let id = call(&mut s, "create_node", json!({"type": "FRAME", "children": [
        {"type": "RECTANGLE", "name": "left", "fills": fill},
        {"type": "RECTANGLE", "name": "right", "x": 100, "fills": fill},
    ]}))["id"].clone();
    (s, id, png, hash)
}

#[test]
fn clipboard_photos_need_only_the_canvas_and_share_one_blob() {
    let (mut s, id, png, hash) = photos();
    let html = call(&mut s, "copy_nodes", json!({"id": id}))["html"].clone();
    let canvas = html.as_str().unwrap().split("<span data-pictures").next().unwrap();
    let (list, clip) = records(&html);
    for name in ["left", "right"] {
        let Record::Array(fills) = list[name].get("fillPaints").unwrap() else { panic!() };
        let index = at(&fills[0], "image.dataBlob").as_u32().unwrap();
        assert_eq!(&**clip.blobs.get(index).unwrap(), png);
    }
    assert_eq!(clip.blobs.iter().filter(|b| b.as_ref() == png.as_slice()).count(), 1);
    let mut other = session();
    let copy = first(&call(&mut other, "paste_nodes", json!({"html": canvas})));
    assert_eq!(other.ed.origin.image(&hash).as_deref(), Some(png.as_slice()));
    assert!(other.ed.doc.blobs.iter().all(|b| b.as_ref() != png.as_slice()), "photos belong in the archive, not also among the vector paths");
    let mut saved = crate::api::tests_round::reopened(&mut other);
    assert_eq!(saved.ed.origin.image_names(), [hash]);
    let rendered = |s: &mut Session, id: Value| call(s, "render_node", json!({"id": id}))["data"].clone();
    assert_eq!(rendered(&mut saved, json!(copy)), rendered(&mut s, id));
}

#[test]
fn clipboard_styles_are_reused_after_reopening_but_never_by_local_id_alone() {
    let mut s = session();
    s.token = "one".into();
    let style = |s: &mut Session, color: &str| call(s, "create_style", json!({"type": "FILL", "name": "브랜드", "fills": color}))["id"].clone();
    let red = style(&mut s, "#FF0033");
    let text = call(&mut s, "create_style", json!({"type": "TEXT", "name": "제목", "fontSize": 32}))["id"].clone();
    let id = call(&mut s, "create_node", json!({"type": "TEXT", "name": "label", "characters": "확인", "fillStyle": red, "textStyle": text}))["id"].clone();
    let html = call(&mut s, "copy_nodes", json!({"id": id}))["html"].clone();
    let mut other = session();
    other.token = "two".into();
    let blue = style(&mut other, "#3344FF");
    let pasted = |s: &mut Session| first(&call(s, "paste_nodes", json!({"html": html})));
    let a = pasted(&mut other);
    let mut saved = crate::api::tests_round::reopened(&mut other);
    let b = pasted(&mut saved);
    let get = |s: &mut Session, id: &str| call(s, "get_node", json!({"id": id}));
    let first = get(&mut saved, &a);
    assert!(first["fills"].to_string().contains("#FF0033"));
    assert_ne!(first["fillStyle"], blue);
    for key in ["fillStyle", "textStyle"] {
        assert!(first[key].is_string());
        assert_eq!(first[key], get(&mut saved, &b)[key], "{key}");
    }
    call(&mut saved, "update_node", json!({"id": first["fillStyle"], "set": {"fills": "#00AA99"}}));
    for id in [&a, &b] {
        assert!(get(&mut saved, id)["fills"].to_string().contains("#00AA99"));
    }
    assert!(get(&mut saved, blue.as_str().unwrap())["fills"].to_string().contains("#3344FF"));
    saved.ed.doc.verify().unwrap();
}

/// An older sender includes picture bytes separately, outside the canvas.
#[test]
fn clipboard_only_installs_referenced_photos_after_a_successful_paste() {
    use base64::{Engine as _, prelude::BASE64_STANDARD};
    let (mut s, _, png, hash) = photos();
    let canvas = BASE64_STANDARD.encode(s.ed.origin.canvas(&mut s.ed.doc).unwrap());
    let unused = "unrelated bytes";
    let extra = super::sum_of(unused);
    let clip = |pictures: Value| format!("(figma){canvas}(/figma)(inkplane){}(/inkplane)", BASE64_STANDARD.encode(pictures.to_string()));
    let html = clip(json!({&hash: BASE64_STANDARD.encode(&png), &extra: BASE64_STANDARD.encode(unused)}));
    let mut other = session();
    let invalid = call(&mut other, "create_node", json!({"type": "RECTANGLE"}))["id"].clone();
    let original = other.ed.doc.nodes().count();
    assert!(other.call("paste_nodes", &json!({"html": html, "parent": invalid})).is_err());
    assert_eq!(other.ed.origin.added_bytes(), 0);
    for bad in [clip(json!({})), clip(json!({&hash: BASE64_STANDARD.encode(unused)})), clip(json!({&hash: "not base64"}))] {
        assert!(other.call("paste_nodes", &json!({"html": bad})).is_err());
        assert_eq!(other.ed.doc.nodes().count(), original);
        assert_eq!(other.ed.origin.added_bytes(), 0);
    }
    call(&mut other, "paste_nodes", json!({"html": html}));
    assert_eq!(other.ed.origin.image(&hash).as_deref(), Some(png.as_slice()));
    assert!(other.ed.origin.image(&extra).is_none());
    // A large photo can be left out if the destination already has it.
    call(&mut other, "paste_nodes", json!({"html": format!("(figma){canvas}(/figma)")}));
    assert_eq!(other.ed.origin.added_bytes(), png.len() as u64);
}

#[test]
fn a_matching_hash_alone_does_not_make_an_attachment_a_picture() {
    let mut s = session();
    let hash = s.ed.origin.add_image(b"not a picture");
    let layer = call(&mut s, "create_node", json!({"type": "RECTANGLE", "fills": [{"type": "IMAGE", "image": hash.as_ref()}]}));
    let html = call(&mut s, "copy_nodes", json!({"id": layer["id"]}))["html"].clone();
    let mut other = session();
    let count = other.ed.doc.nodes().count();
    assert!(other.call("paste_nodes", &json!({"html": html})).is_err());
    assert_eq!(other.ed.doc.nodes().count(), count);
    assert_eq!(other.ed.origin.added_bytes(), 0);
}

#[test]
fn a_clipboard_picture_can_supply_just_the_blob() {
    use base64::{Engine as _, prelude::BASE64_STANDARD};
    let (mut s, _, png, hash) = photos();
    let data = s.ed.doc.blobs.put(&png);
    let canvas = |index| {
        let mut blobs = s.ed.doc.blobs.clone();
        let nodes = s.ed.doc.nodes().map(|node| {
            let mut record = s.ed.origin.record(node, &mut blobs);
            if let Some(Record::Array(fills)) = record.get_mut("fillPaints") {
                for fill in fills {
                    let Record::Object(fields) = fill else { continue };
                    if fields.contains_key("image") {
                        fields.insert("image", Record::Object([("dataBlob", Record::Uint(index))].into_iter().collect()));
                    }
                }
            }
            std::sync::Arc::new(s.ed.origin.node(&record, &blobs))
        }).collect();
        let (mut doc, _) = Document::from_nodes(nodes, blobs).unwrap();
        format!("(figma){}(/figma)", BASE64_STANDARD.encode(s.ed.origin.canvas(&mut doc).unwrap()))
    };
    let mut other = session();
    let pasted = first(&call(&mut other, "paste_nodes", json!({"html": canvas(data)})));
    assert_eq!(other.ed.origin.image(&hash).as_deref(), Some(png.as_slice()));
    let children = call(&mut other, "get_node", json!({"id": pasted, "depth": 1}))["children"].clone();
    for child in children.as_array().unwrap() {
        assert_eq!(child["fills"][0]["image"], hash);
    }
    let mut invalid = session();
    assert!(invalid.call("paste_nodes", &json!({"html": canvas(u32::MAX)})).is_err());
    assert_eq!(invalid.ed.origin.added_bytes(), 0);
}

#[test]
fn unknown_clipboard_text_is_refused() {
    let mut s = session();
    let page = s.page.to_string();
    assert!(s.call("copy_nodes", &json!({"id": page})).is_err());
    for html in ["", "<b>hello</b>", "(figma)", "<!--(figma)AAAA(/figma)-->", "<!--(figma)!!(/figma)-->"] {
        assert!(s.call("paste_nodes", &json!({"html": html})).is_err(), "{html}");
    }
    assert_eq!(s.ed.doc.nodes().filter(|n| n.kind != Kind::Page && n.kind != Kind::Document).count(), 0);
}
