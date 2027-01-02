use super::*;
use crate::{api::Session, text::Fonts};
use serde_json::{Value, json};
use std::sync::Arc;

fn session() -> Session {
    let mut fonts = Fonts::new(false);
    fonts.add(include_bytes!("../../assets/fonts/Inter.ttf").to_vec());
    fonts.add(include_bytes!("../../assets/fonts/NotoSansKR.ttf").to_vec());
    Session::blank(fonts)
}

/// A frame of 200 by 160 with the given layers.
fn board(s: &mut Session, children: Value) -> Id {
    let spec = json!({"type": "FRAME", "width": 200, "height": 160, "fills": "#F4F4F0", "children": children});
    s.call("create_node", &spec).unwrap()["id"].as_str().unwrap().parse().unwrap()
}

fn picture(s: &mut Session) -> String {
    let pixels = image::RgbaImage::from_fn(24, 16, |x, y| {
        image::Rgba([(x * 10) as u8, (y * 15) as u8, if (x / 4 + y / 4) % 2 == 0 { 220 } else { 40 }, 255])
    });
    s.ed.origin.add_image(&raster::encode_png(&pixels, &raster::Space::default()).unwrap()).to_string()
}

fn from_svg(svg: &[u8], [w, h]: [u32; 2]) -> Vec<[u8; 4]> {
    let tree = resvg::usvg::Tree::from_data(svg, &Default::default(), &Default::default()).unwrap();
    let mut out = resvg::tiny_skia::Pixmap::new(w, h).unwrap();
    let scale = resvg::tiny_skia::Transform::from_scale(w as f32 / tree.size().width(), h as f32 / tree.size().height());
    resvg::render(&tree, scale, &mut out.as_mut());
    out.pixels().iter().map(|p| [p.red(), p.green(), p.blue(), p.alpha()]).collect()
}

fn from_pdf(pdf: Vec<u8>, scale: f32) -> Vec<[u8; 4]> {
    let pdf = hayro::hayro_syntax::Pdf::new(Arc::new(pdf)).unwrap();
    let page = &pdf.pages()[0];
    let settings = hayro::RenderSettings { hinting: false, ..Default::default() };
    let size = hayro::PixmapSettings { x_scale: scale, y_scale: scale, ..Default::default() };
    let out = hayro::render(page, &hayro::RenderCache::new(), &Default::default(), &settings, &size);
    out.data().iter().map(|p| [p.r, p.g, p.b, p.a]).collect()
}

/// The drawing read as layers and drawn by the engine.
fn imported(svg: &str, scale: f64) -> Vec<[u8; 4]> {
    let mut s = session();
    let made = s.call("import_svg", &json!({"svg": svg})).unwrap();
    assert_eq!(made["skipped"], json!({}), "{made}");
    let id: Id = made["id"].as_str().unwrap().parse().unwrap();
    let options = Options { scale: Scale::By(scale), cropped: true, ..Options::default() };
    let png = export(&mut s.ed, &mut s.renderer, &[id], &options).unwrap();
    image::load_from_memory(&png.bytes).unwrap().into_rgba8().pixels().map(|p| p.0).collect()
}

fn save(name: &str, bytes: &[u8]) {
    if let Some(folder) = std::env::var_os("INKPLANE_KEEP") {
        std::fs::write(std::path::Path::new(&folder).join(name), bytes).unwrap();
    }
}

