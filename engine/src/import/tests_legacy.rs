use crate::{api::Session, id::Id, node::*, text::Fonts};
use serde_json::{Value, json};
use std::sync::Arc;

fn session() -> Session {
    let mut fonts = Fonts::new(false);
    for font in [&include_bytes!("../../assets/fonts/Inter.ttf")[..], include_bytes!("../../assets/fonts/PretendardVariable.ttf")] {
        fonts.add(font.to_vec());
    }
    Session::blank(fonts)
}

fn add(session: &mut Session, document: Value) -> Vec<Id> {
    let made = session.call("import_design", &json!({"document": document})).unwrap();
    made["ids"].as_array().unwrap().iter().map(|id| id.as_str().unwrap().parse().unwrap()).collect()
}

fn node(session: &mut Session, id: Id) -> Arc<Node> {
    session.ed.scene.node(&session.ed.doc, id).unwrap()
}

fn children(session: &mut Session, id: Id) -> Vec<Id> {
    session.ed.edit("look", |tx| Ok(tx.children(id))).unwrap()
}

fn rect(extra: Value) -> Value {
    let mut layer = json!({"kind": "rect", "x": 10, "y": 20, "w": 100, "h": 50, "color": "#ff0000"});
    layer.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    layer
}

fn screen(layers: Value) -> Value {
    json!({"version": 1, "width": 400, "height": 300, "background": "#ffffff", "layers": layers})
}

/// Color of a page point.
fn seen(session: &mut Session, id: Id, x: f64, y: f64) -> [u8; 3] {
    let params = json!({"id": id.to_string(), "region": [x, y, 1, 1], "maxSize": 1});
    let drawn = session.call("render_node", &params).unwrap();
    let bytes = base64::Engine::decode(&base64::prelude::BASE64_STANDARD, drawn["data"].as_str().unwrap()).unwrap();
    image::load_from_memory(&bytes).unwrap().to_rgb8().get_pixel(0, 0).0
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 6)
}

#[test]
fn the_documents_that_came_with_inkplane_open() {
    for (text, layers) in [(include_str!("../../../docs/intro.inkplane.json"), 648), (include_str!("../../../docs/orbit.inkplane.json"), 111)] {
        let mut s = session();
        let made = s.call("import_design", &json!({"document": text})).unwrap();
        assert_eq!(made["ids"].as_array().unwrap().len(), 3);
        assert!(made["layers"].as_u64().unwrap() >= layers, "{made}");
        assert!(s.call("undo", &Value::Null).is_ok());
        assert_eq!(s.ed.doc.len(), Session::blank(Fonts::new(false)).ed.doc.len());
    }
}

#[test]
fn screens_stand_side_by_side_and_jumps_become_links() {
    let mut s = session();
    let jumps = |to: &str| screen(json!([rect(json!({"jump": to}))]));
    let ids = add(&mut s, json!({"version": 2, "active": 0, "frames": [jumps("next"), jumps("frame1"), jumps("next")]}));
    assert_eq!(ids.iter().map(|id| node(&mut s, *id).transform.x()).collect::<Vec<_>>(), [0.0, 480.0, 960.0]);
    let target = |s: &mut Session, frame: Id| {
        let child = children(s, frame)[0];
        node(s, child).extra.reactions.first().and_then(|r| r.target)
    };
    assert_eq!([0, 1, 2].map(|i| target(&mut s, ids[i])), [Some(ids[1]), Some(ids[0]), None]);
    assert!(node(&mut s, ids[0]).extra.is_start);
}

#[test]
fn gradients_run_the_way_they_did() {
    let mut s = session();
    let ramp = |gradient: Value| rect(json!({"x": 0, "y": 0, "w": 200, "h": 100, "style": {"gradient": gradient}}));
    let fill = |more: Value| {
        let mut fill = json!({"end": "#0000ff", "stops": []});
        fill.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        fill
    };
    let cases = [
        (json!("#0000ff"), [(2.0, 2.0), (197.0, 97.0)]),
        (fill(json!({"kind": "linear", "angle": 90})), [(100.0, 1.0), (100.0, 98.0)]),
        (fill(json!({"kind": "linear", "angle": 180})), [(198.0, 50.0), (1.0, 50.0)]),
        (fill(json!({"kind": "radial", "x": 25, "y": 50, "size": 50})), [(50.0, 50.0), (150.0, 50.0)]),
        (fill(json!({"kind": "angular", "x": 50, "y": 50, "angle": 90})), [(97.0, 90.0), (103.0, 90.0)]),
    ];
    for (gradient, [start, end]) in cases {
        let id = add(&mut s, screen(json!([ramp(gradient.clone())])))[0];
        let (a, b) = (seen(&mut s, id, start.0, start.1), seen(&mut s, id, end.0, end.1));
        assert!(a[0] > 235 && b[2] > 235, "{gradient}: {a:?} {b:?}");
    }
}

