//! Palette reduction: median cut in Oklab and k-means. Even areas give the colors, and thin parts
//! those that are missing then. Pixels between two others are only the smoothed edge.

use super::EMPTY;
use rustc_hash::FxHashMap;

const CLEAR: u8 = 16;
const SOLID: u8 = 236;
const KMEANS_ROUNDS: usize = 6;
/// How different (RGBA units) two pixels are for what is between them to be an edge.
const STEP: f32 = 28.0;
/// How far a mix of two pixels may lie from the line between them.
const BLEND_TOLERANCE: f32 = 16.0;
/// How far from an edge pixel its colors are looked for.
const REACH: usize = 2;
/// Difference of a channel up to which two pixels make an even area.
const EVEN: u8 = 6;
/// Distances in Oklab: colors nearer than this are one, and those further are missing in a palette.
const SAME: f32 = 0.02;
const MISSING: f32 = 0.12;

#[derive(Clone, Copy)]
struct Bin {
    lab: [f32; 4],
    sum: [u64; 4],
    count: u64,
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Empty,
    Even,
    /// Neither an edge nor part of an area: a thin line, or noise.
    Thin,
    Edge,
}

/// Returns one label per pixel and the color of each label.
pub(super) fn quantize(pixels: &[[u8; 4]], w: usize, h: usize, colors: usize) -> (Vec<u32>, Vec<[u8; 4]>) {
    // What is almost opaque is so.
    let solid = |p: &[u8; 4]| if p[3] < SOLID { *p } else { [p[0], p[1], p[2], 255] };
    let pixels = &pixels.iter().map(solid).collect::<Vec<_>>()[..];
    let mixed: Vec<[f32; 4]> = pixels.iter().map(premultiplied).collect();
    let part = |i: usize| match i {
        _ if pixels[i][3] < CLEAR => Part::Empty,
        _ if is_rim(pixels, i, w, h) => Part::Edge,
        _ if is_even(pixels, i, w, h) => Part::Even,
        _ if is_edge(&mixed, i, w, h) => Part::Edge,
        _ => Part::Thin,
    };
    let parts: Vec<Part> = (0..pixels.len()).map(part).collect();
    let of = |wanted: Part| pixels.iter().zip(&parts).filter(move |(_, p)| **p == wanted).map(|(p, _)| *p);
    let even = histogram(of(Part::Even));
    let thin = histogram(of(Part::Thin));
    let missing = |palette: &[[u8; 4]]| -> Vec<Bin> {
        let known: Vec<[f32; 4]> = palette.iter().map(|c| oklab(*c)).collect();
        thin.iter().filter(|b| known.iter().all(|c| distance(c, &b.lab) > MISSING * MISSING)).copied().collect()
    };
    let mut palette = palette(&even, colors);
    let mut rest = missing(&palette);
    if !rest.is_empty() && palette.len() == colors {
        palette = self::palette(&even, colors - colors / 4);
        rest = missing(&palette);
    }
    palette.extend(self::palette(&rest, colors - palette.len()));
    if palette.is_empty() {
        palette = self::palette(&histogram(of(Part::Edge)), colors);
    }
    let known: Vec<[f32; 4]> = palette.iter().map(|c| oklab(*c)).collect();
    let mut nearest = FxHashMap::default();
    let mut label = |p: [u8; 4]| *nearest.entry(key(&p)).or_insert_with(|| closest(&oklab(p), &known) as u32);
    let settled: Vec<u32> = (0..pixels.len()).map(|i| if matches!(parts[i], Part::Even | Part::Thin) { label(pixels[i]) } else { EMPTY }).collect();
    let targets: Vec<[f32; 4]> = palette.iter().map(premultiplied).collect();
    let resolve = |i: usize| match parts[i] {
        Part::Edge => side(&mixed[i], &targets, window(i, w, h).filter(|j| parts[*j] != Part::Edge).map(|j| settled[j])),
        _ => settled[i],
    };
    ((0..pixels.len()).map(resolve).collect(), palette)
}

