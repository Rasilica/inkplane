use std::f32::consts::FRAC_1_SQRT_2;

/// A glass shape inset by `pad` pixels inside a `width` x `height` straight-alpha RGBA buffer.
pub(super) struct Surface {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) pad: usize,
    pub(super) blur: usize,
    pub(super) refraction: u8,
    pub(super) highlight: u8,
    pub(super) radius: f32,
    pub(super) ellipse: bool,
    /// Degrees in shape space, clockwise from the right.
    pub(super) light_angle: u16,
    pub(super) dispersion: u8,
    /// Backdrop saturation in percent, 0..=200.
    pub(super) saturation: u8,
}

const MAX_SIDE: usize = 1024;
const MAX_BEND: f32 = 24.0;
const MAX_RIM: f32 = 6.0;
/// Rows a sample can reach above or below its pixel: half of MAX_BEND, plus bilinear slack.
const HALO: usize = MAX_BEND as usize / 2 + 1;
/// Ring size holding every row from `y - HALO` to `y + HALO`.
const ROWS: usize = (HALO * 2 + 1).next_power_of_two();

impl Surface {
    fn is_valid(&self, len: usize) -> bool {
        (1..=MAX_SIDE).contains(&self.width)
            && (1..=MAX_SIDE).contains(&self.height)
            && self.pad < self.width.min(self.height).div_ceil(2)
            && self.blur <= MAX_SIDE
            && self.refraction <= 100
            && self.highlight <= 100
            && self.light_angle < 360
            && self.dispersion <= 100
            && self.saturation <= 200
            && (0.0..=MAX_SIDE as f32).contains(&self.radius)
            && len == 4 * self.width * self.height
    }

    /// Returns false, leaving `data` untouched, when a dimension or control is out of range.
    pub(super) fn filter(&self, data: &mut [u8]) -> bool {
        if !self.is_valid(data.len()) {
            return false;
        }
        let (w, h, pad) = (self.width, self.height, self.pad);
        if self.blur > 0 && !super::blur::filter(data, w, h, self.blur) {
            return false;
        }
        if self.saturation != 100 {
            saturate(data, self.saturation);
        }
        if self.refraction == 0 && self.highlight == 0 {
            return true;
        }
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        let (hx, hy) = (cx - pad as f32, cy - pad as f32);
        let half = hx.min(hy);
        let radius = self.radius.min(half);
        let band = if self.refraction == 0 {
            MAX_RIM
        } else {
            MAX_BEND
        };
        let bend = (half * 0.5).min(band);
        let rim = (half * 0.5).min(MAX_RIM);
        // Below half the band width, so displaced samples never fold over each other.
        let shift = f32::from(self.refraction) / 200.0 * bend;
        let light = f32::from(self.highlight) / 100.0 * 0.8;
        // 225 degrees keeps its own expression below so earlier output stays bit-identical.
        let toward = (self.highlight != 0 && self.light_angle != 225).then(|| {
            let (sin, cos) = f32::from(self.light_angle).to_radians().sin_cos();
            (cos, sin)
        });
        let spread = f32::from(self.dispersion) / 100.0;
        // Refraction reads unmodified neighbours; keep only nearby rows (at most 128 KiB).
        let mut source = (self.refraction > 0).then(|| vec![0; w * 4 * h.min(ROWS)]);
        let mut next = pad.saturating_sub(HALO);

        for y in pad..h - pad {
            if let Some(source) = &mut source {
                // Save each row once, before the loop reaches and overwrites it.
                while next < (y + HALO + 1).min(h) {
                    let slot = next % ROWS * w * 4;
                    source[slot..slot + w * 4].copy_from_slice(&data[next * w * 4..][..w * 4]);
                    next += 1;
                }
            }
            let py = y as f32 + 0.5 - cy;
            // Half width of the untouched interior on this row.
            let hole = if self.ellipse {
                let inner = 1.0 - bend / half;
                hx * (inner * inner - (py / hy).powi(2)).max(0.0).sqrt()
            } else if py.abs() > hy - bend {
                0.0
            } else if py.abs() > hy - radius {
                hx - radius
            } else {
                hx - bend
            };
            let (mut from, mut to) = ((cx - hole).ceil() as usize, (cx + hole) as usize);
            if from >= to {
                (from, to) = (w - pad, w - pad);
            }
            for x in (pad..from).chain(to..w - pad) {
                let px = x as f32 + 0.5 - cx;
                let (depth, nx, ny) = if self.ellipse {
                    ellipse_edge(px, py, hx, hy)
                } else {
                    rounded_edge(px, py, hx, hy, radius)
                };
                // Also rejects the NaN at an ellipse's exact center.
                if !(depth > 0.0 && depth < bend) {
                    continue;
                }
                let at = (y * w + x) * 4;
                if let Some(source) = &source {
                    let amount = shift * (1.0 - depth / bend).powi(2);
                    let bent = |d: f32| sample(source, w, h, x as f32 - nx * d, y as f32 - ny * d);
                    let mut color = bent(amount);
                    if self.dispersion > 0 && amount > 0.0 && color[3] > 0 {
                        disperse(&mut color, bent, amount, spread);
                    }
                    data[at..at + 4].copy_from_slice(&color);
                }
                if self.highlight != 0 && depth < rim {
                    let lit = match toward {
                        None => -(nx + ny) * FRAC_1_SQRT_2,
                        Some((lx, ly)) => nx * lx + ny * ly,
                    };
                    let facing = lit.max(0.0) + 0.35 * (-lit).max(0.0);
                    let alpha = light * facing * (1.0 - depth / rim).powi(2);
                    whiten(&mut data[at..at + 4], (alpha * 255.0) as u32);
                }
            }
        }
        true
    }
}

