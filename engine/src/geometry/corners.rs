//! Corner rounding of boxes, polygons and vector paths.

use kurbo::{Affine, BezPath, CubicBez, ParamCurve, ParamCurveArclen, ParamCurveDeriv, PathEl, PathSeg, Point, Shape, Size, Vec2};
use std::f64::consts::PI;

const ACCURACY: f64 = 1e-3;

/// Shrink radii whose sum is longer than an edge. Two corners share an edge by their radii, and
/// each of them fits into its part of both of its edges.
pub fn fit_radii(size: Size, radii: [f64; 4]) -> [f64; 4] {
    let [tl, tr, br, bl] = radii.map(|r| if r.is_finite() { r.max(0.0) } else { 0.0 });
    let fit = |r: f64, beside: f64, above: f64| {
        let part = |edge: f64, other: f64| if r > 0.0 { edge.max(0.0) * r / (r + other) } else { 0.0 };
        r.min(part(size.width, beside)).min(part(size.height, above))
    };
    [fit(tl, tr, bl), fit(tr, tl, br), fit(br, bl, tr), fit(bl, br, tl)]
}

/// A box with rounded corners. `smoothing` from 0 to 1 blends the arcs into the edges.
pub fn rounded_box(size: Size, radii: [f64; 4], smoothing: f64) -> BezPath {
    let fitted = fit_radii(size, radii);
    let [tl, tr, br, bl] = fitted;
    if fitted == [0.0; 4] {
        return size.to_rect().to_path(ACCURACY);
    }
    let (w, h) = (size.width, size.height);
    // Each corner may use the part of an edge that its radius claims from the neighbour.
    let budget = |r: f64, a: (f64, f64), b: (f64, f64)| {
        let part = |(edge, other): (f64, f64)| if r + other > 0.0 { edge * r / (r + other) } else { 0.0 };
        part(a).min(part(b))
    };
    let corners = [
        (Point::new(w, 0.0), Vec2::new(1.0, 0.0), tr, budget(tr, (w, tl), (h, br))),
        (Point::new(w, h), Vec2::new(0.0, 1.0), br, budget(br, (h, tr), (w, bl))),
        (Point::new(0.0, h), Vec2::new(-1.0, 0.0), bl, budget(bl, (w, br), (h, tl))),
        (Point::ZERO, Vec2::new(0.0, -1.0), tl, budget(tl, (h, bl), (w, tr))),
    ];
    let mut path = BezPath::new();
    for (corner, along, radius, budget) in corners {
        smooth_corner(&mut path, corner, along, radius, smoothing.clamp(0.0, 1.0), budget);
    }
    path.close_path();
    path
}

/// The published construction of Figma's smooth corner: a cubic, a shorter arc and a mirrored
/// cubic. `along` is the direction of travel into the corner; the path turns clockwise.
fn smooth_corner(path: &mut BezPath, corner: Point, along: Vec2, radius: f64, smoothing: f64, budget: f64) {
    let turn = Vec2::new(-along.y, along.x);
    let mut go = |point: Point| if path.elements().is_empty() { path.move_to(point) } else { path.line_to(point) };
    if radius <= 0.0 {
        return go(corner);
    }
    let reach = ((1.0 + smoothing) * radius).min(budget);
    let smoothing = (reach / radius - 1.0).max(0.0);
    let arc = PI / 2.0 * (1.0 - smoothing);
    let chord = (arc / 2.0).sin() * radius * 2f64.sqrt();
    let alpha = (PI / 2.0 - arc) / 2.0;
    let handle = radius * (alpha / 2.0).tan();
    let beta = PI / 4.0 * smoothing;
    let c = handle * beta.cos();
    let d = c * beta.tan();
    let b = (reach - chord - c - d) / 3.0;
    let a = 2.0 * b;
    // Distances back from the corner along the incoming edge, and on along the outgoing one.
    let at = |back: f64, on: f64| corner - along * back + turn * on;
    go(at(reach, 0.0));
    let first = at(reach - a - b - c, d);
    if smoothing > 0.0 {
        path.curve_to(at(reach - a, 0.0), at(reach - a - b, 0.0), first);
    }
    let second = at(d, reach - a - b - c);
    // One cubic is within a few millionths of the radius for a quarter turn or less.
    let k = 4.0 / 3.0 * (arc / 4.0).tan() * radius;
    let (sin, cos) = beta.sin_cos();
    // Nothing is left of the arc at full smoothing, and a stroke of nothing has no direction.
    if first.distance(second) > ACCURACY * radius {
        path.curve_to(first + (along * cos + turn * sin) * k, second - (along * sin + turn * cos) * k, second);
    }
    if smoothing > 0.0 {
        path.curve_to(at(0.0, reach - a - b), at(0.0, reach - a), at(0.0, reach));
    }
}

