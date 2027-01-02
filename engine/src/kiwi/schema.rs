//! What a message can hold, prepared so that fields are found without comparing names.

use super::{ByteReader, Result, intern};
use rustc_hash::FxHashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Enum,
    Struct,
    Message,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Type {
    Bool,
    Byte,
    Int,
    Uint,
    Float,
    Text,
    Int64,
    Uint64,
    /// Index of a definition.
    Of(usize),
}

impl Type {
    /// In the order of their numbers -1, -2 and so on.
    const PLAIN: [Self; 8] = [Self::Bool, Self::Byte, Self::Int, Self::Uint, Self::Float, Self::Text, Self::Int64, Self::Uint64];
}

/// A field of a struct or message, or a value of an enum.
#[derive(Debug, Clone, Copy)]
pub struct Field {
    pub name: &'static str,
    /// Its number in a message or enum.
    pub number: u32,
    pub(super) kind: Type,
    pub(super) is_list: bool,
}

#[derive(Debug, Clone)]
pub(super) struct Definition {
    pub name: &'static str,
    pub kind: Kind,
    pub fields: Vec<Field>,
    /// Place in `fields` by number, when all numbers are small as schemas have them.
    places: Vec<u16>,
    /// Place in `fields` by the address of the interned name.
    by_name: FxHashMap<usize, u16>,
}

const NOWHERE: u16 = u16::MAX;
const MAX_NUMBER: u32 = 1 << 14;

impl Definition {
    fn new(name: &'static str, kind: Kind, fields: Vec<Field>) -> Result<Self> {
        if fields.len() >= NOWHERE as usize || kind != Kind::Struct && fields.iter().any(|f| f.number > MAX_NUMBER) {
            return Err(format!("the definition {name} is too large"));
        }
        let mut places = Vec::new();
        let mut by_name = FxHashMap::default();
        for (at, field) in (0..).zip(&fields) {
            by_name.entry(field.name.as_ptr() as usize).or_insert(at);
            if kind != Kind::Struct {
                let number = field.number as usize;
                places.resize(places.len().max(number + 1), NOWHERE);
                if places[number] == NOWHERE {
                    places[number] = at;
                }
            }
        }
        Ok(Self { name, kind, fields, places, by_name })
    }

    pub fn numbered(&self, number: u32) -> Result<&Field> {
        let place = self.places.get(number as usize).map_or(NOWHERE, |at| *at);
        self.fields.get(place as usize).ok_or_else(|| format!("{} has no number {number}", self.name))
    }

    /// Find a field by its name, which is quick when it is interned.
    pub fn named(&self, name: &str) -> Result<&Field> {
        let place = self.by_name.get(&(name.as_ptr() as usize)).map(|at| &self.fields[*at as usize]);
        place.filter(|f| f.name == name).or_else(|| self.fields.iter().find(|f| f.name == name)).ok_or_else(|| format!("{} has no field {name}", self.name))
    }
}

#[derive(Debug, Clone)]
pub struct Schema {
    pub(super) definitions: Vec<Definition>,
}

impl Schema {
    pub fn read(data: &[u8]) -> Result<Self> {
        Self::from_reader(&mut ByteReader::new(data))
    }

    /// An embedded schema that must describe one unambiguous root message. Programs write zero
    /// for values they have not set, also where no value has that number: it has no name then.
    pub(crate) fn for_message(data: &[u8], root: &str) -> Result<Self> {
        let mut r = ByteReader::new(data);
        let mut schema = Self::from_reader(&mut r)?;
        for of in schema.definitions.iter_mut().filter(|d| d.kind == Kind::Enum && d.numbered(0).is_err()) {
            let mut fields = of.fields.clone();
            fields.push(Field { name: intern(""), number: 0, kind: Type::Uint, is_list: false });
            *of = Definition::new(of.name, of.kind, fields)?;
        }
        let mut names = rustc_hash::FxHashSet::default();
        if r.remaining() != 0 || schema.definitions.iter().any(|d| !names.insert(d.name))
            || schema.definitions[schema.index(root)?].kind != Kind::Message
        {
            return Err(format!("invalid schema for {root}"));
        }
        Ok(schema)
    }

    fn from_reader(r: &mut ByteReader<'_>) -> Result<Self> {
        let count = r.read_var_uint()? as usize;
        if count > r.remaining() / 3 {
            return Err("too few bytes for the definitions".into());
        }
        let mut definitions = Vec::with_capacity(count);
        for _ in 0..count {
            let name = intern(&r.read_string()?);
            let kind = match r.read_byte()? {
                0 => Kind::Enum,
                1 => Kind::Struct,
                2 => Kind::Message,
                other => return Err(format!("unknown kind of definition {other}")),
            };
            let len = r.read_var_uint()? as usize;
            if len > r.remaining() / 4 {
                return Err("too few bytes for the fields".into());
            }
            let mut fields = Vec::with_capacity(len);
            for _ in 0..len {
                let name = intern(&r.read_string()?);
                let of = r.read_var_int()?;
                let is_list = r.read_byte()? & 1 != 0;
                let kind = match usize::try_from(of) {
                    _ if kind == Kind::Enum => Type::Uint,
                    Ok(at) if at < count => Type::Of(at),
                    Err(_) if (!of as usize) < Type::PLAIN.len() => Type::PLAIN[!of as usize],
                    _ => return Err(format!("unknown type {of} of {name}")),
                };
                fields.push(Field { name, number: r.read_var_uint()?, kind, is_list });
            }
            definitions.push(Definition::new(name, kind, fields)?);
        }
        Ok(Self { definitions })
    }

    pub(super) fn index(&self, name: &str) -> Result<usize> {
        self.definitions.iter().position(|d| d.name == name).ok_or_else(|| format!("the schema has no {name}"))
    }

    /// A field of a definition.
    pub fn field(&self, of: &str, name: &str) -> Result<&Field> {
        let definition = &self.definitions[self.index(of)?];
        definition.fields.iter().find(|f| f.name == name).ok_or_else(|| format!("{of} has no field {name}"))
    }
}
