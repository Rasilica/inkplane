//! Design tokens in the format of the W3C community group, to and from variables and styles.

use crate::export::code::slug;
use super::{args::Args, paint::var_name, shared, value::*, write};
use crate::{
    doc::{Document, Result},
    edit::Tx,
    id::Id,
    node::*,
    scene::Library,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Deepest nesting of token groups.
const DEPTH: usize = 32;

struct Token<'a> {
    name: String,
    kind: &'a str,
    value: &'a Value,
}

fn flatten<'a>(group: &'a Object, path: &str, kind: &'a str, depth: usize, out: &mut Vec<Token<'a>>) -> Result<()> {
    if depth > DEPTH {
        return Err("the tokens are nested too deeply".into());
    }
    let kind = group.get("$type").and_then(Value::as_str).unwrap_or(kind);
    if let Some(value) = group.get("$value") {
        out.push(Token { name: path.to_owned(), kind, value });
        return Ok(());
    }
    for (key, value) in group.iter().filter(|(key, _)| !key.starts_with('$')) {
        let Some(inner) = value.as_object() else { return Err(format!("the token {path}/{key} has no $value")) };
        let name = if path.is_empty() { key.clone() } else { format!("{path}/{key}") };
        flatten(inner, &name, kind, depth + 1, out)?;
    }
    Ok(())
}

/// The path in an alias such as `{color.primary}`.
fn alias(value: &Value) -> Option<String> {
    let inner = value.as_str()?.strip_prefix('{')?.strip_suffix('}')?;
    Some(inner.replace('.', "/"))
}

/// Pixels in `16`, `"16px"`, `"1rem"` or `{"value": 16, "unit": "px"}`.
fn dimension(value: &Value) -> Option<f64> {
    if let Some(number) = value.as_f64() {
        return Some(number);
    }
    if let Some(size) = value.get("value").and_then(Value::as_f64) {
        let rem = value.get("unit").and_then(Value::as_str) == Some("rem");
        return Some(if rem { size * 16.0 } else { size });
    }
    let text = value.as_str()?.trim();
    match text.strip_suffix("rem") {
        Some(rem) => rem.trim().parse::<f64>().ok().map(|n| n * 16.0),
        None => text.trim_end_matches("px").trim().parse().ok(),
    }
}

fn token_color(value: &Value) -> Option<Value> {
    if value.is_string() {
        return Some(value.clone());
    }
    let hex = value.get("hex").and_then(Value::as_str)?;
    let alpha = value.get("alpha").and_then(Value::as_f64).unwrap_or(1.0);
    let color = super::value::hex(hex)?.alpha(alpha as f32);
    Some(show_color(color).into())
}

/// Variable type and plain value of a simple token. `None` for one that becomes a style.
fn plain(token: &Token) -> Result<Option<(VarKind, Value)>> {
    let wrong = || format!("the value of the token {} is not a {}", token.name, token.kind);
    let target = alias(token.value).map(|path| json!({"alias": path}));
    let number = || target.clone().or_else(|| dimension(token.value).map(Value::from)).ok_or_else(wrong);
    let word = |v: &Value| match v {
        Value::Array(list) => list.first().and_then(Value::as_str).map(Value::from),
        other => other.as_str().map(Value::from),
    };
    Ok(Some(match token.kind {
        "color" => (VarKind::Color, target.or_else(|| token_color(token.value)).ok_or_else(wrong)?),
        "dimension" | "number" | "duration" | "fontWeight" if token.kind != "fontWeight" || !token.value.is_string() => (VarKind::Float, number()?),
        "fontFamily" | "string" | "fontWeight" => (VarKind::String, target.or_else(|| word(token.value)).ok_or_else(wrong)?),
        "boolean" => (VarKind::Boolean, target.unwrap_or_else(|| token.value.clone())),
        "typography" | "shadow" => return Ok(None),
        "" => match token.value {
            Value::Bool(_) => (VarKind::Boolean, token.value.clone()),
            Value::Number(_) => (VarKind::Float, token.value.clone()),
            Value::String(text) if hex(text).is_some() => (VarKind::Color, token.value.clone()),
            Value::String(_) if target.is_none() => (VarKind::String, token.value.clone()),
            _ => return Err(format!("the token {} needs a $type", token.name)),
        },
        other => return Err(format!("the token {} has the type {other}, which is not supported", token.name))
    }))
}

