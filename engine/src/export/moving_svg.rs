//! A film as an SVG whose own animations (w3.org/TR/SVG11/animate.html) browsers play, also where
//! it is shown as a picture. Programs without them show its first moment.

use super::{
    film::{
        Film,
        outline::{EACH, Outline},
        parts::{Group, Ink, Part, Pen, Picture, Place, Shape, Shown, reach},
        series::{Pace, Series},
    },
    svg::{blending, escape, matrix, mime, num, num_fine, path_data, shape as static_shape, style},
};
use crate::ease;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use kurbo::{Affine, BezPath, Cap, Join, Point, Rect};
use rustc_hash::FxHashMap;
use std::fmt::Write as _;

/// How far numbers may be off: units of length, degrees and shares.
mod slack {
    pub const LENGTH: f64 = 0.02;
    pub const TURN: f64 = 0.02;
    pub const SHARE: f64 = 0.0005;
}

/// Straight steps in a second where a curve swings out further than SVG can say.
const STEPS: f64 = 30.0;
/// A line this short is none.
const NOTHING: f64 = 1e-5;

pub fn write(film: &Film, names: bool, prefix: String) -> String {
    let goes = if film.is_looping { "repeatCount=\"indefinite\"" } else { "fill=\"freeze\"" };
    let timing = format!("dur=\"{}s\" {goes}", num(film.end));
    let mut w = Writer { film, names, prefix, timing, body: String::new(), defs: String::new(), made: 0, pictures: FxHashMap::default() };
    w.parts(&film.parts);
    let Rect { x0, y0, .. } = film.area;
    let (width, height) = (num(film.area.width()), num(film.area.height()));
    let defs = if w.defs.is_empty() { String::new() } else { format!("<defs>\n{}</defs>\n", w.defs) };
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"{} {} {width} {height}\" fill=\"none\">\n{}{defs}</svg>\n",
        num(x0),
        num(y0),
        w.body
    )
}

/// What an element says about itself, and the animations inside it.
#[derive(Default)]
struct Look {
    attributes: String,
    inside: String,
}

impl Look {
    fn say(&mut self, text: &str) -> &mut Self {
        self.attributes += text;
        self
    }

    /// An element with nothing else inside. Its name may have attributes after it.
    fn element(&self, name: &str) -> String {
        let tag = name.split(' ').next().unwrap_or(name);
        if self.inside.is_empty() { format!("<{name}{}/>\n", self.attributes) } else { format!("<{name}{}>{}</{tag}>\n", self.attributes, self.inside) }
    }
}

struct Writer<'a> {
    film: &'a Film,
    names: bool,
    prefix: String,
    /// How long animations take and what comes after.
    timing: String,
    body: String,
    defs: String,
    made: u32,
    /// Pictures written so far, by the address of their bytes.
    pictures: FxHashMap<usize, String>,
}

