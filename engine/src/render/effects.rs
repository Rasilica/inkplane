//! Shadows, blurs, glass and grain around and behind a layer.

use super::{Painter, Root, cast, draw::{hides, is_opaque, shown}, noise, paint, painter, pixels};
use crate::{
    geometry::{self, Area},
    node::*,
    scene,
};
use kurbo::{Affine, BezPath, Rect, Shape as _, Size, Vec2};
use vello_cpu::{
    Pixmap,
    filter_effects::{EdgeMode, Filter, FilterPrimitive},
    peniko::{BlendMode, Compose, Fill, Mix},
};

/// Largest side, in pixels, of a glass surface computed as a whole.
const MAX_GLASS: f64 = 4096.0;
/// Takes what is drawn away from what is there.
const OUT: BlendMode = BlendMode { mix: Mix::Normal, compose: Compose::DestOut };

/// What of a layer the form of a shadow is made of.
#[derive(Clone, Copy)]
pub(super) enum Form {
    /// Everything it draws. The outline is this much larger, which leaves out nothing inside it.
    Cast(f64),
    /// The part that hides the shadow below it.
    Cover,
    /// Only the layers inside.
    Content,
}

/// Blur radius to standard deviation. Measured in Figma, whose canvas blurs less than the half of
/// the radius that its SVG files and CSS ask for.
fn deviation(radius: f32) -> f64 {
    f64::from(radius) * 0.43
}

/// The same for the renderer's blurred boxes, which come out narrower by the root of two.
fn box_deviation(sigma: f64) -> f32 {
    (sigma * std::f64::consts::SQRT_2).max(0.01) as f32
}

fn blur(deviation: f64) -> Filter {
    Filter::from_primitive(FilterPrimitive::gaussian_blur(deviation as f32, EdgeMode::None))
}

fn shift(effect: &Effect) -> Vec2 {
    Vec2::new(effect.offset[0].into(), effect.offset[1].into())
}

/// Radius of a box whose corners are all the same.
fn corner(node: &Node) -> f64 {
    node.corners[0].min(node.size[0].min(node.size[1]) / 2.0).into()
}

fn rule(area: &Area) -> Fill {
    if area.even_odd { Fill::EvenOdd } else { Fill::NonZero }
}

/// Part of a box that covers every pixel it touches.
fn covered(rect: Rect, radius: f64, world: Affine) -> Rect {
    let pixel = 1.5 / world.determinant().abs().sqrt().max(1e-6);
    // The corner of a circle reaches 1 - 1/√2 of its radius into the box.
    let inset = radius * 0.3 + pixel;
    rect.inflate(-inset, -inset)
}

/// What is left of `outer` around `hole`, as a path for the even-odd rule.
fn ring(outer: Rect, hole: Rect) -> Option<BezPath> {
    let hole = hole.intersect(outer);
    if hole.width() <= 0.0 || hole.height() <= 0.0 {
        return None;
    }
    let mut path = outer.to_path(0.0);
    path.extend(hole.path_elements(0.0));
    Some(path)
}

/// Pixels with the blur of an effect. `world` takes the space of the layer to them.
fn blurred(node: &Node, effect: &Effect, from: pixels::Buffer, world: Affine) -> pixels::Buffer {
    let scale = world.determinant().abs().sqrt() as f32;
    let end = deviation(effect.radius) as f32 * scale;
    let Some((start, stop, radius)) = effect.ramp else { return from.blur(end) };
    let [w, h] = node.size;
    let axis = [(stop[0] - start[0]) * w, (stop[1] - start[1]) * h];
    let length = (axis[0] * axis[0] + axis[1] * axis[1]).max(1e-6);
    let back = world.inverse();
    let along = |x: f32, y: f32| {
        let p = back * kurbo::Point::new(x.into(), y.into());
        ((p.x as f32 - start[0] * w) * axis[0] + (p.y as f32 - start[1] * h) * axis[1]) / length
    };
    pixels::ramp_blur(&from, deviation(radius) as f32 * scale, end, along)
}

