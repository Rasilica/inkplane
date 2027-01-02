//! From what was drawn at each moment to parts that move: the same shape at every moment
//! becomes one shape that changes.

use super::{
    Strip,
    outline::Outline,
    series::Series,
};
use crate::{
    color::within,
    export::list::{self, Item},
    id::Id,
    node::{Blend, Profile, Rgba, Text},
    text::outline_run,
};
use kurbo::{Affine, BezPath, Point, Rect, Shape as _};
use rustc_hash::{FxHashMap, FxHasher};
use std::{
    hash::{Hash as _, Hasher as _},
    sync::Arc,
};

/// Seconds a part is there, or always.
pub type Shown = Option<(f64, f64)>;

#[derive(Debug, Clone)]
pub enum Part {
    Group(Box<Group>),
    Shape(Box<Shape>),
    Picture(Box<Picture>),
}

#[derive(Debug, Clone)]
pub struct Group {
    pub name: Option<Text>,
    pub shown: Shown,
    pub place: Place,
    pub opacity: Series,
    pub blend: Blend,
    /// An outline to stay within, in the group's own coordinates, and whether it is even-odd.
    pub clip: Option<(Outline, bool)>,
    /// What hides parts of the group by its alpha, or by its brightness.
    pub mask: Option<(Vec<Part>, bool)>,
    pub blur: Series,
    pub shadows: Vec<Shadow>,
    /// From back to front.
    pub items: Vec<Part>,
}

#[derive(Debug, Clone)]
pub struct Shadow {
    /// It shows through what casts it.
    pub behind: bool,
    pub offset: Series,
    pub deviation: Series,
    pub color: Series,
}

#[derive(Debug, Clone)]
pub struct Shape {
    pub shown: Shown,
    pub outline: Outline,
    pub even_odd: bool,
    pub ink: Ink,
    pub blend: Blend,
    pub pen: Option<Pen>,
}

#[derive(Debug, Clone)]
pub struct Pen {
    pub width: Series,
    pub line: kurbo::Stroke,
    /// Where on each line it begins, and how much of it is drawn, as shares of its length.
    pub trim: Series,
}

#[derive(Debug, Clone)]
pub enum Ink {
    /// Red, green, blue and alpha, in sRGB.
    Solid(Series),
    /// Of each stop its place and color. `place` is the matrix from the unit square.
    Gradient { radial: bool, stops: Series, place: Series },
}

#[derive(Debug, Clone)]
pub struct Picture {
    pub shown: Shown,
    pub bytes: Arc<[u8]>,
    pub size: [u32; 2],
    pub place: Place,
    pub opacity: Series,
}

/// Where something is: what is at `anchor` goes to `position`, after it was scaled, leaned and
/// turned about it.
#[derive(Debug, Clone)]
pub struct Place {
    pub anchor: Series,
    pub position: Series,
    /// Clockwise degrees.
    pub turn: Series,
    /// Times its size, where 1 is its own.
    pub scale: Series,
    /// Degrees by which its height leans to the left.
    pub lean: Series,
}

impl Place {
    pub fn new(times: &[f64], places: &[(Affine, Point)]) -> Self {
        let mut found: Vec<[f64; 4]> = Vec::with_capacity(places.len());
        for (place, _) in places {
            let next = taken_apart(*place, found.last());
            found.push(next);
        }
        let of = |f: &dyn Fn(usize) -> Vec<f64>| Series::new(times.iter().enumerate().map(|(i, t)| (*t, f(i))));
        Self {
            anchor: of(&|i| vec![places[i].1.x, places[i].1.y]),
            position: of(&|i| { let p = places[i].0 * places[i].1; vec![p.x, p.y] }),
            turn: of(&|i| vec![found[i][0]]),
            scale: of(&|i| vec![found[i][1], found[i][2]]),
            lean: of(&|i| vec![found[i][3]]),
        }
    }

    pub fn still(place: Affine) -> Self {
        Self::new(&[0.0], &[(place, Point::ZERO)])
    }

