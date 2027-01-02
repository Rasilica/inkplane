//! Commands that change the document. Each runs inside a transaction.

use super::{
    args::Args,
    create::{self, Made},
    ids, read, shared, text, tokens,
    value::*,
    write,
};
use crate::{
    doc::Result,
    edit::{Edge, Shift, Tx},
    id::Id,
    library,
    node::*,
    text::edit as words,
};
use serde_json::{Value, json};
use std::sync::Arc;

/// Run a command. `page` receives new layers that name no parent.
pub fn run(tx: &mut Tx, name: &str, args: Args, page: Id) -> Result<Value> {
    if let Some(done) = layers(tx, name, args, page)? {
        return Ok(done);
    }
    if let Some(done) = arrange(tx, name, args)? {
        return Ok(done);
    }
    if let Some(done) = parts(tx, name, args, page)? {
        return Ok(done);
    }
    if let Some(done) = resources(tx, name, args)? {
        return Ok(done);
    }
    Err(format!("`{name}` cannot be used inside a transaction"))
}

fn one(tx: &Tx, id: Id) -> Value {
    json!({"id": ids::show(tx.scene, id)})
}

fn many(tx: &Tx, ids: &[Id]) -> Value {
    json!({"ids": ids.iter().map(|id| ids::show(tx.scene, *id)).collect::<Vec<_>>()})
}

/// Something in a library by its id there.
fn theirs(tx: &Tx, library: &str, id: &Value) -> Result<Id> {
    let library = &mut *tx.libraries.get(library)?;
    let ed = &mut library.session.ed;
    ids::find(&ed.doc, &mut ed.scene, text(id, "an id")?)
}

fn layers(tx: &mut Tx, name: &str, args: Args, page: Id) -> Result<Option<Value>> {
    Ok(Some(match name {
        "create_node" => {
            let parent = args.maybe_layer(tx, "parent")?.unwrap_or(page);
            let mut made = Made::default();
            let id = create::create(tx, args.0, parent, args.count("index")?, &mut made)?;
            made.finish(tx)?;
            let mut out = one(tx, id);
            if !made.refs.is_empty() {
                out["refs"] = made.refs.into();
            }
            out
        }
        "create_from_jsx" => crate::jsx::create(tx, args.text("jsx")?, args, page)?,
        "import_svg" => create::svg(tx, args, page)?,
        "import_design" => create::design(tx, args, page)?,
        "import_file" => super::import::command(tx, args, page)?,
        "import_web_page" => crate::import::html::web::import(tx, args, page)?,
        "create_spec" => crate::spec::create(tx, args, page)?,
        "set_spec" => crate::spec::replace(tx, args)?,
        "create_slide" => super::slides::create(tx, args, page)?,
        "arrange_slides" => super::slides::arrange(tx, args, page)?,
        "create_sticky" => super::boards::sticky(tx, args, page).map(|id| super::boards::shown(tx, id))?,
        "create_shape" => super::boards::shape(tx, args, page).map(|id| super::boards::shown(tx, id))?,
        "create_connector" => super::boards::connector(tx, args, page).map(|id| one(tx, id))?,
        "set_label" => super::boards::set_label(tx, args)?,
        "add_next" => super::boards::next(tx, args)?,
        "create_mind_map" => super::boards::mind_map(tx, args, page)?,
        "add_topic" => super::boards::add_topic(tx, args)?,
        "animate" => super::motion::animate(tx, args)?,
        "set_keyframes" => super::motion::set_keyframes(tx, args)?,
        "remove_keyframes" => super::motion::remove_keyframes(tx, args)?,
        "create_page" => {
            let id = create::page(tx, args.maybe_text("name")?, args.count("index")?)?;
            one(tx, id)
        }
        "update_node" => {
            let ids = args.layers(tx)?;
            if args.get("expect").is_some() {
                expect(tx, &ids, args.object("expect")?)?;
            }
            for id in &ids {
                write::set(tx, *id, args.object("set")?)?;
            }
            many(tx, &ids)
        }
        "delete_node" => {
            let ids = args.layers(tx)?;
            let shown = tx.doc.pages().filter(|p| !create::internal(p)).count();
            let pages = ids.iter().filter(|id| tx.doc.get(**id).is_some_and(|n| n.kind == Kind::Page)).count();
            if pages >= shown && pages > 0 {
                return Err("a document needs at least one page".into());
            }
            for id in ids {
                // A layer may have gone with its parent.
                if id.is_virtual() || tx.doc.get(id).is_some() {
                    tx.remove(id)?;
                }
            }
            json!({})
        }
        "move_node" => {
            let ids = args.layers(tx)?;
            move_layers(tx, &ids, args)?;
            many(tx, &ids)
        }
        "reorder" => {
            let shift = match args.text("to")? {
                "FRONT" => Shift::Front,
                "FORWARD" => Shift::Forward,
                "BACKWARD" => Shift::Backward,
                "BACK" => Shift::Back,
                other => return Err(format!("to cannot be `{other}`; use FRONT, FORWARD, BACKWARD or BACK")),
            };
            let ids = args.layers(tx)?;
            tx.reorder(&ids, shift)?;
            many(tx, &ids)
        }
        "duplicate_node" => duplicate(tx, args)?,
        "replace_text" => super::find::replace(tx, args, page)?,
        "set_text" => {
            let id = args.layer(tx, "id")?;
            let end = u32::MAX as usize;
            let (start, end) = (args.count("start")?.unwrap_or(0) as u32, args.count("end")?.unwrap_or(end) as u32);
            let with = args.maybe_text("text")?.map(|t| t.replace("\r\n", "\n").replace('\r', "\n"));
            let style = args.get("style").map(|_| args.object("style")).transpose()?;
            edit_text(tx, id, start, end, with.as_deref(), style)?;
            one(tx, id)
        }
        _ => return Ok(None),
    }))
}

