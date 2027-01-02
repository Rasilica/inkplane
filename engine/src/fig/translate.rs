//! Taking a record from one document to another: what its numbers and ids refer to changes.

use crate::id::Id;
use crate::{
    blobs::Blobs,
    fields::{read_ref, write_ref},
    kiwi::{Fields, Value},
    node::VarRef,
};

/// What the references of a record become.
pub(crate) trait Translate {
    /// Take out clipboard attachments before the remaining blobs are renumbered.
    fn prepare(&mut self, _record: &mut Fields, _blobs: &Blobs) {}

    /// A reference to a layer, style or variable.
    fn node(&mut self, id: Id) -> Id {
        id
    }

    /// A step on the way to a layer inside an instance.
    fn step(&mut self, id: Id) -> Id {
        id
    }

    fn blob(&mut self, at: u32) -> u32 {
        at
    }

    fn picture(&mut self, _hash: &[u8]) {}

    /// What replaces a reference to a style or variable, which may name it by key.
    fn target(&mut self, _to: &VarRef) -> Option<VarRef> {
        None
    }

    /// The record with its references settled, and the blobs it goes to.
    fn finish(&mut self, _record: &mut Fields, _blobs: &mut Blobs) {}
}

/// Keeps every reference.
pub(crate) struct Same;

impl Translate for Same {}

/// Ids of things that only exist within a record, or that say where it came from.
const NAMES: [&str; 17] = [
    "id", "defID", "defId", "propDefId", "parentPropDefId", "modeID", "variableModeID", "targetVariableModeID", "parentModeId",
    "publishID", "overrideKey", "gridRowAnchor", "gridColumnAnchor", "rowId", "colId", "timelineDefId", "interactionID",
];

pub(crate) fn translate(value: &mut Value, to: &mut impl Translate) {
    walk(value, "", false, to);
}

fn walk(value: &mut Value, key: &str, in_path: bool, to: &mut impl Translate) {
    let is_reference = matches!(value, Value::Object(fields) if fields.len() == 1);
    if let Some(new) = read_ref(value).filter(|_| is_reference).and_then(|old| to.target(&old)) {
        *value = write_ref(&new);
        return;
    }
    match value {
        Value::Array(list) => list.iter_mut().for_each(|v| walk(v, key, in_path, to)),
        Value::Object(fields) => {
            if let (Some(Value::Uint(session)), Some(Value::Uint(local)), 2) = (fields.get("sessionID"), fields.get("localID"), fields.len()) {
                let id = Id::new(*session, *local);
                let new = match in_path {
                    true => to.step(id),
                    false if NAMES.contains(&key) => id,
                    false => to.node(id),
                };
                fields.insert("sessionID", Value::Uint(new.session));
                fields.insert("localID", Value::Uint(new.local));
                return;
            }
            let in_path = in_path || key == "guidPath";
            for (key, inner) in fields.iter_mut() {
                match inner {
                    Value::Uint(at) if key.ends_with("Blob") => *at = to.blob(*at),
                    Value::Bytes(hash) if key == "hash" => to.picture(hash),
                    other => walk(other, key, in_path, to),
                }
            }
        }
        _ => {}
    }
}
