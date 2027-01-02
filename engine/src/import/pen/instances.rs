//! Components, and the instances made of them.

use super::nodes::{DEEPEST, Maker, children, merged};
use super::shapes;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

/// What a layer of a component was read from, to see what an instance changes in it.
pub(super) struct Part {
    node: Value,
    flow: Option<bool>,
    /// The component, when the layer is an instance itself.
    of: Option<String>,
}

/// Fields that an instance cannot change in its layers.
const FIXED: [&str; 8] = ["type", "x", "y", "rotation", "flipped", "layoutPositioning", "children", "svgPath"];

/// What a property is again when an instance takes it away.
fn default(key: &str) -> Option<Value> {
    Some(match key {
        "effects" | "strokes" | "fills" => json!([]),
        "cornerRadius" => json!(0),
        "opacity" => json!(1),
        "visible" => json!(true),
        "textDecoration" => json!("NONE"),
        "strokeWeight" | "strokeAlign" | "strokeCap" | "strokeJoin" => Value::Null,
        _ => return None,
    })
}

fn bare(node: &Value) -> Value {
    let mut out = node.as_object().cloned().unwrap_or_default();
    out.remove("children");
    Value::Object(out)
}

fn id_of(node: &Value) -> &str {
    node["id"].as_str().unwrap_or("")
}

/// Writes the `descendants` of an instance into a copy of its component's layers.
fn overridden(node: &Value, descendants: &Value, depth: usize) -> Value {
    let id = id_of(node);
    let mut out = match descendants.get(id) {
        // An override with a type replaces the layer.
        Some(over) if over.get("type").is_some() => return merged(&json!({"id": id}), over),
        Some(over) => merged(node, over),
        None => node.clone(),
    };
    if out["type"] == "ref" {
        // Paths into a nested instance are handed on to it.
        let prefix = format!("{id}/");
        let mut inner = out["descendants"].as_object().cloned().unwrap_or_default();
        let deeper = descendants.as_object().into_iter().flatten();
        inner.extend(deeper.filter_map(|(k, v)| Some((k.strip_prefix(&prefix)?.to_owned(), v.clone()))));
        out["descendants"] = Value::Object(inner);
    } else if depth < DEEPEST && out["children"].is_array() {
        out["children"] = children(&out).iter().map(|c| overridden(c, descendants, depth + 1)).collect();
    }
    out
}

