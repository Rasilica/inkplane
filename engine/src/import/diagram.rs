//! Layers both diagram readers make.

use serde_json::{Value, json};

pub const INK: &str = "#0F172A";
pub const LINE: &str = "#334155";
pub const FONT: f64 = 14.0;

pub type Point = (f64, f64);

/// Invisible marks around bold and italic words.
pub const BOLD: char = '\u{1}';
pub const ITALIC: char = '\u{2}';

/// The words without the marks, and the ranges they stood for in UTF-16 units.
fn ranges(marked: &str) -> (String, Vec<Value>) {
    let (mut words, mut ranges, mut from, mut units) = (String::new(), Vec::new(), [None; 2], 0);
    for c in marked.chars() {
        let Some(kind) = [BOLD, ITALIC].iter().position(|m| *m == c) else {
            words.push(c);
            units += c.len_utf16();
            continue;
        };
        match from[kind].take() {
            None => from[kind] = Some(units),
            Some(start) if start < units && kind == 0 => ranges.push(json!({"start": start, "end": units, "fontWeight": 700})),
            Some(start) if start < units => ranges.push(json!({"start": start, "end": units, "italic": true})),
            Some(_) => {}
        }
    }
    (words, ranges)
}

/// About how wide the words are set in Inter, and never less.
pub fn width_of(text: &str, size: f64) -> f64 {
    let em = |c: char| match c {
        BOLD | ITALIC => 0.0,
        'i' | 'j' | 'l' | 'I' | '|' | '.' | ',' | ':' | ';' | '\'' | '!' | ' ' => 0.3,
        'f' | 't' | 'r' | '(' | ')' | '[' | ']' | '/' | '-' => 0.42,
        'm' | 'w' | 'M' | 'W' | '@' | '%' => 0.95,
        'A'..='Z' | '0'..='9' | '+' | '=' | '<' | '>' | '#' | '&' => 0.7,
        '\u{1100}'..='\u{11FF}' | '\u{2E80}'..='\u{A4CF}' | '\u{AC00}'..='\u{D7AF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FF60}' | '\u{1F300}'.. => 1.0,
        _ => 0.6,
    };
    text.lines().map(|l| l.chars().map(em).sum::<f64>()).fold(0.0, f64::max) * size
}

pub fn height_of(text: &str, size: f64) -> f64 {
    text.lines().count().max(1) as f64 * size * 1.25
}

/// A label centered on a point, `width` wide.
pub fn text(label: &str, center: Point, width: f64, size: f64) -> Value {
    let width = width.max(8.0);
    let (label, styles) = ranges(label);
    let label = label.as_str();
    let mut layer = json!({"type": "TEXT", "characters": label, "fontSize": size, "fills": INK, "textAlignHorizontal": "CENTER",
        "textAutoResize": "HEIGHT", "width": width, "x": center.0 - width / 2.0, "y": center.1 - height_of(label, size) / 2.0});
    if !styles.is_empty() {
        layer["styledRanges"] = json!(styles);
    }
    layer
}

pub fn label(words: &str, center: Point) -> Value {
    text(words, center, width_of(words, FONT) + 8.0, FONT)
}

/// A label on a line, which its paper hides.
pub fn tag(words: &str, center: Point) -> [Value; 2] {
    let (w, h) = (width_of(words, FONT) + 4.0, height_of(words, FONT));
    [boxed("RECTANGLE", center.0 - w / 2.0, center.1 - h / 2.0, w, h, "#FFFFFF", "none"), label(words, center)]
}

fn styled(mut layer: Value, fill: &str, stroke: &str) -> Value {
    layer["fills"] = if fill == "none" { json!([]) } else { json!(fill) };
    layer["strokes"] = if stroke == "none" { json!([]) } else { json!(stroke) };
    layer["strokeWeight"] = json!(1.5);
    layer
}

pub fn boxed(kind: &str, x: f64, y: f64, w: f64, h: f64, fill: &str, stroke: &str) -> Value {
    styled(json!({"type": kind, "x": x, "y": y, "width": w.max(1.0), "height": h.max(1.0)}), fill, stroke)
}

