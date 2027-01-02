//! Values that change over time: reading them, putting several together and cutting them.

use crate::ease;
use kurbo::{Affine, BezPath, CubicBez, ParamCurve as _, ParamCurveArclen as _, ParamCurveDeriv as _, PathEl, Point};
use serde_json::{Value, json};
use std::rc::Rc;

/// How a value goes from the keyframe before to its own: a curve, or a jump at the end.
pub type Pace = Option<[f64; 4]>;
const EVEN: [f64; 4] = [0.0, 0.0, 1.0, 1.0];
/// Seconds between two keyframes that stand for a jump. The motion of a layer takes those that
/// are closer for one.
const JUMP: f64 = 0.0011;
/// Moments looked at when two values with their own pace become one.
const SAMPLES: usize = 2000;

/// From frames of a composition to seconds of the whole animation.
#[derive(Debug, Clone)]
pub struct Clock {
    pub base: f64,
    /// Seconds one frame takes.
    pub rate: f64,
    /// Set when the composition does not run along evenly. Seconds are its own then.
    warp: Option<Rc<Vec<Look>>>,
}

/// Which second of a composition shows at a second of the animation.
#[derive(Debug, Clone, Copy)]
struct Look {
    time: f64,
    inner: f64,
    is_jump: bool,
}

impl Clock {
    pub fn new(base: f64, rate: f64) -> Self {
        Self { base, rate, warp: None }
    }

    pub fn seconds(&self, frame: f64) -> f64 {
        self.base + frame * self.rate
    }

    /// The clock in a composition that starts at a frame of this one and is stretched, in an
    /// animation that ends at `end`. A negative stretch runs backwards.
    pub fn inside(&self, start: f64, stretch: f64, end: f64) -> Self {
        let base = self.seconds(start);
        if stretch > 0.0 {
            return Self { base, rate: self.rate * stretch, warp: self.warp.clone() };
        }
        let whole = |time| Look { time, inner: time, is_jump: false };
        let looks = self.warp.as_ref().map_or_else(|| vec![whole(0.0), whole(end)], |w| w.to_vec());
        let looks = looks.into_iter().map(|l| Look { inner: (l.inner - base) / stretch, ..l }).collect();
        Self { base: 0.0, rate: self.rate, warp: Some(Rc::new(looks)) }
    }

    /// The clock in a composition whose own second is given, with frames of the length `step`.
    pub fn told(seconds: &Prop<f64>, step: f64) -> Self {
        let beats = seconds.beats();
        let times = if beats.is_empty() { vec![0.0] } else { moments(&[&beats], step) };
        let is_jump = |time: f64| beats.iter().any(|(t, pace)| *t == time && pace.is_none());
        let looks = times.into_iter().map(|time| Look { time, inner: seconds.at(time), is_jump: is_jump(time) }).collect();
        Self { base: 0.0, rate: step, warp: Some(Rc::new(looks)) }
    }

    pub fn is_warped(&self) -> bool {
        self.warp.is_some()
    }

    /// A value of the composition as it changes over the animation.
    fn warped<T: Mix>(&self, prop: Prop<T>) -> Prop<T> {
        let Some(looks) = self.warp.as_ref().filter(|_| !prop.is_still()) else { return prop };
        let jumps: Vec<f64> = prop.keys.iter().skip(1).filter(|k| k.pace.is_none()).map(|k| k.time).collect();
        let mut keys: Vec<Key<T>> = Vec::with_capacity(looks.len());
        for (at, look) in looks.iter().enumerate() {
            let before = looks[at.saturating_sub(1)];
            // Runs along evenly over many frames, so what lies between is looked at too.
            let count = if look.is_jump { 1 } else { ((look.time - before.time) / self.rate.abs().max(1e-3)).ceil().clamp(1.0, SAMPLES as f64) as usize };
            let mut from = before.inner;
            for n in 1..=count {
                let share = n as f64 / count as f64;
                let inner = before.inner + (look.inner - before.inner) * share;
                let is_jump = look.is_jump || jumps.iter().any(|j| *j > from.min(inner) && *j <= from.max(inner));
                keys.push(Key { time: before.time + (look.time - before.time) * share, value: prop.at(inner), pace: if is_jump { None } else { Some(EVEN) } });
                from = inner;
            }
        }
        Prop { keys: thin(keys, 0.02) }
    }

