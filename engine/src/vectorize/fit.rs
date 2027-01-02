//! Turns a lattice staircase into lines and cubic Béziers.

use kurbo::{BezPath, CubicBez, ParamCurve, ParamCurveDeriv, Point, Vec2};

/// Straight runs this long on both sides of a right angle make a corner.
const RUN: usize = 3;
/// Points to each side used to measure the turning angle.
const REACH: usize = 4;

/// `lattice` advances one pixel edge at a time, and `shifts` say how far each edge really is from
/// there. The ends of an open line stay exactly where they are.
pub(super) fn fit(lattice: &[Point], shifts: &[Vec2], closed: bool, smooth: f64) -> BezPath {
    let (points, corners) = if closed {
        let start = start_of(lattice);
        let turned: Vec<Point> = lattice[start..].iter().chain(&lattice[1..=start]).copied().collect();
        let moved: Vec<Vec2> = shifts[start..].iter().chain(&shifts[..start]).copied().collect();
        prepare(&turned, &moved, true, smooth)
    } else {
        prepare(lattice, shifts, false, smooth)
    };
    let tolerance = 0.15 + smooth * 0.4;
    let mut path = BezPath::new();
    path.move_to(points[0]);
    let n = points.len() - 1;
    let wraps = closed && !corners.contains(&0);
    let mut cuts: Vec<usize> = corners;
    cuts.extend([0, n]);
    // A loop cannot be one curve.
    if closed && cuts.len() < 4 {
        cuts.push(n / 2);
    }
    cuts.sort_unstable();
    cuts.dedup();
    let smooth_at = |i: usize, is_corner: bool| (!is_corner).then(|| around(&points, i, closed));
    let corner_set = corner_flags(&points, &cuts, closed, wraps);
    for pair in cuts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let run = &points[a..=b];
        let out = smooth_at(a, corner_set[a]).unwrap_or_else(|| (run[1.min(run.len() - 1)] - run[0]).normalize());
        let back = smooth_at(b, corner_set[b]).map(|t| -t).unwrap_or_else(|| (run[run.len().saturating_sub(2)] - run[run.len() - 1]).normalize());
        fit_run(&mut path, run, out, back, tolerance, 0);
    }
    path
}

/// Where a loop is best cut: at a corner, or in the middle of its longest straight part.
fn start_of(lattice: &[Point]) -> usize {
    let edges = lattice.len() - 1;
    let dir = |i: usize| lattice[i % edges + 1] - lattice[i % edges];
    let Some(turn) = (0..edges).find(|i| dir(*i) != dir(i + edges - 1)) else { return 0 };
    let (mut runs, mut from) = (Vec::new(), turn);
    for i in turn + 1..=turn + edges {
        if dir(i) != dir(i - 1) {
            runs.push((i - from, from));
            from = i;
        }
    }
    let corner = (0..runs.len()).find(|i| runs[*i].0 >= RUN && runs[(i + 1) % runs.len()].0 >= RUN);
    let longest = runs.iter().max().map_or(0, |(length, from)| from + length / 2);
    corner.map_or(longest, |i| runs[(i + 1) % runs.len()].1) % edges
}

fn around(points: &[Point], i: usize, closed: bool) -> Vec2 {
    let n = points.len() - 1;
    let (prev, next) = if closed {
        ((i + n - 2 % n) % n, (i + 2) % n)
    } else {
        (i.saturating_sub(2), (i + 2).min(n))
    };
    (points[next] - points[prev]).normalize()
}

/// Which cut points are sharp. Only the two halving points of a loop are smooth joins.
fn corner_flags(points: &[Point], cuts: &[usize], closed: bool, wraps: bool) -> Vec<bool> {
    let n = points.len() - 1;
    let mut flags = vec![false; points.len()];
    cuts.iter().for_each(|&c| flags[c] = true);
    if closed {
        if cuts.contains(&(n / 2)) && !is_bend(points, n / 2) {
            flags[n / 2] = false;
        }
        if wraps {
            flags[0] = false;
            flags[n] = false;
        }
    }
    flags
}

