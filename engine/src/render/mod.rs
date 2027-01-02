//! Drawing the document into pixels. Runs the same on the desktop and in the browser.

mod adjust;
pub mod cast;
mod draw;
mod effects;
mod images;
mod noise;
mod paint;
mod parts;
pub mod pixels;

use crate::{
    doc::Document,
    id::Id,
    node::{Kind, Rgba},
    scene::Scene,
};
use kurbo::{Affine, BezPath, Rect, Shape as _};
use std::sync::Arc;
use vello_cpu::{
    Image, ImageSource, RenderContext, Resources,
    filter_effects::Filter,
    peniko::{BlendMode, Fill, ImageQuality},
};

pub use draw::{hides, is_opaque, shown};
pub use images::{ImageCache, Images, NoImages, dimensions};
pub use paint::{at_stop, from_unit, is_missing, placement};
pub use parts::Part;
pub use vello_cpu::Pixmap;

/// Most pixels around a tile rendered only so that blurs near its edge are right.
const MAX_MARGIN: f64 = 256.0;

/// What to draw and where.
#[derive(Debug, Clone, Copy)]
pub struct Shot {
    /// From page coordinates to pixels.
    pub view: Affine,
    pub width: u16,
    pub height: u16,
    pub background: Option<Rgba>,
}

/// Caches that outlive one picture.
#[derive(Default)]
pub struct Renderer {
    tools: Tools,
}

#[derive(Default)]
struct Tools {
    images: ImageCache,
    resources: Resources,
}

struct ClipPath {
    visible: Rect,
    world: Affine,
    path: BezPath,
    rule: Fill,
}

/// What a picture shows, to draw a part of it again.
#[derive(Clone, Copy)]
struct Root<'a> {
    ids: &'a [Id],
    /// Those of them that are not drawn in their place inside of another one.
    lifted: &'a [Id],
    view: Affine,
    background: Option<Rgba>,
}

struct Painter<'a> {
    doc: &'a Document,
    scene: &'a mut Scene,
    images: &'a dyn Images,
    tools: &'a mut Tools,
    ctx: RenderContext,
    clips: Vec<ClipPath>,
    /// Open isolated layers.
    layers: u32,
    root: Root<'a>,
    /// Draw only what is behind this layer, and its glass if that is wanted too.
    until: Option<(Id, bool)>,
    stopped: bool,
    /// Draw all paints opaque and leave effects out, for the form of a shadow.
    solid: bool,
    width: u16,
    height: u16,
}

fn context(width: u16, height: u16) -> RenderContext {
    RenderContext::new(width.max(1), height.max(1))
}

impl Renderer {
    /// Draw layers and everything inside them. Pages draw their content.
    pub fn render(&mut self, doc: &Document, scene: &mut Scene, images: &dyn Images, ids: &[Id], shot: Shot) -> Pixmap {
        self.draw(doc, scene, images, (ids, &[]), shot, None)
    }

    /// Draw a layer with some that are inside of it over everything else, past what clips them.
    pub fn render_lifted(&mut self, doc: &Document, scene: &mut Scene, images: &dyn Images, id: Id, lifted: &[Id], shot: Shot) -> Pixmap {
        let ids: Vec<Id> = std::iter::once(id).chain(lifted.iter().copied()).collect();
        self.draw(doc, scene, images, (&ids, lifted), shot, None)
    }

