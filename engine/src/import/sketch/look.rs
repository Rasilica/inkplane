//! Fills, borders, shadows and blurs.

use super::{layers::{Maker, number}, path::point};
use serde_json::{Value, json};

const BLENDS: [&str; 18] = [
    "NORMAL", "DARKEN", "MULTIPLY", "COLOR_BURN", "LIGHTEN", "SCREEN", "COLOR_DODGE", "OVERLAY", "SOFT_LIGHT", "HARD_LIGHT",
    "DIFFERENCE", "EXCLUSION", "HUE", "SATURATION", "COLOR", "LUMINOSITY", "LINEAR_BURN", "LINEAR_DODGE",
];

pub fn color(value: &Value) -> String {
    let part = |key: &str, or: f64| (value[key].as_f64().unwrap_or(or).clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}{:02X}", part("red", 0.0), part("green", 0.0), part("blue", 0.0), part("alpha", 1.0))
}

fn blend(settings: &Value) -> Option<&'static str> {
    BLENDS.get(number(&settings["blendMode"]) as usize).copied().filter(|b| *b != "NORMAL")
}

/// The matrix from the unit square of the layer into the space of the gradient.
fn gradient_matrix(gradient: &Value, radial: bool) -> [f64; 6] {
    let (from, to) = (point(&gradient["from"], 1.0, 1.0), point(&gradient["to"], 1.0, 1.0));
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let square = (dx * dx + dy * dy).max(1e-6);
    let along = if radial { 0.5 } else { 1.0 };
    let wide = Some(number(&gradient["elipseLength"])).filter(|v| *v > 0.0 && radial).unwrap_or(1.0);
    let (a, c) = (dx * along / square, dy * along / square);
    let (b, d) = (-dy * along / square / wide, dx * along / square / wide);
    let start = if radial { 0.5 } else { 0.0 };
    [a, c, start - a * from.0 - c * from.1, b, d, 0.5 - b * from.0 - d * from.1]
}

fn gradient(gradient: &Value) -> Option<Value> {
    let stops: Vec<_> = gradient["stops"].as_array().into_iter().flatten()
        .map(|s| json!({"position": number(&s["position"]).clamp(0.0, 1.0), "color": color(&s["color"])}))
        .collect();
    if stops.len() < 2 {
        return None;
    }
    Some(match number(&gradient["gradientType"]) as i64 {
        2 => json!({"type": "GRADIENT_ANGULAR", "stops": stops}),
        t => json!({"type": if t == 1 { "GRADIENT_RADIAL" } else { "GRADIENT_LINEAR" }, "stops": stops,
            "transform": gradient_matrix(gradient, t == 1)}),
    })
}

fn paint(fill: &Value, maker: &mut Maker) -> Option<Value> {
    let mut out = match number(&fill["fillType"]) as i64 {
        0 => json!({"type": "SOLID", "color": color(&fill["color"])}),
        1 => gradient(&fill["gradient"])?,
        4 => {
            let name = fill["image"]["_ref"].as_str()?;
            maker.pictures.insert(name.to_owned());
            let mode = ["TILE", "FILL", "CROP", "FIT"].get(number(&fill["patternFillType"]) as usize).copied().unwrap_or("FILL");
            let mut out = json!({"type": "IMAGE", "image": name, "scaleMode": mode});
            if mode == "TILE" {
                out["scale"] = json!(fill["patternTileScale"].as_f64().unwrap_or(1.0));
            }
            out
        }
        _ => {
            maker.drawing.skip("noise fill");
            return None;
        }
    };
    let settings = &fill["contextSettings"];
    if let Some(opacity) = settings["opacity"].as_f64() {
        out["opacity"] = json!(opacity.clamp(0.0, 1.0));
    }
    if let Some(mode) = blend(settings) {
        out["blendMode"] = json!(mode);
    }
    Some(out)
}

fn enabled(list: &Value) -> impl Iterator<Item = &Value> {
    list.as_array().into_iter().flatten().filter(|v| v["isEnabled"] != false)
}

