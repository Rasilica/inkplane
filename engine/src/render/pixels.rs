//! Pixel work the path renderer has no commands for: blurring what is already drawn,
//! glass and blend modes. Buffers hold premultiplied RGBA.

use crate::node::{Blend, Glass};
use vello_cpu::{Pixmap, color::PremulRgba8};

type Px = [f32; 4];

#[derive(Debug, Clone)]
pub struct Buffer {
    pub width: usize,
    pub height: usize,
    pub data: Vec<Px>,
}

impl Buffer {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, height, data: vec![[0.0; 4]; width * height] }
    }

    /// Copy a region. Pixels beyond `within`, the first and last that count along both axes,
    /// repeat the nearest of its edge.
    pub fn from_pixmap(from: &Pixmap, [x, y]: [i32; 2], [width, height]: [usize; 2], within: [[i32; 2]; 2]) -> Self {
        let (w, h) = (i32::from(from.width()), i32::from(from.height()));
        let data = from.data();
        let mut out = Self::new(width, height);
        if w == 0 || h == 0 {
            return out;
        }
        let [across, down] = [(within[0], w), (within[1], h)].map(|([first, last], side)| {
            let first = first.clamp(0, side - 1);
            (first, last.clamp(first, side - 1))
        });
        for (row, line) in out.data.chunks_exact_mut(width.max(1)).enumerate() {
            let sy = (y + row as i32).clamp(down.0, down.1);
            for (column, px) in line.iter_mut().enumerate() {
                let sx = (x + column as i32).clamp(across.0, across.1);
                let p = data[(sy * w + sx) as usize];
                *px = [p.r, p.g, p.b, p.a].map(f32::from);
            }
        }
        out
    }

    /// A copy of all of a picture.
    pub fn whole(from: &Pixmap) -> Self {
        let (w, h) = (from.width(), from.height());
        Self::from_pixmap(from, [0, 0], [w.into(), h.into()], [[0, w.into()], [0, h.into()]])
    }

    /// Change the pixels with `blur` so that only those under `mask`, 0 to 255, count. Those near
    /// its edge are made of fewer pixels and not of what is beyond.
    pub fn inside(mut self, mask: &[f32], blur: impl Fn(Self) -> Self) -> Self {
        if mask.iter().all(|m| *m >= 255.0) {
            return blur(self);
        }
        // How much of the mask is left around a pixel. An opaque picture has it in its alpha.
        let is_opaque = self.data.iter().all(|px| px[3] >= 255.0);
        let left = (!is_opaque).then(|| {
            let data = mask.iter().map(|m| [*m; 4]).collect();
            blur(Self { width: self.width, height: self.height, data })
        });
        for (px, m) in self.data.iter_mut().zip(mask) {
            *px = px.map(|v| v * m / 255.0);
        }
        let mut out = blur(self);
        for (at, px) in out.data.iter_mut().enumerate() {
            let share = left.as_ref().map_or(px[3], |l| l.data[at][3]) / 255.0;
            *px = if share > 1e-3 { px.map(|v| v / share) } else { [0.0; 4] };
        }
        out
    }

    pub fn into_pixmap(self) -> Pixmap {
        let mut out = Pixmap::new(self.width as u16, self.height as u16);
        self.write(&mut out, [0, 0]);
        out
    }

    /// Exchange the pixels of `to` that begin at `x` and `y` for these.
    pub fn write(&self, to: &mut Pixmap, [x, y]: [usize; 2]) {
        let byte = |v: f32| (v + 0.5).clamp(0.0, 255.0) as u8;
        let width = usize::from(to.width()).max(1);
        for (line, from) in to.data_mut().chunks_exact_mut(width).skip(y).zip(self.data.chunks_exact(self.width.max(1))) {
            for (px, [r, g, b, a]) in line.iter_mut().skip(x).zip(from) {
                let a = byte(*a);
                *px = PremulRgba8 { r: byte(*r).min(a), g: byte(*g).min(a), b: byte(*b).min(a), a };
            }
        }
        to.recompute_may_have_transparency();
    }

    /// 0 makes everything gray, 1 changes nothing.
    pub fn saturate(mut self, amount: f32) -> Self {
        if amount != 1.0 {
            for [r, g, b, a] in &mut self.data {
                let gray = 0.2126 * *r + 0.7152 * *g + 0.0722 * *b;
                [r, g, b].into_iter().for_each(|c| *c = (gray + (*c - gray) * amount).clamp(0.0, *a));
            }
        }
        self
    }

    fn at(&self, x: isize, y: isize) -> Px {
        let x = x.clamp(0, self.width as isize - 1) as usize;
        let y = y.clamp(0, self.height as isize - 1) as usize;
        self.data[y * self.width + x]
    }

    pub fn sample(&self, x: f32, y: f32) -> Px {
        let (fx, fy) = (x.floor(), y.floor());
        let (tx, ty) = (x - fx, y - fy);
        let (x, y) = (fx as isize, fy as isize);
        let (a, b, c, d) = (self.at(x, y), self.at(x + 1, y), self.at(x, y + 1), self.at(x + 1, y + 1));
        std::array::from_fn(|i| {
            let top = a[i] + (b[i] - a[i]) * tx;
            let low = c[i] + (d[i] - c[i]) * tx;
            top + (low - top) * ty
        })
    }

    fn halve(&self) -> Self {
        let mut out = Self::new(self.width.div_ceil(2), self.height.div_ceil(2));
        for (y, line) in out.data.chunks_exact_mut(out.width.max(1)).enumerate() {
            let (top, low) = (self.row(y * 2), self.row((y * 2 + 1).min(self.height - 1)));
            for (x, px) in line.iter_mut().enumerate() {
                let (l, r) = (x * 2, (x * 2 + 1).min(self.width - 1));
                *px = std::array::from_fn(|i| (top[l][i] + top[r][i] + low[l][i] + low[r][i]) / 4.0);
            }
        }
        out
    }

    fn row(&self, y: usize) -> &[Px] {
        &self.data[y * self.width..][..self.width]
    }

    /// Undo [`Self::halve`]: every pixel is three parts of the nearest and one of the next.
    fn enlarge(&self, width: usize, height: usize) -> Self {
        let next = |at: usize, count: usize| if at.is_multiple_of(2) { (at / 2).saturating_sub(1) } else { (at / 2 + 1).min(count - 1) };
        let mix = |a: &Px, b: &Px| -> Px { std::array::from_fn(|i| a[i] * 0.75 + b[i] * 0.25) };
        let mut out = Self::new(width, height);
        let mut between = vec![[0.0; 4]; self.width];
        for (y, line) in out.data.chunks_exact_mut(width.max(1)).enumerate() {
            let (near, far) = (self.row(y / 2), self.row(next(y, self.height)));
            between.iter_mut().zip(near.iter().zip(far)).for_each(|(to, (a, b))| *to = mix(a, b));
            for (x, px) in line.iter_mut().enumerate() {
                *px = mix(&between[x / 2], &between[next(x, self.width)]);
            }
        }
        out
    }

    /// Gaussian blur. Wide blurs run on a reduced copy, which looks the same and stays fast.
    pub fn blur(self, deviation: f32) -> Self {
        if deviation < 0.3 || self.data.is_empty() {
            return self;
        }
        if deviation > 6.0 && self.width > 8 && self.height > 8 {
            // Each reduction adds a little blur of its own.
            let inner = (deviation * deviation - 0.5).max(0.0).sqrt() / 2.0;
            return self.halve().blur(inner).enlarge(self.width, self.height);
        }
        let reach = (deviation * 3.0).ceil() as usize;
        let mut kernel: Vec<f32> =
            (0..=reach).map(|i| (-((i * i) as f32) / (2.0 * deviation * deviation)).exp()).collect();
        let sum = kernel[0] + 2.0 * kernel[1..].iter().sum::<f32>();
        kernel.iter_mut().for_each(|k| *k /= sum);
        self.convolve(&kernel).convolve(&kernel)
    }

    /// Convolve along rows and transpose, so running it twice blurs both axes.
    fn convolve(&self, kernel: &[f32]) -> Self {
        let (w, h) = (self.width, self.height);
        let mut out = Self::new(h, w);
        let reach = kernel.len() - 1;
        // The row with its ends repeated, so that every pixel has all of its neighbours.
        let mut line = vec![[0.0; 4]; w + reach * 2];
        for (y, row) in self.data.chunks_exact(w).enumerate() {
            line[..reach].fill(row[0]);
            line[reach..reach + w].copy_from_slice(row);
            line[reach + w..].fill(row[w - 1]);
            for (x, around) in line.windows(reach * 2 + 1).enumerate() {
                let (before, after) = (&around[..reach], &around[reach + 1..]);
                let mut sum = around[reach].map(|v| v * kernel[0]);
                for ((a, b), k) in before.iter().rev().zip(after).zip(&kernel[1..]) {
                    for c in 0..4 {
                        sum[c] += (a[c] + b[c]) * k;
                    }
                }
                out.data[x * h + y] = sum;
            }
        }
        out
    }
}

