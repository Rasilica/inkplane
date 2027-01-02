//! The CSS of an element as Tailwind classes.

use super::markup::Css;
use crate::import::html::tailwind::palette;

const STEPS: &[f32] = &[0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 20.0, 24.0, 28.0, 32.0, 36.0, 40.0, 44.0, 48.0, 52.0, 56.0, 60.0, 64.0, 72.0, 80.0, 96.0];
const HUES: [&str; 22] = ["slate", "gray", "zinc", "neutral", "stone", "red", "orange", "amber", "yellow", "lime", "green", "emerald", "teal", "cyan", "sky", "blue", "indigo", "violet", "purple", "fuchsia", "pink", "rose"];
const SIDES: [&str; 4] = ["t", "r", "b", "l"];

/// A value as it stands between the brackets of a class.
fn escaped(value: &str) -> String {
    // One `url(…)` is read as written.
    if value.starts_with("url(") && value.find(')') == Some(value.len() - 1) {
        return value.to_owned();
    }
    value.replace('_', "\\_").split_whitespace().collect::<Vec<_>>().join("_")
}

fn step(value: &str) -> Option<String> {
    if value == "0" {
        return Some("0".into());
    }
    let px: f32 = value.strip_suffix("px")?.parse().ok()?;
    if px == 1.0 {
        return Some("px".into());
    }
    STEPS.iter().find(|s| **s * 4.0 == px).map(ToString::to_string)
}

fn spaced(prefix: &str, value: &str) -> String {
    let (sign, rest) = value.strip_prefix('-').filter(|_| prefix.starts_with('m')).map_or(("", value), |r| ("-", r));
    match step(rest) {
        Some(s) => format!("{sign}{prefix}-{s}"),
        None if value == "auto" => format!("{prefix}-auto"),
        None if value == "100%" => format!("{prefix}-full"),
        None => format!("{prefix}-[{}]", escaped(value)),
    }
}

fn color(value: &str) -> Option<String> {
    let lower = value.to_ascii_lowercase();
    match lower.as_str() {
        "#ffffff" | "#fff" => return Some("white".into()),
        "#000000" | "#000" => return Some("black".into()),
        "transparent" => return Some("transparent".into()),
        _ => {}
    }
    let found = HUES.iter().flat_map(|h| crate::import::html::tailwind::SHADES.iter().map(move |s| format!("{h}-{s}"))).find(|n| palette(n).as_deref() == Some(lower.as_str()));
    let one_color = ["#", "rgb", "hsl", "var("].iter().any(|p| lower.starts_with(p)) && (lower.ends_with(')') || !lower.contains(char::is_whitespace));
    found.or_else(|| one_color.then(|| format!("[{}]", escaped(value))))
}

fn property(key: &str, value: &str) -> String {
    format!("[{key}:{}]", escaped(value))
}

/// One to four values around a box, as few classes as say the same.
fn around(value: &str, name: impl Fn(&str, &str) -> String) -> Option<Vec<String>> {
    let w = crate::import::html::around_values(value)?;
    let [t, r, b, l] = [w[0].as_str(), w[1].as_str(), w[2].as_str(), w[3].as_str()];
    Some(if t == r && r == b && b == l {
        vec![name("", t)]
    } else if t == b && r == l {
        vec![name("x", r), name("y", t)]
    } else {
        SIDES.iter().zip([t, r, b, l]).map(|(s, v)| name(s, v)).collect()
    })
}

fn border_width(side: &str, value: &str) -> String {
    let base = if side.is_empty() { "border".to_owned() } else { format!("border-{side}") };
    match value {
        "1px" => base,
        "0" | "0px" => format!("{base}-0"),
        "2px" => format!("{base}-2"),
        "4px" => format!("{base}-4"),
        "8px" => format!("{base}-8"),
        _ => format!("{base}-[{}]", escaped(value)),
    }
}

fn radius(value: &str) -> Option<&'static str> {
    let names = [("0", "-none"), ("2px", "-sm"), ("4px", ""), ("6px", "-md"), ("8px", "-lg"), ("12px", "-xl"), ("16px", "-2xl"), ("24px", "-3xl"), ("9999px", "-full")];
    names.iter().find(|n| n.0 == value).map(|n| n.1)
}

fn corners(value: &str) -> Option<Vec<String>> {
    let w = crate::import::html::around_values(value)?;
    let name = |corner: &str, v: &str| radius(v).map_or_else(|| format!("rounded{corner}-[{}]", escaped(v)), |n| format!("rounded{corner}{n}"));
    Some(if w.iter().all(|v| *v == w[0]) {
        vec![name("", &w[0])]
    } else {
        ["-tl", "-tr", "-br", "-bl"].iter().zip(&w).map(|(c, v)| name(c, v)).collect()
    })
}