#[test]
fn a_stroke_is_a_ring_and_a_border_lies_on_the_fill() {
    let mut s = session();
    let id = add(&mut s, screen(json!([
        rect(json!({"stroke": 10})),
        rect(json!({"y": 100, "style": {"border": {"color": "#0000ff", "width": 6, "opacity": 100, "align": "outside"}}})),
    ])))[0];
    assert!(near(seen(&mut s, id, 14.0, 40.0), [255, 0, 0]) && near(seen(&mut s, id, 50.0, 45.0), [255; 3]));
    assert!(near(seen(&mut s, id, 6.0, 120.0), [0, 0, 255]) && near(seen(&mut s, id, 50.0, 120.0), [255, 0, 0]));
}

#[test]
fn masks_turns_and_flips_keep_the_middle() {
    let mut s = session();
    let id = add(&mut s, screen(json!([
        rect(json!({"style": {"mask": "diamond"}})),
        rect(json!({"x": 200, "y": 100, "w": 100, "h": 20, "style": {"rotation": 90}})),
        {"kind": "path", "x": 0, "y": 200, "w": 100, "h": 100, "color": "#00ff00", "style": {"flipX": true}, "points": [[0, 0, 0, 0], [10000, 0, 0, 0], [0, 10000, 0, 0]]},
    ])))[0];
    assert!(near(seen(&mut s, id, 60.0, 45.0), [255, 0, 0]) && near(seen(&mut s, id, 13.0, 23.0), [255; 3]));
    assert!(near(seen(&mut s, id, 250.0, 65.0), [255, 0, 0]) && near(seen(&mut s, id, 210.0, 110.0), [255; 3]));
    assert!(near(seen(&mut s, id, 95.0, 220.0), [0, 255, 0]) && near(seen(&mut s, id, 5.0, 290.0), [255; 3]));
}

#[test]
fn two_paths_become_a_boolean() {
    let square = |a: i32, b: i32| json!([[a, a, 0, 0], [b, a, 0, 0], [b, b, 0, 0], [a, b, 0, 0]]);
    for (op, inside, corner) in [("subtract", false, true), ("intersect", true, false), ("xor", false, true), ("union", true, true)] {
        let mut s = session();
        let id = add(&mut s, screen(json!([{
            "kind": "path", "x": 0, "y": 0, "w": 100, "h": 100, "color": "#ff0000", "points": square(0, 10000), "boolean": [op, square(3000, 7000)],
        }])))[0];
        let red = [(50.0, 50.0), (10.0, 10.0)].map(|(x, y)| near(seen(&mut s, id, x, y), [255, 0, 0]));
        assert_eq!(red, [inside, corner], "{op}");
    }
}

#[test]
fn letters_stand_on_the_same_line_and_fit() {
    let mut s = session();
    let text = |more: Value| {
        let mut layer = json!({"kind": "text", "x": 100, "y": 50, "w": 200, "h": 26, "color": "#000000", "text": "Hamburg", "style": {"fontSize": 20, "alignText": "center"}});
        layer.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        layer
    };
    let id = add(&mut s, screen(json!([text(json!({})), text(json!({"w": 40})), text(json!({"text": "안녕하세요\n반가워요"}))])))[0];
    let kids = children(&mut s, id);
    let first = node(&mut s, kids[0]);
    let block = first.extra.text.clone().unwrap();
    let limits = crate::scene::text_limits(&first, &block);
    let line = s.ed.scene.texts.layout(&block, limits).lines[0];
    // The box has a whole size and may reach past the letters.
    assert!((first.transform.x() + f64::from(line.width) / 2.0 - 200.0).abs() < 0.01);
    assert!((first.transform.y() + f64::from(line.baseline) - 67.0).abs() < 0.01);
    let squeezed = node(&mut s, kids[1]);
    assert!(squeezed.size[0] <= 40.5 && squeezed.text().unwrap().style.size < 20.0);
    let korean = node(&mut s, kids[2]);
    assert!(korean.text().unwrap().style.font.family.starts_with("Pretendard") && korean.size[1] > 40.0);
}

