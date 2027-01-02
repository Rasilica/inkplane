//! The way of a connector between two points: straight, along the axes around what it joins, or
//! as one curve.

use kurbo::{BezPath, Line, ParamCurve, ParamCurveArclen, PathSeg, Point, Rect, Vec2};
use std::{cmp::Reverse, collections::BinaryHeap};

/// How far a line leaves a layer before it may turn.
const STUB: f64 = 24.0;
/// What a turn costs, in units of length.
const TURN: f64 = 40.0;
const ACCURACY: f64 = 1e-3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Straight,
    Elbow,
    Curve,
}

/// Where a line begins or ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Port {
    pub at: Point,
    /// Direction in which the line leaves; a free end has none.
    pub out: Option<Vec2>,
    /// Box of the layer it belongs to.
    pub around: Option<Rect>,
}

impl Port {
    pub fn free(at: Point) -> Self {
        Self { at, out: None, around: None }
    }

    /// The axis the line leaves along, which a free end takes from where it goes.
    fn axis(&self, to: Point) -> Vec2 {
        let v = self.out.unwrap_or(to - self.at);
        if v.x.abs() >= v.y.abs() { Vec2::new(if v.x < 0.0 { -1.0 } else { 1.0 }, 0.0) } else { Vec2::new(0.0, v.y.signum()) }
    }
}

/// How little a pair of sides suits a line: its length, and more when it would start away from
/// its end.
pub fn strain(a: &Port, b: &Port) -> f64 {
    let away = |from: &Port, to: &Port| {
        let ahead = from.out.map_or(0.0, |out| out.dot(to.at - from.at));
        if ahead < 0.0 { 2.0 * -ahead + 2.0 * STUB } else { 0.0 }
    };
    let by = b.at - a.at;
    let bend = match (a.out, b.out) {
        (Some(a), Some(b)) if a.dot(b).abs() < 0.5 => TURN / 2.0,
        _ => 0.0,
    };
    by.x.abs() + by.y.abs() + away(a, b) + away(b, a) + bend
}

pub fn between(way: Way, from: &Port, to: &Port) -> BezPath {
    let mut path = BezPath::new();
    path.move_to(from.at);
    match way {
        Way::Straight => path.line_to(to.at),
        Way::Curve => {
            let by = to.at - from.at;
            let reach = |out: Vec2| (by.dot(out).abs() / 2.0).max((by.hypot() / 4.0).min(80.0));
            let (a, b) = (from.axis(to.at), to.axis(from.at));
            path.curve_to(from.at + a * reach(a), to.at + b * reach(b), to.at);
        }
        Way::Elbow => elbow(from, to).into_iter().skip(1).for_each(|p| path.line_to(p)),
    }
    path
}

/// The corners of a line along the axes that goes around both layers.
fn elbow(from: &Port, to: &Port) -> Vec<Point> {
    let (a, b) = (from.axis(to.at), to.axis(from.at));
    // Layers close to each other leave less room to turn in.
    let gap = match (from.around, to.around) {
        (Some(a), Some(b)) => (b.x0 - a.x1).max(a.x0 - b.x1).max((b.y0 - a.y1).max(a.y0 - b.y1)),
        _ => f64::INFINITY,
    };
    let stub = if gap > 0.0 { STUB.min(gap / 2.0) } else { STUB };
    let ends = [(from, a), (to, b)].map(|(port, out)| if port.out.is_some() { port.at + out * stub } else { port.at });
    let blocks: Vec<Rect> = [from.around, to.around].into_iter().flatten().collect();
    let found = search(ends, [a, b], &blocks, stub).or_else(|| search(ends, [a, b], &[], stub)).unwrap_or_else(|| ends.to_vec());
    let mut out = vec![from.at];
    out.extend(found);
    out.push(to.at);
    straightened(out)
}

/// Lines a way may follow on one axis.
fn tracks(ends: [f64; 2], blocks: &[Rect], span: fn(&Rect) -> (f64, f64), stub: f64) -> Vec<f64> {
    let spans: Vec<_> = blocks.iter().map(span).collect();
    let mut out: Vec<f64> = ends.into_iter().chain([(ends[0] + ends[1]) / 2.0]).collect();
    out.extend(spans.iter().flat_map(|(low, high)| [low - stub, high + stub]));
    if let [a, b] = spans[..] {
        // The middle of the space between them.
        out.extend((a.1 < b.0).then_some((a.1 + b.0) / 2.0).or((b.1 < a.0).then_some((b.1 + a.0) / 2.0)));
    }
    out.sort_by(f64::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < ACCURACY);
    out
}

