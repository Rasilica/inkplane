//! CSS lengths, math functions and colors.

use super::css::split;

/// What relative units stand for. `full` is what 100% means, when that is known.
#[derive(Clone, Copy)]
pub struct Units {
    pub em: f32,
    pub viewport: super::Viewport,
    pub full: Option<f32>,
}

const ROOT: f32 = 16.0;

/// `name(inside)` when `s` is one whole call.
pub fn call(s: &str) -> Option<(&str, &str)> {
    let (name, rest) = s.split_once('(')?;
    Some((name.trim(), rest.strip_suffix(')')?))
}

pub fn words(s: &str) -> Vec<&str> {
    split(s, char::is_whitespace).into_iter().filter(|w| !w.is_empty()).collect()
}

pub fn commas(s: &str) -> Vec<&str> {
    split(s, |c| c == ',').into_iter().map(str::trim).collect()
}

pub fn px(s: &str, u: Units) -> Option<f32> {
    math(s.trim(), u, 0).filter(|n| n.is_finite()).map(|n| n.clamp(-1e6, 1e6))
}

fn math(s: &str, u: Units, depth: usize) -> Option<f32> {
    if depth > 24 || s.len() > 1000 {
        return None;
    }
    if let Some((name, inside)) = call(s) {
        let args = || commas(inside).iter().map(|a| math(a, u, depth + 1)).collect::<Option<Vec<_>>>();
        return match name.to_ascii_lowercase().as_str() {
            "calc" | "" => math(inside.trim(), u, depth + 1),
            "min" => args()?.into_iter().reduce(f32::min),
            "max" => args()?.into_iter().reduce(f32::max),
            "clamp" => args().filter(|a| a.len() == 3).map(|a| a[1].min(a[2]).max(a[0])),
            _ => None,
        };
    }
    let parts = words(s);
    if parts.len() > 1 {
        // Sums bind loosest, so they are split off last.
        for ops in [["+", "-"], ["*", "/"]] {
            if let Some(i) = parts.iter().rposition(|p| ops.contains(p)) {
                let a = math(&parts[..i].join(" "), u, depth + 1)?;
                let b = math(&parts[i + 1..].join(" "), u, depth + 1)?;
                return Some(match parts[i] { "+" => a + b, "-" => a - b, "*" => a * b, _ => a / b });
            }
        }
        return None;
    }
    let at = s.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(s.len());
    let n: f32 = s[..at].parse().ok()?;
    Some(match s[at..].to_ascii_lowercase().as_str() {
        "" | "px" => n,
        "rem" => n * ROOT,
        "em" => n * u.em,
        "ch" | "ex" => n * u.em * 0.5,
        "pt" => n * 4.0 / 3.0,
        "pc" => n * 16.0,
        "in" => n * 96.0,
        "cm" => n * 96.0 / 2.54,
        "mm" => n * 96.0 / 25.4,
        "vw" | "svw" | "lvw" | "dvw" => n * u.viewport.width / 100.0,
        "vh" | "svh" | "lvh" | "dvh" => n * u.viewport.height / 100.0,
        "vmin" => n * u.viewport.width.min(u.viewport.height) / 100.0,
        "vmax" => n * u.viewport.width.max(u.viewport.height) / 100.0,
        "%" => n * u.full? / 100.0,
        _ => return None,
    })
}

const NAMED: &[(&str, u32)] = &[
    ("black", 0), ("white", 0xffffff), ("red", 0xff0000), ("green", 0x008000), ("blue", 0x0000ff), ("yellow", 0xffff00),
    ("gray", 0x808080), ("grey", 0x808080), ("silver", 0xc0c0c0), ("maroon", 0x800000), ("olive", 0x808000), ("lime", 0x00ff00),
    ("aqua", 0x00ffff), ("cyan", 0x00ffff), ("teal", 0x008080), ("navy", 0x000080), ("fuchsia", 0xff00ff), ("magenta", 0xff00ff),
    ("purple", 0x800080), ("orange", 0xffa500), ("pink", 0xffc0cb), ("brown", 0xa52a2a), ("gold", 0xffd700), ("indigo", 0x4b0082),
    ("violet", 0xee82ee), ("coral", 0xff7f50), ("salmon", 0xfa8072), ("tomato", 0xff6347), ("crimson", 0xdc143c),
    ("lightgray", 0xd3d3d3), ("lightgrey", 0xd3d3d3), ("darkgray", 0xa9a9a9), ("dimgray", 0x696969), ("whitesmoke", 0xf5f5f5),
    ("slategray", 0x708090), ("steelblue", 0x4682b4), ("royalblue", 0x4169e1), ("skyblue", 0x87ceeb), ("beige", 0xf5f5dc),
    ("ivory", 0xfffff0), ("khaki", 0xf0e68c), ("lavender", 0xe6e6fa), ("plum", 0xdda0dd), ("orchid", 0xda70d6),
    ("turquoise", 0x40e0d0), ("darkblue", 0x00008b), ("darkgreen", 0x006400), ("darkred", 0x8b0000), ("lightblue", 0xadd8e6),
];

