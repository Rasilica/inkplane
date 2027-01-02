//! Outlines of shape layers and what changes them before they are painted.

use super::{
    anim::{self, Clock, Prop},
    place::{Piece, Shell, growth},
    shapes::Maker,
};
use crate::geometry::trimmed;
use kurbo::{Affine, BezPath, PathEl, Point, Shape as _};
use serde_json::Value;
use std::f64::consts::{PI, TAU};

/// Length of the handles of a quarter circle.
const ROUND: f64 = 0.551_915_024_493_510_6;

#[derive(Debug, Clone)]
pub enum Form {
    Rect { center: [Prop<f64>; 2], size: [Prop<f64>; 2], radius: Prop<f64>, is_back: bool },
    Ellipse { center: [Prop<f64>; 2], size: [Prop<f64>; 2], is_back: bool },
    Path(Prop<BezPath>),
    /// Layers whose shapes become one, and how.
    Merged(&'static str, Vec<Piece>),
}

#[derive(Debug, Clone)]
pub struct Outline<'a> {
    /// Moving groups between the painted group and the outline.
    pub shells: Vec<Shell>,
    pub by: Affine,
    pub form: Form,
    pub clock: Clock,
    pub modifiers: Vec<&'a Value>,
    /// Which share of all the paths before a trim this one is, when it trims them one by one.
    pub turn: [f64; 2],
    pub name: &'a str,
}

/// What modifiers do to an outline over time.
pub struct Changes {
    /// From where to where the line is drawn, as shares of its length.
    pub trim: Option<[Prop<f64>; 2]>,
    pub radius: Prop<f64>,
}

pub fn is_modifier(item: &Value) -> bool {
    matches!(item["ty"].as_str(), Some("tm" | "rd"))
}

impl Form {
    pub fn read(item: &Value, clock: &Clock, step: f64) -> Option<Self> {
        let pair = |key: &str| anim::point(&item[key], clock, step);
        let number = |key: &str| anim::number(&item[key], 0, clock).unwrap_or_else(|| Prop::still(0.0));
        let is_back = item["d"].as_f64() == Some(3.0);
        match item["ty"].as_str()? {
            "rc" => Some(Self::Rect { center: pair("p")?, size: pair("s")?, radius: number("r"), is_back }),
            "el" => Some(Self::Ellipse { center: pair("p")?, size: pair("s")?, is_back }),
            "sh" => anim::path(&item["ks"], clock).map(Self::Path),
            "sr" => {
                let [x, y] = pair("p")?;
                let all = ["pt", "r", "or", "ir", "os", "is"].map(number);
                let beats: Vec<_> = all.iter().chain([&x, &y]).map(Prop::beats).collect();
                let is_star = item["sy"].as_f64().unwrap_or(1.0) == 1.0;
                Some(Self::Path(Prop::bent(&beats, step, 0.02, |t| {
                    let path = star(Point::new(x.at(t), y.at(t)), all.each_ref().map(|p| p.at(t)), is_star);
                    if is_back { path.reverse_subpaths() } else { path }
                })))
            }
            _ => None,
        }
    }

    fn path(&self, step: f64) -> Prop<BezPath> {
        let turned = |path: BezPath, is_back: bool| if is_back { path.reverse_subpaths() } else { path };
        match self {
            Self::Path(path) => path.clone(),
            Self::Merged(..) => Prop::still(BezPath::new()),
            Self::Rect { center: [x, y], size: [w, h], radius, is_back } => {
                let beats = [x, y, w, h, radius].map(Prop::beats);
                let is_round = radius.peak() > 0.0;
                Prop::of(&beats, step, 0.0, |t| turned(rect([x.at(t), y.at(t)], [w.at(t), h.at(t)], is_round.then(|| radius.at(t))), *is_back))
            }
            Self::Ellipse { center: [x, y], size: [w, h], is_back } => {
                let beats = [x, y, w, h].map(Prop::beats);
                Prop::of(&beats, step, 0.0, |t| turned(ellipse([x.at(t), y.at(t)], [w.at(t), h.at(t)]), *is_back))
            }
        }
    }
}

