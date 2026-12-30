use super::color_ok;
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{Error, MapAccess, SeqAccess, Visitor},
};
use std::{fmt, num::NonZeroU16};

pub(crate) const BLENDS: [&str; 15] = [
    "multiply",
    "screen",
    "overlay",
    "darken",
    "lighten",
    "color-dodge",
    "color-burn",
    "hard-light",
    "soft-light",
    "difference",
    "exclusion",
    "hue",
    "saturation",
    "color",
    "luminosity",
];

// A plain string is the legacy diagonal end color.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub(crate) enum Gradient {
    Hex(String),
    Fill(Box<Fill>),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Fill {
    #[serde(flatten)]
    geometry: Geometry,
    end: String,
    stops: Vec<Stop>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_opacity: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end_opacity: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Geometry {
    Linear { angle: u16 },
    Radial { x: u8, y: u8, size: u16 },
    Angular { x: u8, y: u8, angle: u16 },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Stop {
    at: u8,
    color: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    opacity: Option<u8>,
}

// Read by hand: derived untagged/tagged readers buffer input and bloat the wasm.
fn put<'de, A: MapAccess<'de>, T: Deserialize<'de>>(
    slot: &mut Option<T>,
    map: &mut A,
) -> Result<(), A::Error> {
    match slot.replace(map.next_value()?) {
        None => Ok(()),
        Some(_) => Err(Error::custom("duplicate field")),
    }
}

impl<'de> Deserialize<'de> for Gradient {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(GradientVisitor)
    }
}

struct GradientVisitor;

impl<'de> Visitor<'de> for GradientVisitor {
    type Value = Gradient;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a color or a fill object")
    }
    fn visit_str<E: Error>(self, end: &str) -> Result<Gradient, E> {
        Ok(Gradient::Hex(end.into()))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Gradient, A::Error> {
        let (mut kind, mut end) = (None::<String>, None::<String>);
        let (mut angle, mut size) = (None::<u16>, None::<u16>);
        let (mut x, mut y) = (None::<u8>, None::<u8>);
        let (mut start_opacity, mut end_opacity) = (None::<u8>, None::<u8>);
        let mut stops = None::<Stops>;
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "kind" => put(&mut kind, &mut map)?,
                "end" => put(&mut end, &mut map)?,
                "angle" => put(&mut angle, &mut map)?,
                "size" => put(&mut size, &mut map)?,
                "x" => put(&mut x, &mut map)?,
                "y" => put(&mut y, &mut map)?,
                "stops" => put(&mut stops, &mut map)?,
                "startOpacity" => put(&mut start_opacity, &mut map)?,
                "endOpacity" => put(&mut end_opacity, &mut map)?,
                _ => return Err(Error::custom("unknown field")),
            }
        }
        let (Some(kind), Some(end), Some(Stops(stops))) = (kind, end, stops) else {
            return Err(Error::custom("missing field"));
        };
        let geometry = match (kind.as_str(), angle, x, y, size) {
            ("linear", Some(angle), None, None, None) => Geometry::Linear { angle },
            ("radial", None, Some(x), Some(y), Some(size)) => Geometry::Radial { x, y, size },
            ("angular", Some(angle), Some(x), Some(y), None) => Geometry::Angular { x, y, angle },
            _ => return Err(Error::custom("invalid fill")),
        };
        Ok(Gradient::Fill(Box::new(Fill {
            geometry,
            end,
            stops,
            start_opacity,
            end_opacity,
        })))
    }
}

struct Stops(Vec<Stop>);

impl<'de> Deserialize<'de> for Stops {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_seq(StopsVisitor)
    }
}

struct StopsVisitor;

impl<'de> Visitor<'de> for StopsVisitor {
    type Value = Stops;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("up to 6 stops")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Stops, A::Error> {
        let mut stops = Vec::new();
        while let Some(stop) = seq.next_element()? {
            if stops.len() == 6 {
                return Err(Error::custom("too many stops"));
            }
            stops.push(stop);
        }
        Ok(Stops(stops))
    }
}

impl<'de> Deserialize<'de> for Stop {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_map(StopVisitor)
    }
}

struct StopVisitor;

