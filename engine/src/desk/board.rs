//! Lines drawn between layers with the pointer, and writing on notes, shapes and lines.

use super::{Desk, Mode, drag::Hand};
use crate::{
    api::{Args, Object, boards, show_box},
    board::{self, Connector, Joint, Side, can_join},
    doc::Result,
    id::Id,
    pick,
};
use kurbo::{Point, Vec2};
use serde_json::{Value, json};

/// Distance on the screen within which a layer takes the end of a line, and one of its sides does.
const CATCH: f64 = 12.0;
const AT_SIDE: f64 = 14.0;
const TURN: f64 = 45.0;

/// A line of which one end follows the pointer.
pub(super) struct Join {
    /// The line as it is, or how a new one looks.
    line: std::result::Result<Id, Object>,
    end: usize,
    /// The other end.
    joint: Option<Joint>,
    at: Point,
    pub made: Option<Id>,
}

impl Desk {
    /// Begin a line at a point, or `from` a `side` of a layer.
    pub(super) fn new_line(&mut self, args: Args, at: Point, unit: f64) -> Result<Join> {
        let joint = match args.get("from") {
            Some(_) => Some(Joint { node: self.id(args, "from")?, side: args.maybe_text("side")?.and_then(Side::read) }),
            None => self.joint_at(at, None, unit),
        };
        let look = args.get("set").map_or(Ok(Object::new()), |_| args.object("set").cloned())?;
        boards::styled(Args(&look))?;
        Ok(Join { line: Err(look), end: 1, joint, at, made: None })
    }

    /// Take hold of one end of the selected line.
    pub(super) fn hold_end(&mut self, is_start: bool) -> Result<Join> {
        let [id] = self.session.selection[..] else { return Err("choose one connector".into()) };
        let doc = &self.session.ed.doc;
        let line = doc.connector(id).ok_or("the layer is not a connector")?;
        let node = doc.need(id)?;
        if node.locked {
            return Err("the selected layers are locked".into());
        }
        let (end, parent) = (usize::from(!is_start), node.parent);
        let ends = board::ends_of(node).ok_or("the connector has no ends")?;
        let joint = line.ends[1 - end];
        Ok(Join { line: Ok(id), end, joint, at: self.world(parent) * ends[1 - end], made: None })
    }

    pub(super) fn join_to(&mut self, join: &mut Join, hand: Hand, unit: f64) -> Result<Value> {
        self.session.begin_again();
        join.made = None;
        let found = if hand.free { None } else { self.joint_at(hand.at, join.line.as_ref().ok().copied(), unit) };
        if found.is_some_and(|f| join.joint.is_some_and(|j| j.node == f.node)) {
            // Both ends at one layer are no line.
            return Ok(json!({"lines": [], "target": null}));
        }
        let mut at = hand.at;
        if hand.even {
            let to = at - join.at;
            at = join.at + Vec2::from_angle((to.atan2() / TURN.to_radians()).round() * TURN.to_radians()) * to.hypot();
        }
        let page = self.session.page;
        let (end, other) = (join.end, join.at);
        join.made = Some(match &join.line {
            Ok(id) => {
                let id = *id;
                self.session.amend("update_node", |tx| boards::move_end(tx, id, end, found, at))?;
                id
            }
            Err(look) => {
                let (style, look) = boards::styled(Args(look))?;
                let line = Connector { ends: [join.joint, found], ..style };
                self.session.amend("create_connector", |tx| boards::connect(tx, line, [Some(other), Some(at)], page, look.as_object().ok_or("the look is missing")?))?
            }
        });
        let shown = found.map(|j| self.magnets(j));
        Ok(json!({"lines": [], "target": null, "join": shown}))
    }

    /// The layer that takes the end of a line at a point, and the side nearest to it.
    fn joint_at(&mut self, at: Point, line: Option<Id>, unit: f64) -> Option<Joint> {
        let page = self.session.page;
        let reach = CATCH * unit;
        for by in [(0.0, 0.0), (reach, 0.0), (-reach, 0.0), (0.0, reach), (0.0, -reach)] {
            let path = pick::path_at(&mut self.session.ed, page, at + by, 0.0);
            let doc = &self.session.ed.doc;
            let path: Vec<Id> = path.into_iter().filter(|id| !id.is_virtual() && can_join(doc, line, *id)).collect();
            let Some(node) = self.meant(&path, &[], false, false) else { continue };
            let side = Side::ALL.into_iter().find(|side| self.side_of(node, *side).distance(at) < AT_SIDE * unit);
            return Some(Joint { node, side });
        }
        None
    }

    fn side_of(&mut self, id: Id, side: Side) -> Point {
        let ed = &mut self.session.ed;
        let (area, out) = (ed.scene.bounds(&ed.doc, id), side.out());
        area.center() + Vec2::new(out.x * area.width() / 2.0, out.y * area.height() / 2.0)
    }

    fn magnets(&mut self, joint: Joint) -> Value {
        let ed = &mut self.session.ed;
        json!({"id": joint.node.to_string(), "box": show_box(ed.scene.bounds(&ed.doc, joint.node)), "side": joint.side.map(Side::name)})
    }

    /// What a line drawn from a point would begin at.
    pub(super) fn join_at(&mut self, args: Args) -> Result<Value> {
        let (at, zoom) = (super::point(args, "at")?, args.maybe_number("zoom")?.map_or(1.0, f64::from).max(1e-6));
        Ok(self.joint_at(at, None, 1.0 / zoom).map_or(Value::Null, |joint| self.magnets(joint)))
    }

    /// The text to type in for a note, shape, topic or line. A new one stays an open step.
    pub(super) fn write_on(&mut self, args: Args) -> Result<Value> {
        let id = self.id(args, "id")?;
        let doc = &self.session.ed.doc;
        let kind = board::kind_of(doc.need(id)?).ok_or("the layer has no text to write in")?;
        let known = if kind == "CONNECTOR" { doc.connector(id).and_then(|l| l.label).filter(|l| doc.get(*l).is_some()) } else { boards::text_of(doc, id) };
        let text = match known {
            Some(text) => text,
            None => {
                self.session.begin_gesture();
                self.session.amend("set_text", |tx| boards::written(tx, id)).inspect_err(|_| self.session.end_gesture(false))?
            }
        };
        Ok(json!({"text": text.to_string(), "kind": kind, "made": known.is_none()}))
    }
}

impl Mode {
    /// The layer that a finished drag has made.
    pub(super) fn made(&self) -> Option<Id> {
        match self {
            Self::Create { made, .. } => *made,
            Self::Join(join) => join.made,
            _ => None,
        }
    }
}