/// Share of pixels where a drawing differs visibly from what the canvas shows.
fn differs(name: &str, s: &mut Session, id: Id) -> [f64; 3] {
    let mut run = |format: Format| {
        let options = Options { format, scale: Scale::By(2.0), cropped: true, ..Options::default() };
        export(&mut s.ed, &mut s.renderer, &[id], &options).unwrap()
    };
    let (png, svg, pdf) = (run(Format::Png), run(Format::Svg), run(Format::Pdf));
    save(&format!("{name}.png"), &png.bytes);
    save(&format!("{name}.svg"), &svg.bytes);
    save(&format!("{name}.pdf"), &pdf.bytes);
    let want = image::load_from_memory(&png.bytes).unwrap().into_rgba8();
    let share = |kind: &str, got: Vec<[u8; 4]>| {
        let shown = image::RgbaImage::from_raw(png.size[0], png.size[1], got.concat()).unwrap();
        save(&format!("{name}-{kind}.png"), &raster::encode_png(&shown, &raster::Space::default()).unwrap());
        assert_eq!(got.len(), want.pixels().len(), "{name} has another size");
        let far = got.iter().zip(want.pixels()).filter(|(a, b)| a.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > 24)).count();
        far as f64 / got.len() as f64
    };
    let back = imported(std::str::from_utf8(&svg.bytes).unwrap(), 2.0);
    [share("svg", from_svg(&svg.bytes, png.size)), share("pdf", from_pdf(pdf.bytes, 2.0)), share("back", back)]
}

#[track_caller]
fn same(name: &str, limits: [f64; 3], children: Value) {
    let mut s = session();
    same_in(&mut s, name, limits, children);
}

#[track_caller]
fn same_in(s: &mut Session, name: &str, limits: [f64; 3], children: Value) {
    let id = board(s, children);
    let found = differs(name, s, id);
    assert!(found[0] <= limits[0] && found[1] <= limits[1] && found[2] <= limits[2], "{name}: svg {:.4}, pdf {:.4}, read back {:.4}", found[0], found[1], found[2]);
}

#[test]
fn shapes_strokes_and_corners_look_the_same_in_every_format() {
    same("shapes", [0.004, 0.004, 0.004], json!([
        {"type": "RECTANGLE", "x": 10, "y": 10, "width": 60, "height": 40, "cornerRadius": [4, 12, 20, 0], "fills": "#3355EE"},
        {"type": "ELLIPSE", "x": 80, "y": 10, "width": 50, "height": 50, "fills": "#EE335580", "strokes": "#111111", "strokeWeight": 4, "strokeAlign": "OUTSIDE"},
        {"type": "STAR", "x": 140, "y": 10, "width": 50, "height": 50, "rotation": 20, "fills": "#FFBB00", "strokes": "#884400", "strokeWeight": 3, "strokeAlign": "INSIDE"},
        {"type": "LINE", "x": 10, "y": 80, "width": 120, "height": 0, "strokes": "#118844", "strokeWeight": 3, "dashPattern": [8, 5]},
        {"type": "ARROW", "x": 10, "y": 100, "width": 120, "height": 0, "strokes": "#222222", "strokeWeight": 2},
        {"type": "POLYGON", "x": 140, "y": 90, "width": 40, "height": 40, "fills": [], "strokes": "#000000", "strokeWeight": 5},
    ]));
}

#[test]
fn gradients_keep_their_direction_and_shape() {
    let stops = json!([{"position": 0, "color": "#FF3366"}, {"position": 0.6, "color": "#3366FF"}, {"position": 1, "color": "#33FFCC40"}]);
    let paint = |kind: &str| json!({"type": kind, "stops": stops, "angle": 30});
    same("gradients", [0.01, 0.01, 0.01], json!([
        {"type": "RECTANGLE", "x": 5, "y": 5, "width": 90, "height": 70, "fills": [paint("GRADIENT_LINEAR")]},
        {"type": "ELLIPSE", "x": 105, "y": 5, "width": 90, "height": 70, "fills": [paint("GRADIENT_RADIAL")]},
        {"type": "RECTANGLE", "x": 5, "y": 85, "width": 90, "height": 70, "rotation": 5, "fills": [paint("GRADIENT_ANGULAR")]},
        {"type": "RECTANGLE", "x": 105, "y": 85, "width": 90, "height": 70, "fills": [paint("GRADIENT_DIAMOND")]},
    ]));
}

