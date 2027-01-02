//! Properties of a layer, as `get_node` shows them, in the short names an element has for them.
//! Whatever has no short name keeps its full one, so that nothing is lost on the way.

use super::read::short;
use crate::{
    api::Object,
    node::{Axis, Kind, Node, Shape},
    text::{attributes, style_name},
};
use serde_json::{Value, json};
use std::collections::HashMap;

/// Names of weights an element can have.
const WEIGHTS: [(u16, &str); 8] =
    [(100, "thin"), (200, "extralight"), (300, "light"), (500, "medium"), (600, "semibold"), (700, "bold"), (800, "extrabold"), (900, "black")];
/// Told by other means, or only for information.
const KNOWN: [&str; 9] = ["id", "type", "parent", "component", "mainComponentName", "overrideCount", "vertexCount", "scaleFactor", "childCount"];

pub struct Shown<'a> {
    /// What each variable is called.
    variables: &'a HashMap<String, String>,
    given: Object,
    bound: Object,
    /// Nothing inside it takes part in its layout.
    pub is_empty: bool,
    pub out: Vec<(String, Value)>,
}

/// Where a layer stands.
#[derive(Clone, Copy, Default)]
pub struct Around {
    pub in_flow: bool,
    /// On a page or in a section, where frames have a fill of their own.
    pub on_page: bool,
    /// Whether the layer around takes its width and height from what is in it.
    pub hugs: [bool; 2],
}

impl Around {
    /// What the layers inside one stand in.
    pub fn of(node: &Node) -> Self {
        let hugs = node.stack.as_ref().map_or([false; 2], |s| {
            if s.axis == Axis::Vertical { [s.hug_counter, s.hug_primary] } else { [s.hug_primary, s.hug_counter] }
        });
        // Variants are made on the page and then combined.
        let is_set = node.component().is_some_and(|c| c.is_set);
        Self { in_flow: node.stack.is_some(), on_page: node.kind == Kind::Section || is_set, hugs }
    }

    pub fn on_page() -> Self {
        Self { on_page: true, ..Self::default() }
    }
}

impl<'a> Shown<'a> {
    pub fn new(variables: &'a HashMap<String, String>, mut given: Object) -> Self {
        for key in KNOWN {
            given.shift_remove(key);
        }
        let bound = given.shift_remove("boundVariables").and_then(|v| v.as_object().cloned()).unwrap_or_default();
        Self { variables, given, bound, is_empty: false, out: Vec::new() }
    }

    /// The value of a property, or the variable that sets it.
    pub fn take(&mut self, key: &str) -> Option<Value> {
        let value = self.given.shift_remove(key);
        if self.bound.get(key).and_then(Value::as_str).is_some_and(|id| self.variables.contains_key(id)) {
            return self.bound.shift_remove(key).map(|id| named(self.variables, &id));
        }
        value
    }

    pub fn put(&mut self, name: &str, value: impl Into<Value>) {
        self.out.push((name.into(), value.into()));
    }

    /// Write a property under another name when it is not what it is anyway.
    fn give(&mut self, key: &str, name: &str, default: impl Into<Value>) {
        if let Some(value) = self.take(key).filter(|v| *v != default.into()) {
            self.put(name, value);
        }
    }

    /// Everything of a layer that is not an instance.
    pub fn layer(&mut self, node: &Node, around: Around) {
        self.flow(node, around);
        self.size(node, around);
        self.look(node, around);
        if node.kind == Kind::Text {
            self.letters(None);
        }
        self.shape(node);
        self.rest();
    }

    /// What is left, under its short or full name.
    pub fn rest(&mut self) {
        for (key, value) in std::mem::take(&mut self.given) {
            let value = self.bound.shift_remove(&key).map_or(value, |id| named(self.variables, &id));
            self.put(short(&key).unwrap_or(&key), clean(self.variables, value));
        }
        if !self.bound.is_empty() {
            let bound = std::mem::take(&mut self.bound).into_iter().map(|(key, id)| (key, named(self.variables, &id)));
            let bound = Value::Object(bound.collect());
            self.put("boundVariables", bound);
        }
    }