impl Maker<'_> {
    pub fn components(&mut self) -> Result<Vec<Value>, String> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for id in std::mem::take(&mut self.order) {
            self.component(&id, &mut seen, 0, &mut out)?;
        }
        Ok(out)
    }

    /// The component `id`, after the components it uses.
    fn component(&mut self, id: &str, seen: &mut HashSet<String>, depth: usize, out: &mut Vec<Value>) -> Result<(), String> {
        if depth > DEEPEST || !seen.insert(id.to_owned()) {
            return Ok(());
        }
        let Some(node) = self.masters.get(id).cloned() else { return Ok(()) };
        let mut open = vec![&node];
        while let Some(at) = open.pop() {
            if let Some(used) = at["ref"].as_str() {
                let used = shapes::variant(&self.masters, used, &at["variant"]);
                self.component(&used, seen, depth + 1, out)?;
            }
            open.extend(children(at));
        }
        // Only frames can be components; other reusable layers are copied into each use.
        if node["type"] != "frame" {
            return Ok(());
        }
        self.home = Some(format!("pen {id}"));
        let made = self.layer(&node, None, 0);
        self.home = None;
        if let Some(mut made) = made? {
            made["type"] = json!("COMPONENT");
            made["ref"] = json!(format!("pen {id}"));
            if let Some(name) = shapes::variant_name(&node["reusable"]) {
                made["name"] = json!(name);
            }
            out.push(made);
            self.made.insert(id.to_owned());
        }
        Ok(())
    }

    /// Give a layer of a component a name that instances can use, and remember what it was.
    pub(super) fn note(&mut self, node: &Value, flow: Option<bool>, made: &mut Value) {
        let Some(home) = &self.home else { return };
        let name = format!("{home} {}{}", self.within, id_of(node));
        let of = made["mainComponent"].as_str().and_then(|v| v.strip_prefix("$pen ")).map(str::to_owned);
        let source = of.as_ref().and_then(|id| self.masters.get(id)).map_or_else(|| node.clone(), |master| merged(master, &own(node)));
        self.parts.insert(name.clone(), Part { node: bare(&source), flow, of });
        made["ref"] = json!(name);
    }

    /// The layer at the end of a path of ids into a component, and how an instance names it.
    fn part(&self, component: &str, path: &str) -> Option<(String, &Part)> {
        let (mut home, mut within, mut names) = (component.to_owned(), String::new(), Vec::new());
        let mut steps = path.split('/').peekable();
        while let Some(step) = steps.next() {
            let name = format!("pen {home} {within}{step}");
            let part = self.parts.get(&name)?;
            if steps.peek().is_none() {
                names.push(name);
                return Some((names.join("/"), part));
            }
            match &part.of {
                Some(inner) => {
                    names.push(name);
                    (home, within) = (inner.clone(), String::new());
                }
                // Its layers are here themselves.
                None => within = format!("{within}{step}>"),
            }
        }
        None
    }

    /// The properties that differ between two forms of a layer; `None` when an instance cannot have them.
    fn changes(&mut self, before: &Value, after: &Value, flow: Option<bool>) -> Option<Map<String, Value>> {
        // Reading a layer once more must not count what is missing, or keep a picture, twice.
        let (skipped, pictures) = (self.drawing.skipped.clone(), self.drawing.pictures.len());
        let old = self.themed(before, flow, 0).ok()?;
        self.drawing.pictures.truncate(pictures);
        self.drawing.skipped.clone_from(&skipped);
        let new = self.themed(after, flow, 0).ok()??;
        let old = old?;
        let (old, new) = (old.as_object()?, new.as_object()?);
        let mut out: Map<String, Value> =
            new.iter().filter(|(k, v)| *k != "name" && old.get(*k) != Some(v)).map(|(k, v)| (k.clone(), v.clone())).collect();
        for key in old.keys().filter(|k| !new.contains_key(*k)) {
            match default(key)? {
                Value::Null => {}
                value => {
                    out.insert(key.clone(), value);
                }
            }
        }
        Some(out)
    }

    /// An instance that stays one, with what it changes; `None` when it needs layers of its own.
    fn kept(&mut self, node: &Value, id: &str, flow: Option<bool>) -> Option<Value> {
        // A live instance shows the default theme.
        if !self.made.contains(id) || !self.vars.is_default() || node["children"].is_array() {
            return None;
        }
        let master = bare(self.masters.get(id)?);
        let copy = merged(&master, &own(node));
        let mut made = json!({"type": "INSTANCE", "mainComponent": format!("$pen {id}")});
        let changed = self.changes(&master, &copy, flow)?;
        made.as_object_mut()?.extend(changed.into_iter().filter(|(k, _)| k != "children"));
        self.common(&mut made, &copy, flow);
        let mut overrides = Vec::new();
        for (path, over) in node["descendants"].as_object().into_iter().flatten() {
            if ["type", "children", "descendants", "ref", "variant"].iter().any(|key| over.get(key).is_some()) {
                return None;
            }
            let (name, part) = self.part(id, path)?;
            let (before, flow) = (part.node.clone(), part.flow);
            let set = self.changes(&before, &merged(&before, over), flow)?;
            if FIXED.iter().any(|key| set.contains_key(*key)) {
                return None;
            }
            if !set.is_empty() {
                overrides.push(json!({"layer": name, "set": set}));
            }
        }
        if !overrides.is_empty() {
            made["overrides"] = json!(overrides);
        }
        Some(made)
    }

    pub(super) fn instance(&mut self, node: &Value, flow: Option<bool>, depth: usize) -> Result<Option<Value>, String> {
        let used = node["ref"].as_str().unwrap_or("");
        let id = shapes::variant(&self.masters, used, &node["variant"]);
        let id = id.as_str();
        let node = &switched(&self.masters, node, used, id);
        let Some(master) = self.masters.get(id).cloned() else {
            self.drawing.skip("instance of a component that is not in the file");
            return Ok(None);
        };
        if let Some(mut made) = self.kept(node, id, flow) {
            self.note(node, flow, &mut made);
            return Ok(Some(made));
        }
        if self.made.contains(id) {
            self.drawing.skip("instance with overrides (kept as separate layers)");
        }
        let mut copy = merged(&master, &own(node));
        copy["reusable"] = Value::Null;
        copy["flat"] = json!(true);
        let descendants = &node["descendants"];
        if copy["type"] == "ref" {
            // A component that is an instance itself: what both change goes to the one below.
            copy["descendants"] = merged(&master["descendants"], descendants);
        } else if copy["children"].is_array() {
            copy["children"] = children(&copy).iter().map(|c| overridden(c, descendants, 0)).collect();
        }
        // A component that names itself would never end; the depth limit stops it.
        self.layer(&copy, flow, depth + 1)
    }
}

/// Changes that were made in another variant of the set go to the same layers of this one.
fn switched(masters: &HashMap<String, Value>, node: &Value, set: &str, chosen: &str) -> Value {
    let mut out = node.clone();
    if let Some(all) = node["descendants"].as_object().filter(|_| set != chosen) {
        let renamed = all.iter().map(|(path, over)| {
            let (first, rest) = path.split_once('/').map_or((path.as_str(), None), |(a, b)| (a, Some(b)));
            let first = shapes::counterpart(masters, set, chosen, first).unwrap_or_else(|| first.to_owned());
            (rest.map_or_else(|| first.clone(), |rest| format!("{first}/{rest}")), over.clone())
        });
        out["descendants"] = Value::Object(renamed.collect());
    }
    out
}

/// The fields an instance has of its own.
fn own(node: &Value) -> Value {
    let mut out = node.as_object().cloned().unwrap_or_default();
    for key in ["type", "ref", "descendants", "reusable", "variant"] {
        out.remove(key);
    }
    Value::Object(out)
}
