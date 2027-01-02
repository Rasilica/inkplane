//! Layers as JSX that `create_from_jsx` makes again.

use super::{
    read::{element_of, short},
    shown::{Around, Shown, clean, paints},
};
use crate::{
    api::{self, Detail, Named, Object, component_values, default_name, title},
    board::Connector,
    doc::{Document, Result},
    edit::{Editor, called, property_of, set_of, slot_in, variant_values},
    geometry::network::{chains, from_path},
    id::Id,
    node::*,
    scene::Scene,
    text::edit::byte_at,
};
use kurbo::{BezPath, Size};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write as _,
};

/// Layers in one piece of code.
const MOST: usize = 5_000;
/// Longest line that holds a whole tag.
const WIDE: usize = 120;

pub struct Written {
    pub text: String,
    /// What is missing or different.
    pub notes: Vec<String>,
}

pub fn write(ed: &mut Editor, ids: &[Id]) -> Result<Written> {
    let (doc, scene) = (&ed.doc, &mut ed.scene);
    let mut tops = Vec::new();
    for id in ids {
        let is_page = doc.get(*id).is_some_and(|n| n.kind == Kind::Page);
        tops.extend(if is_page { doc.children(*id).to_vec() } else { vec![*id] });
    }
    let all: Vec<Id> = tops.iter().flat_map(|id| if id.is_virtual() { vec![*id] } else { doc.subtree(*id) }).collect();
    if all.len() > MOST {
        return Err(format!("this is {} layers; write at most {MOST} at a time", all.len()));
    }
    let mut writer = Writer { doc, scene, out: String::new(), notes: Vec::new(), marks: marks(doc, &all), components: components(doc), variables: variables(doc) };
    let wraps = tops.len() != 1;
    if wraps {
        writer.out.push_str("<>\n");
    }
    for id in &tops {
        writer.element(*id, usize::from(wraps), Around::on_page(), &[])?;
    }
    if wraps {
        writer.out.push_str("</>\n");
    }
    Ok(Written { text: writer.out, notes: writer.notes })
}

/// Names of components, and how many have each. A variant goes by the name of its set.
fn components(doc: &Document) -> HashMap<Text, usize> {
    let mut out = HashMap::new();
    for node in doc.nodes().filter(|n| n.component().is_some() && set_of(doc, n.id).is_none()) {
        *out.entry(node.name.clone()).or_default() += 1;
    }
    out
}

/// What each variable is called here: its name, with its collection, or its id when neither is its own.
fn variables(doc: &Document) -> HashMap<String, String> {
    let all: Vec<(Id, [String; 2])> = doc
        .nodes()
        .filter_map(|n| n.extra.variable.as_ref().map(|v| (n, v)))
        .map(|(n, v)| {
            let set = if let VarRef::Id(id) = &v.set { doc.get(*id).map(|s| s.name.to_string()) } else { None };
            (n.id, [n.name.to_string(), format!("{}/{}", set.unwrap_or_default(), n.name)])
        })
        .collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    all.iter().flat_map(|(_, names)| names).for_each(|name| *counts.entry(name).or_default() += 1);
    let call = |(id, names): &(Id, [String; 2])| (id.to_string(), names.iter().find(|n| counts[n.as_str()] == 1).cloned().unwrap_or_else(|| id.to_string()));
    all.iter().map(call).collect()
}

/// The layer an instance is called after: its component, or the set of that when properties pick
/// the variant.
fn family(doc: &Document, main: Id) -> Id {
    set_of(doc, main).filter(|_| !variant_values(doc, main).is_empty()).unwrap_or(main)
}