    /// The matrix at one of its moments.
    pub fn at(&self, i: usize) -> Affine {
        let pair = |s: &Series| Point::new(s.values[i][0], s.values[i][1]).to_vec2();
        Affine::translate(pair(&self.position))
            * Affine::rotate(self.turn.values[i][0].to_radians())
            * Affine::skew(-self.lean.values[i][0].to_radians().tan(), 0.0)
            * Affine::scale_non_uniform(self.scale.values[i][0], self.scale.values[i][1])
            * Affine::translate(-pair(&self.anchor))
    }

    pub fn is_nowhere(&self) -> bool {
        (0..self.position.times.len()).all(|i| self.at(i).as_coeffs().iter().zip(Affine::IDENTITY.as_coeffs()).all(|(a, b)| (a - b).abs() < 1e-6))
    }
}

/// Turn, both scales and lean of a matrix, as near as can be to those of the moment before.
fn taken_apart(place: Affine, before: Option<&[f64; 4]>) -> [f64; 4] {
    let [a, b, c, d, ..] = place.as_coeffs();
    let (wide, area) = (a.hypot(b), a * d - b * c);
    let first = if wide > 1e-9 {
        // The lean is measured before the turn, along the width.
        let lean = (a * c + b * d) / wide;
        let high = area / wide;
        let lean = if high.abs() > 1e-9 { -(lean / high).atan().to_degrees() } else { 0.0 };
        [b.atan2(a).to_degrees(), wide, high, lean]
    } else {
        [(-c).atan2(d).to_degrees(), 0.0, c.hypot(d), 0.0]
    };
    let Some(before) = before else {
        // What is only mirrored was not turned.
        let is_mirrored = area < 0.0 && (first[0].abs() - 180.0).abs() < 1e-6;
        return if is_mirrored { [0.0, -first[1], -first[2], first[3]] } else { first };
    };
    let other = [first[0] + 180.0, -first[1], -first[2], first[3]];
    let near = |mut one: [f64; 4]| {
        one[0] = before[0] + (one[0] - before[0] + 180.0).rem_euclid(360.0) - 180.0;
        one
    };
    let far = |one: &[f64; 4]| (one[0] - before[0]).abs();
    let (first, other) = (near(first), near(other));
    if far(&other) < far(&first) { other } else { first }
}

pub struct Builder<'a> {
    pub strips: &'a FxHashMap<Id, Strip>,
    /// What the numbers of colors mean.
    pub profile: Profile,
    pub end: f64,
}

