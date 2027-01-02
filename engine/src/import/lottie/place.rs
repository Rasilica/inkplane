//! Transforms: what stands still goes into the coordinates of the layers, and what moves becomes a
//! frame around them whose center is the point everything turns about.

use super::anim::{self, Clock, Mix as _, Prop};
use kurbo::{Affine, Point, Rect, Vec2};
use serde_json::{Map, Value, json};

/// A transform of the file with everything about it that changes.
#[derive(Debug, Clone)]
pub struct Way {
    pub anchor: Point,
    pub position: [Prop<f64>; 2],
    pub scale: [Prop<f64>; 2],
    /// Clockwise degrees.
    pub turn: Prop<f64>,
    pub skew: Affine,
    /// The skew also changes, which is not followed.
    pub is_bending: bool,
}

/// A layer as `create_node` takes it, and the room it takes where it is placed.
#[derive(Debug, Clone)]
pub struct Piece {
    pub json: Value,
    pub area: Rect,
}

/// A frame to come around what moves with it.
#[derive(Debug, Clone)]
pub struct Shell {
    /// Shells of the same key next to each other are the same one.
    pub key: Option<(i64, usize)>,
    pub center: Point,
    pub angle: f64,
    pub motion: Map<String, Value>,
}

impl Way {
    pub fn new(anchor: Point, position: [Prop<f64>; 2]) -> Self {
        Self { anchor, position, scale: [Prop::still(1.0), Prop::still(1.0)], turn: Prop::still(0.0), skew: Affine::IDENTITY, is_bending: false }
    }

    /// Read `a p s r sk sa`. A moving anchor makes a second transform inside the first one.
    pub fn read(value: &Value, clock: &Clock, step: f64) -> Vec<Self> {
        let number = |key: &str, dim: usize, or: f64| anim::number(&value[key], dim, clock).unwrap_or_else(|| Prop::still(or));
        let p = &value["p"];
        let position = if p["s"] == true || p["x"].is_object() {
            [("x", 0.0), ("y", 0.0)].map(|(key, or)| anim::number(&p[key], 0, clock).unwrap_or_else(|| Prop::still(or)))
        } else {
            anim::point(p, clock, step).unwrap_or_else(|| [Prop::still(0.0), Prop::still(0.0)])
        };
        let anchor = anim::point(&value["a"], clock, step).unwrap_or_else(|| [Prop::still(0.0), Prop::still(0.0)]);
        let first = Point::new(*anchor[0].first(), *anchor[1].first());
        let (bend, axis) = (number("sk", 0, 0.0), number("sa", 0, 0.0));
        let is_bending = !bend.is_still() || bend.peak() != 0.0 && !axis.is_still();
        let (skew, axis) = (*bend.first(), axis.first().to_radians());
        let skew = Affine::rotate(-axis) * Affine::skew((-skew.clamp(-89.0, 89.0)).to_radians().tan(), 0.0) * Affine::rotate(axis);
        let turn = if value["r"].is_object() { number("r", 0, 0.0) } else { number("rz", 0, 0.0) };
        let scale = [0, 1].map(|dim| number("s", dim, 100.0).map(|s| s / 100.0));
        let mut out = vec![Self { anchor: first, position, scale, turn, skew, is_bending }];
        if anchor.iter().any(|a| !a.is_still()) {
            let [x, y] = anchor;
            out.push(Self::new(Point::ZERO, [x.map(|x| first.x - x), y.map(|y| first.y - y)]));
        }
        out
    }

    pub fn is_still(&self) -> bool {
        self.position.iter().chain(&self.scale).chain([&self.turn]).all(Prop::is_still)
    }

    fn at_first(&self) -> Point {
        Point::new(*self.position[0].first(), *self.position[1].first())
    }

    /// Where it puts things while it stands still.
    pub fn matrix(&self) -> Affine {
        let [x, y] = [0, 1].map(|i| *self.scale[i].first());
        Affine::translate(self.at_first().to_vec2()) * Affine::rotate(self.turn.first().to_radians()) * self.skew * Affine::scale_non_uniform(x, y)
            * Affine::translate(-self.anchor.to_vec2())
    }
}

/// A turn, a mirrored y axis before it, and sizes along the axes before that.
#[derive(Debug, Clone, Copy)]
pub struct Parts {
    /// Radians.
    pub angle: f64,
    pub is_flipped: bool,
    pub scale: Vec2,
    /// How far the axes are from being square to each other.
    pub shear: f64,
}

