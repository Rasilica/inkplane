//! Raster image to filled Bézier shapes.

mod boundary;
mod fit;
mod quant;
mod regions;
#[cfg(test)]
mod tests;

use kurbo::{Affine, BezPath};

const MAX_SIDE: usize = 1024;
/// Label of pixels that are (almost) fully transparent.
const EMPTY: u32 = u32::MAX;

#[derive(Debug, Clone)]
pub struct Options {
    /// Colors to keep, from 2 to 64.
    pub colors: usize,
    /// 0 keeps every speck, 1 only what is big. Areas below this share are merged into a neighbour.
    pub simplify: f64,
    /// 0 keeps corners, 1 rounds everything.
    pub smooth: f64,
    /// Leave out the color that fills most of the border.
    pub drop_background: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { colors: 12, simplify: 0.1, smooth: 0.5, drop_background: false }
    }
}

/// Listed back to front.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub color: [u8; 4],
    pub path: BezPath,
}

pub fn trace(rgba: &[u8], width: usize, height: usize, options: &Options) -> Result<Vec<Shape>, String> {
    validate(rgba, width, height, options)?;
    let long = width.max(height);
    let (w, h) = if long <= MAX_SIDE {
        (width, height)
    } else {
        let fit = |side: usize| (side * MAX_SIDE + long / 2) / long;
        (fit(width).max(1), fit(height).max(1))
    };
    let pixels = shrink(rgba, (width, height), (w, h));
    let (mut labels, palette) = quant::quantize(&pixels, w, h, options.colors);
    let min_area = (options.simplify.powi(3) * 0.02 * (w * h) as f64) as usize;
    let mut map = regions::regions(&labels, w, h, min_area);
    if options.drop_background
        && let Some(background) = border_color(&labels_of(&map), w, h)
    {
        labels = labels_of(&map);
        labels.iter_mut().filter(|l| **l == background).for_each(|l| *l = EMPTY);
        map = regions::regions(&labels, w, h, 0);
    }
    let scale = Affine::scale_non_uniform(width as f64 / w as f64, height as f64 / h as f64);
    let mixed: Vec<[f32; 4]> = pixels.iter().map(quant::premultiplied).collect();
    let mut shapes = boundary::shapes(&map, &palette, &mixed, options.smooth);
    shapes.iter_mut().for_each(|s| s.path.apply_affine(scale));
    Ok(shapes)
}

fn validate(rgba: &[u8], width: usize, height: usize, options: &Options) -> Result<(), String> {
    let expected = width.checked_mul(height).and_then(|n| n.checked_mul(4));
    if width == 0 || height == 0 || expected != Some(rgba.len()) {
        return Err(format!("image size {width}x{height} does not match {} bytes", rgba.len()));
    }
    if !(2..=64).contains(&options.colors) {
        return Err("colors must be from 2 to 64".into());
    }
    let unit = 0.0..=1.0;
    if !unit.contains(&options.simplify) || !unit.contains(&options.smooth) {
        return Err("simplify and smooth must be from 0 to 1".into());
    }
    Ok(())
}

/// Area average with premultiplied alpha.
fn shrink(rgba: &[u8], from: (usize, usize), to: (usize, usize)) -> Vec<[u8; 4]> {
    if from == to {
        return rgba.as_chunks::<4>().0.to_vec();
    }
    let span = |i: usize, src: usize, dst: usize| {
        let start = i * src / dst;
        start..((i + 1) * src / dst).max(start + 1)
    };
    let mut out = Vec::with_capacity(to.0 * to.1);
    for y in 0..to.1 {
        for x in 0..to.0 {
            let (mut sum, mut count) = ([0u64; 4], 0u64);
            for sy in span(y, from.1, to.1) {
                for sx in span(x, from.0, to.0) {
                    let p = &rgba[(sy * from.0 + sx) * 4..][..4];
                    let a = p[3] as u64;
                    (0..3).for_each(|c| sum[c] += p[c] as u64 * a);
                    sum[3] += a;
                    count += 1;
                }
            }
            let color = |c: usize| ((sum[c] + sum[3] / 2) / sum[3].max(1)) as u8;
            out.push([color(0), color(1), color(2), ((sum[3] + count / 2) / count) as u8]);
        }
    }
    out
}

fn labels_of(map: &regions::Regions) -> Vec<u32> {
    map.ids.iter().map(|&id| map.label[id as usize]).collect()
}

/// The most common label along the border, unless the border is mostly empty.
fn border_color(labels: &[u32], w: usize, h: usize) -> Option<u32> {
    let mut count = std::collections::BTreeMap::new();
    let border = (0..w)
        .flat_map(|x| [x, (h - 1) * w + x])
        .chain((0..h).flat_map(|y| [y * w, y * w + w - 1]));
    border.for_each(|i| *count.entry(labels[i]).or_insert(0usize) += 1);
    let best = count.into_iter().max_by_key(|&(_, n)| n)?.0;
    (best != EMPTY).then_some(best)
}
