//! Moving, resizing, turning and drawing layers with the pointer. A drag starts from the state
//! it began with on every move, and becomes one step when it ends.

use super::{Desk, area, board::Join, place, point};
use crate::{
    api::{Args, Object, boards, create_layer, number, object, show_box},
    doc::Result,
    edit::{Tx, copies_as_instance},
    id::Id,
    node::*,
    pick::{Snap, Snapper},
};
use kurbo::{Affine, Point, Rect, Vec2};
use serde_json::{Value, json};

/// Distance on the screen within which edges attract each other.
const REACH: f64 = 6.0;
/// Step of an angle while Shift is held.
const TURN: f64 = 15.0;
/// Size of a shape made with a click instead of a drag.
const CLICKED: f64 = 100.0;
/// Smallest side of a note.
const NOTE: f64 = 40.0;

pub(super) enum Mode {
    Move { copy: bool },
    /// The corner or side held, as -1, 0 or 1 on each axis.
    Resize { hold: [f64; 2], whole: bool },
    Rotate,
    Create { given: Object, made: Option<Id> },
    Join(Join),
}

/// A layer as it was when the drag began.
struct Was {
    id: Id,
    parent: Id,
    world: Affine,
    size: [f64; 2],
}

pub struct Drag {
    mode: Mode,
    start: Point,
    /// Box around everything dragged, in page coordinates.
    around: Rect,
    layers: Vec<Was>,
    snapper: Snapper,
    /// Page units for one pixel.
    unit: f64,
    moved: bool,
}

/// What the keyboard and the pointer say at one moment.
#[derive(Clone, Copy)]
pub(super) struct Hand {
    pub at: Point,
    /// Shift: keep proportions, or one direction.
    pub even: bool,
    /// Alt: from the center.
    centered: bool,
    /// Command: without snapping, and stay in the same parent.
    pub free: bool,
}

impl Desk {
    /// Take hold of the selection, or start drawing. `kind` is MOVE, COPY, RESIZE, SCALE, ROTATE,
    /// CREATE, CONNECT for a new line or END for an end of the selected one.
    pub(super) fn drag_start(&mut self, args: Args) -> Result<Value> {
        let mut start = point(args, "at")?;
        let zoom = args.maybe_number("zoom")?.map_or(1.0, f64::from).max(1e-6);
        let kind = args.text("kind")?;
        let mode = match kind {
            "MOVE" | "COPY" => Mode::Move { copy: kind == "COPY" },
            "RESIZE" | "SCALE" => {
                let hold = point(args, "hold")?;
                Mode::Resize { hold: [hold.x.signum() * f64::from(u8::from(hold.x != 0.0)), hold.y.signum() * f64::from(u8::from(hold.y != 0.0))], whole: kind == "SCALE" }
            }
            "ROTATE" => Mode::Rotate,
            "CREATE" => Mode::Create { given: object(args.need("set"), "set")?.clone(), made: None },
            "CONNECT" => Mode::Join(self.new_line(args, start, 1.0 / zoom)?),
            "END" => Mode::Join(self.hold_end(point(args, "hold")?.x < 0.0)?),
            other => return Err(format!("a drag cannot be `{other}`")),
        };
        if matches!(mode, Mode::Create { .. }) {
            start = start.round();
        }
        let page = self.session.page;
        let selection = if matches!(mode, Mode::Create { .. } | Mode::Join(_)) { Vec::new() } else { self.session.selection.clone() };
        let layers = self.grab(&selection)?;
        let ids: Vec<Id> = layers.iter().map(|l| l.id).collect();
        let ed = &mut self.session.ed;
        let around = ids.iter().map(|id| ed.scene.bounds(&ed.doc, *id)).reduce(|a, b| a.union(b)).unwrap_or(Rect::from_points(start, start));
        let snapper = Snapper::new(ed, page, &ids, area(args, "view")?, [args.flag("guides")?, args.flag("grids")?]);
        self.session.begin_gesture();
        self.drag = Some(Drag { mode, start, around, layers, snapper, unit: 1.0 / zoom, moved: false });
        Ok(Value::Null)
    }

