//! Styles, variable collections and design tokens.

use super::{args::Args, create::shared_page, paint::*, read::type_name, value::*, write};
use crate::{
    doc::{Document, Result},
    edit::{Editor, Tx, set_of},
    formula::Calc,
    id::Id,
    node::*,
    order,
    scene::{Library, Modes},
};
use serde_json::{Value, json};
use std::{collections::{BTreeMap, BTreeSet}, sync::Arc};

pub fn create_style(tx: &mut Tx, args: Args) -> Result<Id> {
    let kind: StyleKind = args.named("type")?;
    let mut node = match kind {
        StyleKind::Text => {
            let mut node = Node { fills: [Paint::solid(Rgba::BLACK)].into(), ..Node::new(Kind::Text, "") };
            let block = TextBlock { characters: "Ag".into(), resize: TextResize::WidthAndHeight, ..TextBlock::default() };
            node.extra_mut().text = Some(Arc::new(block));
            node
        }
        StyleKind::Fill | StyleKind::Effect => Node { size: [100.0; 2], ..Node::new(Kind::Rectangle, "") },
        StyleKind::Grid => Node { size: [100.0; 2], ..Node::new(Kind::Frame, "") },
        _ => return Err("the type of a style has to be FILL, TEXT, EFFECT or GRID".into()),
    };
    node.parent = shared_page(tx)?;
    node.name = args.text("name")?.into();
    node.extra_mut().style_kind = kind;
    let id = tx.insert(node)?;
    let mut props = args.0.clone();
    for key in ["type", "name", "ref"] {
        props.shift_remove(key);
    }
    write::set(tx, id, &props)?;
    Ok(id)
}

pub fn create_collection(tx: &mut Tx, name: &str, modes: &[&str]) -> Result<Id> {
    let mut node = Node::new(Kind::VariableSet, name);
    node.parent = shared_page(tx)?;
    let names = if modes.is_empty() { &["Mode 1"][..] } else { modes };
    let keys = order::spread(None, None, names.len());
    let modes = names.iter().zip(keys).map(|(name, key)| (tx.doc.new_id(), Text::from(*name), key.into())).collect();
    node.extra_mut().variable_set = Some(Arc::new(VariableSet { modes, ..VariableSet::default() }));
    tx.insert(node)
}

fn collection(doc: &Document, id: Id) -> Result<Arc<VariableSet>> {
    doc.need(id)?.extra.variable_set.clone().ok_or_else(|| format!("{id} is not a variable collection"))
}

/// Id and name of the modes of a collection, in order.
pub fn modes(set: &VariableSet) -> Vec<(Id, Text)> {
    let mut list = set.modes.clone();
    list.sort_by(|a, b| a.2.cmp(&b.2));
    list.into_iter().map(|(id, name, _)| (id, name)).collect()
}

fn mode_named(set: &VariableSet, given: &str) -> Result<Id> {
    let found = set.modes.iter().find(|(id, name, _)| **name == *given || id.to_string() == given);
    found.map(|m| m.0).ok_or_else(|| {
        let names: Vec<_> = modes(set).into_iter().map(|(_, name)| name.to_string()).collect();
        format!("the collection has no mode `{given}`; it has {}", names.join(", "))
    })
}

/// Add, rename or remove a mode.
pub fn edit_mode(tx: &mut Tx, args: Args) -> Result<Value> {
    let id = args.layer(tx, "collection")?;
    let set = collection(tx.doc, id)?;
    let mut now = VariableSet::clone(&set);
    let Some(mode) = args.maybe_text("mode")? else {
        let last = now.modes.iter().map(|m| m.2.clone()).max();
        let new = tx.doc.new_id();
        now.modes.push((new, args.text("name")?.into(), order::between(last.as_deref(), None).into()));
        let from = modes(&set).first().map(|m| m.0);
        tx.update(id, |n| n.extra_mut().variable_set = Some(Arc::new(now)))?;
        for variable in variables(tx.doc, id) {
            tx.update(variable, |n| {
                let Some(variable) = n.extra_mut().variable.as_mut().map(Arc::make_mut) else { return };
                if let Some((_, value)) = variable.values.iter().find(|(m, _)| Some(*m) == from).cloned() {
                    variable.values.push((new, value));
                }
            })?;
        }
        return Ok(json!({"id": new.to_string()}));
    };
    let mode = mode_named(&set, mode)?;
    if args.flag("remove")? {
        if now.modes.len() < 2 {
            return Err("a collection needs at least one mode".into());
        }
        now.modes.retain(|m| m.0 != mode);
    } else {
        let name = args.text("name")?;
        now.modes.iter_mut().filter(|m| m.0 == mode).for_each(|m| m.1 = name.into());
    }
    tx.update(id, |n| n.extra_mut().variable_set = Some(Arc::new(now)))?;
    Ok(json!({"id": mode.to_string()}))
}

