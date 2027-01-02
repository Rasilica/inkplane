//! A film as a Lottie animation (lottie.github.io/lottie-spec), or packed as a `.lottie` file.
//! Letters are outlines, so it looks the same without the fonts.

mod shapes;

use super::film::{
    Film,
    outline::{Contour, EACH, Outline},
    parts::{Group, Part, Picture, Place, Shape, Shown, reach},
    series::{Key, Pace, Score, Series},
};
use crate::node::Blend;
use base64::{Engine as _, prelude::BASE64_STANDARD};
use kurbo::{Affine, Rect, Vec2};
use rustc_hash::FxHashMap;
use serde_json::{Value, json};
use std::{io::Write as _, sync::Arc};

/// Frames in a second. Keyframes lie between them too.
const RATE: u32 = 60;
/// The blur of an effect for each unit of deviation.
const BLUR: f64 = 1.0 / 0.3;

/// How far numbers may be off: units of length, degrees, shares and percents.
mod slack {
    pub const LENGTH: f64 = 0.02;
    pub const TURN: f64 = 0.02;
    pub const SHARE: f64 = 0.0005;
    pub const PERCENT: f64 = 0.05;
}

/// The animation as JSON. Its pictures are inside, or beside it with `apart`.
pub fn write(film: &Film, name: &str) -> Vec<u8> {
    let mut writer = Writer::new(film, false);
    writer.document(name).to_string().into_bytes()
}

/// The animation with its pictures in an archive (dotlottie.io/spec/2.0).
pub fn pack(film: &Film, name: &str) -> Result<Vec<u8>, String> {
    let mut writer = Writer::new(film, true);
    let document = writer.document(name).to_string();
    let manifest = json!({"version": "2", "generator": "Inkplane", "animations": [{"id": "animation", "name": name}]}).to_string();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let fail = |e: std::io::Error| format!("the archive could not be written: {e}");
    let texts = [("manifest.json".to_owned(), manifest.as_bytes()), ("a/animation.json".to_owned(), document.as_bytes())];
    let pictures = writer.files.iter().map(|(name, bytes)| (format!("i/{name}"), &bytes[..]));
    for (path, bytes) in texts.into_iter().chain(pictures) {
        let options = zip::write::SimpleFileOptions::default().last_modified_time(zip::DateTime::default());
        zip.start_file(path, options).map_err(|e| fail(e.into()))?;
        zip.write_all(bytes).map_err(fail)?;
    }
    Ok(zip.finish().map_err(|e| fail(e.into()))?.into_inner())
}

/// At most three decimals, and none for whole numbers.
fn num(v: f64) -> Value {
    let v = (v * 1e3).round() / 1e3;
    if !v.is_finite() { json!(0) } else if v.fract() == 0.0 && v.abs() < 1e15 { json!(v as i64) } else { json!(v) }
}

fn list(values: &[f64]) -> Value {
    values.iter().map(|v| num(*v)).collect()
}

struct Writer<'a> {
    film: &'a Film,
    apart: bool,
    assets: Vec<Value>,
    files: Vec<(String, Arc<[u8]>)>,
    /// Pictures written so far, by the address of their bytes.
    pictures: FxHashMap<usize, String>,
    made: usize,
}

/// Layers of one composition, from back to front.
#[derive(Default)]
struct Comp {
    layers: Vec<Value>,
}

impl Comp {
    /// The number its next layer gets.
    fn next(&self) -> usize {
        self.layers.len() + 1
    }

    fn finish(mut self) -> Value {
        self.layers.reverse();
        self.layers.into()
    }
}

/// Where layers go: inside which other layer, and while what is shown.
#[derive(Clone, Copy, Default)]
struct Spot {
    parent: Option<usize>,
    shown: Shown,
}

impl Spot {
    fn within(self, shown: Shown) -> Self {
        let shown = match (self.shown, shown) {
            (Some(a), Some(b)) => Some((a.0.max(b.0), a.1.min(b.1))),
            (a, b) => a.or(b),
        };
        Self { shown, ..self }
    }
}

impl<'a> Writer<'a> {
    fn new(film: &'a Film, apart: bool) -> Self {
        Self { film, apart, assets: Vec::new(), files: Vec::new(), pictures: FxHashMap::default(), made: 0 }
    }

    fn document(&mut self, name: &str) -> Value {
        let film = self.film;
        let size = [film.area.width(), film.area.height()].map(|v| num((v - 1e-6).ceil().max(1.0)));
        let mut comp = Comp::default();
        let spot = self.shifted(&mut comp, Affine::translate(-film.area.origin().to_vec2()), Spot::default());
        self.parts(&film.parts, spot, &mut comp);
        let [width, height] = size;
        json!({"v": "5.9.0", "fr": RATE, "ip": 0, "op": num(film.end * f64::from(RATE)), "w": width, "h": height, "nm": name, "ddd": 0,
            "assets": std::mem::take(&mut self.assets), "layers": comp.finish()})
    }