impl<'de> Visitor<'de> for StopVisitor {
    type Value = Stop;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a stop object")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Stop, A::Error> {
        let (mut at, mut color, mut opacity) = (None, None, None);
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "at" => put(&mut at, &mut map)?,
                "color" => put(&mut color, &mut map)?,
                "opacity" => put(&mut opacity, &mut map)?,
                _ => return Err(Error::custom("unknown field")),
            }
        }
        match (at, color) {
            (Some(at), Some(color)) => Ok(Stop { at, color, opacity }),
            _ => Err(Error::custom("missing field")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub(crate) struct Border {
    color: String,
    width: u8,
    opacity: u8,
    align: String,
}

impl Border {
    /// How far the border reaches beyond the layer edge.
    pub(crate) fn outer(&self) -> f64 {
        match self.align.as_str() {
            "center" => f64::from(self.width) / 2.,
            "outside" => f64::from(self.width),
            _ => 0.,
        }
    }

    pub(crate) fn inner(&self) -> f64 {
        f64::from(self.width) - self.outer()
    }

    pub(crate) fn valid(&self) -> bool {
        color_ok(&self.color)
            && (1..=128).contains(&self.width)
            && (1..=100).contains(&self.opacity)
            && matches!(self.align.as_str(), "inside" | "center" | "outside")
    }
}

// Hand-written so that arrays are not accepted in place of the object.
impl<'de> Deserialize<'de> for Border {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_map(BorderVisitor)
    }
}

struct BorderVisitor;

impl<'de> Visitor<'de> for BorderVisitor {
    type Value = Border;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a border object")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Border, A::Error> {
        let (mut color, mut width, mut opacity, mut align) = (None, None, None, None);
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "color" => put(&mut color, &mut map)?,
                "width" => put(&mut width, &mut map)?,
                "opacity" => put(&mut opacity, &mut map)?,
                "align" => put(&mut align, &mut map)?,
                _ => return Err(Error::custom("unknown field")),
            }
        }
        match (color, width, opacity, align) {
            (Some(color), Some(width), Some(opacity), Some(align)) => Ok(Border {
                color,
                width,
                opacity,
                align,
            }),
            _ => Err(Error::custom("missing field")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Glass {
    blur: u8,
    refraction: u8,
    highlight: u8,
    tint: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    light_angle: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dispersion: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    magnification: Option<NonZeroU16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    saturation: Option<u8>,
}

impl Glass {
    pub(crate) fn valid(&self) -> bool {
        self.blur <= 64
            && self.refraction <= 100
            && self.highlight <= 100
            && self.tint <= 100
            && self.light_angle.is_none_or(|a| a < 360)
            && self.dispersion.is_none_or(|d| d <= 100)
            && self
                .magnification
                .is_none_or(|m| (100..=300).contains(&m.get()))
            && self.saturation.is_none_or(|s| s <= 200)
    }
}

// Hand-written so that arrays are not accepted in place of the object.
impl<'de> Deserialize<'de> for Glass {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_map(GlassVisitor)
    }
}

struct GlassVisitor;

impl<'de> Visitor<'de> for GlassVisitor {
    type Value = Glass;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a glass object")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Glass, A::Error> {
        let (mut blur, mut refraction, mut highlight, mut tint) = (None, None, None, None);
        let (mut light_angle, mut dispersion, mut magnification) = (None, None, None);
        let mut saturation = None;
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "blur" => put(&mut blur, &mut map)?,
                "refraction" => put(&mut refraction, &mut map)?,
                "highlight" => put(&mut highlight, &mut map)?,
                "tint" => put(&mut tint, &mut map)?,
                "lightAngle" => put(&mut light_angle, &mut map)?,
                "dispersion" => put(&mut dispersion, &mut map)?,
                "magnification" => put(&mut magnification, &mut map)?,
                "saturation" => put(&mut saturation, &mut map)?,
                _ => return Err(Error::custom("unknown field")),
            }
        }
        match (blur, refraction, highlight, tint) {
            (Some(blur), Some(refraction), Some(highlight), Some(tint)) => Ok(Glass {
                blur,
                refraction,
                highlight,
                tint,
                light_angle,
                dispersion,
                magnification,
                saturation,
            }),
            _ => Err(Error::custom("missing field")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub(crate) struct InnerShadow {
    color: String,
    opacity: u8,
    x: i16,
    y: i16,
    blur: u8,
    spread: u8,
}

impl InnerShadow {
    pub(crate) fn valid(&self) -> bool {
        color_ok(&self.color)
            && (1..=100).contains(&self.opacity)
            && self.x.unsigned_abs() <= 128
            && self.y.unsigned_abs() <= 128
            && self.blur <= 64
            && self.spread <= 64
    }
}

// Hand-written so that arrays are not accepted in place of the object.
impl<'de> Deserialize<'de> for InnerShadow {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_map(InnerShadowVisitor)
    }
}

struct InnerShadowVisitor;

impl<'de> Visitor<'de> for InnerShadowVisitor {
    type Value = InnerShadow;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("an inner shadow object")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<InnerShadow, A::Error> {
        let (mut color, mut opacity, mut x, mut y, mut blur, mut spread) =
            (None, None, None, None, None, None);
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "color" => put(&mut color, &mut map)?,
                "opacity" => put(&mut opacity, &mut map)?,
                "x" => put(&mut x, &mut map)?,
                "y" => put(&mut y, &mut map)?,
                "blur" => put(&mut blur, &mut map)?,
                "spread" => put(&mut spread, &mut map)?,
                _ => return Err(Error::custom("unknown field")),
            }
        }
        match (color, opacity, x, y, blur, spread) {
            (Some(color), Some(opacity), Some(x), Some(y), Some(blur), Some(spread)) => {
                Ok(InnerShadow {
                    color,
                    opacity,
                    x,
                    y,
                    blur,
                    spread,
                })
            }
            _ => Err(Error::custom("missing field")),
        }
    }
}

impl Gradient {
    pub(crate) fn valid(&self) -> bool {
        let Self::Fill(fill) = self else {
            return matches!(self, Self::Hex(end) if color_ok(end));
        };
        let geometry = match fill.geometry {
            Geometry::Linear { angle } => angle < 360,
            Geometry::Radial { x, y, size } => x <= 100 && y <= 100 && (1..=200).contains(&size),
            Geometry::Angular { x, y, angle } => x <= 100 && y <= 100 && angle < 360,
        };
        let opacity = |value: Option<u8>| value.is_none_or(|o| o <= 100);
        geometry
            && color_ok(&fill.end)
            && opacity(fill.start_opacity)
            && opacity(fill.end_opacity)
            && fill.stops.len() <= 6
            && fill
                .stops
                .iter()
                .all(|s| (1..=99).contains(&s.at) && color_ok(&s.color) && opacity(s.opacity))
            && fill.stops.windows(2).all(|pair| pair[0].at < pair[1].at)
    }
}