    /// The dragged layers are seen somewhere else than they are in the document.
    pub(super) fn drag_from_seen(&mut self) {
        let Some(drag) = &mut self.drag else { return };
        let ed = &mut self.session.ed;
        let seen = drag.layers.iter().map(|l| ed.scene.bounds(&ed.doc, l.id)).reduce(|a, b| a.union(b));
        let Some(seen) = seen.filter(|seen| *seen != drag.around) else { return };
        // What is drawn to edges would stand beside them, and a turn is around what is seen.
        drag.unit = 0.0;
        if matches!(drag.mode, Mode::Rotate) {
            drag.around = seen;
        }
    }

    /// The selected layers without those inside another selected one.
    fn grab(&mut self, selection: &[Id]) -> Result<Vec<Was>> {
        let ed = &mut self.session.ed;
        let mut out = Vec::with_capacity(selection.len());
        let chosen: rustc_hash::FxHashSet<Id> = selection.iter().copied().collect();
        for id in selection {
            let Some(node) = ed.scene.node(&ed.doc, *id) else { continue };
            if node.locked {
                continue;
            }
            let mut up = ed.scene.parent(&ed.doc, *id);
            while let Some(parent) = up.filter(|p| !chosen.contains(p)) {
                up = ed.scene.parent(&ed.doc, parent);
            }
            if up.is_none() {
                out.push(Was { id: *id, parent: node.parent, world: ed.scene.world(&ed.doc, *id), size: node.size.map(f64::from) });
            }
        }
        if !selection.is_empty() && out.is_empty() {
            return Err("the selected layers are locked".into());
        }
        Ok(out)
    }

    /// Follow the pointer. Returns the lines to show and the frame that would take the layers.
    pub(super) fn drag_to(&mut self, args: Args) -> Result<Value> {
        let hand = Hand { at: point(args, "at")?, even: args.flag("even")?, centered: args.flag("centered")?, free: args.flag("free")? };
        let mut drag = self.drag.take().ok_or("nothing is being dragged")?;
        drag.moved = true;
        let done = match &mut drag.mode {
            Mode::Move { copy } => { let copy = *copy; self.move_to(&drag, hand, copy) }
            Mode::Resize { hold, whole } => { let (hold, whole) = (*hold, *whole); self.resize_to(&drag, hand, hold, whole) }
            Mode::Rotate => self.rotate_to(&drag, hand),
            Mode::Create { .. } => self.draw_to(&mut drag, hand),
            Mode::Join(join) => self.join_to(join, hand, drag.unit),
        };
        self.drag = Some(drag);
        done
    }

    /// Let go. Without `keep` everything is as it was before.
    pub(super) fn drag_end(&mut self, args: Args) -> Result<Value> {
        let mut drag = self.drag.take().ok_or("nothing is being dragged")?;
        let keep = args.flag("keep")?;
        if keep && !drag.moved && matches!(drag.mode, Mode::Create { .. }) {
            self.click(&mut drag)?;
        }
        let made = drag.mode.made();
        let keep = keep && !(made.is_none() && matches!(drag.mode, Mode::Join(_)));
        if let Some(id) = made.filter(|_| keep && drag.moved) {
            self.enclose(id)?;
        }
        // A new text stays open: what is typed next belongs to the same step.
        if !(keep && args.flag("open")?) {
            self.session.end_gesture(keep && (drag.moved || made.is_some()));
        }
        if let Some(id) = made.filter(|_| keep) {
            self.session.selection = vec![id];
        }
        Ok(json!({"moved": drag.moved, "id": made.filter(|_| keep).map(|id| id.to_string())}))
    }

    // ── Moving ────────────────────────────────────────────────────────────