impl Builder<'_> {
    /// Items that were drawn one after another at each of some moments.
    pub fn list(&self, times: &[f64], shots: &[&[Item]], end: f64) -> Vec<Part> {
        let layers: Vec<Vec<(usize, u64)>> = shots.iter().map(|items| items.iter().enumerate().filter(|(_, i)| holds_layer(i)).map(|(at, i)| (at, layers_in(i))).collect()).collect();
        let alike = |list: &[(usize, u64)]| list.len() == layers[0].len() && list.iter().zip(&layers[0]).all(|(a, b)| a.1 == b.1);
        if !layers.iter().all(|l| alike(l)) {
            return self.runs(times, shots, end);
        }
        // The same layers are there at all times, and what is drawn between them comes and goes.
        let mut out = Vec::new();
        for at in 0..=layers[0].len() {
            let from = |i: usize| if at == 0 { 0 } else { layers[i][at - 1].0 + 1 };
            let to = |i: usize| layers[i].get(at).map_or(shots[i].len(), |l| l.0);
            let between: Vec<&[Item]> = shots.iter().enumerate().map(|(i, items)| &items[from(i)..to(i)]).collect();
            out.extend(self.runs(times, &between, end));
            if at < layers[0].len() {
                let one: Vec<&Item> = shots.iter().enumerate().map(|(i, items)| &items[layers[i][at].0]).collect();
                out.extend(self.item(times, &one, None, end));
            }
        }
        out
    }

    /// As long as the same things are drawn they are the same parts.
    fn runs(&self, times: &[f64], shots: &[&[Item]], end: f64) -> Vec<Part> {
        let signs: Vec<u64> = shots.iter().map(|items| sign(items)).collect();
        let mut out = Vec::new();
        let mut from = 0;
        while from < shots.len() {
            let to = (from + 1..shots.len()).find(|i| signs[*i] != signs[from]).unwrap_or(shots.len());
            let until = times.get(to).copied().unwrap_or(end);
            let shown = (to - from < shots.len()).then_some((if from == 0 { 0.0 } else { times[from] }, until));
            for at in 0..shots[from].len() {
                let one: Vec<&Item> = shots[from..to].iter().map(|items| &items[at]).collect();
                out.extend(self.item(&times[from..to], &one, shown, until));
            }
            from = to;
        }
        out
    }

    fn item(&self, times: &[f64], shots: &[&Item], shown: Shown, end: f64) -> Option<Part> {
        let of = |f: &dyn Fn(&Item) -> Vec<f64>| Series::new(times.iter().zip(shots).map(|(t, item)| (*t, f(item))));
        match shots[0] {
            Item::Group(first) => {
                if let Some(id) = first.layer {
                    return self.layer(id, shown);
                }
                let groups: Vec<&list::Group> = shots.iter().filter_map(|i| if let Item::Group(g) = i { Some(&**g) } else { None }).collect();
                let places: Vec<_> = groups.iter().map(|g| (g.place, Point::ZERO)).collect();
                let part = self.group(times, &groups, Place::new(times, &places), shown, end);
                (!part.items.is_empty()).then(|| Part::Group(Box::new(part)))
            }
            Item::Fill(first) => {
                let fills: Vec<&list::Fill> = shots.iter().filter_map(|i| if let Item::Fill(f) = i { Some(f) } else { None }).collect();
                let paths: Vec<&BezPath> = fills.iter().map(|f| &f.path).collect();
                if let list::Ink::Tiles(tile) = &first.ink {
                    return self.tiles(times, first, &paths, tile, shown);
                }
                let pen = first.pen.as_ref().map(|pen| {
                    let pens = || fills.iter().filter_map(|f| f.pen.as_ref());
                    let trim = |t: [f32; 2]| { let [from, to] = t.map(f64::from); vec![from, if to < from { to + 1.0 - from } else { to - from }] };
                    let mut trim = Series::new(times.iter().copied().zip(pens().map(|p| trim(p.trim))));
                    // When its end comes past its beginning, nothing becomes everything.
                    trim.cuts = (1..trim.values.len()).filter(|i| (trim.values[*i][1] - trim.values[i - 1][1]).abs() > 0.5).collect();
                    Pen { width: Series::new(times.iter().copied().zip(pens().map(|p| vec![p.line.width]))), trim, line: pen.line.clone() }
                });
                let ink = self.ink(times, &fills.iter().map(|f| &f.ink).collect::<Vec<_>>())?;
                let outline = Outline::new(times, &paths);
                (!outline.contours.is_empty()).then(|| Part::Shape(Box::new(Shape { shown, outline, even_odd: first.even_odd, ink, blend: first.blend, pen })))
            }
            Item::Letters(first) => {
                let letters: Vec<&list::Letters> = shots.iter().filter_map(|i| if let Item::Letters(l) = i { Some(l) } else { None }).collect();
                let paths: Vec<BezPath> = letters.iter().map(|l| l.runs().iter().flat_map(|r| outline_run(&l.text, r)).collect()).collect();
                let outline = Outline::new(times, &paths.iter().collect::<Vec<_>>());
                let ink = self.ink(times, &letters.iter().map(|l| &l.ink).collect::<Vec<_>>())?;
                let shape = Shape { shown, outline, even_odd: false, ink, blend: first.blend, pen: None };
                if shape.outline.contours.is_empty() {
                    return None;
                }
                let run = &first.runs()[0];
                if !run.embolden {
                    return Some(Part::Shape(Box::new(shape)));
                }
                // A font without a bold face is drawn with a line around its letters.
                let width = f64::from(run.size) / 24.0;
                let pen = Pen { width: Series::still(vec![width]), line: kurbo::Stroke::new(width), trim: Series::still(vec![0.0, 1.0]) };
                let line = Shape { pen: Some(pen), blend: Blend::Normal, ..shape.clone() };
                let shape = Shape { blend: Blend::Normal, ..shape };
                Some(Part::Group(Box::new(Group { shown, blend: first.blend, ..Group::of(vec![Part::Shape(Box::new(shape)), Part::Shape(Box::new(line))]) })))
            }
            Item::Picture(first) => {
                let middle = Point::new(f64::from(first.size[0]) / 2.0, f64::from(first.size[1]) / 2.0);
                let places: Vec<_> = shots.iter().filter_map(|i| if let Item::Picture(p) = i { Some((p.place, middle)) } else { None }).collect();
                let opacity = of(&|i| vec![if let Item::Picture(p) = i { p.opacity.into() } else { 1.0 }]);
                Some(Part::Picture(Box::new(Picture { shown, bytes: first.bytes.clone(), size: first.size, place: Place::new(times, &places), opacity })))
            }
        }
    }

    fn layer(&self, id: Id, shown: Shown) -> Option<Part> {
        let strip = self.strips.get(&id)?;
        let (times, groups): (Vec<f64>, Vec<&list::Group>) = strip.looks.iter().map(|(t, g)| (*t, g)).unzip();
        let ways: Vec<f64> = strip.ways.iter().map(|w| w.0).collect();
        let places: Vec<_> = strip.ways.iter().map(|w| (w.1, w.2)).collect();
        let part = self.group(&times, &groups, Place::new(&ways, &places), shown, self.end);
        let opacity = Series::new(strip.ways.iter().map(|w| (w.0, vec![w.3.into()])));
        (!part.items.is_empty() && !opacity.is(&[0.0])).then(|| Part::Group(Box::new(Group { opacity, ..part })))
    }

    fn group(&self, times: &[f64], groups: &[&list::Group], place: Place, shown: Shown, end: f64) -> Group {
        let first = groups[0];
        let of = |f: &dyn Fn(&list::Group) -> Vec<f64>| Series::new(times.iter().zip(groups).map(|(t, g)| (*t, f(g))));
        let mut items = self.list(times, &groups.iter().map(|g| g.items.as_slice()).collect::<Vec<_>>(), end);
        let mut clips: Vec<_> = (0..first.clips.len())
            .map(|i| (Outline::new(times, &groups.iter().map(|g| &g.clips[i].0).collect::<Vec<_>>()), first.clips[i].1))
            .collect();
        // Every outline but one takes a group of its own.
        while clips.len() > 1 {
            items = vec![Part::Group(Box::new(Group { clip: clips.pop(), ..Group::of(items) }))];
        }
        let mask = first.mask.as_ref().map(|(_, by_light)| {
            let shots: Vec<&[Item]> = groups.iter().map(|g| g.mask.as_ref().map_or(&[][..], |m| m.0.as_slice())).collect();
            (self.list(times, &shots, end), *by_light)
        });
        let shadow = |i: usize| Shadow {
            behind: first.shadows[i].behind,
            offset: of(&|g| g.shadows[i].offset.map(f64::from).to_vec()),
            deviation: of(&|g| vec![g.shadows[i].deviation]),
            color: of(&|g| self.color(g.shadows[i].color)),
        };
        Group {
            name: first.name.clone(),
            shown,
            place,
            opacity: of(&|g| vec![g.opacity.into()]),
            blend: first.blend,
            clip: clips.pop(),
            mask,
            blur: of(&|g| vec![g.blur]),
            shadows: (0..first.shadows.len()).map(shadow).collect(),
            items,
        }
    }

    fn color(&self, color: Rgba) -> Vec<f64> {
        within(color, self.profile, Profile::Srgb).0.map(f64::from).to_vec()
    }

    fn ink(&self, times: &[f64], inks: &[&list::Ink]) -> Option<Ink> {
        let of = |f: &dyn Fn(&list::Ink) -> Vec<f64>| Series::new(times.iter().zip(inks).map(|(t, ink)| (*t, f(ink))));
        match inks[0] {
            list::Ink::Solid(_) => Some(Ink::Solid(of(&|ink| if let list::Ink::Solid(c) = ink { self.color(*c) } else { vec![0.0; 4] }))),
            list::Ink::Gradient { radial, .. } => {
                let stops = of(&|ink| if let list::Ink::Gradient { stops, .. } = ink { stops.iter().flat_map(|(at, c)| std::iter::once(f64::from(*at)).chain(self.color(*c))).collect() } else { Vec::new() });
                let place = of(&|ink| if let list::Ink::Gradient { place, .. } = ink { place.as_coeffs().to_vec() } else { vec![0.0; 6] });
                Some(Ink::Gradient { radial: *radial, stops, place })
            }
            list::Ink::Tiles(_) => None,
        }
    }

    /// A pattern as its picture again and again behind the outline.
    fn tiles(&self, times: &[f64], first: &list::Fill, paths: &[&BezPath], tile: &list::Picture, shown: Shown) -> Option<Part> {
        let room = paths.iter().map(|p| p.bounding_box()).reduce(|a, b| a.union(b))?;
        let (tile, area) = wider(tile, room)?;
        let [w, h] = tile.size.map(f64::from);
        let [across, down] = [(area.x0 / w, area.x1 / w), (area.y0 / h, area.y1 / h)].map(|(a, b)| a.floor() as i64..b.ceil() as i64);
        let one = |x: i64, y: i64| {
            let place = tile.place * Affine::translate((x as f64 * w, y as f64 * h));
            Part::Picture(Box::new(Picture { shown: None, bytes: tile.bytes.clone(), size: tile.size, place: Place::still(place), opacity: Series::still(vec![tile.opacity.into()]) }))
        };
        let items = down.flat_map(|y| across.clone().map(move |x| (x, y))).map(|(x, y)| one(x, y)).collect();
        let clip = Outline::new(times, paths);
        Some(Part::Group(Box::new(Group { shown, blend: first.blend, clip: Some((clip, first.even_odd)), ..Group::of(items) })))
    }
}

