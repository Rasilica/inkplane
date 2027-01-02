//! Layers that behave as controls when a prototype plays: what the kinds need, which layers are
//! their parts, and how their variants and properties spell a state.

use crate::{
    doc::Document,
    edit::{definitions, set_of, variant_values, variant_with},
    id::Id,
    node::{PropKind, PropValue},
    own::Is,
    scene::Scene,
};
use serde_json::Value;

/// The kinds, as `behaviour.kind` names them.
pub const KINDS: &[&str] = &[
    "BUTTON", "TEXT_FIELD", "TEXT_AREA", "NUMBER_FIELD", "TOGGLE", "SWITCH", "CHECKBOX", "RADIO", "RADIO_GROUP", "TOGGLE_GROUP", "SLIDER", "PROGRESS", "TABS",
    "TAB", "COLLAPSIBLE", "ACCORDION", "POPOVER", "TOOLTIP", "HOVER_CARD", "MENU", "SELECT", "DIALOG",
];

pub const SHAPE: Is = Is::Object(&[
    ("kind", Is::One(KINDS)),
    // The variant or component property that says whether it is on, and its values.
    ("property?", Is::Text(200)),
    ("yes?", Is::Text(200)),
    ("no?", Is::Text(200)),
    // Layers by their name, so that every instance and variant has them.
    (
        "parts?",
        Is::Object(&[
            ("items?", Is::Text(500)),
            ("trigger?", Is::Text(500)),
            ("content?", Is::Text(500)),
            ("track?", Is::Text(500)),
            ("fill?", Is::Text(500)),
            ("thumb?", Is::Text(500)),
            ("text?", Is::Text(500)),
            ("mark?", Is::Text(500)),
            ("increase?", Is::Text(500)),
            ("decrease?", Is::Text(500)),
            ("close?", Is::Text(500)),
        ]),
    ),
    ("value?", Is::Number(-1e9, 1e9)),
    ("min?", Is::Number(-1e9, 1e9)),
    ("max?", Is::Number(-1e9, 1e9)),
    ("step?", Is::Number(1e-6, 1e9)),
    ("placeholder?", Is::Words(2000)),
    ("multiple?", Is::Flag),
    ("secret?", Is::Flag),
    ("disabled?", Is::Flag),
    ("duration?", Is::Number(0.0, 10.0)),
    ("easing?", Is::Easing),
]);

/// Names a part goes by when the behaviour does not name its layer.
const USUAL: &[(&str, &[&str])] = &[
    ("items", &["items", "list", "tab list", "tabs", "options"]),
    ("trigger", &["trigger", "header", "summary"]),
    ("content", &["content", "panel", "panels", "popover", "menu", "options", "dropdown", "tooltip", "dialog"]),
    ("track", &["track", "rail"]),
    ("fill", &["fill", "range", "progress"]),
    ("thumb", &["thumb", "handle", "knob"]),
    ("text", &["value", "text", "placeholder", "input"]),
    ("mark", &["indicator", "check", "mark", "dot", "checkmark"]),
    ("increase", &["increase", "increment", "plus", "+"]),
    ("decrease", &["decrease", "decrement", "minus", "-"]),
    ("close", &["close", "dismiss", "cancel"]),
];

/// What one value of a property shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    On,
    Off,
    Rest,
    Hover,
    Pressed,
    Focus,
    Disabled,
}

/// What a control shows at a moment.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Shown {
    pub on: Option<bool>,
    pub hover: bool,
    pub pressed: bool,
    pub focus: bool,
}

impl Shown {
    /// The looks that fit, the best first.
    fn looks(self) -> impl Iterator<Item = Look> {
        let looks = [
            (self.pressed, Look::Pressed),
            (self.on == Some(true), Look::On),
            (self.hover, Look::Hover),
            (self.focus, Look::Focus),
            // Most designs have no other look for the item the keyboard is at.
            (self.focus, Look::Hover),
            (self.on == Some(false), Look::Off),
            (true, Look::Rest),
        ];
        looks.into_iter().filter(|(fits, _)| *fits).map(|(_, look)| look)
    }
}