    /// 1 while the seconds of a layer are shown and 0 before and after.
    pub fn window(&self, from: f64, to: f64) -> Prop<f64> {
        let key = |time: f64, value| Key { time: time.clamp(-1e6, 1e6), value, pace: None };
        self.warped(Prop { keys: vec![key(from - 1.0, 0.0), key(from, 1.0), key(to, 0.0)] })
    }
}

pub trait Mix: Clone + PartialEq {
    fn mix(&self, to: &Self, t: f64) -> Self;
    /// As the keyframe of a layer has it.
    fn show(&self) -> Value;
    /// Whether a keyframe with `other` in place of this would look the same.
    fn is_near(&self, other: &Self, slack: f64) -> bool;
}

impl Mix for f64 {
    fn mix(&self, to: &Self, t: f64) -> Self {
        self + (to - self) * t
    }

    fn show(&self) -> Value {
        json!((self * 1e4).round() / 1e4)
    }

    fn is_near(&self, other: &Self, slack: f64) -> bool {
        (self - other).abs() <= slack
    }
}

/// A color without its opacity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tint(pub [f64; 3]);

impl Tint {
    pub fn hex(self) -> String {
        let [r, g, b] = self.0.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        format!("#{r:02X}{g:02X}{b:02X}")
    }
}

impl Mix for Tint {
    fn mix(&self, to: &Self, t: f64) -> Self {
        Self(std::array::from_fn(|i| self.0[i].mix(&to.0[i], t)))
    }

    fn show(&self) -> Value {
        self.hex().into()
    }

    fn is_near(&self, other: &Self, _: f64) -> bool {
        self.0.iter().zip(other.0).all(|(a, b)| (a - b).abs() < 1.0 / 255.0)
    }
}

impl Mix for BezPath {
    /// Both have the same curves in the same order, or the first one stays.
    fn mix(&self, to: &Self, t: f64) -> Self {
        let one = |(a, b): (&PathEl, &PathEl)| match (a, b) {
            (PathEl::MoveTo(a), PathEl::MoveTo(b)) => Some(PathEl::MoveTo(a.lerp(*b, t))),
            (PathEl::CurveTo(a, b, c), PathEl::CurveTo(d, e, f)) => Some(PathEl::CurveTo(a.lerp(*d, t), b.lerp(*e, t), c.lerp(*f, t))),
            (PathEl::ClosePath, PathEl::ClosePath) => Some(PathEl::ClosePath),
            _ => None,
        };
        let mixed = (self.elements().len() == to.elements().len()).then(|| self.elements().iter().zip(to.elements()).map(one).collect::<Option<Self>>());
        mixed.flatten().unwrap_or_else(|| if t < 1.0 { self.clone() } else { to.clone() })
    }

    fn show(&self) -> Value {
        neat(self).to_svg().into()
    }

    fn is_near(&self, other: &Self, slack: f64) -> bool {
        let points = |el: &PathEl| match *el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => vec![p],
            PathEl::QuadTo(a, p) => vec![a, p],
            PathEl::CurveTo(a, b, p) => vec![a, b, p],
            PathEl::ClosePath => Vec::new(),
        };
        let same = |(a, b): (&PathEl, &PathEl)| std::mem::discriminant(a) == std::mem::discriminant(b) && points(a).iter().zip(points(b)).all(|(a, b)| a.distance(b) <= slack);
        self.elements().len() == other.elements().len() && self.elements().iter().zip(other.elements()).all(same)
    }
}

