//! Vector networks as paths, and paths as vector networks.

use super::{
    Area,
    corners::{drawn, join},
};
use crate::node::{Network, Region, Segment, Vertex};
use kurbo::{Affine, BezPath, CubicBez, Line, PathEl, PathSeg, Point, Size, Vec2};

/// A run of segments between open ends or branches, or a closed loop.
pub struct Chain {
    pub path: BezPath,
    pub closed: bool,
    /// Vertices at both ends.
    pub ends: [u32; 2],
}

struct Scale {
    x: f64,
    y: f64,
}

impl Scale {
    fn new(network: &Network, size: Size) -> Self {
        let part = |to: f64, from: f64| if from > 0.0 && to.is_finite() { to / from } else { 1.0 };
        Self { x: part(size.width, network.size.width), y: part(size.height, network.size.height) }
    }

    fn at(&self, p: Point) -> Point {
        Point::new(p.x * self.x, p.y * self.y)
    }
}

/// One segment as a curve, travelled from `from`.
fn curve(network: &Network, scale: &Scale, index: u32, reverse: bool) -> Option<PathSeg> {
    let s = network.segments.get(index as usize)?;
    let (a, b) = (network.vertices.get(s.start as usize)?.at, network.vertices.get(s.end as usize)?.at);
    let (p0, p3) = (scale.at(a), scale.at(b));
    let seg = if s.start_handle == Point::ZERO && s.end_handle == Point::ZERO {
        PathSeg::Line(Line::new(p0, p3))
    } else {
        let c1 = scale.at(a + s.start_handle.to_vec2());
        let c2 = scale.at(b + s.end_handle.to_vec2());
        PathSeg::Cubic(CubicBez::new(p0, c1, c2, p3))
    };
    Some(if reverse { seg.reverse() } else { seg })
}

fn radius_at(network: &Network, vertex: u32, default: f64) -> f64 {
    let style = network.vertices.get(vertex as usize).map_or(0, |v| v.style);
    let own = network.styles.iter().find(|s| style != 0 && s.id == style).and_then(|s| s.radius);
    own.map_or(default, f64::from)
}

/// Fill areas of a network at the size it is shown.
pub fn areas(network: &Network, size: Size, radius: f64) -> Vec<Area> {
    let scale = Scale::new(network, size);
    network
        .regions
        .iter()
        .map(|region| {
            let mut path = BezPath::new();
            for edges in &region.loops {
                path.extend(loop_path(network, &scale, edges, radius));
            }
            Area { path, even_odd: region.even_odd, style: region.style }
        })
        .filter(|area| !area.path.elements().is_empty())
        .collect()
}

fn loop_path(network: &Network, scale: &Scale, edges: &[u32], radius: f64) -> BezPath {
    let Some(first) = edges.first().and_then(|e| network.segments.get(*e as usize)) else { return BezPath::new() };
    // Start at the end the second edge does not touch.
    let second = edges.get(1).and_then(|e| network.segments.get(*e as usize));
    let mut at = match second {
        Some(next) if edges.len() > 2 && (first.start == next.start || first.start == next.end) => first.end,
        Some(next) if edges.len() == 2 && first.start == next.start && first.end != next.end => first.end,
        _ => first.start,
    };
    let mut segments = Vec::with_capacity(edges.len());
    let mut corners = Vec::with_capacity(edges.len());
    for edge in edges {
        let Some(s) = network.segments.get(*edge as usize) else { continue };
        let reverse = s.start != at;
        let Some(seg) = curve(network, scale, *edge, reverse) else { continue };
        corners.push(radius_at(network, at, radius));
        segments.push(seg);
        at = if reverse { s.start } else { s.end };
    }
    join(&segments, true, |i| corners[i])
}

