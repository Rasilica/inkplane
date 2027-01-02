//! Strokes as filled bands: alignment, dashes, caps, arrow heads and differing sides.

use super::{Area, Edge, boolean, dash, inset_box, is_box};
use crate::node::{Cap, Join, Kind, Network, Node, Shape, Stroke, StrokeAlign};
use kurbo::{Affine, BezPath, Circle, ParamCurve, PathSeg, Point, Rect, Shape as _, StrokeOpts, Vec2};

/// Part of a stroke, drawn as a fill.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Band {
    pub path: BezPath,
    pub even_odd: bool,
    pub clip: Option<Clip>,
}

/// Limits a band to one side of the shape.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Clip {
    pub path: BezPath,
    pub even_odd: bool,
}

const TOLERANCE: f64 = 0.02;
/// Arrow heads in stroke weights, as Figma draws them.
const HEAD_DEPTH: f64 = 5.0;
const HEAD_HALF: f64 = 5.0 / 1.732_050_807_568_877_2;
const CIRCLE_RADIUS: f64 = 8.0 / 3.0;
const WING: f64 = 4.5;

fn is_head(cap: Cap) -> bool {
    !matches!(cap, Cap::None | Cap::Round | Cap::Square)
}

fn plain(cap: Cap) -> kurbo::Cap {
    match cap {
        Cap::Round => kurbo::Cap::Round,
        Cap::Square => kurbo::Cap::Square,
        _ => kurbo::Cap::Butt,
    }
}

fn pen(stroke: &Stroke, weight: f64, cap: Cap) -> kurbo::Stroke {
    let join = match stroke.join {
        Join::Miter => kurbo::Join::Miter,
        Join::Bevel => kurbo::Join::Bevel,
        Join::Round => kurbo::Join::Round,
    };
    let pen = kurbo::Stroke::new(weight).with_join(join).with_miter_limit(f64::from(stroke.miter).max(1.0));
    pen.with_caps(plain(cap))
}

fn expand(path: &BezPath, pen: &kurbo::Stroke) -> BezPath {
    kurbo::stroke(path.iter(), pen, &StrokeOpts::default(), TOLERANCE)
}

/// The box around what the stroke of a shape covers.
pub fn extent(node: &Node, areas: &[Area]) -> Option<Rect> {
    let drawn = |band: &Band| {
        let whole = band.path.bounding_box();
        (!band.path.elements().is_empty()).then(|| band.clip.as_ref().map_or(whole, |c| whole.intersect(c.path.bounding_box())))
    };
    bands(node, areas, &super::edges(node, areas)).iter().filter_map(drawn).reduce(|a, b| a.union(b))
}

/// A distance no stroke of the layer goes beyond, quick to find.
pub fn reach(node: &Node) -> f64 {
    let stroke = &*node.stroke;
    let weight = stroke.sides.map_or(stroke.weight, |s| s.into_iter().fold(0.0, f32::max));
    let weight = f64::from(weight);
    let miter = if stroke.join == Join::Miter { f64::from(stroke.miter).max(1.0) } else { 1.0 };
    let base = match stroke.align {
        _ if node.kind == Kind::Line => weight,
        // Lines that are not closed have no inside.
        StrokeAlign::Inside if !matches!(node.shape, Shape::Vector(_)) => 0.0,
        StrokeAlign::Inside | StrokeAlign::Center => weight / 2.0 * miter,
        StrokeAlign::Outside => weight * miter,
    };
    base.max(match stroke.cap {
        Cap::Square => weight,
        cap if is_head(cap) => HEAD_DEPTH * 1.2 * weight,
        _ => 0.0,
    })
}

