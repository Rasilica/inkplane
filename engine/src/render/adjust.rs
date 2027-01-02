//! Colour adjustments of a picture. The formulas give what Figma exports for every slider and for
//! mixes of them, to the rounding of eight bits.

use crate::node::Adjust;

type Rgb = [f32; 3];

const GAMMA: f32 = 2.2;
const LUMA: Rgb = [0.2126, 0.7152, 0.0722];
/// Linear red, green and blue to XYZ, each row divided by what white gives, and the way back.
const TO_XYZ: [Rgb; 3] = [[0.433_950, 0.376_210, 0.189_840], [0.212_673, 0.715_152, 0.072_175], [0.017_757, 0.109_468, 0.872_775]];
const FROM_XYZ: [Rgb; 3] = [[3.079_955, -1.537_139, -0.542_816], [-0.921_259, 1.876_011, 0.045_248], [0.052_887, -0.204_026, 1.151_138]];
/// How far a full slider moves the a and b of CIELAB.
const TINT: f32 = 30.0;
/// Last of the steps from light back to a channel.
const LAST: f32 = 16383.0;

fn luma(c: Rgb) -> f32 {
    dot(LUMA, c)
}

fn dot(a: Rgb, b: Rgb) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub struct Adjuster {
    adjust: Adjust,
    /// Light of the 256 steps of a channel.
    light: [f32; 256],
    /// The way back for square roots of light, which spread its dark end.
    steps: Vec<u8>,
}

impl Adjuster {
    pub fn new(adjust: Adjust) -> Self {
        let step = |i: usize| ((i as f32 / LAST).powf(2.0 / GAMMA) * 255.0).round() as u8;
        Self { adjust, light: std::array::from_fn(|i| (i as f32 / 255.0).powf(GAMMA)), steps: (0..=LAST as usize).map(step).collect() }
    }

    pub fn apply(&self, color: [u8; 3]) -> [u8; 3] {
        let Adjust { tint, shadows, highlights, exposure, temperature, vibrance, contrast } = self.adjust;
        let start = color.map(|v| self.light[usize::from(v)]);
        let mut c = start;
        if [contrast, temperature, tint].iter().any(|v| *v != 0.0) {
            c = in_lab(c, contrast, temperature, tint);
        }
        let amount = exposure + zone(luma(start), shadows, highlights);
        if amount != 0.0 {
            c = exposed(c, amount);
        }
        if vibrance != 0.0 {
            c = saturated(c, vibrance);
        }
        c.map(|v| self.steps[(v.clamp(0.0, 1.0).sqrt() * LAST + 0.5) as usize])
    }
}

/// Contrast changes the lightness of CIELAB, temperature and tint move its other two axes.
fn in_lab(c: Rgb, contrast: f32, temperature: f32, tint: f32) -> Rgb {
    let [x, y, z] = TO_XYZ.map(|row| dot(row, c).cbrt());
    let light = 116.0 * y - 16.0;
    let light = if contrast < 0.0 {
        50.0 + (light - 50.0) * (1.0 + 0.8 * contrast)
    } else {
        let t = ((light - 20.0) / 60.0).clamp(0.0, 1.0);
        let step = t * t * t * (t * (6.0 * t - 15.0) + 10.0);
        light + (100.0 * step - light) * contrast
    };
    let to = (light + 16.0) / 116.0;
    let xyz = [to + (x - y) + tint * TINT / 500.0, to, to + (z - y) - temperature * TINT / 200.0];
    FROM_XYZ.map(|row| dot(row, xyz.map(|v| v * v * v)).clamp(0.0, 1.0))
}

/// The exposure that shadows and highlights add for a lightness. Neither reaches past middle grey.
fn zone(luma: f32, shadows: f32, highlights: f32) -> f32 {
    let from_middle = luma - 0.5_f32.powf(GAMMA);
    let share = 0.75 * from_middle / (1.0 + 4.0 * from_middle * from_middle).sqrt();
    share * if from_middle > 0.0 { highlights } else { -shadows }
}