/// What a value means by the words designers use for it.
pub fn look_of(property: &str, value: &str) -> Option<Look> {
    let word = |text: &str| match text.trim().to_lowercase().as_str() {
        "on" | "checked" | "selected" | "active" | "open" | "opened" | "expanded" | "toggled" | "filled" => Some(Look::On),
        "off" | "unchecked" | "unselected" | "inactive" | "closed" | "collapsed" | "empty" => Some(Look::Off),
        "default" | "rest" | "normal" | "idle" | "enabled" => Some(Look::Rest),
        "hover" | "hovered" => Some(Look::Hover),
        "pressed" | "press" | "down" => Some(Look::Pressed),
        "focus" | "focused" => Some(Look::Focus),
        "disabled" => Some(Look::Disabled),
        _ => None,
    };
    match value.trim().to_lowercase().as_str() {
        "true" | "yes" => word(property),
        // No hover is rest, but not on is off.
        "false" | "no" => word(property).map(|look| match look {
            Look::On => Look::Off,
            Look::Off => Look::On,
            _ => Look::Rest,
        }),
        _ => word(value),
    }
}

/// The behaviour of a layer: its own, or for an instance that of its component or set.
pub fn of(doc: &Document, scene: &mut Scene, id: Id) -> Option<Value> {
    let node = scene.node(doc, id)?;
    if let Some(own) = node.own("behaviour") {
        return Some(own);
    }
    let main = node.instance().map(|i| i.main).or_else(|| doc.get(id).filter(|n| n.component().is_some()).map(|n| n.id))?;
    doc.get(main).and_then(|n| n.own("behaviour")).or_else(|| doc.get(set_of(doc, main)?)?.own("behaviour"))
}

/// The layer that is a part of a control: the one the behaviour names, or one with a usual name.
pub fn part(doc: &Document, scene: &mut Scene, id: Id, spec: &Value, name: &str) -> Option<Id> {
    let given = spec["parts"][name].as_str();
    let usual = USUAL.iter().find(|(part, _)| *part == name).map_or(&[][..], |(_, names)| names);
    let fits = |layer: &str| given.map_or_else(|| usual.contains(&layer.trim().to_lowercase().as_str()), |given| layer == given);
    // The nearest one, level by level.
    let mut level = scene.children(doc, id);
    while !level.is_empty() {
        if let Some(found) = level.iter().find(|id| scene.node(doc, **id).is_some_and(|n| fits(&n.name))) {
            return Some(*found);
        }
        level = level.into_iter().flat_map(|id| scene.children(doc, id)).collect();
    }
    None
}

/// The first text below a layer, not looking into `except`.
pub fn first_text(doc: &Document, scene: &mut Scene, id: Id, except: Option<Id>) -> Option<Id> {
    let node = scene.node(doc, id).filter(|_| Some(id) != except)?;
    if node.text().is_some() {
        return Some(id);
    }
    scene.children(doc, id).into_iter().find_map(|child| first_text(doc, scene, child, except))
}

/// The text of a control that shows its value, not the one in `except`.
pub fn label(doc: &Document, scene: &mut Scene, id: Id, spec: &Value, except: Option<Id>) -> Option<Id> {
    let named = if except.is_none() || spec["parts"]["text"].is_string() { part(doc, scene, id, spec, "text") } else { None };
    named.and_then(|at| first_text(doc, scene, at, None)).or_else(|| first_text(doc, scene, id, except))
}

/// Whether a field shows a value in the design, and not its placeholder.
pub fn holds_value(spec: &Value, characters: &str) -> bool {
    spec["placeholder"].is_string() || spec["kind"] == "NUMBER_FIELD" && characters.trim().parse::<f64>().is_ok()
}

/// The names of all parts.
pub fn parts() -> impl Iterator<Item = &'static str> {
    USUAL.iter().map(|(name, _)| *name)
}

/// Every value of a variant or boolean property that says something, with what it shows.
pub fn looks(doc: &Document, scene: &mut Scene, id: Id, spec: &Value) -> Vec<(String, String, Look)> {
    choices(doc, scene, id).into_iter().filter_map(|(property, value)| meaning(spec, &property, &value).map(|look| (property, value, look))).collect()
}

