//! One `.pen` node as one layer of the drawing.

use super::instances::Part;
use super::vars::Variables;
use crate::import::drawing::{Drawing, MOST};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub(super) const DEEPEST: usize = 48;

pub struct Maker<'a> {
    pub drawing: &'a mut Drawing,
    pub vars: Variables,
    /// Every reusable node of the file by its id.
    pub(super) masters: HashMap<String, Value>,
    pub(super) made: HashSet<String>,
    pub(super) order: Vec<String>,
    /// Layers of components by the names that instances use for them.
    pub(super) parts: HashMap<String, Part>,
    /// The component that is being read, and the path of instances taken apart in it.
    pub(super) home: Option<String>,
    pub(super) within: String,
    count: usize,
}

pub(super) fn children(node: &Value) -> &[Value] {
    node["children"].as_array().map_or(&[], Vec::as_slice)
}

/// `node` with the fields of `over` on top of its own.
pub(super) fn merged(node: &Value, over: &Value) -> Value {
    let mut out = node.as_object().cloned().unwrap_or_default();
    out.extend(over.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.clone())));
    Value::Object(out)
}

impl<'a> Maker<'a> {
    pub fn new(drawing: &'a mut Drawing, vars: Variables, top: &[Value]) -> Self {
        let mut masters = HashMap::new();
        let mut order = Vec::new();
        let mut open: Vec<&Value> = top.iter().rev().collect();
        while let Some(node) = open.pop() {
            let reusable = !node["reusable"].is_null() && node["reusable"] != false;
            if let Some(id) = node["id"].as_str().filter(|_| reusable)
                && masters.insert(id.to_owned(), node.clone()).is_none()
            {
                order.push(id.to_owned());
            }
            open.extend(children(node).iter().rev());
        }
        Self { drawing, vars, masters, made: HashSet::new(), order, parts: HashMap::new(), home: None, within: String::new(), count: 0 }
    }

    pub fn list(&mut self, nodes: &[Value]) -> Result<Vec<Value>, String> {
        self.inside(nodes, None, 0)
    }

    fn inside(&mut self, nodes: &[Value], flow: Option<bool>, depth: usize) -> Result<Vec<Value>, String> {
        let mut out = Vec::new();
        for node in nodes {
            // A component already sits on the components page; an instance keeps its old place.
            let moved = node["id"].as_str().filter(|id| self.made.contains(*id) && node["type"] == "frame");
            let made = match moved {
                Some(id) => {
                    let stand_in = json!({"type": "ref", "ref": id, "id": id, "x": node["x"], "y": node["y"]});
                    self.layer(&stand_in, flow, depth)?
                }
                None => self.layer(node, flow, depth)?,
            };
            out.extend(made);
        }
        Ok(out)
    }

    /// `flow` is the parent's auto layout: `Some(true)` when it is horizontal.
    pub(super) fn layer(&mut self, node: &Value, flow: Option<bool>, depth: usize) -> Result<Option<Value>, String> {
        if depth > DEEPEST {
            return Err("the layers are nested too deep".into());
        }
        self.count += 1;
        if self.count > MOST {
            return Err("the file has too many layers".into());
        }
        let (before, outer) = (self.vars.enter(&node["theme"]), self.within.len());
        if node["flat"] == true {
            self.within.push_str(node["id"].as_str().unwrap_or(""));
            self.within.push('>');
        }
        let made = self.themed(node, flow, depth);
        self.within.truncate(outer);
        self.vars.leave(before);
        let mut made = made?;
        if let Some(made) = made.as_mut().filter(|_| node["type"] != "ref") {
            self.note(node, flow, made);
        }
        Ok(made)
    }

    pub(super) fn themed(&mut self, node: &Value, flow: Option<bool>, depth: usize) -> Result<Option<Value>, String> {
        let made = match node["type"].as_str().unwrap_or("") {
            "frame" | "variants" => Some(self.frame(node, depth)?),
            "group" => {
                let inside = self.inside(children(node), None, depth + 1)?;
                (!inside.is_empty()).then(|| json!({"type": "GROUP", "children": inside}))
            }
            "rectangle" => Some(json!({"type": "RECTANGLE"})),
            "ellipse" => Some(self.ellipse(node)),
            "polygon" => Some(json!({"type": "POLYGON", "pointCount": self.num(&node["polygonCount"], 3.0).clamp(3.0, 100.0) as u64})),
            "line" => Some(json!({"type": "LINE"})),
            "path" => Some(self.path(node)),
            "text" | "note" | "context" => Some(self.text(node)),
            "icon" | "icon_font" => Some(self.icon(node)),
            "ref" => return self.instance(node, flow, depth),
            "prompt" => None,
            other => {
                self.drawing.skip(&format!("layer of the kind “{other}”"));
                None
            }
        };
        let Some(mut made) = made else { return Ok(None) };
        // Icons, and paths with room around them, have their colors inside.
        let is_dressed = matches!(node["type"].as_str(), Some("icon" | "icon_font")) || (node["type"] == "path" && made["type"] == "FRAME");
        if !is_dressed {
            self.look(&mut made, node);
        }
        self.common(&mut made, node, flow);
        Ok(Some(made))
    }

