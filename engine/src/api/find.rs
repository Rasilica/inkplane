//! Finding characters in texts and layer names, and putting others in their place.

use super::{args::Args, create::internal, ids, value::*};
use crate::{
    doc::Result,
    edit::{Editor, Tx},
    id::Id,
    node::*,
    text::edit as words,
};
use serde_json::{Value, json};
use std::sync::Arc;

/// Matches one answer lists at most.
const MOST: usize = 2000;
/// Characters shown on each side of a match.
const AROUND: usize = 24;

/// Characters to look for, never a pattern.
struct Finder {
    needle: Vec<char>,
    match_case: bool,
    whole_word: bool,
}

/// A match in UTF-16 units.
type Span = (u32, u32);

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Finder {
    fn read(args: Args) -> Result<Self> {
        let match_case = args.flag("matchCase")?;
        let needle: Vec<char> = args.text("find")?.chars().map(|c| if match_case { c } else { lower(c) }).collect();
        if needle.is_empty() {
            return Err("find is empty".into());
        }
        Ok(Self { needle, match_case, whole_word: args.flag("wholeWord")? })
    }

    fn spans(&self, text: &str) -> Vec<Span> {
        let all: Vec<char> = text.chars().collect();
        let size = self.needle.len();
        let same = |at: usize| all[at..at + size].iter().zip(&self.needle).all(|(c, n)| if self.match_case { c == n } else { lower(*c) == *n });
        let alone = |at: usize| !self.whole_word || !(at > 0 && is_word(all[at - 1]) || all.get(at + size).is_some_and(|c| is_word(*c)));
        let (mut out, mut at, mut unit) = (Vec::new(), 0, 0);
        while at < all.len() {
            let is_match = at + size <= all.len() && same(at) && alone(at);
            let step = if is_match { size } else { 1 };
            let width: usize = all[at..at + step].iter().map(|c| c.len_utf16()).sum();
            if is_match {
                out.push((unit, unit + width as u32));
            }
            (at, unit) = (at + step, unit + width as u32);
        }
        out
    }
}

/// Give `with` the case of what it replaces, unless it was asked for as it is.
fn in_case_of(old: &str, with: &str) -> String {
    let capital = |text: &str| {
        let mut chars = text.chars();
        chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
    };
    let low = old.to_lowercase();
    if old == low {
        with.into()
    } else if old == old.to_uppercase() && old.chars().filter(|c| c.is_alphabetic()).count() > 1 {
        with.to_uppercase()
    } else if old == capital(&low) {
        capital(with)
    } else {
        with.into()
    }
}

fn slice(text: &str, (start, end): Span) -> &str {
    &text[words::byte_at(text, start)..words::byte_at(text, end)]
}

/// A match with a little of what stands around it.
fn excerpt(text: &str, (start, end): Span) -> Value {
    let (from, to) = (words::byte_at(text, start), words::byte_at(text, end));
    let before = text[..from].char_indices().rev().take(AROUND).last().map_or(from, |(at, _)| at);
    let after = text[to..].char_indices().nth(AROUND).map_or(text.len(), |(at, _)| to + at);
    json!([&text[before..from], &text[from..to], &text[to..after]])
}

/// Layers below `within` from back to front, those of instances too.
fn below(ed: (&crate::doc::Document, &mut crate::scene::Scene), within: Id) -> Vec<Id> {
    let (doc, scene) = ed;
    let mut out = Vec::new();
    let mut stack = vec![within];
    while let Some(id) = stack.pop() {
        if doc.get(id).is_some_and(|n| n.kind == Kind::Page && internal(n)) {
            continue;
        }
        out.push(id);
        stack.extend(scene.children(doc, id).into_iter().rev());
    }
    out
}

fn scope(args: Args, page: Id, find: impl FnOnce(&str) -> Result<Id>) -> Result<Id> {
    match args.maybe_text("in")? {
        Some("document") => Ok(Id::ROOT),
        Some(id) => find(id),
        None => Ok(page),
    }
}

