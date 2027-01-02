//! Grain and texture. Figma describes both with the turbulence of SVG filters, so the same
//! function makes them here: fractal noise of three octaves in the layer's own coordinates.

use super::pixels::Buffer;
use crate::node::{Grain, NoiseKind, Rgba};
use kurbo::{Affine, Point};
use std::sync::LazyLock;

/// Directions of the cells of a lattice, x and y apart, for `N` channels at once.
type Slopes<const N: usize> = [[[f32; N]; 2]; CELLS];

const CELLS: usize = 256;
const OCTAVES: usize = 3;
/// Samples along each side of a pixel. Three look as smooth as what Figma draws; where a pixel is
/// only a small part of a grain two are enough.
const SAMPLES: usize = 3;
const FEWER_SAMPLES: usize = 2;
const LARGE_GRAIN: f32 = 6.0;

/// Lattice of `feTurbulence` for the seed 0, which the SVG standard spells out.
struct Lattice {
    order: [u8; CELLS],
    color: Slopes<3>,
    alpha: Slopes<1>,
    /// How bright the color is. The noise is linear in its slopes, so they are mixed beforehand.
    light: Slopes<1>,
}

static LATTICE: LazyLock<Lattice> = LazyLock::new(|| {
    let mut seed = 1_i64;
    let mut random = || {
        seed = 16807 * (seed % 127_773) - 2836 * (seed / 127_773);
        if seed <= 0 {
            seed += 2_147_483_647;
        }
        seed
    };
    let mut channel = || -> Slopes<1> {
        std::array::from_fn(|_| {
            let [x, y] = [random(), random()].map(|v| (v % 512 - 256) as f32 / 256.0);
            let length = x.hypot(y).max(f32::EPSILON);
            [[x / length], [y / length]]
        })
    };
    let [r, g, b, alpha] = std::array::from_fn(|_| channel());
    let color: Slopes<3> = std::array::from_fn(|i| [0, 1].map(|axis| [r[i][axis][0], g[i][axis][0], b[i][axis][0]]));
    let light = color.map(|cell| cell.map(|[r, g, b]| [0.2126 * r + 0.7152 * g + 0.0722 * b]));
    let mut order = std::array::from_fn(|i| i as u8);
    for i in (1..CELLS).rev() {
        order.swap(i, (random() % CELLS as i64) as usize);
    }
    Lattice { order, color, alpha, light }
});

impl Lattice {
    /// Smooth noise around zero, one value for each channel.
    fn octave<const N: usize>(&self, slopes: &Slopes<N>, x: f32, y: f32) -> [f32; N] {
        let (fx, fy) = (x.floor(), y.floor());
        let (rx, ry) = (x - fx, y - fy);
        let (cx, cy) = (fx as i32, fy as i32);
        let ease = |t: f32| t * t * (3.0 - 2.0 * t);
        let (sx, sy) = (ease(rx), ease(ry));
        let at = |i: i32| usize::from(self.order[(i & 255) as usize]);
        let (left, right) = (at(cx) as i32 + cy, at(cx + 1) as i32 + cy);
        let dot = |cell: i32, x: f32, y: f32| -> [f32; N] {
            let [gx, gy] = &slopes[at(cell)];
            std::array::from_fn(|c| x * gx[c] + y * gy[c])
        };
        let (a, b) = (dot(left, rx, ry), dot(right, rx - 1.0, ry));
        let (c, d) = (dot(left + 1, rx, ry - 1.0), dot(right + 1, rx - 1.0, ry - 1.0));
        std::array::from_fn(|i| {
            let top = a[i] + sx * (b[i] - a[i]);
            let low = c[i] + sx * (d[i] - c[i]);
            top + sy * (low - top)
        })
    }

    /// Fractal noise from 0 to 1, mostly near the middle.
    fn at<const N: usize>(&self, slopes: &Slopes<N>, [x, y]: [f32; 2]) -> [f32; N] {
        let mut sum = [0.0; N];
        for octave in 0..OCTAVES {
            let part = (1 << octave) as f32;
            let one = self.octave(slopes, x * part, y * part);
            sum = std::array::from_fn(|c| sum[c] + one[c] / part);
        }
        sum.map(|v| ((v + 1.0) / 2.0).clamp(0.0, 1.0))
    }
}

/// Color of the grain at a point given in grains.
fn color_at(lattice: &Lattice, grain: &Grain, color: Rgba, at: [f32; 2]) -> Option<Rgba> {
    let half = grain.density.clamp(0.0, 1.0) / 4.0;
    let is_on = |value: f32, middle: f32| value >= middle - half && value < middle + half;
    if grain.kind == NoiseKind::Multi {
        let part = |v: f32| (2.0 * v - 0.5).clamp(0.0, 1.0);
        let [alpha] = lattice.at(&lattice.alpha, at);
        return is_on(alpha, 0.25).then(|| {
            let [r, g, b] = lattice.at(&lattice.color, at).map(part);
            Rgba([r, g, b, grain.opacity])
        });
    }
    let [light] = lattice.at(&lattice.light, at);
    match grain.kind {
        _ if is_on(light, 0.25) => Some(color),
        NoiseKind::Duo if is_on(light, 0.75) => Some(grain.second),
        _ => None,
    }
}

