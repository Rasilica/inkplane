//! Smart animate: layers with the same name in the same place of two screens turn into each
//! other; the rest fades.

use crate::{doc::Document, edit::Editor, id::Id, node::*, scene::Scene};
use kurbo::Affine;
use std::sync::Arc;

struct Pair {
    before: Id,
    after: Id,
    from: Arc<Node>,
    to: Arc<Node>,
}

/// One screen turning into another. Both editors hold their screen as it stands still.
pub struct Tween {
    /// The document before the change.
    pub before: Editor,
    pub from: Id,
    pub to: Id,
    pairs: Vec<Pair>,
    gone: Vec<(Id, Arc<Node>)>,
    new: Vec<(Id, Arc<Node>)>,
}

/// More layers than this are not compared; the screens fade into each other.
const MOST: usize = 5000;

impl Tween {
    pub fn new(mut before: Editor, from: Id, after: &mut Editor, to: Id) -> Self {
        let mut found = Found::default();
        if let (Some(a), Some(b)) = (before.scene.node(&before.doc, from), after.scene.node(&after.doc, to)) {
            found.pairs.push(Pair { before: from, after: to, from: a, to: b });
            compare(&mut before, from, after, to, &mut found);
        }
        Self { before, from, to, pairs: found.pairs, gone: found.gone, new: found.new }
    }

    /// Whether something of the old screen has to be drawn over the new one.
    pub fn has_leftovers(&self) -> bool {
        !self.gone.is_empty()
    }

    /// Pose both screens as they are at `t` from 0 to 1.
    pub fn pose(&mut self, after: &mut Editor, t: f32) {
        for pair in &self.pairs {
            let is_root = pair.after == self.to;
            let mid = between(&pair.from, &pair.to, t, is_root);
            if !self.gone.is_empty() {
                let hollow = hollow(&mid, &pair.from, is_root);
                self.before.scene.pose(&self.before.doc, pair.before, Some(hollow.into()));
            }
            after.scene.pose(&after.doc, pair.after, Some(mid.into()));
        }
        fade(&mut self.before.scene, &self.before.doc, &self.gone, 1.0 - t);
        fade(&mut after.scene, &after.doc, &self.new, t);
    }
}

#[derive(Default)]
struct Found {
    pairs: Vec<Pair>,
    gone: Vec<(Id, Arc<Node>)>,
    new: Vec<(Id, Arc<Node>)>,
}

fn compare(before: &mut Editor, from: Id, after: &mut Editor, to: Id, found: &mut Found) {
    let shown = |ed: &mut Editor, parent: Id| -> Vec<(Id, Arc<Node>)> {
        let ids = ed.scene.children(&ed.doc, parent);
        ids.into_iter().filter_map(|id| Some((id, ed.scene.node(&ed.doc, id).filter(|n| n.visible)?))).collect()
    };
    let mut old = shown(before, from);
    for (after_id, to) in shown(after, to) {
        let twin = old.iter().position(|(_, n)| n.name == to.name && alike(n.kind, to.kind));
        let Some(twin) = twin.filter(|_| found.pairs.len() < MOST) else {
            found.new.push((after_id, to));
            continue;
        };
        let (before_id, from) = old.remove(twin);
        found.pairs.push(Pair { before: before_id, after: after_id, from, to });
        compare(before, before_id, after, after_id, found);
    }
    found.gone.append(&mut old);
}

/// Whether two kinds of layers can become each other.
fn alike(a: Kind, b: Kind) -> bool {
    let holds = |k| matches!(k, Kind::Frame | Kind::Component | Kind::Instance | Kind::Group);
    a == b || (holds(a) && holds(b))
}

