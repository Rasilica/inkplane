//! What casts a shadow. As in Figma that is everything a layer draws, as if all of it were opaque.

use super::shown;
use crate::{
    geometry::{self, Area, Band},
    node::*,
    scene::is_frame,
};
use kurbo::BezPath;

pub fn is_filled(node: &Node) -> bool {
    shown(&node.fills).next().is_some()
}

pub fn is_stroked(node: &Node) -> bool {
    shown(&node.strokes).next().is_some()
}

/// Whether layers inside are part of the shadow.
pub fn holds(node: &Node) -> bool {
    node.kind == Kind::Group || is_frame(node) && !(node.clips && is_filled(node))
}

/// Whether the stroke is below the layers inside.
pub fn strokes_first(node: &Node) -> bool {
    is_frame(node) && !node.clips
}

/// Whether an inner shadow is below the stroke.
pub fn is_below_stroke(node: &Node) -> bool {
    if is_frame(node) { node.clips } else { is_filled(node) }
}

/// Share of the stroke outside the outline.
fn beyond(node: &Node) -> f64 {
    match node.stroke.align {
        _ if !is_stroked(node) => 0.0,
        StrokeAlign::Inside => 0.0,
        StrokeAlign::Center => 0.5,
        StrokeAlign::Outside => 1.0,
    }
}

/// How far around its outline a layer with a blurred background sees. Figma leaves room for the
/// points of a border outside, four times as long as it is wide, whether it has any or not.
pub fn seen_around(node: &Node) -> f64 {
    beyond(node) * f64::from(node.stroke.weight) * 4.0
}

/// How far the silhouette of a box is outside it, when it is a box with one corner radius too.
pub fn plain_box(node: &Node, spread: f64) -> Option<f64> {
    let even = node.corners.iter().all(|r| *r == node.corners[0]) && node.smoothing == 0.0;
    if !even || !geometry::is_box(node) || !is_filled(node) {
        return None;
    }
    let (stroke, share) = (&node.stroke, beyond(node));
    let sides = stroke.sides.unwrap_or([stroke.weight; 4]);
    let round = stroke.join != Join::Miter && node.corners[0] == 0.0;
    let differs = !stroke.dash.is_empty() || sides.iter().any(|w| *w != sides[0]) || round;
    (share == 0.0 || !differs).then(|| f64::from(sides[0]) * share + spread)
}

/// The silhouette of a box or an ellipse, larger by `spread`. A stroke alone grows to both sides.
pub fn grown(node: &Node, spread: f64) -> Band {
    let (stroke, share) = (&node.stroke, beyond(node));
    let outline = |by: &dyn Fn(f64) -> f64| -> BezPath {
        if geometry::is_box(node) {
            let sides = stroke.sides.unwrap_or([stroke.weight; 4]);
            return geometry::inset_box(node, sides.map(|w| -by(w.into())));
        }
        geometry::grown_ellipse(node, by(stroke.weight.into()))
    };
    let is_ring = !is_filled(node);
    let widest = stroke.sides.map_or(stroke.weight, |s| s.into_iter().fold(0.0, f32::max));
    if is_ring && f64::from(widest) + spread * 2.0 <= 0.0 {
        return Band::default();
    }
    let mut path = outline(&|w| w * share + spread);
    if is_ring {
        path.extend(outline(&|w| w * (share - 1.0) - spread).iter());
    }
    Band { path, even_odd: is_ring, clip: None }
}

/// The outline of a box or an ellipse with its stroke, which hides the shadow when it has no fill.
pub fn whole(node: &Node) -> BezPath {
    grown(&Node { fills: [Paint::default()].into(), ..node.clone() }, 0.0).path
}

/// The regions of a layer, all of them or those with a visible fill.
pub fn regions(node: &Node, areas: &[Area], all: bool) -> Vec<Band> {
    let is_shown = |a: &&Area| all || shown(fills_of(node, a)).next().is_some();
    areas.iter().filter(is_shown).map(|a| Band { path: a.path.clone(), even_odd: a.even_odd, clip: None }).collect()
}

/// The stroke of a layer. Over regions that are `solid` it leaves no seam along the outline.
pub fn strokes(node: &Node, areas: &[Area], solid: bool) -> Vec<Band> {
    if !is_stroked(node) {
        return Vec::new();
    }
    let bands = geometry::bands(node, areas, &geometry::edges(node, areas));
    if !solid {
        return bands;
    }
    let is_inside = |b: &Band| node.stroke.align == StrokeAlign::Inside && (b.clip.is_some() || b.even_odd);
    bands.into_iter().filter(|b| !is_inside(b)).map(|b| Band { path: b.path, ..Band::default() }).collect()
}

/// Whether a layer without a fill hides its shadow in all of its outline.
pub fn hides_inside(node: &Node) -> bool {
    match node.kind {
        Kind::Group | Kind::Text => false,
        _ if is_filled(node) => false,
        _ => !is_frame(node) || is_stroked(node) || node.clips,
    }
}

/// Fills of a region, which can have its own.
pub fn fills_of<'a>(node: &'a Node, area: &Area) -> &'a Paints {
    let styles = match &node.shape {
        Shape::Vector(net) if area.style != 0 => &net.styles[..],
        _ => &[],
    };
    styles.iter().find(|s| s.id == area.style).and_then(|s| s.fills.as_ref()).unwrap_or(&node.fills)
}
