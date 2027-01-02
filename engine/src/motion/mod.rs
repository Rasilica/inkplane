//! Layers that move by themselves. Each keeps tracks of keyframes for what changes, and the
//! frame on the page around them says how long that takes and whether it begins again.

mod pose;
pub mod presets;
mod record;
mod reel;
#[cfg(test)]
mod tests;
mod track;

pub use pose::posed;
pub use record::record;
pub use reel::{Reel, frame_of, hold, reels, release};
pub use track::{Field, Key, LONGEST, Pace, Part, SAME, Track, Val, read_keys, show_keys, show_time};

use crate::{doc::Result, node::Node, own::Is};

/// What a layer keeps its tracks under, and a frame how it plays them.
pub const MOTION: &str = "motion";
pub const TIMELINE: &str = "timeline";

pub const MOTION_SHAPE: Is = Is::Checked(|value, what| track::read_all(value, what).map(|_| ()));
pub const TIMELINE_SHAPE: Is = Is::Object(&[("duration?", Is::Number(0.05, LONGEST)), ("loop?", Is::Flag), ("autoplay?", Is::Flag)]);

/// Seconds a frame moves when it does not say.
pub const DURATION: f64 = 2.0;

/// The tracks of a layer.
pub fn tracks_of(node: &Node) -> Vec<Track> {
    if !node.has_own(MOTION) {
        return Vec::new();
    }
    node.own(MOTION).and_then(|v| track::read_all(&v, MOTION).ok()).unwrap_or_default()
}

pub fn set_tracks(node: &mut Node, tracks: &[Track]) -> Result<()> {
    let kept: Vec<Track> = tracks.iter().filter(|t| !t.keys.is_empty()).cloned().collect();
    node.set_own(MOTION, &track::show_all(&kept))
}

/// What a field of a layer is when nothing moves it, or none for one it does not have.
pub fn base(node: &Node, field: Field) -> Option<Val> {
    let number = |n: f32| Some(Val::Number(n));
    match field {
        Field::Width => number(node.size[0]),
        Field::Height => number(node.size[1]),
        Field::Opacity => number(node.opacity),
        Field::CornerRadius => number(node.corners[0]),
        Field::StrokeWeight => number(node.stroke.weight),
        Field::Path => pose::path_of(node).map(|p| Val::Path(p.into())),
        Field::Paint { of_stroke, index, is_color } => {
            let paint = if of_stroke { &node.strokes } else { &node.fills }.get(usize::from(index))?;
            if is_color { (paint.kind == crate::node::PaintKind::Solid).then_some(Val::Color(paint.color)) } else { number(paint.opacity) }
        }
        Field::Effect { index, part } => {
            let effect = node.effects.get(usize::from(index))?;
            match part {
                Part::Color => Some(Val::Color(effect.color)),
                Part::OffsetX => number(effect.offset[0]),
                Part::OffsetY => number(effect.offset[1]),
                Part::Radius => number(effect.radius),
                Part::Spread => number(effect.spread),
            }
        }
        other => other.rest(),
    }
}
