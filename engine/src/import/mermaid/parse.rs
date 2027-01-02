//! One flowchart statement: groups of nodes joined by links.

use super::plain;

/// Opening and closing marks of each shape, longer ones first.
const SHAPES: [(&str, &str, &str); 15] = [
    ("(((", ")))", "double"), ("((", "))", "circle"), ("([", "])", "stadium"), ("[[", "]]", "subroutine"), ("[(", ")]", "cylinder"),
    ("[/", "/]", "lean-r"), ("[/", "\\]", "trap"), ("[\\", "\\]", "lean-l"), ("[\\", "/]", "inv-trap"), ("{{", "}}", "hexagon"),
    ("[", "]", "rect"), ("(", ")", "rounded"), (">", "]", "flag"), ("{", "}", "diamond"), ("@{", "}", "data"),
];

#[derive(Default)]
pub struct Found {
    pub id: String,
    pub label: Option<String>,
    pub shape: Option<String>,
    pub class: Option<String>,
}

#[derive(Default, Clone)]
pub struct Link {
    pub label: String,
    pub heads: [char; 2],
    pub dashed: bool,
    pub thick: bool,
    pub hidden: bool,
    /// Ranks the link spans.
    pub length: usize,
}

fn name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

pub fn node(text: &str) -> Option<(Found, &str)> {
    let text = text.trim_start();
    let mut end = 0;
    for (at, c) in text.char_indices() {
        let joins = matches!(c, '-' | '.') && text[at + 1..].starts_with(name_char);
        if !name_char(c) && !joins {
            break;
        }
        end = at + c.len_utf8();
    }
    if end == 0 {
        return None;
    }
    let mut found = Found { id: text[..end].to_owned(), ..Found::default() };
    let mut rest = &text[end..];
    if let Some((label, shape, after)) = shaped(rest) {
        rest = after;
        if shape == "data" {
            let value = |key: &str| label.split_once(key).map(|(_, v)| {
                let v = v.trim_start();
                let end = if let Some(q) = v.strip_prefix('"') { q.find('"').map(|e| e + 2) } else { v.find(',') };
                v[..end.unwrap_or(v.len())].trim().to_owned()
            });
            found.shape = value("shape:");
            found.label = value("label:").map(|l| plain(&l));
        } else {
            (found.label, found.shape) = (Some(plain(label)), Some(shape.to_owned()));
        }
    }
    if let Some(after) = rest.strip_prefix(":::") {
        let end = after.find(|c| !name_char(c) && c != '-').unwrap_or(after.len());
        found.class = Some(after[..end].to_owned());
        rest = &after[end..];
    }
    Some((found, rest))
}

fn shaped(text: &str) -> Option<(&str, &'static str, &str)> {
    let open = SHAPES.iter().find(|s| text.starts_with(s.0))?.0;
    let inside = &text[open.len()..];
    // Marks inside quotes belong to the label.
    let skip = match inside.strip_prefix('"') {
        Some(quoted) => quoted.find('"')? + 2,
        None => 0,
    };
    let ends = SHAPES.iter().filter(|s| s.0 == open);
    let (at, close, shape) = ends.filter_map(|s| Some((inside[skip..].find(s.1)? + skip, s.1, s.2))).min_by_key(|e| e.0)?;
    Some((&inside[..at], shape, &inside[at + close.len()..]))
}

fn body(c: char) -> bool {
    matches!(c, '-' | '=' | '.' | '~')
}

/// The run of a link and its closing head, and how many characters they take.
fn run(text: &str) -> (usize, char) {
    let length = text.chars().take_while(|c| body(*c)).count();
    let head = text[length..].chars().next().filter(|c| matches!(c, '>' | 'o' | 'x'));
    (length, head.unwrap_or(' '))
}

pub fn link(text: &str) -> Option<(Link, &str)> {
    let mut rest = text.trim_start();
    let mut link = Link { heads: [' '; 2], ..Link::default() };
    if let Some(first) = rest.chars().next().filter(|c| matches!(c, '<' | 'o' | 'x'))
        && rest[1..].starts_with(body)
    {
        link.heads[0] = first;
        rest = &rest[1..];
    }
    let (mut length, mut head) = run(rest);
    if length < 2 {
        return None;
    }
    let mut marks = rest[..length].to_owned();
    rest = &rest[length + usize::from(head != ' ')..];
    // “-- text -->”: an opening run, the words, then the closing run.
    if head == ' ' && matches!(marks.as_str(), "--" | "==" | "-.") {
        let close = match marks.as_str() {
            "--" => "--",
            "==" => "==",
            _ => ".-",
        };
        let at = rest.find(close)?;
        link.label = plain(&rest[..at]);
        rest = &rest[at..];
        (length, head) = run(rest);
        marks.push_str(&rest[..length]);
        rest = &rest[length + usize::from(head != ' ')..];
        length = length.max(2);
    }
    link.heads[1] = head;
    link.dashed = marks.contains('.');
    link.thick = marks.contains('=');
    link.hidden = marks.contains('~');
    let spare = if link.dashed { marks.matches('.').count() } else { (length + usize::from(head != ' ')).saturating_sub(2) };
    link.length = spare.clamp(1, 16);
    if let Some(labelled) = rest.trim_start().strip_prefix('|')
        && let Some((label, after)) = labelled.split_once('|')
    {
        link.label = plain(label);
        rest = after;
    }
    Some((link, rest))
}
