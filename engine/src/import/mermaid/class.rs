//! Class diagrams.

use super::super::drawing::Drawing;
use super::cards::{Relation, Sheet};
use super::plain;
use serde_json::Value;

/// `List~T~` as `List<T>`.
fn generic(text: &str) -> String {
    let mut open = false;
    text.chars().map(|c| match c {
        '~' => {
            open = !open;
            if open { '<' } else { '>' }
        }
        c => c,
    }).collect()
}

fn class(sheet: &mut Sheet, name: &str) -> usize {
    let name = name.trim().trim_matches('`').split(":::").next().unwrap_or_default();
    let id = name.split('~').next().unwrap_or_default();
    let at = sheet.card(id);
    if name.contains('~') {
        sheet.cards[at].title = generic(name);
    }
    at
}

fn member(sheet: &mut Sheet, at: usize, words: &str) {
    let words = words.trim();
    if let Some(kind) = words.strip_prefix("<<").and_then(|w| w.strip_suffix(">>")) {
        sheet.cards[at].annotation = format!("«{kind}»");
    } else if !words.is_empty() {
        let section = usize::from(words.contains('('));
        sheet.cards[at].sections[section].push(vec![generic(words)]);
    }
}

/// The quoted count beside a relation, taken off the name.
fn count(side: &str, first: bool) -> (&str, String) {
    let Some((a, rest)) = side.split_once('"') else { return (side.trim(), String::new()) };
    let (words, b) = rest.split_once('"').unwrap_or((rest, ""));
    (if first { a.trim() } else { b.trim() }, words.to_owned())
}

fn relation(sheet: &mut Sheet, line: &str) -> bool {
    let (body, words) = line.split_once(" :").unwrap_or((line, ""));
    let Some(at) = body.find("--").into_iter().chain(body.find("..")).min() else { return false };
    let (mut left, mut right) = (&body[..at], &body[at + 2..]);
    let mut marks = [""; 2];
    for (sign, kind) in [("<|", "triangle"), ("*", "composition"), ("<", "arrow"), (" o", "diamond"), ("\"o", "diamond")] {
        if let Some(rest) = left.strip_suffix(sign) {
            left = if sign == "\"o" { &left[..left.len() - 1] } else { rest };
            marks[0] = kind;
            break;
        }
    }
    for (sign, kind) in [("|>", "triangle"), ("*", "composition"), (">", "arrow"), ("o ", "diamond"), ("o\"", "diamond")] {
        if let Some(rest) = right.strip_prefix(sign) {
            right = if sign == "o\"" { &right[1..] } else { rest };
            marks[1] = kind;
            break;
        }
    }
    let ((from, first), (to, second)) = (count(left, true), count(right, false));
    if from.is_empty() || to.is_empty() || from.contains(' ') || to.contains(' ') {
        return false;
    }
    let ends = [class(sheet, from), class(sheet, to)];
    let dashed = body[at..].starts_with("..");
    sheet.relations.push(Relation { ends, marks, counts: [first, second], label: plain(words), dashed });
    true
}

pub fn read(lines: &[String], out: &mut Drawing) -> Result<Vec<Value>, String> {
    let mut sheet = Sheet { compartments: 2, ..Sheet::default() };
    let (mut open, mut spaces) = (None, 0usize);
    for line in lines {
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if let Some(at) = open {
            if line == "}" { open = None } else { member(&mut sheet, at, line) }
        } else if word == "class" {
            let (head, body) = rest.split_once('{').map_or((rest, None), |(h, b)| (h, Some(b)));
            let (name, title) = head.split_once('[').map_or((head, None), |(n, t)| (n, Some(plain(t.trim().trim_end_matches(']')))));
            let at = class(&mut sheet, name);
            if let Some(title) = title {
                sheet.cards[at].title = title;
            }
            match body.map(str::trim) {
                Some(body) if body.ends_with('}') => member(&mut sheet, at, body.trim_end_matches('}')),
                Some(body) => {
                    member(&mut sheet, at, body);
                    open = Some(at);
                }
                None => {}
            }
        } else if word == "direction" {
            sheet.direction = rest.trim().into();
        } else if word == "namespace" {
            spaces += 1;
            out.skip("namespace frame");
        } else if line == "}" && spaces > 0 {
            spaces -= 1;
        } else if let Some((kind, name)) = line.strip_prefix("<<").and_then(|l| l.split_once(">>")) {
            let at = class(&mut sheet, name);
            sheet.cards[at].annotation = format!("«{kind}»");
        } else if matches!(word, "note" | "click" | "link" | "callback" | "style" | "classDef" | "cssClass") {
            out.skip("note or style statement");
        } else if !relation(&mut sheet, line) {
            match line.split_once(':') {
                Some((name, words)) if !name.trim().contains(' ') => {
                    let at = class(&mut sheet, name);
                    member(&mut sheet, at, words);
                }
                _ => out.skip("statement that cannot be read"),
            }
        }
        if sheet.cards.len() > 500 || sheet.relations.len() > 2_000 {
            return Err("the diagram is too large".into());
        }
    }
    Ok(sheet.layers())
}
