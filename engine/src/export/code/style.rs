//! What an element looks like: fills, borders, effects and letters.

use super::{
    markup::{Css, slug},
    place::{percent, px},
};
use crate::{
    color::css_p3,
    export::svg::mode,
    node::*,
    render::shown,
    scene::{deviation, spread},
    text::attributes,
};
use kurbo::{Affine, Point, Vec2};
use parley::FontStyle;

/// Finds what a value refers to: names of variables and addresses of pictures.
pub trait Names {
    /// What the numbers of colors mean.
    fn profile(&self) -> Profile;
    fn variable(&self, var: &VarRef) -> Option<String>;
    fn picture(&mut self, hash: &str) -> Option<(String, [u32; 2])>;
}

pub fn color(profile: Profile, c: Rgba, opacity: f32) -> String {
    if profile.is_wide() {
        return css_p3(c, opacity);
    }
    let [r, g, b, a] = c.0.map(|v| v.clamp(0.0, 1.0));
    let [r, g, b] = [r, g, b].map(|v| (v * 255.0).round() as u8);
    let alpha = a * opacity;
    if alpha >= 0.999 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("rgb({r} {g} {b} / {})", percent(alpha.into())) }
}

fn solid(paint: &Paint, names: &dyn Names) -> String {
    let plain = color(names.profile(), paint.color, paint.opacity);
    let bound = paint.var.as_ref().filter(|_| paint.opacity >= 0.999).and_then(|v| names.variable(v));
    bound.map_or_else(|| plain.clone(), |name| format!("var(--{}, {plain})", slug(&name)))
}

/// The paint can be written as CSS for a box of this size.
pub fn is_plain(paint: &Paint, size: [f32; 2]) -> bool {
    let is_round = |p: &Paint| {
        let [a, b, c, d, ..] = to_box(p, size).map_or([0.0; 6], Affine::as_coeffs);
        let (x, y) = (Vec2::new(a, b), Vec2::new(c, d));
        (x.hypot() - y.hypot()).abs() < 0.01 * x.hypot() && x.dot(y).abs() < 0.01 * x.hypot2() && x.cross(y) > 0.0
    };
    let is_upright = |p: &Paint| p.transform.0[1].abs() < 1e-4 && p.transform.0[3].abs() < 1e-4 && p.transform.0[0] * p.transform.0[4] != 0.0;
    matches!(paint.blend, Blend::Normal | Blend::PassThrough)
        && match paint.kind {
            PaintKind::Solid => true,
            PaintKind::Linear => paint.stops.len() > 1 && to_box(paint, size).is_some(),
            PaintKind::Radial => paint.stops.len() > 1 && (is_upright(paint) || is_round(paint)),
            PaintKind::Angular => paint.stops.len() > 1 && is_round(paint),
            PaintKind::Image => paint.opacity >= 0.999 && paint.adjust.is_none() && paint.rotation == 0.0 && (paint.mode != ScaleMode::Stretch || is_upright(paint)),
            PaintKind::Diamond | PaintKind::Other => false,
        }
}

/// From the paint's unit square to the box.
fn to_box(paint: &Paint, size: [f32; 2]) -> Option<Affine> {
    let from_box = paint.transform.affine() * Affine::scale_non_uniform(1.0 / f64::from(size[0].max(1e-3)), 1.0 / f64::from(size[1].max(1e-3)));
    (from_box.determinant().abs() > 1e-12).then(|| from_box.inverse())
}

fn stops(paint: &Paint, profile: Profile, place: impl Fn(f64) -> String) -> String {
    let mut list: Vec<&Stop> = paint.stops.iter().collect();
    list.sort_by(|a, b| a.at.total_cmp(&b.at));
    list.iter().map(|s| format!("{} {}", color(profile, s.color, paint.opacity), place(s.at.into()))).collect::<Vec<_>>().join(", ")
}