impl Painter<'_> {
    /// Everything a layer draws, opaque and without effects. Only the coverage has a meaning.
    pub(super) fn silhouette(&mut self, node: &Node, areas: &[Area], world: Affine, form: Form) {
        let solid = std::mem::replace(&mut self.solid, true);
        let size = geometry::size(node);
        let black = [Paint::solid(Rgba::BLACK)].into();
        match form {
            _ if node.kind == Kind::Text => self.text(node, world),
            Form::Content => self.inside(node.id, node, areas, world),
            Form::Cast(spread) if spread != 0.0 => {
                self.bands(&[cast::grown(node, spread)], &black, size, world);
            }
            Form::Cast(_) | Form::Cover => {
                let is_cover = matches!(form, Form::Cover);
                let whole = is_cover && cast::hides_inside(node);
                let solid = whole || !is_cover && shown(&node.fills).any(|p| self.is_solid(p, size));
                if solid {
                    self.bands(&cast::regions(node, areas, whole), &black, size, world);
                } else {
                    self.fills(node, areas, size, world);
                }
                self.bands(&cast::strokes(node, areas, solid), &black, size, world);
                if cast::holds(node) {
                    self.inside(node.id, node, areas, world);
                }
            }
        }
        self.solid = solid;
    }

    /// Whether the silhouette of a box has no holes and nothing beyond its outline.
    fn is_whole(&mut self, node: &Node, spread: f64) -> bool {
        let size = geometry::size(node);
        (spread != 0.0 || shown(&node.fills).any(|p| self.is_solid(p, size))) && !(cast::holds(node) && self.overflows(node))
    }

    /// Whether a paint counts as opaque everywhere. A picture that leaves room at its sides does.
    fn is_solid(&mut self, paint: &Paint, size: Size) -> bool {
        match paint.kind {
            PaintKind::Other => false,
            PaintKind::Image => self.opaque_picture(paint, size).is_some(),
            _ => true,
        }
    }

    /// Whether nothing below a layer shows through what it draws.
    fn covers(&mut self, node: &Node) -> bool {
        let size = geometry::size(node);
        let by_picture = |p: &Paint| {
            p.opacity >= 1.0 && paint::is_plain(p.blend) && self.opaque_picture(p, size).is_some_and(|r| r.inflate(0.01, 0.01).contains_rect(node.rect()))
        };
        let fills = hides(node) || !cast::is_stroked(node) && shown(&node.fills).any(by_picture);
        fills && !(cast::holds(node) && self.overflows(node))
    }

    /// Where the result of an effect shows on the canvas.
    fn ink(&mut self, node: &Node, world: Affine) -> Rect {
        world.transform_rect_bbox(self.scene.extent(self.doc, node.id).ink)
    }

    pub(super) fn drop_shadow(&mut self, node: &Node, areas: &[Area], effect: &Effect, world: Affine) {
        let look = (paint::blend(effect.blend), 1.0);
        if effect.behind || self.covers(node) {
            return self.cast_shadow(node, areas, effect, look, world);
        }
        self.isolated(look, |p| {
            p.cast_shadow(node, areas, effect, (paint::blend(Blend::Normal), 1.0), world);
            p.isolated((OUT, 1.0), |p| p.silhouette(node, areas, world, Form::Cover));
        });
    }

    fn cast_shadow(&mut self, node: &Node, areas: &[Area], effect: &Effect, look: (BlendMode, f32), world: Affine) {
        let spread = scene::spread(node, effect);
        if let Some(by) = cast::plain_box(node, spread).filter(|_| self.is_whole(node, spread)) {
            return self.box_shadow(node, effect, by, look.0, world);
        }
        let filter = Filter::from_primitive(FilterPrimitive::DropShadowOnly {
            dx: effect.offset[0],
            dy: effect.offset[1],
            std_deviation: deviation(effect.radius) as f32,
            color: paint::color(effect.color, 1.0),
            edge_mode: EdgeMode::None,
        });
        let ink = self.ink(node, world);
        self.filtered(world, ink, look, filter, |p| p.silhouette(node, areas, world, Form::Cast(spread)));
    }

    /// Shadow of a box whose silhouette is `by` larger than itself.
    fn box_shadow(&mut self, node: &Node, effect: &Effect, by: f64, blend: BlendMode, world: Affine) {
        let shift = shift(effect);
        let radius = corner(node);
        let rect = node.rect().inflate(by, by);
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return;
        }
        self.ctx.set_transform(world * Affine::translate(shift));
        self.ctx.reset_paint_transform();
        self.ctx.set_blend_mode(blend);
        self.ctx.set_paint(paint::color(effect.color, 1.0));
        let round = if radius > 0.0 { (radius + by).max(0.0) as f32 } else { 0.0 };
        let sigma = box_deviation(deviation(effect.radius));
        let covered = is_opaque(&node.fills).then(|| covered(node.rect(), radius, world) - shift);
        // Even a black shadow is less than half a step of 255 from there on.
        let reach = 3.0 * deviation(effect.radius);
        match covered.and_then(|hole| ring(rect.inflate(reach, reach), hole)) {
            Some(ring) => {
                self.ctx.set_fill_rule(Fill::EvenOdd);
                self.ctx.fill_blurred_rounded_rect_in(&ring, &rect, round, sigma, false);
            }
            None => self.ctx.fill_blurred_rounded_rect(&rect, round, sigma),
        }
    }

    /// The form of a layer without the same form moved and made smaller.
    pub(super) fn inner_shadow(&mut self, node: &Node, areas: &[Area], effect: &Effect, world: Affine) {
        let shift = shift(effect);
        let (spread, sigma) = (scene::spread(node, effect), deviation(effect.radius));
        let blend = paint::blend(effect.blend);
        if let Some(by) = cast::plain_box(node, 0.0).filter(|_| self.is_whole(node, 0.0)) {
            let hole = node.rect().inflate(by - spread, by - spread) + shift;
            let hole = if hole.width() > 0.0 && hole.height() > 0.0 { hole } else { Rect::ZERO };
            let radius = corner(node);
            let radius = if radius > 0.0 { (radius + by - spread).max(0.0) } else { 0.0 };
            self.ctx.set_transform(world);
            self.ctx.reset_paint_transform();
            self.ctx.set_blend_mode(blend);
            self.ctx.set_paint(paint::color(effect.color, 1.0));
            self.ctx.set_fill_rule(Fill::NonZero);
            return self.ctx.fill_blurred_rounded_rect_in(&cast::grown(node, 0.0).path, &hole, radius as f32, box_deviation(sigma), true);
        }
        let bare = scene::is_frame(node) && node.clips && !cast::is_filled(node);
        let ink = self.ink(node, world);
        let [r, g, b, alpha] = effect.color.0;
        self.isolated((blend, alpha), |p| {
            p.silhouette(node, areas, world, if bare { Form::Content } else { Form::Cast(0.0) });
            p.ctx.set_blend_mode(BlendMode::new(Mix::Normal, Compose::SrcAtop));
            p.ctx.reset_paint_transform();
            p.ctx.set_paint(paint::color(Rgba([r, g, b, 1.0]), 1.0));
            p.ctx.reset_transform();
            p.ctx.fill_rect(&ink.intersect(p.canvas()));
            let form = if bare { Form::Content } else { Form::Cast(-spread) };
            let hole = |p: &mut Self| p.silhouette(node, areas, world * Affine::translate(shift), form);
            if sigma <= 0.05 {
                p.isolated((OUT, 1.0), hole);
            } else {
                p.filtered(world, ink, (OUT, 1.0), blur(sigma), hole);
            }
        });
    }

    /// Where a layer changes what is behind it, as coverage of a `part` of the canvas within the
    /// open clips: all of its outline for glass, otherwise only where it shows something.
    pub(super) fn cover(&mut self, node: &Node, kind: EffectKind, areas: &[Area], world: Affine, part: Rect) -> Pixmap {
        let is_whole = kind == EffectKind::Glass || node.extra.lens != Lens::default();
        let shift = Affine::translate(-part.origin().to_vec2());
        let root = Root { view: shift * self.root.view, ..self.root };
        let size = [part.width(), part.height()].map(|v| v as u16);
        let mut own = painter(self.doc, self.scene, self.images, self.tools, root, size);
        self.clips.iter().for_each(|c| own.push_clip(shift * c.world, c.path.clone(), c.rule));
        let world = shift * world;
        match is_whole {
            true => own.bands(&cast::regions(node, areas, true), &[Paint::solid(Rgba::BLACK)].into(), geometry::size(node), world),
            false => own.silhouette(node, areas, world, Form::Cast(0.0)),
        }
        self.clips.iter().for_each(|_| own.pop_clip());
        own.take_pixels()
    }

    /// The part of the canvas that shows what is behind a layer: frames around it may cut it off.
    fn window(&mut self, node: &Node) -> Rect {
        let mut out = self.canvas();
        let mut at = self.scene.parent(self.doc, node.id);
        while let Some(frame) = at.and_then(|id| self.scene.node(self.doc, id)) {
            if frame.clips && !matches!(frame.kind, Kind::Page | Kind::Document) {
                let place = self.root.view * self.scene.world(self.doc, frame.id);
                out = out.intersect(place.transform_rect_bbox(frame.rect()));
            }
            at = self.scene.parent(self.doc, frame.id);
        }
        out
    }

    /// Exchange what is behind the painted parts of a layer for the same, blurred or bent.
    pub(super) fn behind(&mut self, node: &Node, effect: &Effect, areas: &[Area], world: Affine, opacity: f32) {
        // Inside an isolated layer there is nothing behind yet.
        if self.layers > 0 {
            return;
        }
        let is_glass = effect.kind == EffectKind::Glass;
        let mut shape = areas.iter().map(|a| a.path.bounding_box()).reduce(|a, b| a.union(b)).unwrap_or(node.rect());
        if !is_glass {
            let around = cast::seen_around(node);
            shape = shape.inflate(around, around);
        }
        if cast::holds(node) {
            shape = shape.union(self.scene.extent(self.doc, node.id).ink);
        }
        let full = world.transform_rect_bbox(shape);
        let shown = full.intersect(self.canvas());
        if shown.width() < 1.0 || shown.height() < 1.0 {
            return;
        }
        let scale = world.determinant().abs().sqrt() as f32;
        let sigma = deviation(effect.radius.max(effect.ramp.map_or(0.0, |r| r.2))) as f32 * scale;
        // The bevels of opposite edges meet in the middle.
        let most = (shape.width().min(shape.height()) / 2.0) as f32;
        let glass = effect.glass.filter(|_| is_glass).map(|g| Glass { depth: g.depth.min(most), ..g });
        // The bevel needs the true edges, so its box may reach past the canvas.
        let whole = glass.is_some() && full.width().max(full.height()) <= MAX_GLASS;
        let area = if whole { full } else { shown };
        let margin = f64::from((sigma * 3.0).ceil() + glass.map_or(0.0, |g| g.depth * g.refraction * (1.0 + pixels::SPLIT) * scale)).ceil();
        let form = area.inflate(margin, margin).expand();
        let place = shown.inflate(margin, margin).expand();
        let size = [place.width() as usize, place.height() as usize];
        let start = [place.x0 as i32, place.y0 as i32];
        let to_place = |world: Affine| Affine::translate((-place.x0, -place.y0)) * world;
        let window = self.window(node);
        let cover = self.cover(node, effect.kind, areas, world, place);
        let Lens { magnification, saturation } = node.extra.lens;
        self.rework(|p, base| {
            let source = if magnification > 1.0 {
                // Drawn larger rather than stretched, so that it stays sharp.
                let zoom = Affine::scale_about(magnification.into(), world * node.rect().center());
                pixels::Buffer::whole(&p.seen_behind(node.id, to_place(zoom), size.map(|s| s as u16)))
            } else {
                let within = [[window.x0, window.x1], [window.y0, window.y1]].map(|[a, b]| [a.round() as i32, b.round() as i32 - 1]);
                pixels::Buffer::from_pixmap(base, start, size, within)
            };
            let blur = |from| blurred(node, effect, from, to_place(world));
            let buffer = match glass {
                Some(glass) => {
                    let buffer = blur(source).saturate(saturation);
                    let size = [form.width() as usize, form.height() as usize];
                    let alpha = p.coverage(areas, Affine::translate((-form.x0, -form.y0)) * world, size[0], size[1]);
                    let from = [place.x0 - form.x0, place.y0 - form.y0].map(|v| v as usize);
                    pixels::glass(&buffer, &alpha, size, from, &glass, scale)
                }
                None => {
                    let seen = p.coverage(&[Area::new(shape.to_path(0.0))], to_place(world), size[0], size[1]);
                    source.inside(&seen, blur).saturate(saturation)
                }
            };
            pixels::replace(base, &buffer, start, &cover, opacity);
        });
    }

    /// Coverage of an outline on its own small canvas, 0 to 255.
    fn coverage(&mut self, areas: &[Area], place: Affine, w: usize, h: usize) -> Vec<f32> {
        let mut ctx = super::context(w as u16, h as u16);
        ctx.set_transform(place);
        ctx.set_paint(paint::color(Rgba::BLACK, 1.0));
        for area in areas {
            ctx.set_fill_rule(rule(area));
            ctx.fill_path(&area.path);
        }
        let mut out = Pixmap::new(w as u16, h as u16);
        ctx.flush();
        ctx.render(&mut out, &mut self.tools.resources);
        out.data().iter().map(|p| f32::from(p.a)).collect()
    }

    /// Run `draw`, which draws a layer without its shadow, and put the grain of the layer on it.
    pub(super) fn grained(&mut self, node: &Node, world: Affine, draw: impl FnOnce(&mut Self)) {
        let grains: Vec<&Effect> = node.effects.iter().filter(|e| e.visible && e.kind == EffectKind::Noise).collect();
        if self.solid || grains.is_empty() {
            return draw(self);
        }
        // On an opaque layer the grain only has to stay on it.
        let is_simple = |e: &&Effect| !paint::is_missing(e.blend) && e.blend != Blend::LinearDodge;
        if self.covers(node) && grains.iter().all(is_simple) {
            let all = |p: &mut Self| {
                draw(p);
                grains.iter().for_each(|e| p.noise(e, node, world, BlendMode::new(paint::blend(e.blend).mix, Compose::SrcAtop)));
            };
            if self.layers == 0 && self.scene.extent(self.doc, node.id).backdrop.is_some() {
                let pixels = self.separate(all);
                return self.put(pixels);
            }
            return self.isolated((paint::blend(Blend::Normal), 1.0), all);
        }
        // Otherwise it is as clear as the layer and makes it less so.
        let content = self.separate(draw);
        let out = self.separate(|p| {
            p.put(content.clone());
            for effect in grains {
                let grain = p.separate(|p| {
                    p.put(content.clone());
                    p.noise(effect, node, world, BlendMode::new(Mix::Normal, Compose::SrcIn));
                });
                match paint::is_missing(effect.blend) {
                    true => p.mix(grain, effect.blend),
                    false => p.isolated((paint::blend(effect.blend), 1.0), |p| p.put(grain)),
                }
            }
        });
        self.put(out);
    }

    pub(super) fn noise(&mut self, effect: &Effect, node: &Node, world: Affine, blend: BlendMode) {
        let shown = self.ink(node, world).intersect(self.canvas()).expand();
        let (w, h) = (shown.width().max(0.0) as usize, shown.height().max(0.0) as usize);
        if w == 0 || h == 0 {
            return;
        }
        let place = Affine::translate(-node.rect().center().to_vec2()) * world.inverse() * Affine::translate((shown.x0, shown.y0));
        let grain = noise::grain(w, h, &effect.grain, effect.color, place);
        self.ctx.reset_transform();
        self.ctx.set_blend_mode(blend);
        self.ctx.set_fill_rule(Fill::NonZero);
        self.image_at(grain.into_pixmap(), (shown.x0, shown.y0), Affine::IDENTITY);
        self.ctx.fill_rect(&shown);
    }

    /// Run `draw` with an effect, on its own when only [`Self::mix`] can blend it.
    pub(super) fn cast(&mut self, effect: &Effect, draw: impl FnOnce(&mut Self, &Effect)) {
        if self.layers > 0 || !paint::is_missing(effect.blend) {
            return draw(self, effect);
        }
        let pixels = self.separate(|p| draw(p, &Effect { blend: Blend::Normal, ..effect.clone() }));
        self.mix(pixels, effect.blend);
    }

    /// Effects that change the finished pixels of a layer, which are within `ink`.
    pub(super) fn finish(&self, node: &Node, mut pixmap: Pixmap, world: Affine, ink: Rect) -> Pixmap {
        // One more pixel around, which is clear for those that look past the edge.
        let area = ink.inflate(1.0, 1.0).expand().intersect(self.canvas());
        let [x, y, w, h] = [area.x0, area.y0, area.width(), area.height()].map(|v| v.max(0.0) as usize);
        let world = Affine::translate((-area.x0, -area.y0)) * world;
        let scale = world.determinant().abs().sqrt() as f32;
        let place = Affine::translate(-node.rect().center().to_vec2()) * world.inverse();
        let mut out = pixels::Buffer::from_pixmap(&pixmap, [x as i32, y as i32], [w, h], [[0, i32::MAX]; 2]);
        for effect in node.effects.iter().filter(|e| e.visible) {
            match (effect.kind, effect.ramp) {
                (EffectKind::Texture, _) => {
                    let Grain { size, clip, .. } = effect.grain;
                    out = noise::roughen(&out, size, effect.radius * scale, clip, place);
                }
                (EffectKind::LayerBlur, Some(_)) => out = blurred(node, effect, out, world),
                _ => {}
            }
        }
        out.write(&mut pixmap, [x, y]);
        pixmap
    }

    pub(super) fn layer_blur(node: &Node) -> Option<Filter> {
        let found = node.effects.iter().find(|e| e.visible && e.kind == EffectKind::LayerBlur && e.ramp.is_none())?;
        (found.radius > 0.1).then(|| blur(deviation(found.radius)))
    }
}
