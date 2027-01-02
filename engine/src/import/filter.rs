//! Shadows and blurs among SVG filters.

use crate::{
    node::{Blend, Effect, EffectKind, Rgba},
    scene::deviation,
};
use filtra_types::{ColorMatrix, CompositeOperator, Input, MorphologyOperator, Primitive};

/// What a step of a filter shows.
#[derive(Clone, Debug)]
enum Look {
    Flood(Rgba),
    /// The layer itself, blurred or not.
    Source { blur: f32 },
    /// The outline of the layer in one color.
    Cast(Cast),
    /// Several of them from back to front.
    Pile(Vec<Look>),
}

#[derive(Clone, Copy, Debug)]
struct Cast {
    offset: [f32; 2],
    blur: f32,
    spread: f32,
    color: Rgba,
    inner: bool,
    blend: Blend,
}

/// Standard deviation to the radius design tools use.
fn radius(blur: f32) -> f32 {
    (f64::from(blur) / deviation(1.0)) as f32
}

/// The effects that look like a filter, or none when it does something else. `scale` leads from
/// its units to the page.
pub fn effects(filter: &usvg::filter::Filter, scale: f32) -> Option<Vec<Effect>> {
    let mut looks: Vec<Look> = Vec::new();
    for node in filter.nodes() {
        let input = |index: usize| match node.inputs.get(index) {
            Some(Input::SourceAlpha) => Some(Look::Cast(PLAIN)),
            Some(Input::Result(at)) => looks.get(*at).cloned(),
            Some(Input::SourceGraphic) => Some(Look::Source { blur: 0.0 }),
            None => None,
        };
        let next = step(&node.primitive, input, node.inputs.len())?;
        looks.push(next);
    }
    let mut below = Vec::new();
    let mut above = Vec::new();
    let mut blur = None;
    for look in flat(looks.pop()?) {
        match look {
            Look::Flood(Rgba([_, _, _, 0.0])) => {}
            Look::Source { blur: own } if blur.is_none() => blur = Some(own),
            Look::Cast(cast) if cast.inner && blur.is_some() => above.push(cast),
            Look::Cast(cast) if !cast.inner && blur.is_none() => below.push(cast),
            _ => return None,
        }
    }
    let shadow = |cast: &Cast| Effect {
        kind: if cast.inner { EffectKind::InnerShadow } else { EffectKind::DropShadow },
        color: cast.color,
        offset: cast.offset.map(|v| v * scale),
        radius: radius(cast.blur) * scale,
        spread: cast.spread * scale,
        blend: cast.blend,
        ..Effect::default()
    };
    let own = blur.filter(|b| *b > 0.0).map(|b| Effect { kind: EffectKind::LayerBlur, radius: radius(b) * scale, ..Effect::default() });
    // A layer that is not shown at all has no effect that says so.
    blur.map(|_| below.iter().chain(&above).map(shadow).chain(own).collect())
}

const PLAIN: Cast =
    Cast { offset: [0.0; 2], blur: 0.0, spread: 0.0, color: Rgba([0.0, 0.0, 0.0, 1.0]), inner: false, blend: Blend::Normal };

fn flat(look: Look) -> Vec<Look> {
    match look {
        Look::Pile(list) => list.into_iter().flat_map(flat).collect(),
        one => vec![one],
    }
}