    /// An invisible layer that carries others away.
    fn shifted(&mut self, comp: &mut Comp, by: Affine, spot: Spot) -> Spot {
        if by.translation().hypot() < 1e-9 {
            return spot;
        }
        self.carrier(comp, &Place::still(by), None, spot)
    }

    fn carrier(&mut self, comp: &mut Comp, place: &Place, name: Option<&str>, spot: Spot) -> Spot {
        let at = comp.next();
        let mut layer = self.layer(3, name.unwrap_or("Place"), place, None, spot, comp);
        layer["ks"]["o"] = json!({"a": 0, "k": 0});
        comp.layers.push(layer);
        Spot { parent: Some(at), ..spot }
    }

    fn layer(&self, kind: u8, name: &str, place: &Place, opacity: Option<&Series>, spot: Spot, comp: &Comp) -> Value {
        let (from, to) = spot.shown.unwrap_or((0.0, self.film.end));
        let mut out = json!({"ddd": 0, "ind": comp.next(), "ty": kind, "nm": name, "sr": 1, "ks": self.place(place, opacity), "ao": 0,
            "ip": num(from * f64::from(RATE)), "op": num(to * f64::from(RATE)), "st": 0, "bm": 0});
        if let Some(parent) = spot.parent {
            out["parent"] = json!(parent);
        }
        out
    }

    // ── Values ────────────────────────────────────────────────────────────

    fn prop(&self, series: &Series, slack: f64, show: impl Fn(&[f64]) -> Value) -> Value {
        property(series, &self.film.score, slack, show)
    }

    fn one(&self, series: &Series, slack: f64) -> Value {
        self.prop(series, slack, |v| num(v[0]))
    }

    fn many(&self, series: &Series, slack: f64) -> Value {
        self.prop(series, slack, list)
    }

    fn place(&self, place: &Place, opacity: Option<&Series>) -> Value {
        let point = |s: &Series| self.prop(s, slack::LENGTH, |v| list(&[v[0], v[1], 0.0]));
        let percent = |v: &[f64]| v.iter().map(|v| v * 100.0).collect::<Vec<_>>();
        let mut out = json!({
            "o": opacity.map_or(json!({"a": 0, "k": 100}), |o| self.one(&o.map(percent), slack::PERCENT)),
            "r": self.one(&place.turn, slack::TURN),
            "p": point(&place.position),
            "a": point(&place.anchor),
            "s": self.prop(&place.scale.map(percent), slack::PERCENT * place.scale.most(), |v| list(&[v[0], v[1], 100.0])),
        });
        if !place.lean.is(&[0.0]) {
            (out["sk"], out["sa"]) = (self.one(&place.lean, slack::TURN), json!({"a": 0, "k": 0}));
        }
        out
    }

    fn contour(&self, outline: &Outline, contour: &Contour) -> Value {
        self.prop(&outline.part(contour), slack::LENGTH, |points| {
            let each = || points.as_chunks::<EACH>().0.iter();
            let away = |at: usize| each().map(|p| list(&[p[at] - p[0], p[at + 1] - p[1]])).collect::<Value>();
            json!({"c": contour.closed, "v": each().map(|p| list(&p[..2])).collect::<Value>(), "i": away(2), "o": away(4)})
        })
    }

    // ── Layers ────────────────────────────────────────────────────────────

    fn parts(&mut self, parts: &[Part], spot: Spot, comp: &mut Comp) {
        let mut at = 0;
        while at < parts.len() {
            let run = alike(&parts[at..]);
            if let Some(Part::Shape(first)) = parts[at..at + run].first() {
                let mut layer = self.layer(4, "Shape", &Place::still(Affine::IDENTITY), None, spot.within(first.shown), comp);
                layer["shapes"] = self.shapes(&parts[at..at + run]);
                layer["bm"] = json!(mode(first.blend));
                comp.layers.push(layer);
                at += run;
                continue;
            }
            match &parts[at] {
                Part::Picture(picture) => self.picture(picture, spot, comp),
                Part::Group(group) => self.group(group, spot, comp),
                Part::Shape(_) => {}
            }
            at += 1;
        }
    }

    fn picture(&mut self, picture: &Picture, spot: Spot, comp: &mut Comp) {
        let asset = self.asset(picture);
        let mut layer = self.layer(2, "Picture", &picture.place, Some(&picture.opacity), spot.within(picture.shown), comp);
        layer["refId"] = asset.into();
        comp.layers.push(layer);
    }