/// A path with coordinates of three digits.
pub fn neat(path: &BezPath) -> BezPath {
    let near = |p: Point| Point::new((p.x * 1e3).round() / 1e3, (p.y * 1e3).round() / 1e3);
    let one = |el: &PathEl| match *el {
        PathEl::MoveTo(p) => PathEl::MoveTo(near(p)),
        PathEl::LineTo(p) => PathEl::LineTo(near(p)),
        PathEl::QuadTo(a, p) => PathEl::QuadTo(near(a), near(p)),
        PathEl::CurveTo(a, b, p) => PathEl::CurveTo(near(a), near(b), near(p)),
        PathEl::ClosePath => PathEl::ClosePath,
    };
    path.elements().iter().map(one).collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Key<T> {
    /// Seconds from the start of the whole animation, which may be before it.
    pub time: f64,
    pub value: T,
    pub pace: Pace,
}

/// One value over time, with at least one keyframe.
#[derive(Debug, Clone, PartialEq)]
pub struct Prop<T> {
    pub keys: Vec<Key<T>>,
}

/// Times and paces of a value that changes, and nothing for one that does not.
pub type Beats = Vec<(f64, Pace)>;

impl<T: Mix> Prop<T> {
    pub fn still(value: T) -> Self {
        Self { keys: vec![Key { time: 0.0, value, pace: None }] }
    }

    pub fn is_still(&self) -> bool {
        self.keys.iter().all(|k| k.value == self.keys[0].value)
    }

    pub fn first(&self) -> &T {
        &self.keys[0].value
    }

    pub fn beats(&self) -> Beats {
        if self.is_still() { Vec::new() } else { self.keys.iter().map(|k| (k.time, k.pace)).collect() }
    }

    pub fn at(&self, time: f64) -> T {
        let next = self.keys.partition_point(|k| k.time <= time);
        let (Some(before), Some(after)) = (next.checked_sub(1).map(|i| &self.keys[i]), self.keys.get(next)) else {
            return self.keys[next.min(self.keys.len() - 1)].value.clone();
        };
        match after.pace {
            Some(curve) => before.value.mix(&after.value, ease::curve(curve, (time - before.time) / (after.time - before.time))),
            None => before.value.clone(),
        }
    }

    /// A sum of others, or something as even. Keyframes stay as they are when the others change
    /// together, and are taken at every frame when they do not.
    pub fn of(parts: &[Beats], step: f64, slack: f64, at: impl Fn(f64) -> T) -> Self {
        let moving: Vec<&Beats> = parts.iter().filter(|b| !b.is_empty()).collect();
        let Some(first) = moving.first() else { return Self::still(at(0.0)) };
        if moving.iter().all(|b| b == first) {
            return Self { keys: first.iter().map(|&(time, pace)| Key { time, value: at(time), pace }).collect() };
        }
        Self::bent(parts, step, slack, at)
    }

    /// Any value made of others, taken at every frame.
    pub fn bent(parts: &[Beats], step: f64, slack: f64, at: impl Fn(f64) -> T) -> Self {
        let moving: Vec<&Beats> = parts.iter().filter(|b| !b.is_empty()).collect();
        if moving.is_empty() {
            return Self::still(at(0.0));
        }
        let keys = moments(&moving, step).into_iter().map(|time| Key { time, value: at(time), pace: Some(EVEN) }).collect();
        Self { keys: thin(keys, slack) }
    }

    pub fn map<U: Mix>(&self, f: impl Fn(&T) -> U) -> Prop<U> {
        Prop { keys: self.keys.iter().map(|k| Key { time: k.time, value: f(&k.value), pace: k.pace }).collect() }
    }

    /// What is left from a moment on.
    fn since(self, start: f64) -> Self {
        let next = self.keys.partition_point(|k| k.time <= start);
        let Some(last) = next.checked_sub(1).filter(|_| self.keys[0].time < start) else { return self };
        let mut out = vec![Key { time: start, value: self.at(start), pace: None }];
        let mut rest = self.keys.into_iter().skip(last);
        let before = rest.next().map_or(start, |k| k.time);
        if let Some(key) = rest.next() {
            let pace = key.pace.and_then(|curve| split(curve, (start - before) / (key.time - before)).map(|(_, after)| after));
            // A curve that is over needs only its end.
            out.push(Key { pace: if key.pace.is_some() { pace.or(Some(EVEN)) } else { None }, ..key });
        }
        out.extend(rest);
        Self { keys: out }
    }

    /// What happens up to a moment.
    fn until(self, end: f64) -> Self {
        let next = self.keys.partition_point(|k| k.time <= end);
        if next == 0 || next == self.keys.len() {
            return self;
        }
        let value = self.at(end);
        let (before, after) = (self.keys[next - 1].time, &self.keys[next]);
        let pace = after.pace.map(|curve| split(curve, (end - before) / (after.time - before)).map_or(EVEN, |(first, _)| first));
        let mut keys = self.keys[..next].to_vec();
        if end - before > JUMP {
            keys.push(Key { time: end, value, pace });
        }
        Self { keys }
    }

    /// The keyframes from the start of the animation to its end as a layer keeps them, or nothing
    /// when the value stays.
    pub fn show(&self, end: f64) -> Option<Value> {
        let cut = self.clone().since(0.0).until(end);
        if cut.is_still() {
            return None;
        }
        let time = |t: f64| (t * 1e4).round() / 1e4;
        let one = |k: &Key<T>| {
            let easing = match k.pace {
                None => json!("HOLD"),
                Some(EVEN) => json!("LINEAR"),
                Some(curve) => json!(curve.map(|n| (n * 1e4).round() / 1e4)),
            };
            json!({"time": time(k.time.max(0.0)), "value": k.value.show(), "easing": easing})
        };
        Some(cut.keys.iter().map(one).collect())
    }
}

impl Prop<f64> {
    /// The value while a layer is there, and 0 before and after.
    pub fn within(self, from: f64, to: f64, end: f64) -> Self {
        let mut out = self;
        if from > JUMP {
            let mut keys = vec![Key { time: 0.0, value: 0.0, pace: None }];
            let shown = out.since(from);
            let first = shown.keys[0].value;
            keys.push(Key { time: from, value: first, pace: None });
            keys.extend(shown.keys.into_iter().filter(|k| k.time > from));
            out = Self { keys };
        }
        if to < end - JUMP {
            out = out.until(to - JUMP);
            out.keys.retain(|k| k.time < to);
            if out.keys.is_empty() || out.keys[0].time > 0.0 {
                let first = out.keys.first().map_or(0.0, |k| k.value);
                out.keys.insert(0, Key { time: 0.0, value: first, pace: None });
            }
            out.keys.push(Key { time: to, value: 0.0, pace: None });
        }
        out
    }

    pub fn peak(&self) -> f64 {
        self.keys.iter().map(|k| k.value).fold(0.0, |a: f64, b| if b.abs() > a.abs() { b } else { a })
    }
}

/// When to look at values that change on their own, in order.
fn moments(parts: &[&Beats], step: f64) -> Vec<f64> {
    let all = || parts.iter().flat_map(|b| b.iter());
    let (from, to) = all().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), (t, _)| (a.min(*t), b.max(*t)));
    let step = step.max((to - from) / SAMPLES as f64).max(1e-3);
    let mut out: Vec<f64> = (0..).map(|i| from + f64::from(i) * step).take_while(|t| *t < to).collect();
    // Keyframes are looked at as they are, and a jump also right before it.
    out.extend(all().map(|(t, _)| *t));
    out.extend(all().filter(|(_, pace)| pace.is_none()).map(|(t, _)| t - JUMP).filter(|t| *t > from));
    out.sort_by(f64::total_cmp);
    out.dedup_by(|b, a| *b - *a < JUMP * 0.9);
    out
}