#[test]
fn text_is_drawn_in_place_with_its_styles() {
    let mut s = session();
    let children = json!([
        {"type": "TEXT", "x": 10, "y": 10, "characters": "한글과 English 日本", "fontSize": 18, "fontWeight": 600, "fills": "#112244"},
        {"type": "TEXT", "x": 10, "y": 45, "width": 170, "characters": "여러 줄로 이어지는 문장이 폭에 맞춰 넘어갑니다.", "fontSize": 13, "fills": "#993311", "textDecoration": "UNDERLINE"},
        {"type": "TEXT", "x": 10, "y": 110, "characters": "Gradient", "fontSize": 28, "fills": [{"type": "GRADIENT_LINEAR", "stops": [{"position": 0, "color": "#FF0055"}, {"position": 1, "color": "#0055FF"}]}]},
    ]);
    same_in(&mut s, "text", [0.012, 0.025, 0.012], children);
}

#[test]
fn pictures_are_cropped_tiled_and_turned() {
    let mut s = session();
    let hash = picture(&mut s);
    let paint = |mode: &str, more: Value| {
        let mut out = json!({"type": "IMAGE", "image": hash, "scaleMode": mode});
        out.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        out
    };
    // Both readers smooth enlarged pictures in their own way, so only the place is compared strictly.
    same_in(&mut s, "pictures", [0.06, 0.10, 0.06], json!([
        {"type": "RECTANGLE", "x": 5, "y": 5, "width": 90, "height": 70, "cornerRadius": 16, "fills": [paint("FILL", json!({}))]},
        {"type": "RECTANGLE", "x": 105, "y": 5, "width": 90, "height": 70, "fills": ["#DDDDDD", paint("FIT", json!({"rotation": 90}))]},
        {"type": "RECTANGLE", "x": 5, "y": 85, "width": 90, "height": 70, "fills": [paint("TILE", json!({"scale": 1.0}))]},
        {"type": "ELLIPSE", "x": 105, "y": 85, "width": 90, "height": 70, "fills": [paint("CROP", json!({"opacity": 0.6}))]},
    ]));
}

#[test]
fn shadows_and_blurs_look_the_same() {
    let drop = |more: Value| {
        let mut out = json!({"type": "DROP_SHADOW", "color": "#00000066", "offset": {"x": 3, "y": 6}, "radius": 10});
        out.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        out
    };
    same("shadows", [0.01, 0.01, 0.01], json!([
        {"type": "RECTANGLE", "x": 15, "y": 15, "width": 60, "height": 40, "cornerRadius": 8, "fills": "#FFFFFF", "effects": [drop(json!({})), drop(json!({"radius": 2, "spread": 1}))]},
        {"type": "ELLIPSE", "x": 95, "y": 15, "width": 60, "height": 40, "fills": "#3366FF80", "effects": [drop(json!({"color": "#FF0000AA"}))]},
        {"type": "TEXT", "x": 15, "y": 75, "characters": "그림자", "fontSize": 26, "fills": "#222222", "effects": [drop(json!({"radius": 4}))]},
        {"type": "RECTANGLE", "x": 95, "y": 75, "width": 60, "height": 30, "cornerRadius": 6, "fills": "#EEEEEE", "effects": [{"type": "INNER_SHADOW", "color": "#00000099", "offset": {"x": 0, "y": 3}, "radius": 6}]},
        {"type": "RECTANGLE", "x": 20, "y": 120, "width": 50, "height": 25, "fills": "#22AA55", "effects": [{"type": "LAYER_BLUR", "radius": 6}]},
    ]));
}

