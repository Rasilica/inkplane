//! The part of a line that is drawn while it draws itself.

use kurbo::{BezPath, ParamCurve as _, ParamCurveArclen as _, PathEl, PathSeg};

const ACCURACY: f64 = 0.01;

/// Each subpath from the share `start` of its length to `end`. An end before the start goes on
/// from the beginning, and shares beyond 1 go around again.
pub fn trimmed(path: &BezPath, [start, end]: [f64; 2]) -> BezPath {
    let length = if end < start { end + 1.0 - start } else { end - start };
    if !(length < 1.0 && start.is_finite()) {
        return path.clone();
    }
    let mut out = BezPath::new();
    if length <= 1e-6 {
        return out;
    }
    let from = start.rem_euclid(1.0);
    let mut one = Vec::new();
    let mut elements = path.elements().iter().peekable();
    let mut sub = BezPath::new();
    while let Some(element) = elements.next() {
        sub.push(*element);
        if elements.peek().is_none_or(|next| matches!(next, PathEl::MoveTo(_))) {
            one.push(std::mem::take(&mut sub));
        }
    }
    for sub in one {
        let is_closed = matches!(sub.elements().last(), Some(PathEl::ClosePath));
        let pieces: Vec<(PathSeg, f64)> = sub.segments().map(|s| (s, s.arclen(ACCURACY))).collect();
        let whole: f64 = pieces.iter().map(|p| p.1).sum();
        if whole <= 0.0 {
            continue;
        }
        let first = (from * whole, (from + length).min(1.0) * whole);
        let rest = (0.0, (from + length - 1.0) * whole);
        part(&pieces, first, false, &mut out);
        if rest.1 > 0.0 {
            part(&pieces, rest, is_closed, &mut out);
        }
    }
    out
}

/// Add what lies between two lengths. `goes_on` leaves the pen where it was.
fn part(pieces: &[(PathSeg, f64)], (from, to): (f64, f64), mut goes_on: bool, out: &mut BezPath) {
    let mut at = 0.0;
    for (segment, length) in pieces {
        let (a, b) = ((from - at).max(0.0), (to - at).min(*length));
        at += length;
        if a >= b || *length <= 0.0 {
            continue;
        }
        let share = |l: f64| if l <= 0.0 { 0.0 } else if l >= *length { 1.0 } else { segment.inv_arclen(l, ACCURACY) };
        let cut = segment.subsegment(share(a)..share(b));
        if !goes_on {
            out.move_to(cut.start());
            goes_on = true;
        }
        out.push(cut.as_path_el());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{Point, Shape as _};

    fn length(path: &BezPath) -> f64 {
        path.perimeter(1e-3)
    }

    #[test]
    fn a_part_of_the_length_is_left_and_may_go_around_the_end() {
        let square = BezPath::from_svg("M0 0H10V10H0Z").unwrap();
        for (range, wanted) in [([0.0, 1.0], 40.0), ([0.0, 0.5], 20.0), ([0.75, 0.25], 20.0), ([1.25, 1.75], 20.0), ([-0.25, 0.25], 20.0), ([0.3, 0.3], 0.0), ([0.0, 2.0], 40.0)] {
            let got = length(&trimmed(&square, range));
            assert!((got - wanted).abs() < 0.05, "{range:?}: {got}");
        }
        // Around the corner a closed line goes on without lifting the pen.
        let around = trimmed(&square, [0.75, 0.25]);
        assert_eq!(around.elements().iter().filter(|e| matches!(e, PathEl::MoveTo(_))).count(), 1);
        let PathEl::MoveTo(start) = around.elements()[0] else { panic!() };
        assert!(start.distance(Point::new(0.0, 10.0)) < 0.05);
        // Each line of several is cut by its own length.
        let two = BezPath::from_svg("M0 0H10M0 5H20").unwrap();
        assert!((length(&trimmed(&two, [0.0, 0.5])) - 15.0).abs() < 0.05);
        // A curve keeps its form.
        let half = trimmed(&BezPath::from_svg("M0 0C0 10 20 10 20 0").unwrap(), [0.0, 0.5]);
        assert!(half.bounding_box().x1 > 9.9 && half.bounding_box().x1 < 10.1);
    }
}