/// Blur whose deviation goes from `start` to `end`: `along` gives the share, 0 to 1, for a pixel.
pub fn ramp_blur(from: &Buffer, start: f32, end: f32, along: impl Fn(f32, f32) -> f32) -> Buffer {
    /// Growth from one evenly blurred copy to the next. The copies are mixed by variance, which is
    /// as good as a blur of its own as long as they are this close.
    const STEP: f32 = 1.5;
    const FIRST: f32 = 0.5;
    let width = from.width.max(1);
    let wanted = |at: usize| {
        let (x, y) = ((at % width) as f32 + 0.5, (at / width) as f32 + 0.5);
        start + (end - start) * along(x, y).clamp(0.0, 1.0)
    };
    let most = start.max(end);
    let mut low = start.min(end);
    let mut lower = from.clone().blur(low);
    let mut out = lower.clone();
    while low < most {
        let high = (low * STEP).max(FIRST).min(most);
        let upper = from.clone().blur(high);
        for (at, px) in out.data.iter_mut().enumerate() {
            let sigma = wanted(at);
            if sigma > low && sigma <= high {
                let part = (sigma * sigma - low * low) / (high * high - low * low);
                *px = std::array::from_fn(|c| lower.data[at][c] + (upper.data[at][c] - lower.data[at][c]) * part);
            }
        }
        (low, lower) = (high, upper);
    }
    out
}

