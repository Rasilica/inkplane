use super::{drawing::Drawing, drawio::read};
use crate::api::{Args, Object, Session, place_drawing};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde_json::{Value, json};
use std::io::Write;

/// Put every layer into a document, and see that nothing is left out there.
pub(super) fn accepted(drawing: Drawing) -> Session {
    let mut s = crate::api::session_for_tests();
    let (page, known, args) = (s.page, drawing.skipped.len(), Object::new());
    let out = s.extend("import", |tx| place_drawing(tx, drawing, false, Args(&args), page)).unwrap();
    assert_eq!(out["skipped"].as_object().unwrap().len(), known, "{}", out["skipped"]);
    s.ed.doc.verify().unwrap();
    s
}

pub(crate) fn all(list: &[Value]) -> Vec<&Value> {
    list.iter().flat_map(|l| std::iter::once(l).chain(l["children"].as_array().map(|c| all(c)).unwrap_or_default())).collect()
}

fn cell(id: &str, style: &str, value: &str, x: i32) -> String {
    format!(r#"<mxCell id="{id}" value="{value}" style="{style}" vertex="1" parent="1"><mxGeometry x="{x}" y="10" width="100" height="40" as="geometry"/></mxCell>"#)
}

fn model(cells: &str) -> String {
    format!(r#"<mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/>{cells}</root></mxGraphModel>"#)
}

fn sample() -> String {
    let edge = r##"<mxCell id="e" style="edgeStyle=orthogonalEdgeStyle;dashed=1;startArrow=classic;strokeColor=#FF0000" edge="1" parent="1" source="a" target="b" value="go"><mxGeometry relative="1" as="geometry"/></mxCell>"##;
    model(&(cell("a", "rounded=1;fillColor=#DAE8FC;fontStyle=1;shadow=1", "&lt;b&gt;A&lt;/b&gt;&lt;br&gt;two", 0) + &cell("b", "ellipse", "B", 300) + edge))
}

#[test]
fn vertices_and_edges_keep_place_look_and_order() {
    let drawing = read(sample().as_bytes()).unwrap();
    let layers = &drawing.pages[0].1;
    assert_eq!(layers.len(), 3);
    let (rect, words) = (&layers[0]["children"][0], &layers[0]["children"][1]);
    assert_eq!((rect["x"].as_f64(), rect["fills"].as_str(), rect["cornerRadius"].as_f64()), (Some(0.0), Some("#DAE8FC"), Some(6.0)));
    assert_eq!((words["characters"].as_str(), words["fontWeight"].as_i64()), (Some("A\ntwo"), Some(700)));
    assert_eq!(layers[2]["name"], "A two → B");
    let line = &layers[2]["children"][0];
    assert_eq!(line["vectorNetwork"]["vertices"][0], json!({"x": 100.0, "y": 30.0, "strokeCap": "ARROW_EQUILATERAL"}));
    assert_eq!((&line["strokes"], &line["dashPattern"]), (&json!("#FF0000"), &json!([3.0, 3.0])));
    assert_eq!(layers[2]["children"][2]["characters"], "go");
    accepted(drawing);
}

#[test]
fn every_shape_is_accepted_and_unknown_ones_are_counted() {
    let shapes = ["rhombus", "triangle", "shape=hexagon", "shape=cylinder3", "ellipse;shape=cloud", "shape=parallelogram", "shape=document",
        "shape=note", "shape=actor", "shape=umlActor", "shape=step", "shape=process", "swimlane", "text", "line", "shape=odd",
        "rotation=30;flipH=1;gradientColor=#000000"];
    let cells: String = shapes.iter().enumerate().map(|(i, s)| cell(&format!("c{i}"), s, "x", i as i32 * 120)).collect();
    let drawing = read(model(&cells).as_bytes()).unwrap();
    assert_eq!(drawing.pages[0].1.len(), shapes.len());
    assert_eq!(drawing.skipped, vec![("shape “odd”".to_owned(), 1)]);
    accepted(drawing);
}

#[test]
fn containers_layers_and_wrapped_labels() {
    let cells = r#"<mxCell id="h" parent="0" visible="0"/>
        <object id="g" label="Box"><mxCell style="swimlane" vertex="1" parent="1"><mxGeometry x="50" y="60" width="200" height="100" as="geometry"/></mxCell></object>
        <mxCell id="k" value="in" vertex="1" parent="g"><mxGeometry x="10" y="30" width="40" height="20" as="geometry"/></mxCell>
        <mxCell id="z" value="no" vertex="1" parent="h"><mxGeometry width="4" height="4" as="geometry"/></mxCell>"#;
    let drawing = read(model(cells).as_bytes()).unwrap();
    let layers = &drawing.pages[0].1;
    let child = all(layers).into_iter().find(|l| l["name"] == "in").unwrap();
    assert_eq!(child["children"][0]["x"], 60.0);
    assert!(layers.iter().any(|l| l["visible"] == false));
    accepted(drawing);
}

fn packed() -> String {
    let escaped: String = sample().bytes().map(|b| format!("%{b:02X}")).collect();
    let mut deflate = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    deflate.write_all(escaped.as_bytes()).unwrap();
    format!(r#"<mxfile><diagram name="One">{}</diagram><diagram name="Two">{}</diagram></mxfile>"#, BASE64_STANDARD.encode(deflate.finish().unwrap()), sample())
}

#[test]
fn compressed_pages_and_pictures_open() {
    let plain = packed();
    let pages = read(plain.as_bytes()).unwrap().pages;
    assert_eq!((pages[0].0.as_str(), &pages[0].1), ("One", &pages[1].1));
    let attribute = plain.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" content="{attribute}"/>"#);
    assert_eq!(read(svg.as_bytes()).unwrap().pages.len(), 2);
    let mut zlib = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    zlib.write_all(plain.as_bytes()).unwrap();
    let chunks = [("tEXt", plain.clone().into_bytes()), ("zTXt", [vec![0], zlib.finish().unwrap()].concat()), ("iTXt", [vec![0; 4], plain.clone().into_bytes()].concat())];
    for (kind, data) in chunks {
        let data = [b"mxfile\0".to_vec(), data].concat();
        let png = [b"\x89PNG\r\n\x1a\n".to_vec(), (data.len() as u32).to_be_bytes().to_vec(), kind.into(), data, vec![0; 4]].concat();
        assert_eq!(read(&png).unwrap().pages.len(), 2, "{kind}");
    }
}

#[test]
fn damaged_files_never_panic() {
    assert!(read(("<a>".repeat(100_000)).as_bytes()).is_err());
    assert!(read(b"hello").is_err());
    let good = packed().into_bytes();
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = |most: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % most as u64) as usize
    };
    for round in 0..2000 {
        let mut bad = good.clone();
        if round % 2 == 0 {
            bad.truncate(next(good.len()));
        } else {
            for _ in 0..=next(4) {
                let at = next(good.len());
                bad[at] = next(256) as u8;
            }
        }
        let _ = read(&bad);
    }
}
