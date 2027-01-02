//! Records of Pixso as `.fig` files have them. Both programs use the same names for nearly
//! everything, so only the differences are here. What the other schema does not know is left out
//! when the records are written.

use crate::{
    kiwi::{Fields, Value},
    order,
};
use kurbo::{Affine, Point};
use rustc_hash::{FxHashMap, FxHashSet};

type Key = (u32, u32);

/// Caches, which are made anew, and what refers to files and plugins of Pixso.
const DROPPED: [&str; 16] = [
    "strokePaddingPath", "strokeGeometry", "fillGeometry", "derivedSymbolData", "derivedSymbolDataLayoutVersion",
    "pluginData", "pluginRelaunchData", "fontVersion", "textUserLayoutVersion", "editInfo",
    "sharedStyleReference", "sharedStyleMasterData", "version", "ancestorPathBeforeDeletion", "prodMode", "sectionState",
];
const RENAMED: [(&str, &str); 14] = [
    ("componentPropDef", "componentPropDefs"),
    ("componentPropRef", "componentPropRefs"),
    ("componentPropAssignment", "componentPropAssignments"),
    ("inheritFillStyleID", "styleIdForFill"),
    ("inheritFillStyleIDForStroke", "styleIdForStrokeFill"),
    ("inheritStrokeStyleID", "styleIdForStrokeFill"),
    ("inheritTextStyleID", "styleIdForText"),
    ("inheritEffectStyleID", "styleIdForEffect"),
    ("inheritGridStyleID", "styleIdForGrid"),
    ("stackPaddingLeft", "stackHorizontalPadding"),
    ("stackPaddingTop", "stackVerticalPadding"),
    ("autoLayoutItemReverseDraw", "stackReverseZIndex"),
    ("autoLayoutIncludeBorders", "bordersTakeSpace"),
    ("publishFile", "sourceLibraryKey"),
];
const CORNERS: [&str; 4] = [
    "rectangleTopLeftCornerRadius", "rectangleTopRightCornerRadius", "rectangleBottomLeftCornerRadius", "rectangleBottomRightCornerRadius",
];
const BORDERS: [&str; 4] = ["borderTopWeight", "borderRightWeight", "borderBottomWeight", "borderLeftWeight"];
/// Kinds of layers that both programs have.
const KINDS: [&str; 18] = [
    "DOCUMENT", "CANVAS", "FRAME", "BOOLEAN_OPERATION", "VECTOR", "STAR", "LINE", "ELLIPSE", "RECTANGLE", "REGULAR_POLYGON",
    "ROUNDED_RECTANGLE", "TEXT", "SLICE", "SYMBOL", "INSTANCE", "SECTION", "VARIABLE", "VARIABLE_SET",
];
const EFFECTS: [&str; 7] = ["DROP_SHADOW", "INNER_SHADOW", "FOREGROUND_BLUR", "BACKGROUND_BLUR", "GLASS", "GRAIN", "NOISE"];
/// What starts an interaction, and what it can do.
const TRIGGERS: [&str; 11] = [
    "ON_CLICK", "AFTER_TIMEOUT", "MOUSE_IN", "MOUSE_OUT", "ON_HOVER", "MOUSE_DOWN", "MOUSE_UP", "ON_PRESS", "DRAG", "ON_KEY_DOWN", "ON_VOICE",
];
const CONNECTIONS: [&str; 7] = ["INTERNAL_NODE", "URL", "BACK", "CLOSE", "SET_VARIABLE", "SET_VARIABLE_MODE", "CONDITIONAL"];
const PICTURE_FILES: [&str; 4] = ["PNG", "JPEG", "SVG", "PDF"];
/// Longest name a text gives its layer.
const NAME: usize = 120;

pub(super) struct Records {
    list: Vec<Fields>,
    /// Hashes of the pictures that paints use.
    pub pictures: Vec<String>,
    pub skipped: Vec<(String, usize)>,
    is_first: bool,
}

