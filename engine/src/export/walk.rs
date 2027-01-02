//! From layers to a list of shapes, letters and pictures, in drawing order.

use super::{
    list::{Fill, Group, Ink, Item, Letters, Pen, Picture, Shadow},
    raster,
};
use crate::{
    doc::Document,
    geometry::{self, Area, Band, stroke::outside},
    id::Id,
    node::{Text, *},
    render::{self, cast, Images, Part, Pixmap, Renderer, Shot, shown},
    scene::{self, Scene, deviation, text_limits, with_effects},
    text,
};
use kurbo::{Affine, BezPath, Rect, Shape as _, Size, Vec2};
use rustc_hash::FxHashSet;
use std::sync::Arc;

/// Longest side in pixels of a part that has to become a picture.
const MAX_PICTURE: f64 = 4096.0;
/// Side in pixels of a gradient neither format knows.
const SAMPLED: f64 = 512.0;

pub struct Walker<'a> {
    pub doc: &'a Document,
    pub scene: &'a mut Scene,
    pub images: &'a dyn Images,
    pub renderer: &'a mut Renderer,
    /// Layers exported together; glass shows nothing from outside them.
    pub roots: &'a [Id],
    /// The format can blur, so shadows stay shapes.
    pub soft: bool,
    /// Pixels for each unit of the parts that become pictures.
    pub detail: f64,
    /// What the numbers of pictures made on the way mean.
    pub space: &'a raster::Space,
    /// For drawings that move: the layers something moves in. Each layer is then drawn apart, and
    /// where it goes is an empty group.
    pub moving: Option<&'a FxHashSet<Id>>,
}

/// Box of a layer with strokes and effects but without the slack kept for redrawing.
pub fn bounds(doc: &Document, scene: &mut Scene, id: Id) -> Option<Rect> {
    let node = scene.node(doc, id).filter(|n| n.visible)?;
    let is_page = node.kind == Kind::Page;
    let holds_only = is_page || matches!(node.kind, Kind::Group);
    let mut out = (!holds_only).then(|| {
        let own = node.rect();
        match shown(&node.strokes).next() {
            None => own,
            Some(_) if node.kind == Kind::Text => {
                let reach = geometry::stroke::reach(&node);
                own.inflate(reach, reach)
            }
            Some(_) => geometry::stroke::extent(&node, &scene.areas(doc, id)).map_or(own, |drawn| drawn.union(own)),
        }
    });
    if !node.clips && node.kind != Kind::Boolean {
        for child in scene.children(doc, id) {
            let Some(inner) = bounds(doc, scene, child) else { continue };
            let place = scene.node(doc, child).map_or(Affine::IDENTITY, |n| n.transform.affine());
            let inner = place.transform_rect_bbox(inner);
            out = Some(out.map_or(inner, |o| o.union(inner)));
        }
    }
    out.map(|base| with_effects(&node, base))
}

fn ink_of(paint: &Paint) -> Option<Ink> {
    match paint.kind {
        PaintKind::Solid => Some(Ink::Solid(faded(paint.color, paint.opacity))),
        _ => None,
    }
}

fn faded(color: Rgba, opacity: f32) -> Rgba {
    let [r, g, b, a] = color.0;
    Rgba([r, g, b, a * opacity])
}

fn sorted(paint: &Paint) -> Vec<(f32, Rgba)> {
    let mut stops: Vec<_> = paint.stops.iter().map(|s| (s.at.clamp(0.0, 1.0), faded(s.color, paint.opacity))).collect();
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    stops
}

fn whole(areas: &[Area]) -> BezPath {
    areas.iter().flat_map(|a| a.path.elements().iter().copied()).collect()
}