pub fn parts(by: Affine) -> Parts {
    let [a, b, c, d, ..] = by.as_coeffs();
    let (along, across) = (a.hypot(b), c.hypot(d));
    if along < 1e-9 {
        // Nothing to see along x, so y tells the turn.
        return Parts { angle: (-c).atan2(d), is_flipped: false, scale: Vec2::new(along, across), shear: 0.0 };
    }
    let height = (a * d - b * c) / along;
    let shear = if across < 1e-9 { 0.0 } else { (a * c + b * d) / (along * across) };
    Parts { angle: b.atan2(a), is_flipped: height < 0.0, scale: Vec2::new(along, height.abs()), shear }
}

impl Parts {
    /// The sizes and the mirror without the turn.
    fn inner(self) -> Affine {
        Affine::scale_non_uniform(self.scale.x, if self.is_flipped { -self.scale.y } else { self.scale.y })
    }

    pub fn is_even(self) -> bool {
        (self.scale.x - self.scale.y).abs() <= 1e-3 * self.scale.x.max(self.scale.y) && self.shear.abs() < 1e-3
    }
}

/// How much longer a line gets.
pub fn growth(by: Affine) -> f64 {
    by.determinant().abs().sqrt()
}

fn linear(by: Affine) -> Affine {
    let [a, b, c, d, ..] = by.as_coeffs();
    Affine::new([a, b, c, d, 0.0, 0.0])
}

fn insert(motion: &mut Map<String, Value>, name: &str, track: Prop<f64>, end: f64) {
    if let Some(keys) = track.show(end) {
        motion.insert(name.into(), keys);
    }
}

impl Shell {
    /// The frame for a transform that moves, inside what `outer` places, and how its content is
    /// placed around the center of the frame. Also says whether that is only near the truth.
    pub fn new(outer: Affine, way: &Way, step: f64, end: f64) -> (Self, Affine, bool) {
        let lines = linear(outer);
        let start = way.at_first();
        let top = [0, 1].map(|i| Some(way.scale[i].peak()).filter(|p| *p != 0.0).unwrap_or(1.0));
        let shares = [0, 1].map(|i| way.scale[i].map(|s| s / top[i]));
        let is_even = shares[0] == shares[1];
        let first = way.turn.first().to_radians();
        let sized = way.skew * Affine::scale_non_uniform(top[0], top[1]);
        let mut is_rough = false;
        let (angle, sign, inner) = if way.turn.is_still() && is_even {
            (0.0, 1.0, lines * Affine::rotate(first) * sized)
        } else if way.turn.is_still() {
            // Only the sizes change, each along its own side.
            let all = parts(lines * Affine::rotate(first));
            is_rough = all.shear.abs() > 0.01 || way.skew != Affine::IDENTITY;
            (all.angle, 1.0, all.inner() * sized)
        } else {
            let all = parts(lines);
            is_rough = !all.is_even() || !is_even && way.skew != Affine::IDENTITY;
            let sign = if all.is_flipped { -1.0 } else { 1.0 };
            (all.angle + sign * first, sign, all.inner() * sized)
        };
        let mut motion = Map::new();
        let [a, b, c, d, ..] = lines.as_coeffs();
        let [x, y] = &way.position;
        for (name, [by_x, by_y]) in [("x", [a, c]), ("y", [b, d])] {
            let beats = [if by_x.abs() > 1e-9 { x.beats() } else { Vec::new() }, if by_y.abs() > 1e-9 { y.beats() } else { Vec::new() }];
            insert(&mut motion, name, Prop::of(&beats, step, 0.05, |t| by_x * (x.at(t) - start.x) + by_y * (y.at(t) - start.y)), end);
        }
        // Sizes change along the axes around the frame and before its tracks turn it, so a frame
        // whose sides go their own ways stands straight and is turned by a track alone.
        let angle = if is_even {
            insert(&mut motion, "rotation", way.turn.map(|r| sign * (r - way.turn.first())), end);
            angle
        } else {
            let turn = way.turn.map(|r| angle.to_degrees() + sign * (r - way.turn.first()));
            let still = || json!([{"time": 0, "value": turn.first().show()}]);
            motion.insert("rotation".into(), turn.show(end).unwrap_or_else(still));
            0.0
        };
        for (name, share) in [("scaleX", &shares[0]), ("scaleY", &shares[1])] {
            insert(&mut motion, name, share.clone(), end);
        }
        let shell = Self { key: None, center: outer * start, angle, motion };
        (shell, inner * Affine::translate(-way.anchor.to_vec2()), is_rough)
    }

    /// A frame that comes and goes, and how its content is placed.
    pub fn seen(outer: Affine, opacity: &Prop<f64>, end: f64) -> (Self, Affine) {
        let mut motion = Map::new();
        insert(&mut motion, "opacity", opacity.clone(), end);
        (Self { key: None, center: outer.translation().to_point(), angle: 0.0, motion }, linear(outer))
    }