/// The stroke of a layer in its own coordinates.
pub fn bands(node: &Node, areas: &[Area], edges: &[Edge]) -> Vec<Band> {
    let stroke = &*node.stroke;
    let weight = f64::from(stroke.weight);
    let is_whole = node.extra.trim.is_none();
    if is_whole
        && is_box(node)
        && let Some(bands) = box_bands(node, stroke)
    {
        return bands;
    }
    if is_whole
        && is_box(node)
        && let Some(sides) = stroke.sides.filter(|s| s.iter().any(|w| *w != stroke.weight))
    {
        return dashed_sides(node, stroke, sides.map(|w| f64::from(w).max(0.0)));
    }
    if weight <= 0.0 || !weight.is_finite() {
        return Vec::new();
    }
    let rounded = is_rounded(node);
    let mut out = Vec::new();
    for edge in edges {
        let line = &dash::dashed(&edge.path, &stroke.dash, rounded);
        // Only a closed line has an inside.
        let whole = edge.whole.as_ref().or_else(|| edge.closed.then_some(&edge.path));
        let align = if whole.is_some() { stroke.align } else { StrokeAlign::Center };
        let whole = whole.unwrap_or(&edge.path);
        match align {
            StrokeAlign::Center => open_band(edge, line, node, weight, &mut out),
            StrokeAlign::Inside => {
                let path = expand(line, &pen(stroke, weight * 2.0, Cap::None));
                let area = areas.iter().find(|a| !a.path.elements().is_empty());
                let clip = Clip { path: whole.clone(), even_odd: area.is_some_and(|a| a.even_odd) };
                out.push(Band { path, even_odd: false, clip: Some(clip) });
            }
            StrokeAlign::Outside => {
                let path = expand(line, &pen(stroke, weight * 2.0, Cap::None));
                let clip = outside(whole, weight * 2.0 * f64::from(stroke.miter).max(1.0));
                out.push(Band { path, even_odd: false, clip: Some(clip) });
            }
        }
    }
    out
}

/// The stroke as lines along whole paths, or none when it takes more than one pen to draw it.
pub fn lines(node: &Node, areas: &[Area]) -> Option<Vec<(BezPath, kurbo::Stroke)>> {
    let stroke = &*node.stroke;
    let weight = f64::from(stroke.weight);
    let is_whole = node.extra.trim.is_none();
    if stroke.sides.is_some_and(|s| s.iter().any(|w| *w != stroke.weight)) || !stroke.dash.is_empty() || is_whole && is_box(node) || !(weight > 0.0 && weight.is_finite()) {
        return None;
    }
    let network = if let Shape::Vector(network) = &node.shape { Some(&**network) } else { None };
    let one = |edge: Edge| {
        if (edge.closed || edge.whole.is_some()) && stroke.align != StrokeAlign::Center {
            return None;
        }
        let [cap, other] = if edge.closed { [stroke.cap; 2] } else { edge.ends.map(|style| cap_of(network, style, stroke.cap)) };
        (cap == other && !is_head(cap)).then(|| (edge.path, pen(stroke, weight, cap)))
    };
    super::whole_edges(node, areas).into_iter().map(one).collect()
}

/// Everything around a path, out to `margin`.
pub fn outside(path: &BezPath, margin: f64) -> Clip {
    let mut around = path.bounding_box().inflate(margin, margin).to_path(0.0);
    around.extend(path.iter());
    Clip { path: around, even_odd: true }
}

/// Solid borders of a box are the ring between two boxes, which keeps corners exact.
fn box_bands(node: &Node, stroke: &Stroke) -> Option<Vec<Band>> {
    if !stroke.dash.is_empty() {
        return None;
    }
    let sides = stroke.sides.unwrap_or([stroke.weight; 4]).map(|w| f64::from(w).max(0.0));
    if sides == [0.0; 4] || !sides.iter().all(|w| w.is_finite()) {
        return Some(Vec::new());
    }
    let (out_share, in_share) = match stroke.align {
        StrokeAlign::Inside => (0.0, 1.0),
        StrokeAlign::Center => (0.5, 0.5),
        StrokeAlign::Outside => (1.0, 0.0),
    };
    if out_share > 0.0 && (stroke.join != Join::Miter || node.corners != [0.0; 4]) {
        // Growing a rounded corner adds to its radius; a square corner follows the join.
        let uniform = sides.iter().all(|w| *w == sides[0]);
        if !uniform || stroke.join != Join::Miter && node.corners.contains(&0.0) {
            return if uniform { None } else { Some(side_bands(node, sides, out_share)) };
        }
        return Some(vec![ring(grown(node, sides[0] * out_share), inset_box(node, sides.map(|w| w * in_share)))]);
    }
    let outer = inset_box(node, sides.map(|w| -w * out_share));
    let [top, right, bottom, left] = sides;
    let covers = left + right >= f64::from(node.size[0]) || top + bottom >= f64::from(node.size[1]);
    if in_share > 0.0 && covers {
        return Some(vec![Band { path: outer, even_odd: false, clip: None }]);
    }
    Some(vec![ring(outer, inset_box(node, sides.map(|w| w * in_share)))])
}