fn gradient(paint: &Paint, size: [f32; 2], profile: Profile) -> Option<String> {
    let [w, h] = size.map(|v| f64::from(v).max(1e-3));
    let to_box = to_box(paint, size)?;
    let at = |p: Point| format!("{} {}", percent(p.x / w), percent(p.y / h));
    let middle = to_box * Point::new(0.5, 0.5);
    match paint.kind {
        PaintKind::Linear => {
            // The position along the gradient is a linear function of the place in the box; CSS
            // wants its direction, and measures from corner to corner.
            let [a, _, c, _, e, _] = to_box.inverse().as_coeffs();
            let along = Vec2::new(a, c);
            let angle = along.x.atan2(-along.y);
            let length = (w * angle.sin()).abs() + (h * angle.cos()).abs();
            let center = a * w / 2.0 + c * h / 2.0 + e;
            let place = |t: f64| percent((t - center) / (along.hypot() * length) + 0.5);
            let degrees = (angle.to_degrees().rem_euclid(360.0) * 100.0).round() / 100.0;
            Some(format!("linear-gradient({degrees}deg, {})", stops(paint, profile, place)))
        }
        PaintKind::Radial => {
            let [a, b, c, d, ..] = to_box.as_coeffs();
            let radii = [a.hypot(b) / 2.0, c.hypot(d) / 2.0];
            // A turned circle is the same circle.
            let radii = if b.abs() > 1e-6 { [radii[0]; 2] } else { radii };
            Some(format!("radial-gradient({} {} at {}, {})", percent(radii[0] / w), percent(radii[1] / h), at(middle), stops(paint, profile, percent)))
        }
        PaintKind::Angular => {
            let [a, b, ..] = to_box.as_coeffs();
            let from = ((b.atan2(a).to_degrees() + 90.0) * 100.0).round() / 100.0;
            Some(format!("conic-gradient(from {from}deg at {}, {})", at(middle), stops(paint, profile, percent)))
        }
        _ => None,
    }
}

fn image(paint: &Paint, names: &mut dyn Names) -> Option<String> {
    let (url, size) = names.picture(paint.image.as_deref()?)?;
    let how = match paint.mode {
        ScaleMode::Fill => "center / cover no-repeat".into(),
        ScaleMode::Fit => "center / contain no-repeat".into(),
        ScaleMode::Tile => format!("0 0 / {} {}", px((size[0] as f32 * paint.scale).into()), px((size[1] as f32 * paint.scale).into())),
        ScaleMode::Stretch => {
            let [a, _, x, _, d, y] = paint.transform.0.map(f64::from);
            // The part of the picture that shows, as CSS counts: positions share the space left over.
            let shift = |from: f64, part: f64| if (1.0 - part).abs() < 1e-6 { "0%".into() } else { percent(from / (1.0 - part)) };
            format!("{} {} / {} {} no-repeat", shift(x, a), shift(y, d), percent(1.0 / a), percent(1.0 / d))
        }
    };
    Some(format!("url(\"{url}\") {how}"))
}

/// Fills as background layers, the top one first.
fn background(fills: &Paints, size: [f32; 2], names: &mut dyn Names) -> Option<String> {
    let mut layers = Vec::new();
    for paint in shown(fills).filter(|p| is_plain(p, size)) {
        let is_bottom = layers.is_empty();
        let layer = match paint.kind {
            PaintKind::Solid if is_bottom => Some(solid(paint, names)),
            PaintKind::Solid => {
                let color = solid(paint, names);
                Some(format!("linear-gradient({color}, {color})"))
            }
            PaintKind::Image => image(paint, names),
            _ => gradient(paint, size, names.profile()),
        };
        layers.extend(layer);
    }
    layers.reverse();
    (!layers.is_empty()).then(|| layers.join(", "))
}

/// Everything about a box except its place.
pub fn boxed(out: &mut Css, node: &Node, names: &mut dyn Names) {
    out.extend(background(&node.fills, node.size, names).map(|v| ("background", v)));
    if node.kind == Kind::Ellipse {
        out.push(("border-radius", "50%".into()));
    } else if node.corners.iter().any(|r| *r > 0.0) {
        let all = node.corners.map(|r| px(r.into()));
        out.push(("border-radius", if all.iter().all(|r| *r == all[0]) { all[0].clone() } else { all.join(" ") }));
    }
    let mut shadows = Vec::new();
    border(out, &mut shadows, node, names);
    let is_solid = shown(&node.fills).next().is_some();
    let mut filters = Vec::new();
    for effect in node.effects.iter().filter(|e| e.visible) {
        let [x, y] = effect.offset.map(|v| px(v.into()));
        let (blur, tint) = (px(effect.radius.into()), color(names.profile(), effect.color, 1.0));
        let grow = px(spread(node, effect));
        match effect.kind {
            // CSS has no inner shadow of only what is inside.
            EffectKind::InnerShadow if is_solid => shadows.push(format!("inset {x} {y} {blur} {grow} {tint}")),
            EffectKind::DropShadow if is_solid => shadows.push(format!("{x} {y} {blur} {grow} {tint}")),
            // Without a fill the shadow is the one of what is inside.
            EffectKind::DropShadow => filters.push(format!("drop-shadow({x} {y} {} {tint})", px(deviation(effect.radius)))),
            _ => {}
        }
    }
    // The first shadow of CSS is on top, and so is the last effect here.
    shadows.reverse();
    if !shadows.is_empty() {
        out.push(("box-shadow", shadows.join(", ")));
    }
    whole(out, node, filters);
}

