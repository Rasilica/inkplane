//! Fills, strokes and effects.

use super::nodes::Maker;
use crate::recipe::Recipe;
use base64::Engine;
use serde_json::{Value, json};

const MOST_ITEMS: usize = 64;

fn items(value: &Value) -> impl Iterator<Item = &Value> {
    let list = match value {
        Value::Null => &[][..],
        Value::Array(list) => list.as_slice(),
        one => std::slice::from_ref(one),
    };
    list.iter().take(MOST_ITEMS)
}

/// `#RGB`, `#RRGGBB` or `#RRGGBBAA` as `#RRGGBBAA`.
fn hex(text: &str) -> Option<String> {
    let digits = text.strip_prefix('#')?;
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let long = match digits.len() {
        3 | 4 => digits.chars().flat_map(|c| [c, c]).collect(),
        6 | 8 => digits.to_owned(),
        _ => return None,
    };
    let alpha = if long.len() == 6 { "FF" } else { "" };
    Some(format!("#{long}{alpha}").to_uppercase())
}

fn blend(name: &str) -> Option<&'static str> {
    const NAMES: [(&str, &str); 15] = [("darken", "DARKEN"), ("multiply", "MULTIPLY"), ("colorBurn", "COLOR_BURN"), ("light", "LIGHTEN"),
        ("screen", "SCREEN"), ("colorDodge", "COLOR_DODGE"), ("overlay", "OVERLAY"), ("softLight", "SOFT_LIGHT"), ("hardLight", "HARD_LIGHT"),
        ("difference", "DIFFERENCE"), ("exclusion", "EXCLUSION"), ("hue", "HUE"), ("saturation", "SATURATION"), ("color", "COLOR"),
        ("luminosity", "LUMINOSITY")];
    NAMES.iter().find(|n| n.0 == name).map(|n| n.1)
}

/// The matrix from the unit square of the layer into the space of the gradient.
fn matrix(from: [f64; 2], to: [f64; 2], radial: bool, wide: f64) -> [f64; 6] {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let square = (dx * dx + dy * dy).max(1e-6);
    let (along, start) = if radial { (0.5, 0.5) } else { (1.0, 0.0) };
    let (a, c) = (dx * along / square, dy * along / square);
    let (b, d) = (-dy * along / square / wide, dx * along / square / wide);
    [a, c, start - a * from[0] - c * from[1], b, d, 0.5 - b * from[0] - d * from[1]]
}

