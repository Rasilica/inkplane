//! The HTML of a draw.io label as plain text with styled parts.

use super::diagram::entities;
use serde_json::{Value, json};

#[derive(Default)]
pub struct Label {
    pub text: String,
    /// `styledRanges` entries, in UTF-16 units.
    pub ranges: Vec<Value>,
}

#[derive(Clone, Default, PartialEq)]
struct Look {
    bold: bool,
    italic: bool,
    color: Option<String>,
}

pub fn read(html: &str) -> Label {
    let mut label = Label::default();
    let mut open: Vec<(String, Look)> = Vec::new();
    let mut rest = html;
    while !rest.is_empty() {
        let tag = rest.strip_prefix('<').and_then(|r| r.split_once('>'));
        if let Some((inside, after)) = tag {
            element(&mut label, &mut open, inside);
            rest = after;
            continue;
        }
        let end = rest.char_indices().skip(1).find(|(_, c)| *c == '<').map_or(rest.len(), |(at, _)| at);
        let look = open.last().map(|(_, l)| l.clone()).unwrap_or_default();
        add(&mut label, &entities(&rest[..end]), &look);
        rest = &rest[end..];
    }
    let kept = label.text.trim_end().len();
    let units = label.text[..kept].encode_utf16().count();
    label.text.truncate(kept);
    label.ranges.retain_mut(|r| {
        let end = r["end"].as_u64().unwrap_or(0).min(units as u64);
        r["end"] = json!(end);
        r["start"].as_u64().is_some_and(|start| start < end)
    });
    label
}

fn add(label: &mut Label, text: &str, look: &Look) {
    let start = label.text.encode_utf16().count();
    label.text.push_str(text);
    if *look == Look::default() || text.is_empty() {
        return;
    }
    let mut range = json!({"start": start, "end": start + text.encode_utf16().count()});
    if look.bold {
        range["fontWeight"] = json!(700);
    }
    if look.italic {
        range["italic"] = json!(true);
    }
    if let Some(color) = &look.color {
        range["fills"] = json!(color);
    }
    label.ranges.push(range);
}

fn element(label: &mut Label, open: &mut Vec<(String, Look)>, inside: &str) {
    let name: String = inside.trim_start_matches('/').chars().take_while(char::is_ascii_alphanumeric).collect();
    let name = name.to_ascii_lowercase();
    let closing = inside.starts_with('/');
    if name == "br" || (matches!(name.as_str(), "div" | "p" | "li" | "tr") && !label.text.is_empty() && !label.text.ends_with('\n')) {
        label.text.push('\n');
    }
    if closing {
        if let Some(at) = open.iter().rposition(|(n, _)| *n == name) {
            open.truncate(at);
        }
        return;
    }
    // shortcut: tags nested past the limit are ignored; real labels nest a few deep
    if name == "br" || inside.ends_with('/') || open.len() >= 64 {
        return;
    }
    let mut look = open.last().map(|(_, l)| l.clone()).unwrap_or_default();
    look.bold |= matches!(name.as_str(), "b" | "strong") || inside.contains("bold");
    look.italic |= matches!(name.as_str(), "i" | "em") || inside.contains("italic");
    let after = |key: &str| inside.split_once(key).and_then(|(_, v)| hex(v));
    // “background-color” must not color the letters.
    let styled = inside.split(['"', ';']).find_map(|p| p.trim().strip_prefix("color:").and_then(hex));
    look.color = styled.or_else(|| after(" color=")).or(look.color);
    open.push((name, look));
}

fn hex(value: &str) -> Option<String> {
    let value = value.trim_start_matches(['"', '\'', ' ']);
    let digits: String = value.strip_prefix('#')?.chars().take_while(char::is_ascii_hexdigit).collect();
    (digits.len() == 6).then(|| format!("#{digits}"))
}
