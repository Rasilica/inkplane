//! One layer of the first Inkplane with the look it had on its canvas.

use super::{
    legacy::{Fill, Gradient, Layer, rgb},
    svg::{grouped, mask_group, named_blend, paint_place, title},
};
use crate::{
    edit::{Branch, Tx, about, shaped},
    id::Id,
    node::{Text, *},
    scene::text_limits,
    text::{Texts, style_name},
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use kurbo::{Affine, BezPath, Ellipse, Point, Rect, Shape as _, Vec2};
use rustc_hash::FxHashMap;
use std::{collections::BTreeMap, sync::Arc};

/// Where letters stood below the top of a layer, as a share of the font size: the canvas put
/// the middle of Arial's em box at 0.54.
const BASELINE: f64 = 0.85;
/// Deviation of two box blurs, as a share of their radius, given as the radius used here.
const BOX_BLUR: f32 = 1.633;
/// How much wider than before a text may be before it is made smaller.
const ROOM: f32 = 1.06;

/// What layers with the same link name share.
#[derive(Default)]
pub struct Shared {
    pub colors: FxHashMap<String, Id>,
    /// Style of the fill, and of the effects.
    pub styles: FxHashMap<String, (Id, Option<Id>)>,
    pub components: FxHashMap<String, Id>,
}

/// Pictures by number, with their size.
#[derive(Default)]
pub struct Assets(FxHashMap<u32, (Text, [f64; 2])>);

impl Assets {
    pub fn new(tx: &Tx, given: &BTreeMap<String, String>) -> Self {
        let read = |(id, url): (&String, &String)| {
            let bytes = BASE64_STANDARD.decode(url.split_once(";base64,")?.1).ok()?;
            let [w, h] = crate::render::dimensions(&bytes)?.map(f64::from);
            Some((id.parse().ok()?, (tx.origin.add_image(&bytes), [w, h])))
        };
        Self(given.iter().filter_map(read).collect())
    }
}

/// Turn a layer around the middle of the box it had.
fn turned(mut branch: Branch, given: &Layer) -> Branch {
    let look = &given.style;
    if look.rotation != 0.0 || look.flip_x || look.flip_y {
        let side = |flip: bool| if flip { -1.0 } else { 1.0 };
        let turn = Affine::rotate(look.rotation.to_radians()) * Affine::scale_non_uniform(side(look.flip_x), side(look.flip_y));
        branch.node.transform = Matrix::from_affine(about(given.middle(), turn) * branch.node.transform.affine());
    }
    branch
}

pub fn layer(tx: &mut Tx, given: &Layer, assets: &mut Assets, shared: &Shared, flows: bool) -> Branch {
    let mut out = match given.kind.as_str() {
        "text" => text(&mut tx.scene.texts, given, flows).into(),
        "path" => path(given),
        "image" => image(given, assets).into(),
        kind => boxed(given, kind).into(),
    };
    link(&mut out.node, given, shared);
    let node = &mut out.node;
    node.visible = !given.hidden;
    node.opacity = given.style.opacity.unwrap_or(100.0).clamp(0.0, 100.0) / 100.0;
    if let Some(blend) = &given.style.blend {
        node.blend = named_blend(blend);
    }
    if let Some(shape) = mask(given) {
        let visible = std::mem::replace(&mut node.visible, true);
        let name = node.name.clone();
        let blend = std::mem::replace(&mut node.blend, Blend::PassThrough);
        out = mask_group(vec![shape.into()], MaskKind::Alpha, vec![out]).pop().unwrap_or_else(|| grouped("", Vec::new()));
        (out.node.visible, out.node.name, out.node.blend) = (visible, name, blend);
    }
    turned(out, given)
}

fn link(node: &mut Node, given: &Layer, shared: &Shared) {
    let Some((mode, name)) = given.link.as_ref() else { return };
    let is_line = node.fills.is_empty();
    match mode.as_str() {
        "color" => {
            let Some(id) = shared.colors.get(name) else { return };
            let paints = if is_line { &mut node.strokes } else { &mut node.fills };
            let bound = |p: &Paint| match p.kind {
                PaintKind::Solid => Paint { var: Some(VarRef::Id(*id)), ..p.clone() },
                // The color of a layer was the first of its gradient.
                _ => Paint { stops: p.stops.iter().enumerate().map(|(i, s)| Stop { var: (i == 0).then_some(VarRef::Id(*id)), ..s.clone() }).collect(), ..p.clone() },
            };
            *paints = paints.iter().map(bound).collect();
        }
        "style" => {
            let Some((fill, effect)) = shared.styles.get(name) else { return };
            let styles = Arc::make_mut(node.extra_mut().styles.get_or_insert_default());
            *(if is_line { &mut styles.stroke } else { &mut styles.fill }) = Some(VarRef::Id(*fill));
            styles.effect = effect.map(VarRef::Id);
        }
        _ => {}
    }
}

fn area(given: &Layer) -> Rect {
    let [x, y, w, h] = [given.x, given.y, given.w, given.h].map(f64::from);
    Rect::new(x, y, x + w, y + h)
}

fn placed(kind: Kind, name: &str, area: Rect) -> Node {
    Node { transform: Matrix::at(area.x0, area.y0), size: [area.width() as f32, area.height() as f32], ..Node::new(kind, name) }
}

fn faded(color: &str, percent: Option<f32>) -> Rgba {
    let Rgba([r, g, b, _]) = rgb(color);
    Rgba([r, g, b, percent.unwrap_or(100.0).clamp(0.0, 100.0) / 100.0])
}

/// The paint of a layer, for a node that stands at `own` and has the box `size`.
fn paint(given: &Layer, node: &Node) -> Paint {
    let Some(gradient) = &given.style.gradient else { return Paint::solid(rgb(&given.color)) };
    let around = area(given);
    let line = |from: Point, to: Point| {
        let along = to - from;
        Affine::new([along.x, along.y, -along.y, along.x, from.x + along.y / 2.0, from.y - along.x / 2.0])
    };
    let (kind, unit, stops) = match gradient {
        Gradient::End(end) => {
            let stops = vec![(0.0, rgb(&given.color)), (1.0, rgb(end))];
            (PaintKind::Linear, line(around.origin(), Point::new(around.x1, around.y1)), stops)
        }
        Gradient::Fill(fill) => {
            let at = Point::new(around.x0 + around.width() * share(fill.x), around.y0 + around.height() * share(fill.y));
            let turn = fill.angle.to_radians();
            // A unit square around `at` with the given radius.
            let ring = |radius: f64, turn: f64| Affine::translate(at.to_vec2()) * Affine::rotate(turn) * Affine::scale(radius * 2.0) * Affine::translate((-0.5, -0.5));
            let (kind, unit) = match fill.kind.as_str() {
                "radial" => (PaintKind::Radial, ring(fill.size.unwrap_or(100.0) * around.width().max(around.height()) / 200.0, 0.0)),
                "angular" => (PaintKind::Angular, ring(around.width().max(around.height()) / 2.0, turn)),
                _ => {
                    let way = Vec2::from_angle(turn);
                    let half = way * ((around.width() * way.x).abs() + (around.height() * way.y).abs()) / 2.0;
                    (PaintKind::Linear, line(around.center() - half, around.center() + half))
                }
            };
            (kind, unit, marks(given, fill))
        }
    };
    let transform = paint_place(node.transform.affine().inverse() * unit, node.rect());
    Paint { kind, transform, stops: stops.into_iter().map(|(at, color)| Stop { at, color, var: None }).collect(), ..Paint::default() }
}

fn share(percent: Option<f64>) -> f64 {
    percent.unwrap_or(50.0) / 100.0
}

fn marks(given: &Layer, fill: &Fill) -> Vec<(f32, Rgba)> {
    let first = (0.0, faded(&given.color, fill.start_opacity));
    let last = (1.0, faded(&fill.end, fill.end_opacity));
    let middle = fill.stops.iter().map(|m| (m.at / 100.0, faded(&m.color, m.opacity)));
    std::iter::once(first).chain(middle).chain([last]).collect()
}

fn effects(given: &Layer) -> Vec<Effect> {
    let look = &given.style;
    let mut out = Vec::new();
    if look.shadow > 0.0 {
        out.push(Effect {
            kind: EffectKind::DropShadow,
            color: Rgba([0.0, 0.0, 0.0, f32::from(0x88_u8) / 255.0]),
            offset: [0.0, look.shadow * 0.65],
            radius: look.shadow,
            origin: Slot::NONE,
            ..Effect::default()
        });
    }
    if let Some(inner) = look.inner_shadow.as_ref().filter(|_| given.stroke == 0.0) {
        out.push(Effect {
            kind: EffectKind::InnerShadow,
            color: faded(&inner.color, Some(inner.opacity)),
            offset: [inner.x, inner.y],
            radius: inner.blur * BOX_BLUR,
            spread: inner.spread,
            origin: Slot::NONE,
            ..Effect::default()
        });
    }
    if look.blur > 0.0 {
        out.push(Effect { kind: EffectKind::LayerBlur, radius: look.blur * 2.0, origin: Slot::NONE, ..Effect::default() });
    }
    out
}

/// A rectangle or ellipse.
fn boxed(given: &Layer, kind: &str) -> Node {
    let look = &given.style;
    let is_round = kind == "ellipse";
    let mut node = placed(if is_round { Kind::Ellipse } else { Kind::Rectangle }, if is_round { "Ellipse" } else { "Rectangle" }, area(given));
    let least = given.w.min(given.h);
    if !is_round {
        node.corners = [look.radius.min(least / 2.0); 4];
    }
    let mut paint = paint(given, &node);
    node.effects = effects(given).into();
    if given.stroke > 0.0 && given.stroke * 2.0 < least {
        node.strokes = [paint].into();
        node.stroke = Arc::new(Stroke { weight: given.stroke, align: StrokeAlign::Inside, ..Stroke::default() });
        return node;
    }
    if let Some(pane) = look.glass.as_ref().filter(|_| given.stroke == 0.0) {
        paint.opacity *= pane.tint / 100.0;
        node.effects = node.effects.iter().cloned().chain([glass(pane, least)]).collect();
        node.extra_mut().lens = Lens {
            magnification: (pane.magnification.unwrap_or(100.0) / 100.0).clamp(1.0, Lens::MOST),
            saturation: (pane.saturation.unwrap_or(100.0) / 100.0).clamp(0.0, 2.0),
        };
    }
    node.fills = [paint].into();
    border(&mut node, given);
    node
}

fn border(node: &mut Node, given: &Layer) {
    let Some(border) = given.style.border.as_ref().filter(|_| given.stroke == 0.0) else { return };
    let align = match border.align.as_str() {
        "center" => StrokeAlign::Center,
        "outside" => StrokeAlign::Outside,
        _ => StrokeAlign::Inside,
    };
    node.strokes = [Paint { opacity: border.opacity / 100.0, ..Paint::solid(rgb(&border.color)) }].into();
    node.stroke = Arc::new(Stroke { weight: border.width, align, ..Stroke::default() });
}

fn glass(pane: &super::legacy::Pane, least: f32) -> Effect {
    let depth = if pane.refraction > 0.0 { 24.0 } else { 6.0 };
    let glass = Glass {
        refraction: pane.refraction / 100.0,
        depth: (least / 4.0).min(depth),
        dispersion: pane.dispersion.unwrap_or(0.0) / 100.0,
        light: pane.highlight / 100.0,
        // The light came from the upper left.
        angle: pane.light_angle.unwrap_or(225.0),
        splay: 1.0,
    };
    Effect { kind: EffectKind::Glass, radius: pane.blur * BOX_BLUR, glass: Some(glass), origin: Slot::NONE, ..Effect::default() }
}

fn image(given: &Layer, assets: &Assets) -> Node {
    let mut node = placed(Kind::Rectangle, "Image", area(given));
    node.corners = [given.style.radius.min(given.w.min(given.h) / 2.0); 4];
    node.effects = effects(given).into();
    border(&mut node, given);
    let Some((crop, (hash, [iw, ih]))) = given.image.and_then(|crop| Some((crop, assets.0.get(&crop.id)?))) else {
        // Shows that a picture is missing instead of nothing at all.
        node.fills = [Paint { kind: PaintKind::Image, image: Some("missing".into()), ..Paint::default() }].into();
        return node;
    };
    let [w, h] = node.size.map(f64::from);
    let scale = (w / iw).max(h / ih) * crop.zoom / 100.0;
    let (sw, sh) = (iw.min(w / scale) / iw, ih.min(h / scale) / ih);
    let whole = crop.zoom == 100.0 && crop.fx == 50.0 && crop.fy == 50.0;
    let shown = Affine::new([sw, 0.0, 0.0, sh, (1.0 - sw) * crop.fx / 100.0, (1.0 - sh) * crop.fy / 100.0]);
    let (mode, transform) = if whole { (ScaleMode::Fill, Matrix::IDENTITY) } else { (ScaleMode::Stretch, Matrix::from_affine(shown)) };
    node.fills = [Paint { kind: PaintKind::Image, image: Some(hash.clone()), mode, transform, ..Paint::default() }].into();
    node
}

/// Points in ten thousandths of the box, each with half of a symmetric handle.
fn curve(given: &Layer, points: &[[f32; 4]], open: bool) -> BezPath {
    let [x, y, w, h] = [given.x, given.y, given.w, given.h].map(f64::from);
    let at = |p: [f32; 4]| {
        let [px, py, a, b] = p.map(|v| f64::from(v) / 10_000.0);
        (Point::new(x + px * w, y + py * h), Vec2::new(a * w, b * h))
    };
    let mut out = BezPath::new();
    let Some(first) = points.first() else { return out };
    out.move_to(at(*first).0);
    for index in 1..points.len() + usize::from(!open) {
        let ((from, leaving), (to, arriving)) = (at(points[index - 1]), at(points[index % points.len()]));
        if leaving == Vec2::ZERO && arriving == Vec2::ZERO {
            if index < points.len() {
                out.line_to(to);
            }
        } else {
            out.curve_to(from + leaving, to - arriving, to);
        }
    }
    if !open {
        out.close_path();
    }
    out
}

fn path(given: &Layer) -> Branch {
    let line = curve(given, &given.points, given.open);
    let blank = || Node::new(Kind::Vector, "Vector");
    // Points without an extent cannot be a shape; the layer keeps its box.
    let mut node = shaped(blank(), &line, true).unwrap_or_else(|_| placed(Kind::Vector, "Vector", area(given)));
    let fill = paint(given, &node);
    if given.stroke > 0.0 {
        node.strokes = [fill].into();
        node.stroke = Arc::new(Stroke { weight: given.stroke, align: StrokeAlign::Center, cap: Cap::Round, join: Join::Round, ..Stroke::default() });
        node.effects = effects(given).into();
        return node.into();
    }
    let Some((op, points)) = &given.boolean else {
        node.fills = [fill].into();
        node.effects = effects(given).into();
        return node.into();
    };
    let op = match op.as_str() {
        "subtract" => BooleanOp::Subtract,
        "intersect" => BooleanOp::Intersect,
        "xor" => BooleanOp::Exclude,
        _ => BooleanOp::Union,
    };
    node.fills = [fill.clone()].into();
    let Ok(mut other) = shaped(blank(), &curve(given, points, false), true) else { return node.into() };
    other.fills = [fill.clone()].into();
    // shortcut: a gradient spans the first shape, not the box both had; measure the result if it shows.
    let whole = Node { shape: Shape::Boolean(op), fills: [fill].into(), effects: effects(given).into(), ..Node::new(Kind::Boolean, "Boolean") };
    Branch { node: whole, inside: vec![node.into(), other.into()] }
}

fn mask(given: &Layer) -> Option<Node> {
    let r = area(given);
    let middle = r.center();
    let corners = match given.style.mask.as_str() {
        "ellipse" => {
            let mut node = placed(Kind::Ellipse, "Mask", Ellipse::from_rect(r).bounding_box());
            node.fills = [Paint::solid(Rgba::BLACK)].into();
            return Some(node);
        }
        "diamond" => vec![(middle.x, r.y0), (r.x1, middle.y), (middle.x, r.y1), (r.x0, middle.y)],
        "hexagon" => {
            let (left, right) = (r.x0 + r.width() / 4.0, r.x1 - r.width() / 4.0);
            vec![(left, r.y0), (right, r.y0), (r.x1, middle.y), (right, r.y1), (left, r.y1), (r.x0, middle.y)]
        }
        _ => return None,
    };
    let mut path = BezPath::new();
    path.move_to(corners[0]);
    corners[1..].iter().for_each(|c| path.line_to(*c));
    path.close_path();
    let node = Node { fills: [Paint::solid(Rgba::BLACK)].into(), ..Node::new(Kind::Vector, "Mask") };
    shaped(node, &path, false).ok()
}

/// The font for what used to be left to the browser.
fn family(texts: &mut Texts, given: &Layer) -> Text {
    let korean = given.text.chars().any(|c| matches!(c, '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}' | '\u{AC00}'..='\u{D7AF}'));
    let wanted: &[&str] = match given.style.font.as_str() {
        "serif" => &["Georgia", "Times New Roman", "Noto Serif KR"],
        "monospace" => &["Menlo", "Consolas", "Courier New"],
        _ if korean => &["Pretendard Variable", "Pretendard"],
        _ => &["Inter"],
    };
    let found = wanted.iter().find(|f| texts.fonts.has(f)).unwrap_or(&wanted[0]);
    Text::from(*found)
}

fn text(texts: &mut Texts, given: &Layer, flows: bool) -> Node {
    let look = &given.style;
    let size = look.font_size.unwrap_or(given.h).max(1.0);
    let align = match look.align_text.as_str() {
        "center" => AlignH::Center,
        "right" => AlignH::Right,
        _ => AlignH::Left,
    };
    let style = Style {
        font: Font { family: family(texts, given), style: style_name(if given.bold { 700 } else { 400 }, false).as_str().into() },
        size,
        line_height: Length { value: look.leading.unwrap_or(120.0) / 100.0, unit: Unit::Raw },
        letter_spacing: Length::px(look.tracking),
        ..Style::default()
    };
    let mut block = TextBlock {
        characters: given.text.as_str().into(),
        style: Arc::new(style),
        // In a layout the box of the layer took the space, not the letters.
        resize: if flows { TextResize::Height } else { TextResize::WidthAndHeight },
        align,
        ..TextBlock::default()
    };
    let mut node = placed(Kind::Text, &title(&given.text), area(given));
    let mut layout = texts.layout(&Arc::new(block.clone()), text_limits(&node, &block));
    // The canvas squeezed letters into the box. Smaller letters keep their shape.
    if !flows && layout.size[0] > given.w * ROOM {
        let fits = (size * given.w / layout.size[0] * 10.0).floor().max(10.0) / 10.0;
        block.style = Arc::new(Style { size: fits, ..Style::clone(&block.style) });
        layout = texts.layout(&Arc::new(block.clone()), text_limits(&node, &block));
    }
    let size = f64::from(block.style.size);
    let baseline = layout.lines.first().map_or(size * BASELINE, |l| f64::from(l.baseline));
    let free = f64::from(given.w - layout.size[0]);
    let x = match align {
        _ if flows => 0.0,
        AlignH::Center => free / 2.0,
        AlignH::Right => free,
        _ => 0.0,
    };
    node.size = if flows { [given.w, layout.size[1]] } else { layout.size };
    node.transform = Matrix::at(f64::from(given.x) + x, f64::from(given.y) + size * BASELINE - baseline);
    node.extra_mut().text = Some(Arc::new(block));
    node.fills = [paint(given, &node)].into();
    node.effects = effects(given).into();
    node
}
