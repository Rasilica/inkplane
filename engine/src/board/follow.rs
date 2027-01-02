//! Keeping boards in order after an edit: lines run between their layers, outlines fit their
//! frames.

use super::{BOARD, CONNECTOR, Connector, Side, relink, route::{self, Port, Way}, shape_of, shapes};
use crate::{
    doc::{Document, Result},
    edit::{Round, Tx, shaped},
    id::Id,
    node::*,
};
use kurbo::{Affine, BezPath, ParamCurveNearest as _, Point, Rect, Shape as _, Vec2};
use serde_json::json;
use std::sync::Arc;

/// Smaller differences come from rounding.
const NEAR: f64 = 2e-3;
/// Between a label and the ends of the line around it.
const MARGIN: f64 = 6.0;
const ROUND: f32 = 16.0;

/// A layer a line can end at, in the coordinates the line is in.
struct Target {
    outline: BezPath,
    around: Rect,
}

impl Target {
    fn port(&self, side: Side) -> Port {
        let (r, c, out) = (self.around, self.around.center(), side.out());
        let edge = c + Vec2::new(out.x * r.width() / 2.0, out.y * r.height() / 2.0);
        let at = route::enter(&self.outline, edge + out, c).unwrap_or(edge);
        Port { at, out: Some(out), around: Some(r) }
    }

    /// Where a straight line that comes from `from` meets it.
    fn meet(&self, from: Point) -> Port {
        let center = self.around.center();
        Port::free(route::enter(&self.outline, from, center).unwrap_or(center))
    }
}