/// Distance of every covered pixel to the nearest uncovered one, up to `limit`.
/// Exact: distances along the columns are counted, and the lower envelope of their parabolas is
/// taken along the rows.
pub fn depth_inside(alpha: &[f32], width: usize, height: usize, limit: f32) -> Vec<f32> {
    let (width, far) = (width.max(1), limit + 1.0);
    let mut grid: Vec<f32> = alpha.iter().map(|a| if *a >= 127.5 { far } else { 0.0 }).collect();
    let mut last = vec![0.0; width];
    let step = |row: &mut [f32], last: &mut [f32]| {
        for (v, near) in row.iter_mut().zip(last) {
            *v = v.min(*near + 1.0);
            *near = *v;
        }
    };
    grid.chunks_exact_mut(width).for_each(|row| step(row, &mut last));
    last.fill(0.0);
    grid.chunks_exact_mut(width).take(height).rev().for_each(|row| step(row, &mut last));
    let (mut hull, mut from) = (Vec::new(), Vec::new());
    for row in grid.chunks_exact_mut(width) {
        if row.iter().any(|v| *v > 0.0) {
            row.iter_mut().for_each(|v| *v *= *v);
            envelope(row, &mut last, far * far, &mut hull, &mut from);
            row.iter_mut().zip(&last).for_each(|(v, d)| *v = d.sqrt());
        }
    }
    grid
}

