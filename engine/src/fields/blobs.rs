//! Overrides keep records, and records name blobs by index. Taking a layer over from another
//! document means bringing its blobs along.

use crate::{blobs::Blobs, node::*};
use crate::kiwi::{Fields, Value};
use std::sync::Arc;

const KEYS: [&str; 2] = ["commandsBlob", "vectorNetworkBlob"];

/// Point the overrides of `node` at blobs of `to` with the same bytes.
pub fn move_blobs(node: &mut Arc<Node>, from: &Blobs, to: &mut Blobs) {
    let Some(instance) = node.instance().filter(|i| i.overrides.iter().any(|o| mentions(&o.fields))) else { return };
    let overrides = instance.overrides.iter().map(|change| {
        if !mentions(&change.fields) {
            return change.clone();
        }
        let mut fields = Fields::clone(&change.fields);
        for (_, value) in fields.iter_mut() {
            translate(value, from, to);
        }
        Override { path: change.path.clone(), fields: Arc::new(fields) }
    });
    let overrides = overrides.collect();
    if let Some(instance) = Arc::make_mut(node).extra_mut().instance.as_mut() {
        Arc::make_mut(instance).overrides = overrides;
    }
}

fn mentions(fields: &Fields) -> bool {
    fields.iter().any(|(key, value)| KEYS.contains(&key) || inside(value))
}

fn inside(value: &Value) -> bool {
    match value {
        Value::Object(fields) => mentions(fields),
        Value::Array(list) => list.iter().any(inside),
        _ => false,
    }
}

fn translate(value: &mut Value, from: &Blobs, to: &mut Blobs) {
    match value {
        Value::Array(list) => list.iter_mut().for_each(|v| translate(v, from, to)),
        Value::Object(fields) => {
            for (key, value) in fields.iter_mut() {
                match value.as_u32().filter(|_| KEYS.contains(&key)) {
                    Some(old) => {
                        let same = matches!((from.get(old), to.get(old)), (Some(a), Some(b)) if a == b);
                        if let Some(bytes) = from.get(old).filter(|_| !same) {
                            *value = Value::Uint(to.put(bytes));
                        }
                    }
                    None => translate(value, from, to),
                }
            }
        }
        _ => {}
    }
}