impl Tx<'_> {
    /// Bring lines up to date with the layers that changed in this round.
    pub(crate) fn follow_lines(&mut self, round: &Round) -> Result<()> {
        self.drop_labels(round)?;
        if self.doc.connectors().next().is_none() {
            return Ok(());
        }
        let is_touched = |id: Id| self.doc.get(id).is_none() || round.contains_key(&id) || self.doc.ancestors(id).any(|n| round.contains_key(&n.id));
        let due = |(id, line): &(Id, &Arc<Connector>)| {
            let own = round.contains_key(id) || line.label.is_some_and(|l| self.doc.get(l).is_none() || round.contains_key(&l));
            own || line.ends.iter().flatten().any(|j| is_touched(j.node))
        };
        let mut due: Vec<(Id, Connector)> = self.doc.connectors().filter(due).map(|(id, line)| (id, Connector::clone(line))).collect();
        due.sort_unstable_by_key(|(id, _)| *id);
        due.into_iter().try_for_each(|(id, line)| self.follow(id, line, round))
    }

    /// A label goes with its line.
    fn drop_labels(&mut self, round: &Round) -> Result<()> {
        let gone = round.values().map(|e| &e.change).filter(|c| c.after.is_none()).filter_map(|c| Connector::of(c.before.as_ref()?)?.label);
        for label in gone.collect::<Vec<_>>() {
            if self.doc.get(label).is_some() {
                self.remove(label)?;
            }
        }
        Ok(())
    }

    fn follow(&mut self, id: Id, mut line: Connector, round: &Round) -> Result<()> {
        let was = line.clone();
        let node = self.doc.need(id)?.clone();
        if self.copies.made.contains(&id) {
            self.settle_copy(id, &node, &mut line)?;
        }
        let page = self.doc.page_of(id);
        line.ends = line.ends.map(|end| end.filter(|j| can_join(self.doc, Some(id), j.node) && self.doc.page_of(j.node) == page));
        line.label = line.label.filter(|l| self.doc.get(*l).is_some_and(|n| n.kind == Kind::Text));
        let Some(now) = ends_of(&node) else { return Ok(()) };
        let into = self.world(node.parent).inverse();
        let targets = line.ends.map(|end| end.map(|j| (self.target(j.node, into), j.side)));
        let [a, b] = ports(line.way, &targets, now);
        let path = route::between(line.way, &a, &b);
        if path.bounding_box().area().is_nan() || a.at.distance(b.at) < NEAR {
            return self.keep_line(id, &line, &was);
        }
        let mut shown = path.clone();
        if let Some(label) = line.label {
            shown = self.place_label(&node, label, &mut line, &path, round)?;
        }
        let mut next = shaped(Node::clone(&node), &shown, false)?;
        cap_ends(&mut next, line.caps);
        if !looks_alike(&node, &next) {
            let place = (next.transform, next.size, next.shape);
            self.write(id, false, |doc| {
                doc.update(id, |n| {
                    (n.transform, n.size, n.shape) = place;
                    let extra = n.extra_mut();
                    (extra.fill_outline, extra.stroke_outline) = (None, None);
                })
            })?;
        }
        self.keep_line(id, &line, &was)
    }

    fn keep_line(&mut self, id: Id, line: &Connector, was: &Connector) -> Result<()> {
        if line == was {
            return Ok(());
        }
        let mut next = Node::clone(self.doc.need(id)?);
        next.set_own(CONNECTOR, &line.value())?;
        self.write(id, true, |doc| doc.update(id, |n| *n = next))
    }

    /// A copy joins the copies of what the original joined, and has a label of its own.
    fn settle_copy(&mut self, id: Id, node: &Node, line: &mut Connector) -> Result<()> {
        let to = |id: Id| if self.copies.made.contains(&id) { Some(id) } else { self.copies.of.get(&id).copied() };
        let label = line.label;
        let mut next = node.clone();
        relink(&mut next, to)?;
        *line = Connector::of(&next).unwrap_or_default();
        self.copies.made.remove(&id);
        if let (None, Some(label)) = (line.label, label.filter(|l| self.doc.get(*l).is_some())) {
            let above = self.doc.children(node.parent).iter().position(|c| *c == id).map_or(usize::MAX, |i| i + 1);
            line.label = Some(self.duplicate(label, node.parent, above)?);
        }
        Ok(())
    }

    fn target(&mut self, id: Id, into: Affine) -> Target {
        let place = into * self.world(id);
        let Some(node) = self.scene.node(self.doc, id) else { return Target { outline: BezPath::new(), around: Rect::ZERO } };
        let shape = shape_of(&node).filter(|name| !shapes::is_box(name));
        let drawn = shape.and_then(|name| shapes::path(name, node.size.map(f64::from))).and_then(|d| BezPath::from_svg(&d).ok());
        let outline = drawn.unwrap_or_else(|| {
            let mut all = BezPath::new();
            self.scene.areas(self.doc, id).iter().for_each(|area| all.extend(area.path.iter()));
            if all.is_empty() { node.rect().to_path(1e-3) } else { all }
        });
        let outline = place * outline;
        Target { around: outline.bounding_box(), outline }
    }

    /// Put the label on the line, and open the line for it.
    fn place_label(&mut self, node: &Node, label: Id, line: &mut Connector, path: &BezPath, round: &Round) -> Result<BezPath> {
        let text = self.doc.need(label)?.clone();
        let size = Vec2::new(text.size[0].into(), text.size[1].into());
        let middle = text.transform.affine() * (size / 2.0).to_point();
        let is_dragged = round.get(&label).is_some_and(|e| !e.laid && matches!((&e.change.before, &e.change.after), (Some(a), Some(b)) if a.transform != b.transform && a.size == b.size));
        if is_dragged && !round.contains_key(&node.id) {
            line.label_at = nearest(path, middle);
        }
        let at = route::point_at(path, line.label_at);
        let place = Matrix::at(at.x - size.x / 2.0, at.y - size.y / 2.0);
        if text.parent != node.parent {
            let above = self.doc.children(node.parent).iter().position(|c| *c == node.id).map_or(usize::MAX, |i| i + 1);
            self.place(label, node.parent, above)?;
        }
        if at.distance(middle) > NEAR || text.parent != node.parent {
            self.write(label, true, |doc| doc.update(label, |n| n.transform = place))?;
        }
        let is_shown = text.visible && text.text().is_some_and(|t| !t.characters.trim().is_empty());
        let hole = Rect::from_center_size(at, (size.x + MARGIN * 2.0, size.y + MARGIN * 2.0));
        let ends = [path.segments().next().map(|s| kurbo::ParamCurve::start(&s)), path.segments().last().map(|s| kurbo::ParamCurve::end(&s))];
        // A line too short to open runs behind its label.
        let fits = ends.iter().flatten().all(|p| !hole.contains(*p));
        Ok(if is_shown && fits { route::cut(path, hole) } else { path.clone() })
    }

    /// Fit outlines to frames that hold a text, and let these go on growing with it.
    pub(crate) fn keep_shapes(&mut self, round: &Round) -> Result<()> {
        for change in round.values().map(|e| &e.change) {
            let Some(after) = change.after.as_ref().filter(|n| !n.extra.own.is_empty() && n.has_own(BOARD)) else { continue };
            if self.doc.get(change.id).is_none() || after.kind == Kind::Vector {
                continue;
            }
            let before = change.before.as_ref();
            let hugs = |n: &Node| n.stack.as_ref().is_some_and(|s| s.axis == Axis::Vertical && s.hug_primary);
            if before.is_some_and(|b| hugs(b) && !hugs(after) && b.size != after.size) {
                // Its new height is the least it has.
                let least = after.size[1];
                self.write(change.id, false, |doc| {
                    doc.update(change.id, |n| {
                        n.item_mut().min[1] = Some(least);
                        if let Some(stack) = n.stack.as_mut() {
                            Arc::make_mut(stack).hug_primary = true;
                        }
                    })
                })?;
            }
            let same = before.is_some_and(|b| b.size == after.size && b.own(BOARD) == after.own(BOARD) && b.fills == after.fills && b.strokes == after.strokes);
            if !same && let Some(name) = shape_of(after) {
                self.outline_shape(change.id, name)?;
            }
        }
        Ok(())
    }

    /// Give the frame of a shape the outline that `name` stands for.
    pub(super) fn outline_shape(&mut self, id: Id, name: &str) -> Result<()> {
        let frame = self.doc.need(id)?.clone();
        let is_outline = |c: &Id| self.doc.get(*c).is_some_and(|n| n.kind == Kind::Vector && n.has_own(BOARD));
        let outline = self.doc.children(id).iter().copied().find(is_outline);
        let size = frame.size.map(f64::from);
        let Some(path) = shapes::path(name, size).and_then(|d| BezPath::from_svg(&d).ok()) else {
            // The frame draws it itself.
            let Some(old) = outline.and_then(|o| self.doc.get(o).cloned()) else { return Ok(()) };
            self.remove(old.id)?;
            return self.update(id, |n| {
                if n.fills.is_empty() {
                    n.fills = old.fills.clone();
                }
                if n.strokes.is_empty() {
                    (n.strokes, n.stroke) = (old.strokes.clone(), old.stroke.clone());
                }
                n.corners = [if name == "SQUARE" { 0.0 } else { ROUND }; 4];
                if let Some(stack) = n.stack.as_mut() {
                    Arc::make_mut(stack).padding = [ROUND; 4];
                }
            });
        };
        let outline = match outline {
            Some(known) => known,
            None => {
                let mut node = Node::new(Kind::Vector, "Shape");
                (node.parent, node.locked) = (id, true);
                node.order = self.doc.order_at(id, 0, None);
                node.item_mut().absolute = true;
                node.constraints = [Constraint::Stretch; 2];
                node.set_own(BOARD, &json!({"kind": "OUTLINE"}))?;
                self.insert(node)?
            }
        };
        // Paints given to the frame are meant for what it shows.
        if !frame.fills.is_empty() || !frame.strokes.is_empty() {
            self.update(outline, |n| {
                if !frame.fills.is_empty() {
                    n.fills = frame.fills.clone();
                }
                if !frame.strokes.is_empty() {
                    (n.strokes, n.stroke) = (frame.strokes.clone(), frame.stroke.clone());
                }
            })?;
            self.update(id, |n| (n.fills, n.strokes) = (Arc::from([]), Arc::from([])))?;
        }
        let now = self.doc.need(outline)?.clone();
        let next = shaped(Node::clone(&now), &path, false)?;
        if !looks_alike(&now, &next) {
            self.write(outline, true, |doc| doc.update(outline, |n| (n.transform, n.size, n.shape) = (next.transform, next.size, next.shape)))?;
        }
        let least = frame.item.min[1].unwrap_or(frame.size[1]);
        let [top, right, bottom, left] = shapes::insets(name);
        let padding = [top as f32 * least, right as f32 * frame.size[0], bottom as f32 * least, left as f32 * frame.size[0]].map(|p| p.max(4.0).round());
        if frame.stack.as_ref().is_some_and(|s| s.padding != padding) {
            self.update(id, |n| {
                n.corners = [0.0; 4];
                if let Some(stack) = n.stack.as_mut() {
                    Arc::make_mut(stack).padding = padding;
                }
            })?;
        }
        Ok(())
    }
}

