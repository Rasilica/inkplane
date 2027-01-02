//! Reading JSON values with errors that say what was expected.

use crate::{doc::Result, node::*};
use serde_json::{Map, Value};

pub type Object = Map<String, Value>;

pub fn number(value: &Value, what: &str) -> Result<f32> {
    let n = value.as_f64().ok_or_else(|| format!("{what} has to be a number"))?;
    // Past this the coordinates of a layer lose whole pixels.
    if n.is_finite() && n.abs() <= 1e7 { Ok(n as f32) } else { Err(format!("{what} is out of range")) }
}

pub fn positive(value: &Value, what: &str) -> Result<f32> {
    let n = number(value, what)?;
    if n >= 0.0 { Ok(n) } else { Err(format!("{what} cannot be negative")) }
}

pub fn share(value: &Value, what: &str) -> Result<f32> {
    let n = number(value, what)?;
    if (0.0..=1.0).contains(&n) { Ok(n) } else { Err(format!("{what} has to be between 0 and 1")) }
}

pub fn flag(value: &Value, what: &str) -> Result<bool> {
    value.as_bool().ok_or_else(|| format!("{what} has to be true or false"))
}

pub fn text<'a>(value: &'a Value, what: &str) -> Result<&'a str> {
    value.as_str().ok_or_else(|| format!("{what} has to be a text"))
}

pub fn object<'a>(value: &'a Value, what: &str) -> Result<&'a Object> {
    value.as_object().ok_or_else(|| format!("{what} has to be an object"))
}

pub fn list<'a>(value: &'a Value, what: &str) -> Result<&'a [Value]> {
    value.as_array().map(Vec::as_slice).ok_or_else(|| format!("{what} has to be a list"))
}

/// Names that differ between the file format and the public vocabulary, which follows
/// Figma's plugin API.
const RENAMED: &[(&str, &str, &str)] = &[
    ("ExportFormat", "JPEG", "JPG"),
    ("Kind", "CANVAS", "PAGE"),
    ("Kind", "ROUNDED_RECTANGLE", "RECTANGLE"),
    ("Kind", "SYMBOL", "COMPONENT"),
    ("Kind", "REGULAR_POLYGON", "POLYGON"),
    ("Kind", "NONE", "OTHER"),
    ("EffectKind", "FOREGROUND_BLUR", "LAYER_BLUR"),
    ("EffectKind", "GRAIN", "TEXTURE"),
    ("Justify", "SPACE_EVENLY", "SPACE_BETWEEN"),
    ("Justify", "SPACE_BETWEEN", "SPACE_BETWEEN_CSS"),
    ("Justify", "SPACE_EVENLY_CSS", "SPACE_EVENLY"),
    ("BooleanOp", "XOR", "EXCLUDE"),
    ("ScaleMode", "STRETCH", "CROP"),
    ("PropKind", "BOOL", "BOOLEAN"),
    // Files from before there was a choice were made for sRGB.
    ("Profile", "LEGACY", "SRGB"),
    ("ListKind", "PLAIN", "NONE"),
    ("ListKind", "ORDERED_LIST", "ORDERED"),
    ("ListKind", "UNORDERED_LIST", "UNORDERED"),
];

pub trait Named: Copy + 'static {
    const GROUP: &'static str;
    fn options() -> &'static [Self];
    fn wire_name(self) -> &'static str;

    fn public(self) -> &'static str {
        let wire = self.wire_name();
        RENAMED.iter().find(|(g, w, _)| *g == Self::GROUP && *w == wire).map_or(wire, |(_, _, name)| name)
    }

    fn read(value: &Value, what: &str) -> Result<Self> {
        let given = text(value, what)?;
        let found = Self::options().iter().copied().find(|o| o.public().eq_ignore_ascii_case(given));
        found.ok_or_else(|| {
            let names: Vec<_> = Self::options().iter().map(|o| o.public()).collect();
            format!("{what} cannot be `{given}`; use one of {}", names.join(", "))
        })
    }
}

macro_rules! named {
    ($($name:ident)+) => {
        $(impl Named for $name {
            const GROUP: &'static str = stringify!($name);
            fn options() -> &'static [Self] { Self::ALL }
            fn wire_name(self) -> &'static str { self.wire() }
        })+
    };
}

named!(Kind Blend PaintKind ScaleMode EffectKind StrokeAlign Cap Join MaskKind Constraint BooleanOp);
named!(Axis Justify Align SelfAlign TextResize AlignH AlignV TextCase Decoration ListKind StyleKind GuideKind GuideAlign);
named!(VarKind PropKind PropField ExportFormat TrackKind GridAlign NoiseKind Trigger Navigation Connection Transition Easing OverlayPlace Profile);

/// `#RGB`, `#RRGGBB`, `#RRGGBBAA` or `{r, g, b, a}` with parts from 0 to 1.
pub fn color(value: &Value, what: &str) -> Result<Rgba> {
    if let Some(parts) = value.as_object() {
        let part = |key: &str| parts.get(key).map_or(Ok(0.0), |v| share(v, what));
        return Ok(Rgba([part("r")?, part("g")?, part("b")?, parts.get("a").map_or(Ok(1.0), |v| share(v, what))?]));
    }
    let given = text(value, what)?;
    hex(given).ok_or_else(|| format!("{what} cannot be `{given}`; write a color as #RRGGBB or #RRGGBBAA"))
}

pub fn hex(text: &str) -> Option<Rgba> {
    let digits = text.strip_prefix('#')?;
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let wide: String = match digits.len() {
        3 | 4 => digits.chars().flat_map(|c| [c, c]).collect(),
        6 | 8 => digits.into(),
        _ => return None,
    };
    let part = |i: usize| wide.get(i..i + 2).map_or(Some(255), |p| u8::from_str_radix(p, 16).ok());
    Some(Rgba([part(0)?, part(2)?, part(4)?, part(6)?].map(|v| f32::from(v) / 255.0)))
}

pub fn show_color(color: Rgba) -> String {
    let [r, g, b, a] = color.0.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    if a == 255 { format!("#{r:02X}{g:02X}{b:02X}") } else { format!("#{r:02X}{g:02X}{b:02X}{a:02X}") }
}

/// A number without the noise of a 32-bit float.
pub fn round(n: f32) -> Value {
    let value = (f64::from(n) * 1000.0).round() / 1000.0;
    if value.fract() == 0.0 { Value::from(value as i64) } else { Value::from(value) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn colors_round_trip_and_reject_other_text() {
        for given in ["#FF8800", "#10203040", "#FFFFFF"] {
            assert_eq!(show_color(color(&json!(given), "c").unwrap()), given);
        }
        assert_eq!(show_color(hex("#f80").unwrap()), "#FF8800");
        for bad in ["red", "#12", "#GGGGGG", "", "#가나"] {
            assert!(color(&json!(bad), "fill").unwrap_err().contains("fill"), "{bad}");
        }
    }

    #[test]
    fn public_names_round_trip() {
        fn check<T: Named + PartialEq + std::fmt::Debug>() {
            for option in T::options() {
                assert_eq!(T::read(&json!(option.public()), "x").unwrap(), *option);
            }
        }
        check::<Kind>();
        check::<Justify>();
        check::<EffectKind>();
        check::<BooleanOp>();
        check::<ScaleMode>();
        check::<ListKind>();
        let error = BooleanOp::read(&json!("MERGE"), "operation").unwrap_err();
        assert!(error.contains("EXCLUDE") && !error.contains("XOR"));
    }
}