    /// The frame around what it moves, which is placed around its center.
    pub fn around(self, inside: Vec<Piece>) -> Piece {
        let room = inside.iter().map(|p| p.area).reduce(|a, b| a.union(b)).unwrap_or(Rect::ZERO);
        // The center stays where everything turns.
        let half = Vec2::new(room.x0.abs().max(room.x1.abs()).max(0.5), room.y0.abs().max(room.y1.abs()).max(0.5));
        let own = Affine::translate(self.center.to_vec2()) * Affine::rotate(self.angle) * Affine::translate(-half);
        let size = (half * 2.0).to_size();
        let mut json = json!({"type": "FRAME", "fills": [], "clipsContent": false, "width": size.width, "height": size.height,
            "x": own.translation().x, "y": own.translation().y, "children": shifted(inside, half)});
        if self.angle != 0.0 {
            json["rotation"] = json!(self.angle.to_degrees());
        }
        if !self.motion.is_empty() {
            json["motion"] = Value::Object(self.motion);
        }
        Piece { json, area: own.transform_rect_bbox(size.to_rect()) }
    }
}

fn shifted(pieces: Vec<Piece>, by: Vec2) -> Vec<Value> {
    pieces.into_iter().map(|p| shift(p.json, by)).collect()
}

fn shift(mut json: Value, by: Vec2) -> Value {
    // This one is where its parts are.
    if json["type"] == "BOOLEAN_OPERATION" {
        if let Some(children) = json["children"].as_array_mut() {
            children.iter_mut().for_each(|c| *c = shift(c.take(), by));
        }
        return json;
    }
    for (key, by) in [("x", by.x), ("y", by.y)] {
        json[key] = (json[key].as_f64().unwrap_or(0.0) + by).show();
    }
    json
}

/// A frame around layers that only keeps them together.
pub fn boxed(inside: Vec<Piece>) -> Piece {
    let room = inside.iter().map(|p| p.area).reduce(|a, b| a.union(b)).unwrap_or(Rect::ZERO);
    let json = json!({"type": "FRAME", "fills": [], "clipsContent": false, "x": room.x0, "y": room.y0,
        "width": room.width().max(0.01), "height": room.height().max(0.01), "children": shifted(inside, -room.origin().to_vec2())});
    Piece { json, area: room }
}

/// Give a layer of a size, whose corner is at the origin of `by`, its place and size there. Also
/// gives how the size grew and whether the layer is only near its place.
pub fn seat(json: &mut Value, by: Affine, [width, height]: [f64; 2]) -> (Rect, Vec2, bool) {
    let all = parts(by);
    let at = by.translation();
    (json["x"], json["y"]) = (at.x.show(), at.y.show());
    (json["width"], json["height"]) = ((width * all.scale.x).max(0.01).show(), (height * all.scale.y).max(0.01).show());
    if all.angle.abs() > 1e-6 {
        json["rotation"] = all.angle.to_degrees().show();
    }
    if all.is_flipped {
        json["flipped"] = json!(true);
    }
    (by.transform_rect_bbox(Rect::new(0.0, 0.0, width, height)), all.scale, all.shear.abs() > 0.01)
}