/// Opacity, blending and blur, which boxes and text share.
fn whole(out: &mut Css, node: &Node, mut filters: Vec<String>) {
    let blur = |kind: &[EffectKind]| node.effects.iter().find(|e| e.visible && kind.contains(&e.kind) && e.radius > 0.0).map(|e| format!("blur({})", px(deviation(e.radius))));
    filters.extend(blur(&[EffectKind::LayerBlur]));
    if !filters.is_empty() {
        out.push(("filter", filters.join(" ")));
    }
    if let Some(behind) = blur(&[EffectKind::BackgroundBlur, EffectKind::Glass]) {
        let saturation = node.extra.lens.saturation;
        let more = if saturation == 1.0 { String::new() } else { format!(" saturate({saturation})") };
        out.push(("backdrop-filter", behind + &more));
    }
    if node.opacity < 1.0 {
        out.push(("opacity", ((node.opacity * 1000.0).round() / 1000.0).to_string()));
    }
    out.extend(mode(node.blend).map(|v| ("mix-blend-mode", v.to_owned())));
}

/// The border CSS can draw: one color.
pub fn is_plain_border(node: &Node) -> bool {
    let mut paints = shown(&node.strokes);
    let first = paints.next();
    paints.next().is_none() && first.is_none_or(|p| p.kind == PaintKind::Solid && matches!(p.blend, Blend::Normal | Blend::PassThrough))
}

fn border(out: &mut Css, shadows: &mut Vec<String>, node: &Node, names: &dyn Names) {
    let Some(paint) = shown(&node.strokes).find(|p| p.kind == PaintKind::Solid) else { return };
    let (stroke, tint) = (&node.stroke, solid(paint, names));
    let kind = if stroke.dash.is_empty() { "solid" } else { "dashed" };
    let sides = stroke.sides.unwrap_or([stroke.weight; 4]);
    let is_even = sides.iter().all(|s| *s == sides[0]);
    if stroke.takes_space && node.stack.is_some() {
        if is_even {
            out.push(("border", format!("{} {kind} {tint}", px(sides[0].into()))));
        } else {
            out.push(("border", format!("0 {kind} {tint}")));
            out.push(("border-width", sides.map(|s| px(s.into())).join(" ")));
        }
    } else if is_even && sides[0] > 0.0 {
        // An outline takes no room, like a border of the design.
        let weight = f64::from(sides[0]);
        let offset = match stroke.align {
            StrokeAlign::Inside => -weight,
            StrokeAlign::Center => -weight / 2.0,
            StrokeAlign::Outside => 0.0,
        };
        out.push(("outline", format!("{} {kind} {tint}", px(weight))));
        out.push(("outline-offset", px(offset)));
    } else {
        for (width, [x, y]) in sides.into_iter().zip([[0.0, 1.0], [-1.0, 0.0], [0.0, -1.0], [1.0, 0.0]]) {
            if width > 0.0 {
                let shift = |v: f64| px(v * f64::from(width));
                shadows.push(format!("inset {} {} 0 0 {tint}", shift(x), shift(y)));
            }
        }
    }
}

