//! Arguments of a command.

use super::{ids, value::*};
use crate::{doc::Result, edit::Tx, id::Id};
use serde_json::Value;

const NONE: &Value = &Value::Null;

#[derive(Clone, Copy)]
pub struct Args<'a>(pub &'a Object);

impl<'a> Args<'a> {
    pub fn get(self, key: &str) -> Option<&'a Value> {
        self.0.get(key).filter(|v| !v.is_null())
    }

    pub fn need(self, key: &str) -> &'a Value {
        self.0.get(key).unwrap_or(NONE)
    }

    pub fn text(self, key: &str) -> Result<&'a str> {
        text(self.need(key), key)
    }

    pub fn maybe_text(self, key: &str) -> Result<Option<&'a str>> {
        self.get(key).map(|v| text(v, key)).transpose()
    }

    pub fn number(self, key: &str) -> Result<f32> {
        number(self.need(key), key)
    }

    pub fn maybe_number(self, key: &str) -> Result<Option<f32>> {
        self.get(key).map(|v| number(v, key)).transpose()
    }

    /// A whole number from 0.
    pub fn count(self, key: &str) -> Result<Option<usize>> {
        let read = |v: &Value| v.as_u64().map(|n| n as usize).ok_or_else(|| format!("{key} has to be a whole number from 0"));
        self.get(key).map(read).transpose()
    }

    pub fn flag(self, key: &str) -> Result<bool> {
        self.get(key).map_or(Ok(false), |v| flag(v, key))
    }

    pub fn object(self, key: &str) -> Result<&'a Object> {
        object(self.need(key), key)
    }

    pub fn named<T: Named>(self, key: &str) -> Result<T> {
        T::read(self.need(key), key)
    }

    /// The layer a key names.
    pub fn layer(self, tx: &mut Tx, key: &str) -> Result<Id> {
        ids::find(tx.doc, tx.scene, self.text(key)?)
    }

    pub fn maybe_layer(self, tx: &mut Tx, key: &str) -> Result<Option<Id>> {
        self.get(key).map(|_| self.layer(tx, key)).transpose()
    }

    /// The layers in `ids`, or the one in `id`.
    pub fn layers(self, tx: &mut Tx) -> Result<Vec<Id>> {
        let Some(given) = self.get("ids") else { return Ok(vec![self.layer(tx, "id")?]) };
        let given = list(given, "ids")?;
        if given.is_empty() {
            return Err("ids is empty".into());
        }
        given.iter().map(|v| ids::find(tx.doc, tx.scene, text(v, "an id")?)).collect()
    }
}