fn cubic(seg: PathSeg) -> CubicBez {
    seg.to_cubic()
}

/// Tangent at the start of a segment, or at its end pointing backwards.
fn leaving(seg: &PathSeg, from_end: bool) -> Option<Vec2> {
    let c = cubic(*seg);
    let points = if from_end { [c.p3, c.p2, c.p1, c.p0] } else { [c.p0, c.p1, c.p2, c.p3] };
    points[1..].iter().map(|p| *p - points[0]).find(|v| v.hypot() > 1e-6).map(|v| v.normalize())
}

/// Smallest angle, in radians, of a corner that Figma still rounds. Its cosine is 0.99.
const SHARPEST: f64 = 0.141_539;

/// Join segments into a path, rounding the corner before segment `i` by `radius(i)`.
pub fn join(segments: &[PathSeg], closed: bool, radius: impl Fn(usize) -> f64) -> BezPath {
    let count = segments.len();
    let mut path = BezPath::new();
    if count == 0 {
        return path;
    }
    let lengths: Vec<f64> = segments.iter().map(|s| s.arclen(ACCURACY)).collect();
    // For the corner before each segment: its angle and how far it wants to cut into both sides.
    let want = |i: usize| -> Option<(f64, f64)> {
        let r = radius(i);
        if r <= 0.0 || (i == 0 && !closed) {
            return None;
        }
        let before = (i + count - 1) % count;
        let (back, on) = (leaving(&segments[before], true)?, leaving(&segments[i], false)?);
        let inner = back.dot(on).clamp(-1.0, 1.0).acos();
        if inner < SHARPEST || PI - inner < 1e-3 {
            return None;
        }
        Some((inner, r / (inner / 2.0).tan()))
    };
    let wants: Vec<Option<(f64, f64)>> = (0..count).map(want).collect();
    // Corners share a side that is too short by what they want of it.
    let share = |side: usize| {
        let after = if side + 1 < count { wants[side + 1] } else if closed { wants[0] } else { None };
        let sum = [wants[side], after].into_iter().flatten().map(|(_, d)| d).sum::<f64>();
        (lengths[side] / sum.max(1e-9)).min(1.0)
    };
    let cut = |i: usize| {
        let (inner, wanted) = wants[i]?;
        let distance = wanted * share(i).min(share((i + count - 1) % count));
        let handle = 4.0 / 3.0 * ((PI - inner) / 4.0).tan() * distance * (inner / 2.0).tan();
        Some((distance, handle))
    };
    let cuts: Vec<Option<(f64, f64)>> = (0..count).map(cut).collect();
    for (i, segment) in segments.iter().enumerate() {
        let head = cuts[i];
        let tail = if i + 1 < count { cuts[i + 1] } else if closed { cuts[0] } else { None };
        let from = head.map_or(0.0, |(d, _)| segment.inv_arclen(d, ACCURACY));
        let to = tail.map_or(1.0, |(d, _)| segment.inv_arclen((lengths[i] - d).max(0.0), ACCURACY)).max(from);
        let part = if from > 0.0 || to < 1.0 { segment.subsegment(from..to) } else { *segment };
        if i == 0 {
            path.move_to(part.start());
        }
        match part {
            PathSeg::Line(line) if line.p0.distance(line.p1) > 1e-9 => path.line_to(line.p1),
            PathSeg::Line(_) => {}
            PathSeg::Quad(q) => path.quad_to(q.p1, q.p2),
            PathSeg::Cubic(c) => path.curve_to(c.p1, c.p2, c.p3),
        }
        if let Some((distance, handle)) = tail {
            let next = &segments[(i + 1) % count];
            let at = next.inv_arclen(distance, ACCURACY);
            // Nothing may be left of a side between two corners, but it still has a direction.
            let (Some(along), Some(on)) = (direction(segment, to), direction(next, at)) else { continue };
            let end = next.eval(at);
            path.curve_to(part.end() + along * handle, end - on * handle, end);
        }
    }
    if closed {
        path.close_path();
    }
    path
}