fn key_of(id: Option<&Value>) -> Option<Key> {
    let part = |name| id?.get(name)?.as_u32();
    Some((part("sessionID")?, part("localID")?))
}

/// An id that refers to something. Pixso writes zeros or the largest numbers for nothing.
fn is_set(id: Option<&Value>) -> bool {
    key_of(id).is_some_and(|key| key != (0, 0) && key != (u32::MAX, u32::MAX))
}

fn number(value: Option<&Value>) -> Option<f32> {
    if let Some(Value::Float(n)) = value { Some(*n).filter(|n| n.is_finite()) } else { None }
}

fn text<'a>(fields: &'a Fields, key: &str) -> Option<&'a str> {
    fields.get(key).and_then(Value::as_str)
}

fn object<const N: usize>(parts: [(&str, Value); N]) -> Value {
    Value::Object(parts.into_iter().collect())
}

/// Divide numbers where they are.
fn scale(fields: &mut Fields, keys: &[&str], by: f32) {
    for (key, value) in fields.iter_mut() {
        if let Value::Float(n) = value && keys.contains(&key) {
            *n *= by;
        }
    }
}

impl Records {
    pub fn new(is_first: bool) -> Self {
        Self { list: Vec::new(), pictures: Vec::new(), skipped: Vec::new(), is_first }
    }

    pub fn skip(&mut self, what: &str) {
        match self.skipped.iter_mut().find(|(known, _)| known == what) {
            Some((_, count)) => *count += 1,
            None => self.skipped.push((what.into(), 1)),
        }
    }

    /// Take a whole record of a layer.
    pub fn add(&mut self, mut node: Fields) {
        if text(&node, "phase") == Some("REMOVED") {
            return;
        }
        node.insert("phase", Value::Enum("CREATED"));
        self.change(&mut node);
        self.kind(&mut node);
        complete(&mut node);
        level(&mut node);
        let mut node = Value::Object(node);
        self.tidy(&mut node);
        self.list.extend(if let Value::Object(node) = node { Some(node) } else { None });
    }

    fn kind(&mut self, node: &mut Fields) {
        let kind = match text(node, "type").unwrap_or_default() {
            "GROUP" => {
                node.insert("resizeToFit", Value::Bool(true));
                "FRAME"
            }
            // A folder of pages.
            known if known == "DIRECTORY" || KINDS.contains(&known) => return,
            other => {
                let kind = match other {
                    "PROD_RECTANGLE" => "RECTANGLE",
                    "PROD_ELLIPSE" => "ELLIPSE",
                    "PROD_TEXT" => "TEXT",
                    "PROD_LINE" => "LINE",
                    _ => "FRAME",
                };
                self.skip("prototype widget");
                kind
            }
        };
        node.insert("type", Value::Enum(kind));
    }

    /// What differs in a whole record as in the changes of an instance and in styles of letters.
    fn change(&mut self, node: &mut Fields) {
        node.retain(|key, _| !DROPPED.contains(&key));
        for (old, new) in RENAMED {
            let Some(value) = node.shift_remove(old) else { continue };
            let value = if new.starts_with("styleId") { object([("guid", value)]) } else { value };
            if !new.starts_with("styleId") || is_set(value.get("guid")) {
                node.insert(new, value);
            }
        }
        sizing(node);
        grid(node);
        self.letters(node);
        self.links(node);
        if let Some(Value::Array(refs)) = node.get_mut("componentPropRefs") {
            refs.retain(|r| is_set(r.get("defID")));
        }
        if let Some(Value::Array(effects)) = node.get_mut("effects") {
            let all = effects.len();
            effects.retain(|e| e.get("type").and_then(Value::as_str).is_some_and(|kind| EFFECTS.contains(&kind)));
            (effects.len()..all).for_each(|_| self.skip("effect"));
        }
        if let Some(Value::Array(exports)) = node.get_mut("exportSettings") {
            exports.retain(|e| e.get("imageType").and_then(Value::as_str).is_some_and(|kind| PICTURE_FILES.contains(&kind)));
        }
        if let Some(Value::Object(symbol)) = node.get_mut("symbolData")
            && let Some(Value::Array(changes)) = symbol.get_mut("symbolOverrides")
        {
            for change in changes {
                if let Value::Object(change) = change {
                    self.change(change);
                }
            }
        }
    }