/// What a shadow is of, what hides it and what an inner one lies on.
#[test]
fn shadows_of_strokes_children_and_clear_pictures_look_the_same() {
    let shadow = |kind: &str, spread: i32, behind: bool| json!([{"type": kind, "color": "#CC0044", "offset": {"x": 4, "y": 5}, "radius": 4, "spread": spread, "showShadowBehindNode": behind}]);
    let (drop, inner) = ("DROP_SHADOW", "INNER_SHADOW");
    let child = json!([{"type": "RECTANGLE", "x": 22, "y": 14, "width": 26, "height": 12, "fills": "#3366FF"}]);
    let mut s = session();
    let holes = image::RgbaImage::from_fn(24, 16, |x, _| image::Rgba([30, 140, 90, if (x / 6) % 2 == 0 { 255 } else { 0 }]));
    let holes = s.ed.origin.add_image(&raster::encode_png(&holes, &raster::Space::default()).unwrap()).to_string();
    let open = |more: Value| {
        let mut out = json!({"type": "FRAME", "width": 40, "height": 24, "clipsContent": false, "fills": "#FFFFFF", "strokes": "#111111", "strokeWeight": 4, "strokeAlign": "INSIDE", "children": child.clone()});
        out.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        out
    };
    let line = |more: Value| {
        let mut out = json!({"type": "RECTANGLE", "width": 40, "height": 24, "fills": [], "strokes": "#111111", "strokeWeight": 4, "strokeAlign": "INSIDE"});
        out.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        out
    };
    // As in Figma's files, the filter counts half-covered pixels at an edge as covered.
    same_in(&mut s, "casts", [0.015, 0.01, 0.01], json!([
        open(json!({"x": 8, "y": 8, "effects": shadow(drop, 0, false)})),
        open(json!({"x": 72, "y": 8, "effects": shadow(inner, 0, false)})),
        open(json!({"x": 136, "y": 8, "fills": [], "effects": shadow(drop, 0, false)})),
        line(json!({"x": 8, "y": 48, "effects": shadow(drop, 0, false)})),
        line(json!({"x": 72, "y": 48, "effects": shadow(drop, 3, true)})),
        line(json!({"x": 136, "y": 48, "effects": shadow(inner, 0, false)})),
        line(json!({"x": 8, "y": 88, "type": "ELLIPSE", "fills": "#FFCC0080", "strokeAlign": "OUTSIDE", "effects": shadow(drop, 2, false)})),
        line(json!({"x": 72, "y": 88, "strokes": [], "fills": [{"type": "IMAGE", "image": holes, "scaleMode": "FILL"}], "effects": shadow(drop, 0, false)})),
        line(json!({"x": 136, "y": 88, "type": "STAR", "fills": "#FFFFFF", "effects": shadow(inner, 0, false)})),
        open(json!({"x": 8, "y": 128, "clipsContent": true, "effects": shadow(inner, 0, false)})),
        {"type": "TEXT", "x": 72, "y": 122, "characters": "그림자", "fontSize": 24, "fills": "#22222280", "effects": shadow(drop, 0, false)},
    ]));
}

#[test]
fn masks_opacity_and_blend_modes_carry_over() {
    let gradient = json!([{"type": "GRADIENT_LINEAR", "stops": [{"position": 0, "color": "#000000"}, {"position": 1, "color": "#00000000"}]}]);
    same("masks", [0.01, 0.012, 0.01], json!([
        {"type": "FRAME", "x": 5, "y": 5, "width": 90, "height": 70, "fills": [], "children": [
            {"type": "ELLIPSE", "width": 90, "height": 70, "fills": gradient, "isMask": true},
            {"type": "RECTANGLE", "width": 90, "height": 70, "fills": "#CC2277"},
        ]},
        {"type": "FRAME", "x": 105, "y": 5, "width": 90, "height": 70, "cornerRadius": 20, "clipsContent": true, "fills": "#FFFFFF", "opacity": 0.6, "children": [
            {"type": "RECTANGLE", "x": -10, "y": 30, "width": 120, "height": 60, "fills": "#0088CC"},
            {"type": "RECTANGLE", "x": 20, "y": 10, "width": 40, "height": 40, "fills": "#FFCC00"},
        ]},
        {"type": "RECTANGLE", "x": 5, "y": 85, "width": 90, "height": 70, "fills": "#44BBFF"},
        {"type": "ELLIPSE", "x": 40, "y": 95, "width": 90, "height": 50, "fills": "#FFAA33", "blendMode": "MULTIPLY"},
        {"type": "FRAME", "x": 135, "y": 90, "width": 50, "height": 50, "rotation": 15, "fills": "#884499", "clipsContent": true, "children": [
            {"type": "ELLIPSE", "x": 20, "y": 20, "width": 60, "height": 60, "fills": "#FFFFFF"},
        ]},
    ]));
}