    fn asset(&mut self, picture: &Picture) -> String {
        let key = picture.bytes.as_ptr() as usize;
        if let Some(id) = self.pictures.get(&key) {
            return id.clone();
        }
        let id = format!("image_{}", self.pictures.len());
        let mime = super::svg::mime(&picture.bytes);
        let [w, h] = picture.size;
        let mut asset = json!({"id": id, "w": w, "h": h, "u": "", "e": u8::from(!self.apart)});
        if self.apart {
            let file = format!("{id}.{}", mime.rsplit('/').next().unwrap_or("png"));
            asset["p"] = file.clone().into();
            self.files.push((file, picture.bytes.clone()));
        } else {
            asset["p"] = format!("data:{mime};base64,{}", BASE64_STANDARD.encode(&picture.bytes)).into();
        }
        self.assets.push(asset);
        self.pictures.insert(key, id.clone());
        id
    }

    fn group(&mut self, group: &Group, spot: Spot, comp: &mut Comp) {
        let spot = spot.within(group.shown);
        let name = group.name.as_deref();
        // Masks of layers add up, which several lines of one outline do not.
        let is_simple = group.clip.as_ref().is_none_or(|(outline, _)| outline.contours.len() == 1);
        let has_look = !group.opacity.is(&[1.0]) || mode(group.blend) != 0 || group.clip.is_some() || group.mask.is_some() || !group.blur.is(&[0.0]) || !group.shadows.is_empty();
        let is_shape = group.mask.is_none() && is_simple && alike(&group.items) == group.items.len() && matches!(&group.items[..], [Part::Shape(s), ..] if mode(s.blend) == 0 && s.shown.is_none());
        if !has_look && !is_shape {
            let inside = if group.place.is_nowhere() { spot } else { self.carrier(comp, &group.place, name, spot) };
            return self.parts(&group.items, inside, comp);
        }
        let mut from = Vec2::ZERO;
        let mut layer = if is_shape {
            let mut layer = self.layer(4, name.unwrap_or("Shape"), &group.place, Some(&group.opacity), spot, comp);
            layer["shapes"] = self.shapes(&group.items);
            layer
        } else {
            from = room(&group.items).origin().to_vec2();
            self.scene(&group.items, name.unwrap_or("Group"), &group.place, Some(&group.opacity), spot, comp)
        };
        layer["bm"] = json!(mode(group.blend));
        self.effects(group, &mut layer);
        if let Some((outline, _)) = group.clip.as_ref().filter(|_| is_simple) {
            let pt = self.contour(&outline.moved(-from), &outline.contours[0]);
            layer["hasMask"] = json!(true);
            layer["masksProperties"] = json!([{"inv": false, "mode": "a", "pt": pt, "o": {"a": 0, "k": 100}, "x": {"a": 0, "k": 0}, "nm": "Mask"}]);
        }
        // Another layer above hides parts of this one.
        let mattes: Vec<(Vec<Part>, bool)> = group.clip.iter().filter(|_| !is_simple).map(|(outline, even_odd)| {
            let white = Shape { outline: outline.clone(), even_odd: *even_odd, ..Shape::plain(&Rect::ZERO, vec![1.0; 4]) };
            (vec![Part::Shape(Box::new(white))], false)
        }).chain(group.mask.clone()).collect();
        let Some((mask, by_light)) = mattes.first().cloned() else {
            comp.layers.push(layer);
            return;
        };
        if mattes.len() > 1 {
            // One inside the other, as a layer has only one.
            let inner = Group { name: None, clip: group.clip.clone(), ..Group::of(group.items.clone()) };
            let outer = Group { clip: None, items: vec![Part::Group(Box::new(inner))], ..group.clone() };
            return self.group(&outer, spot, comp);
        }
        layer["tt"] = json!(if by_light { 3 } else { 1 });
        comp.layers.push(layer);
        let mut matte = self.scene(&mask, "Mask", &group.place, None, spot, comp);
        matte["td"] = json!(1);
        comp.layers.push(matte);
    }

    /// Parts as a composition of their own, which is one picture to what is done with it.
    fn scene(&mut self, parts: &[Part], name: &str, place: &Place, opacity: Option<&Series>, spot: Spot, comp: &Comp) -> Value {
        let room = room(parts);
        let mut inner = Comp::default();
        let inside = self.shifted(&mut inner, Affine::translate(-room.origin().to_vec2()), Spot::default());
        self.parts(parts, inside, &mut inner);
        self.made += 1;
        let id = format!("comp_{}", self.made);
        self.assets.push(json!({"id": id, "nm": name, "fr": RATE, "layers": inner.finish()}));
        let shift = |s: &Series, by: f64| s.map(|v| vec![v[0] + room.x0 * by, v[1] + room.y0 * by]);
        let moved = Place { anchor: shift(&place.anchor, -1.0), ..place.clone() };
        let mut layer = self.layer(0, name, &moved, opacity, spot, comp);
        (layer["refId"], layer["w"], layer["h"]) = (id.into(), num(room.width().max(1.0)), num(room.height().max(1.0)));
        layer
    }