/// Every place that holds the characters.
pub fn find(ed: &mut Editor, args: Args, page: Id) -> Result<Value> {
    let finder = Finder::read(args)?;
    let names = args.flag("names")?;
    let within = scope(args, page, |id| ids::find(&ed.doc, &mut ed.scene, id))?;
    let (skip, limit) = (args.count("offset")?.unwrap_or(0), args.count("limit")?.unwrap_or(200).min(MOST));
    let (mut total, mut layers, mut matches) = (0, 0, Vec::new());
    for id in below((&ed.doc, &mut ed.scene), within) {
        let Some(node) = ed.scene.node(&ed.doc, id) else { continue };
        let text = node.text().map(|t| t.characters.clone());
        let mut found: Vec<(&str, Span)> = text.iter().flat_map(|t| finder.spans(t)).map(|s| ("characters", s)).collect();
        // The name of a text mostly repeats its characters.
        if names && found.is_empty() && !matches!(node.kind, Kind::Page | Kind::Document) {
            found.extend(finder.spans(&node.name).into_iter().take(1).map(|s| ("name", s)));
        }
        layers += usize::from(!found.is_empty());
        for (field, span) in found {
            if total >= skip && matches.len() < limit {
                let whole = if field == "name" { &node.name } else { text.as_ref().unwrap_or(&node.name) };
                let on = super::query::page_of(&ed.doc, &mut ed.scene, id);
                let mut one = json!({"id": ids::show(&ed.scene, id), "page": on.map(|p| p.to_string()), "field": field, "start": span.0, "end": span.1, "excerpt": excerpt(whole, span)});
                if !node.visible {
                    one["hidden"] = true.into();
                }
                matches.push(one);
            }
            total += 1;
        }
    }
    let mut out = json!({"total": total, "layers": layers, "matches": matches});
    if skip + limit < total {
        out["nextOffset"] = (skip + limit).into();
    }
    Ok(out)
}

fn is_locked(tx: &mut Tx, id: Id) -> bool {
    let mut at = Some(id);
    while let Some(id) = at {
        if tx.node(id).is_ok_and(|n| n.locked) {
            return true;
        }
        at = tx.scene.parent(tx.doc, id);
    }
    false
}

/// Put other characters in place of those found. Components come before their instances, so a
/// layer that only shows the text of its component follows it and gets no text of its own.
pub fn replace(tx: &mut Tx, args: Args, page: Id) -> Result<Value> {
    let finder = Finder::read(args)?;
    let with = args.text("with")?.replace("\r\n", "\n").replace('\r', "\n");
    let keep_case = args.get("keepCase").map_or(Ok(!finder.match_case), |v| flag(v, "keepCase"))?;
    let only = args.count("start")?.map(|at| at as u32);
    let layers = if args.get("ids").is_some() || args.get("id").is_some() {
        args.layers(tx)?
    } else {
        let within = scope(args, page, |id| ids::find(tx.doc, tx.scene, id))?;
        below((tx.doc, tx.scene), within)
    };
    // Ids of layers in instances change when their component does, their paths do not.
    let mut targets: Vec<(bool, String, Text)> = Vec::new();
    for id in layers {
        if let Some(text) = tx.node(id)?.text().filter(|t| !finder.spans(&t.characters).is_empty()) {
            targets.push((id.is_virtual(), ids::show(tx.scene, id), text.characters.clone()));
        }
    }
    targets.sort_by_key(|(inside, ..)| *inside);
    let (mut count, mut locked, mut changed) = (0, 0, Vec::new());
    for (_, name, was) in targets {
        let Ok(id) = ids::find(tx.doc, tx.scene, &name) else { continue };
        let spans: Vec<Span> = finder.spans(&was).into_iter().filter(|s| only.is_none_or(|at| s.0 == at)).collect();
        if is_locked(tx, id) {
            locked += spans.len();
            continue;
        }
        if !spans.is_empty() && tx.node(id)?.text().is_some_and(|t| t.characters == was) {
            put(tx, id, &spans, |old| if keep_case { in_case_of(old, &with) } else { with.clone() })?;
        }
        count += spans.len();
        if !spans.is_empty() {
            changed.push(name);
        }
    }
    let mut out = json!({"replaced": count, "ids": changed});
    if locked > 0 {
        out["locked"] = locked.into();
    }
    Ok(out)
}

