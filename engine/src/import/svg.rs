//! SVG as layers: shapes stay vectors, text stays text, and what has no counterpart is reported.

use super::{
    filter,
    outline::{Known, recognize},
    svg_text::{self, Label, Span, mark},
};
use crate::{
    doc::Result,
    edit::{Branch, shaped},
    fig::Origin,
    node::{Text, *},
    scene::{text_limits, with_effects},
    text::{Texts, style_name},
};
use kurbo::{Affine, BezPath, PathEl, Rect, Shape as _, Size, Vec2};
use std::{collections::BTreeMap, sync::Arc};
use usvg::{ImageHrefResolver, ImageKind, tiny_skia_path::PathSegment};

/// Bytes of a file. Larger ones are pictures in disguise.
const MAX_BYTES: usize = 32 << 20;
/// Layers one drawing may become.
const MAX_LAYERS: usize = 50_000;

pub struct Drawing {
    pub size: [f32; 2],
    pub title: Option<String>,
    pub layers: Vec<Branch>,
    /// What could not be kept, with how often it occurred.
    pub skipped: BTreeMap<&'static str, usize>,
}

/// The blend mode a CSS keyword names.
pub fn named_blend(name: &str) -> Blend {
    match name {
        "multiply" => Blend::Multiply,
        "screen" => Blend::Screen,
        "overlay" => Blend::Overlay,
        "darken" => Blend::Darken,
        "lighten" => Blend::Lighten,
        "color-dodge" => Blend::ColorDodge,
        "color-burn" => Blend::ColorBurn,
        "hard-light" => Blend::HardLight,
        "soft-light" => Blend::SoftLight,
        "difference" => Blend::Difference,
        "exclusion" => Blend::Exclusion,
        "hue" => Blend::Hue,
        "saturation" => Blend::Saturation,
        "color" => Blend::Color,
        "luminosity" => Blend::Luminosity,
        "plus-lighter" => Blend::LinearDodge,
        _ => Blend::Normal,
    }
}

pub(crate) fn check_size(bytes: usize) -> Result<()> {
    if bytes > MAX_BYTES {
        return Err(format!("an SVG can have at most {} MB", MAX_BYTES >> 20));
    }
    Ok(())
}

/// Read a drawing. Nothing outside the file is opened.
pub fn read(source: &str, origin: &Origin, texts: &mut Texts) -> Result<Drawing> {
    check_size(source.len())?;
    let prepared = svg_text::prepare(source)?;
    let image_href = ImageHrefResolver { resolve_string: Box::new(|_, _, _| None), ..ImageHrefResolver::default() };
    let resolvers = usvg::Resolvers { image_href };
    let options = usvg::Options { max_depth: 256, ..usvg::Options::default() };
    let tree = usvg::Tree::from_str(&prepared.source, &options, &resolvers).map_err(|e| format!("the SVG cannot be read: {e}"))?;
    let mut reader = Reader { base: Affine::IDENTITY, labels: &prepared.labels, texts, origin, skipped: BTreeMap::new(), count: 0 };
    for (what, count) in [("text on a path", prepared.on_paths), ("pictures outside the file", prepared.linked)] {
        reader.skip(what, count);
    }
    let layers = reader.children(tree.root());
    if reader.count > MAX_LAYERS {
        return Err(format!("the SVG has more than {MAX_LAYERS} shapes"));
    }
    let size = [tree.size().width(), tree.size().height()];
    Ok(Drawing { size, title: prepared.title, layers, skipped: reader.skipped })
}

struct Reader<'a> {
    /// Leads from the drawing being read to the page.
    base: Affine,
    labels: &'a [Label],
    texts: &'a mut Texts,
    origin: &'a Origin,
    skipped: BTreeMap<&'static str, usize>,
    count: usize,
}

/// Paints of the spans of one text, gathered from the boxes that stand for them.
struct Marked {
    label: usize,
    place: Affine,
    spans: BTreeMap<usize, (Paints, Paints, Stroke, Rect)>,
}

fn affine(t: usvg::Transform) -> Affine {
    Affine::new([t.sx, t.ky, t.kx, t.sy, t.tx, t.ty].map(f64::from))
}

