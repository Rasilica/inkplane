//! Small shared pieces: ids, colors, matrices, variable references.

use super::*;
use crate::{
    id::Id,
    node::{Length, Matrix, Rgba, Unit, VarRef},
};

pub fn read_id(value: &Value) -> Option<Id> {
    let value = value.get("guid").unwrap_or(value);
    Some(Id::new(value.get("sessionID")?.as_u32()?, value.get("localID")?.as_u32()?))
}

pub fn write_id(id: Id) -> Value {
    object([("sessionID", Value::Uint(id.session)), ("localID", Value::Uint(id.local))])
}

pub fn read_color(value: &Value) -> Option<Rgba> {
    Some(Rgba([
        num_at(value, "r")?,
        num_at(value, "g")?,
        num_at(value, "b")?,
        num_at(value, "a").unwrap_or(1.0),
    ]))
}

pub fn write_color(color: Rgba) -> Value {
    let [r, g, b, a] = color.0.map(Value::Float);
    object([("r", r), ("g", g), ("b", b), ("a", a)])
}

const CELLS: [&str; 6] = ["m00", "m01", "m02", "m10", "m11", "m12"];

pub fn read_matrix(value: &Value) -> Option<Matrix> {
    let mut out = [0.0; 6];
    for (cell, key) in out.iter_mut().zip(CELLS) {
        *cell = num_at(value, key)?;
    }
    Some(Matrix(out))
}

pub fn write_matrix(matrix: Matrix) -> Value {
    let mut fields = Fields::with_capacity(6);
    for (key, cell) in CELLS.into_iter().zip(matrix.0) {
        fields.insert(key, Value::Float(cell));
    }
    Value::Object(fields)
}

/// `{ guid }` or `{ assetRef: { key } }`.
pub fn read_ref(value: &Value) -> Option<VarRef> {
    if let Some(id) = value.get("guid").and_then(read_id) {
        return Some(VarRef::Id(id));
    }
    let key = value.get("assetRef")?.get("key")?.as_str()?;
    Some(VarRef::Key(key.into()))
}

pub fn write_ref(reference: &VarRef) -> Value {
    match reference {
        VarRef::Id(id) => object([("guid", write_id(*id))]),
        VarRef::Key(key) => {
            // Figma stops when the version is missing.
            object([("assetRef", object([("key", Value::Str(key.to_string())), ("version", Value::Str(String::new()))]))])
        }
    }
}

/// The variable behind a `VariableData`, when it is a plain alias.
pub fn var_ref(data: &Value) -> Option<VarRef> {
    read_ref(data.get("value")?.get("alias")?)
}

pub fn write_alias(reference: &VarRef, resolved: &'static str) -> Value {
    object([
        ("value", object([("alias", write_ref(reference))])),
        ("dataType", wire("ALIAS")),
        ("resolvedDataType", wire(resolved)),
    ])
}

pub fn read_length(value: &Value) -> Option<Length> {
    Some(Length { value: num_at(value, "value")?, unit: Unit::from_wire(name_at(value, "units")?)? })
}

pub fn write_length(length: Length) -> Value {
    object([("value", Value::Float(length.value)), ("units", wire(length.unit.wire()))])
}

/// What Figma does not have is kept where the format lets plugins store data, so that Figma
/// leaves it alone.
pub mod own {
    use super::{Value, items, object};
    use crate::node::{Extra, Lens, Text};

    const OWNER: &str = "inkplane";
    const LENS: &str = "lens";

    fn part<'a>(entry: &'a Value, key: &str) -> Option<&'a str> {
        entry.get(key).and_then(Value::as_str)
    }

    fn is_ours(entry: &Value) -> bool {
        part(entry, "pluginID") == Some(OWNER)
    }

    fn lens(value: &str) -> Option<Lens> {
        let (magnification, saturation) = value.split_once(' ')?;
        let part = |text: &str, most: f32| text.parse().ok().filter(|v| (0.0..=most).contains(v));
        Some(Lens { magnification: part(magnification, Lens::MOST)?.max(1.0), saturation: part(saturation, 2.0)? })
    }

    pub fn read(value: &Value, extra: &mut Extra) {
        let ours = || items(value).iter().filter(|e| is_ours(e)).filter_map(|e| Some((part(e, "key")?, part(e, "value")?)));
        extra.lens = ours().find(|(key, _)| *key == LENS).and_then(|(_, value)| lens(value)).unwrap_or_default();
        extra.own = ours().filter(|(key, _)| *key != LENS).map(|(key, value)| (Text::from(key), Text::from(value))).collect();
    }

    pub fn write(extra: &Extra, known: &[Value]) -> Value {
        let text = |text: &str| Value::Str(text.to_owned());
        let entry = |key: &str, value: &str| object([("pluginID", text(OWNER)), ("key", text(key)), ("value", text(value))]);
        let lens = (extra.lens != Lens::default()).then(|| entry(LENS, &format!("{} {}", extra.lens.magnification, extra.lens.saturation)));
        let own = extra.own.iter().map(|(key, value)| entry(key, value));
        Value::Array(known.iter().filter(|e| !is_ours(e)).cloned().chain(lens).chain(own).collect())
    }
}
