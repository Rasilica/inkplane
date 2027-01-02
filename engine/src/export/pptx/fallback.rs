//! Which layers PowerPoint cannot show and have to become pictures.

use super::draw::{Around, Deck, MAX_DEPTH, PIXEL};
use crate::{
    export::bounds,
    geometry as outlines,
    id::Id,
    node::*,
    render::{self, shown},
};
use kurbo::{Affine, Rect};

fn blended(blend: Blend) -> bool {
    !matches!(blend, Blend::Normal | Blend::PassThrough)
}

fn odd_effect(e: &Effect) -> bool {
    let spread = e.spread != 0.0 && matches!(e.kind, EffectKind::DropShadow | EffectKind::InnerShadow);
    e.visible && (spread || matches!(e.kind, EffectKind::LayerBlur | EffectKind::Noise | EffectKind::Texture | EffectKind::Glass))
}

/// Whether a mask is more than an upright rectangle that only cuts.
fn odd_shape(mask: &Node) -> bool {
    let [a, b, c, d, ..] = mask.transform.affine().as_coeffs();
    let turned = b.abs() > 1e-9 || c.abs() > 1e-9 || a <= 0.0 || d <= 0.0;
    let opaque = mask.mask == Some(MaskKind::Outline) || mask.mask == Some(MaskKind::Alpha) && render::is_opaque(&mask.fills);
    mask.kind != Kind::Rectangle
        || mask.corners != [0.0; 4]
        || turned
        || !opaque
        || mask.opacity < 1.0
        || mask.effects.iter().any(|e| e.visible)
        || shown(&mask.strokes).next().is_some()
}

impl Deck<'_> {
    pub(super) fn needs_picture(&mut self, id: Id, node: &Node, world: Affine, around: &Around) -> bool {
        let paints = shown(&node.fills).chain(shown(&node.strokes));
        if around.depth >= MAX_DEPTH || node.effects.iter().any(odd_effect) || blended(node.blend) {
            return true;
        }
        if paints.into_iter().any(|p| blended(p.blend) || p.kind == PaintKind::Other) {
            return true;
        }
        if node.kind == Kind::Text && self.odd_letters(node, world) {
            return true;
        }
        let children = self.scene.children(self.doc, id);
        let holds = !children.is_empty() && node.kind != Kind::Boolean;
        // PowerPoint cannot cast one shadow from all the parts of a group.
        let bare = node.kind == Kind::Group || shown(&node.fills).next().is_none();
        if holds && bare && node.effects.iter().any(|e| e.visible) {
            return true;
        }
        self.odd_inside(id, node) || self.is_cut(id, node, world, around.clip)
    }

    /// Whether the layers inside only look right when drawn together.
    pub(super) fn odd_inside(&mut self, id: Id, node: &Node) -> bool {
        let children = self.scene.children(self.doc, id);
        let mut boxes: Vec<(Rect, bool)> = Vec::new();
        for child in &children {
            let Some(inner) = self.scene.node(self.doc, *child).filter(|n| n.visible) else { continue };
            if inner.mask.is_some() && odd_shape(&inner) {
                return true;
            }
            let Some(ink) = bounds(self.doc, self.scene, *child) else { continue };
            boxes.push((inner.transform.affine().transform_rect_bbox(ink), inner.mask.is_some()));
        }
        let masked = boxes.iter().enumerate().any(|(at, (mask, is_mask))| {
            *is_mask && boxes[at + 1..].iter().any(|(other, _)| !mask.inflate(0.01, 0.01).contains_rect(*other))
        });
        let overlap = boxes.iter().enumerate().any(|(at, a)| boxes[at + 1..].iter().any(|b| a.0.intersect(b.0).area() > 0.0));
        let layered = overlap || !children.is_empty() && shown(&node.fills).next().is_some();
        let room = f64::from(node.corners.into_iter().fold(0.0, f32::max)) * 0.3;
        let inner = node.rect().inset(-room);
        let rounded = node.clips && node.corners != [0.0; 4] && boxes.iter().any(|b| !inner.contains_rect(b.0));
        masked || rounded || node.opacity < 1.0 && layered
    }

    /// Letters are never lost: fills and strokes a run cannot carry need a picture.
    fn odd_letters(&mut self, node: &Node, world: Affine) -> bool {
        let Some(block) = node.text() else { return false };
        let stroke = &node.stroke;
        let strokes: Vec<&Paint> = shown(&node.strokes).collect();
        let plain = strokes.len() == 1 && strokes[0].kind == PaintKind::Solid && stroke.dash.is_empty() && stroke.sides.is_none();
        if !strokes.is_empty() && !plain {
            return true;
        }
        let size = outlines::size(node);
        let unit = world.determinant().abs().sqrt();
        std::iter::once(&block.style).chain(block.runs.iter().map(|r| &r.style)).any(|style| {
            let paints = style.fills.as_ref().or(block.style.fills.as_ref()).unwrap_or(&node.fills).clone();
            let list: Vec<&Paint> = shown(&paints).collect();
            match list[..] {
                [] => false,
                [p] if blended(p.blend) => true,
                [p] => match p.kind {
                    PaintKind::Solid | PaintKind::Linear => false,
                    PaintKind::Radial => self.fill(p, 1.0, size, unit).is_none(),
                    _ => true,
                },
                _ => true,
            }
        })
    }

    /// Whether a clipping frame around cuts a layer that cannot simply be made smaller.
    fn is_cut(&mut self, id: Id, node: &Node, world: Affine, clip: Option<Rect>) -> bool {
        let Some(clip) = clip else { return false };
        let Some(ink) = bounds(self.doc, self.scene, id) else { return false };
        // Text boxes may stick out by their leading without showing anything there.
        let slack = if node.kind == Kind::Text { 2.0 } else { 0.5 } * PIXEL;
        if clip.inflate(slack, slack).contains_rect(world.transform_rect_bbox(ink)) {
            return false;
        }
        let plain = node.kind == Kind::Rectangle
            && node.corners == [0.0; 4]
            && shown(&node.strokes).next().is_none()
            && node.effects.iter().all(|e| !e.visible)
            && shown(&node.fills).all(|p| p.kind == PaintKind::Solid)
            && world.as_coeffs()[1] == 0.0
            && world.as_coeffs()[2] == 0.0;
        // Frames pass the cut on to what they hold.
        let passes = node.kind == Kind::Group || !self.scene.children(self.doc, id).is_empty() && shown(&node.fills).next().is_none();
        !plain && !passes
    }
}
