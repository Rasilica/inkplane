//! The content of shape layers: outlines, what paints them, and groups of both.

use super::{
    anim::{self, Clock, Mix as _, Prop},
    look::{self, Style},
    outline::{Form, Outline, is_modifier, take_turns},
    place::{Piece, Shell, Way, boxed, growth, nest, parts},
};
use crate::import::drawing::Drawing;
use kurbo::{Affine, BezPath, Point, Rect, Shape as _};
use serde_json::{Map, Value, json};

/// How often one repeater may repeat.
const COPIES: usize = 500;
const DEEPEST: usize = 40;

/// What the reader of a file goes on with.
pub struct Maker {
    pub drawing: Drawing,
    /// Seconds of the whole animation, and of one of its frames.
    pub end: f64,
    pub step: f64,
    /// Layers made so far.
    pub count: usize,
}

/// Where the items of one group are, and what applies to them from the groups around it.
#[derive(Clone)]
pub struct Scope<'a> {
    pub by: Affine,
    pub clock: Clock,
    pub modifiers: Vec<&'a Value>,
    pub depth: usize,
}

type Item = (Vec<Shell>, Piece);

/// One copy of a repeater.
struct Copied {
    way: Way,
    opacity: Prop<f64>,
    /// 1 while there are enough of them to have this one, and 0 otherwise.
    is_there: Prop<f64>,
}

pub fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// The transform of a group, which is its last item.
fn transform(group: &Value) -> &Value {
    items(&group["it"]).iter().rfind(|i| i["ty"] == "tr").unwrap_or(&Value::Null)
}

fn is_seen(item: &Value) -> bool {
    item["hd"] != true
}

/// Modifiers after an item, which change it.
fn modifiers<'a>(after: &'a [Value], scope: &Scope<'a>) -> Vec<&'a Value> {
    after.iter().filter(|i| is_modifier(i) && is_seen(i)).chain(scope.modifiers.iter().copied()).collect()
}

impl Maker {
    pub fn made(&mut self) -> Result<(), String> {
        self.count += 1;
        if self.count > crate::import::drawing::MOST { Err("the animation has too many layers".into()) } else { Ok(()) }
    }

    pub fn number(&self, value: &Value, clock: &Clock, or: f64) -> Prop<f64> {
        anim::number(value, 0, clock).unwrap_or_else(|| Prop::still(or))
    }

    /// Follow transforms from the outside in. Those that move become frames.
    pub fn enter(&mut self, ways: &[Way], mut by: Affine) -> (Vec<Shell>, Affine) {
        let mut shells = Vec::new();
        for way in ways {
            if way.is_bending {
                self.drawing.skip("skew that changes");
            }
            if way.is_still() {
                by *= way.matrix();
                continue;
            }
            let (shell, inner, is_rough) = Shell::new(by, way, self.step, self.end);
            if is_rough {
                self.drawing.skip("turn or size under an uneven scale");
            }
            shells.push(shell);
            by = inner;
        }
        (shells, by)
    }

