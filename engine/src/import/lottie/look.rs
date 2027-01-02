//! Paints, lines, shadows and blurs.

use super::{
    anim::{self, Clock, Mix, Prop, Tint},
    place::{Piece, growth},
    shapes::{Maker, Scope},
};
use kurbo::{Affine, Point};
use serde_json::{Map, Value, json};

/// Stops closer than this are at one place.
const SAME: f64 = 1e-4;

/// Blurriness is 10/3 of the deviation, and a radius is twice that.
pub const BLUR: f64 = 0.6;

const BLENDS: [&str; 17] = [
    "NORMAL", "MULTIPLY", "SCREEN", "OVERLAY", "DARKEN", "LIGHTEN", "COLOR_DODGE", "COLOR_BURN", "HARD_LIGHT", "SOFT_LIGHT",
    "DIFFERENCE", "EXCLUSION", "HUE", "SATURATION", "COLOR", "LUMINOSITY", "LINEAR_DODGE",
];

pub fn blend(value: &Value) -> Option<&'static str> {
    BLENDS.get(value.as_u64()? as usize).copied().filter(|b| *b != "NORMAL")
}

/// Colors along a line, or out from its start.
#[derive(Debug, Clone)]
struct Gradient {
    is_radial: bool,
    from: Point,
    to: Point,
    /// The groups around it, which may make an ellipse of a circle.
    by: Affine,
    stops: Vec<Value>,
}

#[derive(Debug, Clone)]
enum Kind {
    Plain(Prop<Tint>),
    Gradient(Gradient),
}

#[derive(Debug, Clone)]
pub struct Ink {
    kind: Kind,
    opacity: Prop<f64>,
    blend: Option<&'static str>,
}

#[derive(Debug, Clone)]
pub struct Line {
    ink: Ink,
    width: Prop<f64>,
    cap: &'static str,
    join: &'static str,
    miter: f64,
    dash: Vec<f64>,
}

/// How outlines are painted.
#[derive(Debug, Clone, Default)]
pub struct Style {
    pub fill: Option<Ink>,
    pub line: Option<Line>,
    is_even_odd: bool,
}

/// The effects of a layer and what changes in them.
#[derive(Default)]
pub struct Looks {
    pub effects: Vec<Value>,
    pub motion: Map<String, Value>,
}

impl Looks {
    pub fn put(self, piece: &mut Piece) {
        if !self.effects.is_empty() {
            piece.json["effects"] = self.effects.into();
        }
        for (field, keys) in self.motion {
            piece.json["motion"][&field] = keys;
        }
    }
}

struct Shadow {
    kind: &'static str,
    color: Option<Prop<Tint>>,
    opacity: Prop<f64>,
    /// Clockwise degrees from the right.
    turn: Prop<f64>,
    far: Prop<f64>,
    radius: Prop<f64>,
}

/// The matrix from the unit square of a layer into the space of the gradient.
fn matrix(gradient: &Gradient, own: Affine, [width, height]: [f64; 2]) -> [f64; 6] {
    let Gradient { from, to, .. } = *gradient;
    let way = to - from;
    let square = way.hypot2().max(1e-6);
    let (along, start) = if gradient.is_radial { (0.5, 0.5) } else { (1.0, 0.0) };
    let (a, c) = (way.x * along / square, way.y * along / square);
    let (b, d) = (-c, a);
    let to_unit = Affine::new([a, b, c, d, start - a * from.x - c * from.y, 0.5 - b * from.x - d * from.y]);
    let back = if gradient.by.determinant().abs() > 1e-9 { gradient.by.inverse() } else { Affine::IDENTITY };
    let [a, b, c, d, x, y] = (to_unit * back * own * Affine::scale_non_uniform(width, height)).as_coeffs();
    [a, c, x, b, d, y]
}

/// Stops from `position, r, g, b` for each color, and `position, opacity` for each opacity after them.
fn stops(list: &[f64], colors: usize) -> Vec<Value> {
    let (solid, clear) = list.split_at((colors * 4).min(list.len()));
    let mut solid: Vec<(f64, [f64; 3])> = solid.as_chunks::<4>().0.iter().map(|s| (s[0].clamp(0.0, 1.0), [s[1], s[2], s[3]])).collect();
    let mut clear: Vec<(f64, f64)> = clear.as_chunks::<2>().0.iter().map(|s| (s[0].clamp(0.0, 1.0), s[1])).collect();
    solid.sort_by(|a, b| a.0.total_cmp(&b.0));
    clear.sort_by(|a, b| a.0.total_cmp(&b.0));
    if solid.is_empty() {
        return Vec::new();
    }
    if clear.is_empty() {
        clear.push((0.0, 1.0));
    }
    let solid: Vec<(f64, Tint)> = solid.into_iter().map(|(at, color)| (at, Tint(color))).collect();
    let mut places: Vec<f64> = solid.iter().map(|s| s.0).chain(clear.iter().map(|s| s.0)).collect();
    places.sort_by(f64::total_cmp);
    places.dedup_by(|b, a| *b - *a < SAME);
    let mut out = Vec::new();
    for at in places {
        // Two values at one place are an edge.
        let (colors, opacities) = (both(&solid, at), both(&clear, at));
        let stops = [0, 1].map(|side| json!({"position": at.show(), "color": format!("{}{:02X}", colors[side].hex(), (opacities[side].clamp(0.0, 1.0) * 255.0).round() as u8)}));
        let is_edge = stops[0] != stops[1];
        out.extend(stops.into_iter().take(if is_edge { 2 } else { 1 }));
    }
    if let [only] = &out[..] {
        return vec![json!({"position": 0, "color": only["color"]}), json!({"position": 1, "color": only["color"]})];
    }
    out
}