/// At most `most` colors for what is in the bins.
fn palette(bins: &[Bin], most: usize) -> Vec<[u8; 4]> {
    if bins.is_empty() || most == 0 {
        return Vec::new();
    }
    let assign = if bins.len() <= most { (0..bins.len() as u32).collect() } else { cluster(bins, most) };
    let mut found: Vec<([u8; 4], u64)> = palette_of(bins, &assign).into_iter().filter(|(_, n)| *n > 0).collect();
    found.sort_by_key(|(color, n)| (std::cmp::Reverse(*n), *color));
    let mut out: Vec<[u8; 4]> = Vec::new();
    for (color, _) in found {
        if out.iter().all(|c| distance(&oklab(*c), &oklab(color)) > SAME * SAME) {
            out.push(color);
        }
    }
    out
}

fn is_even(pixels: &[[u8; 4]], i: usize, w: usize, h: usize) -> bool {
    let (x, y) = (i % w, i / w);
    let around = (y.saturating_sub(1)..(y + 2).min(h)).flat_map(|y| (x.saturating_sub(1)..(x + 2).min(w)).map(move |x| y * w + x));
    let is_same = |j: usize| (0..4).all(|c| pixels[i][c].abs_diff(pixels[j][c]) <= EVEN);
    let (same, all) = around.fold((0, 0), |(same, all), j| (same + usize::from(is_same(j)), all + 1));
    // The pixel itself is among them.
    same * 2 > all
}

fn closest(p: &[f32; 4], list: &[[f32; 4]]) -> usize {
    (0..list.len()).min_by(|a, b| distance(&list[*a], p).total_cmp(&distance(&list[*b], p))).unwrap_or(0)
}

/// The color a pixel at an edge belongs to: one of those around it, or else any.
fn side(p: &[f32; 4], targets: &[[f32; 4]], around: impl Iterator<Item = u32>) -> u32 {
    let gap = |label: u32| distance(p, targets.get(label as usize).unwrap_or(&[0.0; 4]));
    let pick = |a: u32, b: u32| if gap(b) < gap(a) { b } else { a };
    around.reduce(pick).or_else(|| (0..targets.len() as u32).chain([EMPTY]).reduce(pick)).unwrap_or(EMPTY)
}

pub(super) fn premultiplied(p: &[u8; 4]) -> [f32; 4] {
    let alpha = f32::from(p[3]) / 255.0;
    [f32::from(p[0]) * alpha, f32::from(p[1]) * alpha, f32::from(p[2]) * alpha, f32::from(p[3])]
}

/// Whether a pixel is a mix of those on both sides of it, as smoothed edges are.
fn is_edge(pixels: &[[f32; 4]], i: usize, w: usize, h: usize) -> bool {
    let (x, y) = (i % w, i / w);
    let across = (x > 0 && x + 1 < w).then(|| (i - 1, i + 1));
    let down = (y > 0 && y + 1 < h).then(|| (i - w, i + w));
    across.into_iter().chain(down).any(|(a, b)| {
        let (from, to, p) = (&pixels[a], &pixels[b], &pixels[i]);
        let length = distance(from, to);
        if length < STEP * STEP {
            return false;
        }
        let t = (0..4).map(|c| (p[c] - from[c]) * (to[c] - from[c])).sum::<f32>() / length;
        let off: f32 = (0..4).map(|c| (p[c] - from[c] - t * (to[c] - from[c])).powi(2)).sum();
        (0.04..0.96).contains(&t) && off <= BLEND_TOLERANCE * BLEND_TOLERANCE
    })
}

/// Whether a pixel is partly transparent beside what is empty.
fn is_rim(pixels: &[[u8; 4]], i: usize, w: usize, h: usize) -> bool {
    pixels[i][3] < SOLID && window(i, w, h).any(|j| pixels[j][3] < CLEAR)
}

fn window(i: usize, w: usize, h: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (i % w, i / w);
    let rows = y.saturating_sub(REACH)..(y + REACH + 1).min(h);
    rows.flat_map(move |y| (x.saturating_sub(REACH)..(x + REACH + 1).min(w)).map(move |x| y * w + x))
}

fn key(p: &[u8; 4]) -> [u8; 4] {
    p.map(|v| v & 0xfc)
}

fn histogram(pixels: impl Iterator<Item = [u8; 4]>) -> Vec<Bin> {
    let mut index = FxHashMap::default();
    let mut bins: Vec<Bin> = Vec::new();
    for p in pixels {
        let at = *index.entry(key(&p)).or_insert_with(|| {
            bins.push(Bin { lab: [0.0; 4], sum: [0; 4], count: 0 });
            bins.len() - 1
        });
        let bin = &mut bins[at];
        (0..4).for_each(|c| bin.sum[c] += u64::from(p[c]));
        bin.count += 1;
    }
    for bin in &mut bins {
        bin.lab = oklab(mean(&bin.sum, bin.count));
    }
    bins
}