/// Tiles of a pattern at most, and pixels on a side of one that is several.
const TILES: f64 = 400.0;
const WIDEST: u32 = 2048;

/// A tile, or as many of them in one picture as it takes to need few, and the area in its pixels.
fn wider(tile: &list::Picture, room: Rect) -> Option<(list::Picture, Rect)> {
    let area = tile.place.inverse().transform_rect_bbox(room);
    if tile.place.determinant().abs() < 1e-12 || !area.is_finite() {
        return None;
    }
    let [w, h] = tile.size;
    let count = (area.width() / f64::from(w)).ceil().max(1.0) * (area.height() / f64::from(h)).ceil().max(1.0);
    let times = ((count / TILES).sqrt().ceil() as u32).min(WIDEST / w.max(h).max(1));
    if times < 2 {
        return Some((tile.clone(), area));
    }
    let one = image::load_from_memory(&tile.bytes).ok()?.to_rgba8();
    let many = image::RgbaImage::from_fn(one.width() * times, one.height() * times, |x, y| *one.get_pixel(x % one.width(), y % one.height()));
    let mut bytes = std::io::Cursor::new(Vec::new());
    many.write_to(&mut bytes, image::ImageFormat::Png).ok()?;
    Some((list::Picture { bytes: bytes.into_inner().into(), size: [w * times, h * times], ..tile.clone() }, area))
}