fn outline(path: &usvg::tiny_skia_path::Path) -> BezPath {
    let mut out = BezPath::new();
    let at = |p: usvg::tiny_skia_path::Point| (f64::from(p.x), f64::from(p.y));
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(p) => out.move_to(at(p)),
            PathSegment::LineTo(p) => out.line_to(at(p)),
            PathSegment::QuadTo(a, p) => out.quad_to(at(a), at(p)),
            PathSegment::CubicTo(a, b, p) => out.curve_to(at(a), at(b), at(p)),
            PathSegment::Close => out.close_path(),
        }
    }
    out
}

/// The outline with every part of it closed.
fn closed(path: &BezPath) -> BezPath {
    let mut out = BezPath::new();
    let mut open: Option<(kurbo::Point, kurbo::Point, usize)> = None;
    let finish = |out: &mut BezPath, open: Option<(kurbo::Point, kurbo::Point, usize)>| {
        // A single line has nothing to fill, and an end on its start is closed enough.
        if open.is_some_and(|(start, end, count)| count > 1 && start.distance(end) > 1e-6) {
            out.close_path();
        }
    };
    for element in path.elements() {
        match element {
            PathEl::MoveTo(p) => {
                finish(&mut out, open.replace((*p, *p, 0)));
            }
            PathEl::ClosePath => open = open.map(|(start, _, _)| (start, start, 0)),
            other => open = open.zip(other.end_point()).map(|((start, _, count), end)| (start, end, count + 1)),
        }
        out.push(*element);
    }
    finish(&mut out, open);
    out
}

/// A placement as turning and moving, and the scale on each axis before it. None when it skews.
fn split(place: Affine) -> Option<(Affine, Vec2)> {
    let [a, b, c, d, e, f] = place.as_coeffs();
    let (x, y) = (Vec2::new(a, b), Vec2::new(c, d));
    let scale = Vec2::new(x.hypot(), y.hypot());
    if !(scale.x > 1e-9 && scale.y > 1e-9) || (x.dot(y) / (scale.x * scale.y)).abs() > 1e-4 {
        return None;
    }
    let (x, y) = (x / scale.x, y / scale.y);
    Some((Affine::new([x.x, x.y, y.x, y.y, e, f]), scale))
}

/// Transform of a paint whose unit square is at `unit` in the coordinates `area` is in.
pub(super) fn paint_place(unit: Affine, area: Rect) -> Matrix {
    let layer = Affine::translate(area.origin().to_vec2()) * Affine::scale_non_uniform(area.width(), area.height());
    if unit.determinant().abs() < 1e-12 {
        return Matrix(Affine::scale(0.0).as_coeffs().map(|v| v as f32));
    }
    Matrix::from_affine(unit.inverse() * layer)
}

