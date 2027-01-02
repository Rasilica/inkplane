//! What a layer covers: outlines, the ink around them and the box of everything inside.

use super::Scene;
use crate::{
    doc::Document,
    geometry::{self, Area},
    id::Id,
    node::*,
    text::Limits,
};
use kurbo::{Affine, BezPath, Rect, Shape as _};
use std::sync::Arc;

/// Space a layer takes when it is drawn, in its own coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extent {
    /// Everything drawn, with strokes, effects and children.
    pub ink: Rect,
    /// How far, in its own units, something inside reads what is behind it.
    pub backdrop: Option<f32>,
    /// Layers inside, itself included.
    pub count: u32,
}

/// Room for the text of a layer.
pub fn text_limits(node: &Node, block: &TextBlock) -> Limits {
    // A growing text wraps only where its parent or a maximum width stops it.
    let stopped = node.item.max[0].is_some() || node.item.grow > 0.0 || node.item.align == SelfAlign::Stretch;
    Limits {
        width: (block.resize != TextResize::WidthAndHeight || stopped).then_some(node.size[0]),
        height: (block.resize == TextResize::None || block.truncate).then_some(node.size[1]),
    }
}

fn visible(paints: &Paints) -> bool {
    paints.iter().any(|p| p.visible && p.opacity > 0.0)
}

/// Blur radius to standard deviation, as CSS and the SVG files of Figma relate them.
pub fn deviation(radius: f32) -> f64 {
    f64::from(radius) / 2.0
}

pub fn is_frame(node: &Node) -> bool {
    matches!(node.kind, Kind::Frame | Kind::Component | Kind::Instance | Kind::Section)
}

/// How far the shadow of an effect grows. Figma ignores the setting for all other layers.
pub fn spread(node: &Node, effect: &Effect) -> f64 {
    let grows = match node.kind {
        Kind::Rectangle | Kind::Ellipse => true,
        _ => is_frame(node) && node.clips && visible(&node.fills),
    };
    if grows { effect.spread.into() } else { 0.0 }
}

/// Radius of an effect where it is the largest.
fn widest(effect: &Effect) -> f32 {
    effect.radius.max(effect.ramp.map_or(0.0, |r| r.2)).max(0.0)
}

/// Grow a box by the effects drawn around it.
pub fn with_effects(node: &Node, base: Rect) -> Rect {
    let mut out = base;
    for effect in node.effects.iter().filter(|e| e.visible) {
        let radius = f64::from(widest(effect));
        match effect.kind {
            EffectKind::DropShadow => {
                let reach = radius * 1.5 + spread(node, effect).max(0.0);
                let shift = kurbo::Vec2::new(effect.offset[0].into(), effect.offset[1].into());
                out = out.union(base.inflate(reach, reach) + shift);
            }
            EffectKind::LayerBlur => out = out.union(base.inflate(radius * 1.5, radius * 1.5)),
            EffectKind::Texture if !effect.grain.clip => out = out.union(base.inflate(radius, radius)),
            _ => {}
        }
    }
    out
}

fn farther(a: Option<f32>, b: Option<f32>) -> Option<f32> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}

/// Glass shows in the whole of a layer, even in one without a fill.
fn is_glass(node: &Node) -> bool {
    node.effects.iter().any(|e| e.visible && e.kind == EffectKind::Glass)
}

fn reads_backdrop(node: &Node) -> Option<f32> {
    // A magnified point shows on the far side of where it is, as seen from the middle.
    let lens = node.size[0].max(node.size[1]) / 2.0 * (node.extra.lens.magnification - 1.0);
    let reach = |e: &Effect| match e.kind {
        EffectKind::BackgroundBlur => Some(widest(e) * 1.5 + lens),
        EffectKind::Glass => Some(e.radius * 1.5 + lens + e.glass.map_or(0.0, |g| g.depth * g.refraction * 1.2)),
        _ => None,
    };
    // Some modes are mixed with the pixels below, which only works outside of an open layer.
    let mixes = |paints: &Paints| paints.iter().any(|p| p.visible && crate::render::is_missing(p.blend));
    let effects = node.effects.iter().any(|e| e.visible && crate::render::is_missing(e.blend));
    let start = (crate::render::is_missing(node.blend) || mixes(&node.fills) || mixes(&node.strokes) || effects).then_some(0.0);
    node.effects.iter().filter(|e| e.visible).filter_map(reach).fold(start, |a, b| farther(a, Some(b)))
}

