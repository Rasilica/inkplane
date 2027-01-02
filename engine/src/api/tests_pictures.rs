use super::{Session, tests::session, tests_round::reopened};
use crate::{clipboard, id::Id};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde_json::{Value, json};

fn pixels(data: &Value) -> image::RgbaImage {
    image::load_from_memory(&BASE64_STANDARD.decode(data.as_str().unwrap()).unwrap()).unwrap().into_rgba8()
}

#[test]
fn a_draft_is_drawn_beside_the_document() {
    let mut s = session();
    let made = s.call("create_node", &json!({"type": "FRAME", "width": 100, "height": 50, "fills": "#FFFFFF", "children": [
        {"type": "RECTANGLE", "ref": "box", "x": 10, "y": 10, "width": 20, "height": 20, "fills": "#FF0000"},
    ]})).unwrap();
    let draft = s.call("begin_transaction", &json!({})).unwrap()["transaction"].clone();
    s.call("update_node", &json!({"id": made["refs"]["box"], "set": {"fills": "#0000FF"}, "transaction": draft})).unwrap();
    let shown = s.call("render_node", &json!({"id": made["id"], "transaction": draft, "compare": true, "maxSize": 100})).unwrap();
    assert_eq!((shown["width"].as_u64(), shown["height"].as_u64(), shown["scale"].as_f64()), (Some(100), Some(50), Some(1.0)));
    assert_eq!(shown["changed"], json!({"share": 0.08, "box": [10, 10, 20, 20]}));
    assert_eq!(pixels(&shown["before"]).get_pixel(20, 20).0, [255, 0, 0, 255]);
    assert_eq!(pixels(&shown["data"]).get_pixel(20, 20).0, [0, 0, 255, 255]);
    // The document itself is untouched, and a layer that only the draft has can be compared too.
    assert_eq!(pixels(&s.call("render_node", &json!({"id": made["id"]})).unwrap()["data"]).get_pixel(40, 40).0, [255, 0, 0, 255]);
    let new = s.call("create_node", &json!({"type": "ELLIPSE", "x": 300, "fills": "#00FF00", "transaction": draft})).unwrap();
    let shown = s.call("render_node", &json!({"id": new["id"], "transaction": draft, "compare": true})).unwrap();
    assert!(shown["changed"]["share"].as_f64().unwrap() > 0.7, "{}", shown["changed"]);
    let part = s.call("render_node", &json!({"region": [10, 10, 5, 5], "maxSize": 10})).unwrap();
    assert_eq!(pixels(&part["data"]).get_pixel(9, 9).0, [255, 0, 0, 255]);
}

#[test]
fn pictures_go_in_and_files_come_out() {
    let mut s = session();
    let png = crate::export::raster::encode_png(&image::RgbaImage::from_pixel(3, 2, image::Rgba([1, 2, 3, 255])), &crate::export::raster::Space::default()).unwrap();
    let added = s.call("add_image", &json!({"data": BASE64_STANDARD.encode(png)})).unwrap();
    assert_eq!((added["width"].as_u64(), added["height"].as_u64()), (Some(3), Some(2)));
    let made = s.call("create_node", &json!({"type": "RECTANGLE", "width": 30, "height": 20, "fills": [{"type": "IMAGE", "image": added["image"], "scaleMode": "FILL"}]})).unwrap();
    for (format, start) in [("PNG", &b"\x89PNG"[..]), ("JPG", b"\xff\xd8"), ("WEBP", b"RIFF"), ("SVG", b"<svg"), ("PDF", b"%PDF")] {
        let file = s.call("export_image", &json!({"id": made["id"], "format": format, "width": 60})).unwrap();
        let bytes = BASE64_STANDARD.decode(file["data"].as_str().unwrap()).unwrap();
        assert!(bytes.starts_with(start), "{format}");
        assert!(file["width"].as_u64() == Some(if start.len() == 4 && matches!(format, "SVG" | "PDF") { 30 } else { 60 }), "{format}: {}", file["width"]);
    }
    for (args, part) in [
        (json!({"id": made["id"], "width": 5, "height": 5}), "one number"),
        (json!({"id": made["id"], "scale": -1}), "above 0"),
        (json!({"id": made["id"], "format": "BMP"}), "PNG"),
        (json!({"ids": []}), "empty"),
    ] {
        let error = s.call("export_image", &args).unwrap_err();
        assert!(error.contains(part), "{error}");
    }
    assert!(s.call("add_image", &json!({"data": "aGVsbG8="})).is_err());
    assert!(s.call("render_node", &json!({"region": [0, 0, 0, 5]})).is_err());
}