    fn draw(
        &mut self,
        doc: &Document,
        scene: &mut Scene,
        images: &dyn Images,
        (ids, lifted): (&[Id], &[Id]),
        shot: Shot,
        until: Option<(Id, bool)>,
    ) -> Pixmap {
        let margin = margin(doc, scene, ids, shot);
        let [width, height] = [shot.width, shot.height].map(|side| side.saturating_add(margin as u16 * 2));
        let root = Root { ids, lifted, view: Affine::translate((margin, margin)) * shot.view, background: shot.background };
        let mut painter = painter(doc, scene, images, &mut self.tools, root, [width, height]);
        painter.until = until;
        if painter.tools.images.dispatch.is_some() {
            painter.visit();
            return Pixmap::new(1, 1);
        }
        let out = painter.run();
        if margin == 0.0 { out } else { crop(&out, margin as u16, shot.width, shot.height) }
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn image_cache(&mut self) -> &mut ImageCache {
        &mut self.tools.images
    }

    pub fn image_bytes(&self) -> usize {
        self.tools.images.bytes()
    }

    /// A picture with the colour adjustments of its paint, for one that has some or that is worked
    /// out for the layer with `detail` pixels for each unit.
    pub fn made(&mut self, images: &dyn Images, paint: &crate::node::Paint, layer: kurbo::Size, detail: f64) -> Option<Arc<Pixmap>> {
        let hash = paint.image.as_ref()?;
        let scale = match self.tools.images.recipe(images, hash) {
            Some(_) => detail,
            None if paint.adjust.is_none() => return None,
            None => 1.0,
        };
        Some(self.tools.images.get(images, hash, layer, scale, paint.adjust, false)?.pixmap.clone())
    }

    /// Size of a picture in a layer, whose own size counts for one that is worked out.
    pub fn full_size(&mut self, images: &dyn Images, hash: &crate::node::Text, layer: kurbo::Size) -> Option<[f64; 2]> {
        self.tools.images.full(images, hash, layer)
    }

    pub fn image_size(&mut self, images: &dyn Images, hash: &crate::node::Text) -> Option<[u32; 2]> {
        self.tools.images.size(images, hash)
    }
}

fn painter<'a>(
    doc: &'a Document,
    scene: &'a mut Scene,
    images: &'a dyn Images,
    tools: &'a mut Tools,
    root: Root<'a>,
    [width, height]: [u16; 2],
) -> Painter<'a> {
    let ctx = context(width, height);
    tools.images.set_profile(doc.profile());
    Painter { doc, scene, images, tools, ctx, clips: Vec::new(), layers: 0, root, until: None, stopped: false, solid: false, width, height }
}

/// Pixels needed around the picture by blurs in it that read what is behind them.
pub fn margin(doc: &Document, scene: &mut Scene, ids: &[Id], shot: Shot) -> f64 {
    let seen = Rect::new(0.0, 0.0, shot.width.into(), shot.height.into());
    let reach = ids.iter().map(|id| {
        let place = scene.world(doc, *id);
        scene.reach_behind(doc, *id, shot.view * place, seen)
    });
    let reach = reach.fold(0.0, f32::max);
    let scale = shot.view.determinant().abs().sqrt();
    let room = f64::from(u16::MAX - shot.width.max(shot.height)) / 2.0;
    (f64::from(reach) * scale).ceil().min(MAX_MARGIN).min(room.floor())
}

fn crop(from: &Pixmap, margin: u16, width: u16, height: u16) -> Pixmap {
    let stride = usize::from(from.width());
    let (m, w) = (usize::from(margin), usize::from(width));
    let mut out = Pixmap::new(width, height);
    for (y, row) in out.data_mut().chunks_exact_mut(w.max(1)).enumerate() {
        let start = (y + m) * stride + m;
        row.copy_from_slice(&from.data()[start..start + w]);
    }
    out
}