fn borders(made: &mut Value, style: &Value, maker: &mut Maker) {
    let borders: Vec<_> = enabled(&style["borders"]).collect();
    made["strokes"] = json!(borders.iter().filter_map(|b| paint(b, maker)).collect::<Vec<_>>());
    let Some(top) = borders.last() else { return };
    made["strokeWeight"] = json!(number(&top["thickness"]).max(0.0));
    made["strokeAlign"] = json!(["CENTER", "INSIDE", "OUTSIDE"].get(number(&top["position"]) as usize).unwrap_or(&"CENTER"));
    if borders.len() > 1 {
        maker.drawing.skip("own thickness or position of a further border");
    }
    let options = &style["borderOptions"];
    if options["isEnabled"] == false {
        return;
    }
    let dash: Vec<f64> = options["dashPattern"].as_array().into_iter().flatten().map(|d| number(d).max(0.0)).collect();
    if !dash.is_empty() {
        made["dashPattern"] = json!(dash);
    }
    made["strokeCap"] = json!(["NONE", "ROUND", "SQUARE"].get(number(&options["lineCapStyle"]) as usize).unwrap_or(&"NONE"));
    made["strokeJoin"] = json!(["MITER", "ROUND", "BEVEL"].get(number(&options["lineJoinStyle"]) as usize).unwrap_or(&"MITER"));
}

fn effects(style: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for (key, kind) in [("shadows", "DROP_SHADOW"), ("innerShadows", "INNER_SHADOW")] {
        out.extend(enabled(&style[key]).map(|s| {
            json!({"type": kind, "color": color(&s["color"]), "offset": {"x": number(&s["offsetX"]), "y": number(&s["offsetY"])},
                "radius": number(&s["blurRadius"]).max(0.0), "spread": number(&s["spread"])})
        }));
    }
    let blur = &style["blur"];
    let blurs = blur.is_object().then_some(blur).into_iter().chain(style["blurs"].as_array().into_iter().flatten());
    for blur in blurs.filter(|b| b["isEnabled"] == true) {
        let kind = match number(&blur["type"]) as i64 {
            0 => "FOREGROUND_BLUR",
            3 => "BACKGROUND_BLUR",
            _ => continue,
        };
        out.push(json!({"type": kind, "radius": number(&blur["radius"]).max(0.0)}));
    }
    out
}

/// One cap for the whole path, so only the same head at both ends can be kept.
fn arrows(made: &mut Value, style: &Value, maker: &mut Maker) {
    let ends = [number(&style["startMarkerType"]), number(&style["endMarkerType"])];
    if ends == [0.0, 0.0] {
        return;
    }
    if made.get("svgPath").is_some() && ends[0] == ends[1] {
        made["strokeCap"] = json!(if ends[0] == 1.0 { "ARROW_LINES" } else { "ARROW_EQUILATERAL" });
    } else {
        maker.drawing.skip("arrow head that differs between the ends");
    }
}

pub fn apply(made: &mut Value, style: &Value, maker: &mut Maker) {
    let settings = &style["contextSettings"];
    if let Some(opacity) = settings["opacity"].as_f64().filter(|o| *o < 1.0) {
        made["opacity"] = json!(opacity.max(0.0));
    }
    if let Some(mode) = blend(settings) {
        made["blendMode"] = json!(mode);
    }
    let effects = effects(style);
    if !effects.is_empty() {
        made["effects"] = json!(effects);
    }
    // Text takes its color from its runs; groups and frames have no paint of their own here.
    if matches!(made["type"].as_str(), Some("RECTANGLE" | "ELLIPSE" | "VECTOR" | "BOOLEAN_OPERATION")) {
        let fills: Vec<_> = enabled(&style["fills"]).filter_map(|f| paint(f, maker)).collect();
        if !fills.is_empty() || made.get("fills").is_none() {
            made["fills"] = json!(fills);
        }
        borders(made, style, maker);
        arrows(made, style, maker);
    }
}