impl Scene {
    /// How far around `seen` a picture has to reach for what layers shown there read behind them,
    /// in units of the page. `place` takes the space of the layer to that of `seen`.
    pub fn reach_behind(&mut self, doc: &Document, id: Id, place: Affine, seen: Rect) -> f32 {
        let extent = self.extent(doc, id);
        let shown = place.transform_rect_bbox(extent.ink).intersect(seen);
        if extent.backdrop.is_none() || shown.width() <= 0.0 || shown.height() <= 0.0 {
            return 0.0;
        }
        let Some(node) = self.node(doc, id).filter(|n| n.visible) else { return 0.0 };
        let mut most = reads_backdrop(&node).unwrap_or(0.0);
        for child in self.children(doc, id) {
            if self.extent(doc, child).backdrop.is_some()
                && let Some(inner) = self.node(doc, child)
            {
                most = most.max(self.reach_behind(doc, child, place * inner.transform.affine(), seen));
            }
        }
        most
    }

    /// Drawn box of a layer and its content.
    pub fn extent(&mut self, doc: &Document, id: Id) -> Extent {
        if let Some(known) = self.extents.get(&id) {
            return *known;
        }
        let blank = Extent { ink: Rect::ZERO, backdrop: None, count: 0 };
        let Some(node) = self.node(doc, id) else { return blank };
        let mut own = self.own_ink(&node);
        let mut out = Extent { backdrop: reads_backdrop(&node), count: 1, ..blank };
        let frame = node.rect();
        for child in self.children(doc, id) {
            let Some(inner) = self.node(doc, child).filter(|n| n.visible) else { continue };
            let extent = self.extent(doc, child);
            out.count += extent.count;
            out.backdrop = farther(out.backdrop, extent.backdrop);
            let mut ink = inner.transform.affine().transform_rect_bbox(extent.ink);
            if node.clips {
                ink = ink.intersect(frame);
            }
            if ink.area() > 0.0 {
                own = Some(own.map_or(ink, |o| o.union(ink)));
            }
        }
        out.ink = with_effects(&node, own.unwrap_or(Rect::ZERO));
        self.extents.insert(id, out);
        out
    }

    fn own_ink(&mut self, node: &Node) -> Option<Rect> {
        if matches!(node.kind, Kind::Page | Kind::Document) {
            return None;
        }
        let mut out = node.rect();
        if node.kind == Kind::Text
            && let Some(block) = node.text()
        {
            if block.resize == TextResize::None && !block.truncate {
                let laid = self.texts.layout(block, text_limits(node, block));
                let (top, size) = (f64::from(laid.lines.first().map_or(0.0, |l| l.top)).min(0.0), laid.size);
                out = out.union(Rect::new(0.0, top, size[0].into(), size[1].into()));
            }
            let slack = f64::from(block.runs.iter().map(|r| r.style.size).fold(block.style.size, f32::max)) * 0.5;
            out = out.inflate(slack, slack);
        }
        if visible(&node.strokes) {
            let reach = geometry::stroke::reach(node);
            out = out.inflate(reach, reach);
        } else if !visible(&node.fills) && node.kind != Kind::Text && node.is_container() && !is_glass(node) {
            return None;
        }
        Some(out)
    }

    /// Filled regions of a layer, boolean groups included.
    pub fn areas(&mut self, doc: &Document, id: Id) -> Arc<Vec<Area>> {
        if let Some(known) = self.outlines.get(&id) {
            return known.clone();
        }
        let Some(node) = self.node(doc, id) else { return Arc::default() };
        let mut found = geometry::areas(&node);
        if let Shape::Boolean(op) = node.shape
            && found.is_empty()
        {
            found = self.combined(doc, id, op);
        }
        let found = Arc::new(found);
        // Boxes are cheaper to make again than to keep.
        if !matches!(node.shape, Shape::Box) {
            self.outlines.insert(id, found.clone());
        }
        found
    }