/// Ids for layers that others here name, and that do not have a name of their own.
fn marks(doc: &Document, all: &[Id]) -> HashMap<Id, Option<String>> {
    let inside: HashSet<Id> = all.iter().copied().collect();
    // An instance looks for its component among those only, and a connector among all layers.
    let (mut names, mut components): (HashMap<&str, usize>, HashMap<&str, usize>) = Default::default();
    for node in all.iter().filter_map(|id| doc.get(*id)) {
        *names.entry(&node.name).or_default() += 1;
        *components.entry(&node.name).or_default() += usize::from(node.component().is_some());
    }
    let joined = all.iter().filter_map(|id| doc.get(*id)).flat_map(|node| {
        let ends = doc.connector(node.id).map(|line| line.ends).unwrap_or_default().into_iter().flatten().map(|end| (end.node, &names));
        node.instance().map(|i| (family(doc, i.main), &components)).into_iter().chain(ends).collect::<Vec<_>>()
    });
    let mut out: HashMap<Id, Option<String>> = HashMap::new();
    for (id, among) in joined.filter(|(id, _)| inside.contains(id)) {
        let count = out.len() + 1;
        let Some(node) = doc.get(id) else { continue };
        let is_own = among.get(&*node.name) == Some(&1) && !node.name.trim().is_empty();
        let mark = out.entry(id).or_default();
        if !is_own && mark.is_none() {
            *mark = Some(format!("layer-{count}"));
        }
    }
    out
}

struct Writer<'a> {
    doc: &'a Document,
    scene: &'a mut Scene,
    out: String,
    notes: Vec<String>,
    /// Layers others here name, with an id where their name is not enough.
    marks: HashMap<Id, Option<String>>,
    components: HashMap<Text, usize>,
    variables: HashMap<String, String>,
}