fn fade(scene: &mut Scene, doc: &Document, layers: &[(Id, Arc<Node>)], by: f32) {
    for (id, node) in layers {
        let node = Node { opacity: node.opacity * by, ..Node::clone(node) };
        scene.pose(doc, *id, Some(node.into()));
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn between(a: &Node, b: &Node, t: f32, is_root: bool) -> Node {
    let mut out = b.clone();
    if !is_root {
        out.transform = turn(a.transform, b.transform, t);
        out.size = [mix(a.size[0], b.size[0], t), mix(a.size[1], b.size[1], t)];
    }
    out.opacity = mix(a.opacity, b.opacity, t);
    out.corners = std::array::from_fn(|i| mix(a.corners[i], b.corners[i], t));
    out.fills = paints(&a.fills, &b.fills, t);
    out.strokes = paints(&a.strokes, &b.strokes, t);
    if a.stroke.weight != b.stroke.weight {
        let weight = if a.strokes.is_empty() { b.stroke.weight } else { mix(a.stroke.weight, b.stroke.weight, t) };
        out.stroke = Stroke { weight, ..Stroke::clone(&b.stroke) }.into();
    }
    if a.effects.len() == b.effects.len() {
        out.effects = a.effects.iter().zip(b.effects.iter()).map(|(a, b)| effect(a, b, t)).collect();
    }
    if let (Some(from), Some(to)) = (a.text(), b.text())
        && from.style.size != to.style.size
        && to.runs.is_empty()
    {
        let style = Style { size: mix(from.style.size, to.style.size, t), ..Style::clone(&to.style) };
        out.extra_mut().text = Some(TextBlock { style: style.into(), ..TextBlock::clone(to) }.into());
    }
    out
}

/// Placement between two, turning the shorter way around instead of shrinking through it.
fn turn(a: Matrix, b: Matrix, t: f32) -> Matrix {
    let (a, b, t) = (a.affine(), b.affine(), f64::from(t));
    let angle = |m: Affine| { let [x, y, ..] = m.as_coeffs(); y.atan2(x) };
    let (from, to) = (angle(a), angle(b));
    let way = (to - from + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
    let straight = |m: Affine, by: f64| (Affine::rotate(-by) * m).as_coeffs();
    let (p, q) = (straight(a, from), straight(b, to));
    let mut rest: [f64; 6] = std::array::from_fn(|i| p[i] + (q[i] - p[i]) * t);
    [rest[4], rest[5]] = [0.0, 0.0];
    let (at, end) = (a.translation(), b.translation());
    Matrix::from_affine(Affine::translate(at + (end - at) * t) * Affine::rotate(from + way * t) * Affine::new(rest))
}

fn color(a: Rgba, b: Rgba, t: f32) -> Rgba {
    Rgba(std::array::from_fn(|i| mix(a.0[i], b.0[i], t)))
}

fn paints(a: &Paints, b: &Paints, t: f32) -> Paints {
    if a == b {
        return b.clone();
    }
    let plain = |p: &Paint| p.kind == PaintKind::Solid;
    if a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| plain(a) && plain(b)) {
        return a.iter().zip(b.iter()).map(|(a, b)| Paint { color: color(a.color, b.color, t), opacity: mix(a.opacity, b.opacity, t), visible: a.visible || b.visible, ..b.clone() }).collect();
    }
    // The new ones appear over the old ones, which go once they are covered.
    let faded = |p: &Paint, by: f32| Paint { opacity: p.opacity * by, ..p.clone() };
    let old = if b.is_empty() { 1.0 - t } else { 1.0 - ((t - 0.5) * 2.0).max(0.0) };
    a.iter().map(|p| faded(p, old)).chain(b.iter().map(|p| faded(p, t))).collect()
}

fn effect(a: &Effect, b: &Effect, t: f32) -> Effect {
    if a.kind != b.kind {
        return b.clone();
    }
    Effect { color: color(a.color, b.color, t), offset: std::array::from_fn(|i| mix(a.offset[i], b.offset[i], t)), radius: mix(a.radius, b.radius, t), spread: mix(a.spread, b.spread, t), ..b.clone() }
}

/// A layer that shows nothing of itself but keeps the place of what is inside.
fn hollow(mid: &Node, from: &Node, is_root: bool) -> Node {
    let none: Paints = Arc::from([]);
    let is_leaf = !matches!(from.kind, Kind::Frame | Kind::Component | Kind::Instance | Kind::Group);
    Node { visible: from.visible && !is_leaf, transform: if is_root { from.transform } else { mid.transform }, size: mid.size, opacity: mid.opacity, fills: none.clone(), strokes: none, effects: Arc::from([]), ..from.clone() }
}