/// The values right before and after a place, from sorted ones.
fn both<T: Mix>(all: &[(f64, T)], at: f64) -> [T; 2] {
    let (from, to) = (all.partition_point(|s| s.0 <= at - SAME), all.partition_point(|s| s.0 < at + SAME));
    if from < to {
        return [all[from].1.clone(), all[to - 1].1.clone()];
    }
    let value = match (from.checked_sub(1).map(|i| &all[i]), all.get(from)) {
        (Some(a), Some(b)) => a.1.mix(&b.1, (at - a.0) / (b.0 - a.0)),
        (Some(a), None) => a.1.clone(),
        (None, _) => all[0].1.clone(),
    };
    [value.clone(), value]
}

impl Maker {
    /// Read a fill or line into a style.
    pub fn add(&mut self, item: &Value, scope: &Scope, style: &mut Style) {
        let opacity = self.number(&item["o"], &scope.clock, 100.0).map(|o| (o / 100.0).clamp(0.0, 1.0));
        if opacity.peak() <= 0.0 {
            return;
        }
        let kind = match item["ty"].as_str() {
            Some("gf" | "gs") => self.gradient(item, scope).map(Kind::Gradient),
            _ => anim::tint(&item["c"], &scope.clock).map(Kind::Plain),
        };
        let Some(kind) = kind else {
            self.drawing.skip("color that cannot be read");
            return;
        };
        let ink = Ink { kind, opacity, blend: blend(&item["bm"]) };
        if matches!(item["ty"].as_str(), Some("fl" | "gf")) {
            (style.fill, style.is_even_odd) = (Some(ink), item["r"].as_f64() == Some(2.0));
            return;
        }
        let grown = growth(scope.by);
        let width = self.number(&item["w"], &scope.clock, 1.0).map(|w| (w * grown).max(0.0));
        if width.peak() > 0.0 {
            let pick = |key: &str, names: [&'static str; 3]| names[(item[key].as_u64().unwrap_or(1).clamp(1, 3) - 1) as usize];
            style.line = Some(Line {
                ink,
                width,
                cap: pick("lc", ["NONE", "ROUND", "SQUARE"]),
                join: pick("lj", ["MITER", "ROUND", "BEVEL"]),
                miter: item["ml"].as_f64().filter(|m| *m >= 1.0).unwrap_or(4.0),
                dash: self.dash(item, scope).into_iter().map(|d| d * grown).collect(),
            });
        }
    }

    fn dash(&mut self, item: &Value, scope: &Scope) -> Vec<f64> {
        let mut out = Vec::new();
        for part in super::shapes::items(&item["d"]) {
            let length = self.number(&part["v"], &scope.clock, 0.0);
            if part["n"] == "o" {
                if !length.is_still() || *length.first() != 0.0 {
                    self.drawing.skip("place where dashes begin");
                }
                continue;
            }
            if !length.is_still() {
                self.drawing.skip("dashes that change");
            }
            out.push(length.first().max(0.0));
        }
        if out.iter().sum::<f64>() > 0.0 { out } else { Vec::new() }
    }

    fn gradient(&mut self, item: &Value, scope: &Scope) -> Option<Gradient> {
        let [from, to] = ["s", "e"].map(|key| anim::point(&item[key], &scope.clock, self.step));
        let ([x, y], [u, v]) = (from?, to?);
        let given = &item["g"]["k"];
        if anim::is_moving(given) || [&x, &y, &u, &v].iter().any(|p| !p.is_still()) {
            self.drawing.skip("moving gradient");
        }
        if self.number(&item["h"], &scope.clock, 0.0).peak() != 0.0 {
            self.drawing.skip("highlight of a gradient");
        }
        let list = anim::list(given)?;
        let colors = item["g"]["p"].as_u64().map_or(list.len() / 4, |p| p as usize);
        let stops = stops(&list, colors);
        let is_radial = item["t"].as_f64() == Some(2.0);
        let at = |x: &Prop<f64>, y: &Prop<f64>| Point::new(*x.first(), *y.first());
        (stops.len() > 1).then(|| Gradient { is_radial, from: at(&x, &y), to: at(&u, &v), by: scope.by, stops })
    }

    /// Shadows and blurs of a layer whose content grows as much as `grown`.
    pub fn effects(&mut self, layer: &Value, clock: &Clock, grown: f64) -> Looks {
        let Looks { effects: mut out, mut motion } = Looks::default();
        for effect in super::shapes::items(&layer["ef"]).iter().filter(|e| e["en"].as_f64() != Some(0.0)) {
            let value = |at: usize| &effect["ef"][at]["v"];
            match effect["ty"].as_u64() {
                Some(29) => {
                    let radius = self.number(value(0), clock, 0.0).map(|b| (b * BLUR * grown).clamp(0.0, 500.0));
                    motion.extend(radius.show(self.end).map(|keys| (format!("effects/{}/radius", out.len()), keys)));
                    out.push(json!({"type": "LAYER_BLUR", "radius": radius.first().show()}));
                }
                Some(25) => {
                    let [opacity, turn, far, soft] = [(1, 127.5), (2, 135.0), (3, 0.0), (4, 0.0)].map(|(at, or)| self.number(value(at), clock, or));
                    let shadow = Shadow { kind: "DROP_SHADOW", color: anim::tint(value(0), clock), opacity: opacity.map(|o| o / 255.0),
                        // Straight up is 0 degrees.
                        turn: turn.map(|t| t - 90.0), far: far.map(|f| f * grown), radius: soft.map(|s| s / 2.0 * grown) };
                    self.shadow(shadow, &mut out, &mut motion);
                }
                // Values other parts of the file refer to, which draw nothing.
                Some(0..=4 | 7 | 10) => {}
                Some(5) if effect["mn"].as_str().is_none_or(|name| name.starts_with("Pseudo") || name.ends_with("Control")) => {}
                _ => self.drawing.skip("effect"),
            }
        }
        Looks { effects: out, motion }
    }

    /// Shadows and glows that are around a layer wherever it turns.
    pub fn styles(&mut self, layer: &Value, clock: &Clock, grown: f64, looks: &mut Looks) {
        for style in super::shapes::items(&layer["sy"]).iter().filter(|s| s["hd"] != true) {
            let kind = match style["ty"].as_u64() {
                Some(1 | 3) => "DROP_SHADOW",
                Some(2) => "INNER_SHADOW",
                _ => {
                    self.drawing.skip("layer style");
                    continue;
                }
            };
            // A glow is a shadow right behind.
            let far = if style["ty"].as_u64() == Some(3) { Prop::still(0.0) } else { self.number(&style["d"], clock, 0.0) };
            // The light comes from the angle, which goes against the clock.
            let shadow = Shadow { kind, color: anim::tint(&style["c"], clock), opacity: self.number(&style["o"], clock, 100.0).map(|o| o / 100.0),
                turn: self.number(&style["a"], clock, 0.0).map(|a| 180.0 - a), far: far.map(|f| f * grown),
                radius: self.number(&style["s"], clock, 0.0).map(|s| s * BLUR * grown) };
            self.shadow(shadow, &mut looks.effects, &mut looks.motion);
        }
    }

    fn shadow(&mut self, shadow: Shadow, out: &mut Vec<Value>, motion: &mut Map<String, Value>) {
        let Shadow { kind, color, opacity, turn, far, radius } = shadow;
        let color = color.unwrap_or_else(|| Prop::still(Tint([0.0; 3])));
        if !color.is_still() || !opacity.is_still() {
            self.drawing.skip("shadow whose color changes");
        }
        let offset = |t: f64| kurbo::Vec2::from_angle(turn.at(t).to_radians()) * far.at(t);
        let beats = [turn.beats(), far.beats()];
        let [x, y] = [0, 1].map(|axis| Prop::bent(&beats, self.step, 0.05, |t| if axis == 0 { offset(t).x } else { offset(t).y }));
        let radius = radius.map(|r| r.clamp(0.0, 500.0));
        let solid = (opacity.first().clamp(0.0, 1.0) * 255.0).round() as u8;
        let mut json = json!({"type": kind, "color": format!("{}{solid:02X}", color.first().hex()), "radius": radius.first().show(),
            "offset": {"x": x.first().show(), "y": y.first().show()}});
        if kind == "DROP_SHADOW" {
            json["showShadowBehindNode"] = json!(false);
        }
        for (part, value) in [("offsetX", x), ("offsetY", y), ("radius", radius)] {
            motion.extend(value.show(self.end).map(|keys| (format!("effects/{}/{part}", out.len()), keys)));
        }
        out.push(json);
    }
}

impl Ink {
    fn put(&self, list: &str, own: Affine, size: [f64; 2], motion: &mut Map<String, Value>, end: f64) -> Value {
        let mut out = match &self.kind {
            Kind::Plain(tint) => {
                motion.extend(tint.show(end).map(|keys| (format!("{list}/0/color"), keys)));
                json!({"type": "SOLID", "color": tint.first().hex()})
            }
            Kind::Gradient(gradient) => json!({"type": if gradient.is_radial { "GRADIENT_RADIAL" } else { "GRADIENT_LINEAR" },
                "stops": gradient.stops, "transform": matrix(gradient, own, size)}),
        };
        if self.opacity.peak() < 1.0 {
            out["opacity"] = self.opacity.peak().show();
        }
        if let Some(blend) = self.blend {
            out["blendMode"] = json!(blend);
        }
        motion.extend(self.opacity.show(end).map(|keys| (format!("{list}/0/opacity"), keys)));
        out
    }
}

impl Style {
    /// Everything there is, to give a shape.
    pub fn white() -> Self {
        let kind = Kind::Plain(Prop::still(Tint([1.0; 3])));
        Self { fill: Some(Ink { kind, opacity: Prop::still(1.0), blend: None }), ..Self::default() }
    }