impl Writer<'_> {
    fn note(&mut self, name: &str, what: &str) {
        let note = format!("{name}: {what}");
        if self.notes.len() < 50 && !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }

    fn shown(&mut self, id: Id) -> Object {
        api::node(self.doc, self.scene, id, Detail::Full).and_then(|v| v.as_object().cloned()).unwrap_or_default()
    }

    /// `offered` are the properties of the component around the layer.
    fn element(&mut self, id: Id, depth: usize, around: Around, offered: &[PropDef]) -> Result<()> {
        let node = self.scene.node(self.doc, id).ok_or("the layer does not exist")?;
        let mut given = self.shown(id);
        // A rectangle whose points were edited is a vector by another name.
        let kind = if matches!(node.shape, Shape::Vector(_)) { "VECTOR" } else { given["type"].as_str().unwrap_or_default() }.to_owned();
        if let Some(line) = self.doc.connector(id) {
            self.connector(&node, line, depth);
            return Ok(());
        }
        let Some(tag) = element_of(&kind) else {
            self.note(&node.name, "this kind of layer is left out");
            return Ok(());
        };
        if given.shift_remove(crate::board::TOPIC).is_some() {
            self.note(&node.name, "a topic of a mind map is only a shape");
        }
        let mut props = self.identity(&node, &kind, &mut given);
        let refs = given.shift_remove("componentPropertyReferences").and_then(|v| v.as_object().cloned()).unwrap_or_default();
        let (own, definitions) = if node.component().is_some() { self.offers(&node, &mut given) } else { (Vec::new(), None) };
        let offered = if own.is_empty() { offered } else { &own[..] };
        let words = if kind == "TEXT" && !refs.contains_key("characters") { self.words(&mut given) } else { None };
        let mut body = Vec::new();
        if kind == "INSTANCE" {
            self.instance(&node, given, around, &mut props);
            let slots = self.slots(&node);
            if !slots.is_empty() {
                self.open(tag, &props, depth);
                self.out.push_str(">\n");
                for (name, content, around) in slots {
                    self.open("Slot", &[("name".into(), name.into())], depth + 1);
                    self.out.push_str(">\n");
                    for child in self.doc.children(content).to_vec() {
                        self.element(child, depth + 2, around, &[])?;
                    }
                    let _ = writeln!(self.out, "{}</Slot>", "  ".repeat(depth + 1));
                }
                let _ = writeln!(self.out, "{}</{tag}>", "  ".repeat(depth));
                return Ok(());
            }
        } else {
            self.path(&node, &mut given, &mut props);
            let mut shown = Shown::new(&self.variables, given);
            body = self.doc.children(id).to_vec();
            shown.is_empty = node.stack.is_some() && body.iter().filter_map(|id| self.doc.get(*id)).all(|n| n.item.absolute || !n.visible);
            shown.layer(&node, around);
            props.extend(shown.out);
        }
        follow(&refs, offered, &mut props);
        props.extend(definitions.map(|list| ("componentPropertyDefinitions".to_owned(), list)));
        self.open(tag, &props, depth);
        if let Some(words) = words {
            let _ = writeln!(self.out, ">{words}</{tag}>");
            return Ok(());
        }
        if body.is_empty() || id.is_virtual() {
            self.out.push_str(" />\n");
            return Ok(());
        }
        self.out.push_str(">\n");
        let around = Around::of(&node);
        for child in body {
            self.element(child, depth + 1, around, offered)?;
        }
        let _ = writeln!(self.out, "{}</{tag}>", "  ".repeat(depth));
        Ok(())
    }

    /// Its id and name, where they are not what a new layer would have.
    fn identity(&self, node: &Node, kind: &str, given: &mut Object) -> Vec<(String, Value)> {
        let mark = self.marks.get(&node.id);
        let usual = match given.get("characters").and_then(Value::as_str) {
            Some(text) => title(text),
            None => default_name(kind),
        };
        let mut out = Vec::new();
        out.extend(mark.and_then(Clone::clone).map(|id| ("id".to_owned(), id.into())));
        let name = given.shift_remove("name").filter(|name| *name != usual || mark.is_some() || kind == "INSTANCE");
        out.extend(name.map(|name| ("name".to_owned(), name)));
        out
    }

    /// Properties layers inside can follow by name, and those that have to be written out.
    fn offers(&self, node: &Node, given: &mut Object) -> (Vec<PropDef>, Option<Value>) {
        let all = crate::edit::definitions(self.doc, node.id);
        given.shift_remove("componentPropertyDefinitions");
        // The variants of a set write its properties.
        if node.component().is_some_and(|c| c.is_set) {
            return (all, None);
        }
        // What no variant follows is written once, in the first of them.
        let set = set_of(self.doc, node.id);
        if set.is_some_and(|set| self.doc.children(set).first() != Some(&node.id)) {
            return (all, None);
        }
        // The first layer that follows a property gives it its value, which may not be the usual one.
        let mut first: HashMap<Id, Value> = HashMap::new();
        for layer in self.doc.subtree(set.unwrap_or(node.id)).into_iter().filter_map(|id| self.doc.get(id)) {
            for follows in layer.extra.prop_refs.iter() {
                first.entry(property_of(self.doc, node.id, follows.def)).or_insert_with(|| self.own_value(layer, follows.field));
            }
        }
        let usual = |d: &PropDef| d.value.as_ref().map(api::prop_value).unwrap_or_default();
        let rest = all.iter().filter(|d| d.kind != PropKind::Variant && first.get(&d.id) != Some(&usual(d)));
        let rest: Vec<Value> = rest.map(|d| json!({"name": &*d.name, "type": d.kind.public(), "defaultValue": usual(d)})).collect();
        (all, (!rest.is_empty()).then(|| rest.into()))
    }

    /// What a layer has where it follows a property.
    fn own_value(&self, layer: &Node, field: PropField) -> Value {
        match field {
            PropField::Visible => layer.visible.into(),
            PropField::Text => layer.text().map(|t| t.characters.to_string()).into(),
            PropField::Swap => {
                let Some(target) = layer.instance().map(|i| family(self.doc, i.main)) else { return Value::Null };
                let is_set = self.doc.get(target).and_then(|n| n.component()).is_some_and(|c| c.is_set);
                let shown = if is_set { self.doc.children(target).first().copied().unwrap_or(target) } else { target };
                shown.to_string().into()
            }
            PropField::Slot => Value::Null,
        }
    }

    fn instance(&mut self, node: &Node, mut given: Object, around: Around, props: &mut Vec<(String, Value)>) {
        let Some(instance) = node.instance().cloned() else { return };
        if instance.scale != 1.0 {
            self.note(&node.name, "the scale of the instance is left out");
        }
        let target = family(self.doc, instance.main);
        let name = self.doc.get(target).map(|n| n.name.clone()).unwrap_or_default();
        let call = match self.marks.get(&target) {
            Some(Some(id)) => id.clone(),
            Some(None) => name.to_string(),
            None if self.components.get(&name) == Some(&1) && set_of(self.doc, target).is_none() => name.to_string(),
            None => target.to_string(),
        };
        if props.iter().any(|(key, value)| key == "name" && *value == *name) {
            props.retain(|(key, _)| key != "name");
        }
        props.push(("of".into(), call.into()));
        let first = self.doc.children(target).first().copied().filter(|_| target != instance.main).unwrap_or(instance.main);
        props.extend(self.values(node, first));
        given.shift_remove("mainComponent");
        given.shift_remove("componentProperties");
        let base = self.shown(instance.main);
        let size = [("width", "w", "layoutSizingHorizontal"), ("height", "h", "layoutSizingVertical")];
        for key in ["x", "y"] {
            let value = given.shift_remove(key).filter(|v| *v != 0 && !(around.in_flow && !node.item.absolute));
            props.extend(value.map(|v| (key.to_owned(), v)));
        }
        if given.shift_remove("layoutPositioning").is_some() {
            props.push(("position".into(), "absolute".into()));
        }
        for (key, name, sizing) in size {
            let (value, mode) = (given.shift_remove(key), given.shift_remove(sizing));
            if mode.as_ref().is_some_and(|m| m == "FILL") {
                let hugs = around.hugs[usize::from(name == "h")];
                props.push((name.into(), if hugs { value.unwrap_or_default() } else { "fill".into() }));
                props.extend(hugs.then(|| (sizing.to_owned(), "FILL".into())));
            } else if mode.is_none_or(|m| m != "HUG") && value != base.get(key).cloned() {
                props.extend(value.map(|v| (name.to_owned(), v)));
            }
        }
        props.extend(self.differs(given, &base));
        let overrides = self.overrides(node.id, &instance);
        if !overrides.is_empty() {
            props.push(("overrides".into(), overrides.into()));
        }
    }

    /// Property values of an instance that are not those of the component it starts with.
    fn values(&mut self, node: &Node, first: Id) -> Vec<(String, Value)> {
        let Some(base) = self.doc.get(first).map(|n| component_values(self.doc, n)) else { return Vec::new() };
        let definitions = crate::edit::definitions(self.doc, node.instance().map_or(first, |i| i.main));
        let slots: HashSet<String> = definitions.iter().filter(|d| d.kind == PropKind::Slot).map(|d| called(&definitions, d)).collect();
        let (mut out, mut more) = (Vec::new(), Object::new());
        for (key, value) in component_values(self.doc, node).into_iter().filter(|(key, value)| base.get(key) != Some(value)) {
            if slots.contains(&key) {
                continue;
            }
            let is_word = key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || !c.is_ascii());
            if is_word && key.chars().next().is_some_and(|c| c.is_uppercase() || !c.is_ascii()) {
                out.push((key, value));
            } else {
                more.insert(key, value);
            }
        }
        if !more.is_empty() {
            out.push(("properties".into(), more.into()));
        }
        out
    }

    /// What an instance has in its slots: the name of each, a frame with the layers and where they stand.
    fn slots(&self, node: &Node) -> Vec<(String, Id, Around)> {
        let Some(instance) = node.instance() else { return Vec::new() };
        let (doc, main) = (self.doc, instance.main);
        let all = crate::edit::definitions(doc, main);
        let filled = |def: &PropDef| {
            let is_given = |a: &&Assignment| property_of(doc, main, a.def) == property_of(doc, main, def.id);
            let content = instance.assignments.iter().find(is_given)?.value.slot_content()?;
            let around = slot_in(doc, main, def.id).map(|frame| Around::of(frame)).unwrap_or_default();
            doc.get(content).map(|frame| (called(&all, def), frame.id, around))
        };
        all.iter().filter(|d| d.kind == PropKind::Slot).filter_map(filled).collect()
    }

    /// What an instance or a layer in it has in another way than its component.
    fn differs(&self, given: Object, base: &Object) -> Vec<(String, Value)> {
        let same = ["id", "type", "name", "parent", "component", "children", "overrideCount", "mainComponentName", "scaleFactor", "vertexCount", "componentPropertyReferences", "componentPropertyDefinitions", "description"];
        // What is left out is at its default.
        let defaults = [
            ("fills", json!([])), ("strokes", json!([])), ("effects", json!([])), ("cornerRadius", 0.into()), ("opacity", 1.into()), ("visible", true.into()),
            ("rotation", 0.into()), ("textDecoration", "NONE".into()), ("textCase", "ORIGINAL".into()), ("hyperlink", Value::Null),
        ];
        let gone = defaults.into_iter().filter(|(key, _)| base.contains_key(*key) && !given.contains_key(*key)).map(|(key, value)| (key.to_owned(), value));
        let mut gone: Vec<_> = gone.collect();
        // One weight for all sides in place of one for each.
        if base.contains_key("strokeWeights") && !given.contains_key("strokeWeights") {
            gone.push(("strokeWeight".into(), given.get("strokeWeight").cloned().unwrap_or_else(|| 1.into())));
        }
        let changed = given.into_iter().filter(|(key, value)| !same.contains(&key.as_str()) && base.get(key) != Some(value));
        let fills = if base.get("type").is_some_and(|kind| kind == "TEXT") { "color" } else { "bg" };
        let call = |(key, value): (String, Value)| match key.as_str() {
            "fills" => (fills.to_owned(), paints(&self.variables, value)),
            "strokes" => ("stroke".to_owned(), paints(&self.variables, value)),
            _ => (short(&key).map_or(key, str::to_owned), clean(&self.variables, value)),
        };
        changed.chain(gone).map(call).collect()
    }

    /// Changes to layers inside an instance, by their names there.
    fn overrides(&mut self, id: Id, instance: &Instance) -> Object {
        let mut out = Object::new();
        for one in instance.overrides.iter().filter(|o| *o.path != [instance.main]) {
            let Some(layer) = self.scene.at_path(self.doc, id, &one.path) else { continue };
            let source = match &one.path[..] {
                [only] => Some(*only),
                [nested, rest @ ..] => self.scene.at_path(self.doc, *nested, rest),
                [] => None,
            };
            let (Some(source), Some(name)) = (source, name_in(self.doc, self.scene, id, layer)) else { continue };
            let (mut given, base) = (self.shown(layer), self.shown(source));
            // The layout works these out again.
            let is_sized = one.fields.iter().any(|(key, _)| *key == *"size");
            let fills = ["layoutSizingHorizontal", "layoutSizingVertical"].map(|key| given.get(key).is_some_and(|v| v == "FILL"));
            for (key, goes) in [("x", true), ("y", true), ("width", !is_sized || fills[0]), ("height", !is_sized || fills[1])] {
                if goes {
                    given.shift_remove(key);
                }
            }
            if base.get("componentPropertyReferences").is_some_and(|refs| refs.get("characters").is_some()) {
                given.shift_remove("characters");
            }
            let set: Object = self.differs(given, &base).into_iter().collect();
            if !set.is_empty() {
                out.insert(name, set.into());
            }
        }
        out
    }

    fn connector(&mut self, node: &Node, line: &Connector, depth: usize) {
        let mut props = Vec::new();
        for (end, (key, side)) in line.ends.iter().zip([("from", "fromSide"), ("to", "toSide")]) {
            let Some(joint) = end else {
                self.note(&node.name, "a connector with a free end is left out");
                return;
            };
            let name = match self.marks.get(&joint.node) {
                Some(Some(id)) => id.clone(),
                Some(None) => self.doc.get(joint.node).map(|n| n.name.to_string()).unwrap_or_default(),
                None => joint.node.to_string(),
            };
            props.push((key.to_owned(), Value::from(name)));
            props.extend(joint.side.map(|s| (side.to_owned(), s.name().to_lowercase().into())));
        }
        let value = line.value();
        let way = value["line"].as_str().filter(|way| *way != "ELBOWED").map(|way| ("line".to_owned(), way.to_lowercase().into()));
        props.extend(way);
        for (key, cap, usual) in [("startCap", line.caps[0], Cap::None), ("endCap", line.caps[1], Cap::LineArrow)] {
            props.extend((cap != usual).then(|| (key.to_owned(), cap.public().to_lowercase().into())));
        }
        let color = node.strokes.first().filter(|p| p.kind == PaintKind::Solid).map(|p| api::show_color(p.color));
        props.extend(color.map(|color| ("color".to_owned(), color.into())));
        props.extend((node.stroke.weight != 2.0).then(|| ("weight".to_owned(), api::round(node.stroke.weight))));
        self.open("Connector", &props, depth);
        let label = line.label.and_then(|id| self.doc.get(id)).and_then(|n| n.text().map(|t| t.characters.to_string())).filter(|t| !t.is_empty());
        match label {
            Some(label) => {
                let _ = writeln!(self.out, ">{}</Connector>", plain(&label));
            }
            None => self.out.push_str(" />\n"),
        }
    }

    /// The points of a vector, as a path where that says all.
    fn path(&self, node: &Node, given: &mut Object, props: &mut Vec<(String, Value)>) {
        let Shape::Vector(net) = &node.shape else { return };
        let size = Size::new(node.size[0].into(), node.size[1].into());
        let mut path = BezPath::new();
        for chain in chains(net, size, 0.0) {
            path.extend(chain.path);
        }
        let even_odd = net.regions.first().is_some_and(|r| r.even_odd);
        let d = path.to_svg();
        let again = BezPath::from_svg(&d).map(|path| api::show_network(&from_path(&path, even_odd), node.size));
        let exact = api::show_network(net, node.size);
        if again.is_ok_and(|again| again == exact) {
            props.push(("d".into(), d.into()));
            props.extend(even_odd.then(|| ("fillRule".to_owned(), "evenodd".into())));
        } else {
            props.push(("vectorNetwork".into(), exact));
        }
        given.shift_remove("vertexCount");
    }

    /// The characters of a text with the looks of its parts. What cannot stand between tags stays in `given`.
    fn words(&self, given: &mut Object) -> Option<String> {
        let text = given.get("characters")?.as_str()?.to_owned();
        let lists = given.get("lists").and_then(Value::as_array).cloned();
        // Only items have a level between tags.
        if lists.iter().flatten().any(|l| l["type"] == "NONE" && l["indent"].as_u64() > Some(0)) {
            return None;
        }
        if text.is_empty() || lists.is_some() && text.split('\n').any(|line| line.trim().is_empty()) {
            return None;
        }
        // A variable sets it as a whole.
        if given.get("boundVariables").is_some_and(|bound| bound.get("characters").is_some()) {
            return None;
        }
        given.shift_remove("characters");
        given.shift_remove("lists");
        let base = given.get("fontStyle").and_then(Value::as_str).unwrap_or("Regular").to_owned();
        let spans: Vec<(usize, usize, String)> = given.shift_remove("styledRanges").and_then(|v| v.as_array().cloned()).unwrap_or_default().iter().filter_map(|span| {
            let mut look = span.as_object()?.clone();
            let mut at = |key: &str| look.shift_remove(key).and_then(|v| v.as_u64()).map(|unit| byte_at(&text, unit as u32));
            let (start, end) = (at("start")?, at("end")?);
            let mut shown = Shown::new(&self.variables, look);
            shown.letters(Some(&base));
            shown.rest();
            Some((start, end, shown.out.iter().map(|(key, value)| format!(" {}", attribute(key, value))).collect()))
        }).collect();
        // One line or run after another, each cut where the looks change.
        let pieces = |from: usize, to: usize| {
            let mut out = String::new();
            let mut at = from;
            for (start, end, look) in spans.iter().filter(|(start, end, _)| *end > from && *start < to) {
                let (start, end) = ((*start).max(from), (*end).min(to));
                let _ = write!(out, "{}<Span{look}>{}</Span>", plain(&text[at..start]), plain(&text[start..end]));
                at = end;
            }
            out + &plain(&text[at..to])
        };
        let Some(lists) = lists else { return Some(pieces(0, text.len())) };
        let mut out = String::new();
        let mut at = 0;
        for (index, line) in text.split('\n').enumerate() {
            let list = lists.get(index).cloned().unwrap_or_default();
            let kind = list["type"].as_str().filter(|kind| *kind != "NONE").map(|kind| format!(" list=\"{}\"", kind.to_lowercase())).unwrap_or_default();
            let level = list["indent"].as_u64().filter(|n| *n != 1 && !kind.is_empty()).map(|n| format!(" level={{{n}}}")).unwrap_or_default();
            let _ = write!(out, "<Paragraph{kind}{level}>{}</Paragraph>", pieces(at, at + line.len()));
            at += line.len() + 1;
        }
        Some(out)
    }

    fn open(&mut self, tag: &str, props: &[(String, Value)], depth: usize) {
        let space = "  ".repeat(depth);
        let all: Vec<String> = props.iter().map(|(key, value)| attribute(key, value)).collect();
        let _ = write!(self.out, "{space}<{tag}");
        let is_wide = space.len() + all.iter().map(|a| a.chars().count() + 1).sum::<usize>() > WIDE;
        for one in all {
            let _ = if is_wide { write!(self.out, "\n{space}  {one}") } else { write!(self.out, " {one}") };
        }
    }
}

