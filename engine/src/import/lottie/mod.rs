//! Lottie animations and the archives that hold several of them.
//!
//! Written from the specification of the Lottie Animation Community. Everything keeps moving: a
//! transform that changes becomes a frame that turns about its center, and what a layer changes
//! becomes the keyframes of its own motion.

mod anim;
mod content;
mod layers;
mod masks;
mod look;
mod outline;
mod place;
mod shapes;

use super::drawing::{Drawing, LARGEST, Zip, bytes_of};
use anim::Clock;
use layers::{Comp, Files, Reader};
use kurbo::Affine;
use serde::{Deserialize, de::IgnoredAny};
use serde_json::{Value, json};
use shapes::Maker;

/// Space between the animations of one archive.
const GAP: f64 = 100.0;

/// What every animation has and no document of another kind.
#[derive(Deserialize)]
struct Head {
    #[serde(rename = "layers")]
    _layers: Vec<IgnoredAny>,
    #[serde(rename = "fr")]
    _rate: f64,
    #[serde(rename = "op")]
    _end: f64,
}

/// Whether a JSON text is an animation rather than a drawing of another kind.
pub fn is_animation(text: &str) -> bool {
    serde_json::from_str::<Head>(text.trim_start_matches('\u{feff}')).is_ok()
}

pub fn read(bytes: &[u8]) -> Result<Drawing, String> {
    if bytes.len() > LARGEST {
        return Err("the file is too large".into());
    }
    let document = parse(bytes)?;
    let mut drawing = Drawing::default();
    let frame = animation(&document, "Animation", &Files::new(), &mut drawing)?;
    drawing.pages = vec![("Animation".into(), vec![frame])];
    Ok(drawing)
}

/// The names of the animations of an archive, or nothing for one of another kind.
fn listed(zip: &Zip) -> Vec<String> {
    let mut names = within(zip, ["animations/", "a/"]);
    names.retain(|name| name.ends_with(".json"));
    names
}

fn within(zip: &Zip, folders: [&str; 2]) -> Vec<String> {
    let names = zip.file_names().filter_map(|name| Some(name.ok()?.into_owned()));
    let mut names: Vec<String> = names.filter(|name| folders.iter().any(|f| name.starts_with(f)) && !name.ends_with('/')).collect();
    names.sort();
    names
}

pub fn is_archive(zip: &Zip) -> bool {
    zip.index_for_name("manifest.json").is_some() && !listed(zip).is_empty()
}

pub fn from_archive(mut zip: Zip) -> Result<Drawing, String> {
    let mut left = LARGEST;
    let manifest: Value = serde_json::from_slice(&bytes_of(&mut zip, "manifest.json", &mut left)?).map_err(|e| format!("the manifest is not JSON: {e}"))?;
    let mut drawing = Drawing::default();
    for (key, what) in [("stateMachines", "state machine"), ("themes", "theme")] {
        if manifest[key].as_array().is_some_and(|l| !l.is_empty()) {
            drawing.skip(what);
        }
    }
    let mut files = Files::new();
    for path in within(&zip, ["images/", "i/"]) {
        let bytes = bytes_of(&mut zip, &path, &mut left)?;
        files.insert(path.rsplit('/').next().unwrap_or(&path).to_owned(), bytes);
    }
    let mut frames = Vec::new();
    let mut x = 0.0;
    for name in listed(&zip) {
        let document = parse(&bytes_of(&mut zip, &name, &mut left)?)?;
        let title = name.rsplit('/').next().unwrap_or(&name).trim_end_matches(".json").to_owned();
        let mut frame = animation(&document, &title, &files, &mut drawing)?;
        frame["x"] = json!(x);
        x += frame["width"].as_f64().unwrap_or(0.0) + GAP;
        frames.push(frame);
    }
    drawing.pages = vec![("Animations".into(), frames)];
    Ok(drawing)
}

fn parse(bytes: &[u8]) -> Result<Value, String> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let mut document: Value = serde_json::from_slice(bytes).map_err(|e| format!("the animation is not JSON: {e}"))?;
    if document["slots"].is_object() {
        let slots = document["slots"].take();
        fill(&mut document, &slots);
    }
    Ok(document)
}

/// Put the values of slots where they are named.
fn fill(value: &mut Value, slots: &Value) {
    match value {
        Value::Array(list) => list.iter_mut().for_each(|v| fill(v, slots)),
        Value::Object(map) => {
            let given = map.get("sid").and_then(Value::as_str).map(|id| &slots[id]["p"]);
            if let Some(Value::Object(given)) = given {
                map.extend(given.clone());
            }
            map.values_mut().for_each(|v| fill(v, slots));
        }
        _ => {}
    }
}

fn animation(document: &Value, title: &str, files: &Files, drawing: &mut Drawing) -> Result<Value, String> {
    let number = |key: &str| document[key].as_f64().unwrap_or(0.0);
    let (rate, from, to, width, height) = (number("fr"), number("ip"), number("op"), number("w"), number("h"));
    let Some(layers) = document["layers"].as_array() else { return Err("this is not a Lottie animation".into()) };
    if !(rate > 0.0 && to > from && (1.0..=1e5).contains(&width) && (1.0..=1e5).contains(&height)) {
        return Err("the animation has no size or no length".into());
    }
    let end = ((to - from) / rate).clamp(0.05, crate::motion::LONGEST);
    let assets = document["assets"].as_array().into_iter().flatten().filter_map(|a| Some((a["id"].as_str()?, a))).collect();
    let mut reader = Reader {
        maker: Maker { drawing: std::mem::take(drawing), end, step: 1.0 / rate, count: 0 },
        assets,
        fonts: &document["fonts"],
        files,
    };
    let clock = Clock::new(-from / rate, 1.0 / rate);
    let pieces = reader.comp(&Comp { layers, clock, by: Affine::IDENTITY, depth: 0 });
    *drawing = reader.maker.drawing;
    let children: Vec<Value> = pieces?.into_iter().map(|p| p.json).collect();
    let name = document["nm"].as_str().filter(|n| !n.is_empty()).unwrap_or(title);
    Ok(json!({"type": "FRAME", "name": name, "x": 0, "y": 0, "width": width, "height": height, "fills": [], "clipsContent": true, "children": children,
        "timeline": {"duration": anim::Mix::show(&end), "loop": true, "autoplay": true}}))
}
