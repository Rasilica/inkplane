//! What this editor keeps with layers beyond Figma's format: how a control behaves, how a slide
//! gives way to the next, where a design stands. Each is one JSON value with a check of its own.

use crate::{
    api::{Named, color},
    doc::Result,
    node::{Easing, Node, Text, Transition},
};
use serde_json::Value;
use std::sync::Arc;

/// The shape a value has to have.
pub enum Is {
    Flag,
    Number(f64, f64),
    /// At most this many characters, and at least one.
    Text(usize),
    /// The same, or nothing at all.
    Words(usize),
    One(&'static [&'static str]),
    Color,
    Easing,
    Transition,
    /// Something with rules of its own.
    Checked(fn(&Value, &str) -> Result<()>),
    /// At most this many.
    List(&'static Is, usize),
    /// Every key names something, with values of one kind.
    Map(&'static Is, usize),
    /// A `?` after a name marks what may be missing.
    Object(&'static [(&'static str, Is)]),
}

/// Characters of the largest value, which keeps one layer from filling a document.
const LARGEST: usize = 400_000;

impl Is {
    pub fn check(&self, value: &Value, what: &str) -> Result<()> {
        let fail = |wanted: &str| Err(format!("{what} has to be {wanted}"));
        match self {
            Self::Flag if !value.is_boolean() => fail("true or false"),
            Self::Number(least, most) => match value.as_f64() {
                Some(n) if (*least..=*most).contains(&n) => Ok(()),
                _ => fail(&format!("a number from {least} to {most}")),
            },
            Self::Text(most) | Self::Words(most) => match value.as_str() {
                None => fail("a text"),
                Some("") if matches!(self, Self::Text(_)) => fail("a text"),
                Some(text) if text.chars().count() > *most => fail(&format!("at most {most} characters long")),
                Some(_) => Ok(()),
            },
            Self::One(names) if value.as_str().is_none_or(|v| !names.contains(&v)) => fail(&format!("one of {}", names.join(", "))),
            Self::Color => color(value, what).map(|_| ()),
            Self::Checked(check) => check(value, what),
            Self::Easing => <Easing as Named>::read(value, what).map(|_| ()),
            Self::Transition => <Transition as Named>::read(value, what).map(|_| ()),
            Self::List(is, most) => {
                let Some(list) = value.as_array() else { return fail("a list") };
                if list.len() > *most {
                    return fail(&format!("a list of at most {most}"));
                }
                list.iter().enumerate().try_for_each(|(i, one)| is.check(one, &format!("{what}[{i}]")))
            }
            Self::Map(is, most) => {
                let Some(map) = value.as_object() else { return fail("an object") };
                if map.len() > *most {
                    return fail(&format!("an object with at most {most} entries"));
                }
                map.iter().try_for_each(|(key, one)| is.check(one, &format!("{what}.{key}")))
            }
            Self::Object(fields) => {
                let Some(map) = value.as_object() else { return fail("an object") };
                let name = |field: &str| field.trim_end_matches('?').to_string();
                if let Some(odd) = map.keys().find(|key| fields.iter().all(|(f, _)| name(f) != **key)) {
                    let known: Vec<_> = fields.iter().map(|(f, _)| name(f)).collect();
                    return Err(format!("{what} has no `{odd}`; it takes {}", known.join(", ")));
                }
                fields.iter().try_for_each(|(field, is)| match map.get(&name(field)) {
                    Some(value) => is.check(value, &format!("{what}.{}", name(field))),
                    None if field.ends_with('?') => Ok(()),
                    None => Err(format!("{what} needs `{field}`")),
                })
            }
            _ => Ok(()),
        }
    }
}

