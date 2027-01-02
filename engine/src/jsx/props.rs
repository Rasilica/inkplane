//! Properties of an element as `create_node` takes them. Every name it knows can be used, and short
//! names stand for the common ones.

use crate::{
    api::{Object, find_variable},
    doc::{Document, Result},
    import::html,
    node::VarKind,
    text::style_name,
};
use serde_json::{Value, json};

/// Short names of properties that take the same values.
pub const SHORT: &[(&str, &str)] = &[
    ("text", "characters"),
    ("href", "hyperlink"),
    ("font", "fontFamily"),
    ("minW", "minWidth"),
    ("minH", "minHeight"),
    ("maxW", "maxWidth"),
    ("maxH", "maxHeight"),
    ("grow", "layoutGrow"),
    ("rounded", "cornerRadius"),
    ("borderRadius", "cornerRadius"),
    ("roundedTL", "topLeftRadius"),
    ("roundedTR", "topRightRadius"),
    ("roundedBR", "bottomRightRadius"),
    ("roundedBL", "bottomLeftRadius"),
    ("strokeWidth", "strokeWeight"),
    ("borderWidth", "strokeWeight"),
    ("rotate", "rotation"),
    ("points", "pointCount"),
    ("d", "svgPath"),
    ("op", "booleanOperation"),
    ("colSpan", "gridColumnSpan"),
    ("rowSpan", "gridRowSpan"),
    ("textAlign", "textAlignHorizontal"),
    ("keyframes", "motion"),
];

/// Properties whose value is a name, which can be written in any case.
const NAMED: &[&str] = &[
    "layoutMode", "layoutWrap", "layoutPositioning", "layoutSizingHorizontal", "layoutSizingVertical", "primaryAxisAlignItems", "counterAxisAlignItems",
    "gridChildHorizontalAlign", "gridChildVerticalAlign", "strokeAlign", "strokeCap", "strokeJoin", "blendMode", "maskType", "textCase", "textDecoration",
    "textAlignHorizontal", "textAlignVertical", "textAutoResize", "textTruncation", "leadingTrim", "booleanOperation", "fillRule", "overflowDirection",
    "fromSide", "toSide", "line", "startCap", "endCap", "shape",
];

/// What CSS calls something else.
const CSS: &[(&str, &str, &str)] = &[
    ("layoutMode", "ROW", "HORIZONTAL"),
    ("layoutMode", "COL", "VERTICAL"),
    ("layoutMode", "COLUMN", "VERTICAL"),
    ("AxisAlignItems", "START", "MIN"),
    ("AxisAlignItems", "FLEX_START", "MIN"),
    ("AxisAlignItems", "END", "MAX"),
    ("AxisAlignItems", "FLEX_END", "MAX"),
    ("AxisAlignItems", "BETWEEN", "SPACE_BETWEEN"),
    ("textAlignHorizontal", "START", "LEFT"),
    ("textAlignHorizontal", "END", "RIGHT"),
    ("textAlignHorizontal", "JUSTIFY", "JUSTIFIED"),
    ("textAlignVertical", "MIDDLE", "CENTER"),
    ("textDecoration", "LINE_THROUGH", "STRIKETHROUGH"),
    ("textCase", "UPPERCASE", "UPPER"),
    ("textCase", "LOWERCASE", "LOWER"),
    ("textCase", "CAPITALIZE", "TITLE"),
];

/// Largest number that is a multiple of the font size when it stands for a line height.
const MULTIPLE: f64 = 4.0;
const WEIGHTS: [(&str, u16); 12] = [
    ("thin", 100), ("extralight", 200), ("light", 300), ("regular", 400), ("normal", 400), ("medium", 500), ("semibold", 600), ("bold", 700),
    ("extrabold", 800), ("black", 900), ("heavy", 900), ("hairline", 100),
];

/// What the properties of an element come to.
pub struct Draft<'a> {
    doc: &'a Document,
    kind: &'a str,
    /// Given and not used yet.
    rest: Object,
    pub set: Object,
    bound: Object,
    /// Layers inside fill it across its direction.
    pub stretches: bool,
}

pub fn variable_in(value: &Value) -> Option<&str> {
    value.get("$variable")?.as_str()
}