    fn frame(&mut self, node: &Value, depth: usize) -> Result<Value, String> {
        let flow = match node["layout"].as_str().unwrap_or("horizontal") {
            "horizontal" => Some(true),
            "vertical" => Some(false),
            _ => None,
        };
        let mut made = json!({"type": "FRAME", "clipsContent": self.flag(&node["clip"], false),
            "children": self.inside(children(node), flow, depth + 1)?});
        let Some(across) = flow else { return Ok(made) };
        made["layoutMode"] = json!(if across { "HORIZONTAL" } else { "VERTICAL" });
        made["itemSpacing"] = json!(self.num(&node["gap"], 0.0));
        made["padding"] = json!(self.padding(&node["padding"]));
        made["primaryAxisAlignItems"] = json!(match node["justifyContent"].as_str() {
            Some("center") => "CENTER",
            Some("end") => "MAX",
            Some("space_between") => "SPACE_BETWEEN",
            Some("space_around") => "SPACE_AROUND",
            _ => "MIN",
        });
        made["counterAxisAlignItems"] = json!(match node["alignItems"].as_str() {
            Some("center") => "CENTER",
            Some("end") => "MAX",
            _ => "MIN",
        });
        Ok(made)
    }

    /// One value, `[vertical, horizontal]`, or `[top, right, bottom, left]`.
    fn padding(&self, value: &Value) -> [f64; 4] {
        match value.as_array().map(Vec::as_slice) {
            Some([v, h]) => [v, h, v, h].map(|side| self.num(side, 0.0)),
            Some([t, r, b, l]) => [t, r, b, l].map(|side| self.num(side, 0.0)),
            _ => [self.num(value, 0.0); 4],
        }
    }

