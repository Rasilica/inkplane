//! One Sketch layer as one layer of the drawing.

use super::{look, path, text};
use crate::import::drawing::{Drawing, MOST};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const DEEPEST: usize = 64;

pub struct Maker<'a> {
    pub drawing: &'a mut Drawing,
    masters: HashMap<String, Value>,
    /// Symbols whose component is already in the drawing.
    made: HashSet<String>,
    pub pictures: HashSet<String>,
    count: usize,
}

pub fn number(value: &Value) -> f64 {
    value.as_f64().filter(|v| v.is_finite()).unwrap_or(0.0).clamp(-1e7, 1e7)
}

fn children(layer: &Value) -> &[Value] {
    layer["layers"].as_array().map_or(&[], Vec::as_slice)
}

/// The layer and everything below it.
fn below(layer: &Value) -> Vec<&Value> {
    let mut out = vec![layer];
    let mut at = 0;
    while at < out.len() {
        out.extend(children(out[at]));
        at += 1;
    }
    out
}

impl<'a> Maker<'a> {
    pub fn new(drawing: &'a mut Drawing, masters: HashMap<String, Value>) -> Self {
        Self { drawing, masters, made: HashSet::new(), pictures: HashSet::new(), count: 0 }
    }

    /// Every symbol of every page, each after the symbols it holds or uses.
    pub fn symbols(&mut self, pages: &[Value]) -> Result<Vec<Value>, String> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for master in pages.iter().flat_map(below).filter(|l| l["_class"] == "symbolMaster") {
            self.master(master["symbolID"].as_str().unwrap_or(""), &mut seen, 0, &mut out)?;
        }
        Ok(out)
    }

    fn master(&mut self, id: &str, seen: &mut HashSet<String>, depth: usize, out: &mut Vec<Value>) -> Result<(), String> {
        if depth > DEEPEST || !seen.insert(id.to_owned()) {
            return Ok(());
        }
        let Some(layer) = self.masters.get(id).cloned() else { return Ok(()) };
        for used in below(&layer).iter().filter(|l| matches!(l["_class"].as_str(), Some("symbolInstance" | "symbolMaster"))) {
            self.master(used["symbolID"].as_str().unwrap_or(""), seen, depth + 1, out)?;
        }
        out.extend(self.layer(&layer, 0)?);
        self.made.insert(id.to_owned());
        Ok(())
    }

    /// The layers of a page. A symbol that was moved away leaves an instance at its place, except
    /// for those that lie directly on the page of symbols (`home`).
    pub fn page(&mut self, page: &Value, home: bool) -> Result<Vec<Value>, String> {
        let rest: Vec<&Value> = children(page).iter().filter(|l| !(home && l["_class"] == "symbolMaster")).collect();
        self.list(&rest, 0)
    }

    /// Siblings from back to front. A mask and what it clips go into a group when the chain ends.
    fn list(&mut self, layers: &[&Value], depth: usize) -> Result<Vec<Value>, String> {
        let mut out = Vec::new();
        let mut masked: Option<usize> = None;
        for layer in layers {
            if (layer["shouldBreakMaskChain"] == true || layer["hasClippingMask"] == true)
                && let Some(from) = masked.take()
            {
                group_from(&mut out, from);
            }
            let Some(made) = self.layer(layer, depth)? else { continue };
            if layer["hasClippingMask"] == true {
                masked = Some(out.len());
            }
            out.push(made);
        }
        if let Some(from) = masked.filter(|from| *from > 0) {
            group_from(&mut out, from);
        }
        Ok(out)
    }

    fn layer(&mut self, layer: &Value, depth: usize) -> Result<Option<Value>, String> {
        if depth > DEEPEST {
            return Err("the layers are nested too deep".into());
        }
        self.count += 1;
        if self.count > MOST {
            return Err("the file has too many layers".into());
        }
        let class = layer["_class"].as_str().unwrap_or("");
        let moved = class == "symbolMaster" && layer["symbolID"].as_str().is_some_and(|id| self.made.contains(id));
        let made = match class {
            "symbolMaster" if moved => Some(self.instance(layer)),
            "artboard" | "symbolMaster" | "frame" => Some(self.frame(layer, depth)?),
            "group" => self.group(layer, depth)?,
            "shapeGroup" => self.shape_group(layer, depth)?,
            "shapePath" | "rectangle" | "oval" | "triangle" | "star" | "polygon" => Some(path::shape(layer)),
            "text" => Some(text::layer(layer)),
            "bitmap" => Some(self.bitmap(layer)),
            "slice" => Some(slice(layer)),
            "symbolInstance" => Some(self.instance(layer)),
            "MSImmutableHotspotLayer" | "hotspot" => None,
            other => {
                self.drawing.skip(&format!("layer of the kind “{other}”"));
                None
            }
        };
        let Some(mut made) = made else { return Ok(None) };
        if !matches!(class, "slice" | "symbolInstance") && !moved {
            look::apply(&mut made, &layer["style"], self);
        }
        match only_path(layer) {
            Some(only) => common(&mut made, &placed(layer, only)),
            None => common(&mut made, layer),
        }
        Ok(Some(made))
    }

    fn inside(&mut self, layer: &Value, depth: usize) -> Result<Vec<Value>, String> {
        self.list(&children(layer).iter().collect::<Vec<_>>(), depth + 1)
    }

    fn frame(&mut self, layer: &Value, depth: usize) -> Result<Value, String> {
        let master = layer["_class"] == "symbolMaster";
        let fills = if layer["hasBackgroundColor"] == true {
            json!(look::color(&layer["backgroundColor"]))
        } else if layer["_class"] == "artboard" {
            json!("#FFFFFF")
        } else {
            json!([])
        };
        let mut made = json!({"type": if master { "COMPONENT" } else { "FRAME" }, "fills": fills, "clipsContent": true,
            "children": self.inside(layer, depth)?});
        if master && let Some(id) = layer["symbolID"].as_str() {
            made["ref"] = json!(format!("symbol {id}"));
        }
        Ok(made)
    }

    fn group(&mut self, layer: &Value, depth: usize) -> Result<Option<Value>, String> {
        let mut inside = self.inside(layer, depth)?;
        if inside.is_empty() {
            return Ok(None);
        }
        let smart = &layer["groupLayout"];
        if !smart["_class"].as_str().is_some_and(|c| c.ends_with("InferredGroupLayout")) {
            return Ok(Some(json!({"type": "GROUP", "children": inside})));
        }
        let (axis, at, size) = if number(&smart["axis"]) == 1.0 { ("VERTICAL", "y", "height") } else { ("HORIZONTAL", "x", "width") };
        let mut spans: Vec<(f64, f64)> = children(layer).iter().map(|c| (number(&c["frame"][at]), number(&c["frame"][size]))).collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let gap = spans.windows(2).map(|w| w[1].0 - w[0].0 - w[0].1).next().unwrap_or(0.0);
        inside.sort_by(|a, b| number(&a[at]).total_cmp(&number(&b[at])));
        Ok(Some(json!({"type": "FRAME", "fills": [], "layoutMode": axis, "itemSpacing": gap, "children": inside})))
    }

    fn shape_group(&mut self, layer: &Value, depth: usize) -> Result<Option<Value>, String> {
        let parts = children(layer);
        if let Some(only) = only_path(layer) {
            // The group gives the look, name and place; its only path gives the outline.
            return Ok(Some(path::shape(only)));
        }
        let inside = self.inside(layer, depth)?;
        if inside.is_empty() {
            return Ok(None);
        }
        let operation = parts.iter().skip(1).map(|p| number(&p["booleanOperation"]) as i64).find(|o| *o >= 0).unwrap_or(0);
        let operation = ["UNION", "SUBTRACT", "INTERSECT", "XOR"].get(operation as usize).copied().unwrap_or("UNION");
        Ok(Some(json!({"type": "BOOLEAN_OPERATION", "booleanOperation": operation, "children": inside})))
    }

    fn bitmap(&mut self, layer: &Value) -> Value {
        let mut made = json!({"type": "RECTANGLE", "strokes": [], "fills": []});
        if let Some(name) = layer["image"]["_ref"].as_str() {
            self.pictures.insert(name.to_owned());
            made["fills"] = json!([{"type": "IMAGE", "image": name, "scaleMode": "CROP"}]);
        }
        made
    }

    fn instance(&mut self, layer: &Value) -> Value {
        let id = layer["symbolID"].as_str().unwrap_or("");
        if !self.made.contains(id) {
            self.drawing.skip("instance of a symbol that is not available before it");
            return json!({"type": "FRAME", "fills": []});
        }
        let overrides = self.overrides(layer, id);
        let mut made = json!({"type": "INSTANCE", "mainComponent": format!("$symbol {id}")});
        if !overrides.is_empty() {
            made["overrides"] = json!(overrides);
        }
        made
    }

    /// Whether ids joined by `/` name a layer in a symbol or in an instance there.
    fn leads(&self, symbol: &str, path: &str) -> bool {
        let mut inside = self.masters.get(symbol);
        path.split('/').all(|id| {
            let found = inside.and_then(|master| below(master).into_iter().find(|l| l["do_objectID"] == id));
            inside = found.and_then(|l| self.masters.get(l["symbolID"].as_str()?));
            found.is_some()
        })
    }

    fn overrides(&mut self, layer: &Value, symbol: &str) -> Vec<Value> {
        let mut out = Vec::new();
        for one in layer["overrideValues"].as_array().into_iter().flatten() {
            let Some((target, kind)) = one["overrideName"].as_str().and_then(|n| n.rsplit_once('_')) else { continue };
            let value = &one["value"];
            let set = match kind {
                "stringValue" => value.as_str().map(|v| json!({"characters": v})),
                "symbolID" => value.as_str().filter(|v| self.made.contains(*v)).map(|v| json!({"mainComponent": format!("$symbol {v}")})),
                "isVisible" => value.as_bool().map(|v| json!({"visible": v})),
                "image" => value["_ref"].as_str().map(|name| {
                    self.pictures.insert(name.to_owned());
                    json!({"fills": [{"type": "IMAGE", "image": name}]})
                }),
                _ => None,
            };
            match set.filter(|_| self.leads(symbol, target)) {
                Some(set) => out.push(json!({"layer": target, "set": set})),
                None => self.drawing.skip("instance override"),
            }
        }
        out
    }
}

