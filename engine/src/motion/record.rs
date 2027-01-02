//! An edit made while the frame stands at some moment, as keyframes of that moment.

use super::{Field, Key, Pace, SAME, Track, Val, presets};
use crate::node::{Node, PaintKind, TextResize};

/// What a layer gets when an edit is recorded.
pub struct Recorded {
    pub tracks: Vec<Track>,
    /// The layer after the edit, with what the keyframes hold as it was before.
    pub node: Node,
}

/// The fields an edit changed at `time`, or none when nothing of it can be a keyframe. The place
/// of the frame itself on the page is no part of its motion.
pub fn record(before: &Node, after: &Node, tracks: &[Track], time: f64, is_frame: bool) -> Option<Recorded> {
    if before.parent != after.parent || before.order != after.order || before.text().map(|t| &t.characters) != after.text().map(|t| &t.characters) {
        return None;
    }
    // A mirrored layer cannot get there by turning.
    if (before.transform.affine().determinant() < 0.0) != (after.transform.affine().determinant() < 0.0) {
        return None;
    }
    let mut node = after.clone();
    let mut found: Vec<(Field, Val, Val)> = Vec::new();
    let is_resized = before.size != after.size && after.text().is_none_or(|t| t.resize == TextResize::None);
    if !is_frame && before.transform != after.transform {
        place(before, after, tracks, time, &mut found);
        node.transform = before.transform;
    }
    let mut set = |field: Field, old: f32, new: f32| if old != new { found.push((field, Val::Number(old), Val::Number(new))) };
    if is_resized {
        set(Field::Width, before.size[0], after.size[0]);
        set(Field::Height, before.size[1], after.size[1]);
        node.size = before.size;
    }
    set(Field::Opacity, before.opacity, after.opacity);
    node.opacity = before.opacity;
    let one = |n: &Node| n.corners.iter().all(|c| *c == n.corners[0]);
    if one(before) && one(after) {
        set(Field::CornerRadius, before.corners[0], after.corners[0]);
        node.corners = before.corners;
    }
    if before.stroke.sides.is_none() && after.stroke.sides.is_none() && before.stroke.weight != after.stroke.weight {
        set(Field::StrokeWeight, before.stroke.weight, after.stroke.weight);
        std::sync::Arc::make_mut(&mut node.stroke).weight = before.stroke.weight;
    }
    for of_stroke in [false, true] {
        let list = |n: &Node| if of_stroke { n.strokes.clone() } else { n.fills.clone() };
        let (old, new) = (list(before), list(after));
        if old.len() != new.len() || old == new {
            continue;
        }
        let mut kept = new.to_vec();
        for (i, (a, b)) in old.iter().zip(new.iter()).enumerate() {
            let field = |is_color| Field::Paint { of_stroke, index: i as u16, is_color };
            if a.kind == PaintKind::Solid && b.kind == PaintKind::Solid && a.color != b.color {
                found.push((field(true), Val::Color(a.color), Val::Color(b.color)));
                (kept[i].color, kept[i].var) = (a.color, a.var.clone());
            }
            if a.opacity != b.opacity {
                found.push((field(false), Val::Number(a.opacity), Val::Number(b.opacity)));
                kept[i].opacity = a.opacity;
            }
        }
        if of_stroke { node.strokes = kept.into() } else { node.fills = kept.into() }
    }
    effects(before, after, &mut node, &mut found);
    if found.is_empty() {
        return None;
    }
    let mut all = tracks.to_vec();
    for (field, old, new) in found {
        let is_new = !all.iter().any(|t| t.field == field);
        let first = (is_new && time > SAME).then_some(Key { time: 0.0, value: old, pace: Pace::default() });
        let keys = first.into_iter().chain([Key { time, value: new, pace: Pace::default() }]).collect();
        presets::merge(&mut all, vec![Track { field, keys }]);
    }
    Some(Recorded { tracks: all, node })
}

/// A move or a turn goes on from where the layer is at that moment.
fn place(before: &Node, after: &Node, tracks: &[Track], time: f64, found: &mut Vec<(Field, Val, Val)>) {
    // Turned around the center it has at that moment, which a new size moves.
    let middle = after.size.map(|s| f64::from(s) / 2.0);
    let middle = kurbo::Point::new(middle[0], middle[1]);
    let by = after.transform.affine() * middle - before.transform.affine() * middle;
    let turn = (after.transform.rotation() - before.transform.rotation() + 180.0).rem_euclid(360.0) - 180.0;
    for (field, change) in [(Field::X, by.x), (Field::Y, by.y), (Field::Rotation, turn)] {
        if change.abs() < 1e-3 {
            continue;
        }
        let now = tracks.iter().find(|t| t.field == field).and_then(|t| t.at(time).number()).unwrap_or(0.0);
        found.push((field, Val::Number(0.0), Val::Number(now + change as f32)));
    }
}

fn effects(before: &Node, after: &Node, node: &mut Node, found: &mut Vec<(Field, Val, Val)>) {
    use super::Part;
    let is_alike = before.effects.len() == after.effects.len() && before.effects.iter().zip(after.effects.iter()).all(|(a, b)| a.kind == b.kind);
    if !is_alike || before.effects == after.effects {
        return;
    }
    let mut kept = after.effects.to_vec();
    for (i, (a, b)) in before.effects.iter().zip(after.effects.iter()).enumerate() {
        let index = i as u16;
        if a.color != b.color {
            found.push((Field::Effect { index, part: Part::Color }, Val::Color(a.color), Val::Color(b.color)));
        }
        for (part, old, new) in [(Part::OffsetX, a.offset[0], b.offset[0]), (Part::OffsetY, a.offset[1], b.offset[1]), (Part::Radius, a.radius, b.radius), (Part::Spread, a.spread, b.spread)] {
            if old != new {
                found.push((Field::Effect { index, part }, Val::Number(old), Val::Number(new)));
            }
        }
        (kept[i].color, kept[i].var, kept[i].offset, kept[i].radius, kept[i].spread) = (a.color, a.var.clone(), a.offset, a.radius, a.spread);
    }
    node.effects = kept.into();
}
