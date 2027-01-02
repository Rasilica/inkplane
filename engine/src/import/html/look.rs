//! Fills, borders, corners and effects from a computed style.

use super::backdrop;
use super::cascade::Style;
use super::value::{Units, call, color, commas, px, words};
use crate::import::drawing::Drawing;
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde_json::{Value, json};

pub fn get<'a>(style: &'a Style, key: &str) -> &'a str {
    style.get(key).map_or("", |v| v.trim())
}

pub fn units(style: &Style, viewport: super::Viewport, full: Option<f32>) -> Units {
    Units { em: get(style, "font-size").trim_end_matches("px").parse().unwrap_or(16.0), viewport, full }
}

pub fn ink(style: &Style) -> String {
    color(get(style, "color"), "#000000FF").unwrap_or_else(|| "#000000FF".into())
}

/// A color of the style that can be seen.
pub fn seen(style: &Style, key: &str) -> Option<String> {
    color(get(style, key), &ink(style)).filter(|c| !c.ends_with("00"))
}

pub fn len(style: &Style, key: &str, u: Units) -> f32 {
    px(get(style, key), u).unwrap_or(0.0)
}

pub fn borders(style: &Style, u: Units) -> [f32; 4] {
    ["top", "right", "bottom", "left"].map(|side| {
        if matches!(get(style, &format!("border-{side}-style")), "" | "none" | "hidden") {
            return 0.0;
        }
        match get(style, &format!("border-{side}-width")) {
            "thin" => 1.0,
            "medium" | "" => 3.0,
            "thick" => 5.0,
            w => px(w, u).unwrap_or(0.0).max(0.0),
        }
    })
}

fn angle(word: &str) -> Option<f32> {
    if let Some(side) = word.strip_prefix("to ") {
        let has = |s: &str| side.contains(s);
        return Some(match (has("top"), has("right"), has("bottom"), has("left")) {
            (true, true, ..) => 45.0,
            (_, true, true, _) => 135.0,
            (_, _, true, true) => 225.0,
            (true, _, _, true) => 315.0,
            (true, ..) => 0.0,
            (_, true, ..) => 90.0,
            (_, _, _, true) => 270.0,
            _ => 180.0,
        });
    }
    let word = word.strip_prefix("from ").unwrap_or(word).split(" at ").next()?;
    word.strip_suffix("deg").and_then(|v| v.parse().ok()).or_else(|| word.strip_suffix("turn").and_then(|v| v.parse::<f32>().ok()).map(|v| v * 360.0))
}

fn gradient(name: &str, inside: &str, ink: &str) -> Option<Value> {
    if name.starts_with("repeating-") {
        return None;
    }
    let kind = if name.ends_with("linear-gradient") {
        "GRADIENT_LINEAR"
    } else if name.ends_with("radial-gradient") {
        "GRADIENT_RADIAL"
    } else if name.ends_with("conic-gradient") {
        "GRADIENT_ANGULAR"
    } else {
        return None;
    };
    let mut parts = commas(inside);
    let mut turn = 180.0;
    if parts.first().is_some_and(|p| words(p).first().is_none_or(|w| color(w, ink).is_none())) {
        turn = angle(parts.remove(0)).unwrap_or(180.0);
    }
    let mut stops: Vec<(String, Option<f32>)> = Vec::new();
    for part in parts.iter().take(64) {
        let w = words(part);
        let Some(c) = w.first().and_then(|w| color(w, ink)) else { continue };
        let at = |s: &str| s.strip_suffix('%').and_then(|v| v.parse::<f32>().ok()).map(|v| v / 100.0).or_else(|| s.strip_suffix("deg").and_then(|v| v.parse::<f32>().ok()).map(|v| v / 360.0));
        stops.push((c.clone(), w.get(1).and_then(|s| at(s))));
        if let Some(second) = w.get(2).and_then(|s| at(s)) {
            stops.push((c, Some(second)));
        }
    }
    let count = stops.len();
    if count < 2 {
        return None;
    }
    // Stops without a place are spread between their neighbours.
    stops[0].1.get_or_insert(0.0);
    stops[count - 1].1.get_or_insert(1.0);
    let mut last = 0;
    for i in 1..count {
        if let Some(at) = stops[i].1 {
            let from = stops[last].1.unwrap_or(0.0);
            for (j, stop) in stops[last + 1..i].iter_mut().enumerate() {
                stop.1 = Some(from + (at - from) * (j + 1) as f32 / (i - last) as f32);
            }
            last = i;
        }
    }
    let stops: Vec<Value> = stops.iter().map(|s| json!({"position": s.1.unwrap_or(0.0).clamp(0.0, 1.0), "color": s.0})).collect();
    let mut paint = json!({"type": kind, "stops": stops});
    if kind == "GRADIENT_LINEAR" {
        paint["angle"] = json!(turn - 90.0);
    }
    Some(paint)
}

