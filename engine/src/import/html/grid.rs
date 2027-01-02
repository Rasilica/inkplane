//! Grid tracks, and the cell every child goes to.

use super::Page;
use super::look::{self, get};
use super::value::{call, commas, px, words};
use serde_json::{Value, json};
use std::collections::HashSet;

/// Rows a grid may have.
const MOST_ROWS: usize = 100;

/// Counted in columns, then rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub at: [usize; 2],
    pub span: [usize; 2],
}

/// The sizes in `grid-template-columns` or `-rows`. `full` is the room there is, `items` how many children.
pub fn tracks(page: &Page, node: usize, key: &str, full: Option<f32>, gap: f32, items: usize) -> Vec<Value> {
    let style = &page.styles[node];
    let u = look::units(style, page.viewport, full);
    let mut out = Vec::new();
    for part in words(get(style, key)) {
        let (times, track) = match call(part) {
            Some(("repeat", a)) => match commas(a)[..] {
                [count, track] => {
                    let fit = || {
                        let least = call(track).and_then(|c| px(commas(c.1).first()?, u)).or_else(|| px(track, u)).unwrap_or(200.0).max(1.0);
                        let n = full.map_or(1.0, |w| ((w + gap) / (least + gap)).floor()).max(1.0) as usize;
                        if count == "auto-fit" { n.min(items.max(1)) } else { n }
                    };
                    (count.parse().unwrap_or_else(|_| fit()), track)
                }
                _ => (1, "1fr"),
            },
            _ => (1, part),
        };
        for track in words(track) {
            let made = match px(track, u) {
                Some(n) => json!(n.max(0.0)),
                None => match call(track) {
                    Some(("minmax", a)) => commas(a).last().map_or(json!("FLEX"), |most| px(most, u).map_or_else(|| json!(share(most)), |n| json!(n.max(0.0)))),
                    _ => json!(share(track)),
                },
            };
            out.extend(std::iter::repeat_n(made, times.clamp(1, 100)));
        }
    }
    out.truncate(100);
    out
}

/// A track that takes part of what is left, or as much as is in it.
fn share(track: &str) -> &str {
    match track.trim() {
        "1fr" => "FLEX",
        parts if parts.strip_suffix("fr").is_some_and(|n| n.parse::<f32>().is_ok()) => parts,
        _ => "HUG",
    }
}

/// How wide each track gets, where that does not depend on what is in it.
pub fn widths(tracks: &[Value], full: Option<f32>, gap: f32) -> Vec<Option<f32>> {
    let parts = |t: &Value| match t.as_str() {
        Some("FLEX") => 1.0,
        Some(s) => s.strip_suffix("fr").and_then(|n| n.parse::<f32>().ok()).unwrap_or(0.0),
        None => 0.0,
    };
    let fixed = |t: &Value| t.as_f64().map(|n| n as f32);
    let all: f32 = tracks.iter().map(parts).sum();
    let known = tracks.iter().all(|t| fixed(t).is_some() || parts(t) > 0.0);
    let free = full.filter(|_| known).map(|w| (w - gap * (tracks.len() as f32 - 1.0) - tracks.iter().filter_map(fixed).sum::<f32>()).max(0.0));
    tracks.iter().map(|t| fixed(t).or_else(|| Some(free? * parts(t) / all.max(f32::MIN_POSITIVE)))).collect()
}

/// A line of the grid, or how many tracks from it.
#[derive(Clone, Copy)]
enum Edge {
    Auto,
    Line(usize),
    Span(usize),
}

fn edge(value: &str, count: usize) -> Edge {
    let value = value.trim();
    if let Some(n) = value.strip_prefix("span") {
        return Edge::Span(n.trim().parse().unwrap_or(1).clamp(1, 100));
    }
    match value.parse::<i64>() {
        Ok(n) if n > 0 => Edge::Line((n as usize - 1).min(MOST_ROWS)),
        Ok(n) if n < 0 => Edge::Line((count as i64 + 1 + n).max(0) as usize),
        _ => Edge::Auto,
    }
}

fn range(start: Edge, end: Edge) -> (Option<usize>, usize) {
    match (start, end) {
        (Edge::Line(a), Edge::Line(b)) => (Some(a.min(b)), a.abs_diff(b).max(1)),
        (Edge::Line(a), Edge::Span(n)) => (Some(a), n),
        (Edge::Line(a), Edge::Auto) => (Some(a), 1),
        (Edge::Span(n), Edge::Line(b)) => (Some(b.saturating_sub(n)), n),
        (Edge::Auto, Edge::Line(b)) => (Some(b.saturating_sub(1)), 1),
        (Edge::Span(n), _) | (Edge::Auto, Edge::Span(n)) => (None, n),
        _ => (None, 1),
    }
}

