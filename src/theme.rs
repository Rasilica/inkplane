//! Applies a set of library values to every linked layer as one undoable edit.
use super::{Color, Command, Document, Layer};
use serde::Deserialize;
use std::collections::BTreeMap;

const MAX_ENTRIES: usize = 128;
const MAX_CHANGES: usize = 4096;

#[derive(Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Entry {
    Color(String, Color),
    Component(String, Box<Layer>),
}

impl Document {
    pub(super) fn apply_theme(&mut self, entries: Vec<Entry>) -> Result<Command, &'static str> {
        if !(1..=MAX_ENTRIES).contains(&entries.len()) {
            return Err("invalid theme");
        }
        let mut sources = BTreeMap::new();
        for entry in &entries {
            let (mode, name) = match entry {
                Entry::Color(name, _) => ("color", name.as_str()),
                Entry::Component(name, value) if value.valid_asset() => {
                    ("component", name.as_str())
                }
                _ => return Err("invalid component"),
            };
            if !super::layout::valid_link_name(name)
                || sources.insert((mode, name), entry).is_some()
            {
                return Err("invalid theme");
            }
        }
        let mut changes = Vec::new();
        for (i, layer) in self.layers.iter().enumerate() {
            let Some((mode, name)) = layer.link.as_deref() else {
                continue;
            };
            let Some(source) = sources.get(&(mode.as_str(), name.as_str())) else {
                continue;
            };
            let mut next = layer.clone();
            match source {
                Entry::Color(_, value) => next.color = *value,
                Entry::Component(_, value) => {
                    next.inherit(value, mode);
                    // A library source is standalone, so keep the instance's link.
                    next.link.clone_from(&layer.link);
                }
            }
            if next == *layer {
                continue;
            }
            if !next.valid() || changes.len() == MAX_CHANGES {
                return Err("invalid theme");
            }
            changes.push((i, next));
        }
        if changes.is_empty() {
            return Err("theme changes nothing");
        }
        Ok(self.exchange(changes))
    }
}