impl<'a> Draft<'a> {
    pub fn new(doc: &'a Document, kind: &'a str, rest: Object) -> Self {
        Self { doc, kind, rest, set: Object::new(), bound: Object::new(), stretches: false }
    }

    /// The value under the first of these names that is given.
    pub fn take(&mut self, names: &[&str]) -> Option<Value> {
        let found: Vec<Value> = names.iter().filter_map(|name| self.rest.shift_remove(*name)).collect();
        found.into_iter().next().filter(|v| !v.is_null())
    }

    fn variable(&self, name: &str, kinds: &[VarKind], what: &str) -> Result<Value> {
        let id = find_variable(self.doc, name)?;
        let kind = self.doc.need(id)?.extra.variable.as_ref().map(|v| v.kind);
        if kind.is_some_and(|kind| !kinds.contains(&kind)) {
            return Err(format!("the variable “{name}” cannot set {what}"));
        }
        Ok(id.to_string().into())
    }

    /// Give properties one value, or tie them to one variable.
    fn put(&mut self, keys: &[&str], value: Value) -> Result<()> {
        for key in keys {
            match variable_in(&value) {
                Some(name) => {
                    let id = self.variable(name, &[VarKind::Float, VarKind::String, VarKind::Boolean], key)?;
                    self.bound.insert((*key).into(), id);
                }
                None => {
                    self.set.insert((*key).into(), value.clone());
                }
            }
        }
        Ok(())
    }

    /// Everything that was given, in the words of `create_node`.
    pub fn finish(mut self, in_flow: bool) -> Result<(Object, bool)> {
        self.layout()?;
        self.size()?;
        self.place(in_flow)?;
        self.paint()?;
        self.effects()?;
        self.letters()?;
        self.shape()?;
        for (short, full) in SHORT {
            if let Some(value) = self.take(&[short]) {
                self.put(&[full], value)?;
            }
        }
        for (key, value) in std::mem::take(&mut self.rest) {
            if variable_in(&value).is_some() {
                self.put(&[&key], value)?;
            } else {
                let value = self.resolved(value)?;
                self.set.insert(key, value);
            }
        }
        // One weight for all sides would undo those of each side.
        if let Some(weights) = self.set.shift_remove("strokeWeights") {
            self.set.insert("strokeWeights".into(), weights);
        }
        for (key, value) in &mut self.set {
            if let Some(name) = value.as_str().filter(|_| NAMED.contains(&key.as_str())) {
                *value = named(key, name).into();
            }
        }
        if !self.bound.is_empty() {
            let bound = self.set.entry("boundVariables").or_insert_with(|| json!({}));
            bound.as_object_mut().ok_or("boundVariables has to be an object")?.extend(self.bound);
        }
        Ok((self.set, self.stretches))
    }

    /// Variables anywhere inside a value by their ids.
    fn resolved(&self, value: Value) -> Result<Value> {
        if let Some(name) = variable_in(&value) {
            return find_variable(self.doc, name).map(|id| id.to_string().into());
        }
        Ok(match value {
            Value::Array(list) => list.into_iter().map(|v| self.resolved(v)).collect::<Result<_>>()?,
            Value::Object(map) => map.into_iter().map(|(k, v)| Ok((k, self.resolved(v)?))).collect::<Result<_>>()?,
            other => other,
        })
    }