/// The single path of a `shapeGroup`.
fn only_path(layer: &Value) -> Option<&Value> {
    match children(layer) {
        [only] if layer["_class"] == "shapeGroup" && only["points"].is_array() => Some(only),
        _ => None,
    }
}

/// The group with the box of its path: the path's offset turns and mirrors with the group.
fn placed(group: &Value, path: &Value) -> Value {
    let get = |v: &Value, key: &str| number(&v["frame"][key]);
    let (w, h) = (get(path, "width"), get(path, "height"));
    let mut dx = get(path, "x") + w / 2.0 - get(group, "width") / 2.0;
    let mut dy = get(path, "y") + h / 2.0 - get(group, "height") / 2.0;
    if group["isFlippedHorizontal"] == true {
        dx = -dx;
    }
    if group["isFlippedVertical"] == true {
        dy = -dy;
    }
    let (sin, cos) = (-number(&group["rotation"])).to_radians().sin_cos();
    let x = get(group, "x") + get(group, "width") / 2.0 + cos * dx - sin * dy - w / 2.0;
    let y = get(group, "y") + get(group, "height") / 2.0 + sin * dx + cos * dy - h / 2.0;
    let mut out = group.clone();
    out["frame"] = json!({"x": x, "y": y, "width": w, "height": h});
    out
}