/// One-dimensional squared distance transform (Felzenszwalb and Huttenlocher) of `f` into `out`,
/// up to `far`. Ends count as outside. `hull` and `from` are room to work in.
fn envelope(f: &[f32], out: &mut [f32], far: f32, hull: &mut Vec<isize>, from: &mut Vec<f32>) {
    let n = f.len();
    let value = |i: isize| if i < 0 || i >= n as isize { 0.0 } else { f[i as usize] };
    hull.clear();
    from.clear();
    hull.push(-1);
    from.push(f32::NEG_INFINITY);
    let cross = |a: isize, b: isize| {
        let (fa, fb) = (value(a) + (a * a) as f32, value(b) + (b * b) as f32);
        (fb - fa) / (2.0 * (b - a) as f32)
    };
    // What is far itself makes nothing near.
    for q in (0..=n as isize).filter(|q| value(*q) < far) {
        while let (Some(last), Some(start)) = (hull.last(), from.last()) {
            let s = cross(*last, q);
            if s > *start {
                hull.push(q);
                from.push(s);
                break;
            }
            hull.pop();
            from.pop();
        }
    }
    let mut k = 0;
    for (q, to) in out.iter_mut().enumerate() {
        while k + 1 < hull.len() && from[k + 1] < q as f32 {
            k += 1;
        }
        let d = (q as isize - hull[k]) as f32;
        *to = (d * d + value(hull[k])).min(far);
    }
}

/// How much farther glass bends red than green, and green than blue, at full dispersion.
pub const SPLIT: f32 = 0.11;

/// Rise from 0 to 1 without a corner at either end.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Light on a pixel `d` from the edge, whose band is `band` wide: full on its outer fifth and
/// fading over the rest. Averaged over what the shape covers of the pixel, as the band is often thinner.
fn rim(d: f32, band: f32) -> f32 {
    let sum = |to: f32| {
        let t = (to / band).clamp(0.0, 1.0);
        let w = ((t - 0.2) / 0.8).max(0.0);
        (t.min(0.2) + 0.8 * (w - w.powi(3) + w.powi(4) / 2.0)) * band
    };
    let (from, to) = ((d - 0.5).max(0.0), d + 0.5);
    if band > 0.0 && to > from { (sum(to) - sum(from)) / (to - from) } else { 0.0 }
}

/// A slab of glass over `behind`. `alpha` is the coverage of its whole shape on `size` pixels, of
/// which `behind` begins at `from`. `scale` is the number of pixels in one design unit.
///
/// The numbers were fitted to pictures from Figma. At the edge the view is moved inwards by
/// `depth` times `refraction`, and less further in. `splay` makes a band along the edge, up to one
/// unit wide, that shines where it faces the light or the other way. Inside it the light darkens
/// the side it comes from and brightens the far one.
pub fn glass(behind: &Buffer, alpha: &[f32], [w, h]: [usize; 2], from: [usize; 2], glass: &Glass, scale: f32) -> Buffer {
    let depth = (glass.depth * scale).max(1.0);
    let band = glass.splay.clamp(0.0, 1.0) * scale;
    let limit = depth + band + 1.0;
    let inside = depth_inside(alpha, w, h, limit);
    let at = |x: usize, y: usize| inside[y * w + x];
    let (sin, cos) = glass.angle.to_radians().sin_cos();
    // Distances are whole steps near a curve. A longer base evens out the direction they give.
    let span = (depth / 4.0).clamp(2.0, 12.0) as usize;
    let mut out = Buffer::new(behind.width, behind.height);
    for (row, y) in (from[1]..h).take(behind.height).enumerate() {
        for (column, x) in (from[0]..w).take(behind.width).enumerate() {
            let (i, to) = (y * w + x, row * behind.width + column);
            if alpha[i] <= 0.0 {
                continue;
            }
            if inside[i] >= limit {
                out.data[to] = behind.data[to];
                continue;
            }
            // Direction towards the middle, from a smoothed gradient of the distance.
            let (gx, gy) = (
                at((x + span).min(w - 1), y) - at(x.saturating_sub(span), y),
                at(x, (y + span).min(h - 1)) - at(x, y.saturating_sub(span)),
            );
            let length = (gx * gx + gy * gy).sqrt();
            let (nx, ny) = if length > 1e-3 { (gx / length, gy / length) } else { (0.0, 0.0) };
            let mut d = inside[i] - 0.5;
            if inside[i] < band + 2.0 {
                // How much of the pixel at the edge is covered tells where in it the edge runs.
                let back = |v: usize, n: f32, most: usize| (v as f32 - n * (inside[i] - 1.0)).round().clamp(0.0, most as f32 - 1.0) as usize;
                d += alpha[back(y, ny, h) * w + back(x, nx, w)] / 255.0 - 1.0;
            }
            let near = (1.0 - (d - band).max(0.0) / depth).max(0.0);
            let slope = if band > 0.0 && d < band { d.max(0.0) / band } else { near.powi(3) * near.sqrt() };
            let bend = slope * glass.refraction * depth;
            let sample = |share: f32| {
                let k = bend * share;
                behind.sample(column as f32 + nx * k, row as f32 + ny * k)
            };
            let mut px = sample(1.0);
            if glass.dispersion > 0.0 && bend > 0.5 {
                px[0] = sample(1.0 + SPLIT * glass.dispersion)[0];
                px[2] = sample(1.0 - SPLIT * glass.dispersion)[2];
            }
            if glass.light > 0.0 {
                // 0° is above, 90° to the right.
                let facing = ny * cos - nx * sin;
                let end = if facing > 0.0 { 1.0 } else { 0.6 };
                let shine = end * smooth((facing.abs() - 0.35) / 0.65) * rim(d, band);
                let light = 255.0 * glass.light * (shine - 0.05 * facing * near * near);
                for c in 0..3 {
                    px[c] = (px[c] + light).clamp(0.0, px[3]);
                }
            }
            out.data[to] = px;
        }
    }
    out
}