/// The cell of a name in `grid-template-areas`.
fn area(areas: &str, name: &str) -> Option<Cell> {
    let rows: Vec<Vec<&str>> = areas.split(['"', '\'']).skip(1).step_by(2).map(|r| r.split_whitespace().collect()).collect();
    let found = || rows.iter().enumerate().flat_map(|(y, r)| r.iter().enumerate().filter(|c| *c.1 == name).map(move |c| [c.0, y]));
    let first = found().next()?;
    let last = found().last()?;
    Some(Cell { at: first, span: [last[0].saturating_sub(first[0]) + 1, last[1] - first[1] + 1] })
}

/// Columns that `grid-template-areas` has.
pub fn named_columns(areas: &str) -> usize {
    areas.split(['"', '\'']).nth(1).map_or(0, |r| r.split_whitespace().count())
}

/// Every child in the first free cell, unless it says where it goes.
pub fn cells(page: &Page, node: usize, kids: &[usize], columns: usize) -> Vec<Cell> {
    let areas = get(&page.styles[node], "grid-template-areas").to_owned();
    let wanted = |kid: usize| {
        let style = &page.styles[kid];
        if let Some(cell) = area(&areas, get(style, "grid-area")) {
            return ([Some(cell.at[0]), Some(cell.at[1])], cell.span);
        }
        let (x, w) = range(edge(get(style, "grid-column-start"), columns), edge(get(style, "grid-column-end"), columns));
        let (y, h) = range(edge(get(style, "grid-row-start"), MOST_ROWS), edge(get(style, "grid-row-end"), MOST_ROWS));
        let w = w.min(columns);
        ([x.map(|x| x.min(columns - w)), y], [w, h])
    };
    let mut taken: HashSet<[usize; 2]> = HashSet::new();
    let over = |at: [usize; 2], span: [usize; 2]| (0..span[0] * span[1]).map(move |i| [at[0] + i % span[0], at[1] + i / span[0]]);
    let wants: Vec<_> = kids.iter().map(|&k| wanted(k)).collect();
    for (at, span) in &wants {
        if let [Some(x), Some(y)] = *at {
            taken.extend(over([x, y], *span));
        }
    }
    let mut next = 0;
    wants.into_iter().map(|(at, span)| {
        let at = match at {
            [Some(x), Some(y)] => return Cell { at: [x, y], span },
            [None, Some(y)] => (0..=columns - span[0]).map(|x| [x, y]).find(|at| !over(*at, span).any(|c| taken.contains(&c))).unwrap_or([0, y]),
            [x, None] => loop {
                let at = [next % columns, next / columns];
                let fits = at[0] + span[0] <= columns && x.is_none_or(|x| x == at[0]) && !over(at, span).any(|c| taken.contains(&c));
                if fits || at[1] >= MOST_ROWS {
                    break at;
                }
                next += 1;
            },
        };
        taken.extend(over(at, span));
        Cell { at, span }
    }).collect()
}

/// Where a child is in its cell on an axis, unless it fills it.
pub fn in_cell(page: &Page, node: usize, axis: usize) -> Option<&'static str> {
    let above = page.dom.nodes[node].parent.map(|p| &page.styles[p]);
    let (own, all) = if axis == 0 { ("justify-self", "justify-items") } else { ("align-self", "align-items") };
    let value = Some(get(&page.styles[node], own)).filter(|v| !matches!(*v, "" | "auto")).or_else(|| above.map(|a| get(a, all)))?;
    match value {
        "center" => Some("CENTER"),
        "start" | "flex-start" | "left" => Some("MIN"),
        "end" | "flex-end" | "right" => Some("MAX"),
        _ => None,
    }
}

/// Where the main axis puts its children.
pub fn justify(value: &str) -> &'static str {
    match value {
        "center" => "CENTER",
        "flex-end" | "end" | "right" => "MAX",
        "space-between" => "SPACE_BETWEEN",
        "space-evenly" => "SPACE_EVENLY",
        "space-around" => "SPACE_AROUND",
        _ => "MIN",
    }
}
