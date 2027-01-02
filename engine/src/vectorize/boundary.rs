//! Outlines of regions, each reaching a little below the ones in front of it.

use super::regions::Regions;
use super::{EMPTY, Shape, fit, quant::premultiplied};
use kurbo::{Affine, BezPath, PathEl, Point, Vec2};

/// Directions on the pixel corner lattice: east, south, west, north.
const STEP: [(isize, isize); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
const OUTSIDE: usize = usize::MAX;
/// The region of a mask that is drawn.
const DRAWN: usize = 1;

struct Chain {
    from: usize,
    to: usize,
    first: usize,
    last: usize,
    right: usize,
    left: usize,
    curve: BezPath,
}

struct Lattice<'a> {
    map: &'a Regions,
    /// How far the edge between two pixels really is from the first one, by what their colors are.
    shift: &'a dyn Fn([isize; 2], [isize; 2]) -> f64,
}

impl Lattice<'_> {
    fn pixel(&self, x: isize, y: isize) -> usize {
        let (w, h) = (self.map.width as isize, self.map.height as isize);
        if x < 0 || y < 0 || x >= w || y >= h { OUTSIDE } else { self.map.ids[(y * w + x) as usize] as usize }
    }
    fn xy(&self, v: usize) -> (isize, isize) {
        let row = self.map.width + 1;
        ((v % row) as isize, (v / row) as isize)
    }
    fn next(&self, v: usize, d: usize) -> usize {
        let (x, y) = self.xy(v);
        ((y + STEP[d].1) * (self.map.width as isize + 1) + x + STEP[d].0) as usize
    }
    /// Pixels on the right and left of the unit edge leaving `v` towards `d`.
    fn pixels(&self, v: usize, d: usize) -> ([isize; 2], [isize; 2]) {
        let (x, y) = self.xy(v);
        let [se, sw, nw, ne] = [[x, y], [x - 1, y], [x - 1, y - 1], [x, y - 1]];
        [(se, ne), (sw, se), (nw, sw), (ne, nw)][d]
    }
    /// Regions there.
    fn sides(&self, v: usize, d: usize) -> (usize, usize) {
        let (r, l) = self.pixels(v, d);
        (self.pixel(r[0], r[1]), self.pixel(l[0], l[1]))
    }
    /// Where the edge really is, from where the lattice has it.
    fn moved(&self, v: usize, d: usize) -> Vec2 {
        let (r, l) = self.pixels(v, d);
        let by = match self.sides(v, d) {
            (DRAWN, _) => (self.shift)(r, l),
            (_, DRAWN) => -(self.shift)(l, r),
            _ => 0.0,
        };
        Vec2::new(STEP[d].1 as f64, -STEP[d].0 as f64) * by
    }
    fn is_edge(&self, v: usize, d: usize) -> bool {
        let (r, l) = self.sides(v, d);
        r != l
    }
    fn is_junction(&self, v: usize) -> bool {
        (0..4).filter(|&d| self.is_edge(v, d)).count() > 2
    }
}

fn walk(grid: &Lattice, used: &mut [u8], smooth: f64, start: usize, dir: usize) -> Chain {
    let (mut v, mut d) = (start, dir);
    let (mut points, mut shifts) = (vec![start], Vec::new());
    let (right, left) = grid.sides(start, dir);
    loop {
        used[v] |= 1 << d;
        shifts.push(grid.moved(v, d));
        v = grid.next(v, d);
        used[v] |= 1 << ((d + 2) % 4);
        points.push(v);
        if v == start || grid.is_junction(v) {
            break;
        }
        d = (0..4).find(|&n| n != (d + 2) % 4 && grid.is_edge(v, n)).unwrap_or(d);
    }
    let closed = v == start && !grid.is_junction(start);
    let lattice: Vec<Point> = points.iter().map(|&p| grid.xy(p)).map(|(x, y)| Point::new(x as f64, y as f64)).collect();
    Chain { from: start, to: v, first: dir, last: d, right, left, curve: fit::fit(&lattice, &shifts, closed, smooth) }
}

fn chains(grid: &Lattice, smooth: f64) -> Vec<Chain> {
    let total = (grid.map.width + 1) * (grid.map.height + 1);
    let mut used = vec![0u8; total];
    let mut out = Vec::new();
    // Junction chains first, so that what is left over is a closed loop.
    for junctions in [true, false] {
        for v in 0..total {
            if junctions && !grid.is_junction(v) {
                continue;
            }
            for d in 0..4 {
                if used[v] & (1 << d) == 0 && grid.is_edge(v, d) {
                    out.push(walk(grid, &mut used, smooth, v, d));
                }
            }
        }
    }
    out
}

