//! Making values of a similar schema fit another one.

use super::{
    Field, Fields, Schema, Value,
    schema::{Kind, Type},
};

impl Schema {
    /// What the message `of` can hold of some fields. Parts that the schema does not know are left
    /// out, and structs get what they lack.
    pub fn fit_message(&self, of: &str, fields: Fields) -> Value {
        let fitted = self.index(of).ok().and_then(|at| self.fit_definition(at, Value::Object(fields)));
        fitted.unwrap_or_else(|| Value::Object(Fields::new()))
    }

    fn fit_field(&self, field: &Field, value: Value) -> Option<Value> {
        match value {
            value if !field.is_list => self.fit_one(field.kind, value),
            Value::Bytes(_) => (field.kind == Type::Byte).then_some(value),
            Value::Array(list) if field.kind != Type::Byte => {
                Some(Value::Array(list.into_iter().filter_map(|v| self.fit_one(field.kind, v)).collect()))
            }
            _ => None,
        }
    }

    fn fit_one(&self, kind: Type, value: Value) -> Option<Value> {
        Some(match (kind, value) {
            (Type::Bool, value @ Value::Bool(_)) | (Type::Text, value @ Value::Str(_)) | (Type::Float, value @ Value::Float(_)) => value,
            (Type::Int, value @ Value::Int(_)) | (Type::Uint, value @ Value::Uint(_)) => value,
            (Type::Int64, value @ Value::Int64(_)) | (Type::Uint64, value @ Value::Uint64(_)) => value,
            (Type::Byte, Value::Uint(n)) => Value::Uint(u8::try_from(n).ok()?.into()),
            (Type::Int, Value::Uint(n)) => Value::Int(n.try_into().ok()?),
            (Type::Uint, Value::Int(n)) => Value::Uint(n.try_into().ok()?),
            (Type::Float, Value::Int(n)) => Value::Float(n as f32),
            (Type::Float, Value::Uint(n)) => Value::Float(n as f32),
            (Type::Of(at), value) => return self.fit_definition(at, value),
            _ => return None,
        })
    }

    fn fit_definition(&self, at: usize, value: Value) -> Option<Value> {
        let definition = &self.definitions[at];
        match (definition.kind, value) {
            (Kind::Enum, Value::Enum(name)) => definition.named(name).ok().map(|f| Value::Enum(f.name)),
            (Kind::Message, Value::Object(fields)) => {
                let mut out = Fields::with_capacity(fields.len());
                for (name, value) in fields {
                    let Ok(field) = definition.named(name) else { continue };
                    if let Some(value) = self.fit_field(field, value) {
                        out.insert(field.name, value);
                    }
                }
                Some(Value::Object(out))
            }
            (Kind::Struct, Value::Object(mut fields)) => {
                let part = |field: &Field| {
                    let own = fields.shift_remove(field.name).and_then(|value| self.fit_field(field, value));
                    Some((field.name, own.or_else(|| empty(field))?))
                };
                Some(Value::Object(definition.fields.iter().map(part).collect::<Option<_>>()?))
            }
            _ => None,
        }
    }
}

/// What a format leaves out of its messages.
fn empty(field: &Field) -> Option<Value> {
    Some(match field.kind {
        Type::Byte if field.is_list => Value::Bytes(Vec::new()),
        _ if field.is_list => Value::Array(Vec::new()),
        Type::Bool => Value::Bool(false),
        Type::Byte | Type::Uint => Value::Uint(0),
        Type::Int => Value::Int(0),
        Type::Float => Value::Float(0.0),
        Type::Text => Value::Str(String::new()),
        Type::Int64 => Value::Int64(0),
        Type::Uint64 => Value::Uint64(0),
        Type::Of(_) => return None,
    })
}