#[test]
fn glass_becomes_a_picture_but_the_text_on_it_stays_text() {
    let mut s = session();
    let id = board(&mut s, json!([
        {"type": "RECTANGLE", "x": 0, "y": 40, "width": 200, "height": 20, "fills": "#FF5522"},
        {"type": "ELLIPSE", "x": 90, "y": 20, "width": 90, "height": 90, "fills": "#2255FF"},
        {"type": "FRAME", "x": 30, "y": 30, "width": 140, "height": 80, "cornerRadius": 24, "fills": "#FFFFFF33", "effects": [{"type": "GLASS", "radius": 6, "depth": 16}], "children": [
            {"type": "TEXT", "x": 20, "y": 30, "characters": "유리 위 글자", "fontSize": 16, "fills": "#111111"},
        ]},
    ]));
    let found = differs("glass", &mut s, id);
    assert!(found[0] < 0.01 && found[1] < 0.012 && found[2] < 0.01, "{found:?}");
    let options = Options { format: Format::Svg, outline_text: false, ..Options::default() };
    let svg = String::from_utf8(export(&mut s.ed, &mut s.renderer, &[id], &options).unwrap().bytes).unwrap();
    assert!(svg.contains("유리 위 글자</text>") && svg.matches("<image").count() == 1, "{} bytes", svg.len());
}

#[test]
fn a_pdf_has_one_page_per_layer_and_keeps_the_characters() {
    let mut s = session();
    let one = board(&mut s, json!([{"type": "TEXT", "characters": "첫 쪽 Page", "fontSize": 20}]));
    let two = board(&mut s, json!([{"type": "RECTANGLE", "width": 20, "height": 20, "fills": "#FF0000"}]));
    let options = Options { format: Format::Pdf, ..Options::default() };
    let file = export(&mut s.ed, &mut s.renderer, &[one, two], &options).unwrap();
    save("pages.pdf", &file.bytes);
    let pdf = hayro::hayro_syntax::Pdf::new(Arc::new(file.bytes.clone())).unwrap();
    assert_eq!(pdf.pages().len(), 2);
    assert!(file.bytes.len() < 60_000, "only the used letters are embedded: {} bytes", file.bytes.len());
}

#[test]
fn sizes_follow_the_options() {
    let mut s = session();
    let id = board(&mut s, json!([]));
    let mut size = |options: Options| export(&mut s.ed, &mut s.renderer, &[id], &options).map(|f| f.size);
    assert_eq!(size(Options { scale: Scale::By(1.5), ..Options::default() }), Ok([300, 240]));
    assert_eq!(size(Options { scale: Scale::Width(50.0), ..Options::default() }), Ok([50, 40]));
    assert_eq!(size(Options { scale: Scale::Within(1000.0), ..Options::default() }), Ok([400, 320]));
    assert_eq!(size(Options { scale: Scale::By(1e9), ..Options::default() }).unwrap()[0], 11_180);
    assert_eq!(size(Options { area: Some(Rect::new(0.0, 0.0, 30.0, 20.0)), ..Options::default() }), Ok([30, 20]));
    assert!(size(Options { area: Some(Rect::ZERO), ..Options::default() }).is_err());
}

#[test]
fn jpegs_have_a_background_and_webp_keeps_transparency() {
    let mut s = session();
    let made = s.call("create_node", &json!({"type": "ELLIPSE", "width": 40, "height": 40, "fills": "#FF0000"})).unwrap();
    let id: Id = made["id"].as_str().unwrap().parse().unwrap();
    let mut corner = |format| {
        let file = export(&mut s.ed, &mut s.renderer, &[id], &Options { format, ..Options::default() }).unwrap();
        image::load_from_memory(&file.bytes).unwrap().into_rgba8().get_pixel(0, 0).0
    };
    assert_eq!(corner(Format::Webp), [0, 0, 0, 0]);
    assert!(corner(Format::Jpg).iter().all(|v| *v > 245));
}