    /// The result of a boolean group, in its own coordinates.
    fn combined(&mut self, doc: &Document, id: Id, op: BooleanOp) -> Vec<Area> {
        let mut shapes = Vec::new();
        for child in self.children(doc, id) {
            let Some(node) = self.node(doc, child).filter(|n| n.visible) else { continue };
            let place = node.transform.affine();
            let mut areas: Vec<Area> = self.silhouette(doc, child);
            for area in &mut areas {
                area.path.apply_affine(place);
                area.style = 0;
            }
            if !areas.is_empty() {
                shapes.push(areas);
            }
        }
        match geometry::combine(op, &shapes) {
            Ok(path) => vec![Area::new(path)],
            // A shape the solver cannot handle still shows its parts.
            Err(_) => shapes.into_iter().flatten().collect(),
        }
    }

    /// The regions a layer fills, with letters for text and the stroke for open lines.
    fn silhouette(&mut self, doc: &Document, id: Id) -> Vec<Area> {
        let Some(node) = self.node(doc, id) else { return Vec::new() };
        if let Some(block) = node.text() {
            let layout = self.texts.layout(block, text_limits(&node, block));
            return vec![Area::new(crate::text::outline(&layout))];
        }
        if matches!(node.kind, Kind::Group | Kind::Frame | Kind::Instance) && !visible(&node.fills) {
            let mut out = Vec::new();
            for child in self.children(doc, id) {
                let Some(inner) = self.node(doc, child).filter(|n| n.visible) else { continue };
                let place = inner.transform.affine();
                out.extend(self.silhouette(doc, child).into_iter().map(|a| Area { path: place * a.path, ..a }));
            }
            return out;
        }
        let areas = self.areas(doc, id).as_ref().clone();
        if visible(&node.fills) || !visible(&node.strokes) {
            return areas;
        }
        let edges = geometry::edges(&node, &areas);
        let bands = geometry::bands(&node, &areas, &edges);
        // A stroke on one side is a wider one that is cut.
        if bands.iter().any(|b| b.clip.is_some())
            && let Ok(path) = geometry::stroke::outline(&bands)
        {
            return vec![Area::new(path)];
        }
        bands
            .into_iter()
            .map(|b| Area { path: b.path, even_odd: b.even_odd, style: 0 })
            .collect()
    }

    /// One path with everything a layer fills, in its own coordinates. Used by flattening.
    pub fn flat(&mut self, doc: &Document, id: Id) -> BezPath {
        let areas = self.silhouette(doc, id);
        geometry::boolean::merge(&areas).unwrap_or_else(|_| {
            areas.iter().flat_map(|a| a.path.elements().iter().copied()).collect()
        })
    }

    /// Box of a layer in page coordinates, without effects.
    pub fn bounds(&mut self, doc: &Document, id: Id) -> Rect {
        let Some(node) = self.node(doc, id) else { return Rect::ZERO };
        self.world(doc, id).transform_rect_bbox(node.rect())
    }
}

/// Whether a path is a rectangle along the axes, and which.
pub fn as_rect(path: &BezPath) -> Option<Rect> {
    let elements = path.elements();
    if elements.len() < 5 || elements.len() > 6 {
        return None;
    }
    let b = path.bounding_box();
    ((path.area().abs() - b.area()).abs() < 1e-9 * b.area().max(1.0)).then_some(b)
}

/// Whether a transform keeps rectangles along the axes.
pub fn keeps_axes(affine: Affine) -> bool {
    let [a, b, c, d, _, _] = affine.as_coeffs();
    (b.abs() < 1e-9 && c.abs() < 1e-9) || (a.abs() < 1e-9 && d.abs() < 1e-9)
}