/// Compare what a caller believes with what is there.
fn expect(tx: &mut Tx, ids: &[Id], given: &Object) -> Result<()> {
    for id in ids {
        let now = read::node(tx.doc, tx.scene, *id, read::Detail::Full).unwrap_or_default();
        for (key, value) in given {
            let known = now.get(key).unwrap_or(&Value::Null);
            if known != value {
                return Err(format!("{key} of {} is {known}, not {value}; read the layer again", ids::show(tx.scene, *id)));
            }
        }
    }
    Ok(())
}

fn move_layers(tx: &mut Tx, ids: &[Id], args: Args) -> Result<()> {
    if args.get("by").is_some() {
        let [dx, dy] = pair(args.need("by"), "by")?;
        tx.nudge(ids, [dx.into(), dy.into()])?;
    }
    let index = args.count("index")?;
    if args.get("parent").is_none() && index.is_none() {
        return if args.get("by").is_some() { Ok(()) } else { Err("say where to move the layers with parent, index or by".into()) };
    }
    let first = *ids.first().ok_or("ids is empty")?;
    let same = tx.scene.parent(tx.doc, first).ok_or("the layer has no parent")?;
    let parent = args.maybe_layer(tx, "parent")?.unwrap_or(same);
    // `index` counts the layers that stay.
    let under = index.and_then(|at| tx.doc.children(parent).iter().filter(|c| !ids.contains(c)).nth(at).copied());
    tx.put(ids, parent, under)
}

pub fn pair(value: &Value, what: &str) -> Result<[f32; 2]> {
    match value.as_array().map(Vec::as_slice) {
        Some([x, y]) => Ok([number(x, what)?, number(y, what)?]),
        _ => Err(format!("{what} has to be a list of two numbers")),
    }
}

fn duplicate(tx: &mut Tx, args: Args) -> Result<Value> {
    let ids = args.layers(tx)?;
    let by = args.get("by").map(|v| pair(v, "by")).transpose()?;
    let parent = args.maybe_layer(tx, "parent")?;
    let mut made = Vec::with_capacity(ids.len());
    for id in tx.tops(&ids)? {
        let own = tx.scene.parent(tx.doc, id).ok_or("the document cannot be duplicated")?;
        let into = parent.unwrap_or(own);
        let above = tx.doc.children(into).iter().position(|c| *c == id).map_or(usize::MAX, |at| at + 1);
        let copy = tx.duplicate(id, into, args.count("index")?.unwrap_or(above))?;
        if tx.doc.get(copy).is_some_and(|n| n.kind == Kind::Page) {
            tx.update(copy, |n| n.name = format!("{} copy", n.name).into())?;
        }
        made.push(copy);
    }
    if let Some([dx, dy]) = by {
        tx.nudge(&made, [dx.into(), dy.into()])?;
    }
    Ok(many(tx, &made))
}