impl Walker<'_> {
    /// Layers of a parent from back to front, with masks applied. `world` leads to the page.
    pub fn children(&mut self, id: Id, world: Affine) -> Vec<Item> {
        let Some(node) = self.scene.node(self.doc, id) else { return Vec::new() };
        let mut list = self.scene.children(self.doc, id);
        if node.stack.as_ref().is_some_and(|s| s.reverse_z) {
            list.reverse();
        }
        let is_mask =
            |s: &mut Self, id: Id| s.scene.node(s.doc, id).is_some_and(|n| n.mask.is_some() && n.visible);
        let mut out = Vec::new();
        let mut at = 0;
        while at < list.len() {
            if !is_mask(self, list[at]) {
                out.extend(self.inside(list[at], world));
                at += 1;
                continue;
            }
            let next = (at + 1..list.len()).find(|i| is_mask(self, list[*i])).unwrap_or(list.len());
            let content: Vec<Item> = list[at + 1..next].iter().filter_map(|id| self.inside(*id, world)).collect();
            if !content.is_empty() {
                out.extend(self.masked(list[at], content, world));
            }
            at = next;
        }
        out
    }

    fn inside(&mut self, id: Id, world: Affine) -> Option<Item> {
        if self.moving.is_none() {
            return self.layer(id, world);
        }
        let node = self.scene.node(self.doc, id)?;
        is_drawn(&node).then(|| Item::Group(Box::new(Group { layer: Some(id), ..Group::default() })))
    }

    fn masked(&mut self, mask: Id, items: Vec<Item>, world: Affine) -> Option<Item> {
        let node = self.scene.node(self.doc, mask)?;
        let kind = node.mask.unwrap_or_default();
        let plain = node.opacity >= 1.0
            && node.effects.iter().all(|e| !e.visible)
            && shown(&node.strokes).next().is_none()
            && !matches!(node.kind, Kind::Text | Kind::Group)
            && self.scene.children(self.doc, mask).is_empty();
        let by_outline = kind == MaskKind::Outline || kind == MaskKind::Alpha && plain && render::is_opaque(&node.fills);
        if by_outline && node.kind != Kind::Text {
            let areas = self.scene.areas(self.doc, mask);
            let even_odd = areas.iter().any(|a| a.even_odd);
            return Some(Group::clipped(node.transform.affine() * whole(&areas), even_odd, items));
        }
        let shape = self.inside(mask, world).into_iter().collect();
        let group = Group { mask: Some((shape, kind == MaskKind::Luminance)), items, ..Group::default() };
        Some(Item::Group(Box::new(group)))
    }

    /// One layer and everything inside it. `parent` leads from its parent to the page.
    pub fn layer(&mut self, id: Id, parent: Affine) -> Option<Item> {
        let node = self.scene.node(self.doc, id)?;
        if !is_drawn(&node) || node.opacity <= 0.0 && self.moving.is_none() {
            return None;
        }
        let world = parent * node.transform.affine();
        let mut group = Group {
            name: Some(node.name.clone()),
            place: node.transform.affine(),
            opacity: node.opacity,
            blend: node.blend,
            ..Group::default()
        };
        let blur = node.effects.iter().find(|e| e.visible && e.kind == EffectKind::LayerBlur && e.radius > 0.1);
        let as_pixels = node.effects.iter().any(|e| e.visible && (e.kind == EffectKind::Texture || e.ramp.is_some()))
            || blur.is_some() && !self.soft;
        if as_pixels {
            // The layer's opacity is in the pixels already and must not count twice.
            group.opacity = 1.0;
            group.items.extend(self.flat(id, world));
            return Some(Item::Group(Box::new(group)));
        }
        group.blur = blur.map_or(0.0, |e| deviation(e.radius));
        let areas = if node.kind == Kind::Text { Arc::default() } else { self.scene.areas(self.doc, id) };
        for effect in node.effects.iter().filter(|e| e.visible) {
            if matches!(effect.kind, EffectKind::BackgroundBlur | EffectKind::Glass) {
                let around = bounds(self.doc, self.scene, id).unwrap_or_else(|| node.rect());
                group.items.extend(self.picture(id, Part::Behind(self.roots), around, world));
                break;
            }
        }
        let content = if node.kind == Kind::Text {
            self.text(id, &node, world)
        } else {
            self.content(id, &node, &areas, world)
        };
        group.items.extend(content);
        (!group.items.is_empty()).then(|| Item::Group(Box::new(group)))
    }

    // ── Pictures ──────────────────────────────────────────────────────────

    /// Draw `area` of a layer into pixels. The result is in the layer's coordinates.
    fn pixels(&mut self, area: Rect, world: Affine, draw: impl FnOnce(&mut Self, Shot) -> Pixmap) -> Option<Item> {
        let on_page = world.transform_rect_bbox(area);
        let detail = self.detail.min(MAX_PICTURE / on_page.width().max(on_page.height()).max(1.0));
        let (w, h) = ((on_page.width() * detail).ceil(), (on_page.height() * detail).ceil());
        if !(w >= 1.0 && h >= 1.0) || world.determinant().abs() < 1e-9 {
            return None;
        }
        let view = Affine::scale(detail) * Affine::translate(-on_page.origin().to_vec2());
        let shot = Shot { view, width: w as u16, height: h as u16, background: None };
        let pixmap = draw(self, shot);
        let bytes = raster::png(&pixmap, None, self.space)?;
        let place = world.inverse() * view.inverse();
        Some(Item::Picture(Picture { bytes: bytes.into(), size: [w as u32, h as u32], place, opacity: 1.0 }))
    }

    fn picture(&mut self, id: Id, part: Part, area: Rect, world: Affine) -> Option<Item> {
        self.pixels(area, world, |s, shot| s.renderer.part(s.doc, s.scene, s.images, id, part, shot))
    }

    /// A layer that only pixels can show, with its opacity but without its blend mode.
    fn flat(&mut self, id: Id, world: Affine) -> Option<Item> {
        let area = bounds(self.doc, self.scene, id)?;
        self.pixels(area, world, |s, shot| s.renderer.render(s.doc, s.scene, s.images, &[id], shot))
    }

    // ── Shapes ────────────────────────────────────────────────────────────

    /// All that casts the shadow of a layer as one path, larger by `spread`, or with `whole` the
    /// part that hides it. None when that is not an outline.
    fn form(&mut self, id: Id, node: &Node, areas: &[Area], spread: f64, whole: bool) -> Option<Area> {
        let grows = geometry::is_box(node) || node.kind == Kind::Ellipse;
        let has_shape = node.kind == Kind::Text || shown(&node.fills).any(|p| p.kind != PaintKind::Image);
        if cast::holds(node) && (!has_shape || self.overflows(id, node)) {
            return None;
        }
        let is_whole = spread != 0.0 || (has_shape || whole) && node.stroke.dash.is_empty();
        if grows && is_whole {
            let band = if whole { Band { path: cast::whole(node), ..Band::default() } } else { cast::grown(node, spread) };
            return Some(Area { even_odd: band.even_odd, ..Area::new(band.path) });
        }
        let mut bands = if has_shape || whole { cast::regions(node, areas, whole) } else { Vec::new() };
        bands.extend(cast::strokes(node, areas, has_shape || whole));
        if bands.is_empty() || bands.iter().any(|b| b.clip.is_some()) || cast::is_filled(node) && !has_shape && !whole {
            return None;
        }
        let mut found: Vec<Area> = bands.into_iter().map(|b| Area { even_odd: b.even_odd, ..Area::new(b.path) }).collect();
        if found.len() == 1 { found.pop() } else { geometry::boolean::merge(&found).ok().map(Area::new) }
    }

    fn outline_shadow(&mut self, id: Id, node: &Node, effect: &Effect, areas: &[Area]) -> Option<Item> {
        let spread = scene::spread(node, effect);
        let form = self.form(id, node, areas, spread, false)?;
        let shift = Affine::translate((f64::from(effect.offset[0]), f64::from(effect.offset[1])));
        let fill = Fill { path: shift * form.path, even_odd: form.even_odd, ink: Ink::Solid(effect.color), blend: Blend::Normal, pen: None };
        let sigma = deviation(effect.radius);
        let soft = Group { blur: sigma, blend: effect.blend, items: vec![Item::Fill(fill)], ..Group::default() };
        let out = Item::Group(Box::new(soft));
        if effect.behind || render::hides(node) {
            return Some(out);
        }
        let hidden = self.form(id, node, areas, 0.0, true)?;
        let reach = f64::from(effect.offset[0]).hypot(effect.offset[1].into()) + spread.abs() + sigma * 4.0 + 1.0;
        Some(Group::clipped(outside(&hidden.path, reach).path, true, vec![out]))
    }

    /// Shadows below `items`, which are all the layer draws.
    fn shaded(&mut self, id: Id, node: &Node, areas: &[Area], world: Affine, items: Vec<Item>) -> Vec<Item> {
        let shadows: Vec<&Effect> =
            node.effects.iter().filter(|e| e.visible && e.kind == EffectKind::DropShadow).collect();
        if shadows.is_empty() {
            return items;
        }
        if node.kind != Kind::Text && (self.soft || shadows.iter().all(|e| e.radius <= 0.1)) {
            let below: Option<Vec<Item>> = shadows.iter().map(|e| self.outline_shadow(id, node, e, areas)).collect();
            if let Some(mut out) = below {
                out.extend(items);
                return out;
            }
        }
        let plain = |e: &&Effect| matches!(e.blend, Blend::Normal | Blend::PassThrough) && scene::spread(node, e) == 0.0;
        if self.soft && shadows.iter().all(plain) && (render::hides(node) || !cast::hides_inside(node)) {
            let shadows = shadows
                .iter()
                .map(|e| Shadow { offset: e.offset, deviation: deviation(e.radius), color: e.color, behind: e.behind })
                .collect();
            return vec![Item::Group(Box::new(Group { shadows, items, ..Group::default() }))];
        }
        let own = bounds(self.doc, self.scene, id).unwrap_or_else(|| node.rect());
        let mut out = Vec::new();
        for effect in shadows {
            if let Some(picture) = self.picture(id, Part::Effect(effect), own, world) {
                out.push(blended(effect.blend, picture));
            }
        }
        out.extend(items);
        out
    }

    fn inner(&mut self, id: Id, node: &Node, effect: &Effect, areas: &[Area], world: Affine) -> Vec<Item> {
        let spread = scene::spread(node, effect);
        let forms = if node.kind == Kind::Text || cast::is_filled(node) && (self.soft || effect.radius <= 0.1) {
            self.form(id, node, areas, 0.0, false).zip(self.form(id, node, areas, -spread, false))
        } else {
            None
        };
        let Some((form, smaller)) = forms else {
            let around = bounds(self.doc, self.scene, id).unwrap_or_else(|| node.rect());
            let picture = self.picture(id, Part::Effect(effect), around, world);
            return picture.map(|p| blended(effect.blend, p)).into_iter().collect();
        };
        let shift = Vec2::new(effect.offset[0].into(), effect.offset[1].into());
        let sigma = deviation(effect.radius);
        let reach = shift.hypot() + spread.abs() + sigma * 4.0 + 2.0;
        let mut path = form.path.bounding_box().inflate(reach, reach).to_path(0.0);
        path.extend((Affine::translate(shift) * smaller.path).iter());
        let fill = Fill { path, even_odd: true, ink: Ink::Solid(effect.color), blend: Blend::Normal, pen: None };
        let soft = Group { blur: sigma, blend: effect.blend, items: vec![Item::Fill(fill)], ..Group::default() };
        vec![Group::clipped(form.path, form.even_odd, vec![Item::Group(Box::new(soft))])]
    }

    fn inner_shadows(&mut self, id: Id, node: &Node, areas: &[Area], world: Affine, out: &mut Vec<Item>) {
        for effect in node.effects.iter().filter(|e| e.visible && e.kind == EffectKind::InnerShadow) {
            out.extend(self.inner(id, node, effect, areas, world));
        }
    }

    /// Grain on top of everything else of a layer.
    fn noise(&mut self, id: Id, node: &Node, world: Affine, out: &mut Vec<Item>) {
        for effect in node.effects.iter().filter(|e| e.visible && e.kind == EffectKind::Noise) {
            let around = bounds(self.doc, self.scene, id).unwrap_or_else(|| node.rect());
            let picture = self.picture(id, Part::Effect(effect), around, world);
            out.extend(picture.map(|p| blended(effect.blend, p)));
        }
    }

    fn content(&mut self, id: Id, node: &Arc<Node>, areas: &[Area], world: Affine) -> Vec<Item> {
        let size = geometry::size(node);
        let mut out = Vec::new();
        for area in areas {
            for paint in shown(cast::fills_of(node, area)) {
                out.extend(self.fill(paint, size, &area.path, area.even_odd));
            }
        }
        if cast::strokes_first(node) {
            out.extend(self.strokes(node, areas, size));
        }
        if node.kind != Kind::Boolean {
            let inside = self.children(id, world);
            match areas.first().filter(|_| node.clips && !inside.is_empty()) {
                Some(area) if node.corners != [0.0; 4] || self.moving.is_some_and(|m| m.contains(&id)) || self.overflows(id, node) => out.push(Group::clipped(area.path.clone(), false, inside)),
                _ => out.extend(inside),
            }
        }
        if cast::is_below_stroke(node) {
            self.inner_shadows(id, node, areas, world, &mut out);
        }
        if !cast::strokes_first(node) {
            out.extend(self.strokes(node, areas, size));
        }
        if !cast::is_below_stroke(node) {
            self.inner_shadows(id, node, areas, world, &mut out);
        }
        self.noise(id, node, world, &mut out);
        self.shaded(id, node, areas, world, out)
    }

    /// Whether something inside would show beyond the box of a frame.
    fn overflows(&mut self, id: Id, node: &Node) -> bool {
        let frame = node.rect();
        self.scene.children(self.doc, id).iter().any(|c| {
            let Some(child) = self.scene.node(self.doc, *c).filter(|n| n.visible) else { return false };
            let ink = bounds(self.doc, self.scene, *c).unwrap_or(Rect::ZERO);
            let ink = child.transform.affine().transform_rect_bbox(ink);
            let slack = if child.kind == Kind::Text { 1.0 } else { 0.01 };
            !frame.inflate(slack, slack).contains_rect(ink)
        })
    }

    fn strokes(&mut self, node: &Node, areas: &[Area], size: Size) -> Vec<Item> {
        if shown(&node.strokes).next().is_none() {
            return Vec::new();
        }
        if let Some(lines) = self.lines(node, areas, size) {
            return lines;
        }
        let edges = geometry::edges(node, areas);
        let bands = geometry::bands(node, areas, &edges);
        let mut out = Vec::new();
        for band in &bands {
            let items: Vec<Item> =
                shown(&node.strokes).flat_map(|p| self.fill(p, size, &band.path, band.even_odd)).collect();
            match &band.clip {
                Some(clip) if !items.is_empty() => out.push(Group::clipped(clip.path.clone(), clip.even_odd, items)),
                _ => out.extend(items),
            }
        }
        out
    }

    /// Strokes as lines, for drawings that move, when nothing about them needs an outline.
    fn lines(&mut self, node: &Node, areas: &[Area], size: Size) -> Option<Vec<Item>> {
        self.moving?;
        let lines = geometry::stroke::lines(node, areas)?;
        if shown(&node.strokes).any(is_picture) {
            return None;
        }
        let trim = node.extra.trim.unwrap_or([0.0, 1.0]);
        let mut out = Vec::new();
        for (path, line) in lines {
            for paint in shown(&node.strokes) {
                let Some(ink) = self.ink(paint, size) else { continue };
                out.push(Item::Fill(Fill { path: path.clone(), even_odd: false, ink, blend: paint.blend, pen: Some(Pen { line: line.clone(), trim }) }));
            }
        }
        Some(out)
    }

    /// One paint inside an outline.
    fn fill(&mut self, paint: &Paint, size: Size, path: &BezPath, even_odd: bool) -> Option<Item> {
        if is_picture(paint) {
            let picture = match paint.kind {
                PaintKind::Image => self.image(paint, size)?,
                _ => sampled(paint, path.bounding_box(), render::from_unit(paint, size)?, self.space)?,
            };
            return Some(blended(paint.blend, Group::clipped(path.clone(), even_odd, vec![Item::Picture(picture)])));
        }
        let ink = self.ink(paint, size)?;
        Some(Item::Fill(Fill { path: path.clone(), even_odd, ink, blend: paint.blend, pen: None }))
    }

    fn ink(&mut self, paint: &Paint, size: Size) -> Option<Ink> {
        if paint.kind == PaintKind::Image {
            return Some(Ink::Tiles(self.image(paint, size)?));
        }
        if paint.kind == PaintKind::Other {
            return None;
        }
        if let Some(ink) = ink_of(paint) {
            return Some(ink);
        }
        let stops = sorted(paint);
        let last = stops.last()?.1;
        let place = render::from_unit(paint, size).filter(|_| stops.len() > 1);
        let Some(place) = place else { return Some(Ink::Solid(last)) };
        match paint.kind {
            PaintKind::Linear => Some(Ink::Gradient { radial: false, stops, place }),
            _ => Some(Ink::Gradient { radial: true, stops, place }),
        }
    }

    fn image(&mut self, paint: &Paint, size: Size) -> Option<Picture> {
        let hash: &Text = paint.image.as_ref()?;
        let [w, h] = self.renderer.full_size(self.images, hash, size)?;
        let place = render::placement(paint, size, [w, h])?;
        if let Some(pixmap) = self.renderer.made(self.images, paint, size, self.detail) {
            let [pw, ph] = [pixmap.width(), pixmap.height()].map(u32::from);
            let place = place * Affine::scale_non_uniform(w / f64::from(pw), h / f64::from(ph));
            let bytes = raster::png(&pixmap, None, self.space)?.into();
            return Some(Picture { bytes, size: [pw, ph], place, opacity: paint.opacity });
        }
        Some(Picture { bytes: self.images.image(hash)?, size: [w as u32, h as u32], place, opacity: paint.opacity })
    }

    // ── Text ──────────────────────────────────────────────────────────────

    fn text(&mut self, id: Id, node: &Node, world: Affine) -> Vec<Item> {
        let Some(block) = node.text() else { return Vec::new() };
        let layout = self.scene.texts.layout(block, text_limits(node, block));
        let size = geometry::size(node);
        let style = |index: u16| match index {
            0 => &block.style,
            i => block.runs.get(usize::from(i) - 1).map_or(&block.style, |r| &r.style),
        };
        let fills = |index: u16| style(index).fills.as_ref().or(block.style.fills.as_ref()).unwrap_or(&node.fills).clone();
        let mut out = Vec::new();
        let mut next = 0;
        while let Some(run) = layout.runs.get(next) {
            let first = next;
            next += 1;
            if run.has_colors() {
                let slack = f64::from(run.size);
                out.extend(self.picture(id, Part::Run(first), node.rect().inflate(slack, slack), world));
                continue;
            }
            // A fallback font starts a new run in the middle of what is one text to a reader.
            let line = |r: &text::GlyphRun| layout.glyphs.get(r.glyphs.start as usize).map(|g| (r.style, g.y.to_bits()));
            while layout.runs.get(next).is_some_and(|r| line(r) == line(run) && !r.has_colors()) {
                next += 1;
            }
            for paint in shown(&fills(run.style)) {
                if is_picture(paint) {
                    let path = layout.runs[first..next].iter().flat_map(|r| text::outline_run(&layout, r)).collect();
                    out.extend(self.fill(paint, size, &path, false));
                    continue;
                }
                let Some(ink) = self.ink(paint, size) else { continue };
                let font = &style(run.style).font;
                let (weight, _, slant) = text::attributes(&font.style);
                out.push(Item::Letters(Letters {
                    text: layout.clone(),
                    runs: first..next,
                    characters: block.characters.clone(),
                    family: font.family.clone(),
                    weight: weight.value() as u16,
                    italic: slant != Default::default(),
                    ink,
                    blend: paint.blend,
                }));
            }
        }
        for line in &layout.rules {
            for paint in shown(&fills(line.style)) {
                out.extend(self.fill(paint, size, &line.rect().to_path(0.0), false));
            }
        }
        let is_over = |e: &Effect| e.visible && e.kind == EffectKind::InnerShadow;
        let mut areas = Vec::new();
        if shown(&node.strokes).next().is_some() || node.effects.iter().any(is_over) {
            areas.push(Area::new(text::outline(&layout)));
            self.inner_shadows(id, node, &areas, world, &mut out);
            out.extend(self.strokes(node, &areas, size));
        }
        self.noise(id, node, world, &mut out);
        self.shaded(id, node, &areas, world, out)
    }
}

