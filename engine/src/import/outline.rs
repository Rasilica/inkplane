//! Finding rectangles and ellipses among plain outlines, so that they stay easy to edit.

use kurbo::{BezPath, ParamCurve, PathSeg, Point, Rect, Shape as _};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Known {
    /// With the radius of each corner from the top left, clockwise.
    Box(Rect, [f64; 4]),
    Ellipse(Rect),
}

/// The simple shape an outline draws, if it is one.
pub fn recognize(path: &BezPath) -> Option<Known> {
    let subpaths = path.elements().iter().filter(|e| matches!(e, kurbo::PathEl::MoveTo(_))).count();
    let area = path.bounding_box();
    if subpaths != 1 || !area.is_finite() || area.width() <= 0.0 || area.height() <= 0.0 {
        return None;
    }
    let near = area.width().max(area.height()) * 1e-3 + 1e-4;
    let segments: Vec<PathSeg> = path.segments().filter(|s| length(s) > near * 1e-3).collect();
    let closed = segments.first()?.start().distance(segments.last()?.end()) <= near;
    if !closed || segments.len() > 16 {
        return None;
    }
    // Every part has to go around the middle in the same direction.
    let middle = area.center();
    let turn: f64 = segments.iter().map(|s| (s.start() - middle).cross(s.end() - middle).signum()).sum();
    if turn.abs() as usize != segments.len() {
        return None;
    }
    if segments.iter().all(|s| !matches!(s, PathSeg::Line(_))) {
        return is_ellipse(&segments, area).then_some(Known::Ellipse(area));
    }
    corners(&segments, area, near).map(|radii| Known::Box(area, radii))
}

fn length(segment: &PathSeg) -> f64 {
    segment.start().distance(segment.end())
}

fn is_ellipse(segments: &[PathSeg], area: Rect) -> bool {
    let middle = area.center();
    let on = |p: Point| {
        let (x, y) = ((p.x - middle.x) / (area.width() / 2.0), (p.y - middle.y) / (area.height() / 2.0));
        (x.hypot(y) - 1.0).abs() < 2e-3
    };
    segments.iter().all(|s| (0..4).all(|i| on(s.eval(f64::from(i) / 4.0))))
}

fn corners(segments: &[PathSeg], area: Rect, near: f64) -> Option<[f64; 4]> {
    let same = |a: f64, b: f64| (a - b).abs() <= near;
    let on_edge = |p: Point| same(p.x, area.x0) || same(p.x, area.x1) || same(p.y, area.y0) || same(p.y, area.y1);
    let mut radii = [0.0; 4];
    let tips = [(area.x0, area.y0), (area.x1, area.y0), (area.x1, area.y1), (area.x0, area.y1)].map(Point::from);
    let mut around = 0.0;
    for segment in segments {
        let (a, b) = (segment.start(), segment.end());
        if !on_edge(a) || !on_edge(b) {
            return None;
        }
        if let PathSeg::Line(_) = segment {
            let flat = same(a.y, b.y) && (same(a.y, area.y0) || same(a.y, area.y1));
            let steep = same(a.x, b.x) && (same(a.x, area.x0) || same(a.x, area.x1));
            if !flat && !steep {
                return None;
            }
            around += a.distance(b);
            continue;
        }
        let middle = segment.eval(0.5);
        let corner = (0..4).min_by(|i, j| tips[*i].distance(middle).total_cmp(&tips[*j].distance(middle)))?;
        let tip = tips[corner];
        let radius = tip.distance(a);
        let round = Point::new(tip.x + (area.center().x - tip.x).signum() * radius, tip.y + (area.center().y - tip.y).signum() * radius);
        let is_arc = same(tip.distance(b), radius) && same(round.distance(middle), radius) && !same(a.x, b.x) && !same(a.y, b.y);
        if !is_arc || radii[corner] > 0.0 {
            return None;
        }
        radii[corner] = radius;
        around += radius * 2.0;
    }
    // Lines that run back and forth would cover an edge twice.
    let whole = 2.0 * (area.width() + area.height());
    ((around - whole).abs() <= near * 8.0).then_some(radii)
}