/// Create or update variables and styles from tokens. `modes` gives each mode its own tokens.
pub fn apply(tx: &mut Tx, args: Args) -> Result<Value> {
    let name = args.maybe_text("collection")?.unwrap_or("Tokens");
    let groups: Vec<(&str, &Object)> = if args.get("modes").is_some() {
        args.object("modes")?.iter().map(|(mode, tokens)| Ok((mode.as_str(), object(tokens, mode)?))).collect::<Result<_>>()?
    } else {
        vec![(args.maybe_text("mode")?.unwrap_or("Default"), args.object("tokens")?)]
    };
    let known = tx.doc.nodes().find(|n| n.kind == Kind::VariableSet && *n.name == *name).map(|n| n.id);
    let set = match known {
        Some(set) => set,
        None => shared::create_collection(tx, name, &groups.iter().map(|g| g.0).collect::<Vec<_>>())?,
    };
    let (mut variables, mut styles) = (0, 0);
    for (mode, group) in groups {
        let known = tx.doc.need(set)?.extra.variable_set.clone().unwrap_or_default();
        if shared::modes(&known).iter().all(|(_, name)| **name != *mode) {
            shared::edit_mode(tx, Args(&Object::from_iter([("collection".into(), set.to_string().into()), ("name".into(), mode.into())])))?;
        }
        let mut tokens = Vec::new();
        flatten(group, "", "", 0, &mut tokens)?;
        let mut simple = Vec::new();
        for token in &tokens {
            match plain(token)? {
                Some((kind, value)) => simple.push((token, kind, value)),
                None => {
                    style(tx, token)?;
                    styles += 1;
                }
            }
        }
        variables += simple.len();
        // Aliases may point ahead, so every variable has to exist before values are set.
        let mut ids: BTreeMap<String, Id> =
            shared::variables(tx.doc, set).into_iter().filter_map(|id| Some((tx.doc.get(id)?.name.to_string(), id))).collect();
        for (token, kind, _) in &simple {
            if !ids.contains_key(&token.name) {
                let given = json!({"collection": set.to_string(), "name": token.name, "type": kind.public()});
                ids.insert(token.name.clone(), shared::create_variable(tx, Args(object(&given, "variable")?))?);
            }
        }
        for (token, _, value) in simple {
            let value = match value.get("alias").and_then(Value::as_str) {
                Some(path) => json!({"alias": ids.get(path).map(Id::to_string).ok_or_else(|| format!("the token {} names {path}, which does not exist", token.name))?}),
                None => value,
            };
            let given = json!({"values": {mode: value}});
            shared::set_variable(tx, ids[&token.name], Args(object(&given, "values")?))?;
        }
    }
    Ok(json!({"collection": set.to_string(), "variables": variables, "styles": styles}))
}

fn style(tx: &mut Tx, token: &Token) -> Result<()> {
    let mut props = Object::new();
    let kind = if token.kind == "typography" {
        let given = object(token.value, &token.name)?;
        for (from, to) in [("fontFamily", "fontFamily"), ("fontSize", "fontSize"), ("fontWeight", "fontWeight"), ("letterSpacing", "letterSpacing"), ("lineHeight", "lineHeight")] {
            let Some(value) = given.get(from) else { continue };
            let value = match (from, dimension(value)) {
                // A bare line height is a multiple of the font size.
                ("lineHeight", Some(times)) if value.is_number() => format!("{}%", times * 100.0).into(),
                ("fontFamily", _) => value.as_array().and_then(|l| l.first()).unwrap_or(value).clone(),
                (_, Some(size)) => size.into(),
                _ => return Err(format!("the {from} of the token {} cannot be read", token.name)),
            };
            props.insert(to.into(), value);
        }
        StyleKind::Text
    } else {
        let shadows = token.value.as_array().map_or_else(|| std::slice::from_ref(token.value), Vec::as_slice);
        let mut effects = Vec::with_capacity(shadows.len());
        for shadow in shadows {
            let part = |key: &str| shadow.get(key).and_then(dimension).unwrap_or(0.0);
            let color = shadow.get("color").and_then(token_color).ok_or_else(|| format!("the shadow {} has no color", token.name))?;
            let inset = shadow.get("inset").and_then(Value::as_bool).unwrap_or(false);
            effects.push(json!({
                "type": if inset { "INNER_SHADOW" } else { "DROP_SHADOW" },
                "color": color,
                "offset": {"x": part("offsetX"), "y": part("offsetY")},
                "radius": part("blur"),
                "spread": part("spread"),
            }));
        }
        props.insert("effects".into(), effects.into());
        StyleKind::Effect
    };
    let known = tx.doc.nodes().find(|n| n.extra.style_kind == kind && *n.name == *token.name).map(|n| n.id);
    match known {
        Some(id) => write::set(tx, id, &props),
        None => {
            props.insert("name".into(), token.name.clone().into());
            props.insert("type".into(), kind.public().into());
            shared::create_style(tx, Args(&props)).map(|_| ())
        }
    }
}

