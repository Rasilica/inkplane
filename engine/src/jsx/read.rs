//! Elements as the layers `create_node` makes.

use super::{
    parse::{Element, Inside},
    props::{Draft, SHORT},
};
use crate::{
    api::Object,
    doc::{Document, Result},
    spec::component,
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// Names of elements, and the layers they make.
const ELEMENTS: &[(&str, &str)] = &[
    ("Frame", "FRAME"),
    ("View", "FRAME"),
    ("Section", "SECTION"),
    ("Group", "GROUP"),
    ("Component", "COMPONENT"),
    ("ComponentSet", "COMPONENT_SET"),
    ("Instance", "INSTANCE"),
    ("Rectangle", "RECTANGLE"),
    ("Rect", "RECTANGLE"),
    ("Ellipse", "ELLIPSE"),
    ("Polygon", "POLYGON"),
    ("Star", "STAR"),
    ("Line", "LINE"),
    ("Arrow", "ARROW"),
    ("Vector", "VECTOR"),
    ("Boolean", "BOOLEAN_OPERATION"),
    ("Text", "TEXT"),
    ("Slice", "SLICE"),
    ("Icon", "ICON"),
    ("Svg", "SVG"),
    ("Sticky", "STICKY"),
    ("Shape", "SHAPE_WITH_TEXT"),
    ("Connector", "CONNECTOR"),
];

pub fn kind_of(name: &str) -> Option<&'static str> {
    ELEMENTS.iter().find(|(element, _)| *element == name).map(|(_, kind)| *kind)
}

/// The element that stands for a kind of layer.
pub fn element_of(kind: &str) -> Option<&'static str> {
    ELEMENTS.iter().find(|(_, known)| *known == kind).map(|(element, _)| *element)
}

/// `in_flow` says whether the layer they go into arranges what is in it.
pub fn layers(doc: &Document, elements: &[Element], in_flow: bool) -> Result<Vec<Object>> {
    let mut joined = HashSet::new();
    for_each(elements.iter().collect(), &mut |e| {
        let named = ["of", "component", "from", "to"].iter().filter_map(|key| e.props.get(*key));
        joined.extend(named.filter_map(|v| v.get("default").unwrap_or(v).as_str()).map(str::to_owned));
    });
    let mut marks: HashMap<String, Vec<bool>> = HashMap::new();
    for_each(elements.iter().collect(), &mut |e| {
        if let Some(mark) = mark_of(e).filter(|mark| joined.contains(*mark)) {
            marks.entry(mark.to_owned()).or_default().push(e.name.starts_with("Component"));
        }
    });
    let mut reader = Reader { doc, marks, offered: Vec::new(), known: HashMap::new() };
    elements.iter().map(|e| reader.layer(e, in_flow)).collect()
}

fn for_each<'a>(elements: Vec<&'a Element>, visit: &mut impl FnMut(&'a Element)) {
    for element in elements {
        visit(element);
        for_each(element.inside.iter().filter_map(|i| if let Inside::Element(e) = i { Some(e) } else { None }).collect(), visit);
    }
}

/// What other elements call this one.
fn mark_of(element: &Element) -> Option<&str> {
    ["id", "name"].iter().find_map(|key| element.props.get(*key)).and_then(Value::as_str)
}

struct Reader<'a> {
    doc: &'a Document,
    /// Names other elements use, and whether each element called so is a component.
    marks: HashMap<String, Vec<bool>>,
    /// Properties of the components around the current element, from the outside in.
    offered: Vec<Vec<Value>>,
    /// Components of the document by name.
    known: HashMap<String, Option<String>>,
}

