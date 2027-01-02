//! Shapes as paths: fills, strokes, boolean operations and vector editing.
//! Nothing here knows how paths are drawn.

pub mod boolean;
pub mod corners;
mod dash;
pub mod network;
pub mod stroke;
mod trim;

use crate::node::{Cap, Kind, Node, Outline, Shape};
use kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape as _, Size, Vec2};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

pub use boolean::combine;
pub use stroke::{Band, Clip, bands};
pub use trim::trimmed;

/// A filled region of a layer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Area {
    pub path: BezPath,
    pub even_odd: bool,
    /// Id of a [`VectorStyle`](crate::node::VectorStyle) with its own fills, or zero.
    pub style: u32,
}

impl Area {
    pub fn new(path: BezPath) -> Self {
        Self { path, even_odd: false, style: 0 }
    }

    pub fn contains(&self, point: Point) -> bool {
        let winding = flat(&self.path).winding(point);
        if self.even_odd { winding % 2 != 0 } else { winding != 0 }
    }
}

/// A line to stroke. Open runs carry caps at both ends.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Edge {
    pub path: BezPath,
    pub closed: bool,
    /// Style ids of the first and last vertex.
    pub ends: [u32; 2],
    /// For a part of a closed line, all of it, which tells the inside from the outside.
    pub whole: Option<BezPath>,
}

pub fn size(node: &Node) -> Size {
    Size::new(f64::from(node.size[0]).max(0.0), f64::from(node.size[1]).max(0.0))
}

fn radii(node: &Node) -> [f64; 4] {
    node.corners.map(f64::from)
}

fn radius(node: &Node) -> f64 {
    radii(node).into_iter().fold(0.0, f64::max)
}

/// Whether the outline is a plain box whose sides can differ.
pub fn is_box(node: &Node) -> bool {
    node.shape == Shape::Box && !matches!(node.kind, Kind::Ellipse | Kind::Line | Kind::Text)
}

/// Outline of a box layer moved inwards by `inset` on the top, right, bottom and left.
pub fn inset_box(node: &Node, inset: [f64; 4]) -> BezPath {
    let [top, right, bottom, left] = inset;
    let size = size(node);
    let inner = Size::new((size.width - left - right).max(0.0), (size.height - top - bottom).max(0.0));
    let [tl, tr, br, bl] = corners::fit_radii(size, radii(node));
    let shrink = |r: f64, a: f64, b: f64| if r > 0.0 { (r - a.max(b)).max(0.0) } else { 0.0 };
    let radii = [shrink(tl, top, left), shrink(tr, top, right), shrink(br, bottom, right), shrink(bl, bottom, left)];
    Affine::translate((left, top)) * corners::rounded_box(inner, radii, node.smoothing.into())
}

/// Outline of an ellipse layer, or of the part of it that shows, larger by `by` on every side.
pub fn grown_ellipse(node: &Node, by: f64) -> BezPath {
    let size = size(node);
    let arc = if let Shape::Arc(arc) = node.shape { arc } else { [0.0; 3] };
    let larger = Size::new((size.width + by * 2.0).max(0.0), (size.height + by * 2.0).max(0.0));
    Affine::translate((-by, -by)) * ellipse(larger, arc)
}

fn is_around(sweep: f64) -> bool {
    sweep.abs() >= TAU - 1e-4 || sweep == 0.0
}

/// Figma halves an arc until its curves turn by less than this. Every one has dashes of its own.
fn curves(sweep: f64) -> u32 {
    (0..3).map(|n| 1 << n).find(|n| sweep.abs() / f64::from(*n) < FRAC_PI_4 - 1e-6).unwrap_or(8)
}

/// Part of the line around an ellipse.
fn arc(size: Size, start: f64, sweep: f64) -> BezPath {
    let radii = size.to_vec2() / 2.0;
    let mut path = BezPath::new();
    path.move_to(radii.to_point() + Vec2::new(start.cos() * radii.x, start.sin() * radii.y));
    bend(&mut path, radii.to_point(), radii, start, sweep, curves(sweep));
    path
}