    fn move_to(&mut self, drag: &Drag, hand: Hand, copy: bool) -> Result<Value> {
        let mut by = hand.at - drag.start;
        if hand.even {
            if by.x.abs() < by.y.abs() { by.x = 0.0 } else { by.y = 0.0 }
        }
        by = Vec2::new(to_whole(drag.around.x0, by.x), to_whole(drag.around.y0, by.y));
        // Look where the layers go as if they were not there.
        self.session.begin_again();
        let ids: Vec<Id> = drag.layers.iter().map(|l| l.id).collect();
        let home = drag.layers.first().map(|l| l.parent).ok_or("nothing is selected")?;
        let mixed = drag.layers.iter().any(|l| l.parent != home);
        let page = self.session.page;
        let target = if hand.free { home } else { self.frame_at(hand.at, &ids) };
        let ed = &mut self.session.ed;
        // A group moves its layers around without letting them go.
        let mut own = home;
        while ed.doc.get(own).is_some_and(|n| matches!(n.kind, Kind::Group | Kind::Boolean)) {
            own = ed.doc.get(own).map_or(page, |n| n.parent);
        }
        let stays = hand.free || (own == target && !mixed);
        let flows = !(hand.free && mixed) && ed.doc.get(target).is_some_and(|n| n.stack.is_some())
            && !(stays && drag.layers.iter().all(|l| ed.doc.get(l.id).is_some_and(|n| n.item.absolute)));
        let under = if flows { place::slot(ed, target, hand.at, if copy { &[] } else { &ids }) } else { None };
        let mut snap = Snap::default();
        if !flows && !hand.free {
            snap = drag.snapper.snap(drag.around + by, REACH * drag.unit, [true; 4]);
            by += Vec2::from((snap.by[0], snap.by[1]));
        }
        let made = self.session.amend(if copy { "duplicate_node" } else { "move_node" }, |tx| {
            let mut moving = ids;
            if copy {
                for id in &mut moving {
                    let parent = tx.scene.parent(tx.doc, *id).ok_or("the layer has no parent")?;
                    let above = tx.doc.children(parent).iter().position(|c| c == id).map_or(usize::MAX, |at| at + 1);
                    *id = if copies_as_instance(tx.doc, *id, if hand.free { parent } else { target }) {
                        let transform = tx.doc.need(*id)?.transform;
                        tx.instance_at(*id, parent, Some(above), transform)?
                    } else {
                        tx.duplicate(*id, parent, above)?
                    };
                }
            }
            if flows || !stays {
                moving = tx.tops(&moving)?;
            }
            tx.nudge(&moving, [by.x, by.y])?;
            if flows || !stays {
                tx.put(&moving, target, under)?;
            }
            Ok(moving)
        })?;
        self.session.selection = made;
        Ok(self.shown(snap, Some(target).filter(|t| *t != page)))
    }

    /// Lines and the box of the frame that takes the layers.
    fn shown(&mut self, snap: Snap, target: Option<Id>) -> Value {
        let lines: Vec<Value> =
            snap.lines.iter().map(|l| json!({"vertical": l.vertical, "at": l.at, "from": l.from, "to": l.to, "gap": l.gap})).collect();
        let ed = &mut self.session.ed;
        json!({"lines": lines, "target": target.map(|id| show_box(ed.scene.bounds(&ed.doc, id)))})
    }

    // ── Resizing ──────────────────────────────────────────────────────────

    fn resize_to(&mut self, drag: &Drag, mut hand: Hand, hold: [f64; 2], whole: bool) -> Result<Value> {
        self.session.begin_again();
        let single = if let [one] = &drag.layers[..] { Some(one) } else { None };
        if let Some(line) = single
            && self.session.ed.node_kind(line.id) == Some(Kind::Line)
        {
            return self.stretch(line, hand, hold[0] < 0.0);
        }
        let turned = single.is_some_and(|l| !crate::scene::keeps_axes(l.world));
        let mut snap = Snap::default();
        if !hand.free && !turned {
            let edges = [hold[0] < 0.0, hold[0] > 0.0, hold[1] < 0.0, hold[1] > 0.0];
            // The held side stands where the pointer took it, not under the pointer.
            let side = |hold: f64, low: f64, high: f64| if hold < 0.0 { low } else { high };
            let by = hand.at - drag.start;
            hand.at.x = drag.start.x + to_whole(side(hold[0], drag.around.x0, drag.around.x1), by.x);
            hand.at.y = drag.start.y + to_whole(side(hold[1], drag.around.y0, drag.around.y1), by.y);
            snap = drag.snapper.snap(pulled(drag.around, hold, hand.at - drag.start, hand, whole), REACH * drag.unit, edges);
            hand.at += Vec2::from((snap.by[0], snap.by[1]));
        }
        // One layer is resized the way it is turned, several along the axes of the page.
        let (frame, area) = match single {
            Some(l) => (l.world, Rect::new(0.0, 0.0, l.size[0], l.size[1])),
            None => (Affine::IDENTITY, drag.around),
        };
        if frame.determinant().abs() < 1e-12 {
            return Err("the layer has no size".into());
        }
        let back = frame.inverse();
        let by = back * hand.at - back * drag.start;
        let ratio = hand.even || whole || single.is_some_and(|l| self.session.ed.locks_ratio(l.id));
        let next = pulled(area, hold, by, Hand { even: ratio, ..hand }, whole);
        let grow = [ratio_of(next.width(), area.width()), ratio_of(next.height(), area.height())];
        let map = Affine::translate(next.origin().to_vec2()) * Affine::scale_non_uniform(grow[0], grow[1]) * Affine::translate(-area.origin().to_vec2());
        self.session.amend(if whole { "scale" } else { "update_node" }, |tx| {
            for layer in &drag.layers {
                let within = back * layer.world;
                fit(tx, layer, frame * map * within, grow, whole)?;
            }
            Ok(())
        })?;
        Ok(self.shown(snap, None))
    }