fn group_from(out: &mut Vec<Value>, from: usize) {
    let inside = out.split_off(from);
    out.push(json!({"type": "GROUP", "name": "Mask group", "children": inside}));
}

fn slice(layer: &Value) -> Value {
    let formats = layer["exportOptions"]["exportFormats"].as_array().into_iter().flatten();
    let settings: Vec<_> = formats
        .filter_map(|f| {
            let format = match f["fileFormat"].as_str()? {
                "png" => "PNG",
                "jpg" => "JPEG",
                "svg" => "SVG",
                "pdf" => "PDF",
                _ => return None,
            };
            Some(json!({"format": format, "scale": f["scale"].as_f64().filter(|s| *s > 0.0).unwrap_or(1.0), "suffix": f["name"].as_str().unwrap_or("")}))
        })
        .collect();
    json!({"type": "SLICE", "exportSettings": settings})
}

/// Name, box, turn, mirroring, visibility, lock, mask and resizing rules.
fn common(made: &mut Value, layer: &Value) {
    let frame = &layer["frame"];
    let (x, y, w, h) = (number(&frame["x"]), number(&frame["y"]), number(&frame["width"]), number(&frame["height"]));
    made["name"] = json!(layer["name"].as_str().unwrap_or("Layer"));
    if let Some(id) = layer["do_objectID"].as_str().filter(|_| made.get("ref").is_none()) {
        made["ref"] = json!(id);
    }
    let grouped = matches!(made["type"].as_str(), Some("GROUP" | "BOOLEAN_OPERATION"));
    if !grouped && made.get("svgPath").is_none() {
        made["width"] = json!(w.max(0.01));
        made["height"] = json!(h.max(0.01));
    }
    let (flip_h, flip_v) = (layer["isFlippedHorizontal"] == true, layer["isFlippedVertical"] == true);
    let angle = -number(&layer["rotation"]) + if flip_h { 180.0 } else { 0.0 };
    let (mut left, mut top) = (x, y);
    if angle != 0.0 || flip_h != flip_v {
        // The frame is the upright box; the layer turns about its middle.
        let (sin, cos) = angle.to_radians().sin_cos();
        let (dx, dy) = (w / 2.0, if flip_h != flip_v { -h / 2.0 } else { h / 2.0 });
        left = x + w / 2.0 - (cos * dx - sin * dy);
        top = y + h / 2.0 - (sin * dx + cos * dy);
        made["rotation"] = json!(angle);
        made["flipped"] = json!(flip_h != flip_v);
    }
    made["x"] = json!(left);
    made["y"] = json!(top);
    for (given, value, key) in [("isVisible", false, "visible"), ("isLocked", true, "locked"), ("hasClippingMask", true, "isMask")] {
        if layer[given] == value {
            made[key] = json!(value);
        }
    }
    if let Some(bits) = layer["resizingConstraint"].as_u64().filter(|b| *b & 63 != 63) {
        // A cleared bit means that side or size is fixed.
        let rule = |near: u64, size: u64, far: u64| match (bits & near == 0, bits & far == 0, bits & size == 0) {
            (true, true, _) => "STRETCH",
            (false, true, _) => "MAX",
            (true, false, _) => "MIN",
            (false, false, true) => "CENTER",
            _ => "SCALE",
        };
        made["constraints"] = json!({"horizontal": rule(4, 2, 1), "vertical": rule(32, 16, 8)});
    }
}