fn color(c: &[f64]) -> String {
    let [r, g, b] = [c[0], c[1], c[2]].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Lines through points with handles, which are written alike so that they turn into each other.
fn curves(outline: &Outline, points: &[f64]) -> String {
    let mut out = BezPath::new();
    for contour in &outline.contours {
        let all = &points[contour.from * EACH..(contour.from + contour.count) * EACH];
        let at = |i: usize, which: usize| Point::new(all[i * EACH + which], all[i * EACH + which + 1]);
        out.move_to(at(0, 0));
        (1..contour.count).for_each(|i| out.curve_to(at(i - 1, 4), at(i, 2), at(i, 0)));
        if contour.closed {
            out.curve_to(at(contour.count - 1, 4), at(0, 2), at(0, 0));
            out.close_path();
        }
    }
    path_data(&out)
}

/// The same with straight lines where nothing is curved.
fn plain(outline: &Outline) -> BezPath {
    let points = outline.points.first();
    let mut out = BezPath::new();
    for contour in &outline.contours {
        let all = &points[contour.from * EACH..(contour.from + contour.count) * EACH];
        let at = |i: usize, which: usize| Point::new(all[i * EACH + which], all[i * EACH + which + 1]);
        out.move_to(at(0, 0));
        let mut go = |from: usize, to: usize, is_last: bool| {
            let (a, b, end) = (at(from, 4), at(to, 2), at(to, 0));
            if a != at(from, 0) || b != end {
                out.curve_to(a, b, end);
            } else if !is_last {
                out.line_to(end);
            }
        };
        (1..contour.count).for_each(|i| go(i - 1, i, false));
        if contour.closed {
            go(contour.count - 1, 0, true);
            out.close_path();
        }
    }
    out
}

impl Writer<'_> {
    fn id(&mut self) -> String {
        self.made += 1;
        format!("{}{}", self.prefix, self.made)
    }

    /// Write into the definitions instead of the drawing.
    fn aside(&mut self, write: impl FnOnce(&mut Self)) -> String {
        let body = std::mem::take(&mut self.body);
        write(self);
        std::mem::replace(&mut self.body, body)
    }

    // ── Values ────────────────────────────────────────────────────────────

    /// A time as a share of the whole.
    fn moment(&self, time: f64) -> String {
        let share = (time / self.film.end).clamp(0.0, 1.0);
        ((share * 1e6).round() / 1e6).to_string()
    }

    /// The moments, values and curves of an animation, as attributes.
    fn course(&self, series: &Series, slack: f64, show: &dyn Fn(&[f64]) -> String) -> String {
        let end = self.film.end;
        if series.is_still(slack) {
            let value = show(series.first());
            return format!("values=\"{value};{value}\" keyTimes=\"0;1\" {}", self.timing);
        }
        let keys = series.keys(&self.film.score, slack);
        /// Time, value, and the curve from the one before it.
        type Stop = (f64, String, [f64; 4]);
        let mut list: Vec<Stop> = Vec::new();
        const EVEN: [f64; 4] = [0.0, 0.0, 1.0, 1.0];
        if keys[0].time > 0.0 {
            list.push((0.0, show(&keys[0].value), EVEN));
        }
        let mut curve = EVEN;
        for (i, key) in keys.iter().enumerate() {
            list.push((key.time, show(&key.value), curve));
            curve = EVEN;
            let Some(next) = keys.get(i + 1) else { break };
            match key.pace {
                Pace::Line => {}
                Pace::Hold if key.value == next.value => {}
                Pace::Hold => list.push((next.time, show(&key.value), EVEN)),
                Pace::Curve(c) if c.iter().all(|v| (0.0..=1.0).contains(v)) => curve = c,
                Pace::Curve(c) => {
                    let length = next.time - key.time;
                    let count = (length * STEPS).ceil().max(2.0);
                    for step in 1..count as usize {
                        let share = step as f64 / count;
                        let along = ease::curve(c, share);
                        let value: Vec<f64> = key.value.iter().zip(&next.value).map(|(a, b)| a + (b - a) * along).collect();
                        list.push((key.time + length * share, show(&value), EVEN));
                    }
                }
            }
        }
        let last = list.last().expect("there is a keyframe").clone();
        if last.0 < end {
            list.push((end, last.1, EVEN));
        }
        let join = |f: &dyn Fn(&Stop) -> String, from: usize| list[from..].iter().map(f).collect::<Vec<_>>().join(";");
        let times = join(&|k| self.moment(k.0), 0);
        let mut out = format!("values=\"{}\" keyTimes=\"{times}\" {}", join(&|k| k.1.clone(), 0), self.timing);
        if list.iter().any(|k| k.2 != EVEN) {
            let _ = write!(out, " calcMode=\"spline\" keySplines=\"{}\"", join(&|k| k.2.map(num).join(" "), 1));
        }
        out
    }

    /// An attribute with its first value, and how it changes.
    fn put(&self, look: &mut Look, name: &str, series: &Series, slack: f64, show: &dyn Fn(&[f64]) -> String) {
        let first = show(series.first());
        let _ = write!(look.attributes, " {name}=\"{first}\"");
        if !series.is_still(slack) {
            let _ = write!(look.inside, "<animate attributeName=\"{name}\" {}/>", self.course(series, slack, show));
        }
    }

    /// A share that is left out while it is whole.
    fn share(&self, look: &mut Look, name: &str, series: &Series) {
        if !series.is(&[1.0]) {
            self.put(look, name, series, slack::SHARE, &|v| num(v[0].clamp(0.0, 1.0)));
        }
    }

    /// An attribute that has one of two words, by when something is true.
    fn switch(&self, look: &mut Look, name: &str, [no, yes]: [&str; 2], is_on: &[(f64, bool)]) {
        let mut list: Vec<(f64, bool)> = vec![(0.0, is_on.first().is_none_or(|f| f.1))];
        for (time, on) in is_on.iter().filter(|(t, _)| *t < self.film.end) {
            if list.last().is_some_and(|l| l.1 != *on) {
                list.push((*time, *on));
            }
        }
        let word = |on: bool| if on { yes } else { no };
        if list.len() == 1 && list[0].1 {
            return;
        }
        let _ = write!(look.attributes, " {name}=\"{}\"", word(list[0].1));
        if list.len() > 1 {
            let values = list.iter().map(|(_, on)| word(*on)).collect::<Vec<_>>().join(";");
            let times = list.iter().map(|(t, _)| self.moment(*t)).collect::<Vec<_>>().join(";");
            let _ = write!(look.inside, "<animate attributeName=\"{name}\" calcMode=\"discrete\" values=\"{values}\" keyTimes=\"{times}\" {}/>", self.timing);
        }
    }

    fn shown(&self, look: &mut Look, shown: Shown) {
        if let Some((from, to)) = shown {
            self.switch(look, "display", ["none", "inline"], &[(0.0, from <= 0.0), (from, true), (to, false)]);
        }
    }

    /// A place as an attribute. What changes in it is animated one after another, each inside the last.
    fn place(&self, look: &mut Look, name: &str, place: &Place) {
        if place.is_nowhere() {
            return;
        }
        let first = place.at(0);
        let _ = write!(look.attributes, " {name}=\"{}\"", matrix(first));
        let pair = |v: &[f64]| format!("{} {}", num(v[0]), num(v[1]));
        let fine = |v: f64| if v.abs() < 1.0 { num_fine(v) } else { num(v) };
        let sizes = |v: &[f64]| format!("{} {}", fine(v[0]), fine(v[1]));
        let one = |v: &[f64]| num(v[0]);
        let is_straight = place.turn.is(&[0.0]) && place.scale.is(&[1.0, 1.0]) && place.lean.is(&[0.0]);
        let minus = place.anchor.map(|v| vec![-v[0], -v[1]]);
        let lean = place.lean.map(|v| vec![-v[0]]);
        type Step<'s> = (&'s str, std::borrow::Cow<'s, Series>, f64, &'s dyn Fn(&[f64]) -> String, &'s [f64]);
        use std::borrow::Cow;
        let steps: Vec<Step> = if is_straight {
            let way = place.position.values.iter().zip(&place.anchor.values).map(|(p, a)| vec![p[0] - a[0], p[1] - a[1]]);
            vec![("translate", Cow::Owned(Series::new(place.position.times.iter().copied().zip(way))), slack::LENGTH, &pair, &[0.0, 0.0])]
        } else {
            vec![
                ("translate", Cow::Borrowed(&place.position), slack::LENGTH, &pair, &[0.0, 0.0]),
                ("rotate", Cow::Borrowed(&place.turn), slack::TURN, &one, &[0.0]),
                ("skewX", Cow::Owned(lean), slack::TURN, &one, &[0.0]),
                ("scale", Cow::Borrowed(&place.scale), slack::SHARE * place.scale.most(), &sizes, &[1.0, 1.0]),
                ("translate", Cow::Owned(minus), slack::LENGTH, &pair, &[0.0, 0.0]),
            ]
        };
        if steps.iter().all(|(_, series, slack, ..)| series.is_still(*slack)) {
            return;
        }
        for (i, (kind, series, slack, show, _)) in steps.iter().filter(|(_, series, slack, _, nothing)| !series.is_about(nothing, *slack)).enumerate() {
            let adds = if i > 0 { " additive=\"sum\"" } else { "" };
            let _ = write!(look.inside, "<animateTransform attributeName=\"{name}\" type=\"{kind}\"{adds} {}/>", self.course(series, *slack, *show));
        }
    }

    // ── Parts ─────────────────────────────────────────────────────────────

    fn parts(&mut self, parts: &[Part]) {
        for part in parts {
            match part {
                Part::Group(group) => self.group(group),
                Part::Shape(shape) => self.shape(shape),
                Part::Picture(picture) => self.picture(picture),
            }
        }
    }

    fn picture(&mut self, picture: &Picture) {
        let key = picture.bytes.as_ptr() as usize;
        let id = self.pictures.get(&key).cloned().unwrap_or_else(|| {
            let id = self.id();
            let [w, h] = picture.size;
            let _ = writeln!(
                self.defs,
                "<image id=\"{id}\" width=\"{w}\" height=\"{h}\" preserveAspectRatio=\"none\" href=\"data:{};base64,{}\"/>",
                mime(&picture.bytes),
                STANDARD.encode(&picture.bytes)
            );
            id
        });
        let mut look = Look::default();
        look.say(&format!(" href=\"#{id}\""));
        self.pictures.insert(key, id);
        self.place(&mut look, "transform", &picture.place);
        self.share(&mut look, "opacity", &picture.opacity);
        self.shown(&mut look, picture.shown);
        self.body += &look.element("use");
    }

    fn group(&mut self, group: &Group) {
        let mut look = Look::default();
        if let Some(name) = group.name.as_ref().filter(|_| self.names) {
            look.say(&format!(" id=\"{}\"", escape(name)));
        }
        self.shown(&mut look, group.shown);
        self.place(&mut look, "transform", &group.place);
        self.share(&mut look, "opacity", &group.opacity);
        look.say(&style(&[&blending(group.blend)]));
        if let Some((parts, by_light)) = &group.mask {
            let id = self.id();
            let inner = self.aside(|w| w.parts(parts));
            let kind = if *by_light { "luminance" } else { "alpha" };
            let _ = write!(self.defs, "<mask id=\"{id}\" style=\"mask-type:{kind}\" maskUnits=\"userSpaceOnUse\" x=\"-1e5\" y=\"-1e5\" width=\"2e5\" height=\"2e5\">\n{inner}</mask>\n");
            look.say(&format!(" mask=\"url(#{id})\""));
        }
        if !group.blur.is(&[0.0]) || !group.shadows.is_empty() {
            let id = self.filter(group);
            look.say(&format!(" filter=\"url(#{id})\""));
        }
        let mut open = 0;
        if !look.attributes.is_empty() {
            let _ = writeln!(self.body, "<g{}>{}", look.attributes, look.inside);
            open += 1;
        }
        if let Some((outline, even_odd)) = &group.clip {
            let id = self.id();
            let path = self.outline(outline, if *even_odd { " clip-rule=\"evenodd\"" } else { "" });
            let _ = writeln!(self.defs, "<clipPath id=\"{id}\">{path}</clipPath>");
            let _ = writeln!(self.body, "<g clip-path=\"url(#{id})\">");
            open += 1;
        }
        self.parts(&group.items);
        self.body += &"</g>\n".repeat(open);
    }

    fn filter(&mut self, group: &Group) -> String {
        let id = self.id();
        let most = |s: &Series| s.values.iter().map(|v| v[0].hypot(v.get(1).copied().unwrap_or(0.0))).fold(0.0, f64::max);
        let far = group.shadows.iter().map(|s| most(&s.deviation) * 3.0 + most(&s.offset));
        let room = far.fold(most(&group.blur) * 3.0, f64::max) + 1.0;
        let area = reach(&group.items).unwrap_or(Rect::ZERO).inflate(room, room).expand();
        let mut out = format!(
            "<filter id=\"{id}\" filterUnits=\"userSpaceOnUse\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" color-interpolation-filters=\"sRGB\">\n",
            area.x0,
            area.y0,
            area.width(),
            area.height()
        );
        let blur = |input: &str, by: &Series| {
            let mut look = Look::default();
            self.put(look.say(input), "stdDeviation", by, slack::LENGTH, &|v| num(v[0].max(0.0)));
            look.element("feGaussianBlur")
        };
        if !group.shadows.is_empty() {
            // Transparent content casts a whole shadow.
            out += "<feColorMatrix in=\"SourceAlpha\" values=\"0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 127 0\" result=\"form\"/>\n";
        }
        for (i, shadow) in group.shadows.iter().enumerate() {
            out += &blur(" in=\"form\"", &shadow.deviation);
            let (mut offset, mut flood) = (Look::default(), Look::default());
            for (axis, name) in ["dx", "dy"].into_iter().enumerate() {
                self.put(&mut offset, name, &shadow.offset.map(|v| vec![v[axis]]), slack::LENGTH, &|v| num(v[0]));
            }
            out += &offset.say(&format!(" result=\"o{i}\"")).element("feOffset");
            self.put(&mut flood, "flood-color", &shadow.color.map(|c| c[..3].to_vec()), slack::SHARE, &color);
            self.share(&mut flood, "flood-opacity", &shadow.color.map(|c| vec![c[3]]));
            out += &flood.element("feFlood");
            let _ = match shadow.behind {
                true => writeln!(out, "<feComposite in2=\"o{i}\" operator=\"in\" result=\"s{i}\"/>"),
                false => writeln!(out, "<feComposite in2=\"o{i}\" operator=\"in\"/><feComposite in2=\"form\" operator=\"out\" result=\"s{i}\"/>"),
            };
        }
        if !group.shadows.is_empty() {
            let nodes: String = (0..group.shadows.len()).map(|i| format!("<feMergeNode in=\"s{i}\"/>")).collect();
            let _ = writeln!(out, "<feMerge>{nodes}<feMergeNode in=\"SourceGraphic\"/></feMerge>");
        }
        if !group.blur.is(&[0.0]) {
            out += &blur("", &group.blur);
        }
        self.defs += &out;
        self.defs += "</filter>\n";
        id
    }

    fn outline(&self, outline: &Outline, more: &str) -> String {
        if outline.points.is_still(slack::LENGTH) {
            return format!("<{}{more}/>", static_shape(&plain(outline)));
        }
        let mut look = Look::default();
        self.along(&mut look, outline);
        look.say(more).element("path").trim_end().into()
    }

    // ── Shapes ────────────────────────────────────────────────────────────

    fn along(&self, look: &mut Look, outline: &Outline) {
        if outline.points.is_still(slack::LENGTH) {
            look.say(&format!(" d=\"{}\"", path_data(&plain(outline))));
        } else {
            self.put(look, "d", &outline.points, slack::LENGTH, &|v| curves(outline, v));
        }
    }

    /// `fill` or `stroke` and what belongs to it.
    fn ink(&mut self, look: &mut Look, ink: &Ink, name: &str) {
        let (radial, stops, place) = match ink {
            Ink::Solid(solid) => {
                self.put(look, name, &solid.map(|c| c[..3].to_vec()), slack::SHARE, &color);
                return self.share(look, &format!("{name}-opacity"), &solid.map(|c| vec![c[3]]));
            }
            Ink::Gradient { radial, stops, place } => (*radial, stops, place),
        };
        let id = self.id();
        let (tag, line) = if radial { ("radialGradient", "cx=\"0.5\" cy=\"0.5\" r=\"0.5\"") } else { ("linearGradient", "x1=\"0\" y1=\"0.5\" x2=\"1\" y2=\"0.5\"") };
        let places: Vec<_> = place.values.iter().map(|v| (Affine::new([v[0], v[1], v[2], v[3], v[4], v[5]]), Point::ZERO)).collect();
        let mut own = Look::default();
        own.say(&format!(" id=\"{id}\" gradientUnits=\"userSpaceOnUse\" {line}"));
        self.place(&mut own, "gradientTransform", &Place::new(&place.times, &places));
        let mut out = format!("<{tag}{}>{}", own.attributes, own.inside);
        for i in 0..stops.first().len() / 5 {
            let part = |from: usize, to: usize| stops.map(|v| v[i * 5 + from..i * 5 + to].to_vec());
            let mut stop = Look::default();
            self.put(&mut stop, "offset", &part(0, 1), slack::SHARE, &|v| num(v[0]));
            self.put(&mut stop, "stop-color", &part(1, 4), slack::SHARE, &color);
            self.share(&mut stop, "stop-opacity", &part(4, 5));
            out += stop.element("stop").trim_end();
        }
        let _ = writeln!(self.defs, "{out}</{tag}>");
        look.say(&format!(" {name}=\"url(#{id})\""));
    }

    fn shape(&mut self, shape: &Shape) {
        let mut look = Look::default();
        self.ink(&mut look, &shape.ink, if shape.pen.is_some() { "stroke" } else { "fill" });
        self.shown(&mut look, shape.shown);
        look.say(&style(&[&blending(shape.blend)]));
        let Some(pen) = &shape.pen else {
            if shape.even_odd {
                look.say(" fill-rule=\"evenodd\"");
            }
            if !shape.outline.points.is_still(slack::LENGTH) {
                self.along(&mut look, &shape.outline);
                self.body += &look.element("path");
                return;
            }
            self.body += &look.element(&static_shape(&plain(&shape.outline)));
            return;
        };
        self.pen(&mut look, pen);
        if pen.trim.is(&[0.0, 1.0]) {
            self.along(&mut look, &shape.outline);
            self.body += &look.element("path");
            return;
        }
        // Each line is drawn in part by itself.
        for contour in &shape.outline.contours {
            let one = Outline { contours: vec![super::film::outline::Contour { from: 0, ..*contour }], points: shape.outline.part(contour) };
            self.trimmed(&look, pen, &one, contour.closed);
        }
    }

    fn pen(&self, look: &mut Look, pen: &Pen) {
        self.put(look, "stroke-width", &pen.width, slack::LENGTH, &|v| num(v[0]));
        match pen.line.start_cap {
            Cap::Butt => {}
            Cap::Round => drop(look.say(" stroke-linecap=\"round\"")),
            Cap::Square => drop(look.say(" stroke-linecap=\"square\"")),
        }
        match pen.line.join {
            Join::Miter => drop(look.say(&format!(" stroke-miterlimit=\"{}\"", num(pen.line.miter_limit)))),
            Join::Round => drop(look.say(" stroke-linejoin=\"round\"")),
            Join::Bevel => drop(look.say(" stroke-linejoin=\"bevel\"")),
        }
    }

    /// A line as one dash that grows, which is hidden while it has no length. Once a closed line is
    /// whole it takes one without a dash, as that has no ends.
    fn trimmed(&mut self, look: &Look, pen: &Pen, line: &Outline, closed: bool) {
        let is_whole = |v: &[f64]| closed && v[1] >= 1.0 - NOTHING;
        let when = |f: &dyn Fn(&[f64]) -> bool| pen.trim.times.iter().zip(&pen.trim.values).map(|(t, v)| (*t, f(v))).collect::<Vec<_>>();
        let draw = |is_on: &[(f64, bool)], dash: bool| {
            if !is_on.iter().any(|o| o.1) {
                return String::new();
            }
            let mut own = Look { attributes: look.attributes.clone(), inside: look.inside.clone() };
            self.along(&mut own, line);
            self.switch(&mut own, "visibility", ["hidden", "visible"], is_on);
            if dash {
                own.say(" pathLength=\"1\"");
                self.put(&mut own, "stroke-dasharray", &pen.trim.map(|v| vec![v[1].clamp(0.0, 1.0)]), slack::SHARE, &|v| format!("{} {}", num(v[0]), num(1.0 - v[0])));
                self.put(&mut own, "stroke-dashoffset", &pen.trim.map(|v| vec![-v[0]]), slack::SHARE, &|v| num(v[0]));
            }
            own.element("path")
        };
        self.body += &(draw(&when(&|v| v[1] > NOTHING && !is_whole(v)), true) + &draw(&when(&is_whole), false));
    }
}

#[cfg(test)]
#[path = "tests_moving_svg.rs"]
mod tests;