/// Every value of the variant and boolean properties of a component or an instance.
pub fn choices(doc: &Document, scene: &mut Scene, id: Id) -> Vec<(String, String)> {
    let Some(main) = scene.node(doc, id).and_then(|n| n.instance().map(|i| i.main)).or_else(|| doc.get(id).filter(|n| n.component().is_some()).map(|n| n.id)) else { return Vec::new() };
    let flags = definitions(doc, main).into_iter().filter(|d| d.kind == PropKind::Bool);
    variants(doc, main).into_iter().chain(flags.flat_map(|d| ["true", "false"].map(|v| (d.name.to_string(), v.to_string())))).collect()
}

/// What the markup of a control says to assistive technology.
pub fn aria(doc: &Document, scene: &mut Scene, id: Id, spec: &Value) -> Vec<(&'static str, String)> {
    let on = shows(doc, scene, id, spec, Look::On).unwrap_or(false).to_string();
    let role = |name: &str| ("role", name.to_string());
    let (stop, closed) = (("tabindex", "0".to_string()), ("aria-expanded", "false".to_string()));
    let mut out = match spec["kind"].as_str().unwrap_or_default() {
        "BUTTON" => vec![role("button"), stop],
        "TOGGLE" => vec![role("button"), ("aria-pressed", on), stop],
        "SWITCH" => vec![role("switch"), ("aria-checked", on), stop],
        "CHECKBOX" => vec![role("checkbox"), ("aria-checked", on), stop],
        "RADIO" => vec![role("radio"), ("aria-checked", on), stop],
        "RADIO_GROUP" => vec![role("radiogroup")],
        "TOGGLE_GROUP" | "ACCORDION" | "COLLAPSIBLE" => vec![role("group")],
        "TAB" => vec![role("tab"), ("aria-selected", on), stop],
        kind @ ("SLIDER" | "PROGRESS") => {
            let mut out = vec![role(if kind == "SLIDER" { "slider" } else { "progressbar" })];
            for (key, name, or) in [("min", "aria-valuemin", Some(0.0)), ("max", "aria-valuemax", Some(100.0)), ("value", "aria-valuenow", None)] {
                out.extend(spec[key].as_f64().or(or).map(|v| (name, v.to_string())));
            }
            out.extend((kind == "SLIDER").then_some(stop));
            out
        }
        "MENU" => vec![role("button"), ("aria-haspopup", "menu".into()), closed, stop],
        "SELECT" => vec![role("combobox"), closed, stop],
        "DIALOG" => vec![role("button"), ("aria-haspopup", "dialog".into()), stop],
        "POPOVER" => vec![role("button"), closed, stop],
        _ => Vec::new(),
    };
    if spec["disabled"] == true || shows(doc, scene, id, spec, Look::Disabled) == Some(true) {
        out.push(("aria-disabled", "true".into()));
    }
    out
}

/// Values that say something, with what each shows.
fn values(doc: &Document, main: Id, spec: &Value) -> Vec<(String, String, Look)> {
    variants(doc, main).into_iter().filter_map(|(p, v)| meaning(spec, &p, &v).map(|look| (p, v, look))).collect()
}

/// The values each property has among the variants of a set.
fn variants(doc: &Document, main: Id) -> Vec<(String, String)> {
    let Some(set) = set_of(doc, main) else { return Vec::new() };
    let mut out = Vec::new();
    for pair in doc.children(set).iter().flat_map(|id| variant_values(doc, *id)) {
        if !out.contains(&pair) {
            out.push(pair);
        }
    }
    out
}