fn is_bend(points: &[Point], i: usize) -> bool {
    let n = points.len() - 1;
    let a = points[i] - points[i.saturating_sub(2)];
    let b = points[(i + 2).min(n)] - points[i];
    a.normalize().dot(b.normalize()) < 0.5
}

/// Edge midpoints plus the ends and sharp lattice corners, lightly relaxed.
fn prepare(lattice: &[Point], shifts: &[Vec2], closed: bool, smooth: f64) -> (Vec<Point>, Vec<usize>) {
    let sharp = smooth < 0.99;
    let edges = lattice.len() - 1;
    let dir: Vec<Vec2> = lattice.windows(2).map(|w| w[1] - w[0]).collect();
    let run = |mut i: usize, forward: bool| {
        let d = dir[i];
        let mut length = 1;
        while length < RUN {
            if !closed && ((forward && i + 1 == edges) || (!forward && i == 0)) {
                break;
            }
            i = if forward { i + 1 } else { i + edges - 1 } % edges;
            if dir[i] != d {
                break;
            }
            length += 1;
        }
        length
    };
    let is_corner = |v: usize| {
        let (before, after) = ((v + edges - 1) % edges, v % edges);
        sharp && (closed || (v > 0 && v < edges)) && dir[before] != dir[after] && run(before, false) >= RUN && run(after, true) >= RUN
    };
    // At a corner the edges near it say little, those before and after it more.
    let beside = |v: usize| shifts[(v + edges - RUN + 1) % edges] + shifts[(v + RUN - 1) % edges];
    let end = if closed { shifts[0].lerp(shifts[edges - 1], 0.5) } else { Vec2::ZERO };
    let (mut points, mut corners) = (vec![lattice[0] + end], Vec::new());
    if is_corner(0) && closed {
        corners.push(0);
        points[0] = lattice[0] + beside(0);
    }
    let end = points[0] - lattice[0];
    for v in 0..edges {
        if v > 0 && is_corner(v) {
            corners.push(points.len());
            points.push(lattice[v] + beside(v));
        }
        points.push(lattice[v].midpoint(lattice[v + 1]) + shifts[v]);
    }
    points.push(lattice[edges] + end);
    let relaxed = relax(&points, &corners, smooth);
    if sharp {
        add_bends(&relaxed, &mut corners, smooth);
    }
    (relaxed, corners)
}

/// Average neighbours, never drifting more than half a pixel.
fn relax(points: &[Point], corners: &[usize], smooth: f64) -> Vec<Point> {
    let mut out = points.to_vec();
    for _ in 0..1 + (smooth * 6.0) as usize {
        let previous = out.clone();
        for i in 1..out.len() - 1 {
            if corners.binary_search(&i).is_err() {
                let mean = previous[i - 1].midpoint(previous[i + 1]).midpoint(previous[i]);
                let drift = mean - points[i];
                out[i] = points[i] + drift * (0.5 / drift.hypot()).min(1.0);
            }
        }
    }
    out
}

/// Slanted corners: the sharpest point of any stretch that turns more than the limit.
fn add_bends(points: &[Point], corners: &mut Vec<usize>, smooth: f64) {
    let limit = (50.0 + smooth * 40.0f64).to_radians();
    let turn = |i: usize| {
        let (a, b) = (points[i] - points[i - REACH], points[i + REACH] - points[i]);
        a.cross(b).atan2(a.dot(b)).abs()
    };
    let last = points.len().saturating_sub(REACH);
    let angles: Vec<f64> = (REACH..last).map(turn).collect();
    let lattice_corners = corners.clone();
    for (n, &angle) in angles.iter().enumerate() {
        let i = n + REACH;
        let window = &angles[n.saturating_sub(REACH)..(n + REACH + 1).min(angles.len())];
        let peak = window.iter().all(|&o| o <= angle) && corners.iter().all(|&c| c.abs_diff(i) > REACH);
        if angle > limit && peak && lattice_corners.iter().all(|&c| c.abs_diff(i) > REACH) {
            corners.push(i);
        }
    }
    corners.sort_unstable();
}