/// Whether `set` is the collection a variable names.
fn is_named(by: &VarRef, set: &Node) -> bool {
    match by {
        VarRef::Id(id) => *id == set.id,
        VarRef::Key(key) => set.extra.variable_set.as_ref().is_some_and(|s| s.key == *key),
    }
}

fn collection_of(doc: &Document, variable: &Variable) -> Result<Arc<Node>> {
    let found = match &variable.set {
        VarRef::Id(id) => doc.get(*id),
        by => doc.nodes().find(|n| is_named(by, n)),
    };
    found.cloned().ok_or_else(|| "the collection of the variable is missing".into())
}

/// Variables of a collection, in order.
pub fn variables(doc: &Document, set: Id) -> Vec<Id> {
    let Some(set) = doc.get(set) else { return Vec::new() };
    let mut found: Vec<_> = doc
        .nodes()
        .filter_map(|n| n.extra.variable.as_ref().filter(|v| is_named(&v.set, set)).map(|v| (v.order.clone(), n.id)))
        .collect();
    found.sort_unstable();
    found.into_iter().map(|f| f.1).collect()
}

fn read_value(doc: &Document, kind: VarKind, value: &Value) -> Result<VarValue> {
    if let Some(formula) = value.get("formula") {
        return read_formula(doc, kind, text(formula, "formula")?);
    }
    if let Some(alias) = value.get("alias") {
        let id = find_variable(doc, text(alias, "alias")?)?;
        let target = doc.need(id)?.extra.variable.clone().ok_or("an alias has to name a variable")?;
        if target.kind != kind {
            return Err(format!("a {} variable cannot take its value from a {} variable", kind.public(), target.kind.public()));
        }
        return Ok(VarValue::Alias(VarRef::Id(id)));
    }
    Ok(match kind {
        VarKind::Float => VarValue::Float(number(value, "the value")?),
        VarKind::Color => VarValue::Color(color(value, "the value")?),
        VarKind::String => VarValue::String(text(value, "the value")?.into()),
        VarKind::Boolean => VarValue::Boolean(flag(value, "the value")?),
    })
}

/// A calculation, whose result has to be of the variable's kind.
fn read_formula(doc: &Document, kind: VarKind, given: &str) -> Result<VarValue> {
    let calc = Calc::parse(given, &|name| find_variable(doc, name).map(VarRef::Id))?;
    let kind_of = |var: &VarRef| match var {
        VarRef::Id(id) => doc.get(*id).and_then(|n| n.extra.variable.as_ref()).map(|v| v.kind).unwrap_or_default(),
        VarRef::Key(_) => VarKind::default(),
    };
    let result = calc.kind(&kind_of)?;
    if result != kind {
        return Err(format!("the calculation gives a {} value, but the variable holds a {} value", result.public(), kind.public()));
    }
    Ok(match calc {
        Calc::Is(value) => value,
        calc => VarValue::Made(Arc::new(calc.write(&kind_of))),
    })
}

/// Variables a value is taken from.
fn sources(value: &VarValue) -> Vec<VarRef> {
    match value {
        VarValue::Alias(target) => vec![target.clone()],
        VarValue::Made(data) => {
            let mut out = Vec::new();
            Calc::read(data).iter().for_each(|calc| calc.uses(&mut out));
            out
        }
        _ => Vec::new(),
    }
}

/// A variable by id, by name, or by collection and name.
pub fn find_variable(doc: &Document, given: &str) -> Result<Id> {
    if let Some(node) = given.parse().ok().and_then(|id| doc.get(id)).filter(|n| n.kind == Kind::Variable) {
        return Ok(node.id);
    }
    let named = |n: &&Arc<Node>| {
        let Some(variable) = n.extra.variable.as_ref() else { return false };
        *n.name == *given || collection_of(doc, variable).is_ok_and(|set| format!("{}/{}", set.name, n.name) == given)
    };
    let found = doc.nodes().filter(named).min_by_key(|n| n.id);
    found.map(|n| n.id).ok_or_else(|| format!("there is no variable “{given}”"))
}

