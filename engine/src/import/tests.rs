use super::{
    outline::{Known, recognize},
    svg,
};
use crate::{
    api::Session,
    edit::Branch,
    fig::Origin,
    node::*,
    text::{Fonts, Texts},
};
use kurbo::{BezPath, Rect};
use serde_json::{Value, json};

fn fonts() -> Fonts {
    let mut fonts = Fonts::new(false);
    fonts.add(include_bytes!("../../assets/fonts/Inter.ttf").to_vec());
    fonts.add(include_bytes!("../../assets/fonts/NotoSansKR.ttf").to_vec());
    fonts
}

fn read(inner: &str) -> svg::Drawing {
    let source = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="200" height="100">{inner}</svg>"#);
    svg::read(&source, &Origin::blank(), &mut Texts::new(fonts())).unwrap()
}

fn one(inner: &str) -> Branch {
    let mut found = read(inner);
    assert_eq!(found.layers.len(), 1, "{:?}", found.layers);
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
    found.layers.remove(0)
}

fn known(path: &str) -> Option<Known> {
    recognize(&BezPath::from_svg(path).unwrap())
}

#[test]
fn boxes_and_ellipses_are_found_among_outlines() {
    let area = Rect::new(0.0, 0.0, 40.0, 20.0);
    assert_eq!(known("M0 0H40V20H0Z"), Some(Known::Box(area, [0.0; 4])));
    assert_eq!(known("M40 20V0H0V20Z"), Some(Known::Box(area, [0.0; 4])));
    assert_eq!(known("M0 0H40V20H0V10Z"), Some(Known::Box(area, [0.0; 4])));
    let Some(Known::Box(_, radii)) = known("M5 0H40V10A10 10 0 0 1 30 20H0V5A5 5 0 0 1 5 0Z") else { panic!("no box") };
    assert!([5.0, 0.0, 10.0, 0.0].iter().zip(radii).all(|(a, b): (&f64, f64)| (a - b).abs() < 1e-6), "{radii:?}");
    assert!(matches!(known("M0 10A20 10 0 0 1 40 10A20 10 0 0 1 0 10Z"), Some(Known::Ellipse(_))));
    for other in ["M0 0L40 20H0Z", "M0 0H40V20H0", "M0 0H40V20H20V10H0Z", "M0 0H40V20H0ZM5 5H10V10H5Z", "M0 0H40", "M0 0H40V20A20 20 0 0 0 20 0H0Z"] {
        assert_eq!(known(other), None, "{other}");
    }
}