fn srgb(x: f32) -> f32 {
    if x <= 0.0031308 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
}

fn oklab(l: f32, a: f32, b: f32) -> [f32; 3] {
    let cube = |x: f32, y: f32| (l + x * a + y * b).powi(3);
    let (l_, m, s) = (cube(0.396_337_8, 0.215_803_76), cube(-0.105_561_346, -0.063_854_17), cube(-0.089_484_18, -1.291_485_5));
    [srgb(4.076_741_7 * l_ - 3.307_711_6 * m + 0.230_969_94 * s), srgb(-1.268_438 * l_ + 2.609_757_4 * m - 0.341_319_4 * s), srgb(-0.004_196_086 * l_ - 0.703_418_6 * m + 1.707_614_7 * s)]
}

fn hsl(h: f32, s: f32, l: f32) -> [f32; 3] {
    [0.0, 8.0, 4.0].map(|n| {
        let k = (n + h / 30.0).rem_euclid(12.0);
        l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    })
}

fn function(name: &str, inside: &str) -> Option<[f32; 4]> {
    let parts: Vec<&str> = inside.split([' ', ',', '/']).filter(|p| !p.is_empty()).collect();
    // `whole` is what 100% stands for.
    let num = |i: usize, whole: f32| -> Option<f32> {
        let p: &str = parts.get(i)?;
        match p.strip_suffix('%') {
            Some(v) => v.parse::<f32>().ok().map(|v| v * whole / 100.0),
            None if p == "none" => Some(0.0),
            None => p.trim_end_matches("deg").parse().ok(),
        }
    };
    let alpha = if parts.len() > 3 { num(3, 1.0)? } else { 1.0 };
    let rgb = match name {
        "rgb" | "rgba" => [num(0, 255.0)? / 255.0, num(1, 255.0)? / 255.0, num(2, 255.0)? / 255.0],
        "hsl" | "hsla" => hsl(num(0, 360.0)?, num(1, 100.0)? / 100.0, num(2, 100.0)? / 100.0),
        "hwb" => {
            let (w, b) = (num(1, 100.0)? / 100.0, num(2, 100.0)? / 100.0);
            let sum = (w + b).max(1.0);
            hsl(num(0, 360.0)?, 1.0, 0.5).map(|c| c * (1.0 - w / sum - b / sum) + w / sum)
        }
        "oklab" => oklab(num(0, 1.0)?, num(1, 0.4)?, num(2, 0.4)?),
        "oklch" => {
            let (l, c, h) = (num(0, 1.0)?, num(1, 0.4)?, num(2, 360.0)?.to_radians());
            oklab(l, c * h.cos(), c * h.sin())
        }
        _ => return None,
    };
    Some([rgb[0], rgb[1], rgb[2], alpha])
}

/// A color as `#RRGGBBAA`. `current` is what `currentColor` stands for.
pub fn color(s: &str, current: &str) -> Option<String> {
    let s = s.trim().to_ascii_lowercase();
    let hex = |c: [f32; 4]| {
        let [r, g, b, a] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    };
    if s == "currentcolor" {
        return Some(current.to_owned());
    }
    if s == "transparent" {
        return Some("#00000000".into());
    }
    if let Some(d) = s.strip_prefix('#').filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit())) {
        let long: String = match d.len() { 3 | 4 => d.chars().flat_map(|c| [c, c]).collect(), _ => d.into() };
        let full = match long.len() { 6 => long + "ff", 8 => long, _ => return None };
        return Some(format!("#{}", full.to_ascii_uppercase()));
    }
    if let Some((name, inside)) = call(&s) {
        return function(name, inside).map(hex);
    }
    let found = NAMED.iter().find(|n| n.0 == s)?;
    Some(format!("#{:06X}FF", found.1))
}
