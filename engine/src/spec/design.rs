//! DESIGN.md: a spec whose front matter holds the colors, type and distances of the design, which
//! are the variables and text styles of the document.

use super::yaml;
use crate::{
    api::{Args, Object, create_collection, create_style, create_variable, list_modes, round, set_properties, set_variable, show_color, show_value, variables_of},
    color::{convert, within},
    doc::{Document, Result},
    edit::Tx,
    id::Id,
    import::css_color,
    node::*,
    scene::Library,
    text::attributes,
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc};

/// Parts of the front matter that stand for variables or styles.
pub const SECTIONS: [&str; 4] = ["colors", "typography", "rounded", "spacing"];

/// A variable or style with the place it has in the front matter.
struct Entry {
    section: &'static str,
    key: String,
    id: Id,
    value: Value,
    about: String,
}

fn first_mode(doc: &Document, variable: &Variable) -> Option<(Id, Id)> {
    let VarRef::Id(set) = variable.set else { return None };
    let modes = list_modes(doc.get(set)?.extra.variable_set.as_ref()?);
    Some((set, modes.first()?.0))
}

/// The value in the first mode, with variables behind it worked out.
fn resolved(doc: &Document, library: &Library, id: Id) -> Option<VarValue> {
    let mode = first_mode(doc, doc.get(id)?.extra.variable.as_ref()?)?;
    library.value(doc, &VarRef::Id(id), &vec![mode])
}

fn section_of(name: &str, kind: VarKind) -> Option<&'static str> {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    match kind {
        VarKind::Color => Some("colors"),
        VarKind::Float if has(&["radius", "rounded", "corner"]) => Some("rounded"),
        VarKind::Float if has(&["spac", "gap", "padding", "margin"]) => Some("spacing"),
        _ => None,
    }
}

/// `colors/primary` as `primary`, and any other name without signs that a reference cannot have.
fn key_of(name: &str, section: &str) -> String {
    let own = name.split_once('/').filter(|(first, _)| first.eq_ignore_ascii_case(section)).map_or(name, |s| s.1);
    let words = own.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-').filter(|w| !w.is_empty());
    words.collect::<Vec<_>>().join("-")
}

/// Colors of a document in the numbers of sRGB, which the format uses.
fn color_of(doc: &Document, color: Rgba) -> Value {
    show_color(within(color, doc.profile(), Profile::Srgb)).into()
}

/// Everything of the document that the front matter can hold. The rest is counted.
fn entries(doc: &Document) -> (Vec<Entry>, usize) {
    let library = Library::new(doc);
    let (mut out, mut left): (Vec<Entry>, usize) = (Vec::new(), 0);
    let add = |out: &mut Vec<Entry>, section, name: &str, id, value, about: &str| {
        let plain = key_of(name, section);
        let is_free = |key: &String| out.iter().all(|e| e.section != section || e.key != *key);
        let key = std::iter::once(plain.clone()).chain((2..).map(|n| format!("{plain}-{n}"))).find(is_free).unwrap_or(plain);
        out.push(Entry { section, key, id, value, about: about.to_owned() });
    };
    let sets: Vec<Id> = doc.nodes().filter(|n| n.kind == Kind::VariableSet).map(|n| n.id).collect();
    for id in sets.into_iter().flat_map(|set| variables_of(doc, set)) {
        let Some((node, variable)) = doc.get(id).and_then(|n| Some((n, n.extra.variable.as_ref()?))) else { continue };
        let value = match resolved(doc, &library, id) {
            Some(VarValue::Color(color)) => color_of(doc, color),
            Some(VarValue::Float(size)) => format!("{}px", round(size)).into(),
            _ => Value::Null,
        };
        match section_of(&node.name, variable.kind).filter(|_| !value.is_null()) {
            Some(section) => add(&mut out, section, &node.name, id, value, &variable.description),
            None => left += 1,
        }
    }
    for node in doc.nodes().filter(|n| n.extra.style_kind == StyleKind::Text) {
        let Some(text) = node.text() else { continue };
        add(&mut out, "typography", &node.name, node.id, typeface(&text.style).into(), "");
    }
    // A variable that takes its value from another one names it.
    let places: BTreeMap<Id, String> = out.iter().map(|e| (e.id, format!("{{{}.{}}}", e.section, e.key))).collect();
    for entry in &mut out {
        let Some(variable) = doc.get(entry.id).and_then(|n| n.extra.variable.as_ref()) else { continue };
        let Some((_, mode)) = first_mode(doc, variable) else { continue };
        if let Some((_, VarValue::Alias(VarRef::Id(target)))) = variable.values.iter().find(|v| v.0 == mode)
            && let Some(place) = places.get(target)
        {
            entry.value = place.clone().into();
        }
    }
    (out, left)
}