pub fn create_variable(tx: &mut Tx, args: Args) -> Result<Id> {
    let set = args.layer(tx, "collection")?;
    let modes = modes(&*collection(tx.doc, set)?);
    let kind: VarKind = args.named("type")?;
    let last = variables(tx.doc, set).last().and_then(|id| tx.doc.get(*id)).and_then(|n| n.extra.variable.as_ref()).map(|v| v.order.clone());
    let nothing = match kind {
        VarKind::Float => VarValue::Float(0.0),
        VarKind::Color => VarValue::Color(Rgba::WHITE),
        VarKind::String => VarValue::String("".into()),
        VarKind::Boolean => VarValue::Boolean(false),
    };
    let first = args.get("value").map(|v| read_value(tx.doc, kind, v)).transpose()?.unwrap_or(nothing);
    let mut node = Node::new(Kind::Variable, args.text("name")?);
    node.parent = shared_page(tx)?;
    node.extra_mut().variable = Some(Arc::new(Variable {
        kind,
        set: VarRef::Id(set),
        values: modes.iter().map(|(mode, _)| (*mode, first.clone())).collect(),
        order: order::between(last.as_deref(), None).into(),
        description: args.maybe_text("description")?.unwrap_or("").into(),
        ..Variable::default()
    }));
    let id = tx.insert(node)?;
    if args.get("values").is_some() {
        set_values(tx, id, args.object("values")?)?;
    }
    Ok(id)
}

/// Set the values of a variable by mode, and its name or description.
pub fn set_variable(tx: &mut Tx, id: Id, args: Args) -> Result<()> {
    let known = tx.doc.need(id)?.extra.variable.clone().ok_or_else(|| format!("{id} is not a variable"))?;
    if let Some(value) = args.get("value") {
        let first = modes(&*collection(tx.doc, collection_of(tx.doc, &known)?.id)?).first().map(|m| m.0.to_string()).ok_or("the collection has no modes")?;
        set_values(tx, id, &Object::from_iter([(first, value.clone())]))?;
    }
    if args.get("values").is_some() {
        set_values(tx, id, args.object("values")?)?;
    }
    if let Some(name) = args.maybe_text("name")? {
        tx.update(id, |n| n.name = name.into())?;
    }
    if let Some(text) = args.maybe_text("description")? {
        tx.update(id, |n| {
            if let Some(variable) = n.extra_mut().variable.as_mut() {
                Arc::make_mut(variable).description = text.into();
            }
        })?;
    }
    Ok(())
}

fn set_values(tx: &mut Tx, id: Id, given: &Object) -> Result<()> {
    let known = tx.doc.need(id)?.extra.variable.clone().ok_or("only a variable has values")?;
    let set_id = collection_of(tx.doc, &known)?.id;
    let set = collection(tx.doc, set_id)?;
    let mut now = Variable::clone(&known);
    for (mode, value) in given {
        let mode = mode_named(&set, mode)?;
        let value = read_value(tx.doc, known.kind, value)?;
        if leads_to(tx.doc, &value, id) {
            return Err("a variable cannot take its value from itself".into());
        }
        if let VarValue::Made(data) = &value
            && let Some(calc) = Calc::read(data)
        {
            // Other collections are in their first mode here.
            let (library, modes) = (Library::new(tx.doc), vec![(set_id, mode)]);
            calc.work_out(&mut |var| library.value(tx.doc, var, &modes))?;
        }
        now.values.retain(|(m, _)| *m != mode);
        now.values.push((mode, value));
    }
    tx.update(id, |n| n.extra_mut().variable = Some(Arc::new(now)))
}

/// Whether a value is taken from the variable `to`, by whatever way.
fn leads_to(doc: &Document, value: &VarValue, to: Id) -> bool {
    let (mut seen, mut next) = (BTreeSet::new(), sources(value));
    while let Some(var) = next.pop() {
        let VarRef::Id(id) = var else { continue };
        if id == to {
            return true;
        }
        if let Some(variable) = doc.get(id).filter(|_| seen.insert(id)).and_then(|n| n.extra.variable.as_ref()) {
            next.extend(variable.values.iter().flat_map(|(_, value)| sources(value)));
        }
    }
    false
}

/// The name a calculation shows for a variable: its own, or with the collection when others share it.
fn name_in_formula(doc: &Document, var: &VarRef) -> String {
    let VarRef::Id(id) = var else { return var_name(var) };
    let Some(node) = doc.get(*id) else { return var_name(var) };
    let whole = node.extra.variable.as_ref().and_then(|v| collection_of(doc, v).ok()).map(|set| format!("{}/{}", set.name, node.name));
    let is_it = |name: &str| !name.contains('}') && find_variable(doc, name) == Ok(*id);
    if is_it(&node.name) { node.name.to_string() } else { whole.filter(|name| is_it(name)).unwrap_or_else(|| id.to_string()) }
}

