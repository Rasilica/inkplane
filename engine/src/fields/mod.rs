//! Translation between [`Node`](crate::node::Node) and the format's `NodeChange` fields.
//!
//! [`apply`] sets whatever fields are present, so one function reads a whole record, an instance
//! override and a remote edit. [`diff`] returns only the fields that differ, so one function
//! writes a new node, patches an old record without touching what this engine does not know,
//! and builds an override.

mod blobs;
mod grids;
mod paint;
mod parts;
mod read;
#[cfg(test)]
mod tests;
mod text;
mod write;

pub use blobs::move_blobs;
pub(crate) use paint::read_hash;
pub(crate) use parts::{read_color, read_id, read_ref, write_color, write_id, write_ref};
pub use read::apply;
pub(crate) use read::bindings::read_value;
pub(crate) use write::write_value;
pub use write::diff;
pub(crate) use read::components::{path as read_path, slot as read_slot};
pub(crate) use write::write_slot;

/// Lists whose entries keep parts this engine does not know, found again in the raw record.
pub const LISTS: [&str; 9] = [
    "fillPaints", "strokePaints", "effects", "prototypeInteractions", "exportSettings", "pluginData", "componentPropDefs", "symbolData", "layoutGrids",
];

/// Which variable gives a property its value. The second map repeats it and holds more kinds of
/// entries: only what it says ties a layer to the properties of its component.
pub(crate) const BINDINGS: &str = "variableConsumptionMap";
pub(crate) const NEWER_BINDINGS: &str = "parameterConsumptionMap";

/// Put `set` over a record. Bindings are replaced property by property in both maps, so that those
/// this engine does not know stay. An entry without a variable takes the binding away.
pub(crate) fn lay_over(record: &mut Fields, set: &Fields) {
    for (key, value) in set.iter() {
        if key != BINDINGS || set.contains_key(NEWER_BINDINGS) {
            record.insert(key, value.clone());
            continue;
        }
        let new = value.get("entries").map_or(&[][..], items);
        let is_kept = |e: &&Value| !new.iter().any(|n| name_at(n, "variableField") == name_at(e, "variableField"));
        // The newer map first: where it is missing, it starts as the other one was.
        for map in [NEWER_BINDINGS, BINDINGS] {
            let old = record.get(map).or_else(|| record.get(BINDINGS)).and_then(|m| m.get("entries")).map_or(&[][..], items);
            let fits = |e: &&Value| map == NEWER_BINDINGS || !is_prop_ref(e);
            let entries: Vec<_> = old.iter().filter(is_kept).chain(new.iter().filter(fits)).cloned().collect();
            if !entries.is_empty() || record.contains_key(map) {
                record.insert(map, object([("entries", Value::Array(entries))]));
            }
        }
    }
}

/// Whether an entry of a map ties a layer to a property of its component.
fn is_prop_ref(entry: &Value) -> bool {
    entry.get("variableData").and_then(|data| name_at(data, "dataType")) == Some("PROP_REF")
}

pub use text::{StoredGlyph, StoredLine, StoredText, read_glyphs, rebase};

use crate::kiwi::{Fields, Value};

/// A float however the record spells the number.
pub(crate) fn num(value: &Value) -> Option<f32> {
    let n = match value {
        Value::Float(f) => *f,
        Value::Int(i) => *i as f32,
        Value::Uint(u) => *u as f32,
        _ => return None,
    };
    n.is_finite().then_some(n)
}

pub(crate) fn name(value: &Value) -> Option<&str> {
    match value {
        Value::Enum(name) => Some(name),
        Value::Str(text) => Some(text),
        _ => None,
    }
}

pub(crate) fn num_at(value: &Value, key: &str) -> Option<f32> {
    value.get(key).and_then(num)
}

pub(crate) fn name_at<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(name)
}

pub(crate) fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

pub(crate) fn wire(name: &'static str) -> Value {
    Value::Enum(name)
}

pub(crate) fn object<const N: usize>(pairs: [(&str, Value); N]) -> Value {
    let mut fields = Fields::with_capacity(N);
    for (key, value) in pairs {
        fields.insert(key, value);
    }
    Value::Object(fields)
}

pub(crate) fn vector(x: f32, y: f32) -> Value {
    object([("x", Value::Float(x)), ("y", Value::Float(y))])
}

pub(crate) fn read_vector(value: &Value) -> Option<[f32; 2]> {
    Some([num_at(value, "x")?, num_at(value, "y")?])
}