/// Append `curve` (or its reverse) without its starting move.
fn append(path: &mut BezPath, curve: &BezPath, reverse: bool) {
    let curve = if reverse { curve.reverse_subpaths() } else { curve.clone() };
    let skip = usize::from(!path.elements().is_empty() && !matches!(path.elements().last(), Some(PathEl::ClosePath)));
    curve.elements().iter().skip(skip).for_each(|&el| path.push(el));
}

/// Link the chains around one region, keeping it on the right.
fn rings(all: &[Chain], mine: &[(usize, bool)]) -> Vec<BezPath> {
    let ends = |&(i, rev): &(usize, bool)| {
        let c = &all[i];
        if rev { (c.to, c.from, (c.last + 2) % 4, (c.first + 2) % 4) } else { (c.from, c.to, c.first, c.last) }
    };
    let mut starts = rustc_hash::FxHashMap::<usize, Vec<usize>>::default();
    mine.iter().enumerate().for_each(|(n, e)| starts.entry(ends(e).0).or_default().push(n));
    let mut out = Vec::new();
    let mut done = vec![false; mine.len()];
    for seed in 0..mine.len() {
        let (mut at, mut path) = (seed, BezPath::new());
        while !done[at] {
            done[at] = true;
            let (i, rev) = mine[at];
            let (chain, (_, to, _, last)) = (&all[i], ends(&mine[at]));
            append(&mut path, &chain.curve, rev);
            // Turn right first so that diagonal neighbours stay separate.
            let turn = |n: &usize| (ends(&mine[*n]).2 + 4 - last + 1) % 4;
            let next = starts.get(&to).into_iter().flatten().copied().filter(|&n| !done[n] || n == seed);
            let Some(n) = next.max_by_key(turn) else { break };
            at = n;
        }
        if !path.elements().is_empty() {
            path.close_path();
            out.push(path);
        }
    }
    out
}

/// How far a shape reaches below the ones in front of it, so that nothing shows between them.
const BELOW: isize = 2;

/// Box of the pixels of a region: left, top, and one past the right and bottom.
type Bounds = [usize; 4];

fn bounds(map: &Regions) -> Vec<Bounds> {
    let mut out = vec![[usize::MAX, usize::MAX, 0, 0]; map.label.len()];
    for (i, &id) in map.ids.iter().enumerate() {
        let (x, y, b) = (i % map.width, i / map.width, &mut out[id as usize]);
        *b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
    }
    out
}

/// The regions to draw from back to front. One that encloses another has the larger box.
fn order(map: &Regions, boxes: &[Bounds]) -> Vec<usize> {
    let size = |r: usize| ((boxes[r][2] - boxes[r][0]) * (boxes[r][3] - boxes[r][1]), map.area[r]);
    let mut out: Vec<usize> = (0..map.label.len()).filter(|r| map.label[*r] != EMPTY).collect();
    out.sort_by_key(|r| (std::cmp::Reverse(size(*r)), *r));
    out
}

/// What of a region is drawn: its pixels, those it has below others, and holes that something
/// opaque fills. The mask has a rim around the box of the region.
struct Mask {
    /// Where the first pixel of the mask is in the picture.
    at: [isize; 2],
    map: Regions,
}

const RIM: usize = BELOW as usize + 1;

fn mask(map: &Regions, region: usize, bounds: Bounds, rank: &[usize], clear: &[bool]) -> Mask {
    let (width, height) = (bounds[2] - bounds[0] + 2 * RIM, bounds[3] - bounds[1] + 2 * RIM);
    let at = [bounds[0] as isize - RIM as isize, bounds[1] as isize - RIM as isize];
    let owner = |x: isize, y: isize| {
        let inside = x >= 0 && y >= 0 && x < map.width as isize && y < map.height as isize;
        inside.then(|| map.ids[y as usize * map.width + x as usize] as usize)
    };
    // Beside the picture is a region of its own, so that outlines keep exactly to its edges.
    let beside = |i: usize| u32::from(owner(at[0] + (i % width) as isize, at[1] + (i / width) as isize).is_none()) * 2;
    let mut ids: Vec<u32> = (0..width * height).map(beside).collect();
    for y in bounds[1]..bounds[3] {
        for x in (bounds[0]..bounds[2]).filter(|x| map.ids[y * map.width + x] as usize == region) {
            let (x, y) = (x as isize, y as isize);
            for (dx, dy) in (-BELOW..=BELOW).flat_map(|dy| (-BELOW..=BELOW).map(move |dx| (dx, dy))) {
                let is_drawn = owner(x + dx, y + dy).is_some_and(|o| o == region || rank[o] > rank[region] && !clear[o]);
                if is_drawn {
                    ids[(y + dy - at[1]) as usize * width + (x + dx - at[0]) as usize] = 1;
                }
            }
        }
    }
    let is_clear = |i: usize| owner(at[0] + (i % width) as isize, at[1] + (i / width) as isize).is_none_or(|o| clear[o]);
    fill_holes(&mut ids, width, is_clear);
    Mask { at, map: Regions { width, height, ids, label: vec![EMPTY, 0, EMPTY], area: Vec::new() } }
}