/// Figma's soft light takes the two halves of the usual formula the other way round.
fn soft_light(b: f32, t: f32) -> f32 {
    let lift = 2.0 * t - 1.0;
    if lift > 0.0 {
        return b + lift * b * (1.0 - b);
    }
    let raised = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
    b + lift * (raised - b)
}

/// Put `top` over `base` with a blend mode the path renderer does not have.
pub fn mix(base: &mut Pixmap, top: &Pixmap, mode: Blend) {
    // Linear burn is cut at black after the opacity, not before.
    let blend = if mode == Blend::SoftLight { soft_light } else { |b: f32, t: f32| b + t - 1.0 };
    for (b, t) in base.data_mut().iter_mut().zip(top.data()) {
        if t.a == 0 {
            continue;
        }
        let (ba, ta) = (f32::from(b.a) / 255.0, f32::from(t.a) / 255.0);
        let mix = |b: u8, t: u8| {
            let (pb, pt) = (f32::from(b) / 255.0, f32::from(t) / 255.0);
            let (cb, ct) = (if ba > 0.0 { pb / ba } else { 0.0 }, pt / ta);
            let out = pt * (1.0 - ba) + pb * (1.0 - ta) + ba * ta * blend(cb, ct);
            (out * 255.0 + 0.5) as u8
        };
        let a = ((ta + ba * (1.0 - ta)) * 255.0 + 0.5) as u8;
        *b = PremulRgba8 { r: mix(b.r, t.r), g: mix(b.g, t.g), b: mix(b.b, t.b), a };
    }
    base.recompute_may_have_transparency();
}

/// Take a part of what changed since `before` back.
pub fn fade(now: &mut Pixmap, before: &Pixmap, opacity: f32) {
    for (n, b) in now.data_mut().iter_mut().zip(before.data()) {
        let mix = |n: u8, b: u8| (f32::from(b) + (f32::from(n) - f32::from(b)) * opacity + 0.5) as u8;
        *n = PremulRgba8 { r: mix(n.r, b.r), g: mix(n.g, b.g), b: mix(n.b, b.b), a: mix(n.a, b.a) };
    }
    now.recompute_may_have_transparency();
}

/// Keep only what is under `cover`.
pub fn keep(pixels: &mut Pixmap, cover: &Pixmap) {
    for (px, cover) in pixels.data_mut().iter_mut().zip(cover.data()) {
        let part = |v: u8| ((u16::from(v) * u16::from(cover.a) + 127) / 255) as u8;
        *px = PremulRgba8 { r: part(px.r), g: part(px.g), b: part(px.b), a: part(px.a) };
    }
    pixels.recompute_may_have_transparency();
}