/// Replace a range of a text and set the style of what is there then.
pub fn edit_text(tx: &mut Tx, id: Id, start: u32, end: u32, with: Option<&str>, style: Option<&Object>) -> Result<()> {
    let mut outcome = Ok(());
    if tx.node(id)?.text().is_none() {
        return Err("the layer is not a text".into());
    }
    tx.update(id, |n| {
        let old = n.text().map(|t| text::title(&t.characters)).unwrap_or_default();
        let named = n.name.is_empty() || *n.name == *old || n.text().is_some_and(|t| t.characters == n.name);
        let Some(block) = n.text_mut() else { return };
        let mut until = end;
        if let Some(with) = with {
            words::replace(block, start, end, with);
            until = start + words::units(with);
        }
        if let Some(style) = style {
            outcome = text::set_range(block, start, until, style);
        }
        if named && with.is_some() {
            let title = text::title(&block.characters);
            n.name = title.into();
        }
    })?;
    outcome
}

fn arrange(tx: &mut Tx, name: &str, args: Args) -> Result<Option<Value>> {
    let axis = |key: &str| match args.text(key)? {
        "HORIZONTAL" => Ok(0),
        "VERTICAL" => Ok(1),
        other => Err(format!("{key} cannot be `{other}`; use HORIZONTAL or VERTICAL")),
    };
    let ids = |tx: &mut Tx| args.layers(tx);
    Ok(Some(match name {
        "group" => {
            let ids = ids(tx)?;
            let id = tx.group(&ids)?;
            one(tx, id)
        }
        "frame_selection" => {
            let ids = ids(tx)?;
            let id = tx.frame(&ids)?;
            one(tx, id)
        }
        "ungroup" => {
            let ids = ids(tx)?;
            let out = tx.ungroup(&ids)?;
            many(tx, &out)
        }
        "boolean" => {
            let ids = ids(tx)?;
            let id = tx.combine(&ids, args.named("operation")?)?;
            one(tx, id)
        }
        "mask" => {
            let ids = ids(tx)?;
            let id = mask(tx, &ids)?;
            one(tx, id)
        }
        "flatten" => {
            let ids = ids(tx)?;
            let id = tx.flatten(&ids)?;
            one(tx, id)
        }
        "outline_stroke" => {
            let mut out = Vec::new();
            for id in ids(tx)? {
                out.push(tx.outline_stroke(id)?);
            }
            many(tx, &out)
        }
        "split_segment" => {
            let id = args.layer(tx, "id")?;
            let (segment, at) = (args.count("segment")?.ok_or("segment is missing")? as u32, args.maybe_number("at")?.unwrap_or(0.5));
            let mut net = network(tx, id)?;
            let made = crate::geometry::network::split(&mut net, segment, at.into()).ok_or("the vector has no such segment")?;
            tx.set_network(id, net)?;
            json!({"id": ids::show(tx.scene, id), "vertex": made})
        }
        "remove_vertex" => {
            let id = args.layer(tx, "id")?;
            let mut net = network(tx, id)?;
            let mut points: Vec<u32> = list(args.need("vertices"), "vertices")?.iter().filter_map(Value::as_u64).map(|v| v as u32).collect();
            points.sort_unstable();
            points.dedup();
            for vertex in points.into_iter().rev().filter(|v| (*v as usize) < net.vertices.len()).collect::<Vec<_>>() {
                crate::geometry::network::remove_vertex(&mut net, vertex);
            }
            if net.segments.is_empty() {
                tx.remove(id)?;
                return Ok(Some(json!({})));
            }
            tx.set_network(id, net)?;
            one(tx, id)
        }
        "align" => {
            let ids = ids(tx)?;
            tx.align(&ids, edge(args.text("to")?)?)?;
            many(tx, &ids)
        }
        "distribute" => {
            let ids = ids(tx)?;
            tx.distribute(&ids, axis("axis")?, args.maybe_number("gap")?.map(f64::from))?;
            many(tx, &ids)
        }
        "flip" => {
            let ids = ids(tx)?;
            tx.flip(&ids, axis("axis")?)?;
            many(tx, &ids)
        }
        "rotate" => {
            let ids = ids(tx)?;
            tx.rotate(&ids, args.number("by")?.into())?;
            many(tx, &ids)
        }
        "scale" => {
            let ids = ids(tx)?;
            let by = args.number("by")?;
            if !(0.001..=1000.0).contains(&by) {
                return Err("by has to be between 0.001 and 1000".into());
            }
            for id in &ids {
                tx.scale(*id, by)?;
            }
            many(tx, &ids)
        }
        "set_auto_layout" => {
            let ids = ids(tx)?;
            let mut props = args.0.clone();
            props.shift_remove("id");
            props.shift_remove("ids");
            for id in &ids {
                if props.get("layoutMode").is_none_or(Value::is_null) && tx.node(*id)?.stack.is_none() {
                    tx.stack(*id, None)?;
                }
                write::set(tx, *id, &props)?;
            }
            many(tx, &ids)
        }
        _ => return Ok(None),
    }))
}