    /// Move one end of a line.
    fn stretch(&mut self, line: &Was, hand: Hand, from_start: bool) -> Result<Value> {
        let ends = [line.world * Point::ZERO, line.world * Point::new(line.size[0], 0.0)];
        let fixed = ends[usize::from(from_start)];
        let mut to = hand.at - fixed;
        if hand.even {
            to = Vec2::from_angle((to.atan2() / 45f64.to_radians()).round() * 45f64.to_radians()) * to.hypot();
        }
        let (origin, angle) = if from_start { (fixed + to, (-to).atan2()) } else { (fixed, to.atan2()) };
        self.session.amend("update_node", |tx| {
            tx.resize(line.id, [to.hypot() as f32, 0.0])?;
            let world = Affine::translate(origin.to_vec2()) * Affine::rotate(angle);
            stand(tx, line.id, world)
        })?;
        Ok(self.shown(Snap::default(), None))
    }

    fn rotate_to(&mut self, drag: &Drag, hand: Hand) -> Result<Value> {
        let center = drag.around.center();
        let mut by = ((hand.at - center).atan2() - (drag.start - center).atan2()).to_degrees();
        if hand.even {
            let own = if let [one] = &drag.layers[..] { Matrix::from_affine(one.world).rotation() } else { 0.0 };
            by = ((own + by) / TURN).round() * TURN - own;
        }
        let ids: Vec<Id> = drag.layers.iter().map(|l| l.id).collect();
        self.session.amend("rotate", |tx| tx.rotate(&ids, by))?;
        Ok(json!({"lines": [], "angle": by}))
    }

    // ── Drawing ───────────────────────────────────────────────────────────

    fn draw_to(&mut self, drag: &mut Drag, hand: Hand) -> Result<Value> {
        let Mode::Create { given, made } = &mut drag.mode else { return Err("nothing is being drawn".into()) };
        let mut at = hand.at.round();
        let mut snap = Snap::default();
        let is_line = given.get("type").and_then(Value::as_str).is_some_and(|t| t == "LINE" || t == "ARROW");
        if !hand.free && !is_line {
            let corner = Rect::from_points(at, at);
            snap = drag.snapper.snap(corner, REACH * drag.unit, [true, false, true, false]);
            at += Vec2::from((snap.by[0], snap.by[1]));
        }
        let id = match *made {
            Some(id) => id,
            None => {
                let id = self.make(given.clone(), drag.start)?;
                *made = Some(id);
                id
            }
        };
        let start = drag.start;
        let least = if given.get("type").and_then(Value::as_str).is_some_and(is_note) { NOTE } else { 1.0 };
        self.session.extend("create_node", |tx| {
            if is_line {
                let mut to = at - start;
                if hand.even {
                    to = Vec2::from_angle((to.atan2() / 45f64.to_radians()).round() * 45f64.to_radians()) * to.hypot();
                }
                tx.resize(id, [to.hypot() as f32, 0.0])?;
                return stand(tx, id, Affine::translate(start.to_vec2()) * Affine::rotate(to.atan2()));
            }
            let mut to = at - start;
            if hand.even {
                let side = to.x.abs().max(to.y.abs());
                to = Vec2::new(side.copysign(to.x), side.copysign(to.y));
            }
            let from = if hand.centered { start - to } else { start };
            let area = Rect::from_points(from, start + to);
            tx.resize(id, [area.width().max(least) as f32, area.height().max(least) as f32])?;
            stand(tx, id, Affine::translate(area.origin().to_vec2()))
        })?;
        Ok(self.shown(snap, None))
    }