    /// The line and what is under it.
    pub fn apart(&self) -> Vec<Self> {
        vec![Self { fill: None, ..self.clone() }, Self { line: None, ..self.clone() }]
    }

    pub fn has_gradient(&self) -> bool {
        self.fill.iter().chain(self.line.as_ref().map(|l| &l.ink)).any(|ink| matches!(ink.kind, Kind::Gradient(_)))
    }

    /// Paint a layer whose box of `size` is placed by `own`.
    pub fn put(&self, json: &mut Value, motion: &mut Map<String, Value>, own: Affine, size: [f64; 2], end: f64) {
        json["fills"] = self.fill.iter().map(|ink| ink.put("fills", own, size, motion, end)).collect();
        json["strokes"] = self.line.iter().map(|line| line.ink.put("strokes", own, size, motion, end)).collect();
        if self.is_even_odd && json["type"] == "VECTOR" {
            json["fillRule"] = json!("EVENODD");
        }
        let Some(line) = &self.line else { return };
        json["strokeWeight"] = line.width.first().show();
        motion.extend(line.width.show(end).map(|keys| ("strokeWeight".to_owned(), keys)));
        (json["strokeAlign"], json["strokeCap"], json["strokeJoin"]) = (json!("CENTER"), json!(line.cap), json!(line.join));
        json["strokeMiterLimit"] = line.miter.show();
        if !line.dash.is_empty() {
            json["dashPattern"] = line.dash.iter().map(anim::Mix::show).collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_have_both_the_colors_and_the_opacities() {
        let made = stops(&[0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0], 2);
        assert_eq!(made, [json!({"position": 0.0, "color": "#FF000000"}), json!({"position": 0.5, "color": "#800080FF"}), json!({"position": 1.0, "color": "#0000FFFF"})]);
        assert_eq!(stops(&[0.0, 1.0, 1.0, 1.0], 1).len(), 2);
        assert!(stops(&[], 3).is_empty());
        // Opacities can have an edge where the color goes on evenly.
        let edge = stops(&[0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 1.0, 0.5, 1.0, 0.5, 0.0, 1.0, 0.0], 2);
        assert_eq!(edge[1..3], [json!({"position": 0.5, "color": "#808080FF"}), json!({"position": 0.5, "color": "#80808000"})]);
    }

    #[test]
    fn gradients_keep_their_place_in_a_turned_layer() {
        let gradient = Gradient { is_radial: true, from: Point::new(30.0, 40.0), to: Point::new(30.0, 60.0), by: Affine::IDENTITY, stops: Vec::new() };
        let own = Affine::translate((10.0, 20.0)) * Affine::rotate(0.5);
        let [a, c, e, b, d, f] = matrix(&gradient, own, [80.0, 40.0]);
        let space = |p: Point| {
            let unit = Affine::scale_non_uniform(1.0 / 80.0, 1.0 / 40.0) * own.inverse() * p;
            Point::new(a * unit.x + c * unit.y + e, b * unit.x + d * unit.y + f)
        };
        assert!((space(gradient.from) - Point::new(0.5, 0.5)).hypot() < 1e-6);
        // Every point as far away as the end lies on the circle.
        for turn in [0.0, 1.0, 2.5] {
            let on = gradient.from + kurbo::Vec2::from_angle(turn) * 20.0;
            assert!(((space(on) - Point::new(0.5, 0.5)).hypot() - 0.5).abs() < 1e-6);
        }
    }
}