/// Part of an ellipse in curves of the same size.
fn bend(path: &mut BezPath, center: Point, radii: Vec2, start: f64, sweep: f64, count: u32) {
    let at = |angle: f64| {
        let (sin, cos) = angle.sin_cos();
        (center + Vec2::new(cos * radii.x, sin * radii.y), Vec2::new(-sin * radii.x, cos * radii.y))
    };
    let step = sweep / f64::from(count);
    let handle = 4.0 / 3.0 * (step / 4.0).tan();
    for i in 0..count {
        let begin = start + step * f64::from(i);
        let ((from, out), (to, back)) = (at(begin), at(begin + step));
        path.curve_to(from + out * handle, to - back * handle, to);
    }
}

fn ellipse(size: Size, [start, end, hole]: [f32; 3]) -> BezPath {
    let center = Point::new(size.width / 2.0, size.height / 2.0);
    let radii = Vec2::new(size.width / 2.0, size.height / 2.0);
    let sweep = f64::from(end - start);
    let hole = f64::from(hole).clamp(0.0, 1.0);
    let start = f64::from(start);
    let on = |angle: f64, share: f64| center + Vec2::new(angle.cos() * radii.x, angle.sin() * radii.y) * share;
    let mut path = BezPath::new();
    if is_around(sweep) {
        path.move_to(on(0.0, 1.0));
        bend(&mut path, center, radii, 0.0, TAU, 4);
        path.close_path();
        if hole > 0.0 {
            path.move_to(on(0.0, hole));
            bend(&mut path, center, radii * hole, 0.0, -TAU, 4);
            path.close_path();
        }
        return path;
    }
    let count = curves(sweep);
    path.move_to(on(start, 1.0));
    bend(&mut path, center, radii, start, sweep, count);
    if hole > 0.0 {
        path.line_to(on(start + sweep, hole));
        bend(&mut path, center, radii * hole, start + sweep, -sweep, count);
    } else {
        path.line_to(center);
    }
    path.close_path();
    path
}

/// Corners of a regular polygon or, with `inner`, a star inscribed in the box's ellipse.
fn spikes(size: Size, count: u32, inner: Option<f64>) -> Vec<Point> {
    let count = count.clamp(3, 1000);
    let center = Point::new(size.width / 2.0, size.height / 2.0);
    let steps = if inner.is_some() { count * 2 } else { count };
    (0..steps)
        .map(|i| {
            let angle = -FRAC_PI_2 + TAU * f64::from(i) / f64::from(steps);
            let reach = if i % 2 == 1 { inner.unwrap_or(1.0) } else { 1.0 };
            center + Vec2::new(angle.cos() * size.width / 2.0, angle.sin() * size.height / 2.0) * reach
        })
        .collect()
}

/// Corners of a polygon or a star, from the top clockwise.
fn points(node: &Node) -> Vec<Point> {
    match node.shape {
        Shape::Polygon(count) => spikes(size(node), count, None),
        Shape::Star(count, inner) => spikes(size(node), count, Some(f64::from(inner).clamp(0.0, 1.0))),
        _ => Vec::new(),
    }
}

/// Filled regions in the layer's own coordinates. Boolean groups and text are resolved elsewhere.
pub fn areas(node: &Node) -> Vec<Area> {
    let size = size(node);
    match &node.shape {
        _ if matches!(node.kind, Kind::Line | Kind::Text) => Vec::new(),
        Shape::Box if node.kind == Kind::Ellipse => vec![Area::new(ellipse(size, [0.0, 0.0, 0.0]))],
        Shape::Box => vec![Area::new(inset_box(node, [0.0; 4]))],
        Shape::Arc(arc) => vec![Area::new(ellipse(size, *arc))],
        Shape::Polygon(_) | Shape::Star(..) => vec![Area::new(corners::join(&corners::sides(&points(node)), true, |_| radius(node)))],
        Shape::Vector(network) => {
            if network.vertices.is_empty() {
                return stored(node.extra.fill_outline.as_deref(), size);
            }
            network::areas(network, size, radius(node))
        }
        Shape::Boolean(_) => stored(node.extra.fill_outline.as_deref(), size),
    }
}