impl Reader<'_> {
    fn skip(&mut self, what: &'static str, count: usize) {
        if count > 0 {
            *self.skipped.entry(what).or_default() += count;
        }
    }

    fn within<T>(&mut self, place: Affine, read: impl FnOnce(&mut Self) -> T) -> T {
        let before = std::mem::replace(&mut self.base, place);
        let out = read(self);
        self.base = before;
        out
    }

    fn children(&mut self, group: &usvg::Group) -> Vec<Branch> {
        let mut out = Vec::new();
        let mut marked: Option<Marked> = None;
        for child in group.children() {
            let id = if let usvg::Node::Path(path) = child { mark(path.id()) } else { None };
            // A second use of the same text begins with its first span again.
            let goes_on = id.zip(marked.as_ref()).is_some_and(|((label, span), m)| m.label == label && !m.spans.contains_key(&span));
            if !goes_on && let Some(done) = marked.take() {
                out.extend(self.label(done));
            }
            match child {
                usvg::Node::Path(path) => match id {
                    Some((label, span)) => {
                        let place = self.base * affine(path.abs_transform());
                        let area = outline(path.data()).bounding_box();
                        let paints = self.paints(path, place, area, place);
                        marked.get_or_insert(Marked { label, place, spans: BTreeMap::new() }).spans.insert(span, paints);
                    }
                    None => self.path(path, &mut out),
                },
                usvg::Node::Group(inner) => out.extend(self.group(inner)),
                usvg::Node::Image(image) => out.extend(self.image(image)),
                // Replaced before reading.
                usvg::Node::Text(_) => {}
            }
            if self.count > MAX_LAYERS {
                break;
            }
        }
        if let Some(done) = marked {
            out.extend(self.label(done));
        }
        out
    }

    fn group(&mut self, group: &usvg::Group) -> Vec<Branch> {
        let mut inside = self.children(group);
        if inside.is_empty() {
            return inside;
        }
        let place = self.base * affine(group.abs_transform());
        let mut effects = Vec::new();
        for filter in group.filters() {
            match filter::effects(filter, scale_of(place) as f32) {
                Some(found) => effects.extend(found),
                None => self.skip("filters", 1),
            }
        }
        inside = dressed(inside, "", &effects, 1.0, Blend::Normal);
        if let Some(clip) = group.clip_path() {
            inside = self.clipped(clip, place, inside);
        }
        if let Some(mask) = group.mask() {
            inside = self.masked(mask, place, inside);
        }
        dressed(inside, group.id(), &[], group.opacity().get(), named_blend(&group.blend_mode().to_string()))
    }

    // ── Clips and masks ───────────────────────────────────────────────────

    fn clipped(&mut self, clip: &usvg::ClipPath, place: Affine, mut inside: Vec<Branch>) -> Vec<Branch> {
        let place = place * affine(clip.transform());
        if let Some(outer) = clip.clip_path() {
            inside = self.clipped(outer, place, inside);
        }
        let shapes = self.within(place, |s| s.children(clip.root()));
        if let [Branch { node, inside: none }] = &shapes[..]
            && none.is_empty()
        {
            let is_flat = node.kind == Kind::Rectangle && node.transform.is_translation();
            let area = node.transform.affine().transform_rect_bbox(node.rect());
            if is_flat && node.corners == [0.0; 4] && extent(&inside).is_some_and(|ink| area.inflate(0.01, 0.01).contains_rect(ink)) {
                return inside;
            }
            if let Some(filled) = pictured(node, &inside) {
                return vec![filled.into()];
            }
            if is_flat {
                let mut frame = Node { clips: true, corners: node.corners, ..Node::new(Kind::Frame, "Clip") };
                (frame.transform, frame.size) = (node.transform, node.size);
                let shift = Affine::translate((-node.transform.x(), -node.transform.y()));
                return vec![Branch { node: frame, inside: moved(inside, shift) }];
            }
        }
        mask_group(shapes, MaskKind::Alpha, inside)
    }

    fn masked(&mut self, mask: &usvg::Mask, place: Affine, mut inside: Vec<Branch>) -> Vec<Branch> {
        if let Some(outer) = mask.mask() {
            inside = self.masked(outer, place, inside);
        }
        let shapes = self.within(place, |s| s.children(mask.root()));
        let kind = if mask.kind() == usvg::MaskType::Luminance { MaskKind::Luminance } else { MaskKind::Alpha };
        mask_group(shapes, kind, inside)
    }

    // ── Shapes ────────────────────────────────────────────────────────────

    fn path(&mut self, path: &usvg::Path, out: &mut Vec<Branch>) {
        if !path.is_visible() {
            return;
        }
        let line = outline(path.data());
        // SVG fills an open line as if it were closed, a vector layer does not.
        let whole = closed(&line);
        if path.fill().is_some() && whole != line {
            out.extend(self.shape(path, &whole, Some(false)));
            if path.stroke().is_some() {
                let border = self.shape(path, &line, Some(true));
                let at = out.len() - usize::from(path.paint_order() == usvg::PaintOrder::StrokeAndFill && !out.is_empty());
                border.into_iter().for_each(|b| out.insert(at, b));
            }
        } else if path.paint_order() == usvg::PaintOrder::StrokeAndFill && path.fill().is_some() && path.stroke().is_some() {
            // A layer always has its border in front, so the one behind becomes its own.
            out.extend([true, false].into_iter().filter_map(|border| self.shape(path, &line, Some(border))));
        } else {
            out.extend(self.shape(path, &line, None));
        }
    }

    /// A layer for a path, with only its border, only its fill or both.
    fn shape(&mut self, path: &usvg::Path, line: &BezPath, border: Option<bool>) -> Option<Branch> {
        self.count += 1;
        let world = self.base * affine(path.abs_transform());
        // Turned boxes are found before turning them.
        let known = split(world).and_then(|(turn, scale)| {
            let shape = recognize(&(Affine::scale_non_uniform(scale.x, scale.y) * line.clone()))?;
            Some((turn, shape))
        });
        let name = |other: &str| if path.id().is_empty() { other.to_owned() } else { path.id().to_owned() };
        let mut node = match known {
            Some((turn, shape)) => {
                let (area, corners, kind) = match shape {
                    Known::Box(area, corners) => (area, corners, Kind::Rectangle),
                    Known::Ellipse(area) => (area, [0.0; 4], Kind::Ellipse),
                };
                let mut node = Node::new(kind, &name(if kind == Kind::Ellipse { "Ellipse" } else { "Rectangle" }));
                node.transform = Matrix::from_affine(turn * Affine::translate(area.origin().to_vec2()));
                node.size = [area.width() as f32, area.height() as f32];
                node.corners = corners.map(|r| r as f32);
                node
            }
            None => {
                let even_odd = path.fill().is_some_and(|f| f.rule() == usvg::FillRule::EvenOdd);
                match shaped(Node::new(Kind::Vector, &name("Vector")), &(world * line.clone()), even_odd) {
                    Ok(node) => node,
                    Err(_) => {
                        self.skip("shapes without a finite size", 1);
                        return None;
                    }
                }
            }
        };
        let own = node.transform.affine();
        let (fills, strokes, stroke, _) = self.paints(path, world, node.rect(), own);
        if border != Some(true) {
            node.fills = fills;
        }
        if border != Some(false) {
            (node.strokes, node.stroke) = (strokes, Arc::new(stroke));
        }
        Some(node.into())
    }

    /// Fills and strokes of a path. `world` leads from the path to the page and `own` from the
    /// layer it becomes, whose box is `area`.
    fn paints(&mut self, path: &usvg::Path, world: Affine, area: Rect, own: Affine) -> (Paints, Paints, Stroke, Rect) {
        let inner = own.inverse() * world;
        let fill = path.fill().and_then(|f| self.paint(f.paint(), f.opacity().get(), inner, area));
        let border = path.stroke().and_then(|s| Some((s, self.paint(s.paint(), s.opacity().get(), inner, area)?)));
        let mut stroke = Stroke { align: StrokeAlign::Center, ..Stroke::default() };
        if let Some((given, _)) = &border {
            let scale = scale_of(world) as f32;
            stroke.weight = given.width().get() * scale;
            stroke.cap = match given.linecap() {
                usvg::LineCap::Butt => Cap::None,
                usvg::LineCap::Round => Cap::Round,
                usvg::LineCap::Square => Cap::Square,
            };
            stroke.join = match given.linejoin() {
                usvg::LineJoin::Miter | usvg::LineJoin::MiterClip => Join::Miter,
                usvg::LineJoin::Round => Join::Round,
                usvg::LineJoin::Bevel => Join::Bevel,
            };
            stroke.miter = given.miterlimit().get();
            stroke.dash = given.dasharray().unwrap_or(&[]).iter().map(|v| v * scale).collect();
            self.skip("dash offsets", usize::from(given.dashoffset() != 0.0 && !stroke.dash.is_empty()));
        }
        let list = |paint: Option<Paint>| paint.into_iter().collect::<Paints>();
        (list(fill), list(border.map(|b| b.1)), stroke, area)
    }

    fn paint(&mut self, paint: &usvg::Paint, opacity: f32, inner: Affine, area: Rect) -> Option<Paint> {
        let gradient = |kind: PaintKind, base: &usvg::BaseGradient, unit: Affine, inner_radius: f32| Paint {
            kind,
            opacity,
            stops: base.stops().iter().map(|s| stop(s, inner_radius)).collect(),
            transform: paint_place(inner * affine(base.transform()) * unit, area),
            ..Paint::default()
        };
        match paint {
            usvg::Paint::Color(c) => Some(Paint { opacity, ..Paint::solid(rgb(*c, 1.0)) }),
            usvg::Paint::LinearGradient(g) => {
                self.skip("repeated gradients", usize::from(g.spread_method() != usvg::SpreadMethod::Pad));
                let [x1, y1, x2, y2] = [g.x1(), g.y1(), g.x2(), g.y2()].map(f64::from);
                let along = Vec2::new(x2 - x1, y2 - y1);
                let unit = Affine::new([along.x, along.y, -along.y, along.x, x1 + along.y / 2.0, y1 - along.x / 2.0]);
                Some(gradient(PaintKind::Linear, g, unit, 0.0))
            }
            usvg::Paint::RadialGradient(g) => {
                self.skip("repeated gradients", usize::from(g.spread_method() != usvg::SpreadMethod::Pad));
                self.skip("focal points of gradients", usize::from((g.fx() - g.cx()).hypot(g.fy() - g.cy()) > 1e-3));
                let [x, y, r] = [g.cx(), g.cy(), g.r().get()].map(f64::from);
                let unit = Affine::new([r * 2.0, 0.0, 0.0, r * 2.0, x - r, y - r]);
                Some(gradient(PaintKind::Radial, g, unit, (g.fr().get() / g.r().get()).clamp(0.0, 1.0)))
            }
            usvg::Paint::Pattern(pattern) => {
                let found = self.pattern(pattern, opacity, inner, area);
                self.skip("patterns", usize::from(found.is_none()));
                found
            }
        }
    }

    /// A pattern that repeats or places one picture.
    fn pattern(&mut self, pattern: &usvg::Pattern, opacity: f32, inner: Affine, area: Rect) -> Option<Paint> {
        let place = inner * affine(pattern.transform());
        let (image, seen) = only_image(pattern.root())?;
        let [w, h] = [image.size().width(), image.size().height()].map(f64::from);
        let picture = affine(image.abs_transform());
        let paint = Paint { kind: PaintKind::Image, opacity: opacity * seen, image: Some(self.keep(image)?), ..Paint::default() };
        let tile = rect(pattern.rect());
        if place.transform_rect_bbox(tile).inflate(0.5, 0.5).contains_rect(area) {
            let transform = paint_place(place * picture * Affine::scale_non_uniform(w, h), area);
            return Some(Paint { mode: ScaleMode::Stretch, transform, ..paint });
        }
        let drawn = picture.transform_rect_bbox(Rect::new(0.0, 0.0, w, h));
        let (_, scale) = split(place * picture)?;
        let fits = (drawn.width() - tile.width()).abs() < 0.01 * tile.width() && (drawn.height() - tile.height()).abs() < 0.01 * tile.height();
        (fits && (scale.x - scale.y).abs() < 0.01 * scale.x).then_some(Paint { mode: ScaleMode::Tile, scale: scale.x as f32, ..paint })
    }

    fn keep(&mut self, image: &usvg::Image) -> Option<Text> {
        match image.kind() {
            ImageKind::JPEG(data) | ImageKind::PNG(data) | ImageKind::GIF(data) | ImageKind::WEBP(data) => Some(self.origin.add_image(data)),
            ImageKind::SVG(_) => None,
        }
    }

    fn image(&mut self, image: &usvg::Image) -> Vec<Branch> {
        if !image.is_visible() {
            return Vec::new();
        }
        self.count += 1;
        let world = self.base * affine(image.abs_transform());
        if let ImageKind::SVG(tree) = image.kind() {
            // Its text was not prepared, and its marks would name texts of this file.
            let labels = std::mem::take(&mut self.labels);
            let out = self.within(world, |s| s.children(tree.root()));
            self.labels = labels;
            return out;
        }
        let Some(hash) = self.keep(image) else { return Vec::new() };
        let (turn, scale) = split(world).unwrap_or_else(|| {
            let own = scale_of(world);
            (world * Affine::scale(1.0 / own.max(1e-9)), Vec2::new(own, own))
        });
        let mut node = Node::new(Kind::Rectangle, if image.id().is_empty() { "Image" } else { image.id() });
        node.transform = Matrix::from_affine(turn);
        node.size = [f64::from(image.size().width()) * scale.x, f64::from(image.size().height()) * scale.y].map(|v| v as f32);
        node.fills = [Paint { kind: PaintKind::Image, image: Some(hash), mode: ScaleMode::Stretch, ..Paint::default() }].into();
        vec![node.into()]
    }

    // ── Text ──────────────────────────────────────────────────────────────

    fn label(&mut self, marked: Marked) -> Vec<Branch> {
        let labels = self.labels;
        let Some(label) = labels.get(marked.label) else { return Vec::new() };
        let scale = scale_of(marked.place);
        let turn = marked.place * Affine::scale(1.0 / scale.max(1e-9));
        let mut out = Vec::new();
        let chunks: Vec<_> = label.chunks.iter().filter(|c| c.spans.iter().any(|s| !s.text.is_empty())).collect();
        let mut at = 0;
        while at < chunks.len() {
            let lines = svg_text::paragraph(&chunks[at..]);
            self.count += 1;
            out.push(self.block(&chunks[at..at + lines], &marked, turn, scale).into());
            at += lines;
        }
        out
    }

    /// Lines that belong together as one text layer.
    fn block(&mut self, lines: &[&svg_text::Chunk], marked: &Marked, turn: Affine, scale: f64) -> Node {
        let first = lines[0];
        let step = lines.get(1).map(|l| ((l.at[1] - first.at[1]) * scale) as f32);
        let paint_of = |number: usize| marked.spans.get(&number).map(|(fills, ..)| fills.clone()).unwrap_or_else(|| Arc::from([]));
        let fills = paint_of(first.first);
        let mut characters = String::new();
        let mut runs: Vec<Run> = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            for (offset, span) in line.spans.iter().enumerate() {
                let start = characters.encode_utf16().count() as u32;
                if index > 0 && offset == 0 {
                    characters.push('\n');
                }
                let own = paint_of(line.first + offset);
                let style = Arc::new(self.style(span, scale, step, (own != fills).then_some(own)));
                characters.push_str(&span.text);
                if runs.last().is_none_or(|r| r.style != style) {
                    runs.push(Run { start, style });
                }
            }
        }
        let style = runs.remove(0).style;
        let align = match first.anchor {
            0.0 => AlignH::Left,
            1.0 => AlignH::Right,
            _ => AlignH::Center,
        };
        let block = TextBlock {
            characters: characters.as_str().into(),
            style,
            runs: runs.into(),
            resize: TextResize::WidthAndHeight,
            align,
            ..TextBlock::default()
        };
        let mut node = Node::new(Kind::Text, &title(&characters));
        if let Some((_, strokes, stroke, _)) = marked.spans.get(&first.first).filter(|s| !s.1.is_empty()) {
            (node.strokes, node.stroke) = (strokes.clone(), Arc::new(stroke.clone()));
        }
        node.fills = fills;
        let block = Arc::new(block);
        let layout = self.texts.layout(&block, text_limits(&node, &block));
        node.size = layout.size;
        node.extra_mut().text = Some(block);
        let baseline = layout.lines.first().map_or(0.0, |l| l.baseline);
        let x = first.at[0] * scale - f64::from(node.size[0]) * first.anchor;
        let y = first.at[1] * scale - f64::from(baseline);
        node.transform = Matrix::from_affine(turn * Affine::translate((x, y)));
        node
    }

    fn style(&mut self, span: &Span, scale: f64, step: Option<f32>, fills: Option<Paints>) -> Style {
        let family = span.families.iter().find(|f| self.texts.fonts.has(f));
        let family = family.or_else(|| span.families.iter().find(|f| !is_generic(f))).cloned();
        let decoration = match (span.underline, span.struck) {
            (true, _) => Decoration::Underline,
            (_, true) => Decoration::Strikethrough,
            _ => Decoration::None,
        };
        let base = Style::default();
        Style {
            font: Font {
                family: family.map_or(base.font.family.clone(), |f| f.as_str().into()),
                style: style_name(span.weight, span.italic).as_str().into(),
            },
            size: (span.size * scale) as f32,
            letter_spacing: if span.spacing == 0.0 { base.letter_spacing } else { Length::px((span.spacing * scale) as f32) },
            line_height: step.map_or(base.line_height, Length::px),
            decoration,
            fills,
            ..base
        }
    }
}