/// A value for the reader, where a calculation is shown with its result in `modes`.
fn show_worked(doc: &Document, library: &Library, value: &VarValue, var: Id, modes: &Modes) -> Value {
    let calc = match value {
        VarValue::Made(data) => Calc::read(data),
        value => return show_value(value),
    };
    let formula = calc.map(|calc| calc.show(&|var| name_in_formula(doc, var)));
    json!({"formula": formula, "value": library.value(doc, &VarRef::Id(var), modes).as_ref().map(show_value)})
}

pub fn show_value(value: &VarValue) -> Value {
    match value {
        VarValue::Float(n) => round(*n),
        VarValue::Color(c) => show_color(*c).into(),
        VarValue::String(s) => s.to_string().into(),
        VarValue::Boolean(b) => (*b).into(),
        VarValue::Alias(target) => json!({"alias": var_name(target)}),
        VarValue::Made(_) => Value::Null,
    }
}

/// Ids and names, for reports.
pub fn named(doc: &Document, ids: &[Id]) -> Value {
    ids.iter().filter_map(|id| doc.get(*id)).map(|n| json!({"id": n.id.to_string(), "name": &*n.name, "type": type_name(n)})).collect()
}

/// Libraries that are open or in use.
pub fn libraries(ed: &mut Editor) -> Result<Value> {
    let mut used: BTreeMap<String, [usize; 3]> = ed.libraries.names().map(|n| (n.to_owned(), [0; 3])).collect();
    for node in ed.doc.nodes() {
        let Some(source) = &node.extra.source else { continue };
        let kind = match node.kind {
            _ if node.extra.style_kind != StyleKind::None => 1,
            Kind::Variable | Kind::VariableSet => 2,
            _ => 0,
        };
        let counted = node.kind != Kind::VariableSet && set_of(&ed.doc, node.id).is_none();
        used.entry(source.library.to_string()).or_default()[kind] += usize::from(counted);
    }
    let open: Vec<String> = ed.libraries.names().map(str::to_owned).collect();
    let one = |(name, [components, styles, variables]): (String, [usize; 3])| {
        let mut out = json!({"name": name, "open": open.contains(&name), "components": components, "styles": styles, "variables": variables});
        if open.contains(&name) {
            let standing = ed.libraries.get(&name)?.standing(&ed.doc, &name);
            let outdated: Vec<Id> = standing.outdated.iter().map(|(own, _)| *own).collect();
            out["outdated"] = named(&ed.doc, &outdated);
            out["missing"] = named(&ed.doc, &standing.missing);
        }
        Ok(out)
    };
    Ok(json!({"libraries": used.into_iter().map(one).collect::<Result<Vec<_>>>()?}))
}

pub fn list_variables(doc: &Document) -> Value {
    let mut sets: Vec<_> = doc.nodes().filter_map(|n| Some((n, n.extra.variable_set.as_ref()?))).collect();
    sets.sort_by_key(|(n, _)| n.id);
    let library = Library::new(doc);
    let set = |(node, set): (&Arc<Node>, &Arc<VariableSet>)| {
        let (modes, set_id) = (modes(set), node.id);
        let one = |id: Id| {
            let node = doc.get(id)?;
            let variable = node.extra.variable.as_ref()?;
            let value = |(mode, name): &(Id, Text)| {
                let (_, value) = variable.values.iter().find(|(m, _)| m == mode)?;
                Some((name.to_string(), show_worked(doc, &library, value, id, &vec![(set_id, *mode)])))
            };
            let mut out = json!({
                "id": id.to_string(),
                "name": &*node.name,
                "type": variable.kind.public(),
                "values": Value::Object(modes.iter().filter_map(value).collect()),
            });
            if !variable.description.is_empty() {
                out["description"] = variable.description.to_string().into();
            }
            Some(out)
        };
        let mut out = json!({
            "id": node.id.to_string(),
            "name": &*node.name,
            "modes": modes.iter().map(|(id, name)| json!({"id": id.to_string(), "name": &**name})).collect::<Vec<_>>(),
            "variables": variables(doc, node.id).into_iter().filter_map(one).collect::<Vec<_>>(),
        });
        if let Some(source) = &node.extra.source {
            out["library"] = source.library.to_string().into();
        }
        out
    };
    sets.into_iter().map(set).collect()
}