fn step(primitive: &Primitive<usvg::Group>, input: impl Fn(usize) -> Option<Look>, inputs: usize) -> Option<Look> {
    Some(match primitive {
        Primitive::Flood(f) => Look::Flood(Rgba([f.color.r, f.color.g, f.color.b, f.color.a * f.opacity])),
        Primitive::Offset(by) => match input(0)? {
            Look::Cast(c) => Look::Cast(Cast { offset: [c.offset[0] + by.dx, c.offset[1] + by.dy], ..c }),
            _ => return None,
        },
        Primitive::GaussianBlur(by) if (by.std_dev_x - by.std_dev_y).abs() < 0.01 * by.std_dev_x.max(1.0) => match input(0)? {
            Look::Cast(c) => Look::Cast(Cast { blur: c.blur.hypot(by.std_dev_x), ..c }),
            Look::Source { blur } => Look::Source { blur: blur.hypot(by.std_dev_x) },
            // A transparent backdrop below the layer changes nothing.
            pile => match &flat(pile)[..] {
                [Look::Flood(Rgba([_, _, _, 0.0])), Look::Source { blur }] => Look::Source { blur: blur.hypot(by.std_dev_x) },
                _ => return None,
            },
        },
        Primitive::Morphology(by) => match input(0)? {
            Look::Cast(c) => {
                let sign = if by.operator == MorphologyOperator::Dilate { 1.0 } else { -1.0 };
                Look::Cast(Cast { spread: c.spread + sign * by.radius_x, ..c })
            }
            _ => return None,
        },
        Primitive::ColorMatrix(ColorMatrix::Matrix(m)) => match input(0)? {
            Look::Cast(c) => Look::Cast(Cast { color: recolored(m, c.color)?, ..c }),
            _ => return None,
        },
        Primitive::DropShadow(d) => {
            let color = Rgba([d.color.r, d.color.g, d.color.b, d.color.a * d.opacity]);
            let cast = Cast { offset: [d.dx, d.dy], blur: d.std_dev_x, color, ..PLAIN };
            Look::Pile(vec![Look::Cast(cast), input(0).filter(|l| matches!(l, Look::Source { .. } | Look::Pile(_)))?])
        }
        Primitive::Merge(_) => Look::Pile((0..inputs).filter_map(&input).collect()),
        Primitive::Blend(how) => {
            let above = match input(0)? {
                Look::Cast(c) => Look::Cast(Cast { blend: blend(how.mode), ..c }),
                other => other,
            };
            Look::Pile(vec![input(1)?, above])
        }
        Primitive::Composite(how) => composite(how.operator, input(0)?, input(1)?)?,
        _ => return None,
    })
}

fn composite(how: CompositeOperator, first: Look, second: Look) -> Option<Look> {
    Some(match (how, first, second) {
        (CompositeOperator::Over, a, b) => Look::Pile(vec![b, a]),
        (CompositeOperator::In, Look::Flood(color), Look::Cast(c)) => Look::Cast(Cast { color, ..c }),
        (CompositeOperator::Out, Look::Flood(color), Look::Cast(c)) => Look::Cast(Cast { color, inner: true, ..c }),
        // Design tools cut the layer out of its own shadow.
        (CompositeOperator::Out, Look::Cast(c), Look::Cast(_)) => Look::Cast(c),
        (CompositeOperator::In, Look::Cast(c), Look::Cast(_) | Look::Source { .. }) if c.inner => Look::Cast(c),
        (CompositeOperator::Arithmetic { k1, k2, k3, k4 }, Look::Cast(moved), Look::Cast(_)) if [k1, k2, k3, k4] == [0.0, -1.0, 1.0, 0.0] => {
            // Inner spread shrinks the hole, which the filter writes as growing it.
            Look::Cast(Cast { inner: true, spread: -moved.spread, ..moved })
        }
        _ => return None,
    })
}

/// The color a matrix gives to a shape of one color. Alpha far above 1 only sharpens its edge.
fn recolored(m: &[f32; 20], from: Rgba) -> Option<Rgba> {
    let depends = m[..15].chunks(5).any(|row| row[3] != 0.0) || m[15..18].iter().any(|v| *v != 0.0) || m[19] != 0.0;
    if depends {
        return None;
    }
    let channel = |row: usize| (0..3).map(|i| m[row * 5 + i] * from.0[i]).sum::<f32>() + m[row * 5 + 4];
    Some(Rgba([channel(0), channel(1), channel(2), from.0[3] * m[18]].map(|v| v.clamp(0.0, 1.0))))
}

fn blend(mode: filtra_types::BlendMode) -> Blend {
    super::svg::named_blend(mode.keyword())
}