fn is_generic(family: &str) -> bool {
    matches!(family, "serif" | "sans-serif" | "monospace" | "cursive" | "fantasy" | "system-ui") || family.starts_with("ui-") || family.starts_with('-')
}

pub(super) fn title(characters: &str) -> String {
    characters.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect()
}

fn scale_of(place: Affine) -> f64 {
    place.determinant().abs().sqrt()
}

fn rect(r: usvg::NonZeroRect) -> Rect {
    Rect::new(r.left().into(), r.top().into(), r.right().into(), r.bottom().into())
}

fn rgb(color: usvg::Color, alpha: f32) -> Rgba {
    Rgba([f32::from(color.red) / 255.0, f32::from(color.green) / 255.0, f32::from(color.blue) / 255.0, alpha])
}

/// `inner` is the share of the radius the first color fills.
fn stop(stop: &usvg::Stop, inner: f32) -> Stop {
    Stop { at: inner + stop.offset().get() * (1.0 - inner), color: rgb(stop.color(), stop.opacity().get()), var: None }
}

/// The picture that is all a group shows, and how opaque it is.
fn only_image(group: &usvg::Group) -> Option<(&usvg::Image, f32)> {
    let [child] = group.children() else { return None };
    match child {
        usvg::Node::Image(image) => Some((image, group.opacity().get())),
        usvg::Node::Group(inner) => only_image(inner).map(|(image, seen)| (image, seen * group.opacity().get())),
        usvg::Node::Path(_) | usvg::Node::Text(_) => None,
    }
}