fn exposed(c: Rgb, amount: f32) -> Rgb {
    let gain = 100.0_f32.powf(amount);
    let (down, full) = ((-amount).max(0.0), luma(c));
    let c = c.map(|v| v * (1.0 - down / 16.0));
    let y = luma(c);
    let over = gain - 1.0;
    let gray = gain * y / (1.0 + over * y);
    let keep = (1.0 - 0.75 * down / (down + 0.2) * full * full) / (1.0 + 0.75 * over * y);
    c.map(|v| (gray + (gain * v / (1.0 + over * (0.75 * y + 0.25 * v)) - gray) * keep).clamp(0.0, 1.0))
}

/// More colour goes at most as far as the first channel that would leave the range, and never
/// beyond twice as much.
fn saturated(c: Rgb, amount: f32) -> Rgb {
    let y = luma(c);
    let [low, high] = [c.iter().copied().fold(1.0, f32::min), c.iter().copied().fold(0.0, f32::max)];
    let factor = if amount <= 0.0 || high - low < 1e-6 {
        1.0 + amount
    } else {
        let room = (y / (y - low)).min((1.0 - y) / (high - y)).max(1.0);
        (1.0 + amount * (room - 1.0)).min(2.0)
    };
    c.map(|v| y + (v - y) * factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pairs of colours are what Figma exported for a picture of these two.
    #[test]
    fn adjustments_give_the_colours_of_figma() {
        let of = |set: fn(&mut Adjust)| {
            let mut out = Adjust::default();
            set(&mut out);
            out
        };
        let mix = Adjust { exposure: 0.2, contrast: -0.09, vibrance: 0.4, temperature: -0.5, tint: 0.3, highlights: 0.6, shadows: -0.4 };
        for (adjust, want) in [
            (Adjust::default(), [[188, 107, 40], [54, 134, 201]]),
            (of(|a| a.exposure = -0.6), [[63, 32, 0], [6, 42, 68]]),
            (of(|a| a.exposure = 0.6), [[255, 224, 202], [206, 235, 255]]),
            (of(|a| a.contrast = -0.09), [[187, 106, 39], [53, 133, 200]]),
            (of(|a| a.contrast = 0.3), [[195, 112, 45], [64, 141, 209]]),
            (of(|a| a.vibrance = -0.6), [[155, 119, 103], [107, 131, 162]]),
            (of(|a| a.vibrance = 0.6), [[191, 106, 26], [36, 135, 207]]),
            (of(|a| a.temperature = -1.0), [[181, 108, 93], [0, 138, 255]]),
            (of(|a| a.tint = 0.3), [[200, 99, 41], [87, 129, 201]]),
            (of(|a| a.highlights = -1.0), [[188, 107, 40], [53, 133, 200]]),
            (mix, [[245, 139, 104], [86, 174, 255]]),
        ] {
            let adjuster = Adjuster::new(adjust);
            for (from, want) in [[188, 107, 40], [54, 134, 201]].into_iter().zip(want) {
                let got = adjuster.apply(from);
                let near = got.iter().zip(want).all(|(a, b): (&u8, u8)| a.abs_diff(b) <= 1);
                assert!(near, "{adjust:?}: {from:?} gave {got:?}, not {want:?}");
            }
        }
    }

    #[test]
    fn black_white_and_gray_stay_in_range() {
        for amount in [-1.0, 1.0] {
            let all = Adjust { exposure: amount, contrast: amount, vibrance: amount, temperature: amount, tint: amount, highlights: amount, shadows: amount };
            let adjuster = Adjuster::new(all);
            for v in [0, 1, 128, 254, 255] {
                adjuster.apply([v, v, v]);
            }
        }
        let colorful = Adjuster::new(Adjust { vibrance: 1.0, ..Adjust::default() });
        assert_eq!([0, 128, 255].map(|v| colorful.apply([v; 3])), [[0; 3], [128; 3], [255; 3]]);
    }
}