    fn effects(&self, group: &Group, layer: &mut Value) {
        let mut out = Vec::new();
        let value = |kind: u8, name: &str, value: Value| json!({"ty": kind, "nm": name, "v": value});
        let still = |v: i32| json!({"a": 0, "k": v});
        for shadow in &group.shadows {
            let away = |v: &[f64]| vec![v[0].hypot(v[1])];
            let way = |v: &[f64]| vec![v[1].atan2(v[0]).to_degrees() + 90.0];
            out.push(json!({"ty": 25, "nm": "Drop Shadow", "en": 1, "ef": [
                value(2, "Shadow Color", self.prop(&shadow.color, slack::SHARE, |c| list(&[c[0], c[1], c[2], 1.0]))),
                value(0, "Opacity", self.one(&shadow.color.map(|c| vec![c[3] * 255.0]), 0.1)),
                value(1, "Direction", self.one(&shadow.offset.map(way), slack::TURN)),
                value(0, "Distance", self.one(&shadow.offset.map(away), slack::LENGTH)),
                value(0, "Softness", self.one(&shadow.deviation.map(|d| vec![d[0] * BLUR]), slack::PERCENT)),
                value(7, "Shadow Only", still(0)),
            ]}));
        }
        if !group.blur.is(&[0.0]) {
            out.push(json!({"ty": 29, "nm": "Gaussian Blur", "en": 1, "ef": [
                value(0, "Blurriness", self.one(&group.blur.map(|d| vec![d[0] * BLUR]), slack::PERCENT)),
                value(7, "Blur Dimensions", still(1)),
                value(7, "Repeat Edge Pixels", still(0)),
            ]}));
        }
        if !out.is_empty() {
            layer["ef"] = out.into();
        }
    }
}

/// How many parts from the first on are shapes that can be one layer.
fn alike(parts: &[Part]) -> usize {
    let Some(Part::Shape(first)) = parts.first() else { return usize::from(!parts.is_empty()) };
    if mode(first.blend) != 0 {
        return 1;
    }
    parts.iter().take_while(|p| matches!(p, Part::Shape(s) if s.shown == first.shown && mode(s.blend) == 0)).count()
}

fn property(series: &Series, score: &Score, slack: f64, show: impl Fn(&[f64]) -> Value) -> Value {
    if series.is_still(slack) {
        return json!({"a": 0, "k": show(series.first())});
    }
    let one = |key: &Key| {
        let value = show(&key.value);
        // Single numbers and paths are lists of one in a keyframe.
        let value = if value.is_array() { value } else { json!([value]) };
        let mut out = json!({"t": num(key.time * f64::from(RATE)), "s": value});
        let [a, b, c, d] = match key.pace {
            Pace::Hold => {
                out["h"] = json!(1);
                return out;
            }
            Pace::Line => [0.0, 0.0, 1.0, 1.0],
            Pace::Curve(curve) => curve,
        };
        (out["o"], out["i"]) = (json!({"x": [num(a)], "y": [num(b)]}), json!({"x": [num(c)], "y": [num(d)]}));
        out
    };
    json!({"a": 1, "k": series.keys(score, slack).iter().map(one).collect::<Value>()})
}

fn mode(blend: Blend) -> u8 {
    match blend {
        Blend::PassThrough | Blend::Normal => 0,
        // The nearest mode there is.
        Blend::LinearBurn | Blend::Multiply => 1,
        Blend::Screen => 2,
        Blend::Overlay => 3,
        Blend::Darken => 4,
        Blend::Lighten => 5,
        Blend::ColorDodge => 6,
        Blend::ColorBurn => 7,
        Blend::HardLight => 8,
        Blend::SoftLight => 9,
        Blend::Difference => 10,
        Blend::Exclusion => 11,
        Blend::Hue => 12,
        Blend::Saturation => 13,
        Blend::Color => 14,
        Blend::Luminosity => 15,
        Blend::LinearDodge => 16,
    }
}

/// The box of a composition for some parts.
fn room(parts: &[Part]) -> Rect {
    reach(parts).unwrap_or(Rect::ZERO).expand()
}

#[cfg(test)]
mod tests;