fn typeface(style: &Style) -> Object {
    let mut out = Object::from_iter([
        ("fontFamily".to_owned(), Value::from(&*style.font.family)),
        ("fontSize".to_owned(), format!("{}px", round(style.size)).into()),
        ("fontWeight".to_owned(), (attributes(&style.font.style).0.value() as u16).into()),
    ]);
    match style.line_height.unit {
        Unit::Raw => drop(out.insert("lineHeight".into(), round(style.line_height.value))),
        Unit::Pixels => drop(out.insert("lineHeight".into(), format!("{}px", round(style.line_height.value)).into())),
        // A share of what the font asks for cannot be said.
        Unit::Percent => {}
    }
    let gap = style.letter_spacing;
    if gap.value != 0.0 {
        let text = if gap.unit == Unit::Pixels { format!("{}px", round(gap.value)) } else { format!("{}em", round(if gap.unit == Unit::Percent { gap.value / 100.0 } else { gap.value })) };
        out.insert("letterSpacing".into(), text.into());
    }
    out
}

/// A number with its unit, as in `48px`, `1.5rem`, `-0.02em` or `120%`.
fn measure(value: &Value) -> Option<(f64, &str)> {
    if let Some(number) = value.as_f64() {
        return Some((number, ""));
    }
    let text = value.as_str()?.trim();
    let end = text.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(text.len());
    Some((text[..end].trim().parse().ok()?, &text[end..]))
}

fn pixels(value: &Value) -> Option<f64> {
    match measure(value)? {
        (n, "" | "px") => Some(n),
        (n, "rem" | "em") => Some(n * 16.0),
        (n, "pt") => Some(n * 4.0 / 3.0),
        _ => None,
    }
}

/// Text properties of a typeface, or nothing when one of them cannot be read.
fn type_props(value: &Value) -> Option<Object> {
    let mut out = Object::new();
    for (key, value) in value.as_object()? {
        let (key, value) = match key.as_str() {
            "fontFamily" => {
                let first = value.as_str()?.split(',').next()?.trim().trim_matches(['"', '\'']);
                (key.as_str(), first.into())
            }
            "fontSize" => (key.as_str(), pixels(value)?.into()),
            "fontWeight" => {
                let named = value.as_str().filter(|t| t.parse::<f64>().is_err()).map(|name| f64::from(attributes(name).0.value()));
                (key.as_str(), named.or_else(|| measure(value).map(|m| m.0))?.into())
            }
            "lineHeight" | "letterSpacing" => match measure(value)? {
                (n, "px") => (key.as_str(), n.into()),
                (n, "%") => (key.as_str(), format!("{n}%").into()),
                (n, "rem") => (key.as_str(), (n * 16.0).into()),
                (n, "") if key == "letterSpacing" => (key.as_str(), n.into()),
                (n, "" | "em") => (key.as_str(), format!("{}%", (n * 1e5).round() / 1e3).into()),
                _ => return None,
            },
            // Features of a font are not kept.
            _ => continue,
        };
        out.insert(key.into(), value);
    }
    (!out.is_empty()).then_some(out)
}

/// One way to write a value, so that `#fff` and `#FFFFFF` count as the same.
fn normal(section: &str, value: &Value) -> Option<Value> {
    if let Some(inner) = value.as_str().and_then(|t| t.strip_prefix('{')?.strip_suffix('}')) {
        let (first, rest) = inner.trim().split_once('.')?;
        return Some(json!({"section": first, "key": rest.replace(['.', '/', ' '], "-")}));
    }
    match section {
        "colors" => css_color(value.as_str()?).map(|c| c.strip_suffix("FF").map_or(c.clone(), str::to_owned).into()),
        "typography" => type_props(value).map(Value::Object),
        _ => pixels(value).map(|n| round(n as f32)),
    }
}

