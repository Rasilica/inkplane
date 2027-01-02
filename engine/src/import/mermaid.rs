//! Mermaid text as layers.

mod cards;
mod class;
mod draw;
mod er;
mod pie;
mod flow;
mod layout;
mod mindmap;
mod parse;
mod sequence;
mod state;

use super::drawing::{Drawing, LARGEST};
use super::diagram::{BOLD, ITALIC, entities};

const MOST_LINES: usize = 5_000;

pub fn read(text: &str) -> Result<Drawing, String> {
    if text.len() > LARGEST {
        return Err("the file is too large".into());
    }
    let (title, lines) = lines(text);
    if lines.len() > MOST_LINES {
        return Err("the diagram has too many lines".into());
    }
    let mind = lines.first().is_some_and(|l| l.trim() == "mindmap");
    let lines: Vec<String> = if mind { lines } else { lines.iter().map(|l| l.trim().to_owned()).collect() };
    let header = lines.first().ok_or("the diagram is empty")?;
    let mut words = header.split_whitespace();
    let kind = words.next().unwrap_or_default();
    let mut drawing = Drawing::default();
    let layers = match kind {
        "flowchart" | "graph" => flow::read(words.next().unwrap_or("TB"), &lines[1..], &mut drawing)?,
        "stateDiagram" | "stateDiagram-v2" => state::read(&lines[1..], &mut drawing)?,
        "classDiagram" | "classDiagram-v2" => class::read(&lines[1..], &mut drawing)?,
        "erDiagram" => er::read(&lines[1..], &mut drawing)?,
        "mindmap" => mindmap::read(&lines[1..])?,
        "pie" => pie::read(header, &lines[1..], &mut drawing)?,
        "sequenceDiagram" => sequence::read(&lines[1..], &mut drawing)?,
        other => return Err(format!("this kind of Mermaid diagram is not supported: {other}")),
    };
    drawing.pages.push((title.unwrap_or_else(|| "Page 1".into()), layers));
    Ok(drawing)
}

/// Statements without front matter and comments, and the title the front matter gives.
fn lines(text: &str) -> (Option<String>, Vec<String>) {
    let mut title = None;
    let mut rest = text.trim_start_matches('\u{feff}').trim_start();
    if let Some((front, after)) = rest.strip_prefix("---").and_then(|r| r.split_once("\n---")) {
        title = front.lines().find_map(|l| l.trim().strip_prefix("title:")).map(|t| t.trim().trim_matches('"').to_owned());
        rest = after;
    }
    let (mut out, mut held, mut quoted) = (Vec::new(), String::new(), false);
    for c in rest.chars() {
        quoted ^= c == '"';
        // “;” also ends entity codes such as #quot; which must stay whole.
        let code = c == ';' && held.rsplit_once('#').is_some_and(|(_, n)| !n.is_empty() && n.chars().all(char::is_alphanumeric));
        if quoted || code || !matches!(c, '\n' | ';') {
            held.push(c);
            continue;
        }
        keep(&mut out, &mut held);
    }
    keep(&mut out, &mut held);
    (title, out)
}

fn keep(out: &mut Vec<String>, held: &mut String) {
    let line = held.trim_end();
    if !line.is_empty() && !line.trim_start().starts_with("%%") {
        out.push(line.to_owned());
    }
    held.clear();
}

/// Markdown stars as the marks that `diagram::text` turns into bold and italic ranges.
fn marked(markdown: &str) -> String {
    let mut out = markdown.to_owned();
    for (stars, mark) in [("**", BOLD), ("*", ITALIC)] {
        let parts: Vec<_> = out.split(stars).map(str::to_owned).collect();
        // A star without its partner stays as written.
        let paired = (parts.len() - 1) / 2 * 2;
        out = parts[0].clone();
        for (at, part) in parts[1..].iter().enumerate() {
            match at < paired {
                true => out.push(mark),
                false => out.push_str(stars),
            }
            out.push_str(part);
        }
    }
    out
}

/// The words a label shows.
fn plain(label: &str) -> String {
    let label = label.trim();
    let label = label.strip_prefix('"').and_then(|l| l.strip_suffix('"')).unwrap_or(label);
    let label = match label.strip_prefix('`').and_then(|l| l.strip_suffix('`')) {
        Some(markdown) => marked(markdown),
        None => label.to_owned(),
    };
    let mut label = label.replace("<br/>", "\n").replace("<br />", "\n").replace("<br>", "\n").replace("\\n", "\n");
    for name in ["quot", "amp", "lt", "gt", "nbsp"] {
        label = label.replace(&format!("#{name};"), &format!("&{name};"));
    }
    // Numeric codes are written “#35;”.
    let parts: Vec<_> = label.split('#').map(str::to_owned).collect();
    let mut out = parts[0].clone();
    for part in &parts[1..] {
        let code = part.split_once(';').is_some_and(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        out.push_str(if code { "&#" } else { "#" });
        out.push_str(part);
    }
    entities(&out)
}