/// Both ends of a line as they are drawn, in the coordinates of its parent.
/// Whether a line can end at a layer: not at itself, what is around it or another line.
pub fn can_join(doc: &Document, line: Option<Id>, id: Id) -> bool {
    let is_layer = doc.get(id).is_some_and(|n| !matches!(n.kind, Kind::Page | Kind::Document));
    is_layer && line != Some(id) && doc.connector(id).is_none() && line.is_none_or(|line| doc.ancestors(line).all(|n| n.id != id))
}

pub fn ends_of(node: &Node) -> Option<[Point; 2]> {
    let Shape::Vector(net) = &node.shape else { return None };
    let part = |to: f32, from: f64| if from > 0.0 { f64::from(to) / from } else { 1.0 };
    let scale = Affine::scale_non_uniform(part(node.size[0], net.size.width), part(node.size[1], net.size.height));
    let place = node.transform.affine() * scale;
    Some([place * net.vertices.first()?.at, place * net.vertices.last()?.at])
}

/// Where both ends of a line are and how they leave.
fn ports(way: Way, targets: &[Option<(Target, Option<Side>)>; 2], now: [Point; 2]) -> [Port; 2] {
    let fixed = |i: usize| match &targets[i] {
        None => Some(Port::free(now[i])),
        Some((target, Some(side))) => Some(target.port(*side)),
        Some(_) => None,
    };
    let known = [fixed(0), fixed(1)];
    if way == Way::Straight {
        let aim = |i: usize| known[i].map(|p| p.at).or_else(|| targets[i].as_ref().map(|(t, _)| t.around.center())).unwrap_or(now[i]);
        return [0, 1].map(|i| known[i].unwrap_or_else(|| targets[i].as_ref().map_or(Port::free(now[i]), |(t, _)| t.meet(aim(1 - i)))));
    }
    let choices = |i: usize| -> Vec<Port> {
        match (&known[i], &targets[i]) {
            (Some(port), _) => vec![*port],
            (None, Some((target, _))) => Side::ALL.map(|side| target.port(side)).to_vec(),
            _ => Vec::new(),
        }
    };
    let (from, to) = (choices(0), choices(1));
    let pairs = from.iter().flat_map(|a| to.iter().map(move |b| [*a, *b]));
    pairs.min_by(|a, b| route::strain(&a[0], &a[1]).total_cmp(&route::strain(&b[0], &b[1]))).unwrap_or(now.map(Port::free))
}