/// Values by key. Those in groups are named like `gray-100`.
fn flat<'a>(section: &str, given: &'a Object, path: &str, out: &mut Vec<(String, &'a Value)>) {
    for (key, value) in given {
        let name = if path.is_empty() { key.clone() } else { format!("{path}-{key}") };
        match value.as_object() {
            Some(inner) if section != "typography" => flat(section, inner, &name, out),
            _ => out.push((key_of(&name, section), value)),
        }
    }
}

fn section<'a>(front: &'a Value, name: &str) -> Vec<(String, &'a Value)> {
    let mut out = Vec::new();
    if let Some(given) = front.get(name).and_then(Value::as_object) {
        flat(name, given, "", &mut out);
    }
    out
}

pub fn is_design(front: &Value) -> bool {
    SECTIONS.iter().any(|name| front.get(name).is_some_and(Value::is_object))
}

/// Bring the variables and styles of the document to what the front matter says. What it leaves
/// out stays as it is.
pub fn apply(tx: &mut Tx, front: &Value) -> Result<Value> {
    let known = entries(tx.doc).0;
    let find = |section: &str, key: &str| known.iter().find(|e| e.section == section && e.key == key);
    let mut set = known.iter().find_map(|e| match tx.doc.get(e.id)?.extra.variable.as_ref()?.set {
        VarRef::Id(id) => Some(id),
        VarRef::Key(_) => None,
    });
    let (mut created, mut changed, mut unread) = (0, 0, Vec::new());
    let mut ids: BTreeMap<(String, String), Id> = known.iter().map(|e| ((e.section.to_owned(), e.key.clone()), e.id)).collect();
    let mut values = Vec::new();
    for name in SECTIONS {
        for (key, value) in section(front, name) {
            let Some(value) = normal(name, value) else {
                unread.push(format!("{name}.{key}"));
                continue;
            };
            let old = find(name, &key);
            if old.is_some_and(|e| normal(name, &e.value).as_ref() == Some(&value)) {
                continue;
            }
            if name == "typography" {
                let Some(props) = value.as_object().filter(|p| !p.contains_key("section")) else {
                    unread.push(format!("{name}.{key}"));
                    continue;
                };
                match old {
                    Some(old) => set_properties(tx, old.id, props)?,
                    None => {
                        let given = Object::from_iter([("type".to_owned(), json!("TEXT")), ("name".to_owned(), format!("typography/{key}").into())]);
                        create_style(tx, Args(&given.into_iter().chain(props.clone()).collect()))?;
                    }
                }
            } else {
                if old.is_none() {
                    let home = match set {
                        Some(home) => home,
                        None => create_collection(tx, front["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("Design"), &[])?,
                    };
                    set = Some(home);
                    let kind = if name == "colors" { "COLOR" } else { "FLOAT" };
                    let given = json!({"collection": home.to_string(), "name": format!("{name}/{key}"), "type": kind});
                    let id = create_variable(tx, Args(given.as_object().unwrap_or(&Object::new())))?;
                    ids.insert((name.to_owned(), key.clone()), id);
                }
                values.push((name, key, value));
            }
            *(if old.is_some() { &mut changed } else { &mut created }) += 1;
        }
    }
    // A value may name one that comes later, so all have to exist by now.
    for (name, key, value) in values {
        let id = ids[&(name.to_owned(), key.clone())];
        let given = match (value.get("section").and_then(Value::as_str), value.as_str()) {
            (Some(section), _) => {
                let target = ids.get(&(section.to_owned(), value["key"].as_str().unwrap_or_default().to_owned()));
                match target {
                    Some(target) => json!({"alias": target.to_string()}),
                    None => {
                        unread.push(format!("{name}.{key}"));
                        continue;
                    }
                }
            }
            (None, Some(color)) => {
                let [r, g, b, a] = convert(crate::api::hex(color).ok_or("a color cannot be read")?, Profile::Srgb, tx.doc.profile()).0.map(|v| v.clamp(0.0, 1.0));
                json!({"r": r, "g": g, "b": b, "a": a})
            }
            _ => value,
        };
        set_variable(tx, id, Args(&Object::from_iter([("value".to_owned(), given)])))?;
    }
    Ok(json!({"created": created, "changed": changed, "unread": unread}))
}

/// The front matter with the variables and styles as they are now. Everything else in it, and
/// each part that still says the same, stays as it was written.
pub fn front(doc: &Document, old: &str) -> String {
    let all = entries(doc).0;
    let is_same = |name: &str, lines: &str| {
        let Ok(value) = yaml::read(lines) else { return false };
        let read = |(key, value): (String, &Value)| Some((key, normal(name, value)?));
        let was: Option<BTreeMap<String, Value>> = section(&value, name).into_iter().map(read).collect();
        let is: Option<BTreeMap<String, Value>> = all.iter().filter(|e| e.section == name).map(|e| read((e.key.clone(), &e.value))).collect();
        was.is_some() && was == is
    };
    let made = |name: &str| {
        let inside: Object = all.iter().filter(|e| e.section == name).map(|e| (e.key.clone(), e.value.clone())).collect();
        if inside.is_empty() { String::new() } else { yaml::write(&Object::from_iter([(name.to_owned(), inside.into())]), 0) }
    };
    let mut seen = Vec::new();
    let mut out = String::new();
    for (key, lines) in yaml::parts(old) {
        let known = key.as_deref().and_then(|key| SECTIONS.iter().find(|s| **s == key));
        seen.extend(known);
        out += &known.filter(|name| !is_same(name, &lines)).map_or(lines, |name| made(name));
    }
    let missing: String = SECTIONS.iter().filter(|name| !seen.contains(name)).map(|name| made(name)).collect();
    // References to colors read better below them.
    match out.starts_with("components:").then_some(0).or_else(|| out.find("\ncomponents:").map(|at| at + 1)) {
        Some(at) => format!("{}{missing}{}", &out[..at], &out[at..]),
        None => out + &missing,
    }
}

/// A body for documents that have none: what there is, by section.
pub fn body(doc: &Document, name: &str) -> String {
    let all = entries(doc).0;
    let mut out = format!("# {}\n", super::words::write(&plain(name)));
    for (section, title) in [("colors", "Colors"), ("typography", "Typography"), ("spacing", "Layout"), ("rounded", "Shapes")] {
        let rows: Vec<_> = all.iter().filter(|e| e.section == section).collect();
        if rows.is_empty() {
            continue;
        }
        out += &format!("\n## {title}\n\n");
        for entry in rows {
            let value = match &entry.value {
                Value::Object(face) => format!("{} {} {}", face["fontFamily"].as_str().unwrap_or_default(), face["fontSize"].as_str().unwrap_or_default(), face["fontWeight"]),
                value => value.as_str().unwrap_or_default().to_owned(),
            };
            let about = if entry.about.is_empty() { String::new() } else { format!(" {}", super::words::write(&plain(&entry.about))) };
            out += &format!("- **{}** (`{value}`){about}\n", super::words::write(&plain(&entry.key)));
        }
    }
    out
}

fn plain(text: &str) -> super::words::Words {
    let mut words = super::words::Words::default();
    words.push(&text.split_whitespace().collect::<Vec<_>>().join(" "), &Default::default());
    words
}

/// How many variables have no place in the format.
pub fn left_out(doc: &Document) -> usize {
    entries(doc).1
}

/// Id, name and value of the variables of a collection, or of all.
pub fn rows(doc: &Document, collection: Option<&str>) -> Vec<(String, String, Value)> {
    let library = Library::new(doc);
    let is_wanted = |n: &&Arc<Node>| n.kind == Kind::VariableSet && collection.is_none_or(|name| *n.name == *name);
    let mut sets: Vec<Id> = doc.nodes().filter(is_wanted).map(|n| n.id).collect();
    sets.sort_unstable();
    let one = |id: Id| Some((id.to_string(), doc.get(id)?.name.to_string(), show_value(&resolved(doc, &library, id)?)));
    sets.into_iter().flat_map(|set| variables_of(doc, set)).filter_map(one).collect()
}
