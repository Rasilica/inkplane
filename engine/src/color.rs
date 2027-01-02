//! What the numbers of a color mean: sRGB, or Display P3 with its stronger reds and greens.
//!
//! A document has one color space. Everything in it is mixed in the numbers of that space, so
//! only pictures that come in and files that go out are converted.

use crate::node::{Profile, Rgba};

type Matrix = [[f64; 3]; 3];

/// Red, green and blue of each space for the white of color profiles (D50), in columns.
const SRGB: Matrix = [[0.436_065_7, 0.385_147_1, 0.143_066_4], [0.222_488_4, 0.716_873_2, 0.060_607_9], [0.013_916, 0.097_076_4, 0.714_096_1]];
const P3: Matrix = [[0.515_121_5, 0.291_976_9, 0.157_104_5], [0.241_195_7, 0.692_245_5, 0.066_574_1], [-0.001_052_9, 0.041_885_4, 0.784_072_9]];

fn matrix_of(profile: Profile) -> Matrix {
    if profile == Profile::DisplayP3 { P3 } else { SRGB }
}

fn inverse(m: Matrix) -> Option<Matrix> {
    let minor = |r: usize, c: usize| {
        let ([a, b], [x, y]) = (others(r), others(c));
        m[a][x] * m[b][y] - m[a][y] * m[b][x]
    };
    let sign = |r: usize, c: usize| if (r + c).is_multiple_of(2) { 1.0 } else { -1.0 };
    let whole: f64 = (0..3).map(|c| m[0][c] * minor(0, c) * sign(0, c)).sum();
    (whole.abs() > 1e-9).then(|| std::array::from_fn(|r| std::array::from_fn(|c| minor(c, r) * sign(r, c) / whole)))
}

fn others(at: usize) -> [usize; 2] {
    [[1, 2], [0, 2], [0, 1]][at]
}

fn times(a: Matrix, b: Matrix) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum()))
}

fn apply(m: &Matrix, v: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|r| (0..3).map(|c| m[r][c] * v[c]).sum())
}

fn to_light(v: f64) -> f64 {
    let a = v.abs();
    (if a <= 0.040_45 { a / 12.92 } else { ((a + 0.055) / 1.055).powf(2.4) }).copysign(v)
}

fn from_light(v: f64) -> f64 {
    let a = v.abs();
    (if a <= 0.003_130_8 { a * 12.92 } else { 1.055 * a.powf(1.0 / 2.4) - 0.055 }).copysign(v)
}

/// The same color in the numbers of another space. Beyond 0 to 1 the space cannot show it.
pub fn convert(color: Rgba, from: Profile, to: Profile) -> Rgba {
    if from.is_wide() == to.is_wide() {
        return color;
    }
    let Some(back) = inverse(matrix_of(to)) else { return color };
    let [r, g, b, a] = color.0;
    let light = [r, g, b].map(|v| to_light(v.into()));
    let [r, g, b] = apply(&times(back, matrix_of(from)), light).map(|v| from_light(v) as f32);
    Rgba([r, g, b, a])
}

/// The nearest color the other space has.
pub fn within(color: Rgba, from: Profile, to: Profile) -> Rgba {
    let Rgba([r, g, b, a]) = convert(color, from, to);
    let [r, g, b] = [r, g, b].map(|v| v.clamp(0.0, 1.0));
    Rgba([r, g, b, a])
}

/// Whether sRGB has a color given in Display P3, but for what eight bits cannot tell.
pub fn is_common(color: Rgba) -> bool {
    convert(color, Profile::DisplayP3, Profile::Srgb).0[..3].iter().all(|v| (-0.002..=1.002).contains(v))
}

/// A color in CSS, for browsers that show Display P3.
pub fn css_p3(color: Rgba, opacity: f32) -> String {
    let short = |v: f32| (f64::from(v.clamp(0.0, 1.0)) * 10_000.0).round() / 10_000.0;
    let [r, g, b, a] = color.0;
    let end = if a * opacity >= 0.999 { String::new() } else { format!(" / {}", short(a * opacity)) };
    format!("color(display-p3 {} {} {}{end})", short(r), short(g), short(b))
}

/// Steps of light told apart when it becomes eight bits again.
const STEPS: usize = 16_383;

/// Turns the pixels of a picture into the numbers of a document.
pub struct Shift {
    light: [[f32; 256]; 3],
    matrix: [[f32; 3]; 3],
    bytes: Vec<u8>,
}

