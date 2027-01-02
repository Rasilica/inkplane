//! Permanent node identity: the session that created a node and a counter within it.

use std::{fmt, str::FromStr};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id {
    pub session: u32,
    pub local: u32,
}

impl Id {
    /// The document root in every file.
    pub const ROOT: Id = Id::new(0, 0);
    /// No node. Used as the parent of the root.
    pub const NONE: Id = Id::new(u32::MAX, u32::MAX);
    /// Session of nodes that exist only inside an expanded instance.
    pub const VIRTUAL: u32 = u32::MAX - 1;

    pub const fn new(session: u32, local: u32) -> Self {
        Self { session, local }
    }

    pub fn is_none(self) -> bool {
        self == Self::NONE
    }

    pub fn is_virtual(self) -> bool {
        self.session == Self::VIRTUAL
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.session, self.local)
    }
}

impl FromStr for Id {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        text.split_once(':')
            .and_then(|(s, l)| Some(Self::new(s.parse().ok()?, l.parse().ok()?)))
            .ok_or_else(|| format!("`{text}` is not a node id such as 1:23"))
    }
}

impl serde::Serialize for Id {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for Id {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = <std::borrow::Cow<'de, str>>::deserialize(d)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_form_round_trips_and_rejects_garbage() {
        let id = Id::new(12, 345);
        assert_eq!(id.to_string().parse::<Id>().unwrap(), id);
        for bad in ["", "1", "1:", ":2", "a:b", "1:2:3", "-1:2"] {
            assert!(bad.parse::<Id>().is_err(), "{bad}");
        }
    }
}
