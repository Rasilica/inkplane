//! What a layer can change over time and the values it goes through.

use crate::{
    api::{Named, color, round, show_color},
    doc::Result,
    ease::{self, Spring},
    node::{Easing, Rgba},
};
use kurbo::{BezPath, PathEl, Point};
use serde_json::{Map, Value, json};
use std::sync::Arc;

/// Longest a frame can move, in seconds.
pub const LONGEST: f64 = 3600.0;
/// Fields one layer animates, and keyframes of one of them.
const TRACKS: usize = 200;
const KEYS: usize = 5000;
/// Moments closer than this are the same one.
pub const SAME: f64 = 1e-4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Field {
    /// Away from its place, in the coordinates of its parent.
    X,
    Y,
    /// Clockwise degrees about its center, besides its own rotation.
    Rotation,
    /// Times its size, about its center.
    ScaleX,
    ScaleY,
    Width,
    Height,
    Opacity,
    CornerRadius,
    StrokeWeight,
    /// How much of its lines is drawn, from 0 to 1.
    TrimStart,
    TrimEnd,
    /// The form of a vector.
    Path,
    Paint { of_stroke: bool, index: u16, is_color: bool },
    Effect { index: u16, part: Part },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    Color,
    OffsetX,
    OffsetY,
    Radius,
    Spread,
}