/// Leave out keyframes between which a line passes within `slack` anyway.
fn thin<T: Mix>(keys: Vec<Key<T>>, slack: f64) -> Vec<Key<T>> {
    if keys.len() < 3 {
        return keys;
    }
    let mut keep = vec![false; keys.len()];
    let mut from = 0;
    // Split at every jump, including the last one. Both sides must survive.
    let jumps = (1..keys.len()).filter(|&i| keys[i].pace.is_none());
    for end in jumps.chain(std::iter::once(keys.len())) {
        keep[from] = true;
        while from + 1 < end {
            let fits = |to: usize| {
                let (a, b) = (&keys[from], &keys[to]);
                keys[from + 1..to].iter().all(|k| {
                    let t = (k.time - a.time) / (b.time - a.time);
                    k.value.is_near(&a.value.mix(&b.value, t), slack)
                })
            };
            // Grow a straight span, then refine its end. Check every skipped sample.
            let mut to = from + 1;
            let mut step = 1;
            while to + 1 < end {
                let next = (to + step).min(end - 1);
                if fits(next) {
                    to = next;
                    step *= 2;
                } else if step > 1 {
                    step /= 2;
                } else {
                    break;
                }
            }
            keep[to] = true;
            from = to;
        }
        from = end;
    }
    keys.into_iter().zip(keep).filter_map(|(k, keep)| keep.then_some(k)).collect()
}