/// Scales each visible pixel's distance from its gray by `percent`, keeping alpha.
fn saturate(data: &mut [u8], percent: u8) {
    let s = i32::from(percent);
    for pixel in data.as_chunks_mut::<4>().0 {
        let [r, g, b, a] = *pixel;
        if a == 0 {
            continue;
        }
        let (r, g, b) = (i32::from(r), i32::from(g), i32::from(b));
        let gray = (2126 * r + 7152 * g + 722 * b + 5000) / 10000;
        if s == 0 {
            let v = gray as u8;
            *pixel = [v, v, v, a];
        } else {
            let base = gray * (100 - s) + 50;
            let scale = |c: i32| ((base + c * s) / 100).clamp(0, 255) as u8;
            *pixel = [scale(r), scale(g), scale(b), a];
        }
    }
}

/// Bends G and R less than B; `color` is the sample at `amount` and keeps its B and alpha.
/// A less opaque G or R sample only replaces its alpha's share of the reference channel.
fn disperse(color: &mut [u8; 4], bent: impl Fn(f32) -> [u8; 4], amount: f32, spread: f32) {
    let base = u32::from(color[3]);
    for (channel, loss) in [(1, 0.12), (0, 0.24)] {
        let other = bent(amount * (1.0 - loss * spread));
        let share = u32::from(other[3]).min(base);
        let mixed = u32::from(other[channel]) * share + u32::from(color[channel]) * (base - share);
        color[channel] = ((mixed + base / 2) / base) as u8;
    }
}

/// Depth inside a rounded rectangle and the outward normal.
fn rounded_edge(px: f32, py: f32, hx: f32, hy: f32, radius: f32) -> (f32, f32, f32) {
    let (qx, qy) = (px.abs() - hx + radius, py.abs() - hy + radius);
    let (distance, nx, ny) = if qx > 0.0 && qy > 0.0 {
        let length = qx.hypot(qy);
        (length, qx / length, qy / length)
    } else if qx > qy {
        (qx, 1.0, 0.0)
    } else {
        (qy, 0.0, 1.0)
    };
    (radius - distance, nx.copysign(px), ny.copysign(py))
}

/// First-order distance estimate, accurate near an ellipse's rim.
fn ellipse_edge(px: f32, py: f32, hx: f32, hy: f32) -> (f32, f32, f32) {
    let k0 = (px / hx).hypot(py / hy);
    let (gx, gy) = (px / (hx * hx), py / (hy * hy));
    let k1 = gx.hypot(gy);
    (k0 * (1.0 - k0) / k1, gx / k1, gy / k1)
}

/// Alpha-weighted bilinear sample with 8-bit fixed-point weights.
/// `data` is a ring of `ROWS` rows (or the whole image when `h <= ROWS`).
fn sample(data: &[u8], w: usize, h: usize, x: f32, y: f32) -> [u8; 4] {
    let fixed = |v: f32, len: usize| ((v.max(0.0) * 256.0) as usize).min((len - 1) * 256);
    let (fx, fy) = (fixed(x, w), fixed(y, h));
    let (x0, y0) = (fx >> 8, fy >> 8);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (wx, wy) = ((fx & 255) as u32, (fy & 255) as u32);
    let mut sum = [0u32; 4];
    for (sx, sy, weight) in [
        (x0, y0, (256 - wx) * (256 - wy)),
        (x1, y0, wx * (256 - wy)),
        (x0, y1, (256 - wx) * wy),
        (x1, y1, wx * wy),
    ] {
        if weight == 0 {
            continue;
        }
        let p = &data[(sy % ROWS * w + sx) * 4..][..4];
        let weighted = u32::from(p[3]) * weight;
        for (total, &c) in sum.iter_mut().zip(&p[..3]) {
            *total += u32::from(c) * weighted;
        }
        sum[3] += weighted;
    }
    if sum[3] < 32768 {
        return [0; 4];
    }
    let color = |c: u32| ((c + sum[3] / 2) / sum[3]) as u8;
    [
        color(sum[0]),
        color(sum[1]),
        color(sum[2]),
        ((sum[3] + 32768) >> 16) as u8,
    ]
}

/// Composites white at `alpha` (0..=255) over one straight-alpha pixel.
fn whiten(pixel: &mut [u8], alpha: u32) {
    if alpha == 0 {
        return;
    }
    let back = u32::from(pixel[3]) * (255 - alpha);
    let total = alpha * 255 + back;
    for c in &mut pixel[..3] {
        *c = ((alpha * 255 * 255 + u32::from(*c) * back + total / 2) / total) as u8;
    }
    pixel[3] = ((total + 127) / 255) as u8;
}

#[cfg(test)]
mod tests;