#[test]
fn shapes_keep_their_kind_name_and_turn() {
    let layer = one(r##"<rect id="card" x="10" y="20" width="30" height="40" rx="6" fill="#f00" stroke="blue" stroke-width="2" transform="rotate(30) scale(2)"/>"##).node;
    assert_eq!((layer.kind, &*layer.name, layer.size, layer.corners), (Kind::Rectangle, "card", [60.0, 80.0], [12.0; 4]));
    assert!((layer.transform.rotation().abs() - 30.0).abs() < 1e-3, "{}", layer.transform.rotation());
    assert_eq!((layer.stroke.weight, layer.stroke.align), (4.0, StrokeAlign::Center));
    assert_eq!(one(r#"<circle cx="50" cy="50" r="10"/>"#).node.kind, Kind::Ellipse);
    assert_eq!(one(r#"<path d="M0 0L10 10H0Z"/>"#).node.kind, Kind::Vector);
    // An open line is filled up to the chord, but has no border there.
    let open = read(r#"<path d="M0 0L10 10H0" fill="lime" stroke="red"/>"#).layers;
    assert_eq!(open.iter().map(|b| (b.node.fills.len(), b.node.strokes.len())).collect::<Vec<_>>(), [(1, 0), (0, 1)]);
    assert_eq!(one(r#"<path d="M0 0L10 10H0M5 5L6 6"/>"#).node.fills.len(), 1);
    // The border is behind the fill, which takes two layers.
    assert_eq!(read(r#"<path d="M0 0L10 10H0Z" stroke="red" paint-order="stroke"/>"#).layers.len(), 2);
}

#[test]
fn text_stays_text_with_its_styles_and_lines() {
    let found = read(
        r##"<style>.t { font: ignored; font-family: "Inter"; font-size: 20px } text { fill: #112233 }</style>
        <text class="t" x="100" y="40" text-anchor="middle" letter-spacing=".1em">가격 <tspan font-weight="bold" fill="#ff0000">₩9,900</tspan>
        </text>
        <text x="10" y="60" font-size="10">첫 줄<tspan x="10" dy="1.5em">둘째 줄</tspan><tspan x="10" y="90">셋째 줄</tspan></text>"##,
    );
    let [price, lines] = &found.layers[..] else { panic!("{:?}", found.layers) };
    let text = price.node.text().unwrap();
    assert_eq!((&*text.characters, text.style.size, &*text.style.font.family), ("가격 ₩9,900", 20.0, "Inter"));
    assert_eq!((text.runs.len(), text.runs[0].start, &*text.runs[0].style.font.style), (1, 3, "Bold"));
    assert_eq!(text.style.letter_spacing, Length::px(2.0));
    assert_eq!(price.node.fills[0].color, Rgba([17.0 / 255.0, 34.0 / 255.0, 51.0 / 255.0, 1.0]));
    assert_eq!(text.runs[0].style.fills.as_ref().unwrap()[0].color, Rgba([1.0, 0.0, 0.0, 1.0]));
    // It is centered on x.
    assert!((price.node.transform.x() + f64::from(price.node.size[0]) / 2.0 - 100.0).abs() < 0.01);
    let text = lines.node.text().unwrap();
    assert_eq!((&*text.characters, text.style.line_height), ("첫 줄\n둘째 줄\n셋째 줄", Length::px(15.0)));
}

#[test]
fn clips_masks_and_groups_become_layers_that_do_the_same() {
    let clip = r#"<clipPath id="c"><rect width="50" height="50"/></clipPath><clipPath id="o"><circle cx="20" cy="20" r="20"/></clipPath>"#;
    let frame = one(&format!(r#"{clip}<g clip-path="url(#c)"><rect x="40" y="10" width="30" height="30"/></g>"#));
    assert_eq!((frame.node.kind, frame.node.clips, frame.inside.len()), (Kind::Frame, true, 1));
    // A clip that hides nothing is left out.
    assert_eq!(one(&format!(r#"{clip}<g clip-path="url(#c)"><rect x="10" y="10" width="30" height="30"/></g>"#)).node.kind, Kind::Rectangle);
    let group = one(&format!(r#"{clip}<g clip-path="url(#o)"><rect width="50" height="50"/></g>"#));
    assert_eq!((group.node.kind, group.inside[0].node.mask), (Kind::Group, Some(MaskKind::Alpha)));
    let masked = one(r#"<mask id="m"><rect width="50" height="50" fill="white"/></mask><g mask="url(#m)" opacity=".5"><rect width="50" height="50"/></g>"#);
    assert_eq!((masked.node.opacity, masked.inside[0].node.mask), (0.5, Some(MaskKind::Luminance)));
    let plain = one(r#"<g opacity=".5"><rect width="50" height="50" opacity=".5"/></g>"#);
    assert_eq!((plain.node.kind, plain.node.opacity), (Kind::Rectangle, 0.25));
}

#[test]
fn filters_of_design_tools_become_effects() {
    let shadow = r#"<filter id="f" x="0" y="0" width="200" height="200" filterUnits="userSpaceOnUse" color-interpolation-filters="sRGB">
        <feFlood flood-opacity="0" result="BackgroundImageFix"/>
        <feColorMatrix in="SourceAlpha" type="matrix" values="0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 127 0" result="hardAlpha"/>
        <feOffset dy="4"/><feGaussianBlur stdDeviation="5"/><feComposite in2="hardAlpha" operator="out"/>
        <feColorMatrix type="matrix" values="0 0 0 0 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0.25 0"/>
        <feBlend mode="normal" in2="BackgroundImageFix" result="effect1"/>
        <feBlend mode="normal" in="SourceGraphic" in2="effect1" result="shape"/>
        <feColorMatrix in="SourceAlpha" type="matrix" values="0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 127 0" result="hardAlpha"/>
        <feOffset dx="1"/><feGaussianBlur stdDeviation="2"/><feComposite in2="hardAlpha" operator="arithmetic" k2="-1" k3="1"/>
        <feColorMatrix type="matrix" values="0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0.5 0"/>
        <feBlend mode="normal" in2="shape" result="effect2"/></filter>"#;
    let effects = one(&format!(r#"{shadow}<g filter="url(#f)"><rect width="50" height="50"/></g>"#)).node.effects.clone();
    let [drop, inner] = &effects[..] else { panic!("{effects:?}") };
    assert_eq!((drop.kind, drop.offset, drop.radius, drop.color), (EffectKind::DropShadow, [0.0, 4.0], 10.0, Rgba([1.0, 0.0, 0.0, 0.25])));
    assert_eq!((inner.kind, inner.offset, inner.radius), (EffectKind::InnerShadow, [1.0, 0.0], 4.0));
    let css = one(r#"<rect width="50" height="50" style="filter: drop-shadow(2px 3px 4px red) "/>"#).node.effects.clone();
    assert_eq!((css.len(), css[0].offset, css[0].radius), (1, [2.0, 3.0], 8.0));
    let blurred = one(r#"<rect width="50" height="50" style="filter: blur(3px)"/>"#).node.effects.clone();
    assert_eq!((blurred[0].kind, blurred[0].radius), (EffectKind::LayerBlur, 6.0));
    let odd = read(r#"<filter id="f"><feTurbulence baseFrequency=".1"/></filter><rect width="50" height="50" filter="url(#f)"/>"#);
    assert_eq!(odd.skipped.get("filters"), Some(&1));
}

#[test]
fn nothing_outside_the_file_is_read_and_broken_files_are_refused() {
    let found = read(r#"<image href="/etc/hosts" width="10" height="10"/><image href="https://example.com/a.png" width="10" height="10"/>"#);
    assert_eq!((found.layers.len(), found.skipped.get("pictures outside the file")), (0, Some(&2)));
    let mut texts = Texts::new(fonts());
    for broken in ["", "hello", "<svg", "<html/>", r#"<svg xmlns="http://www.w3.org/2000/svg"><g></svg>"#] {
        assert!(svg::read(broken, &Origin::blank(), &mut texts).is_err(), "{broken}");
    }
    // Entities that would unfold to billions of characters.
    let lines: String = (1..12).map(|i| format!("<!ENTITY a{i} \"{}\">", format!("&a{};", i - 1).repeat(10))).collect();
    let bomb = format!("<!DOCTYPE svg [<!ENTITY a0 \"ha\">{lines}]><svg xmlns=\"http://www.w3.org/2000/svg\"><text>&a11;</text></svg>");
    assert!(svg::read(&bomb, &Origin::blank(), &mut texts).is_err());
    let nested = format!("<svg xmlns=\"http://www.w3.org/2000/svg\">{}{}</svg>", "<g opacity='.9'>".repeat(5000), "</g>".repeat(5000));
    assert!(svg::read(&nested, &Origin::blank(), &mut texts).is_err());
}

#[test]
fn an_import_is_one_step_and_can_be_edited() {
    let mut s = Session::blank(fonts());
    let source = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="48"><title>Icon</title><g id="mark"><path d="M2 2L12 20L22 2Z" fill="#333"/><rect x="4" y="4" width="4" height="4"/></g></svg>"##;
    let made = s.call("import_svg", &json!({"svg": source, "x": 30, "y": 10})).unwrap();
    let frame = s.call("get_node", &json!({"id": made["id"], "depth": 3})).unwrap();
    assert_eq!((frame["name"].as_str(), frame["x"].as_f64(), frame["width"].as_f64()), (Some("Icon"), Some(30.0), Some(48.0)));
    let group = &frame["children"][0];
    assert_eq!((group["type"].as_str(), group["x"].as_f64(), group["width"].as_f64()), (Some("GROUP"), Some(4.0), Some(40.0)), "{frame}");
    let points = s.call("get_vector", &json!({"id": group["children"][0]["id"]})).unwrap();
    assert_eq!(points["vertices"].as_array().map(Vec::len), Some(3));
    s.call("undo", &Value::Null).unwrap();
    assert!(s.call("get_node", &json!({"id": made["id"]})).is_err());
    assert!(s.call("import_svg", &json!({"svg": "<nothing/>"})).unwrap_err().contains("cannot be read"));
}
