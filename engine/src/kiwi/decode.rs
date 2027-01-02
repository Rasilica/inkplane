//! Reading data by its schema.

use super::{
    ByteReader, Field, Fields, Result, Schema, Value,
    schema::{Kind, Type},
};

/// Deepest nesting. Real files have about 24.
const DEPTH: usize = 64;
/// Most values of one message whatever its size.
const VALUES: u64 = 1 << 28;
const TOO_MANY: &str = "the data holds more values than its size allows";

/// Reads values one after another. Structs without fields take no bytes, so what a message may
/// hold is bounded by its length: real files have a value per three bytes or fewer.
pub struct Decoder<'a> {
    pub input: ByteReader<'a>,
    schema: &'a Schema,
    depth: usize,
    left: u64,
}

impl<'a> Decoder<'a> {
    pub fn new(data: &'a [u8], schema: &'a Schema) -> Self {
        Self::within(data, schema, VALUES)
    }

    /// For callers that know a lower limit, such as the size of what the data was packed in.
    pub fn within(data: &'a [u8], schema: &'a Schema, most: u64) -> Self {
        let left = (data.len() as u64 / 2).saturating_add(1024).min(VALUES).min(most);
        Self { input: ByteReader::new(data), schema, depth: 0, left }
    }

    /// A whole message of the kind `root`.
    pub fn message(&mut self, root: &str) -> Result<Value> {
        self.definition(self.schema.index(root)?)
    }

    /// The next field of the message `of`, or `None` at its end. Its value comes next.
    pub fn next(&mut self, of: &str) -> Result<Option<&'a Field>> {
        let definition = &self.schema.definitions[self.schema.index(of)?];
        match self.input.read_var_uint()? {
            0 => Ok(None),
            number => definition.numbered(number).map(Some),
        }
    }

    fn enter(&mut self) -> Result<()> {
        self.depth += 1;
        if self.depth > DEPTH { Err("the data is nested too deep".into()) } else { Ok(()) }
    }

    fn count(&mut self) -> Result<()> {
        self.left = self.left.checked_sub(1).ok_or(TOO_MANY)?;
        Ok(())
    }

    pub fn value(&mut self, field: &Field) -> Result<Value> {
        if !field.is_list {
            return self.one(field.kind);
        }
        if field.kind == Type::Byte {
            return self.input.read_byte_array().map(Value::Bytes);
        }
        let len = self.input.read_var_uint()? as usize;
        // Each entry costs at least one value, even an empty struct.
        if len as u64 > self.left {
            return Err(TOO_MANY.into());
        }
        let mut out = Vec::with_capacity(len.min(self.input.remaining()));
        for _ in 0..len {
            out.push(self.one(field.kind)?);
        }
        Ok(Value::Array(out))
    }

    /// One entry of a list, or the value of a field that is none.
    pub fn entry(&mut self, field: &Field) -> Result<Value> {
        self.one(field.kind)
    }

    fn one(&mut self, kind: Type) -> Result<Value> {
        self.count()?;
        let r = &mut self.input;
        Ok(match kind {
            Type::Bool => Value::Bool(r.read_byte()? != 0),
            Type::Byte => Value::Uint(r.read_byte()?.into()),
            Type::Int => Value::Int(r.read_var_int()?),
            Type::Uint => Value::Uint(r.read_var_uint()?),
            Type::Float => Value::Float(r.read_var_float()?),
            Type::Text => Value::Str(r.read_string()?),
            Type::Int64 => Value::Int64(r.read_var_int64()?),
            Type::Uint64 => Value::Uint64(r.read_var_uint64()?),
            Type::Of(at) => self.definition(at)?,
        })
    }

    fn definition(&mut self, at: usize) -> Result<Value> {
        let definition = &self.schema.definitions[at];
        if definition.kind == Kind::Enum {
            let number = self.input.read_var_uint()?;
            return definition.numbered(number).map(|f| Value::Enum(f.name));
        }
        self.enter()?;
        let mut out = Fields::with_capacity(if definition.kind == Kind::Struct { definition.fields.len() } else { 0 });
        if definition.kind == Kind::Struct {
            for field in &definition.fields {
                out.push(field.name, self.value(field)?);
            }
        } else {
            // Fields come in the order of their numbers, so few can be there already.
            let mut last = 0;
            loop {
                let number = self.input.read_var_uint()?;
                if number == 0 {
                    break;
                }
                let field = definition.numbered(number)?;
                let value = self.value(field)?;
                if number > last { out.push(field.name, value) } else { out.set(field.name, value) }
                last = last.max(number);
            }
        }
        self.depth -= 1;
        Ok(Value::Object(out))
    }

    /// Go past one entry of a list without keeping it.
    pub fn skip(&mut self, field: &Field) -> Result<()> {
        self.pass(field.kind)
    }

    fn pass(&mut self, kind: Type) -> Result<()> {
        self.count()?;
        let r = &mut self.input;
        match kind {
            Type::Bool | Type::Byte => r.read_byte().map(drop),
            Type::Int | Type::Uint => r.read_var_uint().map(drop),
            Type::Float => r.read_var_float().map(drop),
            Type::Text => r.text().map(drop),
            Type::Int64 | Type::Uint64 => r.read_var_uint64().map(drop),
            Type::Of(at) => self.pass_definition(at),
        }
    }

    fn pass_definition(&mut self, at: usize) -> Result<()> {
        let definition = &self.schema.definitions[at];
        if definition.kind == Kind::Enum {
            return self.input.read_var_uint().map(drop);
        }
        self.enter()?;
        if definition.kind == Kind::Struct {
            definition.fields.iter().try_for_each(|field| self.pass_value(field))?;
        } else {
            loop {
                let number = self.input.read_var_uint()?;
                if number == 0 {
                    break;
                }
                self.pass_value(definition.numbered(number)?)?;
            }
        }
        self.depth -= 1;
        Ok(())
    }

    fn pass_value(&mut self, field: &Field) -> Result<()> {
        if !field.is_list {
            return self.pass(field.kind);
        }
        let len = self.input.read_var_uint()?;
        if field.kind == Type::Byte {
            return self.input.take(len as usize).map(drop);
        }
        (0..len).try_for_each(|_| self.pass(field.kind))
    }
}

/// Read a whole message of the kind `root`.
pub fn decode_message(root: &str, data: &[u8], schema: &Schema) -> Result<Value> {
    Decoder::new(data, schema).message(root)
}
