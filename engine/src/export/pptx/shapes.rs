//! The fills and strokes of one layer.

use super::{
    draw::{Around, Deck},
    geometry::{Frame, custom, needs_winding, preset},
    paint::{ends, line},
};
use crate::{
    geometry::{self as outlines, stroke},
    id::Id,
    node::*,
    render::shown,
};
use kurbo::{Affine, BezPath, Rect};
use std::sync::Arc;

impl Deck<'_> {
    /// Place and outline of the layer's own shape.
    fn outline(&self, node: &Node, frame: &Frame, path: &BezPath) -> String {
        let size = outlines::size(node);
        let smooth = node.smoothing > 0.0 && node.corners != [0.0; 4];
        let same = node.corners.iter().all(|c| *c == node.corners[0]);
        let short = size.width.min(size.height);
        let geometry = match node.kind {
            // A path without a height is not drawn by every program.
            _ if frame.area.width() < 1.0 || frame.area.height() < 1.0 => preset("line", None),
            _ if frame.is_skewed() => custom(&(frame.local * path.clone()), frame.area.size()),
            Kind::Ellipse if !matches!(node.shape, Shape::Arc(a) if a != [0.0; 3] && (a[1] - a[0]).abs() < std::f32::consts::TAU - 0.001 || a[2] > 0.0) => preset("ellipse", None),
            _ if outlines::is_box(node) && node.corners == [0.0; 4] => preset("rect", None),
            _ if outlines::is_box(node) && same && !smooth && short > 0.0 => {
                let adj = (f64::from(node.corners[0]).min(short / 2.0) / short * 100_000.0).round() as i64;
                preset("roundRect", Some(adj))
            }
            _ => custom(&(frame.local * path.clone()), frame.area.size()),
        };
        frame.xfrm("a:xfrm") + &geometry
    }

    /// Fills and strokes of a layer, without what is inside.
    pub(super) fn own(&mut self, id: Id, node: &Arc<Node>, world: Affine, alpha: f32, clip: Option<Rect>) -> Result<String, String> {
        let areas = self.scene.areas(self.doc, id);
        let size = outlines::size(node);
        let unit = world.determinant().abs().sqrt();
        let mut frame = Frame::new(world, size);
        if let Some(clip) = clip.filter(|_| node.kind == Kind::Rectangle && frame.turn == 0.0 && !frame.flip) {
            let cut = frame.area.intersect(clip);
            if !clip.contains_rect(frame.area) && node.corners == [0.0; 4] {
                frame = Frame::upright(cut);
            }
        }
        let effects = self.effects(node, alpha, unit);
        let fills: Vec<Paint> = shown(&node.fills).cloned().collect();
        let centered = node.stroke.align == StrokeAlign::Center || node.kind == Kind::Line;
        let strokes: Vec<Paint> = shown(&node.strokes).cloned().collect();
        let native = strokes.len() == 1 && node.stroke.sides.is_none() && node.stroke.weight > 0.0 && !frame.is_skewed();
        let ink = if native { self.fill(&strokes[0], alpha, size, unit).filter(|f| !f.contains("blipFill")) } else { None };
        let edges = outlines::edges(node, &areas);
        let styles = edges.first().map_or([0; 2], |e| e.ends);
        let ln = ink.as_ref().filter(|_| centered).map(|fill| line(node, fill, ends(node, styles), unit));
        let mut out = String::new();
        let mut lined = false;
        for area in areas.iter() {
            let odd = !area.even_odd && needs_winding(&area.path);
            for (at, paint) in fills.iter().enumerate() {
                let fill = self.fill(paint, alpha, size, unit).filter(|_| !odd).or_else(|| self.sampled(paint, alpha, size));
                let Some(fill) = fill else {
                    // The winding rule cannot be kept, so the whole layer becomes a picture.
                    let around = Around { world: world * node.transform.affine().inverse(), alpha: 1.0, clip, depth: 0 };
                    return self.picture(id, node, around);
                };
                let top = at + 1 == fills.len() && areas.len() == 1;
                let own_line = ln.as_deref().filter(|_| top);
                lined |= own_line.is_some();
                let look = self.outline(node, &frame, &area.path) + &fill + own_line.unwrap_or("<a:ln><a:noFill/></a:ln>");
                let look = look + if at == 0 { &effects } else { "" };
                out += &self.sp(&node.name, &look)?;
            }
        }
        if !strokes.is_empty() && !lined {
            let shadow = if out.is_empty() { effects.as_str() } else { "" };
            out += &self.stroked(node, &frame, &edges, &areas, ink.as_deref(), ln, shadow, alpha, unit)?;
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    fn stroked(&mut self, node: &Node, frame: &Frame, edges: &[outlines::Edge], areas: &[outlines::Area], ink: Option<&str>, ln: Option<String>, shadow: &str, alpha: f32, unit: f64) -> Result<String, String> {
        let size = outlines::size(node);
        if let Some(ln) = ln {
            let path: BezPath = edges.iter().flat_map(|e| e.path.elements().iter().copied()).collect();
            let is_shape = outlines::is_box(node) || node.kind == Kind::Ellipse;
            let path = areas.first().filter(|_| is_shape).map_or(path, |a| a.path.clone());
            let look = self.outline(node, frame, &path) + "<a:noFill/>";
            return self.sp(&node.name, &(look + &ln + shadow));
        }
        let round = node.kind == Kind::Ellipse && matches!(node.shape, Shape::Box);
        if let Some(ink) = ink.filter(|_| round || outlines::is_box(node) && node.smoothing == 0.0) {
            // Half the width inwards or outwards turns it into a centered line.
            let half = f64::from(node.stroke.weight) / 2.0;
            let by = if node.stroke.align == StrokeAlign::Inside { -half } else { half };
            let (w, h) = ((size.width + by * 2.0).max(0.0), (size.height + by * 2.0).max(0.0));
            let mut moved = node.clone();
            moved.size = [w as f32, h as f32];
            moved.corners = node.corners.map(|r| if r > 0.0 { (f64::from(r) + by).max(0.0) as f32 } else { 0.0 });
            let [a, b, c, d, ..] = frame.local.as_coeffs();
            let (dx, dy) = (by * a.hypot(b), by * c.hypot(d));
            let inner = Frame { area: frame.area.inflate(dx, dy), turn: frame.turn, flip: frame.flip, local: frame.local };
            let look = self.outline(&moved, &inner, &BezPath::new()) + "<a:noFill/>" + &line(node, ink, [Cap::None; 2], unit) + shadow;
            return self.sp(&node.name, &look);
        }
        let path = stroke::outline(&stroke::bands(node, areas, edges))?;
        if path.elements().is_empty() {
            return Ok(String::new());
        }
        let strokes: Vec<Paint> = shown(&node.strokes).cloned().collect();
        let placed = frame.local * path.clone();
        let geometry = frame.xfrm("a:xfrm") + &custom(&placed, frame.area.size());
        let mut out = String::new();
        for paint in &strokes {
            let fill = self.fill(paint, alpha, size, unit).or_else(|| self.sampled(paint, alpha, size));
            if let Some(fill) = fill {
                let shadow = if out.is_empty() { shadow } else { "" };
                out += &self.sp(&node.name, &(geometry.clone() + &fill + "<a:ln><a:noFill/></a:ln>" + shadow))?;
            }
        }
        Ok(out)
    }
}
