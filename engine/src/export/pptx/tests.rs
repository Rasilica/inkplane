use super::*;
use crate::{api::{Session, session_for_tests}, export::raster};
use serde_json::{Value, json};
use std::{collections::{BTreeMap, HashSet}, io::Read};

fn frame(s: &mut Session, props: Value) -> Id {
    let mut spec = json!({"type": "FRAME", "width": 960, "height": 540, "fills": "#FFFFFF"});
    spec.as_object_mut().unwrap().extend(props.as_object().unwrap().clone());
    s.call("create_node", &spec).unwrap()["id"].as_str().unwrap().parse().unwrap()
}

fn saved(s: &mut Session, ids: &[Id], notes: &str) -> Vec<u8> {
    for id in ids.iter().filter(|_| !notes.is_empty()) {
        s.call("update_node", &json!({"id": id.to_string(), "set": {"slide": {"notes": notes, "skipped": true}}})).unwrap();
    }
    write(&mut s.ed, &mut s.renderer, ids, "Deck & <title>").unwrap()
}

fn parts(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut file = zip.by_index(i).unwrap();
            let mut data = Vec::new();
            file.read_to_end(&mut data).unwrap();
            (file.name().unwrap().into_owned(), data)
        })
        .collect()
}

/// XML of a slide, after checking the whole package.
fn slide(children: Value) -> String {
    let mut s = session_for_tests();
    let id = frame(&mut s, json!({"children": children}));
    let out = parts(&saved(&mut s, &[id], ""));
    check(&out);
    String::from_utf8(out["ppt/slides/slide1.xml"].clone()).unwrap()
}