impl Shift {
    /// Nothing when the numbers mean the same already.
    pub fn new(icc: Option<&[u8]>, to: Profile) -> Option<Self> {
        let plain = || std::array::from_fn(|i| to_light(i as f64 / 255.0) as f32);
        let known = icc.and_then(read_icc);
        let is_alike = |curve: &[f32; 256]| curve.iter().zip(plain()).all(|(a, b)| (a - b).abs() < 0.01);
        let (from, light) = match known {
            Some((from, light)) => (from, light),
            None => (SRGB, [plain(), plain(), plain()]),
        };
        let matrix = times(inverse(matrix_of(to))?, from);
        let is_same = (0..3).all(|r| (0..3).all(|c| (matrix[r][c] - f64::from(u8::from(r == c))).abs() < 0.01));
        if is_same && light.iter().all(is_alike) {
            return None;
        }
        let bytes = (0..=STEPS).map(|i| (from_light(i as f64 / STEPS as f64) * 255.0).round() as u8).collect();
        Some(Self { light, matrix: matrix.map(|row| row.map(|v| v as f32)), bytes })
    }

    pub fn apply(&self, [r, g, b]: [u8; 3]) -> [u8; 3] {
        let light = [self.light[0][usize::from(r)], self.light[1][usize::from(g)], self.light[2][usize::from(b)]];
        self.matrix.map(|row| {
            let sum: f32 = row.iter().zip(light).map(|(a, b)| a * b).sum();
            self.bytes[(sum.clamp(0.0, 1.0) * STEPS as f32).round() as usize]
        })
    }
}

// ── Color profiles in picture files ──────────────────────────────────────

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// A number with sixteen bits before and after the point.
fn fixed(bytes: &[u8], at: usize) -> Option<f64> {
    Some(f64::from(word(bytes, at)? as i32) / 65_536.0)
}

/// Primaries and the light of each step, of a profile made of a matrix and curves.
fn read_icc(icc: &[u8]) -> Option<(Matrix, [[f32; 256]; 3])> {
    if icc.get(16..20)? != b"RGB " {
        return None;
    }
    let tag = |name: &[u8; 4]| {
        let count = word(icc, 128)?.min(200) as usize;
        let entry = (0..count).map(|i| 132 + i * 12).find(|at| icc.get(*at..at + 4) == Some(name))?;
        let (at, size) = (word(icc, entry + 4)? as usize, word(icc, entry + 8)? as usize);
        icc.get(at..at.checked_add(size)?)
    };
    let mut matrix = [[0.0; 3]; 3];
    for (column, name) in [b"rXYZ", b"gXYZ", b"bXYZ"].into_iter().enumerate() {
        let data = tag(name)?;
        for (row, line) in matrix.iter_mut().enumerate() {
            line[column] = fixed(data, 8 + row * 4)?;
        }
    }
    Some((matrix, [curve(tag(b"rTRC")?)?, curve(tag(b"gTRC")?)?, curve(tag(b"bTRC")?)?]))
}

fn curve(data: &[u8]) -> Option<[f32; 256]> {
    let steps = |f: &dyn Fn(f64) -> f64| std::array::from_fn(|i| f(i as f64 / 255.0).clamp(0.0, 1.0) as f32);
    match data.get(..4)? {
        b"curv" => {
            let count = word(data, 8)? as usize;
            let entry = |i: usize| data.get(12 + i * 2..14 + i * 2).map(|b| f64::from(u16::from_be_bytes([b[0], b[1]])));
            match count {
                0 => Some(steps(&|v| v)),
                1 => { let power = entry(0)? / 256.0; Some(steps(&|v| v.powf(power))) }
                _ => {
                    entry(count - 1)?;
                    Some(steps(&|v| {
                        let at = v * (count - 1) as f64;
                        let (low, part) = (at.floor() as usize, at.fract());
                        let value = |i: usize| entry(i.min(count - 1)).unwrap_or_default() / 65_535.0;
                        value(low) * (1.0 - part) + value(low + 1) * part
                    }))
                }
            }
        }
        b"para" => {
            let kind = u16::from_be_bytes([*data.get(8)?, *data.get(9)?]);
            let n = |i: usize| fixed(data, 12 + i * 4);
            let (g, a, b) = (n(0)?, n(1).unwrap_or(1.0), n(2).unwrap_or(0.0));
            let rise = move |v: f64| (a * v + b).max(0.0).powf(g);
            match kind {
                0 => Some(steps(&|v| v.powf(g))),
                1 => Some(steps(&|v| if v >= -b / a { rise(v) } else { 0.0 })),
                2 => { let c = n(3)?; Some(steps(&|v| if v >= -b / a { rise(v) + c } else { c })) }
                3 => { let (c, d) = (n(3)?, n(4)?); Some(steps(&|v| if v >= d { rise(v) } else { c * v })) }
                4 => { let (c, d, e, f) = (n(3)?, n(4)?, n(5)?, n(6)?); Some(steps(&|v| if v >= d { rise(v) + e } else { c * v + f })) }
                _ => None,
            }
        }
        _ => None,
    }
}

