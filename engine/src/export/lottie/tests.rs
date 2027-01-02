//! Every animation is opened again by the importer, and has to look the same at some moments.

use crate::{
    api::{Session, session_for_tests},
    text::Fonts,
};
use serde_json::{Value, json};

fn call(s: &mut Session, name: &str, args: Value) -> Value {
    s.call(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn frame(children: Value) -> (Session, Value) {
    let mut s = session_for_tests();
    let made = call(&mut s, "create_node", json!({"type": "FRAME", "name": "장면", "x": 40, "y": 30, "width": 200, "height": 100, "fills": "#FFFFFF", "clipsContent": true, "timeline": {"duration": 2}, "children": children}));
    (s, made["id"].clone())
}

fn lottie(s: &mut Session, id: &Value) -> Value {
    serde_json::from_slice(&s.export(&json!({"id": id, "format": "LOTTIE", "cropped": true})).unwrap().bytes).unwrap()
}

fn picture(s: &mut Session, id: &Value, time: f64) -> image::RgbaImage {
    let file = s.export(&json!({"id": id, "time": time, "cropped": true})).unwrap();
    image::load_from_memory(&file.bytes).unwrap().to_rgba8()
}

/// The share of pixels that are clearly another color at each of some moments.
#[track_caller]
fn same(s: &mut Session, id: &Value, times: &[f64], most: f64) -> Value {
    let out = lottie(s, id);
    let mut other = Session::blank(Fonts::new(false));
    let made = other.import(out.to_string().as_bytes(), &json!({})).unwrap();
    assert_eq!(made["skipped"], json!({}), "{out}");
    for time in times {
        let (a, b) = (picture(s, id, *time), picture(&mut other, &made["ids"][0], *time));
        assert_eq!(a.dimensions(), b.dimensions());
        let far = a.pixels().zip(b.pixels()).filter(|(a, b)| a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > 40)).count();
        let share = far as f64 / f64::from(a.width() * a.height());
        if share > most {
            a.save("/tmp/lottie-a.png").unwrap();
            b.save("/tmp/lottie-b.png").unwrap();
            panic!("at {time}: {share} of the pixels differ\n{out}");
        }
    }
    out
}

fn square(more: Value) -> Value {
    let mut out = json!({"type": "RECTANGLE", "name": "상자", "x": 20, "y": 30, "width": 40, "height": 40, "fills": "#3366FF"});
    out.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    out
}

const TIMES: [f64; 5] = [0.0, 0.3, 0.75, 1.2, 1.9];

#[test]
fn a_movement_is_saved_as_the_keyframes_it_has() {
    let (mut s, id) = frame(json!([square(json!({"motion": {
        "x": [{"time": 0, "value": 0}, {"time": 1, "value": 100}],
        "rotation": [{"time": 0, "value": 0}, {"time": 1, "value": 360}],
        "opacity": [{"time": 1, "value": 1}, {"time": 1.5, "value": 0.25, "easing": "LINEAR"}]}}))]));
    let out = same(&mut s, &id, &TIMES, 0.002);
    assert_eq!((&out["w"], &out["h"], &out["op"], &out["nm"]), (&json!(200), &json!(100), &json!(120), &json!("장면")));
    let moving = out["layers"].as_array().unwrap().iter().chain(out["assets"].as_array().unwrap().iter().flat_map(|a| a["layers"].as_array().unwrap())).find(|l| l["nm"] == "상자").unwrap();
    // Each field keeps its own two moments and its easing, whatever the others do.
    let keys = |field: &str| moving["ks"][field]["k"].as_array().unwrap().iter().map(|k| (k["t"].as_f64().unwrap(), k["s"][0].as_f64().unwrap())).collect::<Vec<_>>();
    assert_eq!(keys("r"), [(0.0, 0.0), (60.0, 360.0)]);
    assert_eq!(keys("o"), [(0.0, 100.0), (60.0, 100.0), (90.0, 25.0)]);
    assert_eq!(moving["ks"]["p"]["k"].as_array().unwrap().len(), 2);
    assert_eq!(moving["ks"]["p"]["k"][0]["o"], json!({"x": [0.42], "y": [0]}));
}

#[test]
fn sizes_change_along_the_page_and_borders_stay_inside() {
    let (mut s, id) = frame(json!([
        square(json!({"x": 30, "motion": {"scaleX": [{"time": 0, "value": 1}, {"time": 1, "value": 0.4}], "rotation": [{"time": 0, "value": 0}, {"time": 2, "value": 60}]}})),
        square(json!({"x": 130, "fills": [], "strokes": "#AA00AA", "strokeWeight": 8, "strokeAlign": "INSIDE", "cornerRadius": 12, "motion": {"trimEnd": [{"time": 0, "value": 0.2}, {"time": 1.5, "value": 1}]}})),
    ]));
    same(&mut s, &id, &TIMES, 0.006);
}

#[test]
fn paints_forms_and_lines_change() {
    let gradient = json!([{"type": "GRADIENT_LINEAR", "angle": 30, "stops": [{"position": 0, "color": "#FF0000"}, {"position": 1, "color": "#0000FF80"}]}]);
    let round = json!([{"type": "GRADIENT_RADIAL", "stops": [{"position": 0, "color": "#FFFF00"}, {"position": 1, "color": "#008800"}]}]);
    let (mut s, id) = frame(json!([
        square(json!({"motion": {"fills/0/color": [{"time": 0, "value": "#FF0000"}, {"time": 1, "value": "#00FF00"}], "cornerRadius": [{"time": 0, "value": 0}, {"time": 1, "value": 20}]}})),
        square(json!({"x": 70, "width": 60, "fills": gradient, "motion": {"scaleX": [{"time": 0, "value": 1}, {"time": 1, "value": 0.4}]}})),
        square(json!({"type": "ELLIPSE", "x": 140, "width": 50, "height": 20, "fills": round, "motion": {"y": [{"time": 0.5, "value": 0}, {"time": 1, "value": 30}]}})),
        {"type": "VECTOR", "x": 10, "y": 80, "width": 180, "height": 10, "svgPath": "M0 10C60 -10 120 30 180 0", "fills": [], "strokes": "#000000", "strokeWeight": 4, "motion": {"trimEnd": [{"time": 0, "value": 0}, {"time": 1, "value": 1}], "strokeWeight": [{"time": 1, "value": 4}, {"time": 1.5, "value": 8}]}},
        {"type": "ELLIPSE", "x": 80, "y": 4, "width": 20, "height": 20, "fills": [], "strokes": "#AA00AA", "strokeWeight": 3, "strokeAlign": "CENTER", "motion": {"trimStart": [{"time": 0, "value": 0}, {"time": 1, "value": 0.9}], "trimEnd": [{"time": 0, "value": 0.25}, {"time": 1, "value": 0.15}]}},
    ]));
    let out = same(&mut s, &id, &TIMES, 0.004).to_string();
    // A line that draws itself is one line, not a new outline for every frame.
    assert!(out.contains(r#""ty":"tm""#) && out.len() < 40_000, "{}", out.len());
}

#[test]
fn what_is_inside_what_goes_along_and_is_cut() {
    let (mut s, id) = frame(json!([
        {"type": "FRAME", "name": "안쪽", "x": 20, "y": 10, "width": 80, "height": 80, "cornerRadius": 20, "clipsContent": true, "fills": "#DDDDDD", "opacity": 0.5,
            "motion": {"rotation": [{"time": 0, "value": 0}, {"time": 1, "value": 45}]},
            "children": [square(json!({"motion": {"x": [{"time": 0, "value": -60}, {"time": 2, "value": 60, "easing": "LINEAR"}]}}))]},
        {"type": "ELLIPSE", "name": "가림", "x": 120, "y": 20, "width": 60, "height": 60, "fills": "#000000", "isMask": true, "maskType": "ALPHA", "motion": {"scaleX": [{"time": 0, "value": 1}, {"time": 1, "value": -1}]}},
        square(json!({"x": 130, "width": 60, "height": 60, "fills": "#FF8800"})),
    ]));
    let out = same(&mut s, &id, &TIMES, 0.006).to_string();
    // A plain mask is an outline to stay within. One that is not takes a layer that hides.
    assert!(!out.contains(r#""tt":"#));
    let found = call(&mut s, "query_nodes", json!({"name": "가림"}));
    call(&mut s, "update_node", json!({"id": found["nodes"][0]["id"], "set": {"opacity": 0.5}}));
    assert!(same(&mut s, &id, &TIMES, 0.006).to_string().contains(r#""tt":1"#));
}

#[test]
fn effects_pictures_and_letters_are_kept() {
    let mut s = session_for_tests();
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_fn(8, 8, |x, y| image::Rgba([(x * 30) as u8, (y * 30) as u8, 200, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let (hash, _) = s.take_image(png.get_ref()).unwrap();
    let made = call(&mut s, "create_node", json!({"type": "FRAME", "name": "장면", "width": 200, "height": 100, "fills": "#FFFFFF", "clipsContent": true, "children": [
        square(json!({"effects": [{"type": "DROP_SHADOW", "color": "#00000080", "offset": {"x": 6, "y": 6}, "radius": 8}], "motion": {"y": [{"time": 0, "value": 0}, {"time": 1, "value": 20}]}})),
        square(json!({"x": 80, "fills": [{"type": "IMAGE", "image": hash, "scaleMode": "FILL"}], "motion": {"scaleX": [{"time": 0, "value": 1}, {"time": 1, "value": 0.5}]}})),
        square(json!({"x": 140, "effects": [{"type": "LAYER_BLUR", "radius": 4}], "motion": {"effects/0/radius": [{"time": 0, "value": 0}, {"time": 1, "value": 10}]}})),
        {"type": "TEXT", "x": 10, "y": 4, "characters": "글자 Text", "fontSize": 16, "fills": "#222222", "motion": {"x": [{"time": 0, "value": 0}, {"time": 1, "value": 30, "easing": "HOLD"}],
            "y": [{"time": 0, "value": -20}, {"time": 1.5, "value": 0, "easing": {"stiffness": 600, "damping": 15}}]}},
    ]}));
    let id = made["id"].clone();
    let out = same(&mut s, &id, &[0.0, 0.5, 0.95, 1.05, 1.9], 0.012);
    assert!(out["assets"].as_array().unwrap().iter().any(|a| a["p"].as_str().is_some_and(|p| p.starts_with("data:image/png;base64,"))));

    // Packed, the picture is a file of its own and everything opens the same.
    let packed = s.export(&json!({"id": id, "format": "DOTLOTTIE", "cropped": true})).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&packed.bytes)).unwrap();
    let names: Vec<String> = (0..zip.len()).map(|i| zip.by_index(i).unwrap().name().unwrap().into_owned()).collect();
    assert_eq!(names, ["manifest.json", "a/animation.json", "i/image_0.png"]);
    let mut other = Session::blank(Fonts::new(false));
    let again = other.import(&packed.bytes, &json!({})).unwrap();
    assert_eq!(again["skipped"], json!({}));
    let differs = picture(&mut s, &id, 0.5).pixels().zip(picture(&mut other, &again["ids"][0], 0.5).pixels()).filter(|(a, b)| a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > 40)).count();
    assert!(differs < 240, "{differs}");
}