fn put(tree: &mut Object, path: &str, value: Value) {
    match path.split_once('/') {
        None => {
            tree.insert(path.into(), value);
        }
        Some((first, rest)) => {
            let inner = tree.entry(first).or_insert_with(|| json!({}));
            if let Some(inner) = inner.as_object_mut() {
                put(inner, rest, value);
            }
        }
    }
}

/// Variables as tokens, one tree per collection and mode.
pub fn export(doc: &Document) -> Value {
    let library = Library::new(doc);
    let mut out = Object::new();
    for set in doc.nodes().filter(|n| n.kind == Kind::VariableSet) {
        let Some(info) = set.extra.variable_set.as_ref() else { continue };
        let mut by_mode = Object::new();
        for (mode, mode_name) in shared::modes(info) {
            let mut tree = Object::new();
            for id in shared::variables(doc, set.id) {
                let Some(node) = doc.get(id) else { continue };
                let Some(variable) = node.extra.variable.as_ref() else { continue };
                let Some(value) = in_mode(doc, &library, set.id, mode, id, variable) else { continue };
                let kind = match variable.kind {
                    VarKind::Color => "color",
                    VarKind::Float => "number",
                    VarKind::String => "string",
                    VarKind::Boolean => "boolean",
                };
                put(&mut tree, &node.name, json!({"$type": kind, "$value": token_value(doc, &value)}));
            }
            by_mode.insert(mode_name.to_string(), tree.into());
        }
        out.insert(set.name.to_string(), by_mode.into());
    }
    out.into()
}

/// The value for `mode`. Tokens cannot say a calculation, so its result stands for it.
fn in_mode(doc: &Document, library: &Library, set: Id, mode: Id, id: Id, variable: &Variable) -> Option<VarValue> {
    match &variable.values.iter().find(|entry| entry.0 == mode)?.1 {
        VarValue::Made(_) => library.value(doc, &VarRef::Id(id), &vec![(set, mode)]),
        value => Some(value.clone()),
    }
}

fn token_value(doc: &Document, value: &VarValue) -> Value {
    match value {
        VarValue::Alias(target) => {
            let name = match target {
                VarRef::Id(id) => doc.get(*id).map(|n| n.name.replace('/', ".")),
                VarRef::Key(_) => None,
            };
            format!("{{{}}}", name.unwrap_or_else(|| var_name(target))).into()
        }
        other => shared::show_value(other),
    }
}

/// Variables as CSS custom properties. The first mode is the default, others follow a selector.
pub fn css(doc: &Document) -> String {
    let library = Library::new(doc);
    let mut out = String::new();
    for set in doc.nodes().filter(|n| n.kind == Kind::VariableSet) {
        let Some(info) = set.extra.variable_set.as_ref() else { continue };
        for (index, (mode, mode_name)) in shared::modes(info).into_iter().enumerate() {
            out += &if index == 0 { ":root {\n".to_owned() } else { format!("[data-theme=\"{}\"] {{\n", slug(&mode_name)) };
            for id in shared::variables(doc, set.id) {
                let Some(node) = doc.get(id) else { continue };
                let Some(value) = node.extra.variable.as_ref().and_then(|v| in_mode(doc, &library, set.id, mode, id, v)) else { continue };
                let text = match &value {
                    VarValue::Alias(VarRef::Id(target)) => format!("var(--{})", doc.get(*target).map_or_else(String::new, |n| slug(&n.name))),
                    VarValue::String(s) => serde_json::to_string(&**s).unwrap_or_default(),
                    other => shared::show_value(other).to_string().trim_matches('"').to_owned(),
                };
                out += &format!("  --{}: {text};\n", slug(&node.name));
            }
            out += "}\n";
        }
    }
    out
}
