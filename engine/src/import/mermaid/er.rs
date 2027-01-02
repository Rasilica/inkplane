//! Entity relationship diagrams.

use super::super::drawing::Drawing;
use super::cards::{Relation, Sheet};
use super::plain;
use serde_json::Value;

fn entity(sheet: &mut Sheet, name: &str) -> usize {
    let (id, alias) = name.trim().split_once('[').map_or((name.trim(), None), |(n, a)| (n, Some(plain(a.trim_end_matches(']')))));
    let at = sheet.card(id.trim_matches('"'));
    if let Some(alias) = alias {
        sheet.cards[at].title = alias;
    }
    at
}

/// `type name PK, FK "comment"` as four columns.
fn attribute(line: &str) -> Vec<String> {
    let (body, comment) = line.split_once('"').map_or((line, ""), |(b, c)| (b, c.trim_end_matches('"')));
    let mut words = body.split_whitespace();
    let kind = words.next().unwrap_or_default().to_owned();
    let name = words.next().unwrap_or_default().to_owned();
    vec![kind, name, words.collect::<Vec<_>>().join(" "), comment.to_owned()]
}

/// Take in a line between the braces of an entity, which stays open until the closing one.
fn attributes(sheet: &mut Sheet, at: usize, line: &str) -> Option<usize> {
    let (body, open) = line.trim().strip_suffix('}').map_or((line, Some(at)), |body| (body, None));
    if !body.trim().is_empty() {
        sheet.cards[at].sections[0].push(attribute(body));
    }
    open
}

fn end(sign: &str) -> Option<&'static str> {
    Some(match sign {
        "||" => "one",
        "|o" | "o|" => "zeroOne",
        "}o" | "o{" => "zeroMany",
        "}|" | "|{" => "oneMany",
        _ => return None,
    })
}

fn relation(sheet: &mut Sheet, line: &str) -> Option<()> {
    let (body, words) = line.split_once(" :")?;
    let at = body.find("--").into_iter().chain(body.find("..")).min()?;
    let (left, right) = (body.get(..at)?.trim_end(), body.get(at + 2..)?.trim_start());
    let marks = [end(left.get(left.len().checked_sub(2)?..)?)?, end(right.get(..2)?)?];
    let (from, to) = (left.get(..left.len() - 2)?.trim(), right.get(2..)?.trim());
    if from.is_empty() || to.is_empty() {
        return None;
    }
    let ends = [entity(sheet, from), entity(sheet, to)];
    let dashed = body[at..].starts_with("..");
    sheet.relations.push(Relation { ends, marks, counts: Default::default(), label: plain(words), dashed });
    Some(())
}

pub fn read(lines: &[String], out: &mut Drawing) -> Result<Vec<Value>, String> {
    let mut sheet = Sheet { compartments: 1, ..Sheet::default() };
    let mut open: Option<usize> = None;
    for line in lines {
        if let Some(at) = open {
            open = attributes(&mut sheet, at, line);
        } else if let Some(rest) = line.strip_prefix("direction ") {
            sheet.direction = rest.trim().into();
        } else if relation(&mut sheet, line).is_none() {
            if let Some((name, rest)) = line.split_once('{') {
                let at = entity(&mut sheet, name);
                open = attributes(&mut sheet, at, rest);
            } else if !line.contains(' ') || line.ends_with(']') {
                entity(&mut sheet, line);
            } else {
                out.skip("statement that cannot be read");
            }
        }
        if sheet.cards.len() > 500 || sheet.relations.len() > 2_000 {
            return Err("the diagram is too large".into());
        }
    }
    Ok(sheet.layers())
}
