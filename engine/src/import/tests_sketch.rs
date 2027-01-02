use super::{sketch::read, tests_drawio::accepted};
use serde_json::{Value, json};
use std::io::Write;

/// A layer of this name anywhere below.
fn named<'a>(list: &'a [Value], name: &str) -> Option<&'a Value> {
    list.iter().find_map(|l| if l["name"] == name { Some(l) } else { named(l["children"].as_array()?, name) })
}

fn archive(pages: &[Value]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    let refs: Vec<_> = (0..pages.len()).map(|i| json!({"_ref": format!("pages/{i}")})).collect();
    let document = json!({"pages": refs, "layerStyles": {"objects": [{"name": "Card"}]}});
    let mut files = vec![("document.json".to_owned(), document.to_string().into_bytes()), ("images/a.png".to_owned(), vec![1, 2, 3])];
    files.extend(pages.iter().enumerate().map(|(i, p)| (format!("pages/{i}.json"), p.to_string().into_bytes())));
    for (name, bytes) in files {
        zip.start_file(name, options).unwrap();
        zip.write_all(&bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn frame(x: i32, y: i32, w: i32, h: i32) -> Value {
    json!({"x": x, "y": y, "width": w, "height": h})
}

fn points(at: &[&str], radius: i32) -> Value {
    at.iter().map(|p| json!({"point": p, "cornerRadius": radius, "curveFrom": p, "curveTo": p, "hasCurveFrom": false, "hasCurveTo": false})).collect()
}

const SQUARE: [&str; 4] = ["{0, 0}", "{1, 0}", "{1, 1}", "{0, 1}"];

fn plain(w: i32) -> Value {
    json!({"_class": "rectangle", "frame": frame(0, 0, w, w), "points": points(&SQUARE, 0)})
}

fn styled_rect() -> Value {
    let red = json!({"red": 1, "green": 0, "blue": 0, "alpha": 1});
    let style = json!({
        "fills": [{"isEnabled": true, "fillType": 0, "color": red},
            {"isEnabled": true, "fillType": 1, "gradient": {"gradientType": 0, "from": "{0.5, 0}", "to": "{0.5, 1}", "stops": [{"position": 0, "color": red}, {"position": 1, "color": red}]}},
            {"isEnabled": true, "fillType": 4, "patternFillType": 3, "image": {"_ref": "images/a"}, "contextSettings": {"opacity": 0.5, "blendMode": 2}}],
        "borders": [{"isEnabled": true, "fillType": 0, "color": red, "position": 1, "thickness": 3}],
        "borderOptions": {"isEnabled": true, "dashPattern": [4, 2], "lineCapStyle": 1, "lineJoinStyle": 2},
        "shadows": [{"isEnabled": true, "color": red, "offsetX": 1, "offsetY": 2, "blurRadius": 3, "spread": 4}],
        "innerShadows": [{"isEnabled": true, "color": red, "blurRadius": 3}],
        "blur": {"isEnabled": true, "type": 3, "radius": 8},
        "contextSettings": {"opacity": 0.8, "blendMode": 5}});
    json!({"_class": "rectangle", "do_objectID": "r", "name": "Box", "frame": frame(10, 20, 100, 50), "points": points(&SQUARE, 6), "style": style, "resizingConstraint": 59})
}

fn title() -> Value {
    json!({"_class": "text", "do_objectID": "t", "name": "Title", "frame": frame(0, 0, 80, 20), "textBehaviour": 1, "attributedString": {"string": "Hello there", "attributes": [
        {"location": 0, "length": 5, "attributes": {"MSAttributedStringFontAttribute": {"attributes": {"name": "Helvetica-Bold", "size": 16}}, "paragraphStyle": {"alignment": 2, "maximumLineHeight": 20}, "kerning": 1}},
        {"location": 6, "length": 5, "attributes": {"underlineStyle": 1, "MSAttributedStringTextTransformAttribute": 1}}]}})
}

fn board() -> Value {
    let arrow = json!({"_class": "shapePath", "name": "Line", "frame": frame(0, 0, 50, 50), "isClosed": false, "points": points(&["{0, 0}", "{1, 1}"], 0),
        "rotation": 90, "isFlippedVertical": true, "isLocked": true, "isVisible": false});
    let oval = json!({"_class": "oval", "name": "Dot", "frame": frame(0, 0, 10, 10), "points": points(&["{0.5, 1}", "{1, 0.5}", "{0.5, 0}", "{0, 0.5}"], 0), "hasClippingMask": true});
    let mut cut = plain(10);
    cut["booleanOperation"] = json!(1);
    let boolean = json!({"_class": "shapeGroup", "name": "Cut", "frame": frame(0, 0, 40, 40), "layers": [plain(40), cut]});
    let mut second = plain(10);
    second["frame"]["x"] = json!(15);
    let smart = json!({"_class": "group", "name": "Row", "frame": frame(0, 0, 25, 10), "groupLayout": {"_class": "MSImmutableInferredGroupLayout", "axis": 0}, "layers": [plain(10), second]});
    let slice = json!({"_class": "slice", "name": "Cutout", "frame": frame(0, 0, 10, 10), "exportOptions": {"exportFormats": [{"fileFormat": "png", "scale": 2, "name": "@2x"}]}});
    let bitmap = json!({"_class": "bitmap", "name": "Photo", "frame": frame(0, 0, 10, 10), "image": {"_ref": "images/a.png"}});
    let instance = json!({"_class": "symbolInstance", "name": "Use", "frame": frame(0, 0, 80, 20), "symbolID": "S",
        "overrideValues": [{"overrideName": "t_stringValue", "value": "Bye"}, {"overrideName": "x/y_stringValue", "value": "no"}]});
    json!({"_class": "artboard", "name": "Screen", "frame": frame(0, 0, 400, 300),
        "layers": [styled_rect(), arrow, oval, title(), boolean, smart, slice, bitmap, instance, {"_class": "MSImmutableHotspotLayer"}]})
}

fn sample() -> Vec<u8> {
    let master = json!({"_class": "symbolMaster", "symbolID": "S", "name": "Button", "frame": frame(0, 0, 80, 20), "layers": [title()]});
    let nested = json!({"_class": "symbolMaster", "symbolID": "N", "name": "Outer", "frame": frame(0, 40, 80, 20), "layers": [
        {"_class": "symbolInstance", "symbolID": "S", "name": "In", "frame": frame(0, 0, 80, 20)}]});
    archive(&[json!({"name": "Design", "layers": [board()]}), json!({"name": "Symbols", "layers": [nested, master]})])
}

#[test]
fn every_kind_of_layer_is_read() {
    let drawing = read(&sample()).unwrap();
    assert_eq!(drawing.pages.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["Symbols", "Design"]);
    assert_eq!(drawing.pages[0].1.iter().map(|l| l["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Button", "Outer"]);
    let get = |name: &str| named(&drawing.pages[1].1, name).unwrap_or_else(|| panic!("{name}"));
    let rect = get("Box");
    assert_eq!((&rect["type"], &rect["x"], &rect["cornerRadius"][0]), (&json!("RECTANGLE"), &json!(10.0), &json!(6.0)));
    assert_eq!(rect["fills"][0]["color"], "#FF0000FF");
    assert_eq!(rect["fills"][1]["transform"], json!([0.0, 1.0, 0.0, -1.0, 0.0, 1.0]));
    assert_eq!((&rect["fills"][2]["scaleMode"], &rect["fills"][2]["blendMode"]), (&json!("FIT"), &json!("MULTIPLY")));
    assert_eq!((&rect["strokeAlign"], &rect["dashPattern"], &rect["strokeCap"]), (&json!("INSIDE"), &json!([4.0, 2.0]), &json!("ROUND")));
    assert_eq!(rect["effects"].as_array().unwrap().len(), 3);
    assert_eq!((&rect["blendMode"], &rect["constraints"]["horizontal"]), (&json!("SCREEN"), &json!("MIN")));
    let line = get("Line");
    assert_eq!((&line["type"], &line["rotation"], &line["flipped"]), (&json!("VECTOR"), &json!(-90.0), &json!(true)));
    assert_eq!((&line["locked"], &line["visible"]), (&json!(true), &json!(false)));
    assert_eq!(get("Mask group")["children"][0]["isMask"], true);
    assert_eq!(get("Dot")["type"], "ELLIPSE");
    let title = get("Title");
    assert_eq!((&title["fontWeight"], &title["textAlignHorizontal"], &title["lineHeight"]), (&json!(700), &json!("CENTER"), &json!(20.0)));
    assert_eq!(title["styledRanges"][0]["textCase"], "UPPER");
    assert_eq!(get("Cut")["booleanOperation"], "SUBTRACT");
    assert_eq!((&get("Row")["layoutMode"], &get("Row")["itemSpacing"]), (&json!("HORIZONTAL"), &json!(5.0)));
    assert_eq!(get("Cutout")["exportSettings"][0]["scale"], 2.0);
    assert_eq!(get("Use")["overrides"], json!([{"layer": "t", "set": {"characters": "Bye"}}]));
    assert_eq!(drawing.pictures.len(), 2);
    assert!(drawing.skipped.iter().any(|s| s.0 == "name of a shared style"));
    accepted(drawing);
}

#[test]
fn damaged_archives_never_panic() {
    let good = sample();
    let mut seed = 0x2545_F491_4F6C_DD1D_u64;
    let mut random = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    for round in 0..2000 {
        let mut bytes = good.clone();
        if round % 4 == 0 {
            bytes = bytes[..1 + random(good.len() - 1)].to_vec();
        }
        for _ in 0..1 + random(6) {
            let at = random(bytes.len());
            bytes[at] ^= 1 << random(8);
        }
        let _ = read(&bytes);
    }
}

#[test]
fn nested_symbols_of_later_pages_are_found() {
    let inner = json!({"_class": "symbolMaster", "symbolID": "S", "name": "Deep", "frame": frame(5, 5, 8, 8), "layers": [plain(8)]});
    let board = json!({"_class": "artboard", "name": "B", "frame": frame(0, 0, 50, 50), "layers": [inner]});
    let user = json!({"_class": "symbolInstance", "name": "Early", "frame": frame(0, 0, 8, 8), "symbolID": "S"});
    let drawing = read(&archive(&[json!({"name": "A", "layers": [user]}), json!({"name": "Z", "layers": [board]})])).unwrap();
    assert_eq!(drawing.pages[0].0, "Symbols");
    assert_eq!(named(&drawing.pages[1].1, "Early").unwrap()["mainComponent"], "$symbol S");
    assert_eq!(named(&drawing.pages[2].1, "Deep").unwrap()["type"], "INSTANCE");
    accepted(drawing);
}

#[test]
fn a_lone_path_keeps_its_place_in_the_shape_group() {
    let mut inner = plain(10);
    inner["frame"] = frame(3, 4, 10, 20);
    let group = json!({"_class": "shapeGroup", "name": "G", "frame": frame(100, 200, 40, 40), "layers": [inner]});
    let drawing = read(&archive(&[json!({"name": "A", "layers": [group]})])).unwrap();
    let made = named(&drawing.pages[0].1, "G").unwrap();
    let place = ["x", "y", "width", "height"].map(|key| made[key].as_f64().unwrap());
    assert_eq!(place, [103.0, 204.0, 10.0, 20.0]);
}