impl Painter<'_> {
    fn canvas(&self) -> Rect {
        Rect::new(0.0, 0.0, self.width.into(), self.height.into())
    }

    fn visible(&self) -> Rect {
        self.clips.last().map_or_else(|| self.canvas(), |clip| clip.visible)
    }

    fn run(mut self) -> Pixmap {
        self.visit();
        self.take_pixels()
    }

    fn visit(&mut self) {
        let Root { ids, view, background, .. } = self.root;
        if let Some(color) = background {
            self.ctx.set_paint(paint::color(color, 1.0));
            self.ctx.fill_rect(&self.canvas());
        }
        for id in ids {
            if self.doc.get(*id).is_some_and(|n| n.kind == Kind::Page) {
                self.children(*id, view);
            } else {
                let parent = self.scene.parent(self.doc, *id);
                let place = parent.map_or(Affine::IDENTITY, |p| self.scene.world(self.doc, p));
                self.layer(*id, view * place);
            }
        }
    }

    /// The part of the picture that is behind a layer, seen through `change` of the pixels.
    fn seen_behind(&mut self, id: Id, change: Affine, size: [u16; 2]) -> Pixmap {
        let root = Root { view: change * self.root.view, ..self.root };
        let mut inner = painter(self.doc, self.scene, self.images, self.tools, root, size);
        inner.until = Some((id, false));
        inner.run()
    }

    fn push_clip(&mut self, world: Affine, path: BezPath, rule: Fill) {
        self.ctx.set_transform(world);
        self.ctx.set_fill_rule(rule);
        self.ctx.push_clip_path(&path);
        let bounds = world.transform_rect_bbox(path.bounding_box()).expand();
        let visible = self.visible().intersect(bounds);
        self.clips.push(ClipPath { visible, world, path, rule });
    }

    fn pop_clip(&mut self) {
        self.ctx.pop_clip();
        self.clips.pop();
    }

    /// Run `draw` in a layer of its own.
    fn isolated(&mut self, (blend, opacity): (BlendMode, f32), draw: impl FnOnce(&mut Self)) {
        self.ctx.push_layer(None, Some(blend), Some(opacity), None, None);
        self.layers += 1;
        draw(self);
        self.layers -= 1;
        self.ctx.pop_layer();
    }

    /// Run `draw` in a layer whose finished pixels go through a filter. `ink` is where the result
    /// can show on the canvas. Clips have to cut the result: the renderer would apply them to what
    /// goes into the filter, so they are taken off and put around it.
    fn filtered(&mut self, world: Affine, ink: Rect, look: (BlendMode, f32), filter: Filter, draw: impl FnOnce(&mut Self)) {
        let clips = std::mem::take(&mut self.clips);
        clips.iter().for_each(|_| self.ctx.pop_clip());
        let ink = ink.intersect(self.canvas());
        let cuts = |c: &ClipPath| {
            let place = crate::scene::keeps_axes(c.world).then(|| crate::scene::as_rect(&c.path)).flatten();
            place.is_none_or(|r| !c.world.transform_rect_bbox(r).contains_rect(ink))
        };
        let mut look = Some(look);
        let mut open = 1;
        for clip in clips.iter().filter(|c| cuts(c)) {
            let (blend, opacity) = look.take().unzip();
            self.ctx.set_transform(clip.world);
            self.ctx.set_fill_rule(clip.rule);
            self.ctx.push_layer(Some(&clip.path), blend, opacity, None, None);
            open += 1;
        }
        let (blend, opacity) = look.unzip();
        self.ctx.set_transform(world);
        self.ctx.push_layer(None, blend, opacity, None, Some(filter));
        self.ctx.set_blend_mode(paint::blend(crate::node::Blend::Normal));
        self.layers += open;
        draw(self);
        self.layers -= open;
        (0..open).for_each(|_| self.ctx.pop_layer());
        for clip in &clips {
            self.ctx.set_transform(clip.world);
            self.ctx.set_fill_rule(clip.rule);
            self.ctx.push_clip_path(&clip.path);
        }
        self.clips = clips;
    }

    /// Change the pixels drawn so far.
    fn rework(&mut self, change: impl FnOnce(&mut Self, &mut Pixmap)) {
        debug_assert_eq!(self.layers, 0, "an open layer cannot be read");
        self.clips.iter().for_each(|_| self.ctx.pop_clip());
        let mut pixels = self.take_pixels();
        change(self, &mut pixels);
        self.restart(pixels);
    }

    /// Finish the canvas. Clips must have been taken off the context.
    fn take_pixels(&mut self) -> Pixmap {
        let mut out = Pixmap::new(self.width, self.height);
        self.ctx.flush();
        self.ctx.render(&mut out, &mut self.tools.resources);
        self.ctx.reset();
        out
    }

    /// Continue on top of `base` with the same clips.
    fn restart(&mut self, base: Pixmap) {
        self.ctx.reset_transform();
        self.ctx.reset_paint_transform();
        let image = Image { image: ImageSource::Pixmap(Arc::new(base)), sampler: paint::sampler(ImageQuality::Low, 1.0) };
        self.ctx.set_paint(image);
        self.ctx.fill_rect(&self.canvas());
        for clip in &self.clips {
            self.ctx.set_transform(clip.world);
            self.ctx.set_fill_rule(clip.rule);
            self.ctx.push_clip_path(&clip.path);
        }
    }

    /// Draw onto a separate, empty canvas of the same size and place.
    fn separate(&mut self, draw: impl FnOnce(&mut Self)) -> Pixmap {
        let ctx = std::mem::replace(&mut self.ctx, context(self.width, self.height));
        let clips = std::mem::take(&mut self.clips);
        let layers = std::mem::replace(&mut self.layers, 0);
        draw(self);
        let out = self.take_pixels();
        (self.ctx, self.clips, self.layers) = (ctx, clips, layers);
        out
    }

    /// The same with the clips that are open here.
    fn separate_clipped(&mut self, draw: impl FnOnce(&mut Self)) -> Pixmap {
        let clips = std::mem::take(&mut self.clips);
        let out = self.separate(|p| {
            clips.iter().for_each(|c| p.push_clip(c.world, c.path.clone(), c.rule));
            draw(p);
            clips.iter().for_each(|_| p.pop_clip());
        });
        self.clips = clips;
        out
    }
}

#[cfg(test)]
mod tests;