/// What lies between two outlines. They run against each other, so that nothing is left between
/// two pixels where they touch, which is at every side without a border.
fn ring(outer: BezPath, inner: BezPath) -> Band {
    let mut path = outer;
    path.extend(inner.reverse_subpaths().iter());
    Band { path, even_odd: false, clip: None }
}

/// Dashes around the whole box, as far as they lie in borders of unequal width.
fn dashed_sides(node: &Node, stroke: &Stroke, sides: [f64; 4]) -> Vec<Band> {
    let widest = sides.into_iter().fold(0.0, f64::max);
    if widest <= 0.0 || !widest.is_finite() {
        return Vec::new();
    }
    let out = match stroke.align {
        StrokeAlign::Inside => 0.0,
        StrokeAlign::Center => 0.5,
        StrokeAlign::Outside => 1.0,
    };
    let borders = ring(inset_box(node, sides.map(|w| -w * out)), inset_box(node, sides.map(|w| w * (1.0 - out))));
    let line = dash::dashed(&inset_box(node, [0.0; 4]), &stroke.dash, is_rounded(node));
    let path = expand(&line, &pen(stroke, widest * 2.0, Cap::None));
    vec![Band { path, even_odd: false, clip: Some(Clip { path: borders.path, even_odd: borders.even_odd }) }]
}

/// Borders of unequal width that reach outside: one ring without rounding outside.
fn side_bands(node: &Node, sides: [f64; 4], share: f64) -> Vec<Band> {
    vec![ring(inset_box(node, sides.map(|w| -w * share)), inset_box(node, sides.map(|w| w * (1.0 - share))))]
}

fn grown(node: &Node, by: f64) -> BezPath {
    let size = super::size(node);
    let radii = super::corners::fit_radii(size, node.corners.map(f64::from));
    let radii = radii.map(|r| if r > 0.0 { r + by } else { 0.0 });
    let outer = kurbo::Size::new(size.width + by * 2.0, size.height + by * 2.0);
    Affine::translate((-by, -by)) * super::corners::rounded_box(outer, radii, node.smoothing.into())
}

/// Whether curves of the outline are rounded corners of one piece. Smooth corners have three.
fn is_rounded(node: &Node) -> bool {
    if node.smoothing > 0.0 {
        return false;
    }
    let vertices = match &node.shape {
        Shape::Vector(network) => network.styles.iter().any(|s| s.radius.is_some_and(|r| r > 0.0)),
        _ => false,
    };
    vertices || node.corners != [0.0; 4]
}

fn cap_of(network: Option<&Network>, style: u32, default: Cap) -> Cap {
    let own = network.and_then(|n| n.styles.iter().find(|s| style != 0 && s.id == style)).and_then(|s| s.cap);
    own.unwrap_or(default)
}

fn open_band(edge: &Edge, line: &BezPath, node: &Node, weight: f64, out: &mut Vec<Band>) {
    let stroke = &*node.stroke;
    let network = match &node.shape {
        Shape::Vector(network) => Some(&**network),
        _ => None,
    };
    let caps = edge.ends.map(|style| cap_of(network, style, stroke.cap));
    if edge.closed || caps == [Cap::None; 2] || (caps[0] == caps[1] && !is_head(caps[0])) {
        let cap = if edge.closed || !stroke.dash.is_empty() { stroke.cap } else { caps[0] };
        out.push(Band { path: expand(line, &pen(stroke, weight, cap)), ..Band::default() });
        return;
    }
    let segments: Vec<PathSeg> = edge.path.segments().collect();
    let (Some(first), Some(last)) = (segments.first(), segments.last()) else { return };
    let tips = [(first.start(), direction(&first.reverse())), (last.end(), direction(last))];
    // The line stops under a filled head so that its square end does not show past the tip.
    let trims = caps.map(|cap| match cap {
        Cap::TriangleArrow | Cap::Triangle => (HEAD_DEPTH - 0.5) * weight,
        _ => 0.0,
    });
    let (body, cap) = if stroke.dash.is_empty() {
        (trim(&segments, trims), Cap::None)
    } else {
        // Dashes are where they would be without heads, and end as the layer says.
        (behind(line, trims), stroke.cap)
    };
    out.push(Band { path: expand(&body, &pen(stroke, weight, cap)), ..Band::default() });
    for (cap, (tip, along)) in caps.into_iter().zip(tips) {
        if let Some(path) = head(cap, tip, along, weight) {
            out.push(Band { path, ..Band::default() });
        }
    }
}