    /// What can be at any depth: colors, which count to 255, paints and ends of lines.
    fn tidy(&mut self, value: &mut Value) {
        let fields = match value {
            Value::Array(list) => return list.iter_mut().for_each(|v| self.tidy(v)),
            Value::Object(fields) => fields,
            _ => return,
        };
        if fields.len() == 4 && ["r", "g", "b", "a"].iter().all(|key| fields.contains_key(key)) {
            for (_, part) in fields.iter_mut() {
                let counted = number(Some(part)).unwrap_or(0.0);
                *part = Value::Float((counted / 255.0).clamp(0.0, 1.0));
            }
            return;
        }
        for (key, part) in fields.iter_mut() {
            if key == "strokeCap" && part.as_str().is_some_and(|cap| cap.ends_with("_ROUND")) {
                // A dot at the end of a line, full or hollow.
                *part = Value::Enum("CIRCLE_FILLED");
            }
            self.tidy(part);
        }
        self.paint(fields);
    }

    fn paint(&mut self, paint: &mut Fields) {
        paint.shift_remove("imageThumbnail");
        // The alpha of a plain color repeats the opacity. Some versions counted that to 255 too.
        if let Some(opacity) = number(paint.get("opacity")).filter(|n| *n > 1.0) {
            paint.insert("opacity", Value::Float((opacity / 255.0).min(1.0)));
        }
        if text(paint, "type") == Some("SOLID") && let Some(Value::Object(color)) = paint.get_mut("color") {
            color.insert("a", Value::Float(1.0));
        }
        if text(paint, "type") == Some("GIF") {
            paint.insert("type", Value::Enum("IMAGE"));
        }
        if let Some(Value::Object(image)) = paint.get_mut("image") {
            image.shift_remove("dataBlob");
            if let Some(Value::Bytes(hash)) = image.get("hash") {
                let hash: String = hash.iter().map(|b| format!("{b:02x}")).collect();
                if !self.pictures.contains(&hash) {
                    self.pictures.push(hash);
                }
            }
        }
    }

    fn letters(&mut self, node: &mut Fields) {
        // Percents are fractions, and the height of a line that is not in pixels is a multiple of
        // the size of the letters. Only one of the two other units says so, the other is for the
        // height the font has. Which one it is changed with the second major version.
        if let Some(Value::Object(spacing)) = node.get_mut("letterSpacing") && text(spacing, "units") == Some("PERCENT") {
            scale(spacing, &["value"], 100.0);
        }
        if let Some(height) = node.get("lineHeight").cloned() {
            let value = number(height.get("value")).unwrap_or(0.0);
            let of = |value, units| object([("value", Value::Float(value)), ("units", Value::Enum(units))]);
            node.insert("lineHeight", match height.get("units").and_then(Value::as_str) {
                Some("PIXELS") if value > 0.0 => of(value, "PIXELS"),
                Some("RAW") if value > 0.0 && (self.is_first || value != 1.0) => of(value, "RAW"),
                Some("PERCENT") if value > 0.0 && !self.is_first => of(value, "RAW"),
                _ => of(100.0, "PERCENT"),
            });
        }
        if node.get("hyperlink").is_some_and(|link| link.get("url").and_then(Value::as_str).is_none_or(str::is_empty) && !is_set(link.get("guid"))) {
            node.shift_remove("hyperlink");
        }
        let Some(Value::Object(data)) = node.get_mut("textData") else { return };
        data.retain(|key, _| ["characters", "characterStyleIDs", "styleOverrideTable", "paragraphStyle"].contains(&key));
        if let Some(Value::Array(styles)) = data.get_mut("styleOverrideTable") {
            for style in styles {
                if let Value::Object(style) = style {
                    self.change(style);
                }
            }
        }
        let Some(Value::Array(mut lines)) = data.shift_remove("paragraphStyle") else { return };
        let is_plain = |line: &Value| line.get("listType").and_then(Value::as_str).is_none_or(|kind| kind == "PLAIN");
        if lines.iter().all(is_plain) {
            return;
        }
        for line in &mut lines {
            let is_plain = is_plain(line);
            let Value::Object(line) = line else { continue };
            if is_plain {
                // Plain paragraphs keep the level they had in a list.
                *line = [("lineType", Value::Enum("PLAIN"))].into_iter().collect();
            } else if let Some(kind) = line.shift_remove("listType") {
                line.insert("lineType", kind);
            }
        }
        data.insert("lines", Value::Array(lines));
    }