/// Outlines the writing program computed, for shapes this engine could not decode.
pub fn stored(outline: Option<&Outline>, size: Size) -> Vec<Area> {
    let Some(outline) = outline else { return Vec::new() };
    let part = |to: f64, from: f64| if from > 0.0 { to / from } else { 1.0 };
    let scale = Affine::scale_non_uniform(
        part(size.width, outline.size.width),
        part(size.height, outline.size.height),
    );
    outline
        .paths
        .iter()
        .filter_map(|(even_odd, style, commands)| {
            let path = crate::network::decode_commands(commands)?;
            Some(Area { path: scale * path, even_odd: *even_odd, style: *style })
        })
        .collect()
}

/// Lines the stroke follows, or the part of them that is drawn at this moment.
pub fn edges(node: &Node, areas: &[Area]) -> Vec<Edge> {
    let whole = whole_edges(node, areas);
    let Some(trim) = node.extra.trim else { return whole };
    let part = |e: Edge| Edge { path: trimmed(&e.path, trim.map(f64::from)), closed: false, whole: e.whole.or_else(|| e.closed.then_some(e.path)), ..e };
    whole.into_iter().map(part).collect()
}

fn whole_edges(node: &Node, areas: &[Area]) -> Vec<Edge> {
    let size = size(node);
    if node.kind == Kind::Line {
        // Figma draws the whole width of a line above it and most ends inside its length.
        let half = f64::from(node.stroke.weight) / 2.0;
        let inset = if matches!(node.stroke.cap, Cap::None | Cap::TriangleArrow) { 0.0 } else { half.min(size.width / 2.0) };
        let line = kurbo::Line::new(Point::new(inset, -half), Point::new(size.width - inset, size.height - half));
        return vec![Edge { path: line.to_path(0.0), ..Edge::default() }];
    }
    // Nothing is left between the two lines of a ring as thin as that, so it is one.
    if let Shape::Arc([start, end, hole]) = node.shape
        && hole >= 1.0
    {
        let whole = ellipse(size, [0.0; 3]);
        let sweep = f64::from(end - start);
        if is_around(sweep) {
            return vec![Edge { path: whole, closed: true, ..Edge::default() }];
        }
        return vec![Edge { path: arc(size, start.into(), sweep), whole: Some(whole), ..Edge::default() }];
    }
    if let Shape::Vector(network) = &node.shape
        && !network.vertices.is_empty()
    {
        let style = |vertex: u32| network.vertices.get(vertex as usize).map_or(0, |v| v.style);
        return network::chains(network, size, radius(node))
            .into_iter()
            .map(|c| Edge { path: c.path, closed: c.closed, ends: c.ends.map(style), whole: None })
            .collect();
    }
    let line = |area: &Area| match node.shape {
        Shape::Box if is_box(node) => corners::drawn_box(size, radii(node), node.smoothing.into()),
        Shape::Polygon(_) | Shape::Star(..) => corners::drawn(&corners::sides(&points(node)), |_| radius(node)),
        _ => area.path.clone(),
    };
    areas.iter().map(|area| Edge { path: line(area), closed: true, ..Edge::default() }).collect()
}

/// Curves as short lines. Kurbo miscounts how often a line crosses a curve that is almost quadratic,
/// as every symmetrical arch is.
pub fn flat(path: &BezPath) -> BezPath {
    let mut out = BezPath::new();
    kurbo::flatten(path, 0.01, |element| out.push(element));
    out
}

/// Close every subpath, as boolean operations need.
pub fn closed(path: &BezPath) -> BezPath {
    let mut out = BezPath::new();
    for element in path.elements() {
        if matches!(element, PathEl::MoveTo(_)) && !matches!(out.elements().last(), None | Some(PathEl::ClosePath)) {
            out.close_path();
        }
        out.push(*element);
    }
    if !matches!(out.elements().last(), None | Some(PathEl::ClosePath)) {
        out.close_path();
    }
    out
}

pub fn bounds(areas: &[Area]) -> Option<Rect> {
    areas.iter().map(|area| area.path.bounding_box()).reduce(|a, b| a.union(b))
}

#[cfg(test)]
mod tests;
