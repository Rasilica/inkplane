//! Keyframes as Figma keeps them. There the value of a field is a calculation that names a track,
//! and tracks and their keyframes are nodes on a hidden page. A layer here has its tracks with
//! it, so opening a file gathers them and saving one spreads them out again.
//!
//! What has no counterpart here stays as it was read: presets, movement in depth, and keyframes
//! that take their value from a variable. What has none there is kept with the layer.

mod read;
#[cfg(test)]
mod tests;
mod write;

pub(super) use read::take;
pub(super) use write::Plan;

use crate::{
    ease::Spring,
    id::Id,
    motion::{DURATION, Field, Part, tracks_of},
    node::{Kind, Node},
};
use rustc_hash::FxHashMap;

const TRACK: &str = "KEYFRAME_TRACK";
const KEY: &str = "KEYFRAME";
/// Moments are counted in millionths of a second.
const SECOND: f64 = 1e6;

/// What a field of a layer is called there, and how many of its units make one of ours.
const PLACES: [(Field, &str, f32); 12] = [
    (Field::X, "MOTION_TRANSLATION_X", 1.0),
    (Field::Y, "MOTION_TRANSLATION_Y", 1.0),
    // In radians.
    (Field::Rotation, "MOTION_ROTATION", std::f32::consts::PI / 180.0),
    (Field::ScaleX, "MOTION_SCALE_X", 1.0),
    (Field::ScaleY, "MOTION_SCALE_Y", 1.0),
    (Field::Width, "WIDTH", 1.0),
    (Field::Height, "HEIGHT", 1.0),
    (Field::Opacity, "OPACITY", 100.0),
    (Field::CornerRadius, "CORNER_RADIUS", 1.0),
    (Field::StrokeWeight, "STROKE_WEIGHT", 1.0),
    (Field::TrimStart, "PATH_TRIM_START", 1.0),
    (Field::TrimEnd, "PATH_TRIM_END", 1.0),
];
/// Two fields that one track moves.
const PAIRS: [(&str, [Field; 2]); 2] = [("MOTION_TRANSLATION_XY", [Field::X, Field::Y]), ("MOTION_SCALE_XY", [Field::ScaleX, Field::ScaleY])];
/// Whether it is the color of a paint, and where the paint says what moves it.
const OF_PAINT: [(bool, &str); 2] = [(true, "colorVar"), (false, "opacityVar")];
const OF_EFFECT: [(Part, &str); 5] =
    [(Part::Color, "colorVar"), (Part::OffsetX, "xVar"), (Part::OffsetY, "yVar"), (Part::Radius, "radiusVar"), (Part::Spread, "spreadVar")];

const fn spring(stiffness: f32, damping: f32) -> Spring {
    Spring { stiffness, damping, mass: 1.0 }
}

/// Springs with a name there.
const SPRINGS: [(&str, Spring); 4] =
    [("GENTLE_SPRING", Spring::GENTLE), ("SPRING_PRESET_ONE", spring(300.0, 20.0)), ("SPRING_PRESET_TWO", spring(600.0, 15.0)), ("SPRING_PRESET_THREE", spring(80.0, 20.0))];

fn scale_of(field: Field) -> f32 {
    PLACES.iter().find(|(f, ..)| *f == field).map_or(1.0, |(.., scale)| *scale)
}

fn holds(node: &Node) -> bool {
    matches!(node.kind, Kind::Page | Kind::Section)
}

/// When the last keyframe is, for each frame on a page and each component. A copy of a component
/// moves as long as the component does.
fn ends<'a>(get: impl Fn(Id) -> Option<&'a Node>, all: impl Iterator<Item = &'a Node>) -> FxHashMap<Id, f64> {
    let mut out: FxHashMap<Id, f64> = FxHashMap::default();
    let raise = |id: Id, end: f64, out: &mut FxHashMap<Id, f64>| {
        let (mut at, mut is_new) = (Some(id), false);
        // A damaged file can hold a layer that is its own parent.
        for _ in 0..1000 {
            let Some((id, node)) = at.and_then(|id| Some((id, get(id)?))) else { break };
            let parent = get(node.parent);
            if node.kind == Kind::Component || parent.is_some_and(holds) {
                let old = out.entry(id).or_insert(0.0);
                is_new |= *old < end;
                *old = old.max(end);
            }
            at = parent.filter(|p| !holds(p)).map(|_| node.parent);
        }
        is_new
    };
    let mut copies = Vec::new();
    for node in all {
        let end = tracks_of(node).iter().map(crate::motion::Track::end).fold(0.0, f64::max);
        if end > 0.0 {
            raise(node.id, end, &mut out);
        }
        copies.extend(node.instance().map(|i| (node.id, i.main)));
    }
    for _ in 0..8 {
        let mut is_new = false;
        for (copy, main) in &copies {
            if let Some(end) = out.get(main).copied() {
                is_new |= raise(*copy, end, &mut out);
            }
        }
        if !is_new {
            break;
        }
    }
    out.retain(|_, end| *end > DURATION);
    out
}