/// The profile files with Display P3 pixels carry.
pub fn p3_icc() -> Vec<u8> {
    let number = |v: f64| ((v * 65_536.0).round() as i32).to_be_bytes();
    let numbers = |kind: &[u8; 4], list: &[f64]| [&kind[..], &[0; 4]].into_iter().flatten().copied().chain(list.iter().flat_map(|v| number(*v))).collect::<Vec<u8>>();
    let words = |text: &str| {
        let letters: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        let head = [1_u32, 12].map(u32::to_be_bytes).concat();
        [b"mluc\0\0\0\0", &head[..], b"enUS", &(letters.len() as u32).to_be_bytes(), &28_u32.to_be_bytes(), &letters].concat()
    };
    let column = |at: usize| numbers(b"XYZ ", &P3.map(|row| row[at]));
    let mut light = b"para\0\0\0\0\0\x03\0\0".to_vec();
    light.extend([2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.040_45].into_iter().flat_map(number));
    let tags: [(&[u8; 4], Vec<u8>); 10] = [
        (b"desc", words("Display P3")), (b"cprt", words("CC0")), (b"wtpt", numbers(b"XYZ ", &[0.964_2, 1.0, 0.824_9])),
        (b"chad", numbers(b"sf32", &[1.047_88, 0.022_92, -0.050_22, 0.029_59, 0.990_48, -0.017_07, -0.009_25, 0.015_08, 0.751_68])),
        (b"rXYZ", column(0)), (b"gXYZ", column(1)), (b"bXYZ", column(2)), (b"rTRC", light.clone()), (b"gTRC", light.clone()), (b"bTRC", light),
    ];
    let (mut list, mut data) = ((tags.len() as u32).to_be_bytes().to_vec(), Vec::new());
    let start = 128 + 4 + tags.len() * 12;
    for (name, tag) in &tags {
        list.extend([&name[..], &((start + data.len()) as u32).to_be_bytes(), &(tag.len() as u32).to_be_bytes()].concat());
        data.extend(tag);
        data.resize(data.len().next_multiple_of(4), 0);
    }
    let mut out = vec![0; 128];
    out[..4].copy_from_slice(&((start + data.len()) as u32).to_be_bytes());
    out[8..12].copy_from_slice(&[4, 0x40, 0, 0]);
    out[12..24].copy_from_slice(b"mntrRGB XYZ ");
    out[24..36].copy_from_slice(&[0x07, 0xEB, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0]);
    out[36..40].copy_from_slice(b"acsp");
    out[68..80].copy_from_slice(&[0.964_2, 1.0, 0.824_9].map(number).concat());
    [out, list, data].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_move_between_the_spaces() {
        let red = convert(Rgba([1.0, 0.0, 0.0, 0.5]), Profile::Srgb, Profile::DisplayP3);
        // The value browsers and design programs give for sRGB red.
        for (value, known) in red.0.into_iter().zip([0.917_5, 0.200_3, 0.138_6, 0.5]) {
            assert!((value - known).abs() < 0.001, "{red:?}");
        }
        let back = convert(red, Profile::DisplayP3, Profile::Srgb);
        assert!(back.0.into_iter().zip([1.0, 0.0, 0.0, 0.5]).all(|(a, b)| (a - b).abs() < 0.002), "{back:?}");
        assert!(is_common(red) && !is_common(Rgba([1.0, 0.0, 0.0, 1.0])));
        assert_eq!(within(Rgba([1.0, 0.0, 0.0, 1.0]), Profile::DisplayP3, Profile::Srgb).0, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(convert(red, Profile::Legacy, Profile::Srgb), red);
        assert_eq!(css_p3(Rgba([1.0, 0.25, 0.0, 1.0]), 0.5), "color(display-p3 1 0.25 0 / 0.5)");
    }

    #[test]
    fn pictures_are_read_by_their_profile() {
        let icc = p3_icc();
        assert!(Shift::new(Some(&icc), Profile::DisplayP3).is_none(), "nothing to change");
        assert!(Shift::new(None, Profile::Srgb).is_none());
        assert!(Shift::new(Some(b"damaged"), Profile::Legacy).is_none());
        // What a P3 camera calls a full red is beyond sRGB, a gray is the same in both.
        let shift = Shift::new(Some(&icc), Profile::Srgb).unwrap();
        assert_eq!([shift.apply([255, 0, 0]), shift.apply([128, 128, 128]), shift.apply([255; 3])], [[255, 0, 0], [128, 128, 128], [255; 3]]);
        assert_eq!(shift.apply([234, 51, 35]), [255, 0, 0]);
        let other = Shift::new(None, Profile::DisplayP3).unwrap();
        assert_eq!(other.apply([255, 0, 0]), [234, 51, 35]);
        for end in 0..icc.len() {
            let _ = Shift::new(Some(&icc[..end]), Profile::Srgb);
        }
    }
}