/// Exchange what `base` shows for pixels that start at `x` and `y`, as far as `cover` has them.
pub fn replace(base: &mut Pixmap, with: &Buffer, [x, y]: [i32; 2], cover: &Pixmap, opacity: f32) {
    let width = usize::from(base.width()).max(1);
    // Where both begin: the first row and column of `with` may be outside of `base`.
    let [(left, from), (top, first)] = [x, y].map(|v| (v.max(0) as usize, (-v).max(0) as usize));
    let wide = with.width.max(1);
    let news = with.data.chunks_exact(wide).zip(cover.data().chunks_exact(wide)).skip(first);
    for (line, (new, cover)) in base.data_mut().chunks_exact_mut(width).skip(top).zip(news) {
        for (px, (new, cover)) in line.iter_mut().skip(left).zip(new.iter().zip(cover).skip(from)) {
            if cover.a == 0 {
                continue;
            }
            let share = f32::from(cover.a) / 255.0 * opacity;
            let old = [px.r, px.g, px.b, px.a].map(f32::from);
            let [r, g, b, a] = std::array::from_fn(|c| (old[c] + (new[c] - old[c]) * share + 0.5).clamp(0.0, 255.0) as u8);
            *px = PremulRgba8 { r: r.min(a), g: g.min(a), b: b.min(a), a };
        }
    }
    base.recompute_may_have_transparency();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_keeps_flat_areas_and_the_total() {
        for deviation in [1.0, 4.0, 20.0] {
            let flat = Buffer { width: 64, height: 64, data: vec![[100.0; 4]; 4096] };
            assert!(flat.blur(deviation).data.iter().all(|p| (p[0] - 100.0).abs() < 0.5));
        }
        let mut dot = Buffer::new(65, 65);
        dot.data[32 * 65 + 32] = [1000.0; 4];
        let out = dot.blur(3.0);
        let sum: f32 = out.data.iter().map(|p| p[0]).sum();
        assert!((sum - 1000.0).abs() < 1.0, "{sum}");
        assert!((out.at(29, 32)[0] - out.at(32, 35)[0]).abs() < 1e-3, "the same in every direction");
    }

    /// Stripes lose contrast by `exp(-2π²σ²/p²)`, which tells the deviation at every row.
    #[test]
    fn a_growing_blur_has_the_asked_deviation_everywhere() {
        const PERIOD: usize = 40;
        let mut from = Buffer::new(240, 200);
        for (at, px) in from.data.iter_mut().enumerate() {
            let wave = (std::f32::consts::TAU * (at % 240) as f32 / PERIOD as f32).sin();
            *px = [127.0 + 120.0 * wave, 0.0, 0.0, 255.0];
        }
        let blurred = ramp_blur(&from, 0.0, 10.0, |_, y| y / 200.0);
        for y in (5..195).step_by(10) {
            let row = &blurred.data[y * 240 + 80..y * 240 + 80 + PERIOD];
            let top = row.iter().fold(0.0_f32, |a, p| a.max(p[0] - 127.0)) / 120.0;
            let found = (-top.ln() / 2.0).max(0.0).sqrt() * PERIOD as f32 / std::f32::consts::PI;
            let asked = (y as f32 + 0.5) / 20.0;
            assert!((found - asked).abs() < 0.35, "row {y}: {found} instead of {asked}");
        }
    }

    #[test]
    fn depth_is_the_distance_to_the_edge() {
        let (w, h) = (20, 12);
        let inside = |x: usize, y: usize| (3..17).contains(&x) && (2..10).contains(&y);
        let alpha: Vec<f32> = (0..w * h).map(|i| if inside(i % w, i / w) { 255.0 } else { 0.0 }).collect();
        let depth = depth_inside(&alpha, w, h, 50.0);
        assert_eq!(depth[w * 5 + 3], 1.0);
        assert_eq!(depth[w * 5 + 10], 4.0);
        assert_eq!(depth[0], 0.0);
        assert!((depth[w * 4 + 5] - 3.0).abs() < 1e-3);
    }

    /// Glass of 100 units over 140, two pixels for each, with `paint` behind it.
    fn slab(glass_of: Glass, paint: impl Fn(usize, usize) -> [f32; 4]) -> Buffer {
        let (w, h) = (280, 280);
        let mut behind = Buffer::new(w, h);
        behind.data.iter_mut().enumerate().for_each(|(i, px)| *px = paint(i % w, i / w));
        let covered = |i: usize| (40..240).contains(&(i % w)) && (40..240).contains(&(i / w));
        let alpha: Vec<f32> = (0..w * h).map(|i| if covered(i) { 255.0 } else { 0.0 }).collect();
        glass(&behind, &alpha, [w, h], [0, 0], &glass_of, 2.0)
    }

    const CLEAR: Glass = Glass { refraction: 1.0, depth: 20.0, dispersion: 0.0, light: 0.0, angle: 0.0, splay: 0.0 };

    /// How far the view is moved, in units, read from pictures Figma drew over colors that tell
    /// their own place, at these pixels from the edge.
    #[test]
    fn glass_bends_the_view_as_far_as_in_figma() {
        const AT: [usize; 8] = [0, 1, 2, 4, 8, 12, 20, 60];
        let half = Glass { refraction: 0.5, ..CLEAR };
        let deep = Glass { depth: 40.0, ..CLEAR };
        let banded = Glass { splay: 1.0, ..CLEAR };
        for (given, seen) in [
            (CLEAR, [19.5, 17.4, 15.7, 13.5, 8.4, 5.0, 1.0, 0.0]),
            (half, [9.6, 8.2, 7.7, 6.7, 4.2, 2.7, 0.8, 0.0]),
            (deep, [39.4, 37.7, 36.0, 32.9, 27.4, 22.4, 14.4, 0.7]),
            (banded, [5.0, 14.4, 19.1, 15.8, 10.9, 6.5, 1.8, 0.0]),
        ] {
            let out = slab(given, |x, _| [x as f32 / 2.0, 0.0, 0.0, 255.0]);
            for (at, seen) in AT.into_iter().zip(seen) {
                let moved = out.data[140 * 280 + 40 + at][0] - (40 + at) as f32 / 2.0;
                assert!((moved - seen).abs() < 1.0, "{given:?} at {at}: {moved} for {seen}");
            }
        }
        let split = slab(Glass { dispersion: 1.0, ..CLEAR }, |x, _| [x as f32 / 2.0, x as f32 / 2.0, x as f32 / 2.0, 255.0]);
        let [red, green, blue, _] = split.data[140 * 280 + 44].map(|v| v - 22.0);
        assert!(red > green + 1.0 && green > blue + 1.0, "red bends most: {red} {green} {blue}");
    }

    #[test]
    fn glass_is_lit_as_in_figma() {
        let gray = |given: Glass| slab(given, |_, _| [64.0, 64.0, 64.0, 255.0]);
        let column = |out: &Buffer, y: usize| out.data[y * 280 + 140][0];
        // Light from above darkens the near side and leaves through the far one.
        let out = gray(Glass { light: 1.0, ..CLEAR });
        for (at, dark, bright) in [(0, 52.0, 77.0), (8, 56.0, 72.0), (20, 61.0, 67.0), (40, 64.0, 64.0)] {
            let seen = (column(&out, 40 + at), column(&out, 239 - at));
            assert!((seen.0 - dark).abs() < 1.6 && (seen.1 - bright).abs() < 1.6, "{at}: {seen:?}");
        }
        assert_eq!(out.data[140 * 280 + 40][0], 64.0, "sides along the light stay as they are");
        // The band along the edge shines on both ends, the far one less.
        let out = gray(Glass { light: 0.5, splay: 1.0, ..CLEAR });
        let seen = [40, 239, 42].map(|y| column(&out, y));
        assert!(seen.iter().zip([176.0, 142.0, 58.0]).all(|(a, b)| (a - b).abs() < 5.0), "{seen:?}");
        // 90° is to the right.
        let out = gray(Glass { light: 0.5, splay: 1.0, angle: 90.0, ..CLEAR });
        assert!(out.data[140 * 280 + 239][0] > out.data[140 * 280 + 40][0] + 20.0);
    }
}
