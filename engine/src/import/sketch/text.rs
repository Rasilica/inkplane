//! Sketch attributed strings.

use super::{layers::number, look::color};
use serde_json::{Value, json};

/// `Helvetica-BoldOblique` as family, weight and slant.
fn font(name: &str) -> (String, u16, bool) {
    let (family, style) = name.split_once('-').unwrap_or((name, ""));
    let style = style.to_lowercase();
    let weights = [("thin", 100), ("extralight", 200), ("ultralight", 200), ("semibold", 600), ("demibold", 600), ("extrabold", 800),
        ("light", 300), ("medium", 500), ("bold", 700), ("black", 900), ("heavy", 900)];
    let weight = weights.iter().find(|(word, _)| style.contains(word)).map_or(400, |(_, w)| *w);
    (family.to_owned(), weight, style.contains("italic") || style.contains("oblique"))
}

fn style(attributes: &Value) -> Value {
    let descriptor = &attributes["MSAttributedStringFontAttribute"]["attributes"];
    let (family, weight, italic) = font(descriptor["name"].as_str().unwrap_or("Inter"));
    let size = Some(number(&descriptor["size"])).filter(|s| *s > 0.0).unwrap_or(14.0);
    let mut out = json!({"fontFamily": family, "fontWeight": weight, "italic": italic, "fontSize": size,
        "letterSpacing": number(&attributes["kerning"])});
    if attributes["MSAttributedStringColorAttribute"].is_object() {
        out["fills"] = json!(color(&attributes["MSAttributedStringColorAttribute"]));
    }
    let height = number(&attributes["paragraphStyle"]["maximumLineHeight"]);
    if height > 0.0 {
        out["lineHeight"] = json!(height);
    }
    if number(&attributes["underlineStyle"]) != 0.0 {
        out["textDecoration"] = json!("UNDERLINE");
    }
    if number(&attributes["strikethroughStyle"]) != 0.0 {
        out["textDecoration"] = json!("STRIKETHROUGH");
    }
    match number(&attributes["MSAttributedStringTextTransformAttribute"]) as i64 {
        1 => out["textCase"] = json!("UPPER"),
        2 => out["textCase"] = json!("LOWER"),
        _ => {}
    }
    out
}

pub fn layer(layer: &Value) -> Value {
    let string = &layer["attributedString"];
    let words = string["string"].as_str().unwrap_or("");
    let units = words.encode_utf16().count() as u64;
    let runs = string["attributes"].as_array().map_or(&[][..], Vec::as_slice);
    let first = runs.first().map_or(&Value::Null, |r| &r["attributes"]);
    let mut made = style(first);
    made["type"] = json!("TEXT");
    made["characters"] = json!(words);
    let ranges: Vec<_> = runs.iter().skip(1).filter_map(|run| {
        let start = run["location"].as_u64()?.min(units);
        let end = start.saturating_add(run["length"].as_u64()?).min(units);
        let mut range = style(&run["attributes"]);
        range["start"] = json!(start);
        range["end"] = json!(end);
        (start < end).then_some(range)
    }).collect();
    if !ranges.is_empty() {
        made["styledRanges"] = json!(ranges);
    }
    let align = ["LEFT", "RIGHT", "CENTER", "JUSTIFIED"].get(number(&first["paragraphStyle"]["alignment"]) as usize).unwrap_or(&"LEFT");
    made["textAlignHorizontal"] = json!(align);
    let resize = ["WIDTH_AND_HEIGHT", "HEIGHT", "NONE"].get(number(&layer["textBehaviour"]) as usize).unwrap_or(&"NONE");
    made["textAutoResize"] = json!(resize);
    made
}