    /// Times are in milliseconds, and everything but the links of clicks exists in both.
    fn links(&mut self, node: &mut Fields) {
        if let Some(start) = node.shift_remove("prototypeStartPt")
            && start.get("name").and_then(Value::as_str).is_some_and(|name| !name.is_empty())
        {
            node.insert("prototypeStartingPoint", start);
        }
        let Some(Value::Array(links)) = node.get_mut("prototypeInteractions") else { return };
        let mut lost = 0;
        for link in links.iter_mut() {
            let Value::Object(link) = link else { continue };
            if let Some(Value::Object(event)) = link.get_mut("event") {
                scale(event, &["transitionTimeout", "interactionDuration"], 0.001);
            }
            let Some(Value::Array(actions)) = link.get_mut("actions") else { continue };
            actions.retain_mut(|action| {
                let kind = action.get("connectionType").and_then(Value::as_str).unwrap_or("NONE");
                let is_known = CONNECTIONS.contains(&kind);
                lost += usize::from(!is_known && kind != "NONE");
                if let Value::Object(action) = action {
                    scale(action, &["transitionDuration"], 0.001);
                    // Without a variable these hold empty references.
                    if matches!(text(action, "connectionType"), Some("INTERNAL_NODE" | "URL" | "BACK" | "CLOSE")) {
                        action.retain(|key, _| !key.starts_with("target") && key != "conditionalActions");
                    }
                }
                is_known
            });
        }
        links.retain(|link| {
            let has_actions = link.get("actions").and_then(Value::as_array).is_some_and(|a| !a.is_empty());
            let is_known = link.get("event").and_then(|e| e.get("interactionType")).and_then(Value::as_str).is_some_and(|k| TRIGGERS.contains(&k));
            lost += usize::from(has_actions && !is_known);
            has_actions && is_known
        });
        (0..lost).for_each(|_| self.skip("interaction"));
    }

    /// Put the pages right under the document, and leave out what has no place.
    pub fn finish(mut self) -> Result<Vec<Fields>, String> {
        let parent = |node: &Fields| key_of(node.get("parentIndex").and_then(|p| p.get("guid")));
        let position = |node: &Fields| node.get("parentIndex").and_then(|p| p.get("position")).and_then(Value::as_str).unwrap_or_default().to_owned();
        let is = |node: &Fields, kind: &str| text(node, "type") == Some(kind);
        let folders: FxHashMap<Key, String> = self.list.iter().filter(|n| is(n, "DIRECTORY")).filter_map(|n| Some((key_of(n.get("guid"))?, position(n)))).collect();
        self.list.retain(|node| !is(node, "DIRECTORY"));
        if !folders.is_empty() {
            let place = |node: &Fields| match parent(node).and_then(|id| folders.get(&id)) {
                Some(folder) => (folder.clone(), position(node)),
                None => (position(node), String::new()),
            };
            let mut pages: Vec<(_, usize)> = self.list.iter().enumerate().filter(|(_, n)| is(n, "CANVAS")).map(|(at, n)| (place(n), at)).collect();
            pages.sort_unstable();
            let root = object([("sessionID", Value::Uint(0)), ("localID", Value::Uint(0))]);
            for ((_, at), order) in pages.iter().zip(order::spread(None, None, pages.len())) {
                self.list[*at].insert("parentIndex", object([("guid", root.clone()), ("position", Value::Str(order))]));
            }
        }
        // Layers of pages that were removed are still there.
        let (mut ids, mut inside): (FxHashSet<Key>, FxHashMap<Key, Vec<Key>>) = Default::default();
        let mut next = Vec::new();
        for node in &self.list {
            let id = key_of(node.get("guid")).filter(|id| ids.insert(*id)).ok_or("two layers have the same id")?;
            if is(node, "CANVAS") || is(node, "DOCUMENT") {
                next.push(id);
            } else if let Some(parent) = parent(node) {
                inside.entry(parent).or_default().push(id);
            }
        }
        if next.is_empty() {
            return Err("it has no pages".into());
        }
        let mut reached = FxHashSet::default();
        while let Some(id) = next.pop() {
            reached.insert(id);
            next.extend(inside.remove(&id).unwrap_or_default());
        }
        self.list.retain(|node| key_of(node.get("guid")).is_some_and(|id| reached.contains(&id)));
        self.name_all();
        Ok(self.list)
    }