    /// Make the layer in the frame under the pointer.
    fn make(&mut self, mut given: Object, at: Point) -> Result<Id> {
        let parent = self.frame_at(at, &[]);
        let under = place::slot(&mut self.session.ed, parent, at, &[]);
        let kind = given.get("type").and_then(Value::as_str).unwrap_or("").to_owned();
        if kind != "TEXT" && !is_note(&kind) {
            given.entry("width").or_insert(1.into());
        }
        self.session.amend("create_node", |tx| {
            let id = match &*kind {
                "STICKY" => boards::sticky(tx, Args(&given), parent)?,
                "SHAPE" => boards::shape(tx, Args(&given), parent)?,
                _ => create_layer(tx, &given, parent)?,
            };
            if under.is_some() {
                tx.put(&[id], parent, under)?;
            }
            stand(tx, id, Affine::translate(at.to_vec2()))?;
            Ok(id)
        })
    }

    /// Make a vector from points on the page, inside the frame under the first one.
    pub(super) fn draw_path(&mut self, args: Args) -> Result<Value> {
        let mut net = args.need("vectorNetwork").clone();
        let points = net.get_mut("vertices").and_then(Value::as_array_mut).ok_or("a path needs points")?;
        let read = |v: &Value| Ok::<_, String>(Point::new(number(&v["x"], "x")?.into(), number(&v["y"], "y")?.into()));
        let first = read(points.first().ok_or("a path needs points")?)?;
        let parent = self.frame_at(first, &[]);
        let back = self.world(parent).inverse();
        for v in points {
            let at = back * read(v)?;
            (v["x"], v["y"]) = (at.x.into(), at.y.into());
        }
        let [a, b, c, d, _, _] = back.as_coeffs();
        let turn = Affine::new([a, b, c, d, 0.0, 0.0]);
        for segment in net.get_mut("segments").and_then(Value::as_array_mut).into_iter().flatten() {
            for key in ["tangentStart", "tangentEnd"] {
                if let Some([x, y]) = segment.get(key).and_then(Value::as_array).map(Vec::as_slice) {
                    let by = turn * Point::new(number(x, key)?.into(), number(y, key)?.into());
                    segment[key] = json!([by.x, by.y]);
                }
            }
        }
        let mut given = args.object("set")?.clone();
        given.insert("type".into(), "VECTOR".into());
        given.insert("vectorNetwork".into(), net);
        let id = self.session.extend("create_node", |tx| create_layer(tx, &given, parent))?;
        self.session.selection = vec![id];
        Ok(json!({"id": id.to_string()}))
    }

    /// A click with a drawing tool makes a shape of a usual size around the point.
    fn click(&mut self, drag: &mut Drag) -> Result<()> {
        let Mode::Create { given, made } = &mut drag.mode else { return Ok(()) };
        let kind = given.get("type").and_then(Value::as_str).unwrap_or("").to_owned();
        let id = self.make(given.clone(), drag.start)?;
        *made = Some(id);
        if kind == "TEXT" {
            return Ok(());
        }
        if is_note(&kind) {
            // It keeps its size, with its middle where the click was.
            return self.session.extend("create_node", |tx| {
                let size = tx.doc.need(id)?.size.map(f64::from);
                tx.nudge(&[id], [-size[0] / 2.0, -size[1] / 2.0])
            });
        }
        let flat = kind == "LINE" || kind == "ARROW";
        self.session.extend("create_node", |tx| tx.resize(id, [CLICKED as f32, if flat { 0.0 } else { CLICKED as f32 }]))
    }

