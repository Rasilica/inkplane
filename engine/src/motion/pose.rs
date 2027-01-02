//! A layer as it looks at one moment.

use super::{Field, Part, Track, Val};
use crate::{
    geometry,
    node::{Kind, Matrix, Node, Shape, Stroke},
};
use kurbo::{Affine, BezPath, Point, Vec2};

/// The lines of a vector in its own coordinates.
pub fn path_of(node: &Node) -> Option<BezPath> {
    let Shape::Vector(network) = &node.shape else { return None };
    if network.vertices.is_empty() {
        return None;
    }
    let mut out = BezPath::new();
    for chain in geometry::network::chains(network, geometry::size(node), 0.0) {
        out.extend(chain.path.iter());
    }
    Some(out)
}

/// Move, turn and scale besides the layer's own place.
struct Way {
    by: Vec2,
    turn: f64,
    scale: Vec2,
}

/// `node` with what its tracks say about the moment `time`.
///
/// shortcut: a frame that changes its size does not arrange its content anew; lay out again here
/// when auto layout has to follow.
pub fn posed(node: &Node, tracks: &[Track], time: f64) -> Node {
    let mut out = node.clone();
    let mut way = Way { by: Vec2::ZERO, turn: 0.0, scale: Vec2::new(1.0, 1.0) };
    let mut trim = [0.0, 1.0];
    for track in tracks {
        let value = track.at(time);
        let number = value.number().unwrap_or(0.0);
        match track.field {
            Field::X => way.by.x = number.into(),
            Field::Y => way.by.y = number.into(),
            Field::Rotation => way.turn = f64::from(number).to_radians(),
            Field::ScaleX => way.scale.x = number.into(),
            Field::ScaleY => way.scale.y = number.into(),
            Field::Width => out.size[0] = number,
            Field::Height => out.size[1] = number,
            Field::Opacity => out.opacity = number.clamp(0.0, 1.0),
            Field::CornerRadius => out.corners = [number.max(0.0); 4],
            Field::StrokeWeight => out.stroke = Stroke { weight: number.max(0.0), sides: None, ..Stroke::clone(&out.stroke) }.into(),
            Field::TrimStart => trim[0] = number,
            Field::TrimEnd => trim[1] = number,
            Field::Path => reshape(&mut out, &value),
            Field::Paint { of_stroke, index, .. } => paint(&mut out, of_stroke, index.into(), &value),
            Field::Effect { index, part } => effect(&mut out, index.into(), part, &value),
        }
    }
    if trim != [0.0, 1.0] {
        out.extra_mut().trim = Some(trim);
    }
    out.transform = place(&out, &way);
    out
}

fn place(node: &Node, way: &Way) -> Matrix {
    if way.by == Vec2::ZERO && way.turn == 0.0 && way.scale == Vec2::new(1.0, 1.0) {
        return node.transform;
    }
    let own = node.transform.affine();
    // Both are about the center of the layer, along the axes of its parent.
    let middle = own * Point::new(f64::from(node.size[0]) / 2.0, f64::from(node.size[1]) / 2.0);
    let scale = Affine::translate(middle.to_vec2()) * Affine::scale_non_uniform(way.scale.x, way.scale.y) * Affine::translate(-middle.to_vec2());
    Matrix::from_affine(Affine::translate(way.by) * Affine::rotate_about(way.turn, middle) * scale * own)
}

fn reshape(node: &mut Node, value: &Val) {
    let (Val::Path(path), Shape::Vector(old)) = (value, &node.shape) else { return };
    if node.kind != Kind::Vector {
        return;
    }
    let even_odd = old.regions.first().is_some_and(|r| r.even_odd);
    let mut network = geometry::network::from_path(path, even_odd);
    // Its coordinates are those of the layer, whatever the box around it is.
    network.size = geometry::size(node);
    node.shape = Shape::Vector(network.into());
    let extra = node.extra_mut();
    (extra.fill_outline, extra.stroke_outline) = (None, None);
}

fn paint(node: &mut Node, of_stroke: bool, index: usize, value: &Val) {
    let list = if of_stroke { &mut node.strokes } else { &mut node.fills };
    let mut paints = list.to_vec();
    let Some(paint) = paints.get_mut(index) else { return };
    match value {
        Val::Color(color) => (paint.color, paint.var) = (*color, None),
        Val::Number(n) => paint.opacity = n.clamp(0.0, 1.0),
        Val::Path(_) => {}
    }
    *list = paints.into();
}

fn effect(node: &mut Node, index: usize, part: Part, value: &Val) {
    let mut effects = node.effects.to_vec();
    let Some(effect) = effects.get_mut(index) else { return };
    match (part, value) {
        (Part::Color, Val::Color(color)) => (effect.color, effect.var) = (*color, None),
        (Part::OffsetX, Val::Number(n)) => effect.offset[0] = *n,
        (Part::OffsetY, Val::Number(n)) => effect.offset[1] = *n,
        (Part::Radius, Val::Number(n)) => effect.radius = n.max(0.0),
        (Part::Spread, Val::Number(n)) => effect.spread = *n,
        _ => {}
    }
    node.effects = effects.into();
}
