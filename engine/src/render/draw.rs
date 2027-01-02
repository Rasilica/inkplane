//! Walking the layers: order, clipping, masks, isolation, fills, strokes and text.

use super::{Painter, cast, effects::Form, paint};
use crate::{
    geometry::{self, Area, Band},
    id::Id,
    node::*,
    scene::{as_rect, keeps_axes, text_limits},
    text::Layout,
};
use kurbo::{Affine, Diagonal2, Rect, Shape as _, Size};
use std::sync::Arc;
use vello_cpu::{Glyph, Pixmap, kurbo, peniko::Fill};

/// Layers smaller than this many pixels on both sides are not drawn.
const SPECK: f64 = 0.25;
/// Letters smaller than this many pixels are drawn as bars.
const SMALLEST_TEXT: f64 = 2.2;

pub fn shown(paints: &Paints) -> impl Iterator<Item = &Paint> {
    paints.iter().filter(|p| p.visible && p.opacity > 0.0)
}

fn fill_rule(even_odd: bool) -> Fill {
    if even_odd { Fill::EvenOdd } else { Fill::NonZero }
}

pub fn is_opaque(paints: &Paints) -> bool {
    shown(paints).any(|p| {
        let solid = p.kind == PaintKind::Solid && p.color.0[3] >= 1.0;
        let gradient = !p.stops.is_empty() && p.stops.iter().all(|s| s.color.0[3] >= 1.0);
        p.opacity >= 1.0 && paint::is_plain(p.blend) && (solid || gradient && p.kind != PaintKind::Image)
    })
}

/// Whether nothing behind a layer's own fills and strokes shows through them.
pub fn hides(node: &Node) -> bool {
    let fills = match (node.text(), &node.shape) {
        (Some(text), _) => {
            let own = |s: &Style| s.fills.as_ref().or(text.style.fills.as_ref()).is_none_or(is_opaque);
            is_opaque(text.style.fills.as_ref().unwrap_or(&node.fills)) && text.runs.iter().all(|r| own(&r.style))
        }
        (_, Shape::Vector(net)) if net.styles.iter().any(|s| s.fills.is_some()) => false,
        _ => is_opaque(&node.fills),
    };
    fills && (!cast::is_stroked(node) || is_opaque(&node.strokes))
}