fn border(value: &str) -> Option<Vec<String>> {
    let (width, rest) = value.split_once(' ')?;
    let (style, paint) = rest.split_once(' ')?;
    let style = matches!(style, "solid" | "dashed" | "dotted" | "double").then(|| format!("border-{style}"))?;
    Some(vec![border_width("", width), style, format!("border-{}", color(paint)?)])
}

fn text_size(value: &str) -> String {
    // A named size would bring its own line height with it.
    let names = [("12px", "xs"), ("14px", "sm"), ("16px", "base"), ("18px", "lg"), ("20px", "xl"), ("24px", "2xl"), ("30px", "3xl"), ("36px", "4xl"), ("48px", "5xl")];
    match names.iter().find(|n| n.0 == value) {
        Some(n) => format!("text-{}", n.1),
        None if value.ends_with("px") => format!("text-[{value}]"),
        None => property("font-size", value),
    }
}

fn named(key: &str, value: &str) -> Option<String> {
    let class = match (key, value) {
        ("display", "none") => "hidden",
        ("display", "block" | "inline-block" | "inline" | "flex" | "inline-flex" | "grid") => value,
        ("position", "absolute" | "relative" | "fixed" | "sticky" | "static") => value,
        ("flex-direction", "row") => "flex-row",
        ("flex-direction", "column") => "flex-col",
        ("flex-wrap", "wrap") => "flex-wrap",
        ("justify-content", "flex-start") => "justify-start",
        ("justify-content", "flex-end") => "justify-end",
        ("justify-content", "center") => "justify-center",
        ("justify-content", "space-between") => "justify-between",
        ("align-items", "flex-start") => "items-start",
        ("align-items", "flex-end") => "items-end",
        ("align-items", "center") => "items-center",
        ("align-items", "stretch") => "items-stretch",
        ("align-items", "baseline") => "items-baseline",
        ("text-align", "left" | "center" | "right" | "justify") => return Some(format!("text-{value}")),
        ("text-transform", "uppercase" | "lowercase" | "capitalize") => value,
        ("text-decoration", "underline" | "line-through") => value,
        ("font-style", "italic") => "italic",
        ("overflow", "hidden" | "auto" | "scroll") => return Some(format!("overflow-{value}")),
        ("flex-shrink", "0") => "shrink-0",
        _ => return None,
    };
    Some(class.to_owned())
}

fn weight(value: &str) -> Option<String> {
    let names = ["thin", "extralight", "light", "normal", "medium", "semibold", "bold", "extrabold", "black"];
    let n: usize = value.parse().ok()?;
    n.is_multiple_of(100).then(|| names.get((n / 100).checked_sub(1)?)).flatten().map(|w| format!("font-{w}"))
}

fn one(key: &str, value: &str) -> Vec<String> {
    let many = match key {
        "padding" => around(value, |s, v| spaced(&format!("p{s}"), v)),
        "margin" => around(value, |s, v| spaced(&format!("m{s}"), v)),
        "border-width" => around(value, border_width),
        "border-radius" => corners(value),
        "border" => border(value),
        _ => None,
    };
    if let Some(many) = many {
        return many;
    }
    let sized = |prefix: &str| (!value.contains("content")).then(|| spaced(prefix, value));
    let class = match key {
        "width" => sized("w"),
        "height" => sized("h"),
        "min-width" => sized("min-w"),
        "min-height" => sized("min-h"),
        "max-width" => sized("max-w"),
        "max-height" => sized("max-h"),
        "left" | "top" | "right" | "bottom" => sized(key),
        "gap" if !value.contains(' ') => sized("gap"),
        "color" => color(value).map(|c| format!("text-{c}")),
        "background" => color(value).map(|c| format!("bg-{c}")),
        // Tailwind scans the source before HTML entities have been decoded.
        "font-family" => {
            let family = value.replace('\'', "\\'").replace('"', "'")
                .replace('&', "\\000026").replace('<', "\\00003c").replace('>', "\\00003e");
            Some(property(key, &family))
        }
        "font-size" => Some(text_size(value)),
        "font-weight" => weight(value),
        "line-height" if value.ends_with("px") => Some(format!("leading-[{value}]")),
        _ => named(key, value),
    };
    vec![class.unwrap_or_else(|| property(key, value))]
}

pub fn classes(css: &Css) -> String {
    let mut out: Vec<String> = css.iter().flat_map(|(k, v)| one(k, v)).collect();
    // A named text size sets the line height, so one that was asked for has to follow it.
    out.sort_by_key(|c| c.starts_with("leading-") || c.starts_with("[line-height"));
    out.join(" ")
}