fn meaning(spec: &Value, property: &str, value: &str) -> Option<Look> {
    if spec["property"] == property {
        let is = |key: &str| spec[key].as_str().map(|named| named == value);
        match (is("yes"), is("no")) {
            (Some(true), _) => return Some(Look::On),
            (_, Some(true)) => return Some(Look::Off),
            // The only other value, or one that says yes by itself.
            _ => {}
        }
        if let "true" | "yes" = value.to_lowercase().as_str() {
            return Some(Look::On);
        }
        if let "false" | "no" = value.to_lowercase().as_str() {
            return Some(Look::Off);
        }
    } else if spec["property"].is_string() && matches!(look_of(property, value), Some(Look::On | Look::Off)) {
        // Another property was chosen to say so.
        return None;
    }
    look_of(property, value)
}

/// The variant of the same set that shows a state, when it is another one.
pub fn variant(doc: &Document, main: Id, spec: &Value, shown: Shown) -> Option<Id> {
    let all = values(doc, main, spec);
    let mut properties: Vec<&String> = all.iter().map(|(p, _, _)| p).collect();
    properties.dedup();
    // Whether it is on matters more than where the pointer is, and not every pair is drawn.
    let wanted = |property: &&String| shown.looks().find_map(|look| all.iter().find(|(p, _, l)| p == *property && *l == look));
    let mut choices: Vec<_> = properties.iter().filter_map(wanted).collect();
    choices.sort_by_key(|(.., look)| !matches!(look, Look::On | Look::Off));
    let mut at = main;
    for (i, (property, value, _)) in choices.iter().enumerate() {
        let Some(next) = variant_with(doc, at, property, value) else { continue };
        let has = variant_values(doc, next);
        if choices[..i].iter().all(|(p, v, _)| has.iter().any(|(k, now)| k == p && now == v)) {
            at = next;
        }
    }
    (at != main).then_some(at)
}

/// Boolean properties that show a state, with the values they get.
pub fn assignments(doc: &Document, main: Id, spec: &Value, shown: Shown) -> Vec<(Id, PropValue)> {
    let mut out = Vec::new();
    for def in definitions(doc, main).into_iter().filter(|d| d.kind == PropKind::Bool) {
        let [yes, no] = ["true", "false"].map(|v| meaning(spec, &def.name, v));
        let first = shown.looks().find(|look| Some(*look) == yes || Some(*look) == no);
        if let Some(look) = first {
            out.push((def.id, PropValue::Bool(Some(look) == yes)));
        }
    }
    out
}

/// The value a property of a component has when an instance does not set it.
pub fn default_of(doc: &Document, main: Id, def: Id) -> Option<PropValue> {
    definitions(doc, main).into_iter().find(|d| d.id == def).and_then(|d| d.value)
}

/// Whether the variant or the properties of an instance show a look. None when they cannot.
pub fn shows(doc: &Document, scene: &mut Scene, id: Id, spec: &Value, wanted: Look) -> Option<bool> {
    let node = scene.node(doc, id)?;
    let instance = node.instance()?.clone();
    let now = variant_values(doc, instance.main);
    let mut known = None;
    for (property, value, look) in values(doc, instance.main, spec) {
        if look == wanted {
            let is_now = now.iter().any(|(p, v)| *p == property && *v == value);
            known = Some(known.unwrap_or(false) || is_now);
        }
    }
    for def in definitions(doc, instance.main).into_iter().filter(|d| d.kind == PropKind::Bool) {
        let is_true = |value: &PropValue| matches!(value, PropValue::Bool(true));
        let value = instance.assignments.iter().find(|a| a.def == def.id).map(|a| &a.value).or(def.value.as_ref()).is_some_and(is_true);
        for (name, holds) in [("true", value), ("false", !value)] {
            if meaning(spec, &def.name, name) == Some(wanted) {
                known = Some(known.unwrap_or(false) || holds);
            }
        }
    }
    known
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_of_designers_are_understood() {
        for (property, value, look) in [
            ("State", "Hover", Some(Look::Hover)),
            ("Checked", "True", Some(Look::On)),
            ("checked", "no", Some(Look::Off)),
            ("Disabled", "False", Some(Look::Rest)),
            ("Property 1", "Off", Some(Look::Off)),
            ("Icon", "True", None),
            ("Size", "Large", None),
        ] {
            assert_eq!(look_of(property, value), look, "{property}={value}");
        }
    }
}