/// The curves before and after the share `t` of the time, each from (0, 0) to (1, 1). There is
/// none when one side does not change.
fn split([a, b, c, d]: [f64; 4], t: f64) -> Option<([f64; 4], [f64; 4])> {
    let curve = CubicBez::new((0.0, 0.0), (a, b), (c, d), (1.0, 1.0));
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..40 {
        let middle = (low + high) / 2.0;
        if curve.eval(middle).x < t { low = middle } else { high = middle }
    }
    let scaled = |part: CubicBez| {
        let (w, h) = (part.p3.x - part.p0.x, part.p3.y - part.p0.y);
        (w > 1e-6 && h.abs() > 1e-6).then(|| {
            let [p, q] = [part.p1, part.p2].map(|p| (((p.x - part.p0.x) / w).clamp(0.0, 1.0), ((p.y - part.p0.y) / h).clamp(-100.0, 100.0)));
            [p.0, p.1, q.0, q.1]
        })
    };
    Some((scaled(curve.subsegment(0.0..low))?, scaled(curve.subsegment(low..1.0))?))
}

/// Numbers of a vector, or of a single one.
fn numbers(value: &Value) -> Option<Vec<f64>> {
    match value {
        Value::Number(n) => Some(vec![n.as_f64()?]),
        Value::Array(list) => list.iter().map(Value::as_f64).collect::<Option<Vec<_>>>().filter(|l| !l.is_empty()),
        _ => None,
    }
}

/// Keyframes of a property as they are in the file.
fn frames(value: &Value) -> Option<&Vec<Value>> {
    value["k"].as_array().filter(|list| list.first().is_some_and(|k| k.get("t").is_some()))
}

/// The pace of one dimension from a keyframe to the next.
fn pace(frame: &Value, dim: usize) -> Pace {
    if frame["h"].as_f64() == Some(1.0) || frame["h"] == true {
        return None;
    }
    let part = |side: &str, axis: &str, or: f64| {
        let given = &frame[side][axis];
        let one = given.as_array().map_or(given, |l| l.get(dim).or(l.first()).unwrap_or(&Value::Null));
        one.as_f64().unwrap_or(or)
    };
    let curve = [part("o", "x", 0.0).clamp(0.0, 1.0), part("o", "y", 0.0).clamp(-100.0, 100.0), part("i", "x", 1.0).clamp(0.0, 1.0), part("i", "y", 1.0).clamp(-100.0, 100.0)];
    // Handles on the line between the ends do not bend it.
    let is_even = curve[0] == curve[1] && curve[2] == curve[3];
    Some(if is_even { EVEN } else { curve })
}

/// Read keyframes with `one` for the value of each, for the pace of the dimension `dim`.
fn read<T: Mix>(value: &Value, clock: &Clock, dim: usize, one: impl Fn(&Value) -> Option<T>) -> Option<Prop<T>> {
    let Some(frames) = frames(value) else { return Some(Prop::still(one(&value["k"])?)) };
    let mut keys: Vec<Key<T>> = Vec::with_capacity(frames.len());
    let mut arriving: Pace = None;
    let mut end: Option<T> = None;
    for frame in frames {
        let time = clock.seconds(frame["t"].as_f64()?);
        let start = one(&frame["s"]);
        // Older files also say where a keyframe goes, which is not always where the next one is.
        if let Some(end) = end.take() {
            match &start {
                Some(start) if *start != end => {
                    keys.push(Key { time: time - JUMP, value: end, pace: arriving });
                    arriving = None;
                }
                Some(_) => {}
                None => {
                    keys.push(Key { time, value: end, pace: arriving });
                    continue;
                }
            }
        }
        let value = start.or_else(|| keys.last().map(|k| k.value.clone()))?;
        keys.push(Key { time, value, pace: arriving });
        arriving = pace(frame, dim);
        end = one(&frame["e"]);
    }
    for i in 1..keys.len() {
        // Two at one moment are a jump.
        if keys[i].time - keys[i - 1].time < JUMP * 0.9 {
            keys[i - 1].time = keys[i].time - JUMP;
            keys[i].pace = None;
        }
    }
    keys.sort_by(|a, b| a.time.total_cmp(&b.time));
    (!keys.is_empty()).then(|| clock.warped(Prop { keys }))
}