impl Maker<'_> {
    fn color(&mut self, value: &Value) -> Option<String> {
        if self.vars.is_unset(value) {
            return Some("#000000FF".into());
        }
        let found = self.vars.get(value).and_then(Value::as_str).and_then(hex);
        if found.is_none() {
            self.drawing.skip("color or variable that cannot be read");
        }
        found
    }

    pub fn paints(&mut self, value: &Value) -> Vec<Value> {
        items(value).filter_map(|p| self.paint_of(p)).collect()
    }

    fn paint_of(&mut self, paint: &Value) -> Option<Value> {
        let mut made = match paint["type"].as_str() {
            None => json!({"type": "SOLID", "color": self.color(paint)?}),
            Some("color") => json!({"type": "SOLID", "color": self.color(&paint["color"])?}),
            Some("gradient") => self.gradient(paint)?,
            Some("image") => self.image(paint)?,
            Some("mesh_gradient") => self.mesh(paint)?,
            Some(other) => {
                self.drawing.skip(&format!("fill of the kind “{other}”"));
                return None;
            }
        };
        if !self.flag(&paint["enabled"], true) {
            made["visible"] = json!(false);
        }
        if let Some(mode) = paint["blendMode"].as_str().and_then(blend) {
            made["blendMode"] = json!(mode);
        }
        Some(made)
    }

    fn gradient(&mut self, paint: &Value) -> Option<Value> {
        let kind = match paint["gradientType"].as_str().unwrap_or("linear") {
            "radial" => "GRADIENT_RADIAL",
            "angular" => "GRADIENT_ANGULAR",
            _ => "GRADIENT_LINEAR",
        };
        let stops: Vec<_> = items(&paint["colors"])
            .filter_map(|s| Some(json!({"position": self.num(&s["position"], 0.0).clamp(0.0, 1.0), "color": self.color(&s["color"])?})))
            .collect();
        let (cx, cy) = (self.num(&paint["center"]["x"], 0.5), self.num(&paint["center"]["y"], 0.5));
        let (w, h) = (self.num(&paint["size"]["width"], 1.0), self.num(&paint["size"]["height"], 1.0));
        // Rotation turns counter-clockwise; at zero a linear gradient runs from bottom to top.
        let turn = self.num(&paint["rotation"], 0.0);
        let mut made = json!({"type": kind, "stops": stops});
        let (sin, cos) = turn.to_radians().sin_cos();
        let (from, to, wide) = match kind {
            "GRADIENT_RADIAL" => ([cx, cy], [cx + cos * w / 2.0, cy - sin * w / 2.0], if w.abs() > 1e-6 { (h / w).abs().max(1e-3) } else { 1.0 }),
            // One around a point starts at the top.
            "GRADIENT_ANGULAR" => ([cx, cy], [cx - sin * w / 2.0, cy - cos * h / 2.0], 1.0),
            _ => ([cx + sin * h / 2.0, cy + cos * h / 2.0], [cx - sin * h / 2.0, cy - cos * h / 2.0], 1.0),
        };
        made["transform"] = json!(matrix(from, to, kind != "GRADIENT_LINEAR", wide));
        made["opacity"] = json!(self.num(&paint["opacity"], 1.0).clamp(0.0, 1.0));
        (stops.len() > 1).then_some(made)
    }

    fn mesh(&mut self, paint: &Value) -> Option<Value> {
        let knots = items(&paint["points"]).zip(items(&paint["colors"])).map(|(point, color)| {
            let place = point.get("position").unwrap_or(point);
            json!({"at": place, "color": self.color(color), "left": point["leftHandle"], "right": point["rightHandle"],
                "up": point["topHandle"], "down": point["bottomHandle"]})
        });
        let points: Vec<_> = knots.collect();
        let recipe = Recipe::from_json(&json!({"mesh": {"columns": paint["columns"], "rows": paint["rows"], "points": points}}));
        let Some(picture) = recipe.ok().and_then(|r| r.picture([512.0; 2], false)) else {
            self.drawing.skip("fill of the kind “mesh_gradient”");
            return None;
        };
        let name = format!("pen image {}", self.drawing.pictures.len());
        self.drawing.pictures.push((name.clone(), picture));
        Some(json!({"type": "IMAGE", "image": name, "scaleMode": "CROP", "opacity": self.num(&paint["opacity"], 1.0).clamp(0.0, 1.0)}))
    }

    fn image(&mut self, paint: &Value) -> Option<Value> {
        // Only pictures written into the file are available; paths and links are not followed.
        let url = paint["url"].as_str().unwrap_or("");
        let bytes = url.strip_prefix("data:").and_then(|u| u.split_once(";base64,")).and_then(|(_, data)| {
            base64::engine::general_purpose::STANDARD.decode(data).ok()
        });
        let Some(bytes) = bytes else {
            self.drawing.skip("picture that is not in the file");
            return None;
        };
        let name = format!("pen image {}", self.drawing.pictures.len());
        self.drawing.pictures.push((name.clone(), bytes));
        let mode = match paint["mode"].as_str() {
            Some("fit" | "contain") => "FIT",
            Some("stretch") => "CROP",
            _ => "FILL",
        };
        Some(json!({"type": "IMAGE", "image": name, "scaleMode": mode, "opacity": self.num(&paint["opacity"], 1.0).clamp(0.0, 1.0)}))
    }

    pub fn stroke(&mut self, made: &mut Value, node: &Value) {
        // Schema 2.8 kept the whole stroke in one object.
        let old = &node["stroke"];
        let legacy = old.get("thickness").is_some();
        let pick = |new: &str, key: &str| if legacy { &old[key] } else { &node[new] };
        let width = pick("strokeWidth", "thickness");
        let paints = self.paints(if legacy { &old["fill"] } else { old });
        made["strokes"] = json!([]);
        if paints.is_empty() || width.is_null() {
            return;
        }
        if width.is_object() {
            let sides = ["top", "right", "bottom", "left"].map(|side| self.num(&width[side], 0.0).max(0.0));
            made["strokeWeights"] = json!(sides);
        } else {
            made["strokeWeight"] = json!(self.num(width, 1.0).max(0.0));
        }
        made["strokes"] = json!(paints);
        made["strokeAlign"] = json!(match pick("strokeAlignment", "align").as_str() {
            Some("inner" | "inside") => "INSIDE",
            Some("outer" | "outside") => "OUTSIDE",
            _ => "CENTER",
        });
        made["strokeCap"] = json!(match pick("strokeLinecap", "cap").as_str() {
            Some("round") => "ROUND",
            Some("square") => "SQUARE",
            _ => "NONE",
        });
        made["strokeJoin"] = json!(match pick("strokeLinejoin", "join").as_str() {
            Some("round") => "ROUND",
            Some("bevel") => "BEVEL",
            _ => "MITER",
        });
    }

    pub fn effects(&mut self, value: &Value) -> Vec<Value> {
        items(value).filter_map(|e| self.effect(e)).collect()
    }

    fn effect(&mut self, e: &Value) -> Option<Value> {
        let mut made = match e["type"].as_str() {
            Some("blur") => json!({"type": "LAYER_BLUR", "radius": self.num(&e["radius"], 0.0).max(0.0)}),
            Some("background_blur") => json!({"type": "BACKGROUND_BLUR", "radius": self.num(&e["radius"], 0.0).max(0.0)}),
            Some("shadow") => {
                let color = if e["color"].is_null() { None } else { self.color(&e["color"]) };
                json!({"type": if e["shadowType"] == "inner" { "INNER_SHADOW" } else { "DROP_SHADOW" },
                    "color": color.unwrap_or_else(|| "#00000040".into()),
                    "offset": {"x": self.num(&e["offset"]["x"], 0.0), "y": self.num(&e["offset"]["y"], 0.0)},
                    "radius": self.num(&e["blur"], 0.0).max(0.0), "spread": self.num(&e["spread"], 0.0)})
            }
            _ => {
                self.drawing.skip("effect of an unknown kind");
                return None;
            }
        };
        if !self.flag(&e["enabled"], true) {
            made["visible"] = json!(false);
        }
        Some(made)
    }
}
