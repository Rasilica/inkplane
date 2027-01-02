//! Places new layers by their distance to the sides of the layer around them.

use super::value::*;
use crate::{doc::Result, edit::Tx, id::Id, node::*};
use serde_json::Value;

/// Distances to the top, right, bottom and left, and how much of its own size the layer moves by.
pub struct Inset {
    id: Id,
    sides: [Option<Side>; 4],
    shift: [f64; 2],
}

#[derive(Clone, Copy)]
enum Side {
    Pixels(f64),
    /// Part of the size of the layer around.
    Share(f64),
}

impl Side {
    fn read(value: &Value) -> Result<Option<Self>> {
        Ok(match value {
            Value::Null => None,
            Value::Object(map) => Some(Self::Share(f64::from(number(map.get("share").unwrap_or(&Value::Null), "share")?))),
            other => Some(Self::Pixels(f64::from(number(other, "inset")?))),
        })
    }

    fn over(self, size: f64) -> f64 {
        match self {
            Self::Pixels(pixels) => pixels,
            Self::Share(share) => share * size,
        }
    }
}

/// What `inset` and `shift` of a new layer say, when it has them. It leaves the flow around it at once.
pub fn take(tx: &mut Tx, given: &Object, id: Id) -> Result<Option<Inset>> {
    let Some(inset) = given.get("inset") else {
        return if given.contains_key("shift") { Err("`shift` needs `inset`".into()) } else { Ok(None) };
    };
    let all = list(inset, "inset")?;
    let [top, right, bottom, left] = all else { return Err("`inset` has four values: top, right, bottom and left".into()) };
    let sides = [Side::read(top)?, Side::read(right)?, Side::read(bottom)?, Side::read(left)?];
    let shift = match given.get("shift") {
        None => [0.0; 2],
        Some(shift) => match list(shift, "shift")? {
            [x, y] => [f64::from(number(x, "shift")?), f64::from(number(y, "shift")?)],
            _ => return Err("`shift` has two values".into()),
        },
    };
    let parent = tx.doc.need(id)?.parent;
    if tx.node(parent)?.stack.is_some() {
        tx.update(id, |n| n.item_mut().absolute = true)?;
    }
    Ok(Some(Inset { id, sides, shift }))
}

/// Move and size the layers once the ones around them have their sizes. Outer layers come first.
pub fn apply(tx: &mut Tx, insets: &[Inset]) -> Result<()> {
    for Inset { id, sides: [top, right, bottom, left], shift } in insets {
        // What lies around may have been sized by the inset before.
        tx.settle()?;
        // An empty group takes itself and what it held away.
        let Some(node) = tx.doc.get(*id).cloned() else { continue };
        let around = tx.node(node.parent)?;
        let sides = [(left, right), (top, bottom)];
        let mut size = node.size;
        for (axis, (start, end)) in sides.into_iter().enumerate() {
            if let (Some(start), Some(end)) = (start, end) {
                let whole = f64::from(around.size[axis]);
                size[axis] = (whole - start.over(whole) - end.over(whole)).max(0.0) as f32;
            }
        }
        if size != node.size {
            tx.resize(*id, size)?;
        }
        let mut at = [node.transform.x(), node.transform.y()];
        let mut rules = node.constraints;
        for (axis, (start, end)) in sides.into_iter().enumerate() {
            let (whole, own) = (f64::from(around.size[axis]), f64::from(size[axis]));
            (at[axis], rules[axis]) = match (start, end) {
                (Some(start), Some(_)) => (start.over(whole), Constraint::Stretch),
                (Some(Side::Share(0.5)), None) if shift[axis] == -0.5 => (whole / 2.0, Constraint::Center),
                (Some(start), None) => (start.over(whole), Constraint::Min),
                (None, Some(end)) => (whole - end.over(whole) - own, Constraint::Max),
                (None, None) => (at[axis], rules[axis]),
            };
            at[axis] += shift[axis] * own;
        }
        tx.update(*id, |n| {
            n.transform = n.transform.moved_to(at[0], at[1]);
            n.constraints = rules;
        })?;
    }
    Ok(())
}