/// Every segment once, joined through vertices where exactly two meet.
pub fn chains(network: &Network, size: Size, radius: f64) -> Vec<Chain> {
    let scale = Scale::new(network, size);
    let mut touching: Vec<Vec<u32>> = vec![Vec::new(); network.vertices.len()];
    for (index, s) in network.segments.iter().enumerate() {
        for vertex in [s.start, s.end] {
            if let Some(list) = touching.get_mut(vertex as usize) {
                list.push(index as u32);
            }
        }
    }
    let passes = |vertex: u32| touching[vertex as usize].len() == 2;
    let mut used = vec![false; network.segments.len()];
    let mut out = Vec::new();
    // Ends first, so an open run starts at one; what is left are closed loops.
    let starts = |ends: bool| {
        network.segments.iter().enumerate().flat_map(move |(i, s)| [(i as u32, s.start), (i as u32, s.end)]).filter(
            move |(_, vertex)| !ends || !passes(*vertex),
        )
    };
    for (first, from) in starts(true).chain(starts(false)) {
        if used[first as usize] {
            continue;
        }
        let (mut segments, mut corners) = (Vec::new(), Vec::new());
        let (mut edge, mut at) = (first, from);
        loop {
            used[edge as usize] = true;
            let s = network.segments[edge as usize];
            let reverse = s.start != at;
            let Some(seg) = curve(network, &scale, edge, reverse) else { break };
            corners.push(radius_at(network, at, radius));
            segments.push(seg);
            at = if reverse { s.start } else { s.end };
            if !passes(at) {
                break;
            }
            let Some(next) = touching[at as usize].iter().copied().find(|e| !used[*e as usize]) else { break };
            edge = next;
        }
        let closed = at == from && passes(from);
        let path = if closed { drawn(&segments, |i| corners[i]) } else { join(&segments, false, |i| corners[i]) };
        out.push(Chain { path, closed, ends: [from, at] });
    }
    out
}

/// Convert a path. Subpaths that end where they began become closed loops of one region.
pub fn from_path(path: &BezPath, even_odd: bool) -> Network {
    let mut out = Network::default();
    let mut loops: Vec<Vec<u32>> = Vec::new();
    let mut edges: Vec<u32> = Vec::new();
    let mut first = 0;
    let vertex = |out: &mut Network, at: Point| {
        out.vertices.push(Vertex { at, style: 0 });
        out.vertices.len() as u32 - 1
    };
    let mut finish = |out: &mut Network, edges: &mut Vec<u32>, first: u32, closing: bool| {
        let last = out.vertices.len() as u32 - 1;
        let meets = out.vertices[last as usize].at.distance(out.vertices[first as usize].at) < 1e-4;
        if edges.is_empty() || !(closing || meets) {
            edges.clear();
            return;
        }
        if meets && edges.len() > 1 {
            // The final point repeats the first vertex.
            out.segments.last_mut().expect("edges is not empty").end = first;
            out.vertices.pop();
        } else if !meets {
            out.segments.push(Segment { start: last, end: first, ..Segment::default() });
            edges.push(out.segments.len() as u32 - 1);
        }
        loops.push(std::mem::take(edges));
    };
    for element in path.elements() {
        let current = out.vertices.last().map_or(Point::ZERO, |v| v.at);
        let (c1, c2, to) = match *element {
            PathEl::MoveTo(p) => {
                if !edges.is_empty() {
                    finish(&mut out, &mut edges, first, false);
                }
                first = vertex(&mut out, p);
                continue;
            }
            PathEl::ClosePath => {
                if !edges.is_empty() {
                    finish(&mut out, &mut edges, first, true);
                }
                continue;
            }
            PathEl::LineTo(p) => (current, p, p),
            PathEl::QuadTo(c, p) => (current.lerp(c, 2.0 / 3.0), p.lerp(c, 2.0 / 3.0), p),
            PathEl::CurveTo(a, b, p) => (a, b, p),
        };
        let start = out.vertices.len() as u32 - 1;
        let end = vertex(&mut out, to);
        out.segments.push(Segment {
            style: 0,
            start,
            start_handle: (c1 - current).to_point(),
            end,
            end_handle: (c2 - to).to_point(),
        });
        edges.push(out.segments.len() as u32 - 1);
    }
    if !edges.is_empty() {
        finish(&mut out, &mut edges, first, false);
    }
    out.vertices.truncate(used_vertices(&out));
    if !loops.is_empty() {
        out.regions.push(Region { style: 0, even_odd, loops });
    }
    out
}

