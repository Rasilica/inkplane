use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::{fmt, ops::Deref};

/// `#RRGGBB` stored inline so layers do not allocate for their color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Color([u8; 7]);

impl Color {
    pub(super) fn as_str(&self) -> &str {
        // Only the visitor constructs Color, after color_ok has accepted ASCII.
        std::str::from_utf8(&self.0).expect("color is ASCII")
    }

    pub(super) fn as_bytes(&self) -> &[u8; 7] {
        &self.0
    }
}

impl Deref for Color {
    type Target = str;

    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;

        impl de::Visitor<'_> for Visitor {
            type Value = Color;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a #RRGGBB color")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Color, E> {
                match value.as_bytes().try_into() {
                    Ok(bytes) if super::color_ok(value) => Ok(Color(bytes)),
                    _ => Err(E::custom("invalid layer color")),
                }
            }
        }

        deserializer.deserialize_str(Visitor)
    }
}
