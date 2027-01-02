//! `$name` variables, taken at the value they have for the theme of a layer.

use serde_json::{Map, Value};

pub struct Variables {
    values: Map<String, Value>,
    /// The first mode of each theme axis.
    theme: Map<String, Value>,
    /// The theme a document starts with.
    default: Map<String, Value>,
}

impl Variables {
    pub fn new(document: &Value) -> Self {
        let theme: Map<String, Value> = document["themes"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(axis, modes)| Some((axis.clone(), modes.get(0)?.clone())))
            .collect();
        Self { default: theme.clone(), values: document["variables"].as_object().cloned().unwrap_or_default(), theme }
    }

    /// Puts the `theme` of a layer on top and returns what was there before.
    pub fn enter(&mut self, theme: &Value) -> Map<String, Value> {
        let before = self.theme.clone();
        self.theme.extend(theme.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.clone())));
        before
    }

    pub fn leave(&mut self, before: Map<String, Value>) {
        self.theme = before;
    }

    pub fn is_default(&self) -> bool {
        self.theme == self.default
    }

    /// The value itself, or what its variable stands for; `None` when the name is unknown.
    pub fn get<'a>(&'a self, mut value: &'a Value) -> Option<&'a Value> {
        for _ in 0..16 {
            let Some(name) = value.as_str().and_then(|s| s.strip_prefix('$')) else { return Some(value) };
            let held = &self.values.get(name.trim_start_matches("--")).or_else(|| self.values.get(name))?["value"];
            value = match held.as_array() {
                Some(list) => &self.themed(list)?["value"],
                None => held,
            };
        }
        None
    }

    /// Whether a variable is known but has no value for the theme.
    pub fn is_unset(&self, value: &Value) -> bool {
        let name = value.as_str().and_then(|s| s.strip_prefix('$'));
        name.is_some_and(|name| self.values.contains_key(name.trim_start_matches("--")) || self.values.contains_key(name)) && self.get(value).is_none()
    }

    /// The last entry whose theme agrees with the one here.
    fn themed<'a>(&self, list: &'a [Value]) -> Option<&'a Value> {
        let fits = |entry: &&Value| {
            entry["theme"].as_object().is_none_or(|t| t.iter().all(|(axis, mode)| self.theme.get(axis) == Some(mode)))
        };
        list.iter().rev().find(fits)
    }
}