/// Write what follows a property of the component as a call that names it.
fn follow(refs: &Object, offered: &[PropDef], props: &mut Vec<(String, Value)>) {
    for (field, id) in refs {
        let Some(def) = offered.iter().find(|d| *id == *d.id.to_string()) else { continue };
        let call = |value: Value| json!({"$property": &*def.name, "default": value});
        let (key, usual) = match field.as_str() {
            "characters" => ("text", "".into()),
            "visible" => ("visible", true.into()),
            "mainComponent" => ("of", Value::Null),
            other => {
                props.push((other.to_owned(), def.name.to_string().into()));
                continue;
            }
        };
        match props.iter_mut().find(|(known, _)| known == key) {
            Some((_, value)) => *value = call(value.take()),
            None => props.push((key.to_owned(), call(usual))),
        }
    }
}

/// How a layer inside an instance is found again: the names that lead to it, numbered where several
/// beside each other share one.
pub fn name_in(doc: &Document, scene: &mut Scene, instance: Id, layer: Id) -> Option<String> {
    let mut steps = Vec::new();
    let mut at = layer;
    while at != instance {
        let parent = scene.parent(doc, at)?;
        let name = scene.node(doc, at)?.name.to_string();
        let beside = scene.children(doc, parent);
        let alike: Vec<Id> = beside.into_iter().filter(|id| scene.node(doc, *id).is_some_and(|n| *n.name == *name)).collect();
        let place = alike.iter().position(|id| *id == at)? + 1;
        steps.push(if alike.len() > 1 { format!("{name}#{place}") } else { name });
        at = parent;
    }
    steps.reverse();
    Some(steps.join("/"))
}