fn network(tx: &mut Tx, id: Id) -> Result<Network> {
    match &tx.node(id)?.shape {
        Shape::Vector(net) => Ok(Network::clone(net)),
        _ => Err("the layer has no points to edit; flatten it first".into()),
    }
}

fn edge(name: &str) -> Result<Edge> {
    Ok(match name {
        "LEFT" => Edge::Left,
        "CENTER" => Edge::CenterX,
        "RIGHT" => Edge::Right,
        "TOP" => Edge::Top,
        "MIDDLE" => Edge::CenterY,
        "BOTTOM" => Edge::Bottom,
        other => return Err(format!("to cannot be `{other}`; use LEFT, CENTER, RIGHT, TOP, MIDDLE or BOTTOM")),
    })
}

/// Let the lowest of several layers show the others, or switch masking of one layer.
fn mask(tx: &mut Tx, ids: &[Id]) -> Result<Id> {
    if let [only] = ids {
        tx.update(*only, |n| n.mask = if n.mask.is_some() { None } else { Some(MaskKind::Alpha) })?;
        return Ok(*only);
    }
    let group = tx.group(ids)?;
    let lowest = *tx.children(group).first().ok_or("the group is empty")?;
    tx.update(lowest, |n| n.mask = Some(MaskKind::Alpha))?;
    tx.update(group, |n| n.name = "Mask group".into())?;
    Ok(group)
}

fn parts(tx: &mut Tx, name: &str, args: Args, page: Id) -> Result<Option<Value>> {
    Ok(Some(match name {
        "create_component" => {
            let mut out = Vec::new();
            for id in args.layers(tx)? {
                out.push(tx.componentize(id)?);
            }
            many(tx, &out)
        }
        "combine_variants" => {
            let ids = args.layers(tx)?;
            let id = tx.combine_variants(&ids)?;
            one(tx, id)
        }
        "set_variant" => {
            let id = args.layer(tx, "id")?;
            let values = args.object("values")?;
            let values = values.iter().map(|(k, v)| Ok((k.clone(), text(v, k)?.to_owned()))).collect::<Result<Vec<_>>>()?;
            tx.set_variant(id, &values)?;
            one(tx, id)
        }
        "create_instance" => {
            let main = match args.maybe_text("library")? {
                Some(library) => library::bring(tx, library, &[theirs(tx, library, args.need("component"))?])?[0],
                None => args.layer(tx, "component")?,
            };
            let main = if tx.doc.get(main).is_some_and(|n| n.component().is_some_and(|c| c.is_set)) {
                *tx.doc.children(main).first().ok_or("the set has no variants")?
            } else {
                main
            };
            let parent = args.maybe_layer(tx, "parent")?.unwrap_or(page);
            let at = [args.maybe_number("x")?.unwrap_or(0.0).into(), args.maybe_number("y")?.unwrap_or(0.0).into()];
            let id = tx.instantiate(main, parent, at)?;
            if let Some(index) = args.count("index")? {
                tx.place(id, parent, index)?;
            }
            if args.get("set").is_some() {
                write::set(tx, id, args.object("set")?)?;
            }
            one(tx, id)
        }
        "import_from_library" => {
            let library = args.text("library")?;
            let ids = list(args.need("ids"), "ids")?.iter().map(|id| theirs(tx, library, id)).collect::<Result<Vec<_>>>()?;
            let ids = library::bring(tx, library, &ids)?;
            many(tx, &ids)
        }
        "update_library" => {
            let library = args.text("library")?;
            let done = library::update(tx, library, args.maybe_text("from")?.unwrap_or(library))?;
            json!({"updated": shared::named(tx.doc, &done.changed), "missing": shared::named(tx.doc, &done.missing)})
        }
        "reset_instance" => {
            let ids = args.layers(tx)?;
            for id in &ids {
                tx.reset(*id)?;
            }
            many(tx, &ids)
        }
        "detach_instance" => {
            let ids = args.layers(tx)?;
            for id in &ids {
                tx.detach(*id)?;
            }
            many(tx, &ids)
        }
        "expose_property" => {
            let id = args.layer(tx, "id")?;
            let def = expose(tx, id, args.text("property")?, args.maybe_text("name")?)?;
            json!({"property": def.to_string()})
        }
        _ => return Ok(None),
    }))
}

