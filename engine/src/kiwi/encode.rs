//! Writing data by its schema. The schema leads the way, since values do not say all: a byte
//! and a number look the same.

use super::{
    ByteWriter, Field, Result, Schema, Value,
    schema::{Kind, Type},
};

struct Encoder<'a> {
    out: ByteWriter,
    schema: &'a Schema,
}

impl Encoder<'_> {
    fn definition(&mut self, value: &Value, at: usize) -> Result<()> {
        let definition = &self.schema.definitions[at];
        match (definition.kind, value) {
            (Kind::Enum, Value::Enum(name)) => self.out.write_var_uint(definition.named(name)?.number),
            (Kind::Struct, Value::Object(fields)) => {
                for field in &definition.fields {
                    let value = fields.get(field.name).ok_or_else(|| format!("{} needs {}", definition.name, field.name))?;
                    self.value(value, field)?;
                }
            }
            (Kind::Message, Value::Object(fields)) => {
                for (name, value) in fields.iter() {
                    let field = definition.named(name)?;
                    self.out.write_var_uint(field.number);
                    self.value(value, field)?;
                }
                self.out.write_byte(0);
            }
            _ => return Err(format!("a value is no {}", definition.name)),
        }
        Ok(())
    }

    fn value(&mut self, value: &Value, field: &Field) -> Result<()> {
        match value {
            _ if !field.is_list => self.one(value, field),
            Value::Bytes(bytes) if field.kind == Type::Byte => {
                self.out.write_byte_array(bytes);
                Ok(())
            }
            Value::Array(list) if field.kind != Type::Byte => {
                self.out.write_var_uint(list.len() as u32);
                list.iter().try_for_each(|entry| self.one(entry, field))
            }
            _ => Err(format!("{} is not a list", field.name)),
        }
    }

    fn one(&mut self, value: &Value, field: &Field) -> Result<()> {
        let out = &mut self.out;
        match (field.kind, value) {
            (Type::Bool, Value::Bool(is)) => out.write_byte((*is).into()),
            (Type::Byte, Value::Uint(n)) if *n <= 0xFF => out.write_byte(*n as u8),
            (Type::Int, Value::Int(n)) => out.write_var_int(*n),
            (Type::Uint, Value::Uint(n)) => out.write_var_uint(*n),
            (Type::Float, Value::Float(n)) => out.write_var_float(*n),
            (Type::Text, Value::Str(text)) => out.write_string(text),
            (Type::Int64, Value::Int64(n)) => out.write_var_int64(*n),
            (Type::Uint64, Value::Uint64(n)) => out.write_var_uint64(*n),
            (Type::Of(at), _) => return self.definition(value, at),
            _ => return Err(format!("{} has a value of another type", field.name)),
        }
        Ok(())
    }
}

/// Write a whole message of the kind `root`.
pub fn encode_message(root: &str, value: &Value, schema: &Schema) -> Result<Vec<u8>> {
    let mut encoder = Encoder { out: ByteWriter::new(), schema };
    encoder.definition(value, schema.index(root)?)?;
    Ok(encoder.out.into_bytes())
}