/// A shape filled with the picture it would cut out.
fn pictured(shape: &Node, inside: &[Branch]) -> Option<Node> {
    let [Branch { node, inside }] = inside else { return None };
    let [paint] = &node.fills[..] else { return None };
    let plain = inside.is_empty() && node.strokes.is_empty() && node.effects.is_empty() && node.kind == Kind::Rectangle;
    if !plain || paint.kind != PaintKind::Image || paint.mode != ScaleMode::Stretch || !matches!(node.blend, Blend::PassThrough | Blend::Normal) {
        return None;
    }
    let picture = node.transform.affine() * Affine::scale_non_uniform(node.size[0].into(), node.size[1].into());
    let transform = paint_place(shape.transform.affine().inverse() * picture, shape.rect());
    let mut out = shape.clone();
    out.name = node.name.clone();
    out.opacity = node.opacity;
    out.fills = [Paint { transform, ..paint.clone() }].into();
    Some(out)
}

fn moved(list: Vec<Branch>, by: Affine) -> Vec<Branch> {
    let shift = |mut b: Branch| {
        b.node.transform = Matrix::from_affine(by * b.node.transform.affine());
        b
    };
    list.into_iter().map(shift).collect()
}

pub(super) fn mask_group(shapes: Vec<Branch>, kind: MaskKind, inside: Vec<Branch>) -> Vec<Branch> {
    if shapes.is_empty() {
        // A clip without a shape hides everything.
        return Vec::new();
    }
    let mut shape = if let [_] = shapes[..] { shapes.into_iter().next().unwrap_or_default() } else { grouped("Mask", shapes) };
    shape.node.mask = Some(kind);
    let list = std::iter::once(shape).chain(inside).collect();
    vec![grouped("Mask group", list)]
}

