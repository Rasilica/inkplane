//! Common movements as keyframes, which stay open to change afterwards.

use super::{Field, Key, Pace, Track, Val, base};
use crate::{
    doc::Result,
    node::{Easing, Node},
};

pub const NAMES: [&str; 12] = ["FADE_IN", "FADE_OUT", "MOVE_IN", "MOVE_OUT", "SCALE_IN", "SCALE_OUT", "SPIN", "PULSE", "SHAKE", "BOUNCE", "BLINK", "DRAW"];
/// Where something comes from, or goes to.
pub const SIDES: [&str; 4] = ["LEFT", "RIGHT", "TOP", "BOTTOM"];

/// How a movement is to be done.
pub struct Wish<'a> {
    pub preset: &'a str,
    pub start: f64,
    pub duration: f64,
    pub side: &'a str,
    pub distance: f32,
    /// Whole turns of a spin, or how often the others happen.
    pub times: u32,
    pub pace: Option<Pace>,
}

/// Values at shares of the duration, with the way to each.
type Steps = Vec<(f64, f32, Easing)>;

pub fn tracks(node: &Node, wish: &Wish) -> Result<Vec<Track>> {
    use Easing::{In, InOut, Linear, Out, OutBack};
    let two = |from: f32, to: f32, pace: Easing| vec![(0.0, from, Linear), (1.0, to, pace)];
    let opacity = node.opacity;
    let (axis, by) = match wish.side {
        "LEFT" => (Field::X, -wish.distance),
        "RIGHT" => (Field::X, wish.distance),
        "TOP" => (Field::Y, -wish.distance),
        _ => (Field::Y, wish.distance),
    };
    let times = wish.times.clamp(1, 100);
    // The same steps again and again, each time from where the last ended.
    let again = |steps: &[(f64, f32, Easing)]| -> Steps {
        let part = 1.0 / f64::from(times);
        let mut out = vec![steps[0]];
        for i in 0..times {
            out.extend(steps[1..].iter().map(|(at, value, pace)| ((f64::from(i) + at) * part, *value, *pace)));
        }
        out
    };
    let steps: Vec<(Field, Steps)> = match wish.preset {
        "FADE_IN" => vec![(Field::Opacity, two(0.0, opacity, Out))],
        "FADE_OUT" => vec![(Field::Opacity, two(opacity, 0.0, In))],
        "MOVE_IN" => vec![(axis, two(by, 0.0, Out)), (Field::Opacity, two(0.0, opacity, Out))],
        "MOVE_OUT" => vec![(axis, two(0.0, by, In)), (Field::Opacity, two(opacity, 0.0, In))],
        "SCALE_IN" => vec![(Field::ScaleX, two(0.0, 1.0, OutBack)), (Field::ScaleY, two(0.0, 1.0, OutBack))],
        "SCALE_OUT" => vec![(Field::ScaleX, two(1.0, 0.0, In)), (Field::ScaleY, two(1.0, 0.0, In))],
        "SPIN" => vec![(Field::Rotation, two(0.0, 360.0 * times as f32, Linear))],
        "PULSE" => {
            let steps = again(&[(0.0, 1.0, Linear), (0.5, 1.1, InOut), (1.0, 1.0, InOut)]);
            vec![(Field::ScaleX, steps.clone()), (Field::ScaleY, steps)]
        }
        "SHAKE" => {
            let by = wish.distance.min(node.size[0].max(8.0) / 4.0);
            vec![(Field::X, again(&[(0.0, 0.0, Linear), (0.25, -by, InOut), (0.75, by, InOut), (1.0, 0.0, InOut)]))]
        }
        "BOUNCE" => vec![(Field::Y, again(&[(0.0, 0.0, Linear), (0.5, -wish.distance, Out), (1.0, 0.0, In)]))],
        "BLINK" => vec![(Field::Opacity, again(&[(0.0, opacity, Linear), (0.5, 0.0, InOut), (1.0, opacity, InOut)]))],
        "DRAW" => vec![(Field::TrimEnd, two(0.0, 1.0, InOut))],
        other => return Err(format!("there is no movement `{other}`; use one of {}", NAMES.join(", "))),
    };
    let key = |(at, value, pace): (f64, f32, Easing)| Key { time: wish.start + at * wish.duration, value: Val::Number(value), pace: wish.pace.filter(|_| at > 0.0).unwrap_or(Pace::Named(pace)) };
    Ok(steps.into_iter().map(|(field, steps)| Track { field, keys: steps.into_iter().map(key).collect() }).collect())
}

/// Add tracks to those a layer has.
pub fn merge(all: &mut Vec<Track>, new: Vec<Track>) {
    for track in new {
        match all.iter_mut().find(|t| t.field == track.field) {
            Some(known) => known.put(track.keys),
            None => all.push(track),
        }
    }
    all.sort_by_key(|t| t.field);
}

/// Whether a layer has what a field changes.
pub fn check_field(node: &Node, field: Field) -> Result<()> {
    if base(node, field).is_some() { Ok(()) } else { Err(format!("“{}” has no {} that could change", node.name, field.name())) }
}