/// One dimension of a vector.
pub fn number(value: &Value, dim: usize, clock: &Clock) -> Option<Prop<f64>> {
    read(value, clock, dim, |v| { let l = numbers(v)?; l.get(dim).copied() })
}

pub fn tint(value: &Value, clock: &Clock) -> Option<Prop<Tint>> {
    let one = |v: &Value| {
        let l = numbers(v).filter(|l| l.len() >= 3)?;
        // The oldest files count from 0 to 255.
        let whole = if l[..3].iter().any(|v| *v > 1.0) { 255.0 } else { 1.0 };
        Some(Tint([l[0] / whole, l[1] / whole, l[2] / whole]))
    };
    read(value, clock, 0, one)
}

/// The first of all values, such as those of a gradient.
pub fn list(value: &Value) -> Option<Vec<f64>> {
    frames(value).map_or_else(|| numbers(&value["k"]), |frames| numbers(&frames[0]["s"]))
}

pub fn is_moving(value: &Value) -> bool {
    frames(value).is_some_and(|frames| frames.len() > 1)
}

/// A point, which may go along a curve of its own.
pub fn point(value: &Value, clock: &Clock, step: f64) -> Option<[Prop<f64>; 2]> {
    let straight = [number(value, 0, clock)?, number(value, 1, clock)?];
    let bend = |frame: &Value, key: &str| {
        let part = |i: usize| frame[key][i].as_f64().unwrap_or(0.0);
        (part(0), part(1))
    };
    let Some(frames) = frames(value).filter(|f| f.iter().any(|f| bend(f, "to") != (0.0, 0.0) || bend(f, "ti") != (0.0, 0.0))) else {
        return Some(straight);
    };
    let mut out: [Vec<Key<f64>>; 2] = Default::default();
    let place = |frame: &Value, key: &str| numbers(&frame[key]).and_then(|l| Some(Point::new(*l.first()?, *l.get(1)?)));
    for (i, frame) in frames.iter().enumerate() {
        let time = clock.seconds(frame["t"].as_f64()?);
        let from = place(frame, "s").or_else(|| Some(Point::new(out[0].last()?.value, out[1].last()?.value)))?;
        let mut add = |time: f64, at: Point, pace: Pace| {
            for (keys, value) in out.iter_mut().zip([at.x, at.y]) {
                if keys.last().is_none_or(|k| time - k.time > JUMP * 0.9) {
                    keys.push(Key { time, value, pace });
                }
            }
        };
        add(time, from, Some(EVEN));
        let Some(next) = frames.get(i + 1) else { continue };
        let to = place(frame, "e").or_else(|| place(next, "s")).unwrap_or(from);
        let end = clock.seconds(next["t"].as_f64()?);
        let Some(curve) = pace(frame, 0) else {
            add(end - JUMP, from, Some(EVEN));
            continue;
        };
        let (out_by, in_by) = (bend(frame, "to"), bend(frame, "ti"));
        let way = CubicBez::new(from, from + kurbo::Vec2::from(out_by), to + kurbo::Vec2::from(in_by), to);
        let length = way.arclen(0.01);
        let count = ((end - time) / step).ceil().clamp(1.0, 600.0) as usize;
        for n in 1..count {
            let t = n as f64 / count as f64;
            add(time + (end - time) * t, along(&way, length, ease::curve(curve, t)), Some(EVEN));
        }
        if place(next, "s").is_some_and(|start| start != to) {
            add(end - JUMP, to, Some(EVEN));
        }
    }
    Some(out.map(|keys| clock.warped(Prop { keys: thin(keys, 0.02) })))
}

/// The point after a share of the length of a curve, which goes on straight past its ends.
fn along(way: &CubicBez, length: f64, share: f64) -> Point {
    if length <= 0.0 {
        return way.p0;
    }
    let end = share.clamp(0.0, 1.0);
    let at = if end == share { way.inv_arclen(share * length, 0.01) } else { end };
    let ahead = way.deriv().eval(at.clamp(1e-3, 1.0 - 1e-3)).to_vec2();
    way.eval(at) + if end == share { kurbo::Vec2::ZERO } else { ahead.normalize() * (share - end) * length }
}

/// A path with a curve for every line, so that two of them can turn into each other.
pub fn path(value: &Value, clock: &Clock) -> Option<Prop<BezPath>> {
    read(value, clock, 0, |v| bezier(v.as_array().map_or(v, |l| l.first().unwrap_or(&Value::Null))))
}