impl Painter<'_> {
    /// Children of a layer from back to front, with masks applied.
    pub(super) fn children(&mut self, id: Id, world: Affine) {
        let Some(node) = self.scene.node(self.doc, id) else { return };
        let mut list = self.scene.children(self.doc, id);
        if !self.root.lifted.is_empty() {
            list.retain(|id| !self.root.lifted.contains(id));
        }
        if node.stack.as_ref().is_some_and(|s| s.reverse_z) {
            list.reverse();
        }
        let mut at = 0;
        while at < list.len() {
            let is_mask = |p: &mut Self, id: Id| {
                p.scene.node(p.doc, id).is_some_and(|n| n.mask.is_some() && n.visible)
            };
            if !is_mask(self, list[at]) {
                self.layer(list[at], world);
                at += 1;
                continue;
            }
            // A mask covers its siblings up to the next mask.
            let next = (at + 1..list.len()).find(|i| is_mask(self, list[*i])).unwrap_or(list.len());
            self.masked(list[at], &list[at + 1..next], world);
            at = next;
        }
    }

    fn masked(&mut self, mask: Id, content: &[Id], world: Affine) {
        let Some(node) = self.scene.node(self.doc, mask) else { return };
        let kind = node.mask.unwrap_or_default();
        let place = world * node.transform.affine();
        let plain = node.opacity >= 1.0
            && node.effects.iter().all(|e| !e.visible)
            && shown(&node.strokes).next().is_none()
            && !matches!(node.kind, Kind::Text | Kind::Group)
            && self.scene.children(self.doc, mask).is_empty();
        let by_outline = kind == MaskKind::Outline || kind == MaskKind::Alpha && plain && is_opaque(&node.fills);
        if by_outline && node.kind != Kind::Text {
            let areas = self.scene.areas(self.doc, mask);
            let even_odd = areas.iter().any(|a| a.even_odd);
            let path = areas.iter().flat_map(|a| a.path.elements().iter().copied()).collect();
            self.push_clip(place, path, fill_rule(even_odd));
            content.iter().for_each(|id| self.layer(*id, world));
            self.pop_clip();
            return;
        }
        let solid = std::mem::take(&mut self.solid);
        let pixels = self.separate(|p| p.layer(mask, world));
        self.solid = solid;
        let mask = match kind {
            MaskKind::Luminance => vello_cpu::Mask::new_luminance(&pixels),
            _ => vello_cpu::Mask::new_alpha(&pixels),
        };
        drop(pixels);
        let reads = content.iter().any(|id| self.scene.extent(self.doc, *id).backdrop.is_some());
        let drawn = reads.then(|| self.separate(|p| content.iter().for_each(|id| p.layer(*id, world))));
        self.ctx.push_layer(None, None, None, Some(mask), None);
        self.layers += 1;
        match drawn {
            Some(pixels) => self.put(pixels),
            None => content.iter().for_each(|id| self.layer(*id, world)),
        }
        self.layers -= 1;
        self.ctx.pop_layer();
    }

    /// Draw a finished canvas-sized picture in place.
    pub(super) fn put(&mut self, pixels: Pixmap) {
        self.ctx.reset_transform();
        self.ctx.set_blend_mode(paint::blend(Blend::Normal));
        self.ctx.set_fill_rule(Fill::NonZero);
        self.image_at(pixels, (0.0, 0.0), Affine::IDENTITY);
        self.ctx.fill_rect(&self.canvas());
    }

    /// Draw one layer and everything inside it. `parent` places its parent on the canvas.
    pub(super) fn layer(&mut self, id: Id, parent: Affine) {
        if self.stopped {
            return;
        }
        let Some(node) = self.scene.node(self.doc, id) else { return };
        if !node.visible || node.opacity <= 0.0 || matches!(node.kind, Kind::Slice | Kind::Variable | Kind::VariableSet) {
            return;
        }
        let world = parent * node.transform.affine();
        let extent = self.scene.extent(self.doc, id);
        let ink = world.transform_rect_bbox(extent.ink);
        // Backdrop passes must still reach their stop layer, even outside a clip.
        let visible = if self.until.is_some() { self.canvas() } else { self.visible() };
        if ink.intersect(visible).area() <= 0.0 || (ink.width() < SPECK && ink.height() < SPECK) {
            return;
        }
        let areas = if node.kind == Kind::Text { Arc::default() } else { self.scene.areas(self.doc, id) };
        if self.solid {
            return self.silhouette(&node, &areas, world, Form::Cast(0.0));
        }
        let glass = self.until.filter(|(last, _)| *last == id).map(|(_, glass)| glass);
        self.stopped = glass.is_some();
        if glass == Some(false) {
            return;
        }
        for effect in node.effects.iter().filter(|e| e.visible) {
            if matches!(effect.kind, EffectKind::BackgroundBlur | EffectKind::Glass) {
                let opacity = if self.stopped { 1.0 } else { node.opacity };
                self.behind(&node, effect, &areas, world, opacity);
            }
        }
        if self.stopped {
            return;
        }
        let finishing = node.effects.iter().any(|e| {
            e.visible && (e.kind == EffectKind::Texture || e.kind == EffectKind::LayerBlur && e.ramp.is_some())
        });
        let blur = Self::layer_blur(&node);
        let plain = paint::is_plain(node.blend);
        if finishing || (paint::is_missing(node.blend) && self.layers == 0) {
            let pixels = self.separate(|p| p.look(id, &node, &areas, world));
            let pixels = self.finish(&node, pixels, world, ink);
            return self.composite(&node, pixels);
        }
        // One fill needs no layer: its own opacity does the same.
        let simple = blur.is_none() && plain && extent.count == 1 && self.fade(id, &node, &areas, world);
        if simple {
            return;
        }
        if node.opacity >= 1.0 && plain && blur.is_none() {
            // Children that blend are kept from what is behind a layer set to “normal”.
            return self.look(id, &node, &areas, world);
        }
        if plain && blur.is_none() && self.layers == 0 && extent.backdrop.is_some_and(|reach| reach > 0.0) {
            // Glass inside sees what is behind this layer too, so the whole is drawn and taken back in part.
            let mut before = None;
            self.rework(|_, pixels| before = Some(pixels.clone()));
            self.look(id, &node, &areas, world);
            return self.rework(|_, pixels| before.iter().for_each(|b| super::pixels::fade(pixels, b, node.opacity)));
        }
        if extent.backdrop.is_some() && self.layers == 0 {
            let pixels = self.separate(|p| {
                match blur {
                    Some(blur) => {
                        let look = (paint::blend(Blend::Normal), 1.0);
                        p.filtered(world, ink, look, blur, |p| p.look(id, &node, &areas, world));
                    }
                    None => p.look(id, &node, &areas, world),
                }
            });
            return self.composite(&node, pixels);
        }
        if let Some(blur) = blur {
            let look = (paint::blend(node.blend), node.opacity);
            return self.filtered(world, ink, look, blur, |p| p.look(id, &node, &areas, world));
        }
        self.ctx.set_transform(world);
        self.isolated((paint::blend(node.blend), node.opacity), |p| p.look(id, &node, &areas, world));
    }

    /// Put separately drawn pixels on the canvas with the layer's opacity and blend mode.
    fn composite(&mut self, node: &Node, mut pixels: Pixmap) {
        if paint::is_missing(node.blend) && self.layers == 0 {
            if node.opacity < 1.0 {
                pixels.multiply_alpha((node.opacity * 255.0).round() as u8);
            }
            return self.mix(pixels, node.blend);
        }
        self.ctx.push_layer(None, Some(paint::blend(node.blend)), Some(node.opacity), None, None);
        self.put(pixels);
        self.ctx.pop_layer();
    }

    /// Put pixels on the canvas with a blend mode the path renderer does not have.
    pub(super) fn mix(&mut self, mut pixels: Pixmap, mode: Blend) {
        if !self.clips.is_empty() {
            pixels = self.separate_clipped(|p| p.put(pixels));
        }
        self.rework(|_, base| super::pixels::mix(base, &pixels, mode));
    }

    /// Run `draw` with a paint, on its own when only [`Self::mix`] can blend it.
    fn painted(&mut self, paint: &Paint, draw: impl FnOnce(&mut Self, &Paint)) {
        if self.solid || self.layers > 0 || !paint::is_missing(paint.blend) {
            return draw(self, paint);
        }
        let plain = Paint { blend: Blend::Normal, ..paint.clone() };
        let pixels = self.separate(|p| draw(p, &plain));
        self.mix(pixels, paint.blend);
    }

    /// Draw a lone shape with one fill straight away. Returns false when it needs a layer.
    fn fade(&mut self, id: Id, node: &Arc<Node>, areas: &[Area], world: Affine) -> bool {
        let one = shown(&node.fills).count() + shown(&node.strokes).count() <= 1;
        if !one || node.opacity >= 1.0 || node.effects.iter().any(|e| e.visible) {
            return false;
        }
        let dim = |paints: &Paints| -> Paints {
            paints.iter().map(|p| Paint { opacity: p.opacity * node.opacity, ..p.clone() }).collect()
        };
        if node.text().is_some_and(|t| t.style.fills.is_some() || !t.runs.is_empty()) {
            return false;
        }
        let dimmed = Node { fills: dim(&node.fills), strokes: dim(&node.strokes), opacity: 1.0, ..Node::clone(node) };
        self.look(id, &Arc::new(dimmed), areas, world);
        true
    }

    /// Everything of a layer apart from its own opacity, blend mode and blur.
    fn look(&mut self, id: Id, node: &Arc<Node>, areas: &[Area], world: Affine) {
        if node.kind == Kind::Text {
            return self.text(node, world);
        }
        for shadow in node.effects.iter().filter(|e| e.visible && e.kind == EffectKind::DropShadow) {
            self.cast(shadow, |p, e| p.drop_shadow(node, areas, e, world));
        }
        self.grained(node, world, |p| p.content(id, node, areas, world));
    }

    fn content(&mut self, id: Id, node: &Arc<Node>, areas: &[Area], world: Affine) {
        let size = geometry::size(node);
        if !areas.is_empty() && shown(&node.fills).next().is_some() {
            self.fills(node, areas, size, world);
        }
        let stroked = |p: &mut Self| {
            if cast::is_stroked(node) {
                let edges = geometry::edges(node, areas);
                p.strokes(node, areas, &edges, size, world);
            }
        };
        let strokes_first = cast::strokes_first(node);
        if strokes_first {
            stroked(self);
        }
        if node.kind != Kind::Boolean {
            self.inside(id, node, areas, world);
        }
        let inner = || node.effects.iter().filter(|e| e.visible && e.kind == EffectKind::InnerShadow);
        let is_below = cast::is_below_stroke(node);
        let shade = |p: &mut Self, e| p.cast(e, |p, e| p.inner_shadow(node, areas, e, world));
        inner().filter(|_| is_below).for_each(|e| shade(self, e));
        if !strokes_first {
            stroked(self);
        }
        inner().filter(|_| !is_below).for_each(|e| shade(self, e));
    }

    /// Whether something inside is drawn beyond the box of a layer.
    pub(super) fn overflows(&mut self, node: &Node) -> bool {
        let frame = node.rect();
        self.scene.children(self.doc, node.id).iter().any(|c| {
            let Some(child) = self.scene.node(self.doc, *c).filter(|n| n.visible) else { return false };
            let ink = child.transform.affine().transform_rect_bbox(self.scene.extent(self.doc, *c).ink);
            frame.union(ink) != frame
        })
    }

    /// Children, clipped when the frame clips and something reaches out of it.
    pub(super) fn inside(&mut self, id: Id, node: &Node, areas: &[Area], world: Affine) {
        if self.scene.children(self.doc, id).is_empty() {
            return;
        }
        let clips = node.clips && (node.corners != [0.0; 4] || self.overflows(node));
        if let Some(area) = areas.first().filter(|_| clips) {
            self.push_clip(world, area.path.clone(), Fill::NonZero);
            self.children(id, world);
            self.pop_clip();
        } else {
            self.children(id, world);
        }
    }

    pub(super) fn fills(&mut self, node: &Node, areas: &[Area], size: Size, world: Affine) {
        for area in areas {
            let rect = as_rect(&area.path).filter(|_| keeps_axes(world));
            for paint in shown(cast::fills_of(node, area)) {
                self.painted(paint, |p, paint| {
                    p.ctx.set_transform(world);
                    let Some(limit) = p.select(paint, size, world) else { return };
                    p.ctx.set_fill_rule(fill_rule(area.even_odd));
                    p.within(limit, world, |p| match rect {
                        Some(rect) => p.ctx.fill_rect(&rect),
                        None => p.ctx.fill_path(&area.path),
                    });
                });
            }
        }
    }

    /// Limit drawing to the part of a layer a paint covers.
    fn within(&mut self, limit: Option<Rect>, world: Affine, draw: impl FnOnce(&mut Self)) {
        let Some(limit) = limit else { return draw(self) };
        let rule = *self.ctx.fill_rule();
        self.push_clip(world, limit.to_path(0.1), Fill::NonZero);
        self.ctx.set_fill_rule(rule);
        draw(self);
        self.pop_clip();
    }

    fn strokes(&mut self, node: &Node, areas: &[Area], edges: &[geometry::Edge], size: Size, world: Affine) {
        let bands = geometry::bands(node, areas, edges);
        self.bands(&bands, &node.strokes, size, world);
    }

    pub(super) fn bands(&mut self, bands: &[Band], paints: &Paints, size: Size, world: Affine) {
        for paint in shown(paints) {
            self.painted(paint, |p, paint| bands.iter().for_each(|b| p.band(b, paint, size, world)));
        }
    }

    fn band(&mut self, band: &Band, paint: &Paint, size: Size, world: Affine) {
        if let Some(clip) = &band.clip {
            self.push_clip(world, clip.path.clone(), fill_rule(clip.even_odd));
        }
        self.ctx.set_transform(world);
        if let Some(limit) = self.select(paint, size, world) {
            self.ctx.set_fill_rule(fill_rule(band.even_odd));
            self.within(limit, world, |p| p.ctx.fill_path(&band.path));
        }
        if band.clip.is_some() {
            self.pop_clip();
        }
    }

    // ── Text ──────────────────────────────────────────────────────────────

    pub(super) fn text(&mut self, node: &Node, world: Affine) {
        let Some(block) = node.text() else { return };
        let scale = world.determinant().abs().sqrt();
        if f64::from(block.style.size) * scale < SMALLEST_TEXT && block.runs.is_empty() {
            return self.bars(node, block, world);
        }
        let layout = self.scene.texts.layout(block, text_limits(node, block));
        let solid = self.solid;
        let effects = |kind| node.effects.iter().filter(move |e| !solid && e.visible && e.kind == kind);
        for shadow in effects(EffectKind::DropShadow) {
            self.cast(shadow, |p, e| p.drop_shadow(node, &[], e, world));
        }
        self.grained(node, world, |p| {
            p.letters(node, block, &layout, world);
            effects(EffectKind::InnerShadow).for_each(|e| p.cast(e, |p, e| p.inner_shadow(node, &[], e, world)));
            if shown(&node.strokes).next().is_some() {
                let areas = [Area::new(crate::text::outline(&layout))];
                p.strokes(node, &areas, &geometry::edges(node, &areas), geometry::size(node), world);
            }
        });
    }

    pub(super) fn letters(&mut self, node: &Node, block: &TextBlock, layout: &Layout, world: Affine) {
        let size = geometry::size(node);
        let style = |index: u16| match index {
            0 => &block.style,
            i => block.runs.get(usize::from(i) - 1).map_or(&block.style, |r| &r.style),
        };
        self.ctx.set_transform(world);
        for run in &layout.runs {
            let fills = style(run.style).fills.as_ref().or(block.style.fills.as_ref()).unwrap_or(&node.fills).clone();
            for paint in shown(&fills) {
                self.painted(paint, |p, paint| {
                    p.ctx.set_transform(world);
                    let Some(limit) = p.select(paint, size, world) else { return };
                    p.within(limit, world, |p| p.glyphs(run, layout));
                });
                self.ctx.set_transform(world);
            }
        }
        for line in &layout.rules {
            let fills = style(line.style).fills.as_ref().or(block.style.fills.as_ref()).unwrap_or(&node.fills).clone();
            let rect = line.rect();
            for paint in shown(&fills) {
                if self.select(paint, size, world).is_some() {
                    self.ctx.fill_rect(&rect);
                }
            }
        }
    }

    pub(super) fn glyphs(&mut self, run: &crate::text::GlyphRun, layout: &Layout) {
        let list = &layout.glyphs[run.glyphs.start as usize..run.glyphs.end as usize];
        let glyphs = list.iter().map(|g| Glyph { id: g.id, x: g.x, y: g.y });
        // Contours of a letter may overlap.
        self.ctx.set_fill_rule(Fill::NonZero);
        let mut builder = self
            .ctx
            .glyph_run(&mut self.tools.resources, &run.font)
            .font_size(run.size)
            .hint(false)
            .normalized_coords(&run.coords);
        if let Some(degrees) = run.skew {
            // The transform works on the page, where y points down.
            let slant = -f64::from(degrees).to_radians().tan();
            builder = builder.glyph_transform(Affine::new([1.0, 0.0, slant, 1.0, 0.0, 0.0]));
        }
        if run.embolden {
            let amount = f64::from(run.size) / 48.0;
            builder = builder.font_embolden(glifo::FontEmbolden::new(Diagonal2::new(amount, amount)));
        }
        // A glyph that cannot be drawn leaves a gap; the others are still there.
        let _ = builder.fill_glyphs(glyphs);
    }

    /// Letters too small to read, as one bar for each line.
    fn bars(&mut self, node: &Node, block: &TextBlock, world: Affine) {
        let Some(paint) = shown(&node.fills).next().filter(|p| p.kind == PaintKind::Solid) else { return };
        let height = f64::from(block.style.size);
        let size = geometry::size(node);
        let rows = (size.height / (height * 1.3)).round().clamp(1.0, 200.0);
        self.ctx.set_transform(world);
        self.ctx.reset_paint_transform();
        self.ctx.set_blend_mode(paint::blend(paint.blend));
        self.ctx.set_paint(paint::color(paint.color, paint.opacity * 0.45));
        let step = size.height / rows;
        let letters = block.characters.chars().count() as f64;
        for row in 0..rows as u32 {
            let y = f64::from(row) * step + (step - height * 0.5) / 2.0;
            let width = if rows > 1.0 { size.width } else { size.width.min(letters * height) };
            self.ctx.fill_rect(&Rect::new(0.0, y, width, y + height * 0.5));
        }
    }
}
