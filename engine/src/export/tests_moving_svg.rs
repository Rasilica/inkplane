//! The animations of an SVG are played here as the SMIL they are, and every moment has to look
//! like the layer does then.

use crate::{
    api::{Session, session_for_tests},
    ease,
    text::Fonts,
};
use kurbo::BezPath;
use serde_json::{Value, json};
use std::fmt::Write as _;

fn call(s: &mut Session, name: &str, args: Value) -> Value {
    s.call(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The value of an animation at a share of its time.
fn value(node: roxmltree::Node, share: f64) -> String {
    let list = |name: &str| node.attribute(name).unwrap_or_default().split(';').map(str::to_owned).collect::<Vec<_>>();
    let values = list("values");
    let times: Vec<f64> = list("keyTimes").iter().map(|t| t.parse().unwrap()).collect();
    assert!(values.len() == times.len() && times[0] == 0.0 && times.is_sorted(), "{node:?}");
    let at = times.iter().rposition(|t| *t <= share).unwrap();
    if node.attribute("calcMode") == Some("discrete") || at + 1 == times.len() {
        return values[at].clone();
    }
    assert_eq!(times.last(), Some(&1.0));
    let mut t = (share - times[at]) / (times[at + 1] - times[at]);
    if node.attribute("calcMode") == Some("spline") {
        let curves = list("keySplines");
        assert_eq!(curves.len() + 1, times.len());
        let c: Vec<f64> = curves[at].split(' ').map(|v| v.parse().unwrap()).collect();
        assert!(c.iter().all(|v| (0.0..=1.0).contains(v)));
        t = ease::curve([c[0], c[1], c[2], c[3]], t);
    }
    mixed(&values[at], &values[at + 1], t)
}

/// Every number between those of two texts.
fn mixed(a: &str, b: &str, t: f64) -> String {
    if let (Some(a), Some(b)) = (a.strip_prefix('#'), b.strip_prefix('#')) {
        let part = |s: &str, i: usize| f64::from(u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap());
        return (0..3).fold("#".into(), |out, i| format!("{out}{:02X}", (part(a, i) + (part(b, i) - part(a, i)) * t).round() as u8));
    }
    let parts = |s: &str| {
        let mut out: Vec<String> = vec![String::new()];
        for c in s.chars() {
            let is_number = |c: char| c.is_ascii_digit() || c == '.' || c == '-';
            let last = out.last_mut().unwrap();
            if last.chars().last().is_some_and(|l| is_number(l) != is_number(c)) { out.push(c.into()) } else { last.push(c) }
        }
        out
    };
    let (a, b) = (parts(a), parts(b));
    assert_eq!(a.len(), b.len());
    let one = |(a, b): (&String, &String)| match (a.parse::<f64>(), b.parse::<f64>()) {
        (Ok(a), Ok(b)) => (a + (b - a) * t).to_string(),
        _ => {
            assert_eq!(a, b);
            a.clone()
        }
    };
    a.iter().zip(&b).map(one).collect()
}

/// The drawing as it is at a share of its time, without animations.
fn still(node: roxmltree::Node, share: f64, out: &mut String) {
    let mut own: Vec<(String, String)> = node.attributes().map(|a| (a.name().to_owned(), a.value().to_owned())).collect();
    for child in node.children().filter(|c| c.tag_name().name().starts_with("animate")) {
        let name = child.attribute("attributeName").unwrap();
        let mut now = value(child, share);
        let found = own.iter_mut().find(|(n, _)| n == name).expect("it has a first value");
        if let Some(kind) = child.attribute("type") {
            now = format!("{kind}({now})");
            if child.attribute("additive") == Some("sum") {
                now = format!("{} {now}", found.1);
            }
        }
        found.1 = now;
    }
    let get = |name: &str| own.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
    // What a browser does with a dash on a line whose length is called one.
    if get("pathLength").is_some() {
        let first = |v: String| v.split(' ').next().unwrap().parse::<f64>().unwrap();
        let (length, start) = (first(get("stroke-dasharray").unwrap()), -first(get("stroke-dashoffset").unwrap()));
        let path = BezPath::from_svg(&get("d").unwrap()).unwrap();
        let end = start + length;
        let path = crate::geometry::trimmed(&path, [start, if end > 1.0 { end - 1.0 } else { end }]);
        own.retain(|(n, _)| !matches!(n.as_str(), "d" | "pathLength" | "stroke-dasharray" | "stroke-dashoffset"));
        own.push(("d".into(), path.to_svg()));
    }
    let name = node.tag_name().name();
    write!(out, "<{name}").unwrap();
    if name == "svg" {
        out.push_str(" xmlns=\"http://www.w3.org/2000/svg\"");
    }
    own.iter().for_each(|(name, value)| write!(out, " {name}=\"{value}\"").unwrap());
    out.push('>');
    node.children().filter(|c| c.is_element() && !c.tag_name().name().starts_with("animate")).for_each(|c| still(c, share, out));
    write!(out, "</{name}>").unwrap();
}

fn picture(s: &mut Session, id: &Value, time: f64) -> image::RgbaImage {
    let file = s.export(&json!({"id": id, "time": time, "cropped": true, "background": "#FFFFFF"})).unwrap();
    image::load_from_memory(&file.bytes).unwrap().to_rgba8()
}

fn frame(children: Value, timeline: Value) -> (Session, Value) {
    let mut s = session_for_tests();
    let made = call(&mut s, "create_node", json!({"type": "FRAME", "name": "장면", "x": 40, "y": 30, "width": 200, "height": 100, "fills": "#FFFFFF", "clipsContent": true, "timeline": timeline, "children": children}));
    (s, made["id"].clone())
}

/// What is saved of a moving frame of two seconds, when it looks the same at some moments.
#[track_caller]
fn same(s: &mut Session, id: &Value, most: f64) -> String {
    let file = s.export(&json!({"id": id, "format": "SVG", "animated": true, "cropped": true})).unwrap();
    assert_eq!(file.size, [200, 100]);
    let out = String::from_utf8(file.bytes).unwrap();
    let parsed = roxmltree::Document::parse(&out).unwrap_or_else(|e| panic!("{e}\n{out}"));
    for time in [0.0, 0.3, 0.75, 1.2, 1.9] {
        let mut now = String::new();
        still(parsed.root_element(), time / 2.0, &mut now);
        let mut other = Session::blank(Fonts::new(false));
        let made = call(&mut other, "import_svg", json!({"svg": now}));
        let (a, b) = (picture(s, id, time), picture(&mut other, &made["id"], 0.0));
        assert_eq!(a.dimensions(), b.dimensions());
        let far = a.pixels().zip(b.pixels()).filter(|(a, b)| a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > 40)).count();
        let share = far as f64 / 20_000.0;
        if share > most {
            a.save("/tmp/svg-a.png").unwrap();
            b.save("/tmp/svg-b.png").unwrap();
            panic!("at {time}: {share} of the pixels differ\n{}\n{}", out.chars().take(4000).collect::<String>(), now.chars().take(3000).collect::<String>());
        }
    }
    out
}

fn square(more: Value) -> Value {
    let mut out = json!({"type": "RECTANGLE", "name": "상자", "x": 20, "y": 30, "width": 40, "height": 40, "fills": "#3366FF"});
    out.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    out
}

fn keys(list: &[(f64, f64)]) -> Value {
    list.iter().map(|(time, value)| json!({"time": time, "value": value})).collect()
}

#[test]
fn a_movement_is_one_animation_for_each_part_of_it() {
    let (mut s, id) = frame(json!([
        square(json!({"motion": {"x": keys(&[(0.0, 0.0), (1.0, 100.0)])}})),
        square(json!({"x": 120, "motion": {"rotation": keys(&[(0.0, 0.0), (1.0, 360.0)]), "scaleX": keys(&[(0.5, 1.0), (1.5, 0.3)]), "opacity": [{"time": 1, "value": 1}, {"time": 1.5, "value": 0.25, "easing": "HOLD"}]}})),
    ]), json!({"duration": 2, "loop": false}));
    let out = same(&mut s, &id, 0.003);
    assert!(out.contains(r#"type="translate" values="20 30;120 30;120 30" keyTimes="0;0.5;1" dur="2s" fill="freeze" calcMode="spline" keySplines="0.42 0 0.58 1;0 0 1 1""#), "{out}");
    assert!(out.contains(r#"type="rotate" additive="sum" values="0;360;360""#), "{out}");
    assert!(out.contains(r#"<animate attributeName="opacity" values="1;1;0.25;0.25" keyTimes="0;0.75;0.75;1""#), "{out}");
    // Without `animated`, or without movement, it is an ordinary SVG.
    let plain = s.export(&json!({"id": id, "format": "SVG"})).unwrap();
    assert!(!String::from_utf8(plain.bytes).unwrap().contains("<animate"));
}

#[test]
fn sizes_change_along_the_page_and_borders_stay_inside() {
    let (mut s, id) = frame(json!([
        square(json!({"x": 30, "rotation": 30, "motion": {"scaleX": keys(&[(0.0, 1.0), (1.0, 0.4)]), "rotation": keys(&[(0.0, 0.0), (2.0, 60.0)])}})),
        square(json!({"x": 130, "fills": [], "strokes": "#AA00AA", "strokeWeight": 8, "strokeAlign": "INSIDE", "cornerRadius": 12, "motion": {"trimEnd": keys(&[(0.0, 0.2), (1.5, 1.0)])}})),
    ]), json!({"duration": 2}));
    same(&mut s, &id, 0.004);
}

#[test]
fn paints_forms_and_lines_change() {
    let stops = |a: &str, b: &str| json!([{"position": 0, "color": a}, {"position": 1, "color": b}]);
    let (mut s, id) = frame(json!([
        square(json!({"motion": {"fills/0/color": [{"time": 0, "value": "#FF0000"}, {"time": 1, "value": "#00FF0080"}], "cornerRadius": keys(&[(0.0, 0.0), (1.0, 20.0)])}})),
        square(json!({"x": 70, "width": 60, "fills": [{"type": "GRADIENT_LINEAR", "angle": 30, "stops": stops("#FF0000", "#0000FF80")}], "motion": {"width": keys(&[(0.0, 60.0), (1.0, 20.0)]), "rotation": keys(&[(0.0, 0.0), (1.0, 40.0)])}})),
        square(json!({"type": "ELLIPSE", "x": 140, "width": 50, "height": 20, "fills": [{"type": "GRADIENT_RADIAL", "stops": stops("#FFFF00", "#008800")}], "motion": {"height": keys(&[(0.5, 20.0), (1.0, 50.0)])}})),
        {"type": "VECTOR", "x": 10, "y": 80, "width": 180, "height": 10, "svgPath": "M0 10C60 -10 120 30 180 0", "fills": [], "strokes": "#000000", "strokeWeight": 4, "strokeCap": "ROUND", "motion": {"trimEnd": keys(&[(0.0, 0.0), (1.0, 1.0)]), "strokeWeight": keys(&[(1.0, 4.0), (1.5, 8.0)])}},
        {"type": "ELLIPSE", "x": 80, "y": 4, "width": 20, "height": 20, "fills": [], "strokes": "#AA00AA", "strokeWeight": 3, "strokeAlign": "CENTER", "motion": {"trimStart": keys(&[(0.0, 0.0), (1.0, 0.9)]), "trimEnd": keys(&[(0.0, 0.25), (1.0, 0.15)])}},
        {"type": "RECTANGLE", "x": 110, "y": 4, "width": 20, "height": 20, "fills": [], "strokes": "#AA00AA", "strokeWeight": 3, "strokeAlign": "CENTER", "motion": {"trimEnd": keys(&[(0.0, 0.0), (1.0, 1.0)])}},
    ]), json!({"duration": 2, "loop": true}));
    let out = same(&mut s, &id, 0.004);
    assert!(out.contains("pathLength=\"1\"") && out.contains("repeatCount=\"indefinite\"") && out.len() < 60_000, "{}", out.len());
    // A line without length is hidden, as its round ends would be a dot, and a whole box has no gap.
    assert!(out.contains(r#"<animate attributeName="visibility" calcMode="discrete" values="hidden;visible" keyTimes="0;"#), "{out}");
    assert!(out.contains(r#"<animate attributeName="display" calcMode="discrete" values="none;inline" keyTimes="0;0.5""#), "{out}");
}

#[test]
fn what_is_inside_what_goes_along_and_is_cut() {
    let (mut s, id) = frame(json!([
        {"type": "FRAME", "name": "안쪽 <1>", "x": 20, "y": 10, "width": 80, "height": 80, "cornerRadius": 20, "clipsContent": true, "fills": "#DDDDDD", "opacity": 0.5,
            "motion": {"rotation": keys(&[(0.0, 0.0), (1.0, 45.0)])},
            "children": [square(json!({"blendMode": "MULTIPLY", "motion": {"x": [{"time": 0, "value": -60}, {"time": 2, "value": 60, "easing": [0.3, -0.6, 0.6, 1.5]}]}}))]},
        {"type": "ELLIPSE", "name": "가림", "x": 120, "y": 20, "width": 60, "height": 60, "fills": "#000000", "isMask": true, "maskType": "ALPHA", "opacity": 0.5, "motion": {"scaleX": keys(&[(0.0, 1.0), (1.0, -1.0)])}},
        square(json!({"x": 130, "width": 60, "height": 60, "fills": "#FF8800"})),
    ]), json!({"duration": 2}));
    let out = same(&mut s, &id, 0.006);
    assert!(out.contains("mask-type:alpha") && out.contains("mix-blend-mode:multiply"));
    let named = s.export(&json!({"id": id, "format": "SVG", "animated": true, "names": true})).unwrap();
    assert!(String::from_utf8(named.bytes).unwrap().contains("id=\"안쪽 &lt;1&gt;\""));
}

#[test]
fn effects_pictures_and_letters_are_kept() {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_fn(8, 8, |x, y| image::Rgba([(x * 30) as u8, (y * 30) as u8, 200, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let (mut s, id) = frame(json!([
        square(json!({"effects": [{"type": "DROP_SHADOW", "color": "#00000080", "offset": {"x": 6, "y": 6}, "radius": 8}], "motion": {"y": keys(&[(0.0, 0.0), (1.0, 20.0)]), "effects/0/offsetX": keys(&[(0.0, 6.0), (1.0, -6.0)])}})),
        {"type": "GROUP", "children": [square(json!({"x": 60, "y": 60, "width": 20, "height": 20})), square(json!({"x": 70, "y": 70, "width": 20, "height": 20, "fills": "#FF000080"}))],
            "effects": [{"type": "DROP_SHADOW", "color": "#00000080", "offset": {"x": 6, "y": 6}, "radius": 8}], "motion": {"effects/0/offsetX": keys(&[(0.0, 6.0), (1.0, -6.0)])}},
        square(json!({"x": 140, "effects": [{"type": "LAYER_BLUR", "radius": 4}], "motion": {"effects/0/radius": keys(&[(0.0, 0.0), (1.0, 10.0)])}})),
        {"type": "TEXT", "x": 10, "y": 4, "characters": "글자 Text", "fontSize": 16, "fills": "#222222", "motion": {"x": [{"time": 0, "value": 0}, {"time": 1, "value": 30, "easing": "HOLD"}]}},
    ]), json!({"duration": 2}));
    let (hash, _) = s.take_image(png.get_ref()).unwrap();
    let more = square(json!({"parent": id, "x": 80, "fills": [{"type": "IMAGE", "image": hash, "scaleMode": "FILL"}], "motion": {"scaleX": keys(&[(0.0, 1.0), (1.0, 0.5)])}}));
    call(&mut s, "create_node", more);
    let out = same(&mut s, &id, 0.012);
    assert!(out.contains("data:image/png;base64,") && out.contains(r#"<animate attributeName="stdDeviation""#) && out.contains(r#"<animate attributeName="dx""#), "{}", &out[..5000]);
}