/// Grain over a region. `place` takes the pixels to the coordinates of the layer around its
/// middle, where Figma keeps the pattern when the layer grows.
pub fn grain(width: usize, height: usize, grain: &Grain, color: Rgba, place: Affine) -> Buffer {
    let lattice = &*LATTICE;
    let mut out = Buffer::new(width, height);
    let size = grain.size.map(|s| f64::from(s.max(0.1)));
    let place = Affine::scale_non_uniform(1.0 / size[0], 1.0 / size[1]) * place;
    let is_large = place.determinant().abs().sqrt() as f32 * LARGE_GRAIN < 1.0;
    let count = if is_large { FEWER_SAMPLES } else { SAMPLES };
    let share = 255.0 / (count * count) as f32;
    let middle = |i: usize| (i as f64 + 0.5) / count as f64;
    for (y, line) in out.data.chunks_exact_mut(width.max(1)).enumerate() {
        for (x, px) in line.iter_mut().enumerate() {
            for sample in 0..count * count {
                let at = place * Point::new(x as f64 + middle(sample % count), y as f64 + middle(sample / count));
                if let Some(Rgba([r, g, b, a])) = color_at(lattice, grain, color, [at.x as f32, at.y as f32]) {
                    let part = [r * a, g * a, b * a, a];
                    (0..4).for_each(|c| px[c] += part[c] * share);
                }
            }
        }
    }
    out
}

/// Shift pixels by noise, which roughens edges like paper. With `clip` the outline stays and only
/// the colors inside it move.
pub fn roughen(from: &Buffer, size: [f32; 2], reach: f32, clip: bool, place: Affine) -> Buffer {
    let lattice = &*LATTICE;
    let mut out = Buffer::new(from.width, from.height);
    let size = size.map(|s| f64::from(s.max(0.1)));
    let place = Affine::scale_non_uniform(1.0 / size[0], 1.0 / size[1]) * place;
    for (y, line) in out.data.chunks_exact_mut(from.width.max(1)).enumerate() {
        for (x, px) in line.iter_mut().enumerate() {
            let own = from.data[y * from.width + x];
            if clip && own[3] <= 0.0 {
                continue;
            }
            let mut sum = [0.0; 4];
            for (i, j) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let at = place * Point::new(x as f64 + i, y as f64 + j);
                let [dx, dy, _] = lattice.at(&lattice.color, [at.x as f32, at.y as f32]).map(|v| (v - 0.5) * 2.0 * reach);
                let moved = from.sample(x as f32 + dx, y as f32 + dy);
                sum = std::array::from_fn(|c| sum[c] + moved[c] / 4.0);
            }
            *px = match clip {
                false => sum,
                true if sum[3] <= 0.0 => own,
                true => sum.map(|v| v * own[3] / sum[3]),
            };
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mean coverage and its spread as a part of the largest possible one.
    fn measured(settings: &Grain) -> (f32, f32) {
        let made = grain(400, 400, settings, Rgba::BLACK, Affine::translate((-200.0, -200.0)));
        let count = made.data.len() as f32;
        let mean = made.data.iter().map(|p| p[3] / 255.0).sum::<f32>() / count;
        let spread = made.data.iter().map(|p| (p[3] / 255.0 - mean).powi(2)).sum::<f32>() / count;
        (mean, (spread / (mean * (1.0 - mean))).sqrt())
    }

    /// Measured in a picture Figma made of the same settings.
    #[test]
    fn grain_is_as_dense_and_as_soft_as_in_figma() {
        for (density, mean) in [(0.1, 0.006), (0.3, 0.029), (0.5, 0.089), (0.7, 0.208), (0.9, 0.393), (1.0, 0.498)] {
            let (found, _) = measured(&Grain { density, ..Grain::default() });
            assert!((found - mean).abs() < 0.015, "density {density}: {found} instead of {mean}");
        }
        for (size, spread) in [(0.5, 0.26), (1.0, 0.46), (2.0, 0.61), (4.0, 0.79), (8.0, 0.89)] {
            let (_, found) = measured(&Grain { size: [size; 2], ..Grain::default() });
            assert!((found - spread).abs() < 0.07, "size {size}: {found} instead of {spread}");
        }
        let (all, _) = measured(&Grain { kind: NoiseKind::Duo, density: 1.0, ..Grain::default() });
        assert!(all > 0.99, "two colors at the full density leave no gap, {all}");
    }

    #[test]
    fn grain_stays_with_the_layer() {
        let settings = Grain { size: [3.0; 2], ..Grain::default() };
        let make = |dx: f64| grain(100, 100, &settings, Rgba::BLACK, Affine::translate((dx, 0.0)));
        let (a, moved) = (make(0.0), make(10.0));
        assert!((0..80).all(|x| a.data[50 * 100 + x + 10] == moved.data[50 * 100 + x]));
    }

    #[test]
    fn a_clipped_texture_keeps_the_outline() {
        let mut from = Buffer::new(60, 60);
        for y in 20..40 {
            for x in 20..40 {
                from.data[y * 60 + x] = [x as f32, 0.0, 0.0, 255.0];
            }
        }
        let covered = |b: &Buffer| b.data.iter().map(|p| p[3].round()).collect::<Vec<_>>();
        let kept = roughen(&from, [2.0; 2], 6.0, true, Affine::IDENTITY);
        assert_eq!(covered(&kept), covered(&from));
        assert_ne!(kept.data, from.data);
        let free = roughen(&from, [2.0; 2], 6.0, false, Affine::IDENTITY);
        assert_ne!(covered(&free), covered(&from));
    }
}