pub(super) fn grouped(name: &str, inside: Vec<Branch>) -> Branch {
    Branch { node: Node::new(Kind::Group, name), inside }
}

/// Give layers the look of the group they are in, without a group where one layer can have it.
fn dressed(mut list: Vec<Branch>, name: &str, effects: &[Effect], opacity: f32, blend: Blend) -> Vec<Branch> {
    let is_plain = effects.is_empty() && opacity >= 1.0 && blend == Blend::Normal;
    if is_plain && name.is_empty() {
        return list;
    }
    let can_have = |node: &Node| {
        let fades_first = matches!(node.blend, Blend::PassThrough | Blend::Normal);
        fades_first && (effects.is_empty() || node.effects.is_empty() && node.opacity >= 1.0)
    };
    let mut top = match &mut list[..] {
        [one] if can_have(&one.node) => list.remove(0),
        _ => grouped("Group", list),
    };
    let node = &mut top.node;
    if !name.is_empty() {
        node.name = name.into();
    }
    if !effects.is_empty() {
        node.effects = effects.into();
    }
    node.opacity *= opacity;
    if blend != Blend::Normal {
        node.blend = blend;
    }
    vec![top]
}

/// A box around everything layers draw.
fn extent(list: &[Branch]) -> Option<Rect> {
    let one = |Branch { node, inside }: &Branch| {
        let inner = extent(inside);
        let own = if node.kind == Kind::Group { inner? } else { inner.filter(|_| !node.clips).map_or(node.rect(), |i| i.union(node.rect())) };
        let border = if node.strokes.is_empty() { 0.0 } else { crate::geometry::stroke::reach(node) };
        Some(node.transform.affine().transform_rect_bbox(with_effects(node, own.inflate(border, border))))
    };
    list.iter().filter_map(one).reduce(|a, b| a.union(b))
}

/// Room for a drawing on a page.
pub fn frame(drawing: Drawing, name: &str) -> Branch {
    let mut node = Node::new(Kind::Frame, name);
    (node.size, node.clips) = (drawing.size, true);
    debug_assert!(Size::new(drawing.size[0].into(), drawing.size[1].into()).is_finite());
    Branch { node, inside: drawing.layers }
}