const NAMES: [(&str, Field); 13] = [
    ("x", Field::X),
    ("y", Field::Y),
    ("rotation", Field::Rotation),
    ("scaleX", Field::ScaleX),
    ("scaleY", Field::ScaleY),
    ("width", Field::Width),
    ("height", Field::Height),
    ("opacity", Field::Opacity),
    ("cornerRadius", Field::CornerRadius),
    ("strokeWeight", Field::StrokeWeight),
    ("trimStart", Field::TrimStart),
    ("trimEnd", Field::TrimEnd),
    ("path", Field::Path),
];
const PARTS: [(&str, Part); 5] = [("color", Part::Color), ("offsetX", Part::OffsetX), ("offsetY", Part::OffsetY), ("radius", Part::Radius), ("spread", Part::Spread)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wants {
    Number,
    /// Not below zero.
    Size,
    /// From 0 to 1.
    Share,
    Color,
    Path,
}

impl Field {
    pub fn named(name: &str) -> Result<Self> {
        if let Some((_, field)) = NAMES.iter().find(|(n, _)| *n == name) {
            return Ok(*field);
        }
        let mut parts = name.split('/');
        let (list, index, part) = (parts.next(), parts.next().and_then(|n| n.parse::<u16>().ok()), parts.next());
        let field = match (list, index, part, parts.next()) {
            (Some(list @ ("fills" | "strokes")), Some(index), Some(part @ ("color" | "opacity")), None) => Some(Self::Paint { of_stroke: list == "strokes", index, is_color: part == "color" }),
            (Some("effects"), Some(index), Some(part), None) => PARTS.iter().find(|(n, _)| *n == part).map(|(_, part)| Self::Effect { index, part: *part }),
            _ => None,
        };
        field.ok_or_else(|| {
            let names: Vec<_> = NAMES.iter().map(|(n, _)| *n).collect();
            format!("`{name}` cannot be animated; use {}, fills/0/color, fills/0/opacity, strokes/0/color or effects/0/radius", names.join(", "))
        })
    }

    pub fn name(self) -> String {
        match self {
            Self::Paint { of_stroke, index, is_color } => format!("{}/{index}/{}", if of_stroke { "strokes" } else { "fills" }, if is_color { "color" } else { "opacity" }),
            Self::Effect { index, part } => format!("effects/{index}/{}", PARTS.iter().find(|(_, p)| *p == part).map_or("", |(n, _)| n)),
            other => NAMES.iter().find(|(_, f)| *f == other).map_or("", |(n, _)| n).to_owned(),
        }
    }

    /// The value it has besides the layer's own, for what no layer has by itself.
    pub fn rest(self) -> Option<Val> {
        match self {
            Self::X | Self::Y | Self::Rotation | Self::TrimStart => Some(Val::Number(0.0)),
            Self::ScaleX | Self::ScaleY | Self::TrimEnd => Some(Val::Number(1.0)),
            _ => None,
        }
    }

    /// The nearest number it can be.
    pub fn within(self, n: f32) -> f32 {
        match self.wants() {
            Wants::Share => n.clamp(0.0, 1.0),
            Wants::Size => n.clamp(0.0, 1e6),
            _ => n.clamp(-1e6, 1e6),
        }
    }

    fn wants(self) -> Wants {
        match self {
            Self::Path => Wants::Path,
            Self::Paint { is_color: true, .. } | Self::Effect { part: Part::Color, .. } => Wants::Color,
            Self::Opacity | Self::Paint { .. } => Wants::Share,
            Self::Width | Self::Height | Self::CornerRadius | Self::StrokeWeight | Self::Effect { part: Part::Radius, .. } => Wants::Size,
            _ => Wants::Number,
        }
    }

    fn read(self, value: &Value, what: &str) -> Result<Val> {
        let fail = |wanted: &str| Err(format!("{what} has to be {wanted}"));
        let number = value.as_f64().filter(|n| n.abs() <= 1e6);
        match (self.wants(), number) {
            (Wants::Color, _) => color(value, what).map(Val::Color),
            (Wants::Path, _) => match value.as_str().and_then(|text| BezPath::from_svg(text).ok()) {
                Some(path) if path.elements().len() <= 20_000 && path.is_finite() => Ok(Val::Path(Arc::new(path))),
                _ => fail("a path as SVG writes it, such as M0 0L10 10"),
            },
            (Wants::Number, Some(n)) => Ok(Val::Number(n as f32)),
            (Wants::Size, Some(n)) if n >= 0.0 => Ok(Val::Number(n as f32)),
            (Wants::Share, Some(n)) if (0.0..=1.0).contains(&n) => Ok(Val::Number(n as f32)),
            (Wants::Number, _) => fail("a number"),
            (Wants::Size, _) => fail("a number from 0"),
            (Wants::Share, _) => fail("a number from 0 to 1"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    Number(f32),
    Color(Rgba),
    Path(Arc<BezPath>),
}

impl Val {
    pub fn number(&self) -> Option<f32> {
        if let Self::Number(n) = self { Some(*n) } else { None }
    }

    pub fn show(&self) -> Value {
        match self {
            // Shares of a trim and an opacity need more digits than a length.
            Self::Number(n) => fine(*n),
            Self::Color(color) => show_color(*color).into(),
            Self::Path(path) => {
                let near = |p: Point| Point::new((p.x * 1e3).round() / 1e3, (p.y * 1e3).round() / 1e3);
                let rounded = path.elements().iter().map(|el| match *el {
                    PathEl::MoveTo(p) => PathEl::MoveTo(near(p)),
                    PathEl::LineTo(p) => PathEl::LineTo(near(p)),
                    PathEl::QuadTo(a, p) => PathEl::QuadTo(near(a), near(p)),
                    PathEl::CurveTo(a, b, p) => PathEl::CurveTo(near(a), near(b), near(p)),
                    PathEl::ClosePath => PathEl::ClosePath,
                });
                rounded.collect::<BezPath>().to_svg().into()
            }
        }
    }

    fn mix(&self, to: &Self, t: f64) -> Self {
        let one = |a: f32, b: f32| (f64::from(a) + f64::from(b - a) * t) as f32;
        match (self, to) {
            (Self::Number(a), Self::Number(b)) => Self::Number(one(*a, *b)),
            (Self::Color(a), Self::Color(b)) => Self::Color(Rgba(std::array::from_fn(|i| one(a.0[i], b.0[i]).clamp(0.0, 1.0)))),
            (Self::Path(a), Self::Path(b)) => mix_paths(a, b, t).map_or_else(|| if t < 1.0 { self.clone() } else { to.clone() }, |p| Self::Path(Arc::new(p))),
            _ => if t < 1.0 { self.clone() } else { to.clone() },
        }
    }
}

/// Two paths can turn into each other when they have the same lines and curves in the same order.
fn mix_paths(a: &BezPath, b: &BezPath, t: f64) -> Option<BezPath> {
    if a.elements().len() != b.elements().len() {
        return None;
    }
    let mut out = BezPath::new();
    let mut last = [kurbo::Point::ZERO; 2];
    for (a, b) in a.elements().iter().zip(b.elements()) {
        out.push(match (a, b) {
            (PathEl::MoveTo(a), PathEl::MoveTo(b)) => PathEl::MoveTo(a.lerp(*b, t)),
            (PathEl::LineTo(a), PathEl::LineTo(b)) => PathEl::LineTo(a.lerp(*b, t)),
            (PathEl::QuadTo(a, b), PathEl::QuadTo(c, d)) => PathEl::QuadTo(a.lerp(*c, t), b.lerp(*d, t)),
            (PathEl::ClosePath, PathEl::ClosePath) => PathEl::ClosePath,
            // A line is a curve whose handles lie on its ends.
            (PathEl::LineTo(_) | PathEl::CurveTo(..), PathEl::LineTo(_) | PathEl::CurveTo(..)) => {
                let curve = |el: &PathEl, from| match *el {
                    PathEl::CurveTo(a, b, c) => [a, b, c],
                    _ => { let end = el.end_point().unwrap_or(from); [from, end, end] }
                };
                let (from, to) = (curve(a, last[0]), curve(b, last[1]));
                let [p, q, r] = std::array::from_fn(|i| from[i].lerp(to[i], t));
                PathEl::CurveTo(p, q, r)
            }
            _ => return None,
        });
        last = [a.end_point().unwrap_or(last[0]), b.end_point().unwrap_or(last[1])];
    }
    Some(out)
}

/// A number with four digits behind the point.
fn fine(n: f32) -> Value {
    let fine = (f64::from(n) * 1e4).round() / 1e4;
    if fine.fract() == 0.0 { round(n) } else { json!(fine) }
}

/// How a value goes from the keyframe before to its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pace {
    Named(Easing),
    Curve([f64; 4]),
    /// Comes to rest at the end.
    Spring(Spring),
    /// Stays, and jumps at the end.
    Hold,
}

impl Default for Pace {
    fn default() -> Self {
        Self::Named(Easing::InOut)
    }
}

impl Pace {
    pub fn read(value: &Value, what: &str) -> Result<Self> {
        match value {
            Value::Null => Ok(Self::default()),
            Value::String(name) if name.eq_ignore_ascii_case("HOLD") => Ok(Self::Hold),
            Value::Array(list) => {
                let numbers: Vec<f64> = list.iter().filter_map(Value::as_f64).collect();
                match numbers[..] {
                    [a, b, c, d] if list.len() == 4 && [a, c].iter().all(|x| (0.0..=1.0).contains(x)) && [b, d].iter().all(|y| y.abs() <= 100.0) => Ok(Self::Curve([a, b, c, d])),
                    _ => Err(format!("{what} has to be four numbers x1, y1, x2, y2 with x from 0 to 1")),
                }
            }
            Value::Object(map) => {
                let odd = map.keys().any(|k| !matches!(k.as_str(), "stiffness" | "damping" | "mass"));
                let of = |key: &str, least: f64, or: Option<f64>| map.get(key).map_or(or, Value::as_f64).filter(|n| (least..=1e5).contains(n)).map(|n| n as f32);
                match (of("stiffness", 0.01, None), of("damping", 0.0, None), of("mass", 0.01, Some(1.0))) {
                    (Some(stiffness), Some(damping), Some(mass)) if !odd => Ok(Self::Spring(Spring { stiffness, damping, mass })),
                    _ => Err(format!("{what} has to be a spring such as {{\"stiffness\": 100, \"damping\": 15, \"mass\": 1}}")),
                }
            }
            _ => <Easing as Named>::read(value, what).map(Self::Named).map_err(|e| format!("{e}, HOLD, a list of four numbers or a spring")),
        }
    }

    pub fn show(self) -> Value {
        match self {
            Self::Named(easing) => easing.public().into(),
            Self::Curve(curve) => json!(curve.map(|n| (n * 1e4).round() / 1e4)),
            Self::Spring(Spring { stiffness, damping, mass }) => json!({"stiffness": fine(stiffness), "damping": fine(damping), "mass": fine(mass)}),
            Self::Hold => "HOLD".into(),
        }
    }

    /// The control points of its curve, if it is one.
    pub fn points(self) -> Option<[f64; 4]> {
        match self {
            Self::Named(Easing::Gentle) | Self::Spring(_) | Self::Hold => None,
            Self::Named(easing) => Some(ease::points(easing)),
            Self::Curve(curve) => Some(curve),
        }
    }

    /// How far a value is on its way after the share `t` of the time, below 1.
    fn at(self, t: f64) -> f64 {
        match self {
            Self::Named(Easing::Gentle) => Spring::GENTLE.at(t),
            Self::Spring(spring) => spring.at(t),
            Self::Hold => 0.0,
            _ => self.points().map_or(t, |curve| ease::curve(curve, t)),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    /// Seconds from the start of the frame.
    pub time: f64,
    pub value: Val,
    pub pace: Pace,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub field: Field,
    /// In the order of their times, and at least one.
    pub keys: Vec<Key>,
}

impl Track {
    pub fn at(&self, time: f64) -> Val {
        let next = self.keys.partition_point(|k| k.time <= time);
        let (Some(before), Some(after)) = (next.checked_sub(1).map(|i| &self.keys[i]), self.keys.get(next)) else {
            return self.keys[next.min(self.keys.len() - 1)].value.clone();
        };
        if after.pace == Pace::Hold {
            return before.value.clone();
        }
        before.value.mix(&after.value, after.pace.at((time - before.time) / (after.time - before.time)))
    }

    pub fn end(&self) -> f64 {
        self.keys.last().map_or(0.0, |k| k.time)
    }

    /// Set keyframes, in place of those at the same moments.
    pub fn put(&mut self, new: Vec<Key>) {
        for key in new {
            self.keys.retain(|k| (k.time - key.time).abs() >= SAME);
            let at = self.keys.partition_point(|k| k.time < key.time);
            self.keys.insert(at, key);
        }
    }
}

/// Keyframes of one field: `[{time, value, easing?}]`.
pub fn read_keys(field: Field, value: &Value, what: &str) -> Result<Vec<Key>> {
    let list = value.as_array().ok_or_else(|| format!("{what} has to be a list of keyframes"))?;
    if list.len() > KEYS {
        return Err(format!("{what} can have at most {KEYS} keyframes"));
    }
    let one = |(i, given): (usize, &Value)| {
        let what = format!("{what}[{i}]");
        let map = given.as_object().ok_or_else(|| format!("{what} has to be an object with time and value"))?;
        if let Some(odd) = map.keys().find(|k| !matches!(k.as_str(), "time" | "value" | "easing")) {
            return Err(format!("{what} has no `{odd}`; it takes time, value and easing"));
        }
        let time = map.get("time").and_then(Value::as_f64).filter(|t| (0.0..=LONGEST).contains(t));
        let time = time.ok_or_else(|| format!("{what}.time has to be seconds from 0 to {LONGEST}"))?;
        let value = field.read(map.get("value").unwrap_or(&Value::Null), &format!("{what}.value"))?;
        let pace = Pace::read(map.get("easing").unwrap_or(&Value::Null), &format!("{what}.easing"))?;
        Ok(Key { time, value, pace })
    };
    let keys = list.iter().enumerate().map(one).collect::<Result<Vec<_>>>()?;
    let mut track = Track { field, keys: Vec::new() };
    track.put(keys);
    Ok(track.keys)
}

/// A moment or a length of time.
pub fn show_time(t: f64) -> Value {
    let t = (t * 1e4).round() / 1e4;
    if t.fract() == 0.0 { json!(t as i64) } else { json!(t) }
}

pub fn show_keys(keys: &[Key]) -> Value {
    keys.iter()
        .map(|k| {
            let mut out = json!({"time": show_time(k.time), "value": k.value.show()});
            if k.pace != Pace::default() {
                out["easing"] = k.pace.show();
            }
            out
        })
        .collect()
}

/// All tracks of a layer: `{field: [keyframes]}`.
pub fn read_all(value: &Value, what: &str) -> Result<Vec<Track>> {
    let map = value.as_object().ok_or_else(|| format!("{what} has to be an object with a list of keyframes for each field"))?;
    if map.len() > TRACKS {
        return Err(format!("{what} can animate at most {TRACKS} fields"));
    }
    let mut out = Vec::with_capacity(map.len());
    for (name, keys) in map {
        let field = Field::named(name)?;
        let keys = read_keys(field, keys, &format!("{what}.{name}"))?;
        if !keys.is_empty() {
            out.push(Track { field, keys });
        }
    }
    out.sort_by_key(|t| t.field);
    Ok(out)
}

pub fn show_all(tracks: &[Track]) -> Value {
    if tracks.is_empty() {
        return Value::Null;
    }
    Value::Object(tracks.iter().map(|t| (t.field.name(), show_keys(&t.keys))).collect::<Map<_, _>>())
}
