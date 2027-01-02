//! Pie charts: slices of one ellipse and a legend with the shares.

use super::super::{diagram::*, drawing::Drawing};
use super::plain;
use serde_json::{Value, json};
use std::f64::consts::{FRAC_PI_2, TAU};

pub const COLORS: [&str; 8] = ["#60A5FA", "#F59E0B", "#34D399", "#F87171", "#A78BFA", "#F472B6", "#22D3EE", "#A3E635"];
const SIZE: f64 = 240.0;

pub fn read(header: &str, lines: &[String], out: &mut Drawing) -> Result<Vec<Value>, String> {
    let mut show = header.contains("showData");
    let mut title = header.split_once("title ").map(|t| plain(t.1));
    let mut slices: Vec<(String, f64)> = Vec::new();
    for line in lines {
        if line == "showData" {
            show = true;
        } else if let Some(rest) = line.strip_prefix("title ") {
            title = Some(plain(rest));
        } else if let Some((name, value)) = line.rsplit_once(':') {
            let value: f64 = value.trim().parse().map_err(|_| format!("not a number in a pie chart: {}", value.trim()))?;
            if !(0.0..=1e15).contains(&value) || slices.len() >= 200 {
                return Err("a pie chart needs up to 200 values that are not negative".into());
            }
            slices.push((plain(name), value));
        } else if !line.starts_with("acc") {
            out.skip("statement that cannot be read");
        }
    }
    let total: f64 = slices.iter().map(|s| s.1).sum();
    if total <= 0.0 {
        return Err("the pie chart has no values".into());
    }
    let mut layers = Vec::new();
    if let Some(title) = title {
        layers.push(text(&title, (SIZE / 2.0, -28.0), width_of(&title, 18.0) + 8.0, 18.0));
    }
    let mut from = -FRAC_PI_2;
    for (at, (name, value)) in slices.iter().enumerate() {
        let color = COLORS[at % COLORS.len()];
        let to = from + value / total * TAU;
        if *value > 0.0 {
            let mut slice = boxed("ELLIPSE", 0.0, 0.0, SIZE, SIZE, color, "#FFFFFF");
            slice["arcData"] = json!({"startingAngle": from, "endingAngle": to, "innerRadius": 0});
            slice["name"] = json!(name);
            layers.push(slice);
        }
        from = to;
        let y = 16.0 + at as f64 * 26.0;
        let data = if show { format!(" [{value}]") } else { String::new() };
        let words = format!("{name}{data} {:.1}%", value / total * 100.0);
        let wide = width_of(&words, FONT) + 8.0;
        layers.push(boxed("RECTANGLE", SIZE + 32.0, y - 7.0, 14.0, 14.0, color, color));
        let mut words = text(&words, (SIZE + 54.0 + wide / 2.0, y), wide, FONT);
        words["textAlignHorizontal"] = json!("LEFT");
        layers.push(words);
    }
    Ok(layers)
}