    fn flow(&mut self, node: &Node, around: Around) {
        let mode = self.given.shift_remove("layoutMode");
        let (is_row, is_grid) = (mode == Some("HORIZONTAL".into()), mode == Some("GRID".into()));
        if is_grid {
            for (key, name) in [("gridColumns", "columns"), ("gridRows", "rows")] {
                if let Some(Value::Array(tracks)) = self.take(key) {
                    self.put(name, tracks.iter().map(track).collect::<Vec<_>>().join(" "));
                }
            }
            if self.given.get("gridColumnGap") == self.given.get("gridRowGap") && !self.bound.keys().any(|k| k.starts_with("grid")) {
                self.given.shift_remove("gridRowGap");
                self.give("gridColumnGap", "gap", 0);
            }
            self.give("gridColumnGap", "columnGap", 0);
            self.give("gridRowGap", "rowGap", 0);
        } else if mode.is_some() {
            self.put("flex", if is_row { "row" } else { "col" });
            if self.given.shift_remove("layoutWrap").is_some() {
                self.put("wrap", true);
            }
            if self.given.get("counterAxisSpacing") == self.given.get("itemSpacing") && !self.bound.contains_key("counterAxisSpacing") && !node.stack.as_ref().is_some_and(|s| s.counter_gap.is_some()) {
                self.given.shift_remove("counterAxisSpacing");
            }
            self.give("itemSpacing", "gap", 0);
            if let Some(gap) = self.take("counterAxisSpacing") {
                self.put(if is_row { "rowGap" } else { "columnGap" }, gap);
            }
            for (key, name) in [("primaryAxisAlignItems", "justify"), ("counterAxisAlignItems", "items")] {
                if let Some(align) = self.given.shift_remove(key).filter(|v| v != "MIN") {
                    let align = align.as_str().unwrap_or_default();
                    self.put(name, match align {
                        "MAX" => "end".into(),
                        "SPACE_BETWEEN" => "between".into(),
                        other => other.to_lowercase(),
                    });
                }
            }
        }
        if mode.is_some() {
            self.padding(node);
        }
        for (key, name) in [("gridColumn", "colStart"), ("gridRow", "rowStart")] {
            if let Some(index) = self.given.shift_remove(key).and_then(|v| v.as_u64()) {
                self.put(name, index + 1);
            }
        }
        if self.given.shift_remove("layoutPositioning").is_some() && around.in_flow {
            self.put("position", "absolute");
        }
    }

    fn padding(&mut self, node: &Node) {
        self.given.shift_remove("padding");
        let sides = node.stack.as_ref().map_or([0.0; 4], |s| s.padding);
        let keys = ["paddingTop", "paddingRight", "paddingBottom", "paddingLeft"];
        let mut values = sides.map(crate::api::round);
        for (value, key) in values.iter_mut().zip(keys) {
            if let Some(variable) = self.take(key) {
                *value = variable;
            }
        }
        let [top, right, bottom, left] = values;
        let groups = if top == right && right == bottom && bottom == left {
            vec![("p", top)]
        } else if top == bottom && left == right {
            vec![("px", left), ("py", top)]
        } else {
            vec![("pt", top), ("pr", right), ("pb", bottom), ("pl", left)]
        };
        groups.into_iter().filter(|(_, v)| *v != 0).for_each(|(name, value)| self.put(name, value));
    }

    fn size(&mut self, node: &Node, around: Around) {
        // The flow leaves hidden layers where they are.
        let is_apart = node.item.absolute || !node.visible;
        // Without a place a layer turns around its middle.
        let is_turned = self.given.contains_key("rotation") || self.given.contains_key("flipped");
        for key in ["x", "y"] {
            if around.in_flow && !is_apart {
                self.given.shift_remove(key);
            }
            self.give(key, key, if is_turned { Value::Null } else { 0.into() });
        }
        // These take their size from what is in them.
        let from_inside = matches!(node.kind, Kind::Group | Kind::Boolean);
        let is_grid = node.stack.as_ref().is_some_and(|s| s.axis == Axis::Grid);
        let sides = [("w", "width", "layoutSizingHorizontal"), ("h", "height", "layoutSizingVertical")];
        for ((name, key, sizing), hugs) in sides.into_iter().zip(around.hugs) {
            let mode = self.given.shift_remove(sizing);
            let value = self.take(key);
            match mode.as_ref().and_then(Value::as_str) {
                // There is nothing to fill or to fit, so its own size counts.
                Some(fills @ "FILL") if hugs || !node.visible => {
                    self.put(name, value.unwrap_or_default());
                    self.put(sizing, fills);
                }
                Some(hugs @ "HUG") if self.is_empty && !is_grid => {
                    self.put(name, value.unwrap_or_default());
                    self.put(sizing, hugs);
                }
                Some("FILL") => self.put(name, "fill"),
                Some("HUG") if is_grid => self.put(name, "hug"),
                Some("HUG") => {}
                _ if from_inside || node.kind == Kind::Line && name == "h" => {}
                _ => self.put(name, value.unwrap_or_default()),
            }
        }
        if node.kind == Kind::Text {
            let has = |name: &str| self.out.iter().any(|(key, value)| key == name && !value.is_null());
            let expected = if has("h") { "NONE" } else if has("w") { "HEIGHT" } else { "WIDTH_AND_HEIGHT" };
            self.give("textAutoResize", "textAutoResize", expected);
        }
        self.give("rotation", "rotate", 0);
        if self.given.shift_remove("flipped").is_some() {
            self.put("flipY", true);
        }
        if let Some(constraints) = self.given.get_mut("constraints").and_then(Value::as_object_mut) {
            constraints.values_mut().for_each(|v| *v = v.as_str().unwrap_or_default().to_lowercase().into());
        }
    }