fn used_vertices(network: &Network) -> usize {
    network.segments.iter().map(|s| s.start.max(s.end) as usize + 1).max().unwrap_or(0)
}

/// Move the network so its box starts at the origin. Returns the offset removed.
pub fn normalize(network: &mut Network) -> Vec2 {
    let bounds = bounds(network);
    let offset = bounds.origin().to_vec2();
    for vertex in &mut network.vertices {
        vertex.at -= offset;
    }
    network.size = bounds.size();
    offset
}

pub fn bounds(network: &Network) -> kurbo::Rect {
    use kurbo::ParamCurveExtrema as _;
    let unit = Scale { x: 1.0, y: 1.0 };
    let edges = (0..network.segments.len() as u32).filter_map(|i| curve(network, &unit, i, false));
    let points = network.vertices.iter().map(|v| kurbo::Rect::from_points(v.at, v.at));
    edges.map(|seg| seg.bounding_box()).chain(points).reduce(|a, b| a.union(b)).unwrap_or(kurbo::Rect::ZERO)
}

/// Recompute the regions: the smallest closed faces of the drawing. Used after an edit that
/// adds, removes or reconnects segments; styles of regions with the same edges survive.
pub fn rebuild_regions(network: &mut Network) {
    let old = std::mem::take(&mut network.regions);
    let faces = faces(network);
    let same = |a: &[u32], b: &[u32]| {
        let (mut a, mut b) = (a.to_vec(), b.to_vec());
        a.sort_unstable();
        b.sort_unstable();
        a == b
    };
    // Regions with holes or several loops stay as long as all their edges still form loops.
    let mut taken = vec![false; faces.len()];
    let mut kept: Vec<Region> = Vec::new();
    for region in old {
        let matches: Option<Vec<usize>> =
            region.loops.iter().map(|l| faces.iter().position(|f| same(f, l))).collect();
        if let Some(found) = matches {
            found.into_iter().for_each(|i| taken[i] = true);
            kept.push(region);
        }
    }
    let fresh = faces.into_iter().zip(taken).filter(|(_, taken)| !taken);
    kept.extend(fresh.map(|(edges, _)| Region { style: 0, even_odd: false, loops: vec![edges] }));
    network.regions = kept;
}