/// Share of the length up to the point of `path` closest to `to`.
fn nearest(path: &BezPath, to: Point) -> f64 {
    use kurbo::{ParamCurve as _, ParamCurveArclen as _};
    let mut best = (f64::INFINITY, 0.0);
    let mut before = 0.0;
    for segment in path.segments() {
        let hit = segment.nearest(to, 1e-3);
        if hit.distance_sq < best.0 {
            best = (hit.distance_sq, before + segment.subsegment(0.0..hit.t).arclen(1e-3));
        }
        before += segment.arclen(1e-3);
    }
    if before > 0.0 { (best.1 / before).clamp(0.0, 1.0) } else { 0.5 }
}

fn cap_ends(node: &mut Node, caps: [Cap; 2]) {
    let Shape::Vector(net) = &mut node.shape else { return };
    let net = Arc::make_mut(net);
    // Where the line opens for its label it just ends.
    net.styles = vec![1, 2].into_iter().zip(caps).map(|(id, cap)| VectorStyle { id, cap: Some(cap), ..VectorStyle::default() }).collect();
    if let Some(first) = net.vertices.first_mut() {
        first.style = 1;
    }
    if let Some(last) = net.vertices.last_mut() {
        last.style = 2;
    }
}

/// Whether two outlines differ by no more than rounding.
fn looks_alike(a: &Node, b: &Node) -> bool {
    let (Shape::Vector(x), Shape::Vector(y)) = (&a.shape, &b.shape) else { return false };
    let near = |a: Point, b: Point| (a - b).hypot() < NEAR;
    let place = |n: &Node, at: Point| n.transform.affine() * at;
    let (points, sides) = (x.vertices.len() == y.vertices.len(), x.segments.len() == y.segments.len());
    let size = (0..2).all(|i| (a.size[i] - b.size[i]).abs() < NEAR as f32);
    points && sides && size && x.styles == y.styles
        && x.vertices.iter().zip(&y.vertices).all(|(p, q)| p.style == q.style && near(place(a, p.at), place(b, q.at)))
        && x.segments.iter().zip(&y.segments).all(|(p, q)| {
            (p.start, p.end) == (q.start, q.end) && near(p.start_handle, q.start_handle) && near(p.end_handle, q.end_handle)
        })
}