    fn look(&mut self, node: &Node, around: Around) {
        let is_frame = matches!(node.kind, Kind::Frame | Kind::Component);
        let name = if node.kind == Kind::Text { "color" } else { "bg" };
        match self.given.shift_remove("fills") {
            Some(fills) => {
                let fills = paints(self.variables, fills);
                self.put(name, fills);
            }
            // Others begin with a fill.
            None if is_frame && !around.on_page || matches!(node.kind, Kind::Group | Kind::Vector | Kind::Line | Kind::Slice) => {}
            None => self.put(name, "none"),
        }
        let is_line = node.kind == Kind::Line || matches!(node.shape, Shape::Vector(_));
        // A set begins with a border of its own.
        let is_set = node.component().is_some_and(|c| c.is_set);
        if is_set {
            self.given.entry("cornerRadius").or_insert_with(|| 0.into());
        }
        if let Some(strokes) = self.given.shift_remove("strokes") {
            let strokes = paints(self.variables, strokes);
            self.put("stroke", strokes);
            self.give("strokeWeight", "strokeWidth", 1);
            let align = self.given.shift_remove("strokeAlign").unwrap_or_default();
            if align != if is_line { "CENTER" } else { "INSIDE" } {
                self.put("strokeAlign", align.as_str().unwrap_or_default().to_lowercase());
            }
            self.give("dashPattern", "strokeDash", json!([]));
        } else if is_set || is_line && !self.out.iter().any(|(key, _)| key == "bg") {
            self.put("stroke", "none");
        }
        self.corners(is_set);
        self.effects();
        if let Some(clips) = self.given.shift_remove("clipsContent")
            && clips != (is_frame && around.on_page && !is_set)
        {
            self.put("overflow", if clips == true { "hidden" } else { "visible" });
        }
    }

    /// One variable for all corners is one property.
    fn corners(&mut self, is_set: bool) {
        let keys = ["topLeftRadius", "topRightRadius", "bottomRightRadius", "bottomLeftRadius"];
        let first = self.bound.get(keys[0]).cloned();
        if let Some(first) = first.filter(|id| keys.iter().all(|key| self.bound.get(*key) == Some(id))) {
            keys.iter().for_each(|key| {
                self.bound.shift_remove(*key);
            });
            self.bound.insert("cornerRadius".into(), first);
        }
        self.give("cornerRadius", "rounded", if is_set { 5 } else { 0 });
    }

    fn effects(&mut self) {
        let Some(Value::Array(effects)) = self.given.shift_remove("effects") else { return };
        let plain = |effect: &Value, keys: &[&str]| effect.as_object().is_some_and(|e| e.keys().all(|k| k == "origin" || keys.contains(&k.as_str())));
        let is_shadow = |e: &Value| plain(e, &["type", "offset", "spread", "color", "radius"]) && e["type"].as_str().is_some_and(|t| t.ends_with("_SHADOW"));
        if effects.iter().all(is_shadow) {
            let css = |e: &Value| {
                let inset = if e["type"] == "INNER_SHADOW" { "inset " } else { "" };
                let spread = if e["spread"] == 0 { String::new() } else { format!(" {}", e["spread"]) };
                format!("{inset}{} {} {}{spread} {}", e["offset"]["x"], e["offset"]["y"], e["radius"], e["color"].as_str().unwrap_or_default())
            };
            self.put("shadow", effects.iter().map(css).collect::<Vec<_>>().join(", "));
            return;
        }
        if let [one] = effects.as_slice()
            && plain(one, &["type", "radius"])
            && let Some((_, name)) = [("LAYER_BLUR", "blur"), ("BACKGROUND_BLUR", "backdropBlur")].iter().find(|(kind, _)| one["type"] == *kind)
        {
            let radius = one["radius"].clone();
            self.put(name, radius);
            return;
        }
        let effects = clean(self.variables, effects.into());
        self.put("effects", effects);
    }

