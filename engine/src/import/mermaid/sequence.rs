//! Sequence diagrams: a column for each participant, a row for each message.

use super::super::{diagram::*, drawing::Drawing};
use super::plain;
use serde_json::{Value, json};

const COLUMN: f64 = 180.0;
const ROW: f64 = 48.0;
/// Longer marks first.
const ARROWS: [&str; 10] = ["<<-->>", "<<->>", "-->>", "->>", "-->", "->", "--x", "-x", "--)", "-)"];

#[derive(Default)]
struct Sheet {
    people: Vec<(String, String, bool)>,
    layers: Vec<Value>,
    y: f64,
    active: Vec<(usize, f64)>,
    blocks: Vec<(String, f64)>,
    number: Option<u32>,
    /// Where each column is; a plain grid until the widths of the messages are known.
    xs: Vec<f64>,
    /// Room that the words between two columns take.
    needs: Vec<(usize, usize, f64)>,
}

impl Sheet {
    fn who(&mut self, id: &str) -> usize {
        let id = id.trim();
        self.people.iter().position(|p| p.0 == id).unwrap_or_else(|| {
            self.people.push((id.into(), id.into(), false));
            self.people.len() - 1
        })
    }

    fn x(&self, who: usize) -> f64 {
        self.xs.get(who).copied().unwrap_or(who as f64 * COLUMN)
    }

    fn right(&self) -> f64 {
        self.x(self.people.len().saturating_sub(1))
    }

    fn end_active(&mut self, who: usize) {
        if let Some(at) = self.active.iter().rposition(|a| a.0 == who) {
            let (_, from) = self.active.remove(at);
            let x = self.x(who) - 5.0;
            // Behind the arrows that lead to it.
            self.layers.insert(0, boxed("RECTANGLE", x, from, 10.0, (self.y - from).max(12.0), "#E2E8F0", LINE));
        }
    }

    fn message(&mut self, line: &str) -> bool {
        let Some((head, words)) = line.split_once(':') else { return false };
        let found = ARROWS.iter().filter_map(|a| Some((head.find(a)?, *a))).min_by_key(|f| (f.0, usize::MAX - f.1.len()));
        let Some((at, arrow)) = found else { return false };
        let mut to = head[at + arrow.len()..].trim();
        let turn = to.chars().next().filter(|c| matches!(c, '+' | '-'));
        to = to.trim_start_matches(['+', '-']);
        let (from, to) = (self.who(&head[..at]), self.who(to));
        let mut words = plain(words);
        if let Some(n) = self.number {
            words = format!("{n}. {words}");
            self.number = Some(n.saturating_add(1));
        }
        self.y += ROW + height_of(&words, FONT) - FONT;
        let room = width_of(&words, FONT) + if from == to { 72.0 } else { 40.0 };
        let (low, high) = if from == to { (from, from + 1) } else { (from.min(to), from.max(to)) };
        self.needs.push((low, high, room));
        let (a, b, y) = (self.x(from), self.x(to), self.y);
        let points = if from == to { vec![(a, y - 16.0), (a + 40.0, y - 16.0), (a + 40.0, y), (a, y)] } else { vec![(a, y), (b, y)] };
        let end = if arrow.ends_with(">>") { FILLED } else if arrow.ends_with(')') { OPEN } else { "NONE" };
        let heads = [if arrow.starts_with("<<") { FILLED } else { "NONE" }, end];
        let name = format!("{} → {}", self.people[from].1, self.people[to].1);
        let mut layer = line_of(&points, heads, &name, arrow.contains("--"));
        if arrow.ends_with('x') {
            self.layers.push(path("M0 0L8 8M8 0L0 8".into(), b - 4.0, y - 4.0, "none", LINE));
        }
        layer["strokeWeight"] = json!(1.5);
        self.layers.push(layer);
        let middle = if from == to { a + 50.0 + width_of(&words, FONT) / 2.0 } else { (a + b) / 2.0 };
        self.layers.push(label(&words, (middle, y - height_of(&words, FONT) / 2.0 - 4.0)));
        match turn {
            Some('+') => self.active.push((to, y)),
            Some(_) => self.end_active(from),
            None => {}
        }
        true
    }

    fn note(&mut self, rest: &str) -> bool {
        let Some((place, words)) = rest.split_once(':') else { return false };
        let words = plain(words);
        let lower = place.to_ascii_lowercase();
        let Some((side, names)) = ["left of ", "right of ", "over "].iter().find_map(|s| lower.starts_with(s).then(|| (*s, &place[s.len()..]))) else {
            return false;
        };
        let columns: Vec<_> = names.split(',').map(|n| self.who(n)).collect();
        let columns: Vec<_> = columns.into_iter().map(|c| self.x(c)).collect();
        let (first, last) = (columns[0], columns[columns.len() - 1]);
        let wide = (width_of(&words, FONT) + 24.0).max((last - first).abs() + 60.0);
        let center = match side {
            "left of " => first - wide / 2.0 - 12.0,
            "right of " => first + wide / 2.0 + 12.0,
            _ => (first + last) / 2.0,
        };
        let high = height_of(&words, FONT) + 14.0;
        self.y += 14.0;
        let paper = boxed("RECTANGLE", center - wide / 2.0, self.y, wide, high, "#FEF9C3", "#CBD5E1");
        self.layers.push(group("Note", vec![paper, label(&words, (center, self.y + high / 2.0))]));
        self.y += high;
        true
    }

    fn block_end(&mut self) {
        let Some((title, from)) = self.blocks.pop() else { return };
        self.y += 16.0;
        let inset = self.blocks.len() as f64 * 8.0;
        let wide = self.right() + 160.0 - 2.0 * inset;
        let frame = boxed("RECTANGLE", -80.0 + inset, from, wide, self.y - from, "none", "#CBD5E1");
        self.layers.push(group(&title, vec![frame, heading(&title, -80.0 + inset, from)]));
    }