#[test]
fn linked_layers_stay_linked() {
    let mut s = session();
    let linked = |mode: &str, x: i32| rect(json!({"x": x, "link": [mode, "Brand"]}));
    let id = add(&mut s, screen(json!([linked("color", 0), linked("color", 120), linked("component", 0), linked("component", 240), linked("style", 0)])))[0];
    let kids = children(&mut s, id);
    s.call("set_variable", &json!({"id": "Brand", "value": "#00FF00"})).unwrap();
    assert!(kids[..2].iter().all(|k| node(&mut s, *k).fills[0].color == Rgba([0.0, 1.0, 0.0, 1.0])));
    let main = node(&mut s, kids[2]).extra.instance.as_ref().unwrap().main;
    assert_eq!(node(&mut s, kids[3]).extra.instance.as_ref().unwrap().main, main);
    let inner = children(&mut s, main)[0];
    s.call("update_node", &json!({"id": inner.to_string(), "set": {"fills": "#0000FF"}})).unwrap();
    assert!(near(seen(&mut s, id, 300.0, 40.0), [0, 0, 255]));
    assert!(node(&mut s, kids[4]).extra.styles.as_ref().unwrap().fill.is_some());
}

#[test]
fn a_layout_goes_on_arranging() {
    let mut s = session();
    let mut document = screen(json!([
        rect(json!({"x": 0, "y": 0, "group": 1})),
        rect(json!({"x": 0, "y": 0})),
        rect(json!({"x": 0, "y": 0, "group": 1, "h": 30})),
    ]));
    document["layout"] = json!({"axis": "column", "gap": 10, "padding": 20, "inner": "row", "innerGap": 5, "align": "center"});
    let id = add(&mut s, document)[0];
    let kids = children(&mut s, id);
    assert_eq!(kids.len(), 2);
    let at = |s: &mut Session, id: Id| { let n = node(s, id); [n.transform.x() as f32, n.transform.y() as f32, n.size[0], n.size[1]] };
    assert_eq!(at(&mut s, kids[0]), [97.5, 20.0, 205.0, 50.0]);
    assert_eq!(at(&mut s, kids[1]), [150.0, 80.0, 100.0, 50.0]);
}

#[test]
fn groups_masked_by_runs_and_loose_layers() {
    let mut s = session();
    let of = |group: i32| rect(json!({"group": group}));
    let id = add(&mut s, screen(json!([of(1), of(1), rect(json!({})), of(1), of(2), of(2)])))[0];
    let kids = children(&mut s, id);
    let kinds: Vec<_> = kids.iter().map(|k| node(&mut s, *k).kind).collect();
    assert_eq!(kinds, [Kind::Group, Kind::Rectangle, Kind::Rectangle, Kind::Group]);
    let one = add(&mut s, json!({"layers": [rect(json!({}))]}))[0];
    assert_eq!(node(&mut s, one).kind, Kind::Rectangle);
    let two = add(&mut s, json!({"layers": [rect(json!({})), rect(json!({"x": 200}))]}))[0];
    assert_eq!((node(&mut s, two).kind, node(&mut s, two).size), (Kind::Group, [290.0, 50.0]));
}

#[test]
fn pictures_come_along_with_their_crop() {
    let mut png = std::io::Cursor::new(Vec::new());
    let picture = image::RgbImage::from_fn(40, 20, |x, _| image::Rgb(if x < 20 { [255, 0, 0] } else { [0, 0, 255] }));
    picture.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let url = format!("data:image/png;base64,{}", base64::Engine::encode(&base64::prelude::BASE64_STANDARD, png.into_inner()));
    let mut s = session();
    let photo = |x: i32, fx: i32| json!({"kind": "image", "x": x, "y": 0, "w": 20, "h": 20, "color": "#000000", "image": {"id": 3, "zoom": 100, "fx": fx, "fy": 50}});
    let mut document = screen(json!([photo(0, 0), photo(50, 100), photo(100, 50)]));
    document["assets"] = json!({"3": url});
    let id = add(&mut s, document)[0];
    assert!(near(seen(&mut s, id, 16.0, 10.0), [255, 0, 0]) && near(seen(&mut s, id, 54.0, 10.0), [0, 0, 255]));
    assert!(near(seen(&mut s, id, 103.0, 10.0), [255, 0, 0]) && near(seen(&mut s, id, 117.0, 10.0), [0, 0, 255]));
}

#[test]
fn other_json_is_refused() {
    let mut s = session();
    for bad in [json!("{\"a\": 1}"), json!({}), json!("not json"), json!({"layers": [{"kind": "rect", "x": 0, "y": 0, "w": 0, "h": 1, "color": "#000000"}]})] {
        assert!(s.call("import_design", &json!({"document": bad})).is_err(), "{bad}");
    }
}