/// A shape drawn from SVG path data whose box starts at 0, 0.
pub fn path(data: String, x: f64, y: f64, fill: &str, stroke: &str) -> Value {
    styled(json!({"type": "VECTOR", "svgPath": data, "x": x, "y": y}), fill, stroke)
}

pub fn polygon(points: &[Point], x: f64, y: f64, fill: &str, stroke: &str) -> Value {
    let steps: Vec<_> = points.iter().enumerate().map(|(i, p)| format!("{}{:.2} {:.2}", if i == 0 { "M" } else { "L" }, p.0, p.1)).collect();
    path(format!("{}Z", steps.join(" ")), x, y, fill, stroke)
}

/// Names of the signs at both ends of a line.
pub type Heads = [&'static str; 2];
pub const PLAIN: Heads = ["NONE"; 2];
pub const FILLED: &str = "ARROW_EQUILATERAL";
pub const OPEN: &str = "ARROW_LINES";

/// A polyline, or a smooth curve through the points, with signs at the ends.
pub fn line(points: &[Point], heads: Heads, smooth: bool, name: &str) -> Value {
    let last = points.len().saturating_sub(1);
    let vertices: Vec<_> = points.iter().enumerate().map(|(i, p)| {
        let mut vertex = json!({"x": p.0, "y": p.1});
        let head = if i == 0 { heads[0] } else if i == last { heads[1] } else { "NONE" };
        if head != "NONE" {
            vertex["strokeCap"] = json!(head);
        }
        vertex
    }).collect();
    let tangent = |i: usize| {
        if !smooth || i == 0 || i == last {
            return (0.0, 0.0);
        }
        ((points[i + 1].0 - points[i - 1].0) / 6.0, (points[i + 1].1 - points[i - 1].1) / 6.0)
    };
    let segments: Vec<_> = (0..last).map(|i| {
        let (from, to) = (tangent(i), tangent(i + 1));
        json!({"start": i, "end": i + 1, "tangentStart": [from.0, from.1], "tangentEnd": [-to.0, -to.1]})
    }).collect();
    json!({"type": "VECTOR", "name": name, "strokes": LINE, "strokeWeight": 1.5, "vectorNetwork": {"vertices": vertices, "segments": segments}})
}

/// A polyline whose corners are rounded.
pub fn bent(points: &[Point], heads: Heads, name: &str) -> Value {
    const RADIUS: f64 = 12.0;
    if points.len() < 3 {
        return line(points, heads, false, name);
    }
    let toward = |a: Point, b: Point| {
        let length = (b.0 - a.0).hypot(b.1 - a.1);
        let part = if length > 0.0 { (RADIUS / length).min(0.5) } else { 0.0 };
        (a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part)
    };
    let (mut round, mut corners) = (vec![points[0]], Vec::new());
    for three in points.windows(3) {
        corners.push((round.len(), three[1]));
        round.push(toward(three[1], three[0]));
        round.push(toward(three[1], three[2]));
    }
    round.push(points[points.len() - 1]);
    let mut layer = line(&round, heads, false, name);
    for (at, corner) in corners {
        let pull = |p: Point| json!([(corner.0 - p.0) * 0.55, (corner.1 - p.1) * 0.55]);
        layer["vectorNetwork"]["segments"][at]["tangentStart"] = pull(round[at]);
        layer["vectorNetwork"]["segments"][at]["tangentEnd"] = pull(round[at + 1]);
    }
    layer
}

/// Layers as one named group; a single layer is only renamed.
pub fn group(name: &str, mut children: Vec<Value>) -> Value {
    let name = ranges(name).0;
    let name = if name.is_empty() { "Shape" } else { name.as_str() };
    if children.len() == 1
        && let Some(mut only) = children.pop()
    {
        only["name"] = json!(name);
        return only;
    }
    json!({"type": "GROUP", "name": name, "children": children})
}

/// Characters written as `&name;`, `&#12;` or `&#x1F;`.
pub fn entities(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let found = rest.bytes().take(12).position(|b| b == b';').and_then(|end| Some((character(&rest[1..end])?, end)));
        let (letter, used) = found.unwrap_or(('&', 0));
        out.push(letter);
        rest = &rest[used + 1..];
    }
    out + rest
}

fn character(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)?
        }
    })
}