fn put(tx: &mut Tx, id: Id, spans: &[Span], with: impl Fn(&str) -> String) -> Result<()> {
    tx.update(id, |n| {
        let old = n.text().map(|t| t.characters.clone()).unwrap_or_default();
        let named = *n.name == *old || *n.name == *super::text::title(&old);
        let Some(block) = n.extra_mut().text.as_mut().map(Arc::make_mut) else { return };
        // From the end, so the ones before stay where they were found.
        for span in spans.iter().rev() {
            words::replace(block, span.0, span.1, &with(slice(&old, *span)));
        }
        if named {
            let title = super::text::title(&block.characters);
            n.name = title.into();
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::session_for_tests as session;

    fn call(s: &mut crate::api::Session, name: &str, args: Value) -> Value {
        s.call(name, &args).unwrap_or_else(|e| panic!("{name} {args}: {e}"))
    }

    fn finder(needle: &str, match_case: bool, whole_word: bool) -> Finder {
        Finder { needle: needle.chars().map(|c| if match_case { c } else { lower(c) }).collect(), match_case, whole_word }
    }

    #[test]
    fn matches_do_not_overlap_and_count_as_browsers_do() {
        assert_eq!(finder("aa", false, false).spans("aAaa"), [(0, 2), (2, 4)]);
        assert_eq!(finder("가", false, false).spans("😀가나가"), [(2, 3), (4, 5)]);
        assert_eq!(finder("Pen", true, false).spans("pen Pen"), [(4, 7)]);
        assert_eq!(finder("pen", false, true).spans("pencil pen, pen_1 (PEN)"), [(7, 10), (19, 22)]);
        assert_eq!(finder("a.b", false, false).spans("axb a.b"), [(4, 7)], "never a pattern");
    }

    #[test]
    fn a_replacement_takes_the_case_of_what_it_replaces() {
        for (old, new) in [("pencil", "pen"), ("PENCIL", "PEN"), ("Pencil", "Pen"), ("penCil", "pen"), ("연필", "pen"), ("A", "Pen")] {
            assert_eq!(in_case_of(old, "pen"), new, "{old}");
        }
    }

    #[test]
    fn texts_are_replaced_with_their_styles() {
        let mut s = session();
        let id = call(&mut s, "create_node", json!({"type": "TEXT", "characters": "값 100원, 값 200원", "fontSize": 10, "styledRanges": [{"start": 2, "end": 5, "fontSize": 20}]}))["id"].clone();
        let found = call(&mut s, "find_text", json!({"find": "값"}));
        assert_eq!((&found["total"], &found["matches"][1]["start"]), (&json!(2), &json!(8)));
        assert_eq!(found["matches"][1]["excerpt"], json!(["값 100원, ", "값", " 200원"]));
        assert_eq!(call(&mut s, "replace_text", json!({"find": "값", "with": "가격"}))["replaced"], 2);
        let now = call(&mut s, "get_node", json!({"id": id}));
        assert_eq!((&now["characters"], &now["name"]), (&json!("가격 100원, 가격 200원"), &json!("가격 100원, 가격 200원")));
        assert_eq!(now["styledRanges"], json!([{"fontSize": 20, "start": 3, "end": 6}]));
        // One of them, and then none.
        assert_eq!(call(&mut s, "replace_text", json!({"id": id, "find": "원", "with": " won", "start": 15}))["replaced"], 1);
        assert_eq!(call(&mut s, "get_node", json!({"id": id}))["characters"], "가격 100원, 가격 200 won");
        assert_eq!(call(&mut s, "replace_text", json!({"find": "없음", "with": ""}))["replaced"], 0);
        assert!(s.call("replace_text", &json!({"find": "", "with": "a"})).is_err());
        call(&mut s, "undo", json!({}));
        assert_eq!(call(&mut s, "get_node", json!({"id": id}))["characters"], "가격 100원, 가격 200원");
    }

    #[test]
    fn instances_follow_their_component_and_keep_their_own_text() {
        let mut s = session();
        let main = call(&mut s, "create_node", json!({"type": "COMPONENT", "width": 100, "height": 40, "children": [{"type": "TEXT", "name": "Label", "characters": "go go"}]}))["id"].clone();
        let [plain, own] = [0, 1].map(|_| call(&mut s, "create_instance", json!({"component": main}))["id"].as_str().unwrap().to_owned());
        let inside = |s: &mut crate::api::Session, id: &str| call(s, "get_node", json!({"id": id, "depth": 1}))["children"][0].clone();
        let label = inside(&mut s, &own)["id"].clone();
        call(&mut s, "set_text", json!({"id": label, "text": "stop go"}));
        // The replacement holds what is looked for, which must not be replaced twice.
        let done = call(&mut s, "replace_text", json!({"find": "go", "with": "gogo"}));
        assert_eq!(done["replaced"], 5, "{done}");
        assert_eq!(inside(&mut s, &plain)["characters"], "gogo gogo");
        assert_eq!(inside(&mut s, &own)["characters"], "stop gogo");
        assert_eq!(call(&mut s, "get_node", json!({"id": plain}))["overrideCount"], Value::Null);
    }

    #[test]
    fn locked_layers_stay_and_names_are_found() {
        let mut s = session();
        call(&mut s, "create_node", json!({"type": "FRAME", "name": "Go box", "locked": true, "width": 100, "height": 40, "children": [{"type": "TEXT", "characters": "go"}]}));
        let done = call(&mut s, "replace_text", json!({"find": "go", "with": "x"}));
        assert_eq!((&done["replaced"], &done["locked"]), (&json!(0), &json!(1)));
        assert_eq!(call(&mut s, "find_text", json!({"find": "go"}))["total"], 1);
        let both = call(&mut s, "find_text", json!({"find": "go", "names": true, "in": "document", "limit": 1}));
        assert_eq!((&both["total"], &both["matches"][0]["field"], &both["nextOffset"]), (&json!(2), &json!("name"), &json!(1)));
    }
}