    /// A frame drawn around layers takes them in.
    fn enclose(&mut self, id: Id) -> Result<()> {
        let ed = &mut self.session.ed;
        let Some(node) = ed.doc.get(id).cloned().filter(|n| matches!(n.kind, Kind::Frame | Kind::Section)) else { return Ok(()) };
        if ed.doc.get(node.parent).is_some_and(|p| p.stack.is_some()) {
            return Ok(());
        }
        let around = ed.scene.bounds(&ed.doc, id);
        let siblings = ed.doc.children(node.parent).to_vec();
        let inside: Vec<Id> = siblings
            .into_iter()
            .filter(|c| *c != id && ed.doc.get(*c).is_some_and(|n| n.visible && !n.locked) && around.contains_rect(ed.scene.bounds(&ed.doc, *c)))
            .collect();
        if inside.is_empty() {
            return Ok(());
        }
        self.session.extend("create_node", |tx| tx.put(&inside, id, None))
    }
}

/// What `create_node` does not know, because it brings a text along.
fn is_note(kind: &str) -> bool {
    kind == "STICKY" || kind == "SHAPE"
}

/// How far to move so that `from` ends on a whole number. What does not move stays where it is.
fn to_whole(from: f64, by: f64) -> f64 {
    if by == 0.0 { 0.0 } else { (from + by).round() - from }
}

/// `area` with the held side or corner moved by `by`.
fn pulled(area: Rect, hold: [f64; 2], by: Vec2, hand: Hand, whole: bool) -> Rect {
    let mut size = [area.width() + hold[0] * by.x * factor(hand), area.height() + hold[1] * by.y * factor(hand)];
    if (hand.even || whole) && area.width() > 0.0 && area.height() > 0.0 {
        let grow = [size[0] / area.width(), size[1] / area.height()];
        let by = match hold {
            [x, 0.0] if x != 0.0 => grow[0],
            [0.0, _] => grow[1],
            _ => if grow[0].abs() > grow[1].abs() { grow[0] } else { grow[1] },
        };
        size = [area.width() * by.abs(), area.height() * by.abs()];
    }
    // Pulling a side over the other one mirrors the box, not the layer.
    let start = |axis: usize, low: f64, high: f64| {
        let span = high - low;
        let grown = size[axis];
        match hold[axis] {
            _ if hand.centered => (low + high - grown) / 2.0,
            h if h < 0.0 => high - grown,
            h if h > 0.0 => low,
            // Keeping proportions grows the other direction around its middle.
            _ => low + (span - grown) / 2.0,
        }
    };
    let (x, y) = (start(0, area.x0, area.x1), start(1, area.y0, area.y1));
    Rect::new(x, y, x + size[0], y + size[1]).abs()
}

fn factor(hand: Hand) -> f64 {
    if hand.centered { 2.0 } else { 1.0 }
}

fn ratio_of(now: f64, was: f64) -> f64 {
    if was.abs() < 1e-9 { 1.0 } else { (now / was).max(1e-6) }
}

/// Give a layer the size and place that `world` maps its old box to, without skewing it.
fn fit(tx: &mut Tx, layer: &Was, world: Affine, grow: [f64; 2], whole: bool) -> Result<()> {
    let length = |m: Affine, axis: usize| {
        let c = m.as_coeffs();
        c[axis * 2].hypot(c[axis * 2 + 1])
    };
    let by = [0, 1].map(|axis| ratio_of(length(world, axis), length(layer.world, axis)));
    let middle = world * Point::new(layer.size[0] / 2.0, layer.size[1] / 2.0);
    let size = if whole {
        let by = (grow[0] * grow[1]).sqrt();
        tx.scale(layer.id, by as f32)?;
        layer.size.map(|s| s * by)
    } else {
        let size = [layer.size[0] * by[0], layer.size[1] * by[1]];
        tx.resize(layer.id, size.map(|s| s as f32))?;
        // A text may have found its own height, so its top stays where it is.
        size
    };
    let [a, b, c, d, _, _] = layer.world.as_coeffs();
    let turn = Affine::new([a, b, c, d, 0.0, 0.0]);
    stand(tx, layer.id, Affine::translate(middle - (turn * Point::new(size[0] / 2.0, size[1] / 2.0))) * turn)
}

/// Put a layer where `world` says, whatever its parent is.
fn stand(tx: &mut Tx, id: Id, world: Affine) -> Result<()> {
    if id.is_virtual() {
        return Ok(());
    }
    let parent = tx.doc.need(id)?.parent;
    let place = tx.world(parent);
    if place.determinant().abs() < 1e-12 {
        return Err("the parent has no size".into());
    }
    tx.update(id, |n| n.transform = Matrix::from_affine(place.inverse() * world))
}