/// Letters of one style. `line` is the measured height of a line.
pub fn letters(style: &Style, fills: &Paints, size: [f32; 2], line: Option<f32>, names: &mut dyn Names) -> Css {
    let family: String = style.font.family.chars().filter(|c| !matches!(c, '"' | '\\') && !c.is_control()).collect();
    let (weight, _, slant) = attributes(&style.font.style);
    let mut out: Css = vec![
        ("font-family", format!("\"{family}\", sans-serif")),
        ("font-size", px(style.size.into())),
        ("font-weight", weight.value().to_string()),
    ];
    if slant != FontStyle::Normal {
        out.push(("font-style", "italic".into()));
    }
    let height = match style.line_height {
        Length { value, unit: Unit::Raw } => ((value * 1000.0).round() / 1000.0).to_string(),
        Length { value, unit: Unit::Pixels } => px(value.into()),
        // The font's own height, which would change with a font that stands in.
        Length { .. } => line.map_or_else(|| "normal".into(), |v| px(v.into())),
    };
    out.push(("line-height", height));
    let Length { value, unit } = style.letter_spacing;
    if value != 0.0 {
        out.push(("letter-spacing", if unit == Unit::Pixels { px(value.into()) } else { format!("{}em", (value * 100.0).round() / 1e4) }));
    }
    let case = match style.case {
        TextCase::Original => None,
        TextCase::Upper => Some(("text-transform", "uppercase")),
        TextCase::Lower => Some(("text-transform", "lowercase")),
        TextCase::Title => Some(("text-transform", "capitalize")),
        TextCase::SmallCaps => Some(("font-variant-caps", "small-caps")),
        TextCase::SmallCapsForced => Some(("font-variant-caps", "all-small-caps")),
    };
    out.extend(case.map(|(key, value)| (key, value.to_owned())));
    match style.decoration {
        Decoration::None => {}
        Decoration::Underline => out.push(("text-decoration", "underline".into())),
        Decoration::Strikethrough => out.push(("text-decoration", "line-through".into())),
    }
    if !style.variations.is_empty() {
        let axes = style.variations.iter().map(|(tag, v)| format!("\"{}\" {v}", tag.map(|b| if b.is_ascii_alphanumeric() { char::from(b) } else { ' ' }).iter().collect::<String>()));
        out.push(("font-variation-settings", axes.collect::<Vec<_>>().join(", ")));
    }
    let paints = style.fills.as_ref().unwrap_or(fills);
    let mut all = shown(paints);
    match (all.next(), all.next()) {
        (Some(one), None) if one.kind == PaintKind::Solid => out.push(("color", solid(one, names))),
        (None, _) => out.push(("color", "transparent".into())),
        _ => {
            if let Some(layers) = background(paints, size, names) {
                out.extend([("background", layers), ("background-clip", "text".into()), ("color", "transparent".into())]);
            }
        }
    }
    out
}

/// What a whole text adds to its letters.
pub fn text(out: &mut Css, node: &Node, block: &TextBlock, lines: Option<u32>, profile: Profile) {
    let align = match block.align {
        AlignH::Left => None,
        AlignH::Center => Some("center"),
        AlignH::Right => Some("right"),
        AlignH::Justified => Some("justify"),
    };
    out.extend(align.map(|v| ("text-align", v.to_owned())));
    if block.resize == TextResize::None && block.valign != AlignV::Top {
        out.push(("align-content", if block.valign == AlignV::Center { "center" } else { "end" }.into()));
    }
    let grows = block.resize == TextResize::WidthAndHeight && node.item.max[0].is_none();
    out.push(("white-space", if grows { "pre" } else { "pre-wrap" }.into()));
    if !grows {
        out.push(("overflow-wrap", "break-word".into()));
    }
    if block.paragraph_indent != 0.0 {
        out.push(("text-indent", px(block.paragraph_indent.into())));
    }
    if let Some(lines) = lines {
        out.extend([("display", "-webkit-box".into()), ("-webkit-box-orient", "vertical".into()), ("-webkit-line-clamp", lines.to_string()), ("overflow", "hidden".into())]);
    }
    let shadows = node.effects.iter().filter(|e| e.visible && e.kind == EffectKind::DropShadow);
    let shadows: Vec<String> = shadows.map(|e| format!("{} {} {} {}", px(e.offset[0].into()), px(e.offset[1].into()), px(e.radius.into()), color(profile, e.color, 1.0))).collect();
    if !shadows.is_empty() {
        out.push(("text-shadow", shadows.join(", ")));
    }
    whole(out, node, Vec::new());
}