/// Direction of travel at the end of a segment.
fn direction(seg: &PathSeg) -> Vec2 {
    let c = seg.to_cubic();
    let ways = [c.p3 - c.p2, c.p3 - c.p1, c.p3 - c.p0];
    ways.into_iter().find(|v| v.hypot() > 1e-6).map_or(Vec2::new(1.0, 0.0), Vec2::normalize)
}

fn trim(segments: &[PathSeg], [start, end]: [f64; 2]) -> BezPath {
    use kurbo::ParamCurveArclen as _;
    let total: f64 = segments.iter().map(|s| s.arclen(1e-3)).sum();
    // A line shorter than its heads disappears under them.
    let (from, to) = if start + end >= total { (0.0, 0.0) } else { (start, total - end) };
    let mut path = BezPath::new();
    let mut at = 0.0;
    for seg in segments {
        let length = seg.arclen(1e-3);
        let (a, b) = ((from - at).max(0.0), (to - at).min(length));
        at += length;
        if b <= a {
            continue;
        }
        let part = seg.subsegment(seg.inv_arclen(a, 1e-3)..seg.inv_arclen(b, 1e-3));
        if path.elements().is_empty() {
            path.move_to(part.start());
        }
        path.push(part.as_path_el());
    }
    path
}

/// Shorten the first and the last dash, which the heads cover.
fn behind(dashes: &BezPath, [start, end]: [f64; 2]) -> BezPath {
    let segments: Vec<PathSeg> = dashes.segments().collect();
    let lines: Vec<&[PathSeg]> = segments.chunk_by(|a, b| a.end() == b.start()).collect();
    let mut out = BezPath::new();
    for (index, line) in lines.iter().enumerate() {
        let cuts = [if index == 0 { start } else { 0.0 }, if index + 1 == lines.len() { end } else { 0.0 }];
        out.extend(trim(line, cuts));
    }
    out
}

fn head(cap: Cap, tip: Point, along: Vec2, w: f64) -> Option<BezPath> {
    let side = Vec2::new(-along.y, along.x);
    let at = |forward: f64, across: f64| tip + along * (forward * w) + side * (across * w);
    let polygon = |points: &[Point]| {
        let mut path = BezPath::new();
        path.move_to(points[0]);
        points[1..].iter().for_each(|p| path.line_to(*p));
        path.close_path();
        path
    };
    Some(match cap {
        Cap::None => return None,
        Cap::Round => Circle::new(tip, w / 2.0).to_path(TOLERANCE),
        Cap::Square => polygon(&[at(-0.01, -0.5), at(0.5, -0.5), at(0.5, 0.5), at(-0.01, 0.5)]),
        Cap::TriangleArrow => polygon(&[tip, at(-HEAD_DEPTH, HEAD_HALF), at(-HEAD_DEPTH, -HEAD_HALF)]),
        Cap::Triangle => polygon(&[at(-HEAD_DEPTH, -0.5), at(-HEAD_DEPTH, 0.5), at(0.0, HEAD_HALF), at(0.0, -HEAD_HALF)]),
        Cap::Diamond => polygon(&[at(HEAD_HALF, 0.0), at(0.0, HEAD_HALF), at(-HEAD_HALF, 0.0), at(0.0, -HEAD_HALF)]),
        Cap::Circle => Circle::new(tip, CIRCLE_RADIUS * w).to_path(TOLERANCE),
        Cap::LineArrow => {
            let back = WING * std::f64::consts::FRAC_1_SQRT_2;
            let mut wings = BezPath::new();
            wings.move_to(at(-back, back));
            wings.line_to(tip);
            wings.line_to(at(-back, -back));
            let pen = kurbo::Stroke::new(w).with_caps(kurbo::Cap::Round).with_join(kurbo::Join::Round);
            expand(&wings, &pen)
        }
    })
}

/// The whole stroke as one path, for “outline stroke” and for export.
pub fn outline(bands: &[Band]) -> Result<BezPath, String> {
    let parts: Vec<Vec<Area>> = bands
        .iter()
        .map(|band| {
            let area = Area { path: band.path.clone(), even_odd: band.even_odd, style: 0 };
            let Some(clip) = &band.clip else { return Ok(vec![area]) };
            let limit = Area { path: clip.path.clone(), even_odd: clip.even_odd, style: 0 };
            let path = boolean::intersect(&boolean::merge(&[area])?, &boolean::merge(&[limit])?)?;
            Ok(vec![Area::new(path)])
        })
        .collect::<Result<_, String>>()?;
    boolean::combine(crate::node::BooleanOp::Union, &parts)
}