impl Outline<'_> {
    /// Whether one layer can hold both.
    pub fn goes_with(&self, other: &Self) -> bool {
        let is_plain = |o: &Self| o.shells.is_empty() && !matches!(o.form, Form::Merged(..));
        is_plain(self) && is_plain(other) && self.turn == other.turn && self.modifiers.len() == other.modifiers.len()
            && self.modifiers.iter().zip(&other.modifiers).all(|(a, b)| std::ptr::eq(*a, *b))
    }

    /// The lines where the layer is, without what a trim that stands still cuts off. For a fill
    /// everything is cut off, and what is left is closed.
    pub fn path(&self, maker: &Maker, is_filled: bool) -> Option<Prop<BezPath>> {
        let mut path = self.form.path(maker.step);
        for item in self.modifiers.iter().filter(|m| m["ty"] == "tm") {
            let [from, to] = self.shares(item, maker);
            if from.is_still() && to.is_still() {
                path = path.map(|p| cut(p, [*from.first(), *to.first()]));
            } else if is_filled {
                let whole = path;
                path = Prop::bent(&[whole.beats(), from.beats(), to.beats()], maker.step, 0.02, |t| cut(&whole.at(t), [from.at(t), to.at(t)]));
            }
        }
        if is_filled {
            path = path.map(shut);
        }
        path.keys.iter().any(|k| k.value.elements().len() > 1).then(|| anim::placed(&path, self.by))
    }

    /// Whether filling it takes a line that is not drawn.
    pub fn is_open(&self) -> bool {
        self.modifiers.iter().any(|m| m["ty"] == "tm")
            || matches!(&self.form, Form::Path(path) if path.keys.iter().any(|k| shut(&k.value).elements().len() != k.value.elements().len()))
    }

    /// How long its lines are to begin with.
    fn length(&self, maker: &Maker) -> f64 {
        self.form.path(maker.step).first().perimeter(0.1) * growth(self.by)
    }

    pub fn changes(&self, maker: &mut Maker) -> Changes {
        let mut out = Changes { trim: None, radius: Prop::still(0.0) };
        for item in &self.modifiers {
            if item["ty"] == "rd" {
                out.radius = maker.number(&item["r"], &self.clock, 0.0);
                continue;
            }
            let trim = self.shares(item, maker);
            let is_still = trim.iter().all(Prop::is_still);
            if is_still && *trim[0].first() == 0.0 && *trim[1].first() == 1.0 {
                continue;
            }
            if out.trim.is_some() {
                maker.drawing.skip("second trim of one path");
                continue;
            }
            // One that stands still is cut from the path, which also ends its fill.
            out.trim = Some(if is_still { [Prop::still(0.0), Prop::still(1.0)] } else { trim });
        }
        out
    }

    /// Where a trim begins and ends, as shares of the length with the offset in them.
    fn shares(&self, item: &Value, maker: &Maker) -> [Prop<f64>; 2] {
        let part = |key: &str, or: f64| maker.number(&item[key], &self.clock, or);
        let (s, e, o) = (part("s", 0.0), part("e", 100.0), part("o", 0.0));
        let share = |p: &Prop<f64>, t: f64| (p.at(t) / 100.0).clamp(0.0, 1.0);
        // The file does not mind which of the two comes first.
        let beats = [s.beats(), e.beats()];
        let moments = beats.iter().flatten().map(|b| b.0).chain([0.0]);
        let is_swapped = moments.clone().any(|t| share(&s, t) > share(&e, t)) && moments.clone().all(|t| share(&s, t) >= share(&e, t));
        let (from, to) = if is_swapped { (&e, &s) } else { (&s, &e) };
        if is_in_turn(item) {
            let [first, last] = self.turn;
            let own = |v: f64| if last > first { ((v - first) / (last - first)).clamp(0.0, 1.0) } else { 0.0 };
            // It gets to this path and leaves it between two keyframes.
            return [from, to].map(|p| Prop::bent(&[p.beats()], maker.step, 0.001, |t| own(share(p, t))));
        }
        [from, to].map(|p| Prop::of(&[p.beats(), o.beats()], maker.step, 0.001, |t| share(p, t) + o.at(t) / 360.0))
    }
}

fn is_in_turn(item: &Value) -> bool {
    item["ty"] == "tm" && item["m"].as_f64() == Some(2.0)
}

/// Tell the paths before a trim that goes from one to the next which part of it is theirs.
pub fn take_turns(outlines: &mut [Outline], maker: &mut Maker) {
    let Some(item) = outlines.iter().flat_map(|o| &o.modifiers).copied().find(|m| is_in_turn(m)) else { return };
    if maker.number(&item["o"], &outlines[0].clock, 0.0).peak() != 0.0 {
        maker.drawing.skip("place where a trim across several paths begins");
    }
    let lengths: Vec<f64> = outlines.iter().map(|o| if o.modifiers.iter().any(|m| std::ptr::eq(*m, item)) { o.length(maker) } else { 0.0 }).collect();
    let whole = lengths.iter().sum::<f64>().max(1e-9);
    let mut done = 0.0;
    for (outline, length) in outlines.iter_mut().zip(lengths).filter(|(_, length)| *length > 0.0) {
        outline.turn = [done / whole, (done + length) / whole];
        done += length;
    }
}