    /// Names that follow the text or the component are not in the file.
    fn name_all(&mut self) {
        let named = |n: &Fields| text(n, "name").filter(|name| !name.is_empty()).map(str::to_owned);
        let names: FxHashMap<Key, String> = self.list.iter().filter(|n| text(n, "type") == Some("SYMBOL")).filter_map(|n| Some((key_of(n.get("guid"))?, named(n)?))).collect();
        for node in self.list.iter_mut().filter(|n| named(n).is_none()) {
            let main = node.get("symbolData").and_then(|s| key_of(s.get("symbolID")));
            let own = node.get("textData").and_then(|t| t.get("characters")).and_then(Value::as_str);
            let name = main.and_then(|id| names.get(&id).cloned()).or_else(|| own.map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NAME).collect()));
            if let Some(name) = name {
                node.insert("name", Value::Str(name));
            }
        }
    }
}

/// How a layer fills its parent with auto layout, and its limits.
fn sizing(node: &mut Fields) {
    let fills = |value: Option<Value>| value.as_ref().and_then(Value::as_str) == Some("RESIZE_TO_FIT");
    if let Some(size) = node.shift_remove("stackChildPrimarySizing") {
        node.insert("stackChildPrimaryGrow", Value::Float(if fills(Some(size)) { 1.0 } else { 0.0 }));
    }
    if fills(node.shift_remove("stackChildCounterSizing")) {
        node.insert("stackChildAlignSelf", Value::Enum("STRETCH"));
    }
    if let Some(Value::Bool(is_free)) = node.shift_remove("autoLayoutAbsolutePos") {
        node.insert("stackPositioning", Value::Enum(if is_free { "ABSOLUTE" } else { "AUTO" }));
    }
    for key in ["minSize", "maxSize", "targetAspectRatio"] {
        let Some(size) = node.shift_remove(key) else { continue };
        let [x, y] = ["x", "y"].map(|axis| number(size.get(axis)).filter(|n| *n > 0.0).unwrap_or(0.0));
        if x > 0.0 || y > 0.0 {
            node.insert(key, object([("value", object([("x", Value::Float(x)), ("y", Value::Float(y))]))]));
        }
    }
}

/// Tracks are lists of ids and sizes here, and maps with an order there.
fn grid(node: &mut Fields) {
    for (ids, sizes) in [("gridRows", "gridRowsSizing"), ("gridColumns", "gridColumnsSizing")] {
        if let Some(Value::Array(list)) = node.shift_remove(ids) {
            let order = order::spread(None, None, list.len());
            let entry = |(id, position)| object([("id", id), ("position", Value::Str(position))]);
            node.insert(ids, object([("entries", Value::Array(list.into_iter().zip(order).map(entry).collect()))]));
        }
        if let Some(Value::Array(list)) = node.shift_remove(sizes) {
            let entry = |track: Value| {
                let size = object([("type", track.get("type")?.clone()), ("value", track.get("value").cloned().unwrap_or(Value::Float(1.0)))]);
                Some(object([("id", track.get("id")?.clone()), ("trackSize", object([("minSizing", size.clone()), ("maxSizing", size)]))]))
            };
            node.insert(sizes, object([("entries", Value::Array(list.iter().cloned().filter_map(entry).collect()))]));
        }
    }
}

