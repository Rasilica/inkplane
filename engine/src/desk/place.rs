//! Where dropped layers go among the children of a frame.

use super::{Desk, point};
use crate::{
    api::Args,
    doc::Result,
    edit::Editor,
    id::Id,
    node::*,
};
use kurbo::Point;
use serde_json::Value;

impl Desk {
    /// Move layers into `parent`, behind the layer `under` or in front of everything.
    pub(super) fn place_nodes(&mut self, args: Args) -> Result<Value> {
        let ids = self.ids(args, "ids")?;
        let parent = self.id(args, "parent")?;
        let under = if args.get("under").is_some() { Some(self.id(args, "under")?) } else { None };
        self.session.amend("move_node", |tx| {
            let ids = tx.tops(&ids)?;
            tx.put(&ids, parent, under)
        })?;
        Ok(Value::Null)
    }

    /// Center layers that were just made on a page point, as part of the step that made them.
    /// With `into` they go in the frame there, and in its order when it has an auto layout.
    pub(super) fn drop_nodes(&mut self, args: Args) -> Result<Value> {
        let (ids, at) = (self.ids(args, "ids")?, point(args, "at")?);
        let parent = if args.flag("into")? { Some(self.frame_at(at, &ids)) } else { None };
        let ed = &mut self.session.ed;
        let under = parent.and_then(|parent| slot(ed, parent, at, &ids));
        let area = ids.iter().map(|id| ed.scene.bounds(&ed.doc, *id)).reduce(|a, b| a.union(b)).ok_or("ids is empty")?;
        let (by, made) = (at - area.center(), ed.doc.undo_depth());
        self.session.extend("move_node", |tx| {
            tx.nudge(&ids, [by.x, by.y])?;
            parent.map_or(Ok(()), |parent| tx.put(&ids, parent, under))
        })?;
        self.session.ed.doc.squash(made.saturating_sub(1));
        Ok(Value::Null)
    }
}

/// The child of an auto layout frame that something dropped at a page point goes in front of in
/// the flow, which is the one it lies under in the order.
pub fn slot(ed: &mut Editor, parent: Id, at: Point, moving: &[Id]) -> Option<Id> {
    let stack = ed.doc.get(parent)?.stack.clone()?;
    let local = ed.scene.world(&ed.doc, parent).inverse() * at;
    let along = usize::from(stack.axis == Axis::Vertical);
    let lines = stack.wrap || stack.axis == Axis::Grid;
    let (main, cross) = if along == 0 { (local.x, local.y) } else { (local.y, local.x) };
    let moving: rustc_hash::FxHashSet<Id> = moving.iter().copied().collect();
    for &id in ed.doc.children(parent) {
        let Some(node) = ed.doc.get(id).filter(|n| n.visible && !n.item.absolute && !moving.contains(&id)) else { continue };
        let area = node.transform.affine().transform_rect_bbox(node.rect());
        let (middle, start, end) =
            if along == 0 { (area.center().x, area.y0, area.y1) } else { (area.center().y, area.x0, area.x1) };
        let is_before = if lines { cross < start || (cross <= end && main < middle) } else { main < middle };
        if is_before {
            return Some(id);
        }
    }
    None
}