    /// How text looks. Parts of one say what differs from the `base` style name around them.
    pub fn letters(&mut self, base: Option<&str>) {
        self.give("fontFamily", "font", if base.is_some() { Value::Null } else { "Inter".into() });
        self.give("fontSize", "size", Value::Null);
        if let Some(style) = self.take("fontStyle") {
            let name = style.as_str().unwrap_or_default();
            let of = |name: &str| {
                let (weight, _, slant) = attributes(name);
                (weight.value() as u16, slant != Default::default())
            };
            let (weight, italic) = of(name);
            if style.is_string() && style_name(weight, italic) == name {
                if base.is_some() || weight != 400 {
                    self.put("weight", WEIGHTS.iter().find(|(w, _)| *w == weight).map_or_else(|| weight.into(), |(_, name)| Value::from(*name)));
                }
                if italic != base.is_some_and(|base| of(base).1 && style_name(of(base).0, true) == base) {
                    self.put("italic", italic);
                }
            } else {
                self.put("fontStyle", style);
            }
        }
        for key in ["lineHeight", "letterSpacing"] {
            let Some(value) = self.take(key) else { continue };
            // A small number would stand for a multiple of the size.
            let is_small = key == "lineHeight" && value.as_f64().is_some_and(|n| n <= 4.0);
            self.put(key, if is_small { format!("{value}px").into() } else { value });
        }
        for (key, name) in [("textAlignHorizontal", "textAlign"), ("textAlignVertical", "textAlignVertical"), ("textCase", "textCase"), ("textDecoration", "textDecoration")] {
            if let Some(value) = self.given.shift_remove(key) {
                self.put(name, value.as_str().unwrap_or_default().to_lowercase());
            }
        }
        if self.given.contains_key("maxLines") {
            self.given.shift_remove("textTruncation");
        } else if self.given.shift_remove("textTruncation").is_some() {
            self.put("truncate", true);
        }
        if base.is_some()
            && let Some(fills) = self.given.shift_remove("fills")
        {
            let fills = paints(self.variables, fills);
            self.put("color", fills);
        }
    }

    fn shape(&mut self, node: &Node) {
        // Rounded angles of `get_node` would not come back as they were.
        if let Shape::Arc([start, end, inner]) = node.shape {
            self.given.shift_remove("arcData");
            self.put("startAngle", crate::api::round(start.to_degrees()));
            self.put("endAngle", crate::api::round(end.to_degrees()));
            if inner != 0.0 {
                self.put("innerRadius", crate::api::round(inner));
            }
        }
        if let Some(op) = self.given.shift_remove("booleanOperation") {
            self.put("op", op.as_str().unwrap_or_default().to_lowercase());
        }
    }
}

/// The call that names a variable, or the id it has in a library.
fn named(variables: &HashMap<String, String>, id: &Value) -> Value {
    id.as_str().and_then(|id| variables.get(id)).map_or_else(|| id.clone(), |name| json!({"$variable": name}))
}

/// Leave out where paints came from, and name variables.
pub fn clean(variables: &HashMap<String, String>, value: Value) -> Value {
    match value {
        Value::Array(list) => list.into_iter().map(|v| clean(variables, v)).collect(),
        Value::Object(map) => {
            let kept = map.into_iter().filter(|(key, _)| key != "origin");
            kept.map(|(key, v)| if key == "variable" { (key, named(variables, &v)) } else { (key, clean(variables, v)) }).collect()
        }
        other => other,
    }
}

/// Paints as one color or variable where that says all.
pub fn paints(variables: &HashMap<String, String>, value: Value) -> Value {
    let value = clean(variables, value);
    let Some([one]) = value.as_array().map(Vec::as_slice) else { return if value == json!([]) { "none".into() } else { value } };
    let Some(paint) = one.as_object().filter(|p| p.get("type").is_some_and(|t| t == "SOLID")) else { return value };
    let is_only = |keys: &[&str]| paint.keys().all(|key| key == "type" || keys.contains(&key.as_str()));
    if is_only(&["color", "variable"]) {
        match paint.get("variable") {
            Some(variable) if variable.is_object() => return variable.clone(),
            None => return paint["color"].clone(),
            _ => {}
        }
    }
    value
}

fn track(size: &Value) -> String {
    match size.as_str() {
        Some("FLEX") => "1fr".into(),
        Some("HUG") => "auto".into(),
        Some(other) => other.into(),
        None => size.to_string(),
    }
}