    /// Layers for the items of a group, from back to front.
    pub fn shapes<'a>(&mut self, all: &'a [Value], scope: &Scope<'a>) -> Result<Vec<Piece>, String> {
        if scope.depth > DEEPEST {
            return Err("the groups of the animation are too deep".into());
        }
        let mut out: Vec<Item> = Vec::new();
        let mut at = all.len();
        while at > 0 {
            at -= 1;
            let item = &all[at];
            if !is_seen(item) {
                continue;
            }
            match item["ty"].as_str().unwrap_or("") {
                "gr" => out.extend(self.group(item, &Scope { modifiers: modifiers(&all[at + 1..], scope), depth: scope.depth + 1, ..scope.clone() })?),
                "fl" | "gf" | "st" | "gs" => {
                    let mut style = Style::default();
                    self.add(item, scope, &mut style);
                    // A line right above a fill is painted over it, as one layer does.
                    if style.line.is_none() && at > 0 && is_seen(&all[at - 1]) && matches!(all[at - 1]["ty"].as_str(), Some("st" | "gs")) {
                        at -= 1;
                        self.add(&all[at], scope, &mut style);
                    }
                    if style.fill.is_none() && style.line.is_none() {
                        continue;
                    }
                    let mut outlines = self.outlines(all, at, scope)?;
                    take_turns(&mut outlines, self);
                    out.extend(self.painted(outlines, &style)?);
                }
                "rp" => {
                    let mut copies = self.copies(item, scope);
                    // The first is in front, unless the others are put above it.
                    if item["m"].as_f64() != Some(2.0) {
                        copies.reverse();
                    }
                    for Copied { way, opacity, .. } in copies {
                        let (shells, by) = self.enter(&[way], scope.by);
                        let mut pieces = self.shapes(&all[..at], &Scope { by, modifiers: modifiers(&all[at + 1..], scope), depth: scope.depth + 1, clock: scope.clock.clone() })?;
                        if pieces.is_empty() || opacity.peak() <= 0.0 {
                            continue;
                        }
                        pieces = shells.into_iter().rfold(pieces, |inside, shell| vec![shell.around(inside)]);
                        if !opacity.is_still() || *opacity.first() < 0.9999 {
                            let mut whole = boxed(pieces);
                            fade(&mut whole.json, &opacity, self.end);
                            pieces = vec![whole];
                        }
                        out.extend(pieces.into_iter().map(|p| (Vec::new(), p)));
                    }
                    break;
                }
                // What comes before only gives its shape to what comes after.
                "mm" => break,
                "pb" | "zz" | "op" | "tw" => self.drawing.skip("effect on a path"),
                _ => {}
            }
        }
        Ok(nest(out))
    }

    fn group<'a>(&mut self, group: &'a Value, scope: &Scope<'a>) -> Result<Vec<Item>, String> {
        let transform = transform(group);
        let (shells, by) = self.enter(&Way::read(transform, &scope.clock, self.step), scope.by);
        let opacity = self.number(&transform["o"], &scope.clock, 100.0).map(|o| (o / 100.0).clamp(0.0, 1.0));
        if opacity.is_still() && *opacity.first() <= 0.0 {
            return Ok(Vec::new());
        }
        let mut pieces = self.shapes(items(&group["it"]), &Scope { by, ..scope.clone() })?;
        if pieces.is_empty() {
            return Ok(Vec::new());
        }
        let is_solid = opacity.is_still() && *opacity.first() >= 1.0;
        let mut piece = if pieces.len() == 1 { pieces.remove(0) } else { boxed(pieces) };
        if !is_solid && (piece.json.get("opacity").is_some() || piece.json["motion"].get("opacity").is_some()) {
            piece = boxed(vec![piece]);
        }
        fade(&mut piece.json, &opacity, self.end);
        if let Some(blend) = look::blend(&group["bm"]) {
            piece.json["blendMode"] = json!(blend);
        }
        name(&mut piece.json, group);
        if let Some(shell) = shells.first().filter(|_| shells.len() == 1).cloned() {
            let title = piece.json["name"].clone();
            let mut outer = shell.around(vec![piece]);
            outer.json["name"] = title;
            return Ok(vec![(Vec::new(), outer)]);
        }
        Ok(vec![(shells, piece)])
    }

    /// The outlines before `end` in a group and in the groups there.
    fn outlines<'a>(&mut self, all: &'a [Value], end: usize, scope: &Scope<'a>) -> Result<Vec<Outline<'a>>, String> {
        if scope.depth > DEEPEST {
            return Err("the groups of the animation are too deep".into());
        }
        let mut out: Vec<Outline> = Vec::new();
        for (at, item) in all[..end].iter().enumerate().filter(|(_, i)| is_seen(i)) {
            match item["ty"].as_str().unwrap_or("") {
                "gr" => {
                    let (shells, by) = self.enter(&Way::read(transform(item), &scope.clock, self.step), scope.by);
                    let inside = items(&item["it"]);
                    let found = self.outlines(inside, inside.len(), &Scope { by, modifiers: modifiers(&all[at + 1..], scope), depth: scope.depth + 1, clock: scope.clock.clone() })?;
                    out.extend(found.into_iter().map(|o| Outline { shells: shells.iter().cloned().chain(o.shells).collect(), ..o }));
                }
                "rp" => {
                    out.clear();
                    for Copied { way, is_there, .. } in self.copies(item, scope) {
                        let (mut shells, mut by) = self.enter(&[way], scope.by);
                        if !is_there.is_still() {
                            let (shell, inner) = Shell::seen(by, &is_there, self.end);
                            shells.push(shell);
                            by = inner;
                        }
                        let found = self.outlines(all, at, &Scope { by, depth: scope.depth + 1, ..scope.clone() })?;
                        out.extend(found.into_iter().map(|o| Outline { shells: shells.iter().cloned().chain(o.shells).collect(), ..o }));
                        if out.len() > crate::import::drawing::MOST {
                            return Err("the animation has too many layers".into());
                        }
                    }
                }
                "mm" => out = self.merged(item, out, modifiers(&all[at + 1..], scope), scope)?,
                kind @ ("sh" | "rc" | "el" | "sr") => match Form::read(item, &scope.clock, self.step) {
                    Some(form) => out.push(Outline { shells: Vec::new(), by: scope.by, form, clock: scope.clock.clone(), modifiers: modifiers(&all[at + 1..], scope),
                        turn: [0.0, 1.0], name: item["nm"].as_str().unwrap_or("Shape") }),
                    None if kind == "sr" => {}
                    None => self.drawing.skip("path that cannot be read"),
                },
                _ => {}
            }
        }
        Ok(out)
    }

    /// One outline from those before a merge.
    fn merged<'a>(&mut self, item: &'a Value, outlines: Vec<Outline<'a>>, modifiers: Vec<&'a Value>, scope: &Scope<'a>) -> Result<Vec<Outline<'a>>, String> {
        let how = match item["mm"].as_u64() {
            Some(2) => "UNION",
            Some(3) => "SUBTRACT",
            Some(4) => "INTERSECT",
            Some(5) => "EXCLUDE",
            // All of them are one path anyway.
            _ => return Ok(outlines),
        };
        if outlines.len() < 2 {
            return Ok(outlines);
        }
        if modifiers.iter().any(|m| m["ty"] == "tm") {
            self.drawing.skip("trim of merged paths");
        }
        // The first is at the back, as what others are cut from.
        let mut pieces = Vec::new();
        for outline in outlines {
            pieces.extend(self.painted(vec![outline], &Style::white())?);
        }
        let pieces = nest(pieces);
        Ok(vec![Outline { shells: Vec::new(), by: scope.by, form: Form::Merged(how, pieces), clock: scope.clock.clone(), modifiers, turn: [0.0, 1.0], name: item["nm"].as_str().unwrap_or("Shape") }])
    }

    /// Where a repeater puts its copies, and how solid each one is.
    fn copies(&mut self, item: &Value, scope: &Scope) -> Vec<Copied> {
        let (transform, clock) = (&item["tr"], &scope.clock);
        let count = self.number(&item["c"], clock, 1.0).map(|c| c.round().clamp(0.0, COPIES as f64));
        let offset = self.number(&item["o"], clock, 0.0);
        let way = Way::read(transform, clock, self.step).remove(0);
        let [from, to] = ["so", "eo"].map(|key| self.number(&transform[key], clock, 100.0).map(|o| (o / 100.0).clamp(0.0, 1.0)));
        let step = self.step;
        let one = |i: usize| {
            let n = |t: f64| i as f64 + offset.at(t);
            let of = |prop: &Prop<f64>, slack: f64, at: &dyn Fn(f64, f64) -> f64| Prop::bent(&[prop.beats(), offset.beats()], step, slack, |t| at(prop.at(t), n(t)));
            let grow = |s: f64, n: f64| s.abs().powf(n) * if s < 0.0 && i % 2 == 1 { -1.0 } else { 1.0 };
            let [x, y] = &way.position;
            let way = Way {
                position: [of(x, 0.05, &|p, n| p * n + way.anchor.x), of(y, 0.05, &|p, n| p * n + way.anchor.y)],
                scale: way.scale.each_ref().map(|s| of(s, 1e-3, &grow)),
                turn: of(&way.turn, 0.05, &|r, n| r * n),
                ..Way::new(way.anchor, [Prop::still(0.0), Prop::still(0.0)])
            };
            let i = i as f64;
            let is_there = Prop::bent(&[count.beats()], step, 1e-3, |t| f64::from(u8::from(i < count.at(t).round())));
            let opacity = Prop::bent(&[from.beats(), to.beats(), count.beats()], step, 1e-3, |t| {
                let last = (count.at(t).round() - 1.0).max(1.0);
                from.at(t).mix(&to.at(t), (i / last).min(1.0)) * is_there.at(t)
            });
            Copied { way, opacity, is_there }
        };
        (0..count.peak() as usize).map(one).collect()
    }

    /// One layer for all outlines that go together, painted with a style.
    fn painted(&mut self, outlines: Vec<Outline>, style: &Style) -> Result<Vec<Item>, String> {
        let mut out: Vec<Item> = Vec::new();
        let mut rest = outlines.into_iter().peekable();
        while let Some(first) = rest.next() {
            let mut same = vec![first];
            while let Some(next) = rest.next_if(|o| o.goes_with(&same[0])) {
                same.push(next);
            }
            let shells = same[0].shells.clone();
            // What fills an open path also lies under a line that is not there.
            let parts = if style.fill.is_some() && style.line.is_some() && same.iter().any(Outline::is_open) { style.apart() } else { vec![style.clone()] };
            for style in &parts {
                if let Some(piece) = self.layer(&same, style)? {
                    out.push((shells.clone(), piece));
                }
            }
        }
        // Those of the file are from front to back.
        out.reverse();
        Ok(out)
    }

    fn layer(&mut self, outlines: &[Outline], style: &Style) -> Result<Option<Piece>, String> {
        let changes = outlines[0].changes(self);
        let mut motion = Map::new();
        if let [Outline { form: Form::Merged(how, pieces), .. }] = outlines {
            return self.boolean(how, pieces.clone(), style, outlines[0].name);
        }
        let simple = match outlines {
            [one] if changes.trim.is_none() => self.simple(one, &changes.radius, &mut motion),
            _ => None,
        };
        let Some((mut json, own, size)) = simple.or_else(|| self.vector(outlines, &changes.radius, style.fill.is_some(), &mut motion)) else { return Ok(None) };
        self.made()?;
        if let Some(trim) = changes.trim.as_ref().filter(|_| style.line.is_some()) {
            for (name, track) in [("trimStart", &trim[0]), ("trimEnd", &trim[1])] {
                motion.extend(track.show(self.end).map(|keys| (name.to_owned(), keys)));
                // What does not move still has to be said.
                if track.is_still() && *track.first() != f64::from(u8::from(name == "trimEnd")) {
                    motion.insert(name.into(), json!([{"time": 0, "value": track.first().show()}]));
                }
            }
        }
        style.put(&mut json, &mut motion, own, size, self.end);
        json["name"] = json!(outlines[0].name);
        if !motion.is_empty() {
            json["motion"] = Value::Object(motion);
        }
        Ok(Some(Piece { json, area: own.transform_rect_bbox(Rect::new(0.0, 0.0, size[0], size[1])) }))
    }

    /// Layers whose shapes become one.
    fn boolean(&mut self, how: &str, pieces: Vec<Piece>, style: &Style, name: &str) -> Result<Option<Piece>, String> {
        let Some(area) = pieces.iter().map(|p| p.area).reduce(|a, b| a.union(b)) else { return Ok(None) };
        self.made()?;
        let mut motion = Map::new();
        let mut json = json!({"type": "BOOLEAN_OPERATION", "booleanOperation": how, "name": name, "children": pieces.into_iter().map(|p| p.json).collect::<Vec<_>>()});
        if style.has_gradient() {
            self.drawing.skip("gradient on merged paths");
        }
        style.put(&mut json, &mut motion, Affine::translate(area.origin().to_vec2()), [area.width(), area.height()], self.end);
        if !motion.is_empty() {
            json["motion"] = Value::Object(motion);
        }
        Ok(Some(Piece { json, area }))
    }

    /// A rectangle or ellipse that stays one where it is placed.
    fn simple(&mut self, outline: &Outline, round: &Prop<f64>, motion: &mut Map<String, Value>) -> Option<(Value, Affine, [f64; 2])> {
        let none = Prop::still(0.0);
        let (center, size, radius) = match &outline.form {
            Form::Rect { center, size, radius, .. } => (center, size, if radius.peak() > 0.0 { radius } else { round }),
            Form::Ellipse { center, size, .. } => (center, size, &none),
            _ => return None,
        };
        let all = parts(outline.by);
        if all.shear.abs() > 1e-3 || radius.peak() > 0.0 && !all.is_even() {
            return None;
        }
        let turn = Affine::rotate(all.angle);
        let wide = [size[0].map(|w| (w * all.scale.x).abs()), size[1].map(|h| (h * all.scale.y).abs())];
        let first = [*wide[0].first(), *wide[1].first()];
        if wide.iter().all(|w| w.peak() < 1e-3) {
            return None;
        }
        let corner = |t: f64| outline.by * Point::new(center[0].at(t), center[1].at(t)) - (turn * Point::new(wide[0].at(t) / 2.0, wide[1].at(t) / 2.0)).to_vec2();
        // The corner of the first moment, whatever happens before it.
        let start = self.first_of(&[&center[..], &wide[..]].concat());
        let own = Affine::translate(corner(start).to_vec2()) * turn;
        let beats: Vec<_> = center.iter().chain(&wide).map(Prop::beats).collect();
        for (name, axis) in [("x", 0), ("y", 1)] {
            let away = |t: f64| { let by = corner(t) - corner(start); if axis == 0 { by.x } else { by.y } };
            motion.extend(Prop::of(&beats, self.step, 0.05, away).show(self.end).map(|k| (name.to_owned(), k)));
        }
        for (name, track) in [("width", &wide[0]), ("height", &wide[1])] {
            motion.extend(track.show(self.end).map(|k| (name.to_owned(), k)));
        }
        let mut json = json!({"type": if matches!(outline.form, Form::Rect { .. }) { "RECTANGLE" } else { "ELLIPSE" },
            "x": own.translation().x.show(), "y": own.translation().y.show(), "width": first[0].max(0.01).show(), "height": first[1].max(0.01).show()});
        if all.angle.abs() > 1e-6 && !(matches!(outline.form, Form::Ellipse { .. }) && size[0] == size[1] && all.is_even()) {
            json["rotation"] = all.angle.to_degrees().show();
        }
        let radius = radius.map(|r| (r * all.scale.x).max(0.0));
        if radius.peak() > 0.0 {
            json["cornerRadius"] = radius.first().show();
            motion.extend(radius.show(self.end).map(|k| ("cornerRadius".to_owned(), k)));
        }
        Some((json, own, first))
    }

    /// When values begin to change, or the start of the animation when they do not.
    fn first_of(&self, props: &[Prop<f64>]) -> f64 {
        props.iter().filter(|p| !p.is_still()).map(|p| p.keys[0].time).fold(f64::INFINITY, f64::min).min(0.0)
    }

    /// Outlines as one vector in the coordinates of its own box.
    fn vector(&mut self, outlines: &[Outline], radius: &Prop<f64>, is_filled: bool, motion: &mut Map<String, Value>) -> Option<(Value, Affine, [f64; 2])> {
        let paths: Vec<Prop<BezPath>> = outlines.iter().filter_map(|o| o.path(self, is_filled)).collect();
        let whole = |t: f64| paths.iter().flat_map(|p| p.at(t).elements().to_vec()).collect::<BezPath>();
        let beats: Vec<_> = paths.iter().map(Prop::beats).collect();
        let path = if let [one] = &paths[..] { one.clone() } else { Prop::of(&beats, self.step, 0.02, whole) };
        // One that begins with nothing shows its first real form.
        let forms = || path.keys.iter().map(|k| &k.value).filter(|p| p.elements().len() > 1);
        let rest = forms().find(|p| !p.bounding_box().is_zero_area()).or_else(|| forms().next())?;
        let room = rest.bounding_box();
        if !(room.is_finite() && room.width().max(room.height()) > 1e-6) {
            return None;
        }
        let own = Affine::translate(room.origin().to_vec2());
        let inside = |p: &BezPath| tidy(&(own.inverse() * p.clone()));
        let mut json = json!({"type": "VECTOR", "x": room.x0.show(), "y": room.y0.show(), "svgPath": inside(rest).show()});
        motion.extend(path.map(inside).show(self.end).map(|k| ("path".to_owned(), k)));
        if radius.peak() > 0.0 {
            let radius = radius.map(|r| (r * growth(outlines[0].by)).max(0.0));
            json["cornerRadius"] = radius.first().show();
            motion.extend(radius.show(self.end).map(|k| ("cornerRadius".to_owned(), k)));
        }
        Some((json, own, [room.width(), room.height()]))
    }
}

/// Lines where curves are straight.
fn tidy(path: &BezPath) -> BezPath {
    use kurbo::PathEl;
    let mut last = Point::ZERO;
    let one = |el: &PathEl| {
        let is_line = matches!(el, PathEl::CurveTo(a, b, c) if (*a - last).hypot() < 1e-6 && (*b - *c).hypot() < 1e-6);
        last = el.end_point().unwrap_or(last);
        if is_line { PathEl::LineTo(last) } else { *el }
    };
    path.elements().iter().map(one).collect()
}

/// Give a layer its opacity. What it shows without a moment is its most solid.
pub fn fade(json: &mut Value, opacity: &Prop<f64>, end: f64) {
    if opacity.peak() < 1.0 {
        json["opacity"] = opacity.peak().max(0.0).show();
    }
    if let Some(keys) = opacity.show(end) {
        json["motion"]["opacity"] = keys;
    }
}

pub fn name(json: &mut Value, item: &Value) {
    if let Some(name) = item["nm"].as_str().filter(|n| !n.is_empty()) {
        json["name"] = json!(name);
    }
}