/// The kind and the bytes of a picture that is in the address itself or came with the page.
pub fn content(url: &str, drawing: &Drawing) -> Option<(String, Vec<u8>)> {
    let Some(data) = url.strip_prefix("data:") else {
        return drawing.files.get(url).map(|(kind, bytes)| (kind.to_owned(), bytes.to_vec()));
    };
    let (head, body) = data.split_once(',')?;
    let kind = head.split(';').next().unwrap_or_default().to_ascii_lowercase();
    let bytes = if head.ends_with(";base64") { BASE64_STANDARD.decode(body.trim()).ok()? } else { plain(body) };
    Some((kind, bytes))
}

/// The bytes of an address, where `%20` is a space.
fn plain(text: &str) -> Vec<u8> {
    let (bytes, mut out, mut i) = (text.as_bytes(), Vec::new(), 0);
    while i < bytes.len() {
        let code = (bytes[i] == b'%').then(|| text.get(i + 1..i + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok())).flatten();
        out.push(code.unwrap_or(bytes[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    out
}

/// Stands in for a picture that cannot be shown.
const MISSING: &str = "#CCCCCCFF";

/// The paint of a picture at `url`; a gray one stands in for what would have to be fetched.
pub fn picture(url: &str, fit: &str, drawing: &mut Drawing) -> Value {
    let Some((kind, bytes)) = content(url, drawing) else {
        drawing.skip("picture that is not a data URL");
        return json!(MISSING);
    };
    if image::guess_format(&bytes).is_err() {
        drawing.skip(&format!("picture of the kind {}", kind.strip_prefix("image/").unwrap_or(&kind)));
        return json!(MISSING);
    }
    let name = format!("html {}", drawing.pictures.len() + 1);
    drawing.pictures.push((name.clone(), bytes));
    json!({"type": "IMAGE", "image": name, "scaleMode": if fit == "contain" { "FIT" } else { "FILL" }})
}

/// Fills from back to front.
pub fn fills(style: &Style, u: Units, drawing: &mut Drawing) -> Vec<Value> {
    let mut out = Vec::new();
    let background = get(style, "background-image");
    let layers = commas(background);
    let own = seen(style, "background-color");
    // The shorthand keeps its color in the last layer.
    let short = || layers.last().and_then(|l| words(l).iter().find_map(|w| color(w, &ink(style)))).filter(|c| !c.ends_with("00"));
    let base = if style.get("background-color").is_some_and(|c| c.is_empty()) { short() } else { own };
    out.extend(base.map(Value::from));
    for (nth, layer) in layers.iter().enumerate().rev() {
        let Some((name, inside)) = words(layer).into_iter().find_map(call) else { continue };
        if name == "url" {
            out.extend(match backdrop::find(inside.trim_matches(['"', '\'', ' ']), drawing) {
                Some(found) => backdrop::paint(found, layer, nth, style, u, drawing),
                None => out.is_empty().then(|| MISSING.into()),
            });
        } else if name.contains("gradient") {
            match gradient(name, inside, &ink(style)) {
                Some(paint) => out.push(paint),
                None => drawing.skip("gradient"),
            }
        }
    }
    out
}

fn shadow(part: &str, kind: &str, style: &Style, u: Units) -> Option<Value> {
    let (mut lengths, mut tint, mut inner) = (Vec::new(), ink(style), false);
    for w in words(part) {
        if w == "inset" {
            inner = true;
        } else if let Some(n) = px(w, u) {
            lengths.push(n);
        } else if let Some(c) = color(w, &ink(style)) {
            tint = c;
        }
    }
    let at = |i: usize| lengths.get(i).copied().unwrap_or(0.0);
    (lengths.len() >= 2).then(|| {
        let kind = if inner { "INNER_SHADOW" } else { kind };
        json!({"type": kind, "color": tint, "offset": {"x": at(0), "y": at(1)}, "radius": at(2).max(0.0), "spread": at(3)})
    })
}

pub fn effects(style: &Style, u: Units, drawing: &mut Drawing) -> Vec<Value> {
    let shadows = get(style, "box-shadow");
    let mut out: Vec<Value> = commas(shadows).iter().take(16).filter_map(|p| shadow(p, "DROP_SHADOW", style, u)).collect();
    for (key, blur) in [("filter", "LAYER_BLUR"), ("backdrop-filter", "BACKGROUND_BLUR")] {
        for part in words(get(style, key)) {
            match call(part) {
                Some(("blur", r)) => out.push(json!({"type": blur, "radius": px(r, u).unwrap_or(0.0).max(0.0)})),
                Some(("drop-shadow", s)) => out.extend(shadow(s, "DROP_SHADOW", style, u)),
                _ if part != "none" => drawing.skip("css filter"),
                _ => {}
            }
        }
    }
    out
}

/// Everything about how the box of an element is painted.
pub fn apply(made: &mut Value, style: &Style, u: Units, drawing: &mut Drawing) {
    let clipped = get(style, "background-clip") == "text";
    let fills = if clipped { Vec::new() } else { fills(style, u, drawing) };
    made["fills"] = json!(fills);
    let sides = borders(style, u);
    let side = sides.iter().position(|w| *w > 0.0);
    if let Some(i) = side {
        let name = ["top", "right", "bottom", "left"][i];
        made["strokes"] = json!(seen(style, &format!("border-{name}-color")).into_iter().collect::<Vec<_>>());
        made["strokeAlign"] = json!("INSIDE");
        if sides.iter().all(|w| *w == sides[0]) {
            made["strokeWeight"] = json!(sides[0]);
        } else {
            made["strokeWeights"] = json!(sides);
        }
        if matches!(get(style, &format!("border-{name}-style")), "dashed" | "dotted") {
            made["dashPattern"] = json!([sides[i] * 3.0, sides[i] * 2.0]);
        }
    } else if !matches!(get(style, "outline-style"), "" | "none")
        && let Some(c) = seen(style, "outline-color")
    {
        made["strokes"] = json!([c]);
        made["strokeAlign"] = json!("OUTSIDE");
        made["strokeWeight"] = json!(px(get(style, "outline-width"), u).unwrap_or(3.0).max(0.0));
    }
    let radius = get(style, "border-radius").split('/').next().unwrap_or("");
    let corner = |v: &str| px(v, Units { full: u.full.or(Some(100.0)), ..u }).unwrap_or(0.0).clamp(0.0, 10_000.0);
    let mut corners = super::cascade::around(radius).map(|v| corner(&v));
    for (i, key) in ["top-left", "top-right", "bottom-right", "bottom-left"].iter().enumerate() {
        if let Some(v) = style.get(&format!("border-{key}-radius")) {
            corners[i] = corner(v);
        }
    }
    if corners.iter().any(|c| *c > 0.0) {
        made["cornerRadius"] = json!(corners);
    }
    common(made, style, u, drawing);
}

/// What any layer can have, text included.
pub fn common(made: &mut Value, style: &Style, u: Units, drawing: &mut Drawing) {
    let effects = effects(style, u, drawing);
    if !effects.is_empty() {
        made["effects"] = json!(effects);
    }
    if let Ok(opacity) = get(style, "opacity").parse::<f32>() {
        made["opacity"] = json!(opacity.clamp(0.0, 1.0));
    }
    let blend = get(style, "mix-blend-mode");
    if !matches!(blend, "" | "normal") {
        made["blendMode"] = json!(blend.to_ascii_uppercase().replace('-', "_"));
    }
    if get(style, "visibility") == "hidden" {
        made["visible"] = json!(false);
    }
    for part in words(get(style, "transform")) {
        match call(part) {
            // CSS turns clockwise.
            Some(("rotate", a)) => made["rotation"] = json!(-angle(a).unwrap_or(0.0)),
            Some((name, _)) if name.starts_with("translate") => {}
            _ if part != "none" => drawing.skip("css transform"),
            _ => {}
        }
    }
}