fn faces(network: &Network) -> Vec<Vec<u32>> {
    let unit = Scale { x: 1.0, y: 1.0 };
    let count = network.segments.len();
    // Half-edge 2i runs along segment i, 2i+1 against it.
    let origin = |half: usize| {
        let s = network.segments[half / 2];
        if half.is_multiple_of(2) { s.start } else { s.end }
    };
    let angle = |half: usize| {
        let seg = curve(network, &unit, (half / 2) as u32, half % 2 == 1);
        let direction = seg.map_or(Vec2::ZERO, |seg| {
            let c = seg.to_cubic();
            [c.p1, c.p2, c.p3].iter().map(|p| *p - c.p0).find(|v| v.hypot() > 1e-6).unwrap_or(Vec2::ZERO)
        });
        direction.atan2()
    };
    let mut around: Vec<Vec<(f64, usize)>> = vec![Vec::new(); network.vertices.len()];
    for half in 0..count * 2 {
        around[origin(half) as usize].push((angle(half), half));
    }
    for list in &mut around {
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    let mut place = vec![0; count * 2];
    around.iter().flat_map(|list| list.iter().enumerate()).for_each(|(at, (_, half))| place[*half] = at);
    // At the end of a half-edge, continue with the neighbour clockwise of its twin.
    let next = |half: usize| {
        let twin = half ^ 1;
        let list = &around[origin(twin) as usize];
        list[(place[twin] + list.len() - 1) % list.len()].1
    };
    let mut seen = vec![false; count * 2];
    let mut out = Vec::new();
    for start in 0..count * 2 {
        if seen[start] {
            continue;
        }
        let (mut walk, mut half) = (Vec::new(), start);
        while !seen[half] {
            seen[half] = true;
            walk.push(half);
            half = next(half);
        }
        // Dead ends are walked both ways; a face with one is not a clean loop.
        let mut sorted = walk.clone();
        sorted.sort_unstable();
        let clean = walk.iter().all(|h| sorted.binary_search(&(h ^ 1)).is_err());
        let area: f64 = walk
            .iter()
            .filter_map(|h| curve(network, &unit, (*h / 2) as u32, h % 2 == 1))
            .map(|seg| kurbo::ParamCurveArea::signed_area(&seg))
            .sum();
        // The outside is walked the other way around.
        if clean && area > 1e-9 {
            out.push(walk.into_iter().map(|h| (h / 2) as u32).collect());
        }
    }
    out
}

/// Split a segment at `t`, returning the new vertex.
pub fn split(network: &mut Network, index: u32, t: f64) -> Option<u32> {
    use kurbo::ParamCurve as _;
    let unit = Scale { x: 1.0, y: 1.0 };
    let seg = curve(network, &unit, index, false)?;
    let middle = seg.eval(t);
    network.vertices.push(Vertex { at: middle, style: 0 });
    let vertex = network.vertices.len() as u32 - 1;
    let old = network.segments[index as usize];
    let straight = matches!(seg, PathSeg::Line(_));
    let handles = |part: PathSeg| {
        let c = part.to_cubic();
        if straight { (Point::ZERO, Point::ZERO) } else { ((c.p1 - c.p0).to_point(), (c.p2 - c.p3).to_point()) }
    };
    let (a, b) = (handles(seg.subsegment(0.0..t)), handles(seg.subsegment(t..1.0)));
    network.segments[index as usize] =
        Segment { end: vertex, start_handle: a.0, end_handle: a.1, ..old };
    network.segments.push(Segment { start: vertex, end: old.end, start_handle: b.0, end_handle: b.1, ..old });
    let added = network.segments.len() as u32 - 1;
    for edges in network.regions.iter_mut().flat_map(|r| &mut r.loops) {
        let Some(at) = edges.iter().position(|e| *e == index) else { continue };
        // Keep the walk connected whichever way it runs through the segment.
        let before = edges[(at + edges.len() - 1) % edges.len()];
        let previous = network.segments[before as usize];
        let forward = edges.len() == 1 || previous.start == old.start || previous.end == old.start;
        edges.insert(if forward { at + 1 } else { at }, added);
    }
    Some(vertex)
}

/// Remove a vertex, joining its two neighbours when it had exactly two.
pub fn remove_vertex(network: &mut Network, vertex: u32) {
    let touching: Vec<usize> = (0..network.segments.len())
        .filter(|i| network.segments[*i].start == vertex || network.segments[*i].end == vertex)
        .collect();
    let far = |s: &Segment| if s.start == vertex { (s.end, s.end_handle) } else { (s.start, s.start_handle) };
    let joined = match touching[..] {
        [a, b] => {
            let (start, end) = (far(&network.segments[a]), far(&network.segments[b]));
            (start.0 != end.0).then_some(Segment {
                style: network.segments[a].style,
                start: start.0,
                start_handle: start.1,
                end: end.0,
                end_handle: end.1,
            })
        }
        _ => None,
    };
    let shift = |v: u32| if v > vertex { v - 1 } else { v };
    let mut segments: Vec<Segment> =
        network.segments.iter().copied().enumerate().filter(|(i, _)| !touching.contains(i)).map(|(_, s)| s).collect();
    segments.extend(joined);
    for s in &mut segments {
        s.start = shift(s.start);
        s.end = shift(s.end);
    }
    network.segments = segments;
    network.vertices.remove(vertex as usize);
    network.regions.clear();
    rebuild_regions(network);
}

/// The drawing as one path with every segment, for hit tests and outlines.
pub fn all_edges(network: &Network, size: Size, radius: f64) -> BezPath {
    let mut path = BezPath::new();
    for chain in chains(network, size, radius) {
        path.extend(chain.path);
    }
    path
}

pub fn transform(network: &mut Network, affine: Affine) {
    let linear = affine.with_translation(Vec2::ZERO);
    for v in &mut network.vertices {
        v.at = affine * v.at;
    }
    for s in &mut network.segments {
        s.start_handle = linear * s.start_handle;
        s.end_handle = linear * s.end_handle;
    }
}