fn mean(sum: &[u64; 4], count: u64) -> [u8; 4] {
    sum.map(|s| ((s + count / 2) / count.max(1)) as u8)
}

fn oklab(p: [u8; 4]) -> [f32; 4] {
    let linear = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let [r, g, b] = [linear(p[0]), linear(p[1]), linear(p[2])];
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        p[3] as f32 / 255.0,
    ]
}

fn distance(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    (0..4).map(|c| (a[c] - b[c]) * (a[c] - b[c])).sum()
}

fn cluster(bins: &[Bin], colors: usize) -> Vec<u32> {
    let mut centers = median_cut(bins, colors);
    let mut assign = vec![0u32; bins.len()];
    for _ in 0..KMEANS_ROUNDS {
        for (slot, bin) in assign.iter_mut().zip(bins) {
            *slot = closest(&bin.lab, &centers) as u32;
        }
        let mut sums = vec![([0f64; 4], 0f64); centers.len()];
        for (&at, bin) in assign.iter().zip(bins) {
            let (sum, n) = &mut sums[at as usize];
            (0..4).for_each(|c| sum[c] += bin.lab[c] as f64 * bin.count as f64);
            *n += bin.count as f64;
        }
        for (center, (sum, n)) in centers.iter_mut().zip(sums) {
            if n > 0.0 {
                *center = sum.map(|s| (s / n) as f32);
            }
        }
    }
    assign
}

fn median_cut(bins: &[Bin], colors: usize) -> Vec<[f32; 4]> {
    let widest = |set: &[usize]| {
        let range = |c: usize| {
            let values = set.iter().map(|&i| bins[i].lab[c]);
            let (lo, hi) = values.fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(v), h.max(v)));
            hi - lo
        };
        (0..4).map(|c| (range(c), c)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, 0))
    };
    let mut boxes = vec![(widest(&(0..bins.len()).collect::<Vec<_>>()), (0..bins.len()).collect::<Vec<_>>())];
    while boxes.len() < colors {
        let weight = |b: &((f32, usize), Vec<usize>)| {
            let n: u64 = b.1.iter().map(|&i| bins[i].count).sum();
            if b.1.len() < 2 { -1.0 } else { b.0.0 as f64 * (n as f64).sqrt() }
        };
        let Some(at) = (0..boxes.len()).max_by(|&a, &b| weight(&boxes[a]).total_cmp(&weight(&boxes[b]))) else { break };
        if boxes[at].1.len() < 2 {
            break;
        }
        let ((_, axis), mut set) = boxes.swap_remove(at);
        set.sort_by(|&a, &b| bins[a].lab[axis].total_cmp(&bins[b].lab[axis]));
        let half: u64 = set.iter().map(|&i| bins[i].count).sum::<u64>() / 2;
        let mut seen = 0;
        let cut = set.iter().position(|&i| {
            seen += bins[i].count;
            seen > half
        });
        let upper = set.split_off(cut.unwrap_or(1).clamp(1, set.len() - 1));
        boxes.push((widest(&set), set));
        boxes.push((widest(&upper), upper));
    }
    boxes
        .iter()
        .map(|(_, set)| {
            let n: f32 = set.iter().map(|&i| bins[i].count as f32).sum();
            std::array::from_fn(|c| set.iter().map(|&i| bins[i].lab[c] * bins[i].count as f32).sum::<f32>() / n.max(1.0))
        })
        .collect()
}

/// Mean source color (alpha included) of each cluster, and how many pixels have it.
fn palette_of(bins: &[Bin], assign: &[u32]) -> Vec<([u8; 4], u64)> {
    let size = assign.iter().max().map_or(0, |&m| m as usize + 1);
    let mut sums = vec![([0u64; 4], 0u64); size];
    for (&at, bin) in assign.iter().zip(bins) {
        let (sum, n) = &mut sums[at as usize];
        (0..4).for_each(|c| sum[c] += bin.sum[c]);
        *n += bin.count;
    }
    sums.iter().map(|(sum, n)| (mean(sum, *n), *n)).collect()
}
