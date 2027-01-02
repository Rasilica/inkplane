//! A module of stories. They either show the design with React, or supply args to a team's component.

use super::{Builder, Code, Found, MOST, is_drawn, markup};
use crate::{
    api::{Object, component_values},
    doc::{Document, Result},
    edit::{Editor, set_of, variant_values},
    id::Id,
    node::{Kind, Node},
    render::Renderer,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::{BTreeMap, BTreeSet}, fmt::Write as _, sync::Arc};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    from: String,
    name: String,
    #[serde(default)]
    props: BTreeMap<String, String>,
}

fn safe_key(key: &str) -> bool {
    !key.is_empty() && !matches!(key, "prototype" | "constructor" | "__proto__" | "key" | "ref" | "dangerouslySetInnerHTML")
}

impl Binding {
    fn read(input: &Value) -> Result<Self> {
        let link: Self = serde_json::from_value(input.clone()).map_err(|_| "component needs from, name and optional props")?;
        let module = link.from.strip_prefix("./").unwrap_or(&link.from);
        let valid_path = module.split('/').all(|part| !matches!(part, "" | "." | "..")
            && part.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_@.".contains(&c)));
        if !valid_path || module.starts_with('.') || link.name != "default" && !link.name.starts_with(|c: char| c.is_ascii_uppercase())
            || !link.name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        {
            return Err("use a package or ./path and the name of an exported component, or `default`".into());
        }
        Ok(link)
    }

    fn arguments(&self, doc: &Document, node: &Node) -> Result<Object> {
        if node.instance().is_none() && node.component().is_none() {
            return Err("choose a component, a set or an instance to bind".into());
        }
        let values = component_values(doc, node);
        if let Some(unknown) = self.props.keys().find(|name| !values.contains_key(*name)) {
            return Err(format!("unknown design property `{unknown}`"));
        }
        let mut props = Object::new();
        for (name, value) in values {
            let key = self.props.get(&name).unwrap_or(&name);
            if !safe_key(key) || props.insert(key.clone(), value).is_some() {
                return Err(format!("reserved or duplicate prop `{key}`"));
            }
        }
        Ok(props)
    }
}

/// A page contributes its visible components. An explicit selection can also show ordinary layers.
fn layers(b: &mut Builder, ids: &[Id]) -> Result<Vec<Arc<Node>>> {
    let mut todo: Vec<_> = ids.iter().rev().map(|&id| (id, false)).collect();
    let mut seen = BTreeSet::new();
    let mut parts = Vec::new();
    while let Some((id, searching)) = todo.pop() {
        let node = b.node(id).ok_or("this layer does not exist")?;
        if !is_drawn(&node) {
            continue;
        }
        let set = node.component().is_some_and(|c| c.is_set);
        if node.kind == Kind::Page || (searching && node.component().is_none()) {
            if node.kind != Kind::Instance {
                todo.extend(b.ed.doc.children(id).iter().rev().map(|&id| (id, true)));
            }
        } else if set {
            todo.extend(b.ed.doc.children(id).iter().rev().filter(|id| b.ed.doc.get(**id).is_some_and(|n| n.component().is_some())).map(|&id| (id, false)));
        } else if seen.insert(id) {
            if parts.len() == MOST {
                return Err("too many stories; select fewer components".into());
            }
            parts.push(node);
        }
    }
    if parts.is_empty() {
        return Err("select a visible layer or a page with components".into());
    }
    Ok(parts)
}

/// A switch is unambiguous only if all variants offer the same axes and distinct values.
fn controls(doc: &Document, layers: &[Arc<Node>], names: &[String]) -> Vec<Object> {
    if let Some(set) = set_of(doc, layers[0].id)
        && layers.iter().all(|n| n.parent == set)
    {
        let mut seen = BTreeSet::new();
        let rows: Vec<Object> = layers.iter().map(|n| variant_values(doc, n.id).into_iter().map(|(k, v)| (k, v.into())).collect()).collect();
        let keys = rows[0].keys();
        if !rows[0].is_empty() && keys.clone().all(|k| safe_key(k))
            && rows.iter().all(|row| row.keys().eq(keys.clone()) && seen.insert(json!(row).to_string()))
        {
            return rows;
        }
    }
    names.iter().map(|name| Object::from_iter([("Variant".into(), name.as_str().into())])).collect()
}

fn labels(layers: &[Arc<Node>]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    layers.iter().enumerate().map(|(i, node)| {
        let mut name = node.name.trim().to_owned();
        if name.is_empty() {
            name = format!("Story {}", i + 1);
        }
        while !seen.insert(name.clone()) {
            let _ = write!(name, " ({})", i + 1);
        }
        name
    }).collect()
}

fn previews(b: &mut Builder, layers: &[Arc<Node>], rows: &[Object], tailwind: bool, out: &mut String) -> Result<()> {
    let mut types = Object::new();
    let mut keys = Vec::new();
    for key in rows[0].keys() {
        let mut seen = BTreeSet::new();
        let options: Vec<_> = rows.iter().map(|row| &row[key]).filter(|v| seen.insert(v.as_str())).collect();
        types.insert(key.clone(), json!({"control":"select", "options":options}));
        keys.push(format!("args[{}]", json!(key)));
    }
    let _ = writeln!(out, "  argTypes: {},\n  render: (args) => {{\n    switch (JSON.stringify([{}])) {{", Value::Object(types), keys.join(", "));
    for (layer, row) in layers.iter().zip(rows) {
        let key = json!(row.values().collect::<Vec<_>>()).to_string();
        let root = b.root(&[layer.id])?;
        let prefix = format!("ink-{}-{}-", layer.id.session, layer.id.local);
        let body = markup::story(&root, tailwind, prefix);
        let _ = writeln!(out, "      case {}: return (\n    {body}\n      )", json!(key));
    }
    out.push_str("      default: throw new Error('No design for this combination of properties')\n    }\n  },\n");
    Ok(())
}

/// `preview` names the module with the preview of a project that writes its stories in CSF 4.
pub fn stories(ed: &mut Editor, renderer: &mut Renderer, ids: &[Id], tailwind: bool, component: Option<&Value>, preview: Option<&str>) -> Result<Code> {
    let found = Found { embed: true, pictures: Vec::new(), notes: Vec::new() };
    let mut b = Builder { ed, renderer, found, count: 0, field: None, is_css: false };
    let link = component.map(Binding::read).transpose()?;
    let layers = layers(&mut b, ids)?;
    let names = labels(&layers);
    let title = if let [id] = ids { b.node(*id).map(|n| n.name.to_string()) } else { None };
    let title = title.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "Selection".into());
    let mut text = String::new();
    if let Some(link) = &link {
        let name = if link.name == "default" { "Component".to_owned() } else { format!("{{ {} as Component }}", link.name) };
        let _ = writeln!(text, "import {name} from {}", json!(link.from));
    } else {
        text.push_str("import * as React from 'react'\n");
    }
    let (start, end, story, close) = match preview {
        Some(path) => {
            let _ = writeln!(text, "import preview from {}", json!(path));
            ("const meta = preview.meta({", "})", "meta.story(", ")")
        }
        None => ("export default {", "}", "", ""),
    };
    // CSF cannot derive an id from punctuation, and layer names need not be unique.
    let first = if let [id] = ids { *id } else { layers[0].id };
    let id = format!("inkplane-{}-{}-{}", markup::slug(&title), first.session, first.local);
    let _ = writeln!(text, "\n{start}\n  title: {},\n  id: {},", json!(title), json!(id));
    let rows = if let Some(link) = link {
        text.push_str("  component: Component,\n");
        layers.iter().map(|node| link.arguments(&b.ed.doc, node)).collect::<Result<_>>()?
    } else {
        let rows = controls(&b.ed.doc, &layers, &names);
        previews(&mut b, &layers, &rows, tailwind, &mut text)?;
        rows
    };
    let _ = writeln!(text, "{end}");
    for (i, (name, args)) in names.into_iter().zip(rows).enumerate() {
        let _ = writeln!(text, "\nexport const Story{} = {story}{{ name: {}, args: {} }}{close}", i + 1, json!(name), Value::Object(args));
    }
    Ok(Code { text, pictures: b.found.pictures, notes: b.found.notes })
}
