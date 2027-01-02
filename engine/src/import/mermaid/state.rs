//! State diagrams, drawn by the flowchart layout.

use super::super::{drawing::Drawing};
use super::{flow::Chart, parse::Link, plain};
use serde_json::Value;

impl Chart {
    /// A state by the name a statement uses; `[*]` is the start or end of the group around it.
    fn state(&mut self, name: &str, source: bool) -> usize {
        let name = name.trim().split(":::").next().unwrap_or_default();
        if name != "[*]" {
            let known = self.ids.contains_key(name);
            let at = self.node(name);
            if !known {
                self.nodes[at].shape = "rounded".into();
            }
            return at;
        }
        let group = self.open.last().copied().unwrap_or(0);
        let kind = if source { "start" } else { "end" };
        let at = self.node(&format!("[*]{kind}{group}"));
        (self.nodes[at].label, self.nodes[at].shape) = (String::new(), kind.into());
        at
    }

    fn join(&mut self, from: usize, to: usize, words: &str, dashed: bool, head: char) {
        if self.links.len() < 4_000 {
            let link = Link { label: plain(words), heads: [' ', head], dashed, length: 1, ..Link::default() };
            self.links.push((from, to, link, String::new()));
        }
    }

    fn note(&mut self, of: &str, words: &str) {
        let target = self.state(of, true);
        let at = self.node(&format!("note {}", self.nodes.len()));
        (self.nodes[at].label, self.nodes[at].shape) = (plain(words), "note".into());
        self.join(target, at, "", true, ' ');
    }

    /// `state …`: a description, a special shape or the start of a composite state.
    fn declare(&mut self, rest: &str) -> Result<(), String> {
        let (rest, opens) = match rest.strip_suffix('{') {
            Some(before) => (before.trim(), true),
            None => (rest, false),
        };
        let (rest, shape) = match rest.split_once("<<") {
            Some((id, kind)) => (id.trim(), Some(if kind.starts_with("choice") { "choice" } else { "bar" })),
            None => (rest, None),
        };
        let (words, id) = match rest.strip_prefix('"').and_then(|r| r.split_once("\" as ")) {
            Some((words, id)) => (Some(plain(words)), id.trim()),
            None => (None, rest),
        };
        if opens {
            let known = self.ids.get(id).map(|at| self.nodes[*at].label.clone());
            let title = words.or(known).unwrap_or_else(|| id.to_owned());
            return self.subgraph(&format!("{id}[{title}]"));
        }
        let at = self.state(id, true);
        if let Some(words) = words {
            self.nodes[at].label = words;
        }
        if let Some(shape) = shape {
            (self.nodes[at].shape, self.nodes[at].label) = (shape.into(), String::new());
        }
        Ok(())
    }

    fn state_line(&mut self, line: &str, out: &mut Drawing) -> Result<(), String> {
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        if let Some((from, to)) = line.split_once("-->") {
            let (to, words) = match to.split_once(" :").or_else(|| to.split_once(':').filter(|p| !p.1.starts_with(':'))) {
                Some((to, words)) => (to, words),
                None => (to, ""),
            };
            let (from, to) = (self.state(from, true), self.state(to, false));
            self.join(from, to, words, false, '>');
            return Ok(());
        }
        match word {
            "state" => self.declare(rest)?,
            "}" => drop(self.open.pop()),
            "direction" => {
                let group = self.open.last().copied().unwrap_or(0);
                self.groups[group].1 = rest.to_owned();
            }
            "--" => out.skip("concurrency divider"),
            "classDef" | "class" | "style" | "click" | "hide" | "scale" | "accTitle" | "accTitle:" | "accDescr" | "accDescr:" => {}
            _ => match line.split_once(':') {
                Some((id, words)) if !id.trim().contains(' ') => {
                    let at = self.state(id, true);
                    self.nodes[at].label = plain(words);
                }
                None if !line.contains(' ') => drop(self.state(line, true)),
                _ => out.skip("statement that cannot be read"),
            },
        }
        Ok(())
    }
}

pub fn read(lines: &[String], out: &mut Drawing) -> Result<Vec<Value>, String> {
    let mut chart = Chart { groups: vec![(0, "TB".to_owned())], ..Chart::default() };
    // The state and words of a note that goes on to “end note”.
    let mut note: Option<(String, Vec<&str>)> = None;
    for line in lines {
        if let Some((of, words)) = &mut note {
            if line == "end note" {
                chart.note(of, &words.join("\n"));
                note = None;
            } else {
                words.push(line);
            }
        } else if let Some(rest) = line.strip_prefix("note ") {
            let (place, words) = rest.split_once(':').map_or((rest, None), |(p, w)| (p, Some(w)));
            match (place.split_once(" of "), words) {
                (Some((_, of)), Some(words)) => chart.note(of.trim(), words),
                (Some((_, of)), None) => note = Some((of.trim().to_owned(), Vec::new())),
                _ => out.skip("floating note"),
            }
        } else {
            chart.state_line(line, out)?;
        }
        if chart.nodes.len() > 2_000 {
            return Err("the diagram has too many nodes".into());
        }
    }
    let direction = chart.groups[0].1.clone();
    Ok(chart.finish(&direction))
}