/// Let instances set one property of a layer inside a component.
fn expose(tx: &mut Tx, id: Id, property: &str, name: Option<&str>) -> Result<Id> {
    tx.real(id)?;
    let node = tx.doc.need(id)?.clone();
    let owner = crate::edit::owner_of(tx.doc, id).ok_or("the layer is not inside a component")?;
    let (field, kind, value) = match property {
        "visible" => (PropField::Visible, PropKind::Bool, Some(PropValue::Bool(node.visible))),
        "characters" => {
            let text = node.text().ok_or("only a text has characters")?;
            (PropField::Text, PropKind::Text, Some(PropValue::Text(text.characters.clone())))
        }
        "mainComponent" => {
            let main = node.instance().ok_or("only an instance has a main component")?.main;
            (PropField::Swap, PropKind::Swap, Some(PropValue::Swap(main)))
        }
        "slot" if node.kind == Kind::Frame => (PropField::Slot, PropKind::Slot, None),
        "slot" => return Err("only a frame can be a slot".into()),
        other => return Err(format!("property cannot be `{other}`; use visible, characters, mainComponent or slot")),
    };
    let known = tx.doc.need(owner)?.component().map(|c| c.props.clone()).unwrap_or_default();
    let name = name.map_or_else(|| node.name.to_string(), str::to_owned);
    let same = known.iter().find(|d| *d.name == *name && d.kind == kind).map(|d| d.id);
    let def = same.unwrap_or_else(|| tx.doc.new_id());
    if same.is_none() {
        let last = known.iter().map(|d| d.order.clone()).max();
        let new = PropDef { id: def, name: name.into(), kind, value, order: crate::order::between(last.as_deref(), None).into(), parent: None };
        tx.update(owner, |n| {
            if let Some(component) = n.extra_mut().component.as_mut().map(Arc::make_mut) {
                component.props = component.props.iter().cloned().chain([new]).collect();
            }
        })?;
    }
    tx.update(id, |n| {
        let others = n.extra.prop_refs.iter().copied().filter(|r| r.field != field);
        n.extra_mut().prop_refs = others.chain([PropRef { def, field }]).collect();
    })?;
    Ok(def)
}

fn resources(tx: &mut Tx, name: &str, args: Args) -> Result<Option<Value>> {
    Ok(Some(match name {
        "set_color_profile" => {
            let profile = Profile::read(args.need("profile"), "profile")?;
            let layers = tx.set_profile(profile, args.get("convert").map_or(Ok(true), |v| flag(v, "convert"))?)?;
            json!({"changed": layers})
        }
        "create_style" => {
            let id = shared::create_style(tx, args)?;
            one(tx, id)
        }
        "create_collection" => {
            let names = args.get("modes").map_or(Ok(&[][..]), |v| list(v, "modes"))?;
            let names = names.iter().map(|v| text(v, "a mode")).collect::<Result<Vec<_>>>()?;
            let id = shared::create_collection(tx, args.text("name")?, &names)?;
            one(tx, id)
        }
        "edit_mode" => shared::edit_mode(tx, args)?,
        "create_variable" => {
            let id = shared::create_variable(tx, args)?;
            one(tx, id)
        }
        "set_variable" => {
            let id = shared::find_variable(tx.doc, args.text("id")?)?;
            shared::set_variable(tx, id, args)?;
            one(tx, id)
        }
        "set_statuses" => crate::status::replace(tx, list(args.need("statuses"), "statuses")?, args.get("moves").map(|_| args.object("moves")).transpose()?)?,
        "apply_design_tokens" => tokens::apply(tx, args)?,
        _ => return Ok(None),
    }))
}
