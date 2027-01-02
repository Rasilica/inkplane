//! What a connector keeps beside its path: the layers it joins and how it runs.

use super::route::Way;
use crate::{
    api::Named as _,
    id::Id,
    node::{Cap, Node},
    own::Is,
};
use kurbo::Vec2;
use serde_json::{Value, json};

pub const KEY: &str = "connector";
/// Names of caps as layers have them.
const CAPS: &[&str] = &["NONE", "ROUND", "SQUARE", "ARROW_LINES", "ARROW_EQUILATERAL", "DIAMOND_FILLED", "TRIANGLE_FILLED", "CIRCLE_FILLED"];
const WAYS: [(&str, Way); 3] = [("STRAIGHT", Way::Straight), ("ELBOWED", Way::Elbow), ("CURVED", Way::Curve)];
const SIDES: [(&str, Side); 4] = [("TOP", Side::Top), ("RIGHT", Side::Right), ("BOTTOM", Side::Bottom), ("LEFT", Side::Left)];
const END: Is = Is::Object(&[("node", Is::Text(40)), ("side?", Is::One(&["AUTO", "TOP", "RIGHT", "BOTTOM", "LEFT"]))]);

pub const SHAPE: Is = Is::Object(&[
    ("start?", END),
    ("end?", END),
    ("line?", Is::One(&["STRAIGHT", "ELBOWED", "CURVED"])),
    ("startCap?", Is::One(CAPS)),
    ("endCap?", Is::One(CAPS)),
    // A text layer, and how far along the line it is.
    ("label?", Is::Text(40)),
    ("labelAt?", Is::Number(0.0, 1.0)),
]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

impl Side {
    pub const ALL: [Self; 4] = [Self::Top, Self::Right, Self::Bottom, Self::Left];

    pub fn out(self) -> Vec2 {
        match self {
            Self::Top => Vec2::new(0.0, -1.0),
            Self::Right => Vec2::new(1.0, 0.0),
            Self::Bottom => Vec2::new(0.0, 1.0),
            Self::Left => Vec2::new(-1.0, 0.0),
        }
    }

    pub fn read(name: &str) -> Option<Self> {
        SIDES.iter().find(|(n, _)| *n == name).map(|(_, side)| *side)
    }

    pub fn name(self) -> &'static str {
        SIDES.iter().find(|(_, s)| *s == self).map_or("AUTO", |(name, _)| name)
    }
}

/// An end at a layer, on a side of it or on the one that suits best.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Joint {
    pub node: Id,
    pub side: Option<Side>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Connector {
    /// A free end stays where the path has it.
    pub ends: [Option<Joint>; 2],
    pub way: Way,
    pub caps: [Cap; 2],
    pub label: Option<Id>,
    pub label_at: f64,
}

impl Default for Connector {
    fn default() -> Self {
        Self { ends: [None; 2], way: Way::Elbow, caps: [Cap::None, Cap::LineArrow], label: None, label_at: 0.5 }
    }
}

impl Connector {
    pub fn of(node: &Node) -> Option<Self> {
        let value = if node.extra.own.is_empty() { None } else { node.own(KEY) }?;
        let named = |key: &str| value[key].as_str();
        let end = |key: &str| {
            let end = &value[key];
            Some(Joint { node: end["node"].as_str()?.parse().ok()?, side: end["side"].as_str().and_then(Side::read) })
        };
        let cap = |key: &str, or: Cap| value.get(key).and_then(|v| Cap::read(v, key).ok()).unwrap_or(or);
        Some(Self {
            ends: [end("start"), end("end")],
            way: WAYS.iter().find(|(name, _)| named("line") == Some(*name)).map_or(Way::Elbow, |(_, way)| *way),
            caps: [cap("startCap", Cap::None), cap("endCap", Cap::None)],
            label: named("label").and_then(|id| id.parse().ok()),
            label_at: value["labelAt"].as_f64().unwrap_or(0.5),
        })
    }

    pub fn value(&self) -> Value {
        let mut out = json!({"line": WAYS.iter().find(|(_, way)| *way == self.way).map_or("ELBOWED", |(name, _)| name)});
        for (key, end) in ["start", "end"].into_iter().zip(self.ends) {
            if let Some(joint) = end {
                out[key] = json!({"node": joint.node.to_string(), "side": joint.side.map_or("AUTO", Side::name)});
            }
        }
        for (key, cap) in ["startCap", "endCap"].into_iter().zip(self.caps).filter(|(_, cap)| *cap != Cap::None) {
            out[key] = cap.public().into();
        }
        if let Some(label) = self.label {
            out["label"] = label.to_string().into();
            out["labelAt"] = json!((self.label_at * 1e4).round() / 1e4);
        }
        out
    }

    pub fn joins(&self, id: Id) -> bool {
        self.ends.iter().flatten().any(|j| j.node == id)
    }
}

pub fn way(name: &str) -> Option<Way> {
    WAYS.iter().find(|(n, _)| *n == name).map(|(_, way)| *way)
}