/// Layers inside their shells, where neighbours of the same shell share it.
pub fn nest(items: Vec<(Vec<Shell>, Piece)>) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut items = items.into_iter().peekable();
    while let Some((mut shells, piece)) = items.next() {
        if shells.is_empty() {
            out.push(piece);
            continue;
        }
        let shell = shells.remove(0);
        let mut inside = vec![(shells, piece)];
        while let Some((mut more, piece)) = items.next_if(|(s, _)| shell.key.is_some() && s.first().is_some_and(|s| s.key == shell.key)) {
            more.remove(0);
            inside.push((more, piece));
        }
        out.push(shell.around(nest(inside)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{motion, node::Node};

    /// Where a layer with this JSON puts a point of its content at a moment.
    fn placed(json: &Value, time: f64, at: Point) -> Point {
        let get = |key: &str| json[key].as_f64().unwrap_or(0.0);
        let half = Vec2::new(get("width"), get("height")) / 2.0;
        let turn = Affine::rotate(get("rotation").to_radians());
        let own = Affine::translate((get("x"), get("y"))) * turn;
        let node = Node { size: [get("width") as f32, get("height") as f32], transform: crate::node::Matrix::from_affine(own), ..Node::default() };
        let tracks: Vec<motion::Track> = json["motion"].as_object().into_iter().flatten()
            .map(|(name, keys)| { let field = motion::Field::named(name).unwrap(); motion::Track { field, keys: motion::read_keys(field, keys, name).unwrap() } })
            .collect();
        motion::posed(&node, &tracks, time).transform.affine() * (at + half)
    }

    /// The transform of the file at a moment, from its definition.
    fn wanted(way: &Way, t: f64) -> Affine {
        Affine::translate((way.position[0].at(t), way.position[1].at(t))) * Affine::rotate(way.turn.at(t).to_radians()) * way.skew
            * Affine::scale_non_uniform(way.scale[0].at(t), way.scale[1].at(t)) * Affine::translate(-way.anchor.to_vec2())
    }

    #[test]
    fn moving_frames_follow_the_transforms_of_the_file() {
        let ease = json!({"o": {"x": 0.3, "y": 0.1}, "i": {"x": 0.6, "y": 0.9}});
        let keys = |values: &[Value]| {
            let one = |(i, v): (usize, &Value)| { let mut k = json!({"t": i * 10, "s": v}); k.as_object_mut().unwrap().extend(ease.as_object().unwrap().clone()); k };
            json!({"a": 1, "k": values.iter().enumerate().map(one).collect::<Vec<_>>()})
        };
        let still = |v: Value| json!({"a": 0, "k": v});
        let (move_, turn, size) = (keys(&[json!([10, 20]), json!([80, 5])]), keys(&[json!([30]), json!([400])]), keys(&[json!([50, 100]), json!([150, 20])]));
        let cases = [
            json!({"a": still(json!([5, 6])), "p": move_, "r": turn, "s": size, "o": still(json!(100))}),
            json!({"a": still(json!([5, 6])), "p": move_, "r": still(json!(25)), "s": size}),
            json!({"a": still(json!([5, 6])), "p": still(json!([1, 2])), "r": still(json!(25)), "s": keys(&[json!([50, 50]), json!([100, 100])]), "sk": still(json!(20)), "sa": still(json!(10))}),
            json!({"p": {"s": true, "x": keys(&[json!([0]), json!([50])]), "y": still(json!(7))}, "r": turn, "s": still(json!([-100, 40]))}),
        ];
        let even = [Affine::IDENTITY, Affine::translate((3.0, 4.0)) * Affine::rotate(0.7) * Affine::scale(1.5), Affine::translate((3.0, 4.0)) * Affine::rotate(-2.0) * Affine::scale_non_uniform(2.0, -2.0)];
        for (n, case) in cases.iter().enumerate() {
            let way = Way::read(case, &Clock::new(0.0, 0.1), 0.02).remove(0);
            for outer in even {
                let (shell, inner, is_rough) = Shell::new(outer, &way, 0.02, 1.0);
                assert!(!is_rough);
                let json = shell.around(vec![Piece { json: json!({}), area: Rect::new(-20.0, -30.0, 40.0, 10.0) }]).json;
                for (t, at) in [(0.0, (0.0, 0.0)), (0.0, (9.0, 2.0)), (0.35, (9.0, 2.0)), (0.8, (-4.0, 11.0)), (1.0, (3.0, 3.0))] {
                    let (got, want) = (placed(&json, t, inner * Point::from(at)), outer * wanted(&way, t) * Point::from(at));
                    assert!((got - want).hypot() < 0.15, "case {n} at {t}: {got:?} and {want:?}");
                }
            }
        }
    }

    #[test]
    fn a_moving_anchor_is_a_transform_of_its_own() {
        let value = json!({"a": {"a": 1, "k": [{"t": 0, "s": [0, 0]}, {"t": 10, "s": [10, 4]}]}, "p": {"k": [50, 50]}, "r": {"k": 90}});
        let ways = Way::read(&value, &Clock::new(0.0, 0.1), 0.02);
        assert_eq!((ways.len(), ways[0].is_still(), ways[1].is_still()), (2, true, false));
        assert!((ways[0].matrix() * wanted(&ways[1], 1.0) * Point::new(10.0, 4.0) - Point::new(50.0, 50.0)).hypot() < 1e-6);
    }

    #[test]
    fn layers_of_one_parent_share_its_frame() {
        let shell = |key| Shell { key: Some((key, 0)), center: Point::ZERO, angle: 0.0, motion: Map::new() };
        let piece = || Piece { json: json!({"type": "RECTANGLE"}), area: Rect::new(0.0, 0.0, 10.0, 10.0) };
        let out = nest(vec![(vec![shell(1), shell(2)], piece()), (vec![shell(1)], piece()), (vec![], piece()), (vec![shell(1)], piece())]);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].json["children"].as_array().unwrap().len(), 2);
    }
}