    pub fn num(&self, value: &Value, fallback: f64) -> f64 {
        let found = self.vars.get(value).and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok()));
        found.filter(|v| v.is_finite()).unwrap_or(fallback).clamp(-1e7, 1e7)
    }

    pub fn flag(&self, value: &Value, fallback: bool) -> bool {
        self.vars.get(value).and_then(|v| v.as_bool().or_else(|| v.as_str()?.parse().ok())).unwrap_or(fallback)
    }

    fn ellipse(&self, node: &Value) -> Value {
        let mut made = json!({"type": "ELLIPSE"});
        let start = self.num(&node["startAngle"], 0.0);
        let sweep = self.num(&node["sweepAngle"], 360.0);
        let inner = self.num(&node["innerRadius"], 0.0);
        if sweep.abs() < 360.0 || inner > 0.0 {
            // Angles here turn counter-clockwise, ours clockwise.
            let (a, b) = ((-start).to_radians(), (-start - sweep).to_radians());
            made["arcData"] = json!({"startingAngle": a.min(b), "endingAngle": a.max(b), "innerRadius": inner.clamp(0.0, 1.0)});
        }
        made
    }

    fn text(&mut self, node: &Value) -> Value {
        let words = node["content"].as_str().unwrap_or("");
        let size = self.num(&node["fontSize"], 14.0).clamp(1.0, 2000.0);
        let weight = self.num(&node["fontWeight"], if node["fontWeight"] == "bold" { 700.0 } else { 400.0 });
        let mut made = json!({"type": "TEXT", "characters": words, "fontSize": size, "fontWeight": weight.clamp(1.0, 1000.0) as u64,
            "italic": node["fontStyle"] == "italic", "letterSpacing": self.num(&node["letterSpacing"], 0.0)});
        if let Some(family) = self.vars.get(&node["fontFamily"]).and_then(Value::as_str) {
            made["fontFamily"] = json!(family);
        }
        let height = self.num(&node["lineHeight"], 0.0);
        if height > 0.0 {
            made["lineHeight"] = json!(height * size);
        }
        for (key, decoration) in [("underline", "UNDERLINE"), ("strikethrough", "STRIKETHROUGH")] {
            if self.flag(&node[key], false) {
                made["textDecoration"] = json!(decoration);
            }
        }
        made["textAlignHorizontal"] = json!(match node["textAlign"].as_str() {
            Some("center") => "CENTER",
            Some("right") => "RIGHT",
            Some("justify") => "JUSTIFIED",
            _ => "LEFT",
        });
        made["textAlignVertical"] = json!(match node["textAlignVertical"].as_str() {
            Some("middle" | "center") => "CENTER",
            Some("bottom") => "BOTTOM",
            _ => "TOP",
        });
        made["textAutoResize"] = json!(match node["textGrowth"].as_str() {
            Some("fixed-width") => "HEIGHT",
            Some("fixed-width-height") => "NONE",
            _ => "WIDTH_AND_HEIGHT",
        });
        made
    }

    /// Fills, strokes and corners.
    pub(super) fn look(&mut self, made: &mut Value, node: &Value) {
        let kind = made["type"].as_str().unwrap_or("").to_owned();
        if kind == "GROUP" {
            return;
        }
        made["fills"] = json!(self.paints(&node["fill"]));
        self.stroke(made, node);
        let radius = &node["cornerRadius"];
        if matches!(kind.as_str(), "FRAME" | "RECTANGLE" | "POLYGON") && !radius.is_null() {
            made["cornerRadius"] = match radius.as_array() {
                Some(list) => json!((0..4).map(|i| self.num(list.get(i).unwrap_or(&Value::Null), 0.0).max(0.0)).collect::<Vec<_>>()),
                None => json!(self.num(radius, 0.0).max(0.0)),
            };
        }
    }

    /// Name, box, sizing, turn, mirroring, visibility, opacity and effects.
    pub(super) fn common(&mut self, made: &mut Value, node: &Value, flow: Option<bool>) {
        if let Some(name) = node["name"].as_str() {
            made["name"] = json!(name);
        } else if made.get("name").is_none() {
            made["name"] = json!(node["type"].as_str().unwrap_or("Layer"));
        }
        let effects = self.effects(&node["effect"]);
        if !effects.is_empty() {
            made["effects"] = json!(effects);
        }
        self.sizes(made, node, flow);
        made["x"] = json!(self.num(&node["x"], 0.0));
        made["y"] = json!(self.num(&node["y"], 0.0));
        let (flip_x, flip_y) = (self.flag(&node["flipX"], false), self.flag(&node["flipY"], false));
        // Turns are counter-clockwise here and clockwise in the drawing.
        let angle = -self.num(&node["rotation"], 0.0) + if flip_x { 180.0 } else { 0.0 };
        if angle != 0.0 || flip_x != flip_y {
            made["rotation"] = json!(angle);
            made["flipped"] = json!(flip_x != flip_y);
        }
        if !self.flag(&node["enabled"], true) {
            made["visible"] = json!(false);
        }
        let opacity = self.num(&node["opacity"], 1.0);
        if opacity < 1.0 {
            made["opacity"] = json!(opacity.max(0.0));
        }
        if node["layoutPosition"] == "absolute" && flow.is_some() {
            made["layoutPositioning"] = json!("ABSOLUTE");
        }
    }

    /// Numbers, `fill_container` and `fit_content`, the last two with a fallback in parentheses.
    fn sizes(&mut self, made: &mut Value, node: &Value, flow: Option<bool>) {
        let kind = made["type"].as_str().unwrap_or("").to_owned();
        if kind == "GROUP" || (made.get("svgPath").is_some() && node["width"].is_null()) {
            return;
        }
        let stacked = made.get("layoutMode").is_some() || (kind == "INSTANCE" && node["layout"] != "none");
        let is_empty = children(node).is_empty() && kind != "INSTANCE";
        let flows = flow.is_some() && node["layoutPosition"] != "absolute";
        for (key, sizing) in [("width", "layoutSizingHorizontal"), ("height", "layoutSizingVertical")] {
            let text = node[key].as_str().unwrap_or("");
            let fallback = text.split_once('(').and_then(|(_, rest)| rest.trim_end_matches(')').parse::<f64>().ok());
            let given = fallback.filter(|v| v.is_finite()).map(|v| v.clamp(0.01, 1e7));
            // Before it is stretched, a layer must not widen a parent that fits its content.
            let own = made[key].as_f64().unwrap_or(if flows { 0.01 } else { 100.0 });
            if text.starts_with("fill_container") {
                if flows {
                    made[sizing] = json!("FILL");
                }
                made[key] = json!(given.unwrap_or(own));
            } else if text.starts_with("fit_content") || text.starts_with("hug_content") || (node[key].is_null() && stacked) {
                if stacked && !(is_empty && given.is_some()) {
                    made[sizing] = json!("HUG");
                } else {
                    made[key] = json!(given.unwrap_or(100.0));
                    if stacked {
                        made[sizing] = json!("FIXED");
                    }
                }
            } else if !node[key].is_null() {
                let least = if kind == "LINE" && key == "height" { 0.0 } else { 0.01 };
                made[key] = json!(self.num(&node[key], 100.0).max(least));
                if stacked {
                    made[sizing] = json!("FIXED");
                }
            } else if !matches!(kind.as_str(), "TEXT" | "INSTANCE") {
                made[key] = json!(if kind == "LINE" && key == "height" { 0.0 } else { 100.0 });
            }
        }
    }
}