/// Pixso draws a linear gradient at a right angle to the line between its ends, whatever its
/// matrix does to other lines. Other programs follow the matrix.
/// shortcut: changes of an instance keep their matrix, to be turned too if files show the need.
fn level(node: &mut Fields) {
    let side = |axis| node.get("size").and_then(|s| number(s.get(axis))).map(f64::from).filter(|n| *n > 0.0);
    let (Some(width), Some(height)) = (side("x"), side("y")) else { return };
    let turn = |paints: Option<&mut Value>| {
        let Some(Value::Array(paints)) = paints else { return };
        for paint in paints.iter_mut().filter(|p| p.get("type").and_then(Value::as_str) == Some("GRADIENT_LINEAR")) {
            let Value::Object(paint) = paint else { continue };
            let Some(Value::Object(matrix)) = paint.get_mut("transform") else { continue };
            let [a, b, c, d, e, f] = ["m00", "m10", "m01", "m11", "m02", "m12"].map(|key| number(matrix.get(key)).unwrap_or(0.0).into());
            let old = Affine::new([a, b, c, d, e, f]);
            if old.determinant().abs() < 1e-9 {
                continue;
            }
            let size = Affine::scale_non_uniform(width, height);
            let [start, end] = [0.0, 1.0].map(|at| size * old.inverse() * Point::new(at, 0.5));
            let (way, length) = (end - start, (end - start).hypot2());
            if length < 1e-9 {
                continue;
            }
            let straight = Affine::translate((0.0, 0.5)) * Affine::new([way.x, -way.y, way.y, way.x, 0.0, 0.0].map(|n| n / length)) * Affine::translate(-start.to_vec2()) * size;
            for (key, value) in ["m00", "m10", "m01", "m11", "m02", "m12"].iter().zip(straight.as_coeffs()) {
                matrix.insert(key, Value::Float(value as f32));
            }
        }
    };
    turn(node.get_mut("fillPaints"));
    turn(node.get_mut("strokePaints"));
    if let Some(Value::Object(data)) = node.get_mut("textData") && let Some(Value::Array(styles)) = data.get_mut("styleOverrideTable") {
        for style in styles {
            if let Value::Object(style) = style {
                turn(style.get_mut("fillPaints"));
            }
        }
    }
}

/// What whole records leave out because it is usual in Pixso.
fn complete(node: &mut Fields) {
    let mut or = |key: &str, value: Value| {
        if !node.contains_key(key) {
            node.insert(key, value);
        }
    };
    or("strokeWeight", Value::Float(1.0));
    or("strokeAlign", Value::Enum("INSIDE"));
    if node.contains_key("textData") {
        for (key, value) in [("fontSize", Value::Float(14.0)), ("textAutoResize", Value::Enum("NONE"))] {
            if !node.contains_key(key) {
                node.insert(key, value);
            }
        }
    }
    // One radius or border of its own makes the others zero.
    if CORNERS.iter().any(|key| node.contains_key(key)) {
        let corners = CORNERS.map(|key| number(node.get(key)).unwrap_or(0.0));
        for (key, radius) in CORNERS.iter().zip(corners) {
            node.insert(key, Value::Float(radius));
        }
        node.insert("rectangleCornerRadiiIndependent", Value::Bool(corners.iter().any(|r| *r != corners[0])));
    }
    let borders = BORDERS.map(|key| number(node.shift_remove(key).as_ref()).unwrap_or(0.0));
    node.shift_remove("borderStrokeWeightsIndependent");
    if borders.iter().any(|width| *width != borders[0]) {
        node.insert("borderStrokeWeightsIndependent", Value::Bool(true));
        for (key, width) in BORDERS.iter().zip(borders) {
            node.insert(key, Value::Float(width));
        }
    }
}
