//! Icons and the choice of a variant.

use super::nodes::{DEEPEST, Maker};
use kurbo::{BezPath, Rect, Shape};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// The variant of the set `id` that `wanted` asks for; `id` itself when it is not a set.
pub fn variant(masters: &HashMap<String, Value>, id: &str, wanted: &Value) -> String {
    let Some(set) = masters.get(id).filter(|m| m["type"] == "variants") else { return id.to_owned() };
    // An axis that is not asked for has its first value.
    let mut asked: Map<String, Value> =
        set["reusable"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.get(0)?.clone()))).collect();
    asked.extend(wanted.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.clone())));
    // The first one that fits is used, or else the first one.
    let all = variants(set);
    let fits = |node: &&&Value| node["reusable"].as_object().is_none_or(|has| has.iter().all(|(k, v)| asked.get(k) == Some(v)));
    all.iter().find(fits).or(all.first()).and_then(|node| node["id"].as_str()).unwrap_or(id).to_owned()
}

/// The variants of a set in document order.
fn variants(set: &Value) -> Vec<&Value> {
    let mut out = Vec::new();
    let mut open: Vec<&Value> = set["children"].as_array().into_iter().flatten().rev().collect();
    while let Some(node) = open.pop() {
        if node["reusable"].is_object() || node["reusable"] == true {
            out.push(node);
        } else {
            open.extend(node["children"].as_array().into_iter().flatten().rev());
        }
    }
    out
}

/// The layer `id` of another variant than `chosen`, as the layer that has its place and name there.
pub fn counterpart(masters: &HashMap<String, Value>, set: &str, chosen: &str, id: &str) -> Option<String> {
    let set = masters.get(set).filter(|m| m["type"] == "variants")?;
    let all = variants(set);
    let names = all.iter().find_map(|variant| names_to(variant, id, 0))?;
    let mut at = *all.iter().find(|v| v["id"] == chosen)?;
    for name in names {
        at = at["children"].as_array()?.iter().find(|c| c["name"] == *name)?;
    }
    at["id"].as_str().map(str::to_owned)
}

/// Names of the layers that lead from `node` to the layer `id` inside it.
fn names_to<'a>(node: &'a Value, id: &str, depth: usize) -> Option<Vec<&'a Value>> {
    if node["id"] == id {
        return Some(Vec::new());
    }
    let children = node["children"].as_array().filter(|_| depth < DEEPEST)?;
    children.iter().find_map(|child| {
        let below = names_to(child, id, depth + 1)?;
        Some([vec![&child["name"]], below].concat())
    })
}

/// `axis=value, …`, the name of a variant.
pub fn variant_name(reusable: &Value) -> Option<String> {
    let parts = reusable.as_object()?.iter().map(|(k, v)| format!("{k}={}", v.as_str().map_or_else(|| v.to_string(), str::to_owned)));
    Some(parts.collect::<Vec<_>>().join(", "))
}

impl Maker<'_> {
    pub(super) fn icon(&mut self, node: &Value) -> Value {
        let text = |key: &str| self.vars.get(&node[key]).and_then(Value::as_str);
        let name = text("icon").or_else(|| text("iconFontName")).unwrap_or("Icon").to_owned();
        let library = text("library").or_else(|| text("iconFontFamily")).unwrap_or("lucide").to_ascii_lowercase();
        if !matches!(library.as_str(), "lucide" | "feather") || crate::icons::find(&name).is_none() {
            self.drawing.skip("icon picture that is not in the file");
            return json!({"type": "FRAME", "name": name, "fills": []});
        }
        let weight = self.num(&node["weight"], 400.0).clamp(100.0, 900.0);
        let mut made = json!({"type": "ICON", "name": name.as_str(), "icon": name, "iconStroke": weight / 200.0, "width": 24, "height": 24});
        let color = self.paints(&node["fill"]);
        if !color.is_empty() {
            made["color"] = json!(color);
        }
        made
    }

    /// A path, in a frame when its view box leaves room around it.
    pub(super) fn path(&mut self, node: &Value) -> Value {
        let data = node["geometry"].as_str().unwrap_or("");
        let path = if data.len() > 1 << 20 { None } else { BezPath::from_svg(data).ok().filter(|p| !p.elements().is_empty()) };
        let Some(path) = path else {
            self.drawing.skip("path that cannot be read");
            return json!({"type": "RECTANGLE"});
        };
        let mut made = json!({"type": "VECTOR", "svgPath": data});
        if node["fillRule"] == "evenodd" {
            made["fillRule"] = json!("EVENODD");
        }
        let view: Vec<f64> = node["viewBox"].as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
        let [x, y, w, h] = view[..] else { return made };
        let (own, view) = (path.bounding_box(), Rect::new(x, y, x + w, y + h));
        let near = |a: f64, b: f64| (a - b).abs() <= w.max(h) * 1e-3;
        let is_full = near(own.x0, view.x0) && near(own.y0, view.y0) && near(own.x1, view.x1) && near(own.y1, view.y1);
        if is_full || !(w > 0.0 && h > 0.0) {
            return made;
        }
        let size = [("width", w), ("height", h)].map(|(key, own)| self.num(&node[key], own).max(0.01));
        let by = [size[0] / w, size[1] / h];
        for (key, value) in [("x", (own.x0 - x) * by[0]), ("y", (own.y0 - y) * by[1])] {
            made[key] = json!(value);
        }
        for (key, value) in [("width", own.width() * by[0]), ("height", own.height() * by[1])] {
            made[key] = json!(value.max(0.01));
        }
        made["constraints"] = json!({"horizontal": "SCALE", "vertical": "SCALE"});
        made["name"] = json!("Path");
        self.look(&mut made, node);
        json!({"type": "FRAME", "clipsContent": false, "fills": [], "width": size[0], "height": size[1], "children": [made]})
    }
}