/// The cheapest way on the tracks, by length and turns. Leaves along `out[0]` and arrives
/// against `out[1]`.
fn search(ends: [Point; 2], out: [Vec2; 2], blocks: &[Rect], stub: f64) -> Option<Vec<Point>> {
    const WAYS: [(isize, isize); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let xs = tracks(ends.map(|p| p.x), blocks, |r| (r.x0, r.x1), stub);
    let ys = tracks(ends.map(|p| p.y), blocks, |r| (r.y0, r.y1), stub);
    let place = |list: &[f64], v: f64| list.iter().position(|t| (t - v).abs() < ACCURACY);
    let cell = |p: Point| Some((place(&xs, p.x)?, place(&ys, p.y)?));
    let (start, goal) = (cell(ends[0])?, cell(ends[1])?);
    let heading = |v: Vec2| WAYS.iter().position(|w| w.0 as f64 * v.x + w.1 as f64 * v.y > 0.5);
    let (first, last) = (heading(out[0])?, heading(-out[1])?);
    // Being on the edge of a layer is as wrong as crossing it.
    let walls: Vec<Rect> = blocks.iter().map(|r| r.inflate(stub / 2.0, stub / 2.0)).collect();
    let is_open = |a: Point, b: Point| {
        let run = Rect::from_points(a, b);
        walls.iter().all(|w| run.x1 <= w.x0 || run.x0 >= w.x1 || run.y1 <= w.y0 || run.y0 >= w.y1)
    };
    let key = |x: usize, y: usize, way: usize| (y * xs.len() + x) * 4 + way;
    let count = xs.len() * ys.len() * 4;
    let (mut best, mut back) = (vec![f64::INFINITY; count], vec![usize::MAX; count]);
    let mut queue = BinaryHeap::new();
    let cost = |c: f64| (c * 1000.0) as u64;
    let begin = key(start.0, start.1, first);
    best[begin] = 0.0;
    queue.push(Reverse((0, begin)));
    while let Some(Reverse((known, at))) = queue.pop() {
        if known > cost(best[at]) {
            continue;
        }
        let (way, x, y) = (at % 4, at / 4 % xs.len(), at / 4 / xs.len());
        for (next, step) in WAYS.iter().enumerate() {
            if (next + 2) % 4 == way {
                continue;
            }
            let (Some(u), Some(v)) = (x.checked_add_signed(step.0), y.checked_add_signed(step.1)) else { continue };
            if u >= xs.len() || v >= ys.len() {
                continue;
            }
            let (a, b) = (Point::new(xs[x], ys[y]), Point::new(xs[u], ys[v]));
            if !is_open(a, b) {
                continue;
            }
            let total = best[at] + a.distance(b) + if next == way { 0.0 } else { TURN };
            let to = key(u, v, next);
            if total < best[to] {
                (best[to], back[to]) = (total, at);
                queue.push(Reverse((cost(total), to)));
            }
        }
    }
    let arrive = |way: usize| best[key(goal.0, goal.1, way)] + if way == last { 0.0 } else if (way + 2) % 4 == last { 4.0 * TURN } else { TURN };
    let end = (0..4).min_by(|a, b| arrive(*a).total_cmp(&arrive(*b)))?;
    let mut at = key(goal.0, goal.1, end);
    if best[at].is_infinite() {
        return None;
    }
    let mut points = Vec::new();
    while at != usize::MAX {
        points.push(Point::new(xs[at / 4 % xs.len()], ys[at / 4 / xs.len()]));
        at = back[at];
    }
    points.reverse();
    Some(points)
}

/// Without points that are on the line between their neighbours.
fn straightened(points: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(points.len());
    for p in points {
        if out.last().is_some_and(|l| l.distance(p) < ACCURACY) {
            continue;
        }
        if let [.., a, b] = out[..]
            && (b - a).cross(p - b).abs() < ACCURACY * (b - a).hypot().max(1.0)
            && (b - a).dot(p - b) >= 0.0
        {
            out.pop();
        }
        out.push(p);
    }
    out
}

/// The point after `share` of the length.
pub fn point_at(path: &BezPath, share: f64) -> Point {
    let segments: Vec<PathSeg> = path.segments().collect();
    let lengths: Vec<f64> = segments.iter().map(|s| s.arclen(ACCURACY)).collect();
    let mut left = lengths.iter().sum::<f64>() * share;
    for (segment, length) in segments.iter().zip(&lengths) {
        if left <= *length && *length > 0.0 {
            return segment.eval(segment.inv_arclen(left, ACCURACY));
        }
        left -= length;
    }
    segments.last().map_or(Point::ZERO, |s| s.end())
}

/// The path without what lies in `hole`.
pub fn cut(path: &BezPath, hole: Rect) -> BezPath {
    let corners = [(hole.x0, hole.y0), (hole.x1, hole.y0), (hole.x1, hole.y1), (hole.x0, hole.y1)].map(Point::from);
    let mut out = BezPath::new();
    let mut pen: Option<Point> = None;
    for segment in path.segments() {
        let mut stops = vec![0.0, 1.0];
        for i in 0..4 {
            stops.extend(segment.intersect_line(Line::new(corners[i], corners[(i + 1) % 4])).iter().map(|hit| hit.segment_t.clamp(0.0, 1.0)));
        }
        stops.sort_by(f64::total_cmp);
        for pair in stops.windows(2).filter(|p| p[1] - p[0] > 1e-9) {
            if hole.contains(segment.eval((pair[0] + pair[1]) / 2.0)) {
                pen = None;
                continue;
            }
            let part = segment.subsegment(pair[0]..pair[1]);
            if pen.is_none_or(|p| p.distance(part.start()) > ACCURACY) {
                out.move_to(part.start());
            }
            out.push(part.as_path_el());
            pen = Some(part.end());
        }
    }
    out
}

/// Where a line from outside first meets a shape on its way to `to`.
pub fn enter(shape: &BezPath, from: Point, to: Point) -> Option<Point> {
    let line = Line::new(from, to);
    let hits = shape.segments().flat_map(|s| s.intersect_line(line).into_iter().map(|h| h.line_t));
    hits.filter(|t| (0.0..=1.0).contains(t)).min_by(f64::total_cmp).map(|t| line.eval(t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::Shape as _;

    fn port(rect: Rect, out: (f64, f64)) -> Port {
        let c = rect.center();
        Port { at: Point::new(c.x + out.0 * rect.width() / 2.0, c.y + out.1 * rect.height() / 2.0), out: Some(out.into()), around: Some(rect) }
    }

    fn corners(path: &BezPath) -> Vec<(i64, i64)> {
        path.elements().iter().filter_map(|e| e.end_point()).map(|p| (p.x.round() as i64, p.y.round() as i64)).collect()
    }

    #[test]
    fn a_way_turns_as_little_as_it_can() {
        let (a, b) = (Rect::new(0.0, 0.0, 100.0, 60.0), Rect::new(300.0, 200.0, 400.0, 260.0));
        let to = |out: (f64, f64)| corners(&between(Way::Elbow, &port(a, (1.0, 0.0)), &port(b, out)));
        assert_eq!(to((-1.0, 0.0)), [(100, 30), (200, 30), (200, 230), (300, 230)]);
        assert_eq!(to((0.0, -1.0)), [(100, 30), (350, 30), (350, 200)]);
        // Straight ahead there is nothing to turn for.
        let level = Rect::new(300.0, 0.0, 400.0, 60.0);
        assert_eq!(corners(&between(Way::Elbow, &port(a, (1.0, 0.0)), &port(level, (-1.0, 0.0)))), [(100, 30), (300, 30)]);
    }

    #[test]
    fn a_way_goes_around_what_it_joins() {
        let rects = [Rect::new(0.0, 0.0, 100.0, 60.0), Rect::new(300.0, 0.0, 400.0, 60.0), Rect::new(20.0, 90.0, 120.0, 150.0), Rect::new(-250.0, -40.0, -150.0, 200.0)];
        let sides = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)];
        for (i, a) in rects.iter().enumerate() {
            for b in rects.iter().skip(i + 1) {
                for out in sides.iter().flat_map(|a| sides.iter().map(move |b| (*a, *b))) {
                    let (from, to) = (port(*a, out.0), port(*b, out.1));
                    let path = between(Way::Elbow, &from, &to);
                    let points = corners(&path);
                    assert!(points.windows(2).all(|p| p[0].0 == p[1].0 || p[0].1 == p[1].1), "{points:?} follows the axes");
                    for step in path.segments() {
                        let run = Rect::from_points(step.start(), step.end());
                        for wall in [a, b].map(|r| r.inflate(-1.0, -1.0)) {
                            assert!(run.x1 <= wall.x0 || run.x0 >= wall.x1 || run.y1 <= wall.y0 || run.y0 >= wall.y1, "{points:?} crosses {wall:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_line_opens_for_its_label() {
        let line = between(Way::Straight, &Port::free((0.0, 0.0).into()), &Port::free((100.0, 0.0).into()));
        assert_eq!(point_at(&line, 0.25), Point::new(25.0, 0.0));
        let open = cut(&line, Rect::new(40.0, -10.0, 60.0, 10.0));
        assert_eq!(corners(&open), [(0, 0), (40, 0), (60, 0), (100, 0)]);
        let curve = between(Way::Curve, &Port::free((0.0, 0.0).into()), &Port::free((200.0, 120.0).into()));
        let middle = point_at(&curve, 0.5);
        assert!(middle.distance((100.0, 60.0).into()) < 0.5);
        let open = cut(&curve, Rect::from_center_size(middle, (30.0, 20.0)));
        assert_eq!(open.elements().iter().filter(|e| matches!(e, kurbo::PathEl::MoveTo(_))).count(), 2);
        assert!(cut(&line, Rect::new(-1.0, -1.0, 101.0, 1.0)).is_empty());
    }

    #[test]
    fn ends_at_one_point_are_no_trouble() {
        for way in [Way::Straight, Way::Elbow, Way::Curve] {
            let here = Port::free((5.0, 5.0).into());
            assert!(between(way, &here, &here).bounding_box().is_finite());
            let a = port(Rect::new(0.0, 0.0, 10.0, 10.0), (1.0, 0.0));
            assert!(between(way, &a, &a).bounding_box().is_finite());
        }
    }
}