fn check(out: &BTreeMap<String, Vec<u8>>) {
    let types = std::str::from_utf8(&out["[Content_Types].xml"]).unwrap();
    for (name, data) in out {
        if name.starts_with('[') {
            continue;
        }
        let ext = name.rsplit('.').next().unwrap();
        assert!(types.contains(&format!("\"/{name}\"")) || ["rels", "png", "jpeg"].contains(&ext), "{name}");
        if ext != "xml" && ext != "rels" {
            continue;
        }
        let doc = roxmltree::Document::parse(std::str::from_utf8(data).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut ids = HashSet::new();
        for node in doc.descendants() {
            if node.tag_name().name() == "cNvPr" {
                assert!(ids.insert(node.attribute("id").unwrap()), "{name} repeats an id");
            }
            if ext == "rels" && node.tag_name().name() == "Relationship" && node.attribute("TargetMode").is_none() {
                let folder = name.split("_rels/").next().unwrap();
                let mut path: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
                for step in node.attribute("Target").unwrap().split('/') {
                    if step == ".." { path.pop(); } else { path.push(step); }
                }
                assert!(out.contains_key(&path.join("/")), "{name}: {path:?}");
            }
        }
    }
}

fn rect(props: Value) -> Value {
    let mut spec = json!({"type": "RECTANGLE", "x": 10, "y": 10, "width": 200, "height": 100, "fills": "#3366FF"});
    spec.as_object_mut().unwrap().extend(props.as_object().unwrap().clone());
    spec
}

#[test]
fn shapes_stay_native() {
    let xml = slide(json!([
        rect(json!({"cornerRadius": 20})),
        rect(json!({"x": 300, "topLeftRadius": 30})),
        {"type": "ELLIPSE", "x": 500, "y": 10, "width": 100, "height": 100, "fills": "#000000"},
        {"type": "STAR", "x": 640, "y": 10, "width": 100, "height": 100, "fills": "#FF0000"},
        {"type": "ARROW", "x": 10, "y": 200, "width": 200, "height": 0, "strokes": "#000000", "strokeWeight": 4},
    ]));
    for part in [r#"prst="roundRect""#, r#"fmla="val 20000""#, "a:custGeom", r#"prst="ellipse""#, "a:cubicBezTo", "a:ln w=", "End type="] {
        assert!(xml.contains(part), "{part} in {xml}");
    }
}

#[test]
fn turns_strokes_gradients_and_shadows() {
    let gradient = json!([{"type": "GRADIENT_LINEAR", "stops": [
        {"position": 0, "color": "#FF0000"}, {"position": 1, "color": "#0000FF"}]}]);
    let shadow = json!([{"type": "DROP_SHADOW", "color": "#00000080", "offset": {"x": 0, "y": 8}, "radius": 16}]);
    let xml = slide(json!([
        rect(json!({"x": 400, "y": 300, "rotation": 30, "fills": gradient, "effects": shadow})),
        rect(json!({"x": 300, "strokes": "#000000", "strokeWeight": 10, "strokeAlign": "INSIDE"})),
        rect(json!({"y": 300, "visible": false, "name": "gone"})),
    ]));
    for part in [" rot=", "a:gradFill", r#"scaled="0""#, "a:outerShdw", r#"a:ln w="95250""#] {
        assert!(xml.contains(part), "{part} in {xml}");
    }
    assert!(!xml.contains("gone"));
}

#[test]
fn text_stays_text() {
    let xml = slide(json!([{"type": "TEXT", "x": 20, "y": 20, "characters": "한글 <a> & \u{1} b\nsecond", "fontSize": 40}]));
    for part in ["a:t>한글 &lt;a&gt; &amp;  b<", "second", r#"sz="3000""#, r#"wrap="none""#, "a:spcPts", r#"lIns="0""#] {
        assert!(xml.contains(part), "{part} in {xml}");
    }
}

#[test]
fn blends_and_cut_layers_become_pictures() {
    let xml = slide(json!([rect(json!({"blendMode": "MULTIPLY"}))]));
    assert!(xml.contains("<p:pic>"), "{xml}");
    let xml = slide(json!([{"type": "ELLIPSE", "x": 900, "y": 10, "width": 100, "height": 100, "fills": "#000000"}]));
    assert!(xml.contains("<p:pic>"), "{xml}");
}

#[test]
fn pictures_are_stored_once_and_unchanged() {
    let mut s = session_for_tests();
    let pixels = image::RgbaImage::from_pixel(8, 4, image::Rgba([200, 10, 10, 255]));
    let png = raster::encode_png(&pixels, &Default::default()).unwrap();
    let hash = s.ed.origin.add_image(&png).to_string();
    let fill = json!([{"type": "IMAGE", "image": hash}]);
    let id = frame(&mut s, json!({"children": [rect(json!({"fills": fill})), rect(json!({"x": 300, "fills": fill}))]}));
    let out = parts(&saved(&mut s, &[id], "say this\nand that"));
    check(&out);
    let media: Vec<_> = out.keys().filter(|k| k.starts_with("ppt/media/")).collect();
    assert_eq!(media.len(), 1);
    assert_eq!(out[media[0]], png);
    assert!(String::from_utf8_lossy(&out["ppt/notesSlides/notesSlide1.xml"]).contains("and that"));
    assert!(String::from_utf8_lossy(&out["ppt/slides/slide1.xml"]).contains(r#" show="0">"#));
}

#[test]
fn same_input_same_bytes_and_empty_layers_are_fine() {
    let mut s = session_for_tests();
    let empty = frame(&mut s, json!({"fills": []}));
    let zero = frame(&mut s, json!({"width": 100, "height": 100, "children": [rect(json!({"width": 0, "height": 0}))]}));
    let first = saved(&mut s, &[empty, zero], "");
    check(&parts(&first));
    assert_eq!(first, saved(&mut s, &[empty, zero], ""));
    assert!(write(&mut s.ed, &mut s.renderer, &[], "x").is_err());
}

#[test]
fn letters_are_never_lost() {
    let angular = json!([{"type": "GRADIENT_ANGULAR", "stops": [
        {"position": 0, "color": "#FF0000"}, {"position": 1, "color": "#0000FF"}]}]);
    let two = json!([{"type": "SOLID", "color": "#FF0000"}, {"type": "SOLID", "color": "#0000FF", "opacity": 0.5}]);
    for props in [json!({"fills": angular}), json!({"fills": two}), json!({"strokes": "#000000", "dashPattern": [4, 4]})] {
        let xml = slide(json!([text(props.clone())]));
        assert!(xml.contains("<p:pic>") && !xml.contains("<a:t>"), "{props} {}", &xml[xml.find("<p:spTree").unwrap()..]);
    }
    let shadow = json!([{"type": "DROP_SHADOW", "color": "#00000080", "offset": {"x": 0, "y": 4}, "radius": 8}]);
    let xml = slide(json!([text(json!({"strokes": "#000000", "strokeWeight": 2, "effects": shadow}))]));
    let (ln, fill, effect) = (xml.find("<a:ln w=").unwrap(), xml.rfind("<a:solidFill>").unwrap(), xml.rfind("a:outerShdw").unwrap());
    assert!(ln < fill && fill < effect && xml.contains("<a:t>"), "{xml}");
}

#[test]
fn odd_masks_and_shadows_of_many_parts_become_pictures() {
    let mask = json!({"type": "ELLIPSE", "width": 300, "height": 300, "fills": "#000000", "isMask": true});
    let inside = rect(json!({}));
    let xml = slide(json!([{"type": "FRAME", "width": 300, "height": 300, "children": [mask.clone(), inside.clone()]}]));
    assert!(xml.contains("<p:pic>") && !xml.contains("<p:sp>"), "{}", &xml[xml.find("<p:spTree").unwrap()..]);
    let xml = slide(json!([mask, inside.clone()]));
    assert!(xml.contains("<p:pic>") && !xml.contains("<p:sp>"), "{}", &xml[xml.find("<p:spTree").unwrap()..]);
    let shadow = json!([{"type": "DROP_SHADOW", "color": "#00000080", "offset": {"x": 0, "y": 4}, "radius": 8}]);
    let bare = json!({"type": "FRAME", "width": 300, "height": 300, "fills": [], "effects": shadow, "children": [inside]});
    assert!(slide(json!([bare])).contains("<p:pic>"));
    let line = rect(json!({"x": 100, "y": 100, "fills": [], "strokes": "#000000", "effects": shadow}));
    let xml = slide(json!([line]));
    assert!(xml.contains("a:outerShdw") && !xml.contains("<p:pic>"), "{xml}");
}

#[test]
fn a_frame_stroke_is_over_or_under_its_layers_as_drawn() {
    for (clips, over) in [(true, true), (false, false)] {
        let child = rect(json!({"name": "child"}));
        let held = json!({"type": "FRAME", "name": "held", "width": 300, "height": 300, "clipsContent": clips,
            "strokes": "#000000", "strokeWeight": 4, "children": [child]});
        let xml = slide(json!([held.clone()]));
        assert_eq!(xml.rfind("name=\"held\"").unwrap() > xml.find("name=\"child\"").unwrap(), over, "{xml}");
        let mut s = session_for_tests();
        let id = frame(&mut s, json!({"name": "held", "clipsContent": clips, "strokes": "#000000", "children": [rect(json!({"name": "child"}))]}));
        let xml = String::from_utf8(parts(&saved(&mut s, &[id], "")).remove("ppt/slides/slide1.xml").unwrap()).unwrap();
        assert!(xml.contains("<p:bg>"), "{xml}");
        assert_eq!(xml.rfind("<p:sp>").unwrap() > xml.find("name=\"child\"").unwrap(), over, "{xml}");
    }
}

fn text(props: Value) -> Value {
    let mut spec = json!({"type": "TEXT", "x": 20, "y": 20, "characters": "one two", "fontSize": 40});
    spec.as_object_mut().unwrap().extend(props.as_object().unwrap().clone());
    spec
}

#[test]
fn links_lists_case_and_spacing() {
    let xml = slide(json!([text(json!({
        "characters": "first\nsecond\nthird", "textCase": "UPPER", "letterSpacing": 4, "lineHeight": 60, "paragraphSpacing": 20,
        "hyperlink": "https://example.com/?a=1&b=2", "lists": [{"type": "ORDERED", "indent": 1}, {"type": "UNORDERED", "indent": 2}, {"type": "NONE", "indent": 2}],
    }))]));
    for part in ["<a:t>FIRST", "a:hlinkClick", "arabicPeriod", "a:buChar", r#"lvl="1""#, "marL=", r#"spc="300""#,
        r#"<a:lnSpc><a:spcPts val="4500"/>"#, r#"<a:spcBef><a:spcPts val="1500"/>"#, r#"marL="1143000">"#] {
        assert!(xml.contains(part), "{part} in {xml}");
    }
}

#[test]
fn display_p3_colors_are_saved_as_srgb() {
    let mut s = session_for_tests();
    s.call("set_color_profile", &json!({"profile": "DISPLAY_P3", "convert": false})).unwrap();
    let id = frame(&mut s, json!({"children": [rect(json!({"fills": "#CC6633"}))]}));
    let xml = String::from_utf8(parts(&saved(&mut s, &[id], "")).remove("ppt/slides/slide1.xml").unwrap()).unwrap();
    assert!(!xml.contains("CC6633") && xml.contains("srgbClr val=\"D"), "{xml}");
}

#[test]
fn cut_turned_cropped_and_tiled_layers() {
    let xml = slide(json!([rect(json!({"x": 860}))]));
    assert!(xml.contains(r#"cx="952500""#) && !xml.contains("<p:pic>"), "{xml}");
    let mut s = session_for_tests();
    let pixels = image::RgbaImage::from_pixel(80, 20, image::Rgba([1, 2, 3, 255]));
    let hash = s.ed.origin.add_image(&raster::encode_png(&pixels, &Default::default()).unwrap()).to_string();
    let fill = |mode: &str| json!([{"type": "IMAGE", "image": hash, "scaleMode": mode}]);
    let turned = json!({"type": "POLYGON", "x": 500, "y": 300, "width": 100, "height": 80, "fills": "#000000", "rotation": 30, "flipped": true});
    let id = frame(&mut s, json!({"children": [rect(json!({"fills": fill("FILL")})), rect(json!({"x": 300, "fills": fill("TILE")})), turned]}));
    let xml = String::from_utf8(parts(&saved(&mut s, &[id], "")).remove("ppt/slides/slide1.xml").unwrap()).unwrap();
    for part in [r#"<a:srcRect l="25000" t="0" r="25000" b="0"/>"#, "<a:tile ", " rot=", r#"flipV="1""#] {
        assert!(xml.contains(part), "{part} in {xml}");
    }
}

#[test]
fn too_many_slides_or_shapes_are_refused() {
    let mut s = session_for_tests();
    let id = frame(&mut s, json!({}));
    assert!(write(&mut s.ed, &mut s.renderer, &[id; 501], "").unwrap_err().contains("at most 500"));
    let many: Vec<Value> = (0..10_000).map(|i| rect(json!({"x": i % 100, "width": 1, "height": 1}))).collect();
    let id = frame(&mut s, json!({"children": many[..9_000]}));
    for _ in 0..2 {
        s.call("create_node", &json!({"type": "FRAME", "parent": id.to_string(), "width": 10, "height": 10, "fills": [], "clipsContent": false, "children": many[..6_000]})).unwrap();
    }
    assert!(write(&mut s.ed, &mut s.renderer, &[id], "").unwrap_err().contains("at most 20000"));
}

#[test]
fn a_slide_comes_in_as_the_one_before_leaves() {
    let mut s = session_for_tests();
    let mut ids = Vec::new();
    for slide in [json!({"transition": "PUSH_FROM_RIGHT", "duration": 0.4}), json!({"skipped": true, "transition": "DISSOLVE"}), json!({"transition": "MOVE_OUT_TO_TOP", "duration": 2, "delay": 5}), json!({"transition": "DISSOLVE"})] {
        let id = frame(&mut s, json!({}));
        s.call("update_node", &json!({"ids": [id.to_string()], "set": {"slide": slide}})).unwrap();
        ids.push(id);
    }
    let out = parts(&write(&mut s.ed, &mut s.renderer, &ids, "").unwrap());
    check(&out);
    let turns: Vec<String> = (1..=4)
        .map(|n| {
            let xml = String::from_utf8(out[&format!("ppt/slides/slide{n}.xml")].clone()).unwrap();
            xml.split_once("</p:clrMapOvr>").unwrap().1.replace("</p:sld>", "")
        })
        .collect();
    let push = r#"<p:transition spd="fast"><p:push dir="l"/></p:transition>"#;
    let expected = ["", push, r#"<p:transition spd="fast" advTm="5000"><p:push dir="l"/></p:transition>"#, r#"<p:transition spd="slow"><p:pull dir="u"/></p:transition>"#];
    assert_eq!(turns, expected);
}
