//! Pictures behind an element.

use super::look::{content, get};
use super::value::{Units, commas, px, words};
use crate::{api::Session, import::drawing::Drawing, text::Fonts};
use serde_json::{Value, json};
use std::io::Cursor;

/// Longest side in pixels of a drawing that becomes a picture, and the most pixels to a unit of it.
const LONGEST: f64 = 1024.0;
const SHARPEST: f64 = 4.0;
/// A smaller picture that is shown once is an icon, which would be stretched over the element.
const ICON: f32 = 200.0;

/// A picture as an entry of the drawing.
#[derive(Debug, Clone)]
pub struct Backdrop {
    name: String,
    size: [f32; 2],
    /// Pixels to a unit, which is one for anything but an SVG.
    sharpness: f32,
}

/// An SVG as a PNG with this many pixels to a unit.
fn raster(svg: &[u8]) -> Option<(Vec<u8>, f32)> {
    let mut session = Session::blank(Fonts::new(false));
    let made = session.call("import_svg", &json!({"svg": std::str::from_utf8(svg).ok()?})).ok()?;
    let frame = session.call("get_node", &json!({"id": made["id"]})).ok()?;
    let longest = frame["width"].as_f64()?.max(frame["height"].as_f64()?);
    let scale = (LONGEST / longest.max(1.0)).min(SHARPEST);
    let file = session.export(&json!({"ids": [made["id"]], "scale": scale, "cropped": true})).ok()?;
    Some((file.bytes, scale as f32))
}

/// The picture at an address, when it is there and can be shown.
pub fn find(url: &str, drawing: &mut Drawing) -> Option<Backdrop> {
    if let Some(known) = drawing.backdrops.get(url) {
        return Some(known.clone());
    }
    let Some((kind, bytes)) = content(url, drawing) else {
        drawing.skip("picture that is not a data URL");
        return None;
    };
    let read = if kind.starts_with("image/svg") { raster(&bytes) } else { Some((bytes, 1.0)) };
    let sized = read.and_then(|(bytes, sharpness)| {
        let (w, h) = image::ImageReader::new(Cursor::new(&bytes)).with_guessed_format().ok()?.into_dimensions().ok()?;
        (w > 0 && h > 0).then(|| (bytes, sharpness, [w, h].map(|side| side as f32 / sharpness)))
    });
    let Some((bytes, sharpness, size)) = sized else {
        drawing.skip(&format!("picture of the kind {}", kind.strip_prefix("image/").unwrap_or(&kind)));
        return None;
    };
    let found = Backdrop { name: format!("html {}", drawing.pictures.len() + 1), size, sharpness };
    drawing.pictures.push((found.name.clone(), bytes));
    drawing.backdrops.insert(url.to_owned(), found.clone());
    Some(found)
}

/// The paint for a picture in the layer `nth` of a background. `None` for what would cover too much.
pub fn paint(found: Backdrop, layer: &str, nth: usize, style: &super::cascade::Style, u: Units, drawing: &mut Drawing) -> Option<Value> {
    let short = words(layer).into_iter().filter(|w| !w.starts_with("url(")).collect::<Vec<_>>().join(" ");
    let (place, after) = short.split_once('/').unwrap_or((&short, ""));
    // Each longhand has a list too, which begins again when it is shorter.
    let listed = |key: &str| commas(get(style, key)).into_iter().cycle().nth(nth).unwrap_or_default();
    let size = words(Some(listed("background-size")).filter(|s| !s.is_empty()).unwrap_or(after));
    let image = |mode: &str| Some(json!({"type": "IMAGE", "image": found.name, "scaleMode": mode}));
    match size[..] {
        ["cover", ..] => return image("FILL"),
        ["contain", ..] => return image("FIT"),
        // Without a part to show, the whole picture takes the shape of the layer.
        ["100%", "100%", ..] => return image("CROP"),
        [first, ..] if first.ends_with('%') => return image("FILL"),
        _ => {}
    }
    let side = |i: usize| size.get(i).and_then(|v| px(v, Units { full: None, ..u })).filter(|n| *n > 0.0);
    let ratio = found.size[1] / found.size[0];
    let wide = side(0).or_else(|| side(1).map(|tall| tall / ratio)).unwrap_or(found.size[0]);
    let is_once = [listed("background-repeat"), &short].iter().any(|v| v.contains("no-repeat"));
    let is_icon = is_once && wide.max(side(1).unwrap_or(wide * ratio)) < ICON;
    // One of many pictures in a sheet is moved into sight.
    let is_moved = [listed("background-position"), place].iter().any(|v| words(v).iter().any(|w| px(w, u).is_some_and(|n| n < 0.0)));
    if is_icon || is_moved {
        drawing.skip("background picture in one place");
        return None;
    }
    if is_once {
        return image("FILL");
    }
    Some(json!({"type": "IMAGE", "image": found.name, "scaleMode": "TILE", "scale": wide / (found.size[0] * found.sharpness)}))
}