fn is_drawn(node: &Node) -> bool {
    node.visible && !matches!(node.kind, Kind::Slice | Kind::Variable | Kind::VariableSet)
}

fn blended(blend: Blend, item: Item) -> Item {
    match blend {
        Blend::Normal | Blend::PassThrough => item,
        blend => Item::Group(Box::new(Group { blend, items: vec![item], ..Group::default() })),
    }
}

/// A paint neither format has a word for, which goes behind an outline as a picture.
fn is_picture(paint: &Paint) -> bool {
    match paint.kind {
        PaintKind::Image => paint.mode != ScaleMode::Tile,
        PaintKind::Angular | PaintKind::Diamond => paint.stops.len() > 1,
        _ => false,
    }
}

/// Gradients around or away from a point in all directions, as a picture over `area`.
fn sampled(paint: &Paint, area: Rect, place: Affine, space: &raster::Space) -> Option<Picture> {
    // A little more than the outline, so its smooth edge never meets the end of the picture.
    let area = area.inflate(1.0, 1.0);
    let scale = SAMPLED / area.width().max(area.height()).max(1.0);
    let (w, h) = ((area.width() * scale).ceil().max(1.0), (area.height() * scale).ceil().max(1.0));
    let to_layer = Affine::translate(area.origin().to_vec2()) * Affine::scale_non_uniform(area.width() / w, area.height() / h);
    let to_unit = place.inverse() * to_layer;
    let mut list: Vec<&Stop> = paint.stops.iter().collect();
    list.sort_by(|a, b| a.at.total_cmp(&b.at));
    let color = |x: u32, y: u32| {
        let p = to_unit * kurbo::Point::new(f64::from(x) + 0.5, f64::from(y) + 0.5) - Vec2::new(0.5, 0.5);
        let at = if paint.kind == PaintKind::Diamond {
            (p.x.abs() + p.y.abs()) * 2.0
        } else {
            p.y.atan2(p.x).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU
        };
        image::Rgba(render::at_stop(&list, at as f32).map(|v| (v * 255.0).round() as u8))
    };
    let pixels = image::RgbaImage::from_fn(w as u32, h as u32, color);
    let bytes = raster::encode_png(&pixels, space)?.into();
    Some(Picture { bytes, size: [w as u32, h as u32], place: to_layer, opacity: paint.opacity })
}