    fn statement(&mut self, line: &str, out: &mut Drawing) {
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        match word {
            "participant" | "actor" => {
                let (id, name) = rest.split_once(" as ").unwrap_or((rest, rest));
                let at = self.who(id);
                (self.people[at].1, self.people[at].2) = (plain(name), word == "actor");
            }
            "activate" => {
                let who = self.who(rest);
                self.active.push((who, self.y));
            }
            "deactivate" => {
                let who = self.who(rest);
                self.end_active(who);
            }
            "autonumber" => self.number = Some(rest.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(1)),
            "loop" | "alt" | "opt" | "par" | "critical" | "break" | "rect" if self.blocks.len() < 64 => {
                self.y += 24.0;
                let title = if word == "rect" { "rect".to_owned() } else { format!("{word} {rest}") };
                self.blocks.push((title, self.y));
                self.y += 8.0;
            }
            "else" | "and" | "option" => {
                self.y += 24.0;
                let (right, inset) = (self.right() + 80.0, self.blocks.len().saturating_sub(1) as f64 * 8.0);
                let mut rule = line_of(&[(-80.0 + inset, self.y), (right - inset, self.y)], PLAIN, word, true);
                rule["strokes"] = json!("#CBD5E1");
                self.layers.push(rule);
                self.layers.push(heading(&format!("{word} {rest}"), -80.0 + inset, self.y));
                self.y += 12.0;
            }
            "end" => self.block_end(),
            "Note" | "note" if self.note(rest) => {}
            "accTitle" | "accTitle:" | "accDescr" | "accDescr:" | "title" | "title:" => {}
            _ => {
                if !self.message(line) {
                    out.skip("statement that cannot be read");
                }
            }
        }
    }
}

/// The words at the top left of a block, over the lifelines.
fn heading(words: &str, x: f64, y: f64) -> Value {
    let wide = width_of(words, 12.0) + 12.0;
    let mut layer = text(words, (x + 8.0 + wide / 2.0, y + 13.0), wide, 12.0);
    layer["textAlignHorizontal"] = json!("LEFT");
    group(words, vec![boxed("RECTANGLE", x + 4.0, y + 4.0, wide, 18.0, "#FFFFFF", "none"), layer])
}

fn line_of(points: &[Point], heads: Heads, name: &str, dashed: bool) -> Value {
    let mut layer = line(points, heads, false, name);
    if dashed {
        layer["dashPattern"] = json!([4, 4]);
    }
    layer
}

/// Columns far enough apart for the names and for the words between them.
fn columns(people: &[(String, String, bool)], needs: &[(usize, usize, f64)]) -> Vec<f64> {
    let count = needs.iter().map(|n| n.1 + 1).max().unwrap_or(0).max(people.len());
    let name = |i: usize| people.get(i).map_or(0.0, |p| width_of(&p.1, FONT) + 24.0).max(100.0);
    let mut ending = vec![Vec::new(); count];
    for &(low, high, room) in needs {
        ending[high].push((low, room));
    }
    let mut xs: Vec<f64> = Vec::with_capacity(count);
    for (at, ends) in ending.iter().enumerate() {
        let beside = at.checked_sub(1).map_or(0.0, |b| xs[b] + ((name(b) + name(at)) / 2.0 + 24.0).max(COLUMN));
        xs.push(ends.iter().map(|&(low, room)| xs[low] + room).fold(beside, f64::max));
    }
    xs
}

/// A participant at the top of its lifeline: a box, or a stick figure with the name below.
fn head(x: f64, name: &str, actor: bool) -> Value {
    if !actor {
        let wide = (width_of(name, FONT) + 24.0).max(100.0);
        let paper = boxed("RECTANGLE", x - wide / 2.0, -20.0, wide, 40.0, "#FFFFFF", LINE);
        return group(name, vec![paper, label(name, (x, 0.0))]);
    }
    let face = boxed("ELLIPSE", x - 7.0, -44.0, 14.0, 14.0, "#FFFFFF", LINE);
    let body = path("M12 0L12 14M0 4L24 4M12 14L2 26M12 14L22 26".into(), x - 12.0, -30.0, "none", LINE);
    group(name, vec![face, body, label(name, (x, 8.0))])
}

fn run(lines: &[String], xs: Vec<f64>, out: &mut Drawing) -> Result<Sheet, String> {
    let mut sheet = Sheet { y: 24.0, xs, ..Sheet::default() };
    for line in lines {
        sheet.statement(line, out);
        if sheet.people.len() > 200 {
            return Err("the diagram has too many participants".into());
        }
    }
    while !sheet.blocks.is_empty() {
        sheet.block_end();
    }
    while let Some(&(who, _)) = sheet.active.last() {
        sheet.end_active(who);
    }
    Ok(sheet)
}

pub fn read(lines: &[String], out: &mut Drawing) -> Result<Vec<Value>, String> {
    // Read once to learn the widths, then again with the columns in place.
    let first = run(lines, Vec::new(), &mut Drawing::default())?;
    let sheet = run(lines, columns(&first.people, &first.needs), out)?;
    let bottom = sheet.y + 32.0;
    let mut layers = Vec::new();
    for (at, (_, name, actor)) in sheet.people.iter().enumerate() {
        let x = sheet.x(at);
        layers.push(line_of(&[(x, 20.0), (x, bottom)], PLAIN, "Lifeline", true));
        layers.push(head(x, name, *actor));
    }
    layers.extend(sheet.layers);
    Ok(layers)
}