/// With every part closed.
fn shut(path: &BezPath) -> BezPath {
    let mut out = BezPath::new();
    let mut is_open = false;
    for el in path.elements() {
        if is_open && matches!(el, PathEl::MoveTo(_)) {
            out.close_path();
        }
        is_open = !matches!(el, PathEl::MoveTo(_) | PathEl::ClosePath);
        out.push(*el);
    }
    if is_open {
        out.close_path();
    }
    out
}

fn cut(path: &BezPath, trim: [f64; 2]) -> BezPath {
    // Everything, whatever the offset.
    if (trim[1] - trim[0]).abs() >= 1.0 { path.clone() } else { trimmed(path, trim) }
}

/// Clockwise from the top right corner.
fn rect([x, y]: [f64; 2], [w, h]: [f64; 2], radius: Option<f64>) -> BezPath {
    let (left, right, top, bottom) = (x - w / 2.0, x + w / 2.0, y - h / 2.0, y + h / 2.0);
    let none = Point::ZERO;
    let Some(radius) = radius else {
        let spots = [(right, top), (right, bottom), (left, bottom), (left, top)].map(Point::from);
        return anim::closed(&spots, &[none; 4], &[none; 4], true);
    };
    let r = radius.min(w.abs() / 2.0).min(h.abs() / 2.0).max(0.0);
    let k = r * ROUND;
    let spots = [(right, top + r), (right, bottom - r), (right - r, bottom), (left + r, bottom), (left, bottom - r), (left, top + r), (left + r, top), (right - r, top)];
    let before = [(0.0, -k), (0.0, 0.0), (k, 0.0), (0.0, 0.0), (0.0, k), (0.0, 0.0), (-k, 0.0), (0.0, 0.0)];
    let after = [(0.0, 0.0), (0.0, k), (0.0, 0.0), (-k, 0.0), (0.0, 0.0), (0.0, -k), (0.0, 0.0), (k, 0.0)];
    anim::closed(&spots.map(Point::from), &before.map(Point::from), &after.map(Point::from), true)
}

/// Clockwise from the top.
fn ellipse([x, y]: [f64; 2], [w, h]: [f64; 2]) -> BezPath {
    let (a, b) = (w / 2.0, h / 2.0);
    let (p, q) = (a * ROUND, b * ROUND);
    let spots = [(x, y - b), (x + a, y), (x, y + b), (x - a, y)];
    let before = [(-p, 0.0), (0.0, -q), (p, 0.0), (0.0, q)];
    let after = [(p, 0.0), (0.0, q), (-p, 0.0), (0.0, -q)];
    anim::closed(&spots.map(Point::from), &before.map(Point::from), &after.map(Point::from), true)
}

fn star(center: Point, [points, turn, outer, inner, outer_round, inner_round]: [f64; 6], is_star: bool) -> BezPath {
    let count = points.round().clamp(2.0, 500.0);
    let start = turn.to_radians() - PI / 2.0;
    let half = PI / count;
    let (mut spots, mut before, mut after) = (Vec::new(), Vec::new(), Vec::new());
    let mut add = |angle: f64, radius: f64, round: f64| {
        let out = kurbo::Vec2::from_angle(angle);
        spots.push(center + out * radius);
        // The handles are across the line from the center.
        let long = TAU * radius / (4.0 * count) * round / 100.0;
        let along = kurbo::Vec2::new(-out.y, out.x) * long;
        before.push((-along).to_point());
        after.push(along.to_point());
    };
    for i in 0..count as usize {
        let angle = start + i as f64 * 2.0 * half;
        add(angle, outer, outer_round);
        if is_star {
            add(angle + half, inner, inner_round);
        }
    }
    anim::closed(&spots, &before, &after, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outlines_have_the_size_that_is_asked_for() {
        let round = rect([10.0, 20.0], [40.0, 20.0], Some(5.0));
        assert!((round.bounding_box().size() - kurbo::Size::new(40.0, 20.0)).to_vec2().hypot() < 1e-9 && round.bounding_box().center().distance(Point::new(10.0, 20.0)) < 1e-9);
        assert!((round.area().abs() - (800.0 - 25.0 * (4.0 - PI))).abs() < 0.1);
        assert!((ellipse([0.0, 0.0], [20.0, 10.0]).area() - PI * 50.0).abs() < 0.1);
        // Clockwise, as the file has it.
        assert!(rect([0.0, 0.0], [2.0, 2.0], None).area() > 0.0);
        let square = star(Point::ZERO, [4.0, 0.0, 10.0, 0.0, 0.0, 0.0], false);
        assert!((square.area() - 200.0).abs() < 1e-6 && square.contains(Point::new(0.0, -9.9)));
        // Whole handles are as long as half of the arc to the next point.
        let round = star(Point::ZERO, [4.0, 0.0, 10.0, 0.0, 100.0, 0.0], false);
        assert!(round.area() > 250.0 && round.area() < PI * 100.0, "{}", round.area());
    }
}
