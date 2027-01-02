//! Small pieces of XML used everywhere.

use crate::{color, node::Profile, node::Rgba};

/// Text safe inside elements and attributes, without the characters XML does not allow.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push_str(&format!("&#{};", c as u32)),
            c if c < ' ' || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

pub fn emu(value: f64) -> i64 {
    value.round() as i64
}

/// Degrees in the 60000ths DrawingML counts.
pub fn angle(degrees: f64) -> i64 {
    (degrees.rem_euclid(360.0) * 60_000.0).round() as i64 % 21_600_000
}

pub fn hex(rgba: Rgba, from: Profile) -> String {
    let [r, g, b, _] = color::within(rgba, from, Profile::default()).0.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("{r:02X}{g:02X}{b:02X}")
}

pub fn color(rgba: Rgba, alpha: f32, from: Profile) -> String {
    let alpha = (f64::from(rgba.0[3] * alpha).clamp(0.0, 1.0) * 100_000.0).round() as u32;
    let value = hex(rgba, from);
    if alpha >= 100_000 {
        format!(r#"<a:srgbClr val="{value}"/>"#)
    } else {
        format!(r#"<a:srgbClr val="{value}"><a:alpha val="{alpha}"/></a:srgbClr>"#)
    }
}