impl Reader<'_> {
    fn layer(&mut self, element: &Element, in_flow: bool) -> Result<Object> {
        // The innermost element names its line.
        self.made(element, in_flow).map_err(|what| if what.starts_with("line ") { what } else { format!("line {}: {what}", element.line) })
    }

    fn made(&mut self, element: &Element, in_flow: bool) -> Result<Object> {
        let tag = element.name.as_str();
        let Some(kind) = kind_of(tag) else {
            let names: Vec<_> = ELEMENTS.iter().map(|(name, _)| *name).collect();
            return Err(format!("there is no element <{tag}>; use {}", names.join(", ")));
        };
        let mut given = element.props.clone();
        let mark = mark_of(element).filter(|mark| self.marks.contains_key(*mark)).map(str::to_owned);
        ["id", "key", "ref"].iter().for_each(|key| {
            given.shift_remove(*key);
        });
        if kind == "COMPONENT" {
            self.offered.push(Vec::new());
        }
        self.follow(&mut given)?;
        if kind == "INSTANCE" {
            self.instance(&mut given)?;
        }
        if kind == "CONNECTOR" {
            self.ends(&mut given)?;
        }
        let words = match kind {
            "TEXT" | "STICKY" | "SHAPE_WITH_TEXT" | "CONNECTOR" => Some(self.words(element, &given)?),
            _ => None,
        };
        let (mut out, stretches) = Draft::new(self.doc, kind, given).finish(in_flow)?;
        out.insert("type".into(), kind.into());
        if let Some(mark) = mark {
            out.insert("ref".into(), mark.into());
        }
        match words {
            Some(words) => words.put(kind, &mut out)?,
            None if kind == "INSTANCE" => self.slots(element, &mut out)?,
            None => self.children(element, stretches, out.get("layoutMode").is_some_and(|m| m != "NONE"), &mut out)?,
        }
        if kind == "COMPONENT" {
            let offered = self.offered.pop().unwrap_or_default();
            if !offered.is_empty() {
                let all = out.entry("componentPropertyDefinitions").or_insert_with(|| json!([]));
                let all = all.as_array_mut().ok_or("componentPropertyDefinitions has to be a list")?;
                let fresh: Vec<Value> = offered.into_iter().filter(|new| all.iter().all(|known| !is_same(known, new))).collect();
                all.extend(fresh);
            }
        }
        Ok(out)
    }

    fn children(&mut self, element: &Element, stretches: bool, in_flow: bool, out: &mut Object) -> Result<()> {
        let mode = out.get("layoutMode").and_then(Value::as_str).unwrap_or("NONE").to_owned();
        let mut children = Vec::new();
        for inside in &element.inside {
            match inside {
                Inside::Element(child) => {
                    let mut child = self.layer(child, in_flow)?;
                    if stretches && mode != "GRID" {
                        stretch(&mut child, mode == "VERTICAL");
                    }
                    children.push(child.into());
                }
                Inside::Text(text) if text.trim().is_empty() => {}
                Inside::Text(_) => return Err(format!("text has to be inside <Text>, not <{}>", element.name)),
            }
        }
        if !children.is_empty() {
            out.insert("children".into(), Value::Array(children));
        }
        Ok(())
    }

    /// What an instance shows in the slots of its component.
    fn slots(&mut self, element: &Element, out: &mut Object) -> Result<()> {
        // Layers in a slot are not part of a component around the instance.
        let offered = std::mem::take(&mut self.offered);
        let mut slots = Vec::new();
        for inside in &element.inside {
            let slot = match inside {
                Inside::Element(slot) if slot.name == "Slot" => slot,
                Inside::Text(text) if text.trim().is_empty() => continue,
                _ => return Err("an instance shows the layers of its component; only <Slot> can be inside it".into()),
            };
            let name = mark_of(slot).ok_or("a <Slot> needs the name of a property")?;
            let mut filled = Object::from_iter([("name".to_owned(), name.into())]);
            self.children(slot, false, true, &mut filled)?;
            slots.push(filled.into());
        }
        self.offered = offered;
        if !slots.is_empty() {
            out.insert("slots".into(), Value::Array(slots));
        }
        Ok(())
    }

    /// Take the properties a layer follows, and offer them on the component around it.
    fn follow(&mut self, given: &mut Object) -> Result<()> {
        let mut refs = Object::new();
        if let Some(slot) = given.shift_remove("slot") {
            let name = slot.as_str().ok_or("slot is the name of a property")?;
            self.offer(json!({"name": name, "type": "SLOT"}))?;
            refs.insert("slot".into(), format!("${name}").into());
        }
        for (key, value) in given.iter_mut() {
            let Some(name) = value.get("$property").and_then(Value::as_str).map(str::to_owned) else { continue };
            let (field, kind) = match key.as_str() {
                "text" | "characters" => ("characters", "TEXT"),
                "visible" => ("visible", "BOOLEAN"),
                "of" | "component" => ("mainComponent", "INSTANCE_SWAP"),
                other => return Err(format!("`{other}` cannot be a property of a component; text, visible and of can")),
            };
            let default = value["default"].take();
            let shown = if kind == "INSTANCE_SWAP" {
                self.component(default.as_str().unwrap_or_default())?.into()
            } else if default.is_null() {
                if kind == "BOOLEAN" { true.into() } else { name.as_str().into() }
            } else {
                default.clone()
            };
            self.offer(json!({"name": name, "type": kind, "defaultValue": shown}))?;
            refs.insert(field.into(), format!("${name}").into());
            *value = if kind == "INSTANCE_SWAP" { default } else { shown };
        }
        if !refs.is_empty() {
            given.insert("componentPropertyReferences".into(), refs.into());
        }
        Ok(())
    }

    /// Let the component around have a property, unless it does already.
    fn offer(&mut self, definition: Value) -> Result<()> {
        let offered = self.offered.last_mut().ok_or("property() and slot need a <Component> around the layer")?;
        if offered.iter().all(|known| !is_same(known, &definition)) {
            offered.push(definition);
        }
        Ok(())
    }

    /// The component an instance shows, and what it sets of it.
    fn instance(&mut self, given: &mut Object) -> Result<()> {
        let of = ["of", "component"].iter().find_map(|key| given.shift_remove(*key));
        if let Some(of) = of {
            let main = self.component(of.as_str().ok_or("`of` is the name or id of a component")?)?;
            given.insert("mainComponent".into(), main.into());
        }
        let is_own = |key: &str| key.chars().next().is_some_and(|c| c.is_uppercase() || !c.is_ascii());
        let own: Vec<String> = given.keys().filter(|key| is_own(key)).cloned().collect();
        let mut values: Object = own.into_iter().filter_map(|key| given.shift_remove_entry(&key)).collect();
        if let Some(Value::Object(more)) = given.shift_remove("properties") {
            values.extend(more);
        }
        if !values.is_empty() {
            given.insert("componentProperties".into(), values.into());
        }
        if let Some(Value::Object(overrides)) = given.shift_remove("overrides") {
            let one = |(layer, set): (String, Value)| {
                let set = set.as_object().cloned().ok_or_else(|| format!("the override of “{layer}” has to be an object"))?;
                let (set, _) = Draft::new(self.doc, "TEXT", set).finish(false)?;
                Ok(json!({"named": layer, "set": set}))
            };
            let all = overrides.into_iter().map(one).collect::<Result<Vec<_>>>()?;
            given.insert("overrides".into(), all.into());
        }
        Ok(())
    }

    /// A component of this JSX or of the document.
    fn component(&mut self, name: &str) -> Result<String> {
        match self.marks.get(name).map(|all| all.iter().filter(|is_component| **is_component).count()) {
            Some(1) => return Ok(format!("${name}")),
            Some(2..) => return Err(format!("several components here are called “{name}”; give them an id")),
            _ => {}
        }
        let doc = self.doc;
        let found = self.known.entry(name.to_owned()).or_insert_with(|| component(doc, Some(name), Some(name), None).map(|id| id.to_string()));
        found.clone().ok_or_else(|| format!("there is no component “{name}”"))
    }

    /// Layers a connector joins: those of this JSX, or others by their id.
    fn ends(&self, given: &mut Object) -> Result<()> {
        for key in ["from", "to"] {
            let Some(name) = given.get(key).and_then(Value::as_str) else { continue };
            match self.marks.get(name).map_or(0, Vec::len) {
                0 => {}
                1 => {
                    let name = format!("${name}");
                    given.insert(key.into(), name.into());
                }
                _ => return Err(format!("several layers here are called “{name}”; give them an id")),
            }
        }
        Ok(())
    }

    fn words(&self, element: &Element, given: &Object) -> Result<Words> {
        let mut words = Words { text: String::new(), spans: Vec::new(), paragraphs: Vec::new(), is_ended: false };
        let font = given.iter().filter(|(key, _)| FONT.contains(&key.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
        self.collect(element, &font, &Object::new(), &mut words)?;
        Ok(words)
    }

    /// Texts with what they look like. `font` is what weight and slant come from.
    fn collect(&self, element: &Element, font: &Object, look: &Object, out: &mut Words) -> Result<()> {
        for inside in &element.inside {
            let child = match inside {
                Inside::Text(text) => {
                    out.add(text, look);
                    continue;
                }
                Inside::Element(child) => child,
            };
            match child.name.as_str() {
                "br" | "Br" => out.add("\n", look),
                "Span" | "Paragraph" => {
                    let mut given = child.props.clone();
                    let mut font = font.clone();
                    font.extend(given.iter().filter(|(key, _)| FONT.contains(&key.as_str())).map(|(k, v)| (k.clone(), v.clone())));
                    if given.keys().any(|key| FONT.contains(&key.as_str())) {
                        given.extend(font.clone());
                    }
                    given.shift_remove("key");
                    let (list, level) = (given.shift_remove("list"), given.shift_remove("level"));
                    let (set, _) = Draft::new(self.doc, "TEXT", given).finish(false).map_err(|what| format!("line {}: {what}", child.line))?;
                    let look: Object = look.clone().into_iter().chain(set).collect();
                    if child.name == "Span" {
                        self.collect(child, &font, &look, out)?;
                    } else {
                        out.paragraph(list, level, |out| self.collect(child, &font, &look, out))?;
                    }
                }
                other => return Err(format!("line {}: a text holds <Span>, <Paragraph> and <br />, not <{other}>", child.line)),
            }
        }
        Ok(())
    }
}

const FONT: [&str; 3] = ["weight", "fontWeight", "italic"];

/// The characters of a text with the looks of its parts.
struct Words {
    text: String,
    spans: Vec<(usize, usize, Object)>,
    /// First and last line with what begins them.
    paragraphs: Vec<(usize, usize, Value)>,
    /// What comes next begins a line of its own.
    is_ended: bool,
}

impl Words {
    fn add(&mut self, text: &str, look: &Object) {
        if text.is_empty() || (self.is_ended && text.trim().is_empty()) {
            return;
        }
        if std::mem::take(&mut self.is_ended) {
            self.text.push('\n');
        }
        let units = |text: &str| text.encode_utf16().count();
        let start = units(&self.text);
        self.text.push_str(text);
        if !look.is_empty() {
            self.spans.push((start, units(&self.text), look.clone()));
        }
    }

    fn paragraph(&mut self, list: Option<Value>, level: Option<Value>, fill: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        // White space of the code around paragraphs is not part of them.
        self.is_ended = !self.text.trim().is_empty();
        if !self.is_ended {
            self.text.clear();
        }
        let first = self.text.matches('\n').count() + usize::from(self.is_ended);
        fill(self)?;
        let last = self.text.matches('\n').count();
        if let Some(list) = list {
            let kind = list.as_str().unwrap_or_default().to_uppercase();
            let indent = level.and_then(|v| v.as_u64()).unwrap_or(1);
            self.paragraphs.push((first, last, json!({"type": kind, "indent": indent})));
        }
        self.is_ended = true;
        Ok(())
    }

    fn put(self, kind: &str, out: &mut Object) -> Result<()> {
        if kind != "TEXT" {
            let key = if kind == "CONNECTOR" { "label" } else { "text" };
            let given = out.shift_remove("characters");
            if !self.text.trim().is_empty() {
                out.insert(key.into(), self.text.into());
            } else if let Some(given) = given {
                out.insert(key.into(), given);
            }
            return Ok(());
        }
        if self.text.is_empty() {
            return Ok(());
        }
        if !self.paragraphs.is_empty() {
            let mut lines = vec![json!({"type": "NONE", "indent": 0}); self.text.matches('\n').count() + 1];
            for (first, last, list) in self.paragraphs {
                lines[first.min(last)..=last].fill(list);
            }
            out.insert("lists".into(), lines.into());
        }
        if !self.spans.is_empty() {
            let span = |(start, end, mut look): (usize, usize, Object)| {
                look.insert("start".into(), start.into());
                look.insert("end".into(), end.into());
                Value::Object(look)
            };
            out.insert("styledRanges".into(), self.spans.into_iter().map(span).collect());
        }
        out.insert("characters".into(), self.text.into());
        Ok(())
    }
}

/// Whether two definitions are of one property. A text and whether it shows can share a name.
fn is_same(a: &Value, b: &Value) -> bool {
    a["name"] == b["name"] && a["type"] == b["type"]
}

/// Let a layer fill a column or row across, when nothing says how large it is there.
fn stretch(layer: &mut Object, is_column: bool) {
    let (size, sizing) = if is_column { ("width", "layoutSizingHorizontal") } else { ("height", "layoutSizingVertical") };
    let bound = layer.get("boundVariables").is_some_and(|b| b.get(size).is_some());
    let is_apart = layer.get("layoutPositioning").is_some_and(|v| v == "ABSOLUTE") || layer.contains_key("inset");
    if !bound && !is_apart && !layer.contains_key(size) && !layer.contains_key(sizing) {
        layer.insert(sizing.into(), "FILL".into());
    }
}

/// The short name of a property.
pub fn short(key: &str) -> Option<&'static str> {
    SHORT.iter().find(|(_, full)| *full == key).map(|(short, _)| *short)
}