/// A property with its value, in the shortest way to write it.
fn attribute(key: &str, value: &Value) -> String {
    match value {
        Value::Bool(true) => key.to_owned(),
        Value::String(text) if !text.contains(['"', '&', '\\']) && !text.contains(char::is_control) => format!("{key}=\"{text}\""),
        other => format!("{key}={{{}}}", literal(other)),
    }
}

fn literal(value: &Value) -> String {
    let word = |key: &str| key.starts_with(|c: char| c.is_ascii_alphabetic()) && key.chars().all(|c| c.is_ascii_alphanumeric());
    match value {
        Value::Object(map) => {
            if let Some(name) = map.get("$variable") {
                return format!("variable({name})");
            }
            if let Some(name) = map.get("$property") {
                return format!("property({name}, {})", literal(&map["default"]));
            }
            let inside = map.iter().map(|(key, v)| format!("{}: {}", if word(key) { key.clone() } else { Value::from(key.as_str()).to_string() }, literal(v)));
            format!("{{ {} }}", inside.collect::<Vec<_>>().join(", "))
        }
        Value::Array(list) => format!("[{}]", list.iter().map(literal).collect::<Vec<_>>().join(", ")),
        other => other.to_string(),
    }
}

/// Text between tags, in braces where JSX would read it in another way.
fn plain(text: &str) -> String {
    let is_plain = !text.contains(['<', '>', '{', '}', '&', '\n', '\r', '\u{a0}']);
    if is_plain { text.to_owned() } else { format!("{{{}}}", Value::from(text)) }
}