    fn layout(&mut self) -> Result<()> {
        // `flex={1}` is what the web says for `grow`.
        let share = |v: &Value| v.as_f64().or_else(|| if v == "grow" { Some(1.0) } else { v.as_str()?.parse().ok() });
        if let Some(share) = self.rest.get("flex").and_then(share) {
            self.rest.shift_remove("flex");
            self.rest.entry("grow").or_insert(share.into());
        }
        if let Some(flex) = self.take(&["flex"]) {
            let mode = match &flex {
                Value::Bool(true) => "ROW",
                Value::Bool(false) => "NONE",
                Value::String(way) if matches!(way.as_str(), "row" | "col" | "column") => way,
                _ => return Err(r#"flex is "row" or "col", for what is inside; write grow or w="fill" to take the space that is left"#.into()),
            };
            self.set.insert("layoutMode".into(), mode.into());
        }
        if self.take(&["grid"]).is_some_and(|v| v == true) || ["columns", "rows"].iter().any(|k| self.rest.contains_key(*k)) {
            self.set.insert("layoutMode".into(), "GRID".into());
        }
        let mode = self.set.get("layoutMode").or_else(|| self.rest.get("layoutMode")).and_then(Value::as_str).unwrap_or("NONE").to_ascii_uppercase();
        let (is_grid, is_column) = (mode == "GRID", matches!(mode.as_str(), "COL" | "COLUMN" | "VERTICAL"));
        let needs = ["gap", "rowGap", "columnGap", "wrap", "justify", "justifyContent", "items", "alignItems", "p", "px", "py", "pt", "pr", "pb", "pl"];
        if let Some(key) = needs.iter().find(|key| mode == "NONE" && self.rest.contains_key(**key)) {
            return Err(format!(r#"“{key}” needs flex or grid, such as flex="col""#));
        }
        for (key, to) in [("columns", "gridColumns"), ("rows", "gridRows")] {
            if let Some(tracks) = self.take(&[key]) {
                self.set.insert(to.into(), tracks_of(&tracks, key)?);
            }
        }
        for (key, to) in [("colStart", "gridColumn"), ("rowStart", "gridRow")] {
            if let Some(start) = self.take(&[key]) {
                let start = start.as_u64().ok_or_else(|| format!("{key} counts from 1"))?;
                if let Some(index) = start.checked_sub(1) {
                    self.set.insert(to.into(), index.into());
                }
            }
        }
        if let Some(gap) = self.take(&["gap"]) {
            self.put(if is_grid { &["gridColumnGap", "gridRowGap"] } else { &["itemSpacing"] }, gap)?;
        }
        for (key, is_along) in [("rowGap", is_column), ("columnGap", !is_column)] {
            if let Some(gap) = self.take(&[key]) {
                let grid = if key == "rowGap" { "gridRowGap" } else { "gridColumnGap" };
                self.put(&[if is_grid { grid } else if is_along { "itemSpacing" } else { "counterAxisSpacing" }], gap)?;
            }
        }
        if self.rest.get("grow") == Some(&true.into()) {
            self.rest.insert("grow".into(), 1.into());
        }
        if let Some(wrap) = self.take(&["wrap"]) {
            self.set.insert("layoutWrap".into(), if wrap == true { "WRAP" } else { "NO_WRAP" }.into());
        }
        if let Some(justify) = self.take(&["justify", "justifyContent"]) {
            self.put(&["primaryAxisAlignItems"], justify)?;
        }
        if let Some(items) = self.take(&["items", "alignItems"]) {
            self.stretches = items == "stretch";
            if !self.stretches {
                self.put(&["counterAxisAlignItems"], items)?;
            }
        }
        self.padding()
    }

    fn padding(&mut self) -> Result<()> {
        let all = self.take(&["p"]);
        let (x, y) = (self.take(&["px"]), self.take(&["py"]));
        let sides = [("pt", "paddingTop", &y), ("pr", "paddingRight", &x), ("pb", "paddingBottom", &y), ("pl", "paddingLeft", &x)];
        for (key, full, both) in sides {
            if let Some(value) = self.take(&[key]).or_else(|| both.clone()).or_else(|| all.clone()) {
                self.put(&[full], value)?;
            }
        }
        Ok(())
    }

    fn size(&mut self) -> Result<()> {
        if let Some(size) = if self.kind == "TEXT" { None } else { self.take(&["size"]) } {
            for side in ["w", "h"] {
                self.rest.entry(side).or_insert_with(|| size.clone());
            }
        }
        for (names, sizing) in [(["w", "width"], "layoutSizingHorizontal"), (["h", "height"], "layoutSizingVertical")] {
            let Some(size) = self.take(&names) else { continue };
            let mode = match size.as_str() {
                Some("fill" | "full" | "100%") => "FILL",
                Some("hug" | "auto" | "fit") => "HUG",
                Some(_) => return Err(format!(r#"“{}” is a number, "fill" or "hug""#, names[0])),
                None => {
                    if variable_in(&size).is_some() && matches!(self.kind, "FRAME" | "COMPONENT") {
                        self.set.insert(sizing.into(), "FIXED".into());
                    }
                    self.put(&names[1..], size)?;
                    continue;
                }
            };
            self.set.insert(sizing.into(), mode.into());
        }
        Ok(())
    }

    fn place(&mut self, in_flow: bool) -> Result<()> {
        if let Some(position) = self.take(&["position"]) {
            match position.as_str() {
                Some("absolute") if in_flow => {
                    self.set.insert("layoutPositioning".into(), "ABSOLUTE".into());
                }
                Some("absolute" | "relative" | "static") => {}
                _ => return Err("position is \"absolute\" or \"relative\"".into()),
            }
        }
        let sides = ["top", "right", "bottom", "left"].map(|side| self.take(&[side]));
        if sides.iter().any(Option::is_some) {
            self.set.insert("inset".into(), sides.into_iter().map(Option::unwrap_or_default).collect());
        }
        if let Some(hidden) = self.take(&["hidden"]) {
            self.set.insert("visible".into(), (hidden != true).into());
        }
        match self.take(&["overflow"]).as_ref().map(Value::as_str) {
            None => {}
            Some(Some("visible")) => self.put(&["clipsContent"], false.into())?,
            Some(Some("hidden" | "clip")) => self.put(&["clipsContent"], true.into())?,
            Some(Some("scroll" | "auto")) => {
                self.put(&["clipsContent"], true.into())?;
                self.put(&["overflowDirection"], "VERTICAL".into())?;
            }
            _ => return Err("overflow is \"hidden\", \"visible\" or \"scroll\"".into()),
        }
        if let Some(given) = self.rest.get_mut("constraints").and_then(Value::as_object_mut) {
            given.values_mut().filter(|v| v.is_string()).for_each(|v| *v = named("constraints", v.as_str().unwrap_or_default()).into());
        }
        let (x, y) = (self.take(&["flipX"]) == Some(true.into()), self.take(&["flipY"]) == Some(true.into()));
        if x {
            // A mirrored layer is turned over its horizontal axis, and half a turn makes the other.
            let turn = self.rest.get("rotate").or_else(|| self.rest.get("rotation")).and_then(Value::as_f64).unwrap_or(0.0);
            self.take(&["rotate", "rotation"]);
            self.set.insert("rotation".into(), json!(turn + 180.0));
        }
        if x != y {
            self.set.insert("flipped".into(), true.into());
        }
        Ok(())
    }

    fn paint(&mut self) -> Result<()> {
        let has_color = matches!(self.kind, "STICKY" | "SHAPE_WITH_TEXT" | "CONNECTOR" | "ICON");
        if has_color && let Some(color) = self.take(&["color"]) {
            let value = if self.kind == "ICON" { self.paints(color, "color")? } else { hex_or_name(color) };
            self.set.insert("color".into(), value);
        }
        for (names, to) in [(&["fills", "fill", "bg", "background", "backgroundColor", "color"][..], "fills"), (&["strokes", "stroke", "border", "borderColor"], "strokes")] {
            let Some(name) = names.iter().find(|name| self.rest.contains_key(**name)) else { continue };
            if let Some(given) = self.take(names) {
                let paints = self.paints(given, name)?;
                self.set.insert(to.into(), paints);
            }
        }
        if self.kind == "VECTOR" && self.set.contains_key("fills") {
            // A filled path has no line unless one is given.
            self.set.entry("strokes").or_insert_with(|| json!([]));
        }
        if let Some(weights) = self.take(&["strokeWeights"]) {
            let side = |key: &str| weights.get(key).cloned().unwrap_or_else(|| 0.into());
            let all = if weights.is_object() { json!([side("top"), side("right"), side("bottom"), side("left")]) } else { weights };
            self.set.insert("strokeWeights".into(), all);
        }
        if let Some(dash) = self.take(&["strokeDash"]) {
            self.set.insert("dashPattern".into(), if dash.is_number() { json!([dash, dash]) } else { dash });
        }
        for key in ["rounded", "borderRadius", "cornerRadius"] {
            if self.rest.get(key).is_some_and(|v| variable_in(v).is_some()) {
                let radius = self.take(&[key]).unwrap_or_default();
                self.put(&["topLeftRadius", "topRightRadius", "bottomRightRadius", "bottomLeftRadius"], radius)?;
            }
        }
        if self.rest.get("rounded").is_some_and(|v| v == "full") {
            self.rest.insert("rounded".into(), 9999.into());
        }
        Ok(())
    }

    /// A color, a gradient, a variable or several of them.
    fn paints(&self, value: Value, what: &str) -> Result<Value> {
        if let Some(name) = variable_in(&value) {
            let id = self.variable(name, &[VarKind::Color], what)?;
            return Ok(json!([{"type": "SOLID", "variable": id}]));
        }
        Ok(match value {
            Value::String(css) if matches!(css.as_str(), "none" | "transparent" | "") => json!([]),
            Value::String(css) => html::css_paints(&css).ok_or_else(|| format!("{what} cannot be “{css}”; write a color, a gradient or a list of paints"))?.into(),
            Value::Array(list) => {
                let mut out = Vec::new();
                for one in list {
                    match self.paints(one, what)? {
                        Value::Array(paints) => out.extend(paints),
                        paint => out.push(paint),
                    }
                }
                out.into()
            }
            other => self.resolved(other)?,
        })
    }

    fn effects(&mut self) -> Result<()> {
        let is_given = ["effects", "shadow", "blur", "backdropBlur"].iter().any(|key| self.rest.contains_key(*key));
        let mut out = match self.take(&["effects"]) {
            None => Vec::new(),
            Some(given) => self.resolved(given)?.as_array().cloned().ok_or("effects has to be a list")?,
        };
        if let Some(shadow) = self.take(&["shadow"]) {
            let given = shadow.as_str().filter(|s| *s != "none");
            let read = |css: &str| html::css_shadows(css).ok_or_else(|| format!("shadow cannot be “{css}”; write it as box-shadow has it"));
            out.extend(given.map(read).transpose()?.unwrap_or_default());
        }
        for (name, kind) in [("blur", "LAYER_BLUR"), ("backdropBlur", "BACKGROUND_BLUR")] {
            if let Some(radius) = self.take(&[name]) {
                out.push(json!({"type": kind, "radius": radius}));
            }
        }
        if is_given {
            self.set.insert("effects".into(), out.into());
        }
        Ok(())
    }

    fn letters(&mut self) -> Result<()> {
        if self.kind != "TEXT" {
            return Ok(());
        }
        if let Some(size) = self.take(&["size"]) {
            self.put(&["fontSize"], size)?;
        }
        let (weight, italic) = (self.take(&["weight", "fontWeight"]), self.take(&["italic"]));
        if weight.is_some() || italic.is_some() {
            let weight = weight.map_or(Ok(400), |v| weight_of(&v))?;
            self.set.insert("fontStyle".into(), style_name(weight, italic == Some(true.into())).into());
        }
        for key in ["lineHeight", "letterSpacing"] {
            let Some(value) = self.take(&[key]) else { continue };
            let pixels = value.as_str().and_then(|v| v.strip_suffix("px")).and_then(|v| v.trim().parse::<f64>().ok());
            let value = match value.as_f64().filter(|n| key == "lineHeight" && *n > 0.0 && *n <= MULTIPLE) {
                Some(times) => format!("{}%", (times * 1e4).round() / 1e2).into(),
                None => pixels.map_or(value, |px| json!(px)),
            };
            self.put(&[key], value)?;
        }
        if let Some(lines) = self.rest.get("maxLines").filter(|v| v.is_number()).cloned().or_else(|| self.rest.get("truncate").filter(|v| v.is_number()).cloned()) {
            self.rest.insert("truncate".into(), true.into());
            self.rest.insert("maxLines".into(), lines);
        }
        if self.take(&["truncate"]) == Some(true.into()) {
            self.set.insert("textTruncation".into(), "ENDING".into());
        }
        Ok(())
    }

    fn shape(&mut self) -> Result<()> {
        let radians = |v: &Value| v.as_f64().map(|n| json!(n.to_radians())).ok_or("an angle has to be a number");
        if self.kind == "ELLIPSE" {
            let mut arc = Object::new();
            for (key, to) in [("startAngle", "startingAngle"), ("endAngle", "endingAngle")] {
                if let Some(angle) = self.take(&[key]) {
                    arc.insert(to.into(), radians(&angle)?);
                }
            }
            if let Some(inner) = self.take(&["innerRadius"]) {
                arc.insert("innerRadius".into(), inner);
            }
            if !arc.is_empty() {
                self.set.insert("arcData".into(), arc.into());
            }
        }
        if self.kind == "ICON" {
            let name = self.take(&["icon", "name"]).ok_or("<Icon> needs a name")?;
            // Names come with their set in other programs, as in `lucide:home`.
            let name = name.as_str().and_then(|n| n.rsplit(':').next()).ok_or("the name of an icon is a text")?;
            self.set.insert("icon".into(), name.into());
            if let Some(weight) = self.take(&["strokeWidth"]) {
                self.set.insert("iconStroke".into(), weight);
            }
        }
        if let Some(kind) = if self.kind == "SHAPE_WITH_TEXT" { self.take(&["kind"]) } else { None } {
            self.set.insert("shape".into(), kind);
        }
        Ok(())
    }
}

/// A color the board commands read: one of their names, or `#RRGGBB`.
fn hex_or_name(color: Value) -> Value {
    let is_name = |c: &str| crate::api::boards::COLORS.iter().any(|(name, _)| name.eq_ignore_ascii_case(c));
    match color.as_str().filter(|c| !is_name(c)).and_then(html::css_color) {
        Some(hex) => hex.into(),
        None => color,
    }
}

fn named(key: &str, given: &str) -> String {
    let name = given.trim().to_uppercase().replace(['-', ' '], "_");
    let found = CSS.iter().find(|(of, css, _)| key.ends_with(of) && *css == name);
    found.map_or(name, |(.., ours)| (*ours).to_owned())
}

fn weight_of(value: &Value) -> Result<u16> {
    let word = value.as_str().map(|w| w.to_lowercase().replace([' ', '-', '_'], ""));
    let known = word.as_deref().and_then(|w| WEIGHTS.iter().find(|(name, _)| *name == w).map(|(_, n)| *n).or_else(|| w.parse().ok()));
    let given = value.as_f64().map(|n| n as u16).or(known).filter(|n| (1..=1000).contains(n));
    given.ok_or_else(|| "weight is a number such as 600 or a name such as \"bold\"".into())
}

/// Tracks as CSS writes them, such as `1fr 200px repeat(2, auto)`, or how many there are.
fn tracks_of(value: &Value, key: &str) -> Result<Value> {
    let Some(css) = value.as_str() else { return Ok(value.clone()) };
    let wrong = || format!("{key} cannot be “{css}”; write tracks such as \"1fr 200px auto\"");
    let mut out = Vec::new();
    let mut rest = css.trim();
    while !rest.is_empty() {
        if let Some(inside) = rest.strip_prefix("repeat(") {
            let (inside, after) = inside.split_once(')').ok_or_else(wrong)?;
            let (times, tracks) = inside.split_once(',').ok_or_else(wrong)?;
            let times: usize = times.trim().parse().ok().filter(|n| (1..=100).contains(n)).ok_or_else(wrong)?;
            let tracks = tracks.split_whitespace().map(|t| track(t).ok_or_else(wrong)).collect::<Result<Vec<_>>>()?;
            out.extend(std::iter::repeat_n(tracks, times).flatten());
            rest = after.trim_start();
        } else {
            let (one, after) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            out.push(track(one).ok_or_else(wrong)?);
            rest = after.trim_start();
        }
    }
    Ok(out.into())
}

fn track(word: &str) -> Option<Value> {
    match word {
        "auto" | "hug" => Some("HUG".into()),
        "1fr" => Some("FLEX".into()),
        _ if word.ends_with("fr") => word.trim_end_matches("fr").parse::<f32>().ok().map(|_| word.into()),
        _ => word.trim_end_matches("px").parse::<f64>().ok().map(|n| json!(n)),
    }
}
