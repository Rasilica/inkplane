//! Single parts of a layer as pixels, for formats that cannot describe them.

use super::{Images, Pixmap, Renderer, Root, Shot, painter};
use vello_cpu::peniko::{BlendMode, Compose, Mix};
use crate::{
    doc::Document,
    geometry::Area,
    id::Id,
    node::*,
    scene::{Scene, text_limits},
};

#[derive(Debug, Clone, Copy)]
pub enum Part<'a> {
    /// What shows through a layer that blurs or bends its background, from these layers down.
    Behind(&'a [Id]),
    /// A shadow or grain on its own.
    Effect(&'a Effect),
    /// The letters of one run of a text layer.
    Run(usize),
}

impl Renderer {
    fn behind(&mut self, doc: &Document, scene: &mut Scene, images: &dyn Images, id: Id, roots: &[Id], shot: Shot) -> Pixmap {
        let mut out = self.draw(doc, scene, images, (roots, &[]), shot, Some((id, true)));
        let (world, areas) = (shot.view * scene.world(doc, id), scene.areas(doc, id));
        let Some(node) = scene.node(doc, id) else { return out };
        let is_behind = |e: &&Effect| e.visible && matches!(e.kind, EffectKind::BackgroundBlur | EffectKind::Glass);
        let root = Root { ids: &[], lifted: &[], view: shot.view, background: None };
        let mut painter = painter(doc, scene, images, &mut self.tools, root, [shot.width, shot.height]);
        if let Some(effect) = node.effects.iter().find(is_behind) {
            let all = painter.canvas();
            super::pixels::keep(&mut out, &painter.cover(&node, effect.kind, &areas, world, all));
        }
        out
    }

    pub fn part(&mut self, doc: &Document, scene: &mut Scene, images: &dyn Images, id: Id, part: Part, shot: Shot) -> Pixmap {
        let (effect, run) = match part {
            Part::Behind(roots) => return self.behind(doc, scene, images, id, roots, shot),
            Part::Effect(effect) => (Some(effect), None),
            Part::Run(run) => (None, Some(run)),
        };
        let world = shot.view * scene.world(doc, id);
        let node = scene.node(doc, id);
        let mut areas = scene.areas(doc, id);
        let root = Root { ids: &[], lifted: &[], view: shot.view, background: None };
        let mut painter = painter(doc, scene, images, &mut self.tools, root, [shot.width, shot.height]);
        let Some(node) = node else { return painter.take_pixels() };
        let text = node.text().map(|block| (block, painter.scene.texts.layout(block, text_limits(&node, block))));
        if let Some((block, layout)) = &text {
            if let Some(run) = run.and_then(|i| layout.runs.get(i)) {
                let only = crate::text::Layout { runs: vec![run.clone()], rules: Vec::new(), ..crate::text::Layout::clone(layout) };
                painter.letters(&node, block, &only, world);
            }
            areas = std::sync::Arc::new(vec![Area::new(crate::text::outline(layout))]);
        }
        let Some(effect) = effect else { return painter.take_pixels() };
        match effect.kind {
            EffectKind::DropShadow => painter.drop_shadow(&node, &areas, effect, world),
            EffectKind::InnerShadow => painter.inner_shadow(&node, &areas, effect, world),
            // Only where the layer shows something, and without that.
            EffectKind::Noise => painter.isolated((super::paint::blend(Blend::Normal), 1.0), |p| {
                p.silhouette(&node, &areas, world, super::effects::Form::Cast(0.0));
                p.noise(effect, &node, world, BlendMode::new(Mix::Normal, Compose::SrcIn));
            }),
            _ => {}
        }
        painter.take_pixels()
    }
}