fn fit_run(path: &mut BezPath, run: &[Point], out: Vec2, back: Vec2, tolerance: f64, depth: usize) {
    let (start, end) = (run[0], run[run.len() - 1]);
    let chord = end - start;
    let off = |p: &Point| {
        let t = ((*p - start).dot(chord) / chord.hypot2().max(1e-9)).clamp(0.0, 1.0);
        (*p - start - chord * t).hypot()
    };
    if run.len() < 3 || run.iter().all(|p| off(p) <= tolerance) {
        path.line_to(end);
        return;
    }
    let mut length = vec![0.0];
    run.windows(2).for_each(|w| length.push(length[length.len() - 1] + w[0].distance(w[1])));
    let total = length[length.len() - 1];
    let mut params: Vec<f64> = length.iter().map(|l| l / total).collect();
    let mut worst = (f64::MAX, run.len() / 2);
    for _ in 0..4 {
        let cubic = solve(run, &params, out, back);
        worst = run.iter().zip(&params).enumerate().fold((0.0, run.len() / 2), |w, (i, (p, &t))| {
            let e = cubic.eval(t).distance(*p);
            if e > w.0 { (e, i) } else { w }
        });
        if worst.0 <= tolerance {
            path.curve_to(cubic.p1, cubic.p2, cubic.p3);
            return;
        }
        reparameterize(&cubic, run, &mut params);
    }
    if depth > 32 {
        run[1..].iter().for_each(|&p| path.line_to(p));
        return;
    }
    let split = worst.1.clamp(1, run.len() - 2);
    let middle = (run[split + 1] - run[split - 1]).normalize();
    let middle = if middle.x.is_finite() { middle } else { chord.normalize() };
    fit_run(path, &run[..=split], out, -middle, tolerance, depth + 1);
    fit_run(path, &run[split..], middle, back, tolerance, depth + 1);
}

/// Least squares handle lengths for fixed end tangents (Schneider, Graphics Gems 1990).
fn solve(run: &[Point], params: &[f64], out: Vec2, back: Vec2) -> CubicBez {
    let (p0, p3) = (run[0], run[run.len() - 1]);
    let (mut c, mut x) = ([0.0; 3], [0.0; 2]);
    for (p, &t) in run.iter().zip(params) {
        let s = 1.0 - t;
        let (a, b) = (out * (3.0 * s * s * t), back * (3.0 * s * t * t));
        let base = p0.to_vec2() * (s * s * (s + 3.0 * t)) + p3.to_vec2() * (t * t * (t + 3.0 * s));
        let rest = p.to_vec2() - base;
        c[0] += a.dot(a);
        c[1] += a.dot(b);
        c[2] += b.dot(b);
        x[0] += a.dot(rest);
        x[1] += b.dot(rest);
    }
    let det = c[0] * c[2] - c[1] * c[1];
    let third = p0.distance(p3) / 3.0;
    let mut l = (third, third);
    if det.abs() > 1e-9 {
        let solved = ((x[0] * c[2] - x[1] * c[1]) / det, (c[0] * x[1] - c[1] * x[0]) / det);
        let sane = |v: f64| v > 1e-3 && v < third * 6.0;
        if sane(solved.0) && sane(solved.1) {
            l = solved;
        }
    }
    CubicBez::new(p0, p0 + out * l.0, p3 + back * l.1, p3)
}

/// One Newton step per point towards its closest curve parameter.
fn reparameterize(cubic: &CubicBez, run: &[Point], params: &mut [f64]) {
    let d1 = cubic.deriv();
    let d2 = d1.deriv();
    for (t, p) in params.iter_mut().zip(run) {
        let gap = cubic.eval(*t) - *p;
        let speed = d1.eval(*t).to_vec2();
        let below = speed.hypot2() + gap.dot(d2.eval(*t).to_vec2());
        if below.abs() > 1e-9 {
            *t = (*t - gap.dot(speed) / below).clamp(0.0, 1.0);
        }
    }
}