/// Which way a segment runs at a point of it.
fn direction(segment: &PathSeg, at: f64) -> Option<Vec2> {
    let slope = cubic(*segment).deriv().eval(at).to_vec2();
    if slope.hypot() > 1e-6 {
        return Some(slope.normalize());
    }
    if at < 0.5 { leaving(segment, false) } else { leaving(segment, true).map(|v| -v) }
}

/// A closed line from where Figma begins to draw it, which is its first corner. When that one is
/// round, it goes the other way from the end of the last one.
pub fn drawn(segments: &[PathSeg], radius: impl Fn(usize) -> f64) -> BezPath {
    if segments.is_empty() || radius(0) <= 0.0 {
        return join(segments, true, radius);
    }
    let count = segments.len();
    let mut back: Vec<PathSeg> = segments.iter().rev().map(PathSeg::reverse).collect();
    back.rotate_left(1);
    join(&back, true, |i| radius(count - 1 - i))
}

/// The outline of a box as [`drawn`] has it. Radii are those of its corners from the top left.
pub fn drawn_box(size: Size, radii: [f64; 4], smoothing: f64) -> BezPath {
    let [tl, tr, br, bl] = radii;
    if radii == [0.0; 4] {
        return rounded_box(size, radii, smoothing);
    }
    if tl > 0.0 {
        return Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, size.height]) * with_top_first(&rounded_box(size, [bl, br, tr, tl], smoothing));
    }
    with_top_first(&rounded_box(size, radii, smoothing))
}

/// The same box from its top side on, which [`rounded_box`] leaves for the end.
fn with_top_first(around: &BezPath) -> BezPath {
    let all = around.elements();
    let (Some(PathEl::MoveTo(top_end)), Some(top_start)) = (all.first(), all.iter().rev().find_map(PathEl::end_point)) else { return around.clone() };
    let mut out = BezPath::from_vec(vec![PathEl::MoveTo(top_start)]);
    if top_start.distance(*top_end) > ACCURACY {
        out.line_to(*top_end);
    }
    out.extend(all[1..].iter().copied());
    out
}

/// The straight edges between points and back to the first one.
pub fn sides(points: &[Point]) -> Vec<PathSeg> {
    points.iter().zip(points.iter().cycle().skip(1)).map(|(a, b)| PathSeg::Line(kurbo::Line::new(*a, *b))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a line begins and a point a little further on.
    fn begins(path: &BezPath) -> [(f64, f64); 2] {
        let first = path.segments().next().unwrap();
        [first.start(), first.end()].map(|p| ((p.x * 10.0).round() / 10.0, (p.y * 10.0).round() / 10.0))
    }

    /// Seen in Figma, where such layers were drawn in part.
    #[test]
    fn a_line_begins_where_figma_draws_it_first() {
        let size = Size::new(80.0, 60.0);
        for (radii, wanted) in [
            ([0.0; 4], [(0.0, 0.0), (80.0, 0.0)]),
            ([0.0, 25.0, 10.0, 15.0], [(0.0, 0.0), (55.0, 0.0)]),
            ([0.0, 0.0, 0.0, 20.0], [(0.0, 0.0), (80.0, 0.0)]),
            ([10.0, 10.0, 10.0, 0.0], [(0.0, 60.0), (70.0, 60.0)]),
            ([12.0; 4], [(12.0, 60.0), (68.0, 60.0)]),
        ] {
            let drawn = drawn_box(size, radii, 0.0);
            assert_eq!(begins(&drawn), wanted, "{radii:?}");
            let area = |path: &BezPath| path.area().abs();
            assert!((area(&drawn) - area(&rounded_box(size, radii, 0.0))).abs() < 1e-6, "{radii:?}");
            assert!((drawn.perimeter(1e-3) - rounded_box(size, radii, 0.0).perimeter(1e-3)).abs() < 0.01, "{radii:?}");
        }
        let hill = sides(&[Point::new(0.0, 60.0), Point::new(40.0, 0.0), Point::new(80.0, 60.0)]);
        assert_eq!(begins(&drawn(&hill, |_| 0.0)), [(0.0, 60.0), (40.0, 0.0)]);
        let [from, to] = begins(&drawn(&hill, |_| 10.0));
        assert!(from.0 < 75.0 && from.0 > 65.0 && from.1 < 50.0 && to.0 < 55.0, "up from the last corner: {from:?} {to:?}");
    }
}