impl Shape {
    /// A box in one color.
    pub fn plain(area: &Rect, color: Vec<f64>) -> Self {
        let outline = Outline::new(&[0.0], &[&area.to_path(0.0)]);
        Self { shown: None, outline, even_odd: false, ink: Ink::Solid(Series::still(color)), blend: Blend::Normal, pen: None }
    }
}

impl Group {
    /// Items without a look of their own.
    pub fn of(items: Vec<Part>) -> Self {
        let one = |v: f64| Series::still(vec![v]);
        Self { name: None, shown: None, place: Place::still(Affine::IDENTITY), opacity: one(1.0), blend: Blend::PassThrough, clip: None, mask: None, blur: one(0.0), shadows: Vec::new(), items }
    }
}

/// A box around everything parts draw at any time.
pub fn reach(parts: &[Part]) -> Option<Rect> {
    let placed = |place: &Place, room: Rect| (0..place.position.times.len()).map(|i| place.at(i).transform_rect_bbox(room)).reduce(|a, b| a.union(b));
    let most = |s: &Series| s.values.iter().map(|v| v[0]).fold(0.0, f64::max);
    let one = |part: &Part| match part {
        Part::Shape(shape) => {
            let grown = shape.pen.as_ref().map_or(0.0, |p| most(&p.width) / 2.0 * p.line.miter_limit.max(1.5));
            bounds(&shape.outline).map(|b| b.inflate(grown, grown))
        }
        Part::Picture(p) => placed(&p.place, Rect::new(0.0, 0.0, p.size[0].into(), p.size[1].into())),
        Part::Group(group) => {
            let inner = reach(&group.items)?;
            let far = group.shadows.iter().map(|s| most(&s.deviation) * 3.0 + most(&s.offset.map(|v| vec![v[0].hypot(v[1])])));
            let room = far.fold(most(&group.blur) * 3.0, f64::max);
            let inner = inner.inflate(room, room);
            let clipped = group.clip.as_ref().and_then(|(outline, _)| bounds(outline)).map_or(inner, |c| inner.intersect(c));
            placed(&group.place, clipped)
        }
    };
    parts.iter().filter_map(one).reduce(|a, b| a.union(b))
}

