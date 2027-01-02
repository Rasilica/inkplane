//! Dashes the way Figma lays them: every line and curve of a path has dashes of its own, with half
//! a dash at each end and all of them stretched a little so that a whole number fits. Corners are
//! therefore always covered.

use kurbo::{BezPath, ParamCurve, ParamCurveArclen as _, PathSeg};

const ACCURACY: f64 = 1e-3;
/// Finer patterns than this look solid and would take long to draw.
const MOST: f64 = 20_000.0;

/// The parts of one line or curve that are drawn, as lengths from its start.
fn parts(length: f64, is_corner: bool, pattern: &[f64]) -> Vec<(f64, f64)> {
    let period: f64 = pattern.iter().sum();
    let count = (length / period).round().max(1.0);
    // A rounded corner shorter than one dash has no gap, but any other part of an outline has one.
    if is_corner && length <= pattern[0] || count > MOST {
        return vec![(0.0, length)];
    }
    let scale = length / (count * period);
    let mut out = vec![(0.0, pattern[0] * scale / 2.0)];
    for turn in 0..count as usize {
        let mut at = (turn as f64 * period + pattern[0] / 2.0) * scale;
        for pair in pattern[1..].chunks(2) {
            let start = at + pair[0] * scale;
            // The last dash of the pattern is the first one of the next turn.
            let dash = pair.get(1).copied().unwrap_or(pattern[0]);
            at = start + dash * scale;
            out.push((start, at.min(length)));
        }
    }
    out
}

fn cut(seg: &PathSeg, (from, to): (f64, f64), length: f64) -> PathSeg {
    let at = |distance: f64| match seg {
        _ if distance <= 0.0 => 0.0,
        _ if distance >= length => 1.0,
        PathSeg::Line(_) => distance / length,
        _ => seg.inv_arclen(distance, ACCURACY),
    };
    seg.subsegment(at(from)..at(to))
}

/// Put the dashes of joined segments into `out`. The first and the last of a closed path are one.
fn lay(segments: &[PathSeg], pattern: &[f64], rounded: bool, out: &mut BezPath) {
    let mut lines: Vec<Vec<PathSeg>> = Vec::new();
    let mut runs_on = false;
    for seg in segments {
        let length = seg.arclen(ACCURACY);
        if length <= 0.0 {
            continue;
        }
        for part in parts(length, rounded && !matches!(seg, PathSeg::Line(_)), pattern) {
            let piece = cut(seg, part, length);
            match lines.last_mut() {
                Some(line) if runs_on && part.0 <= 0.0 => line.push(piece),
                _ => lines.push(vec![piece]),
            }
            runs_on = part.1 >= length;
        }
    }
    let closed = segments.first().zip(segments.last()).is_some_and(|(a, b)| (a.start() - b.end()).hypot() < 1e-6);
    let whole = closed && lines.len() == 1;
    if closed && lines.len() > 1 {
        let first = lines.remove(0);
        lines.last_mut().expect("more than one line").extend(first);
    }
    for line in lines {
        out.move_to(line[0].start());
        out.extend(line.iter().map(PathSeg::as_path_el));
        if whole {
            out.close_path();
        }
    }
}

/// The drawn parts of a path, each a line of its own. `rounded` says that its curves are corners.
pub fn dashed(path: &BezPath, dash: &[f32], rounded: bool) -> BezPath {
    let mut pattern: Vec<f64> = dash.iter().map(|d| f64::from(*d).max(0.0)).collect();
    if pattern.len() % 2 == 1 {
        pattern.extend_from_within(..);
    }
    let period: f64 = pattern.iter().sum();
    if !period.is_finite() || period <= 0.01 {
        return path.clone();
    }
    let segments: Vec<PathSeg> = path.segments().collect();
    let mut out = BezPath::new();
    for joined in segments.chunk_by(|a, b| a.end() == b.start()) {
        lay(joined, &pattern, rounded, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::corners::rounded_box;
    use kurbo::{PathEl, Rect, Shape as _, Size};

    fn drawn(path: &BezPath) -> Vec<Rect> {
        let is_same_line = |_: &PathEl, next: &PathEl| !matches!(next, PathEl::MoveTo(_));
        path.elements().chunk_by(is_same_line).map(|line| BezPath::from_vec(line.to_vec()).bounding_box()).collect()
    }

    /// Lengths are from outlines that Figma stored in its files.
    #[test]
    fn dashes_are_where_figma_puts_them() {
        let line = drawn(&dashed(&BezPath::from_vec(vec![PathEl::MoveTo((0.0, 0.0).into()), PathEl::LineTo((0.0, 114.0).into())]), &[32.0, 32.0], false));
        assert_eq!(line.iter().map(|r| (r.y0, r.y1)).collect::<Vec<_>>(), [(0.0, 14.25), (42.75, 71.25), (99.75, 114.0)]);

        let card = drawn(&dashed(&rounded_box(Size::new(364.0, 156.0), [5.0; 4], 0.0), &[10.0, 5.0], true));
        let short = BezPath::from_vec(vec![PathEl::MoveTo((0.0, 0.0).into()), PathEl::LineTo((9.0, 0.0).into())]);
        assert_eq!(drawn(&dashed(&short, &[20.0, 10.0], true)).iter().map(|r| (r.x0, r.x1)).collect::<Vec<_>>(), [(0.0, 3.0), (6.0, 9.0)]);
        // Corners shorter than a dash are whole and belong to the half dashes beside them.
        let has = |x0: f64, y0: f64, x1: f64, y1: f64| card.iter().any(|r| [r.x0 - x0, r.y0 - y0, r.x1 - x1, r.y1 - y1].iter().all(|d| d.abs() < 2e-3));
        assert!(has(0.0, 0.0, 9.917, 9.867) && has(0.0, 14.733, 0.0, 24.467) && has(14.833, 0.0, 24.667, 0.0), "{card:?}");
        assert_eq!(card.len(), 2 * 23 + 2 * 9 + 4);
    }

    #[test]
    fn odd_patterns_repeat_and_empty_ones_leave_the_line_whole() {
        let line = BezPath::from_vec(vec![PathEl::MoveTo((0.0, 0.0).into()), PathEl::LineTo((24.0, 0.0).into())]);
        assert_eq!(dashed(&line, &[0.0], false), line);
        assert_eq!(drawn(&dashed(&line, &[6.0], false)).iter().map(|r| (r.x0, r.x1)).collect::<Vec<_>>(), [(0.0, 3.0), (9.0, 15.0), (21.0, 24.0)]);
        assert_eq!(drawn(&dashed(&line, &[4.0, 2.0, 1.0, 1.0], false)).iter().map(|r| (r.x0, r.x1)).collect::<Vec<_>>(), [(0.0, 2.0), (4.0, 5.0), (6.0, 10.0), (12.0, 13.0), (14.0, 18.0), (20.0, 21.0), (22.0, 24.0)]);
    }
}