fn bezier(value: &Value) -> Option<BezPath> {
    let points = |key: &str| -> Option<Vec<Point>> { value[key].as_array()?.iter().map(|p| Some(Point::new(p[0].as_f64()?, p[1].as_f64()?))).collect() };
    let (spots, before, after) = (points("v")?, points("i")?, points("o")?);
    if before.len() != spots.len() || after.len() != spots.len() {
        return None;
    }
    Some(closed(&spots, &before, &after, value["c"].as_bool().unwrap_or(false)))
}

/// A path through points with handles before and after each, relative to it.
pub fn closed(spots: &[Point], before: &[Point], after: &[Point], is_closed: bool) -> BezPath {
    let mut out = BezPath::new();
    let Some(first) = spots.first() else { return out };
    out.move_to(*first);
    let count = spots.len();
    for i in 1..count + usize::from(is_closed && count > 1) {
        let (from, to) = (i - 1, i % count);
        out.curve_to(spots[from] + after[from].to_vec2(), spots[to] + before[to].to_vec2(), spots[to]);
    }
    if is_closed {
        out.close_path();
    }
    out
}

/// A path in other coordinates.
pub fn placed(path: &Prop<BezPath>, by: Affine) -> Prop<BezPath> {
    path.map(|p| by * p.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLOCK: Clock = Clock { base: 0.0, rate: 0.1, warp: None };

    #[test]
    fn keyframes_of_old_and_new_files_say_the_same() {
        let easing = json!({"o": {"x": [0.3], "y": [0.0]}, "i": {"x": [0.6], "y": [1.0]}});
        let with = |mut frame: Value| {
            frame.as_object_mut().unwrap().extend(easing.as_object().unwrap().clone());
            frame
        };
        let new = json!({"a": 1, "k": [with(json!({"t": 0, "s": [0]})), with(json!({"t": 10, "s": [100]})), {"t": 20, "s": [50]}]});
        let old = json!({"a": 1, "k": [with(json!({"t": 0, "s": [0], "e": [100]})), with(json!({"t": 10, "s": [100], "e": [50]})), {"t": 20}]});
        let read = number(&new, 0, &CLOCK).unwrap();
        assert_eq!(read, number(&old, 0, &CLOCK).unwrap());
        assert_eq!(read.keys.iter().map(|k| (k.time, k.value)).collect::<Vec<_>>(), [(0.0, 0.0), (1.0, 100.0), (2.0, 50.0)]);
        // The curve of a keyframe leads to the next one.
        assert_eq!(read.keys[1].pace, Some([0.3, 0.0, 0.6, 1.0]));
        // One that ends elsewhere than the next begins jumps there.
        let jump = number(&json!({"k": [with(json!({"t": 0, "s": [0], "e": [100]})), {"t": 10, "s": [20], "h": 1}, {"t": 20, "s": [30]}]}), 0, &CLOCK).unwrap();
        assert!((jump.at(0.9985) - 100.0).abs() < 1.0 && jump.at(1.0) == 20.0 && jump.at(1.99) == 20.0 && jump.at(2.0) == 30.0);
    }

    #[test]
    fn a_cut_value_goes_on_as_before() {
        let whole = Prop { keys: vec![Key { time: -1.0, value: 0.0, pace: None }, Key { time: 1.0, value: 10.0, pace: Some([0.4, 0.0, 0.2, 1.0]) }, Key { time: 3.0, value: 4.0, pace: Some([0.7, 0.1, 0.9, 0.4]) }] };
        let cut = whole.clone().since(0.0).until(2.0);
        assert_eq!((cut.keys[0].time, cut.keys.last().unwrap().time), (0.0, 2.0));
        for i in 0..=20 {
            let t = f64::from(i) / 10.0;
            assert!((cut.at(t) - whole.at(t)).abs() < 1e-3, "at {t}: {} and {}", cut.at(t), whole.at(t));
        }
        let shown = whole.clone().within(0.5, 1.5, 3.0);
        assert_eq!((shown.at(0.4), shown.at(1.6)), (0.0, 0.0));
        assert!((shown.at(0.8) - whole.at(0.8)).abs() < 1e-3 && (shown.at(1.4) - whole.at(1.4)).abs() < 1e-3);
        // A layer that is there from the start and goes away.
        let steady = Prop::still(0.5).within(0.0, 2.0, 3.0);
        assert_eq!((steady.at(0.0), steady.at(1.9), steady.at(2.0)), (0.5, 0.5, 0.0));
    }

    #[test]
    fn a_jump_at_the_last_key_preserves_the_approach_and_pause() {
        let keys = vec![
            Key { time: 0., value: 0., pace: None },
            Key { time: 1., value: 1., pace: Some(EVEN) },
            Key { time: 2., value: 2., pace: None },
        ];
        let cut = Prop { keys: thin(keys, 0.05) };
        assert!((cut.at(0.5) - 0.5).abs() < 1e-9);
        assert_eq!(cut.at(1.9), 1.);
        assert_eq!(cut.at(2.), 2.);
        let straight = (0..=2000).map(|i| Key { time: f64::from(i), value: f64::from(i), pace: Some(EVEN) }).collect();
        assert_eq!(thin(straight, 1e-9).len(), 2);
    }

    #[test]
    fn values_with_their_own_pace_are_followed_closely() {
        let a = Prop { keys: vec![Key { time: 0.0, value: 0.0, pace: None }, Key { time: 1.0, value: 100.0, pace: Some([0.4, 0.0, 0.6, 1.0]) }] };
        let b = Prop { keys: vec![Key { time: 0.0, value: 0.0, pace: None }, Key { time: 0.5, value: 30.0, pace: None }, Key { time: 1.0, value: -30.0, pace: Some(EVEN) }] };
        let coarse = Prop::of(&[a.beats(), b.beats()], 0.02, 0.05, |t| a.at(t) + b.at(t));
        assert!(coarse.keys.len() < 45, "retained {} keys", coarse.keys.len());
        for i in 0..=50 {
            let t = f64::from(i) / 50.0;
            assert!((coarse.at(t) - a.at(t) - b.at(t)).abs() <= 0.05, "at {t}");
        }
        let sum = Prop::of(&[a.beats(), b.beats()], 0.005, 0.05, |t| a.at(t) + b.at(t));
        assert!(sum.keys.len() < 100, "{}", sum.keys.len());
        for i in 0..=50 {
            let t = f64::from(i) / 50.0;
            assert!((sum.at(t) - a.at(t) - b.at(t)).abs() < 0.2, "at {t}");
        }
        // Those that change together keep their keyframes.
        assert_eq!(Prop::of(&[a.beats(), a.beats(), Vec::new()], 0.02, 0.05, |t| 2.0 * a.at(t)).keys.len(), 2);
    }

    #[test]
    fn a_point_goes_along_its_curve() {
        let value = json!({"a": 1, "k": [
            {"t": 0, "s": [0, 0], "o": {"x": 0, "y": 0}, "i": {"x": 1, "y": 1}, "to": [0, 55.2], "ti": [-55.2, 0]}, {"t": 10, "s": [100, 100]}]});
        let [x, y] = point(&value, &CLOCK, 0.02).unwrap();
        for i in 0..=10 {
            // A quarter of a circle around (100, 0), at an even speed.
            let turn = f64::from(i) / 10.0 * std::f64::consts::FRAC_PI_2;
            let at = (x.at(f64::from(i) / 10.0), y.at(f64::from(i) / 10.0));
            assert!((at.0 - 100.0 + 100.0 * turn.cos()).abs() < 0.2 && (at.1 - 100.0 * turn.sin()).abs() < 0.2, "{at:?}");
        }
    }

    #[test]
    fn broken_values_are_refused() {
        assert!(number(&json!({"k": "x"}), 0, &CLOCK).is_none());
        assert!(number(&json!({"k": [{"t": "a", "s": [1]}]}), 0, &CLOCK).is_none());
        assert!(path(&json!({"k": {"v": [[0, 0], [1, 1]], "i": [[0, 0]], "o": [[0, 0], [0, 0]]}}), &CLOCK).is_none());
        assert!(tint(&json!({"k": [1, 2]}), &CLOCK).is_none());
        assert_eq!(tint(&json!({"k": [255, 0, 0, 1]}), &CLOCK).unwrap().first().hex(), "#FF0000");
    }
}