/// Properties a layer can have beside those of the format, by their public name.
pub const KEYS: &[(&str, Is)] = &[
    (
        "slide",
        Is::Object(&[
            ("skipped?", Is::Flag),
            ("notes?", Is::Words(20_000)),
            ("transition?", Is::Transition),
            ("duration?", Is::Number(0.0, 10.0)),
            ("easing?", Is::Easing),
            // Seconds until the next slide comes by itself.
            ("delay?", Is::Number(0.0, 600.0)),
        ]),
    ),
    (
        "appears",
        Is::Object(&[
            ("style", Is::One(&["FADE", "SLIDE_FROM_LEFT", "SLIDE_FROM_RIGHT", "SLIDE_FROM_TOP", "SLIDE_FROM_BOTTOM"])),
            ("phase?", Is::One(&["IN", "OUT"])),
            ("trigger?", Is::One(&["ON_CLICK", "AFTER_PREVIOUS"])),
            ("duration?", Is::Number(0.0, 10.0)),
            ("easing?", Is::Easing),
            ("order?", Is::Number(0.0, 1e6)),
        ]),
    ),
    // What scripts keep with a layer, by their own keys.
    ("pluginData", Is::Map(&Is::Words(100_000), 200)),
    ("webPage", Is::Checked(|value, _| crate::import::html::web::check(value))),
    ("behaviour", crate::control::SHAPE),
    ("spec", crate::spec::SHAPE),
    ("block", crate::spec::BLOCK),
    (crate::board::BOARD, crate::board::BOARD_SHAPE),
    (crate::board::CONNECTOR, crate::board::CONNECTOR_SHAPE),
    (crate::board::TOPIC, crate::board::TOPIC_SHAPE),
    (crate::motion::MOTION, crate::motion::MOTION_SHAPE),
    (crate::motion::TIMELINE, crate::motion::TIMELINE_SHAPE),
];

/// Of the document itself.
const OF_DOCUMENT: &[(&str, Is)] = &[(crate::status::LIST, Is::List(&Is::Object(&[("id", Is::Text(60)), ("name", Is::Text(100)), ("color", Is::Color)]), 30))];
/// Known by other means than their own name.
const KEPT: &[(&str, Is)] = &[("status", Is::Text(60))];

impl Node {
    /// A value this editor keeps with the layer.
    pub fn own(&self, key: &str) -> Option<Value> {
        self.extra.own.iter().find(|(k, _)| &**k == key).and_then(|(_, json)| serde_json::from_str(json).ok())
    }

    pub fn has_own(&self, key: &str) -> bool {
        self.extra.own.iter().any(|(k, _)| &**k == key)
    }

    /// Keep a value, or drop it with null.
    pub fn set_own(&mut self, key: &str, value: &Value) -> Result<()> {
        let (_, is) = KEYS.iter().chain(OF_DOCUMENT).chain(KEPT).find(|(k, _)| *k == key).ok_or_else(|| format!("a layer has no property `{key}`"))?;
        let kept = self.extra.own.iter().filter(|(k, _)| &**k != key).cloned();
        self.extra_mut().own = if value.is_null() {
            kept.collect()
        } else {
            is.check(value, key)?;
            let json = value.to_string();
            if json.len() > LARGEST {
                return Err(format!("{key} is too large to keep with a layer"));
            }
            kept.chain([(Text::from(key), Arc::from(json))]).collect()
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn values_are_checked_and_errors_say_where() {
        let mut node = Node::new(crate::node::Kind::Frame, "Slide");
        let slide = json!({"notes": "Hello", "transition": "DISSOLVE", "duration": 0.4, "easing": "OUT_CUBIC"});
        node.set_own("slide", &slide).unwrap();
        assert_eq!(node.own("slide"), Some(slide.clone()));
        for (bad, says) in [
            (json!({"note": "x"}), "slide has no `note`"),
            (json!({"skipped": 1}), "slide.skipped has to be true or false"),
            (json!({"transition": "SPIN"}), "slide.transition cannot be `SPIN`"),
            (json!({"duration": 99}), "a number from 0 to 10"),
            (json!([]), "slide has to be an object"),
        ] {
            let error = node.set_own("slide", &bad).unwrap_err();
            assert!(error.contains(says), "{error}");
        }
        // What was wrong changed nothing.
        assert_eq!(node.own("slide"), Some(slide));
        assert!(node.set_own("appears", &json!({})).unwrap_err().contains("appears needs `style`"));
        node.set_own("slide", &Value::Null).unwrap();
        assert!(node.extra.own.is_empty() && node.set_own("other", &json!(1)).is_err());
    }
}