/// The first pixel of a picture file and the name of its color profile.
fn first_pixel(s: &mut Session, args: Value) -> ([u8; 3], bool) {
    use image::ImageDecoder;
    let bytes = s.export(&args).unwrap().bytes;
    let mut decoder = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().unwrap().into_decoder().unwrap();
    let is_wide = decoder.icc_profile().unwrap().is_some_and(|icc| icc == crate::color::p3_icc());
    let [r, g, b, _] = image::load_from_memory(&bytes).unwrap().into_rgba8().get_pixel(4, 4).0;
    ([r, g, b], is_wide)
}

#[test]
fn a_document_in_display_p3_keeps_its_colors_wherever_it_goes() {
    let mut s = session();
    let call = |s: &mut Session, name: &str, args: Value| s.call(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"));
    let paint = json!([{"type": "GRADIENT_LINEAR", "stops": [{"position": 0, "color": "#FF0000"}, {"position": 1, "color": "#00FF00"}]}]);
    let main = call(&mut s, "create_node", json!({"type": "COMPONENT", "name": "Card", "width": 40, "height": 40, "fills": "#FF0000", "effects": [{"type": "DROP_SHADOW", "color": "#FF0000", "radius": 4}], "children": [
        {"type": "TEXT", "characters": "Red", "fills": "#FF0000", "y": 20}, {"type": "RECTANGLE", "name": "Ramp", "width": 5, "height": 5, "x": 35, "fills": paint},
    ]}))["id"].clone();
    let copy = call(&mut s, "create_instance", json!({"component": main, "x": 100}))["id"].clone();
    call(&mut s, "update_node", json!({"id": copy, "set": {"fills": "#00FF00"}}));
    let set = call(&mut s, "create_collection", json!({"name": "Colors"}))["id"].clone();
    call(&mut s, "create_variable", json!({"collection": set, "name": "brand", "type": "COLOR", "value": "#FF0000"}));
    let fill = |s: &mut Session, id: &Value| call(s, "get_node", json!({"id": id}))["fills"][0]["color"].clone();

    assert_eq!(call(&mut s, "get_document", json!({}))["colorProfile"], "SRGB");
    assert!(s.call("set_color_profile", &json!({"profile": "CMYK"})).is_err());
    call(&mut s, "set_color_profile", json!({"profile": "DISPLAY_P3"}));
    assert_eq!(call(&mut s, "get_document", json!({}))["colorProfile"], "DISPLAY_P3");
    // The numbers changed, the look did not.
    assert_eq!((fill(&mut s, &main), fill(&mut s, &copy)), (json!("#EA3323"), json!("#75FB4C")));
    let value = call(&mut s, "get_variables", json!({}))["collections"][0]["variables"][0].to_string();
    assert!(value.contains("#EA3323"), "{value}");
    assert_eq!(first_pixel(&mut s, json!({"id": main, "cropped": true})), ([234, 51, 35], true));
    for format in ["PNG", "WEBP", "JPG"] {
        let (pixel, is_wide) = first_pixel(&mut s, json!({"id": main, "cropped": true, "format": format, "colorProfile": "SRGB"}));
        assert!(!is_wide && pixel.into_iter().zip([255, 0, 0]).all(|(a, b)| a.abs_diff(b) < 4), "{format} {pixel:?}");
        assert!(first_pixel(&mut s, json!({"id": main, "cropped": true, "format": format})).1, "{format}");
    }
    // What was sRGB needs no other notation in SVG. In CSS every color says its space.
    let svg = String::from_utf8(s.export(&json!({"id": main, "format": "SVG"})).unwrap().bytes).unwrap();
    assert!(svg.contains("fill=\"#FF0000\"") && !svg.contains("display-p3"), "{svg}");
    let html = s.code(&json!({"id": main})).unwrap().text;
    assert!(html.contains("color(display-p3 0.9175 0.2002 0.1386)"), "{html}");

    // A red sRGB does not have.
    call(&mut s, "update_node", json!({"id": main, "set": {"fills": "#FF0000", "blendMode": "MULTIPLY"}}));
    let svg = String::from_utf8(s.export(&json!({"id": main, "format": "SVG"})).unwrap().bytes).unwrap();
    assert!(svg.contains("fill=\"#FF0000\"") && svg.contains("style=\"fill:color(display-p3 1 0 0)\""), "{svg}");
    assert!(s.export(&json!({"id": main, "format": "PDF"})).is_ok());

    // Files, the clipboard and pictures of other programs say their space.
    let mut again = reopened(&mut s);
    assert_eq!(call(&mut again, "get_document", json!({}))["colorProfile"], "DISPLAY_P3");
    let mut plain = session();
    let layer: Id = main.as_str().unwrap().parse().unwrap();
    let copied = clipboard::copy(&mut s.ed, &[layer], "one").unwrap();
    let place = clipboard::Place { parent: plain.page, index: None, center: None };
    let pasted = clipboard::paste(&mut plain.ed, &copied, "two", place).unwrap();
    let pasted = json!(pasted[0].to_string());
    assert_eq!(fill(&mut plain, &pasted), "#FF0000", "the nearest color");
    let drawn = call(&mut s, "import_svg", json!({"svg": "<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'><rect width='9' height='9' fill='#f00'/></svg>"}))["id"].clone();
    let inside = call(&mut s, "get_node", json!({"id": drawn, "depth": 1}))["children"][0]["fills"][0]["color"].clone();
    assert_eq!(inside, "#EA3323");

    // Keeping the numbers changes the look and nothing else.
    let before = fill(&mut s, &copy);
    assert_eq!(call(&mut s, "set_color_profile", json!({"profile": "SRGB", "convert": false}))["changed"], 0);
    assert_eq!(fill(&mut s, &copy), before);
    call(&mut s, "undo", json!({}));
    assert_eq!(call(&mut s, "get_document", json!({}))["colorProfile"], "DISPLAY_P3");
}

#[test]
fn a_mesh_or_a_shader_is_a_picture_drawn_for_its_layer() {
    let mut s = session();
    let code = "uniform float2 size; uniform half4 tint = half4(1, 0, 0, 1); half4 main(float2 p) { return p.x < size.x * 0.5 ? tint : half4(0, 0, 1, 1); }";
    let made = s.call("make_picture", &json!({"shader": {"code": code}, "width": 40, "height": 20})).unwrap();
    let paint = json!({"type": "IMAGE", "image": made["image"], "scaleMode": "CROP"});
    let id = s.call("create_node", &json!({"type": "RECTANGLE", "width": 40, "height": 20, "fills": [paint]})).unwrap()["id"].clone();
    let known = s.call("get_recipe", &json!({"image": made["image"]})).unwrap();
    assert_eq!((&known["shader"]["code"], &known["uniforms"][0]["name"]), (&json!(code), &json!("tint")));

    // Drawn for the size it has now, sharp at any scale, and inside an SVG file as well.
    s.call("update_node", &json!({"id": id, "set": {"width": 200}})).unwrap();
    let png = |s: &mut Session, scale: f64| {
        let out = s.call("export_image", &json!({"id": id, "scale": scale})).unwrap();
        image::load_from_memory(&BASE64_STANDARD.decode(out["data"].as_str().unwrap()).unwrap()).unwrap().into_rgba8()
    };
    let big = png(&mut s, 4.0);
    assert_eq!((big.dimensions(), big.get_pixel(398, 40).0, big.get_pixel(401, 40).0), ((800, 80), [255, 0, 0, 255], [0, 0, 255, 255]));
    let svg = s.export(&json!({"id": id, "format": "SVG"})).unwrap().bytes;
    assert!(String::from_utf8(svg).unwrap().contains("data:image/png"));

    // A copy and a saved file still know what it is made from.
    let mut other = reopened(&mut s);
    assert_eq!(other.call("get_recipe", &json!({"image": made["image"]})).unwrap(), known);
    let mesh = json!({"columns": 2, "rows": 2, "points": [{"color": "#FF0000"}, {"color": "#FF0000"}, {"color": "#0000FF"}, {"color": "#0000FF"}]});
    let made = s.call("make_picture", &json!({"mesh": mesh, "draft": true})).unwrap();
    s.call("update_node", &json!({"id": id, "set": {"fills": [{"type": "IMAGE", "image": made["image"], "scaleMode": "CROP"}]}})).unwrap();
    assert!(png(&mut s, 1.0).get_pixel(100, 0).0[0] > 250);
    assert!(s.call("make_picture", &json!({"shader": {"code": "main"}})).unwrap_err().contains("line 1"));
    assert!(s.call("make_picture", &json!({})).is_err());
}

#[test]
fn a_picture_becomes_shapes_in_its_place() {
    let mut s = session();
    let dot = json!({"type": "ELLIPSE", "x": 20, "y": 10, "width": 40, "height": 40, "fills": ["#FF0000"]});
    let board = json!({"type": "FRAME", "name": "Photo", "x": 30, "y": 40, "width": 100, "height": 60, "fills": ["#0000FF"], "children": [dot]});
    let outer = json!({"type": "FRAME", "x": 5, "y": 7, "width": 300, "height": 200, "children": [board, {"type": "RECTANGLE", "name": "Above"}]});
    let outer = s.call("create_node", &outer).unwrap()["id"].clone();
    let photo = s.call("get_node", &json!({"id": outer, "depth": 1})).unwrap()["children"][0]["id"].clone();
    let before = s.call("render_node", &json!({"id": outer})).unwrap();
    let seen = s.call("vectorize", &json!({"id": photo, "preview": true})).unwrap();
    assert!(seen["svg"].as_str().unwrap().starts_with("<svg") && seen["shapes"] == 2, "{seen}");
    assert_eq!(s.ed.doc.undo_depth(), 1);
    let made = s.call("vectorize", &json!({"id": photo})).unwrap();
    let inside = s.call("get_node", &json!({"id": outer, "depth": 2})).unwrap();
    let frame = &inside["children"][0];
    assert_eq!((&frame["id"], &frame["name"], &frame["x"], &frame["y"], &frame["width"]), (&made["id"], &json!("Photo"), &json!(30), &json!(40), &json!(100)));
    assert_eq!((frame["children"].as_array().unwrap().len(), &inside["children"][1]["name"]), (2, &json!("Above")));
    assert_eq!(frame["children"][1]["fills"][0]["color"], "#FF0000");
    let after = s.call("render_node", &json!({"id": outer})).unwrap();
    assert!(near(&before["data"], &after["data"]) < 12.0);
    s.call("vectorize", &json!({"id": made["id"], "dropBackground": true, "keep": true})).unwrap();
    assert_eq!(s.call("get_node", &json!({"id": outer, "depth": 1})).unwrap()["children"].as_array().unwrap().len(), 3);
    assert!(s.call("vectorize", &json!({"id": photo})).is_err());
}

/// Mean difference of two pictures, out of 255.
fn near(a: &Value, b: &Value) -> f64 {
    let (a, b) = (pixels(a), pixels(b));
    a.iter().zip(b.iter()).map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / a.len() as f64
}
