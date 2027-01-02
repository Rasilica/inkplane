//! Finding layers by where they are: under the pointer, inside a selection box, near an edge.

mod snap;

pub use snap::{Line, Snap, Snapper};

use crate::{edit::Editor, geometry, id::Id, node::*, scene::text_limits};
use kurbo::{Affine, ParamCurveNearest, Point, Rect, Shape as _};

fn visible(paints: &Paints) -> bool {
    paints.iter().any(|p| p.visible && p.opacity > 0.0)
}

/// Layers under a point of a page, from the one directly on the page to the innermost.
/// `slack` is how far beside a line still counts, in page units.
pub fn path_at(ed: &mut Editor, page: Id, point: Point, slack: f64) -> Vec<Id> {
    let mut out = Vec::new();
    let mut inside = page;
    let mut at = point;
    while let Some((id, local)) = topmost(ed, inside, at, slack) {
        out.push(id);
        (inside, at) = (id, local);
    }
    out
}

/// The frontmost child of `parent` under a point in the coordinates of `parent`.
fn topmost(ed: &mut Editor, parent: Id, point: Point, slack: f64) -> Option<(Id, Point)> {
    let children = ed.scene.children(&ed.doc, parent);
    // A mask shows the layers above it only where it is.
    let mut masks: Vec<(usize, bool)> = Vec::new();
    for (index, id) in children.iter().enumerate() {
        let Some(node) = ed.scene.node(&ed.doc, *id).filter(|n| n.visible && n.mask.is_some()) else { continue };
        let Some(local) = into(&node, point) else { continue };
        masks.push((index, touches(ed, *id, &node, local, slack)));
    }
    for (index, id) in children.iter().enumerate().rev() {
        let Some(node) = ed.scene.node(&ed.doc, *id) else { continue };
        if !node.visible || node.locked || node.kind == Kind::Slice {
            continue;
        }
        let mask = masks.iter().rev().find(|(at, _)| *at < index);
        if mask.is_some_and(|(_, shows)| !shows) && node.mask.is_none() {
            continue;
        }
        let Some(local) = into(&node, point) else { continue };
        if !ed.scene.extent(&ed.doc, *id).ink.inflate(slack, slack).contains(local) && !node.rect().inflate(slack, slack).contains(local) {
            continue;
        }
        if touches(ed, *id, &node, local, slack) {
            return Some((*id, local));
        }
    }
    None
}

fn into(node: &Node, point: Point) -> Option<Point> {
    let affine = node.transform.affine();
    (affine.determinant().abs() > 1e-12).then(|| affine.inverse() * point)
}

fn touches(ed: &mut Editor, id: Id, node: &Node, at: Point, slack: f64) -> bool {
    let in_box = node.rect().contains(at);
    match node.kind {
        Kind::Text => {
            let Some(block) = node.text() else { return in_box };
            let size = ed.scene.texts.layout(block, text_limits(node, block)).size;
            in_box || Rect::new(0.0, 0.0, size[0].into(), size[1].into()).contains(at)
        }
        Kind::Group => topmost(ed, id, at, slack).is_some(),
        Kind::Frame | Kind::Component | Kind::Instance | Kind::Section => {
            let own = in_box && (visible(&node.fills) || visible(&node.effects_as_paint()));
            // A frame on the page can be taken anywhere inside, painted or not.
            let on_page = ed.doc.get(node.parent).is_some_and(|p| p.kind == Kind::Page);
            own || (in_box && on_page) || near_edge(node, at, slack) || ((in_box || !node.clips) && topmost(ed, id, at, slack).is_some())
        }
        _ => {
            let areas = ed.scene.areas(&ed.doc, id);
            let filled = visible(&node.fills) || !visible(&node.strokes);
            if filled && areas.iter().any(|a| a.contains(at)) {
                return true;
            }
            if !visible(&node.strokes) {
                return false;
            }
            let reach = geometry::stroke::reach(node).max(slack);
            geometry::edges(node, &areas).iter().any(|edge| {
                edge.path.segments().any(|s| s.nearest(at, 0.1).distance_sq <= reach * reach)
            })
        }
    }
}

fn near_edge(node: &Node, at: Point, slack: f64) -> bool {
    let reach = slack.max(f64::from(node.stroke.weight));
    visible(&node.strokes) && node.rect().inflate(slack, slack).contains(at) && !node.rect().inflate(-reach, -reach).contains(at)
}

impl Node {
    /// Glass and background blur can be seen, and so be clicked, without a fill.
    fn effects_as_paint(&self) -> Paints {
        let shows = |e: &Effect| e.visible && matches!(e.kind, EffectKind::Glass | EffectKind::BackgroundBlur);
        if self.effects.iter().any(shows) { [Paint::default()].into() } else { std::sync::Arc::from([]) }
    }
}

/// Layers a selection box takes: children of `within` that it touches, and frames only as a whole.
pub fn inside(ed: &mut Editor, within: Id, area: Rect) -> Vec<Id> {
    let world = ed.scene.world(&ed.doc, within);
    let mut out = Vec::new();
    gather(ed, within, world, area, &mut out);
    out
}

fn gather(ed: &mut Editor, within: Id, world: Affine, area: Rect, out: &mut Vec<Id>) {
    for id in ed.scene.children(&ed.doc, within) {
        let Some(node) = ed.scene.node(&ed.doc, id).filter(|n| n.visible && !n.locked) else { continue };
        let place = world * node.transform.affine();
        let covered = place.transform_rect_bbox(node.rect());
        if covered.intersect(area).area() <= 0.0 && !touches_line(covered, area) {
            continue;
        }
        let holds = matches!(node.kind, Kind::Frame | Kind::Section | Kind::Component) && !crate::board::is_whole(&node) && !ed.doc.children(id).is_empty();
        let whole = area.contains_rect(covered);
        if whole || !holds {
            // The corners of a turned layer or a circle may miss the box.
            let exact = whole || node.transform.is_translation() || meets(ed, id, place, area);
            if exact {
                out.push(id);
            }
        } else {
            gather(ed, id, place, area, out);
        }
    }
}

/// Lines have no area but can be selected.
fn touches_line(covered: Rect, area: Rect) -> bool {
    covered.area() == 0.0 && covered.x0 <= area.x1 && covered.x1 >= area.x0 && covered.y0 <= area.y1 && covered.y1 >= area.y0
}

fn meets(ed: &mut Editor, id: Id, place: Affine, area: Rect) -> bool {
    let areas = ed.scene.areas(&ed.doc, id);
    let corners = [(area.x0, area.y0), (area.x1, area.y0), (area.x1, area.y1), (area.x0, area.y1)].map(Point::from);
    areas.is_empty()
        || areas.iter().any(|a| {
            let path = place * a.path.clone();
            let crosses = path.segments().any(|s| {
                let bounds = s.bounding_box();
                bounds.intersect(area).area() > 0.0 || touches_line(bounds, area)
            });
            crosses || {
                let path = crate::geometry::flat(&path);
                corners.iter().any(|c| path.winding(*c) != 0)
            }
        })
}

#[cfg(test)]
mod tests;