/// Fill what is enclosed, unless it lets something show through.
fn fill_holes(ids: &mut [u32], width: usize, is_clear: impl Fn(usize) -> bool) {
    let mut seen: Vec<bool> = ids.iter().map(|id| *id == 1).collect();
    let height = ids.len() / width;
    for start in 0..ids.len() {
        if std::mem::replace(&mut seen[start], true) {
            continue;
        }
        let (mut part, mut next, mut is_open) = (vec![start], 0, false);
        while let Some(&i) = part.get(next) {
            next += 1;
            let (x, y) = (i % width, i / width);
            is_open |= x == 0 || y == 0 || x + 1 == width || y + 1 == height || is_clear(i);
            // The rim is never drawn, so a step past an end of the grid cannot come from inside.
            let near = [(x > 0, i.wrapping_sub(1)), (x + 1 < width, i + 1), (y > 0, i.wrapping_sub(width)), (y + 1 < height, i + width)];
            part.extend(near.into_iter().filter(|(inside, j)| *inside && !std::mem::replace(&mut seen[*j], true)).map(|(_, j)| j));
        }
        if !is_open {
            part.into_iter().for_each(|i| ids[i] = 1);
        }
    }
}

fn outline(mask: &Mask, smooth: f64, shift: &dyn Fn([isize; 2], [isize; 2]) -> f64) -> BezPath {
    let from = |p: [isize; 2]| [p[0] + mask.at[0], p[1] + mask.at[1]];
    let all = chains(&Lattice { map: &mask.map, shift: &|a, b| shift(from(a), from(b)) }, smooth);
    let sides = |(i, c): (usize, &Chain)| [(c.right, (i, false)), (c.left, (i, true))];
    let mine: Vec<(usize, bool)> = all.iter().enumerate().flat_map(sides).filter(|(region, _)| *region == DRAWN).map(|(_, side)| side).collect();
    let mut path: BezPath = rings(&all, &mine).into_iter().flatten().collect();
    path.apply_affine(Affine::translate((mask.at[0] as f64, mask.at[1] as f64)));
    path
}

/// How much of a pixel has the color `to` instead of `from`.
fn share(p: &[f32; 4], from: &[f32; 4], to: &[f32; 4]) -> f64 {
    let (mut along, mut length) = (0.0, 0.0);
    for c in 0..4 {
        along += (p[c] - from[c]) * (to[c] - from[c]);
        length += (to[c] - from[c]) * (to[c] - from[c]);
    }
    if length > 0.0 { f64::from((along / length).clamp(0.0, 1.0)) } else { 0.5 }
}

/// `mixed` are the pixels with their colors multiplied by the opacity.
pub(super) fn shapes(map: &Regions, palette: &[[u8; 4]], mixed: &[[f32; 4]], smooth: f64) -> Vec<Shape> {
    let boxes = bounds(map);
    let order = order(map, &boxes);
    let mut rank = vec![0; map.label.len()];
    order.iter().enumerate().for_each(|(at, region)| rank[*region] = at + 1);
    let clear: Vec<bool> = map.label.iter().map(|&l| l == EMPTY || palette[l as usize][3] < 255).collect();
    let color = |region: usize| palette.get(map.label[region] as usize).map_or([0.0; 4], premultiplied);
    let colors: Vec<[f32; 4]> = (0..map.label.len()).map(color).collect();
    let shape = |region: usize| {
        let index = |[x, y]: [isize; 2]| {
            let inside = x >= 0 && y >= 0 && x < map.width as isize && y < map.height as isize;
            inside.then(|| y as usize * map.width + x as usize)
        };
        let shift = |own: [isize; 2], other: [isize; 2]| {
            let Some((own, other)) = index(own).zip(index(other)).filter(|(own, _)| map.ids[*own] as usize == region) else { return 0.0 };
            let beyond = &colors[map.ids[other] as usize];
            (1.0 - share(&mixed[other], &colors[region], beyond) - share(&mixed[own], &colors[region], beyond)).clamp(-0.5, 0.5)
        };
        Shape { color: palette[map.label[region] as usize], path: outline(&mask(map, region, boxes[region], &rank, &clear), smooth, &shift) }
    };
    order.into_iter().map(shape).collect()
}