/// Around the points and handles of a path, which nothing of it leaves.
fn bounds(outline: &Outline) -> Option<Rect> {
    let points = outline.points.values.iter().flat_map(|v| v.as_chunks::<2>().0.iter()).map(|p| Rect::new(p[0], p[1], p[0], p[1]));
    points.reduce(|a, b| a.union(b))
}

fn holds_layer(item: &Item) -> bool {
    matches!(item, Item::Group(g) if g.layer.is_some() || g.items.iter().any(holds_layer) || g.mask.as_ref().is_some_and(|m| m.0.iter().any(holds_layer)))
}

/// Which layers are inside, in their order.
fn layers_in(item: &Item) -> u64 {
    fn go(item: &Item, to: &mut FxHasher) {
        let Item::Group(group) = item else { return };
        group.layer.hash(to);
        group.mask.iter().flat_map(|m| &m.0).chain(&group.items).for_each(|i| go(i, to));
    }
    let mut out = FxHasher::default();
    go(item, &mut out);
    out.finish()
}

/// The same for things that differ only in numbers.
fn sign(items: &[Item]) -> u64 {
    fn ink(ink: &list::Ink, to: &mut FxHasher) {
        match ink {
            list::Ink::Solid(_) => 0.hash(to),
            list::Ink::Gradient { radial, stops, .. } => (1, radial, stops.len()).hash(to),
            list::Ink::Tiles(p) => (2, &p.bytes, p.place.as_coeffs().map(f64::to_bits)).hash(to),
        }
    }
    fn go(items: &[Item], to: &mut FxHasher) {
        items.len().hash(to);
        for item in items {
            match item {
                Item::Fill(f) => {
                    let pen = f.pen.as_ref().map(|p| (p.line.join as u8, p.line.start_cap as u8, p.line.miter_limit.to_bits()));
                    (0, f.even_odd, f.blend as u8, pen).hash(to);
                    ink(&f.ink, to);
                }
                Item::Letters(l) => {
                    (1, l.blend as u8, l.runs().first().map(|r| r.embolden)).hash(to);
                    ink(&l.ink, to);
                }
                Item::Picture(p) => (2, &p.bytes, p.size).hash(to),
                Item::Group(g) => {
                    (3, g.layer, g.blend as u8, g.blur > 0.0, g.shadows.len(), g.mask.as_ref().map(|m| m.1)).hash(to);
                    g.clips.iter().map(|c| c.1).collect::<Vec<_>>().hash(to);
                    go(g.mask.as_ref().map_or(&[], |m| &m.0), to);
                    go(&g.items, to);
                }
            }
        }
    }
    let mut out = FxHasher::default();
    go(items, &mut out);
    out.finish()
}
