//! Where an element is and how large: auto layout as flex and grid, everything else by its edges.

use super::markup::Css;
use crate::{api::sizing, node::*};
use kurbo::{Affine, Rect};

pub fn px(v: f64) -> String {
    let v = (v * 100.0).round() / 100.0;
    if v == 0.0 { "0".into() } else { format!("{v}px") }
}

pub fn percent(v: f64) -> String {
    format!("{}%", (v * 1e4).round() / 100.0 + 0.0)
}

/// The flow an element takes part in.
fn flow<'a>(node: &Node, parent: Option<&'a Node>) -> Option<&'a Stack> {
    parent.and_then(|p| p.stack.as_deref()).filter(|_| !node.item.absolute)
}

/// Place and size of a layer inside its parent. `at` leads from the layer to the parent.
pub fn layer(node: &Node, at: Affine, parent: Option<&Node>) -> Css {
    let mut out = Css::new();
    let kinds = [0, 1].map(|axis| sizing(node, parent, axis));
    let size = node.size.map(f64::from);
    if parent.is_none() || flow(node, parent).is_some() {
        if node.is_container() || node.kind == Kind::Instance {
            out.push(("position", "relative".into()));
        }
        lengths(&mut out, node, size, kinds, flow(node, parent));
        if let Some(stack) = flow(node, parent) {
            in_flow(&mut out, node, kinds, stack);
        }
        turned(&mut out, at, false);
    } else {
        let is_turned = !is_upright(at);
        free(&mut out, node, at, size, parent, |axis| (is_turned || kinds[axis] == "HUG").then_some(kinds[axis]));
        turned(&mut out, at, true);
    }
    limits(&mut out, node);
    out
}

/// Place of something with fixed proportions: a picture that covers `area` of the parent, while
/// the layer it shows covers `own`.
pub fn picture(node: &Node, area: Rect, own: Rect, parent: Option<&Node>) -> Css {
    let mut out = Css::new();
    let size = [area.width(), area.height()];
    if parent.is_some() && flow(node, parent).is_none() {
        let at = Affine::translate(area.origin().to_vec2());
        // shortcut: a picture between two edges keeps its size, until pictures can stretch.
        let held = Node { constraints: node.constraints.map(|c| if c == Constraint::Stretch { Constraint::Min } else { c }), ..node.clone() };
        free(&mut out, &held, at, size, parent, |_| None);
        return out;
    }
    out.push(("width", px(size[0])));
    out.push(("height", px(size[1])));
    if let Some(stack) = flow(node, parent) {
        out.push(("flex-shrink", "0".into()));
        cell(&mut out, node, stack);
    }
    // What reaches out of the layer takes no room.
    let beside = [own.y0 - area.y0, area.x1 - own.x1, area.y1 - own.y1, own.x0 - area.x0];
    if beside.iter().any(|v| v.abs() > 0.005) {
        out.push(("margin", beside.map(|v| px(-v)).join(" ")));
    }
    out
}

fn is_upright(at: Affine) -> bool {
    let [a, b, c, d, ..] = at.as_coeffs();
    (a - 1.0).abs() < 1e-4 && b.abs() < 1e-4 && c.abs() < 1e-4 && (d - 1.0).abs() < 1e-4
}

fn turned(out: &mut Css, at: Affine, from_corner: bool) {
    if is_upright(at) {
        return;
    }
    let [a, b, c, d, ..] = at.as_coeffs();
    let round = |v: f64| (v * 1e5).round() / 1e5 + 0.0;
    let is_turn = (a - d).abs() < 1e-4 && (b + c).abs() < 1e-4;
    let angle = (b.atan2(a).to_degrees() * 100.0).round() / 100.0;
    let how = if is_turn { format!("rotate({angle}deg)") } else { format!("matrix({}, {}, {}, {}, 0, 0)", round(a), round(b), round(c), round(d)) };
    out.push(("transform", how));
    if from_corner {
        out.push(("transform-origin", "0 0".into()));
    }
}

/// Keep to the edges of the parent as the constraints say. `kept` gives the sizing of an axis
/// that cannot follow the parent.
fn free(out: &mut Css, node: &Node, at: Affine, size: [f64; 2], parent: Option<&Node>, kept: impl Fn(usize) -> Option<&'static str>) {
    out.push(("position", "absolute".into()));
    let [.., x, y] = at.as_coeffs();
    let start = [x, y];
    let room = parent.filter(|p| !matches!(p.kind, Kind::Page | Kind::Group)).map(|p| p.size.map(f64::from));
    for (axis, [near, far, length]) in [["left", "right", "width"], ["top", "bottom", "height"]].into_iter().enumerate() {
        let (from, long) = (start[axis], size[axis]);
        let kept = kept(axis);
        let rule = if room.is_none() || kept == Some("FIXED") { Constraint::Min } else { node.constraints[axis] };
        let total = room.map_or(0.0, |r| r[axis]);
        match rule {
            Constraint::Max => out.push((far, px(total - from - long))),
            Constraint::Center if kept.is_none() => out.push((near, format!("calc(50% + {})", px(from - total / 2.0)))),
            Constraint::Stretch if kept.is_none() => {
                out.extend([(near, px(from)), (far, px(total - from - long))]);
                continue;
            }
            Constraint::Scale if total > 0.0 && kept.is_none() => {
                out.extend([(near, percent(from / total)), (length, percent(long / total))]);
                continue;
            }
            _ => out.push((near, px(from))),
        }
        match kept {
            Some("HUG") if node.kind == Kind::Text => {}
            Some("HUG") => out.push((length, "max-content".into())),
            _ => out.push((length, px(long))),
        }
    }
}

fn lengths(out: &mut Css, node: &Node, size: [f64; 2], kinds: [&str; 2], flow: Option<&Stack>) {
    let by_ratio = node.item.aspect.is_some() && kinds.contains(&"FILL");
    for (axis, key) in ["width", "height"].into_iter().enumerate() {
        if kinds[axis] == "FIXED" && !by_ratio {
            out.push((key, px(size[axis])));
        } else if kinds[axis] == "HUG" && axis == 0 && flow.is_none() {
            out.push((key, "max-content".into()));
        }
    }
}

fn limits(out: &mut Css, node: &Node) {
    let named = [("min-width", node.item.min[0]), ("min-height", node.item.min[1]), ("max-width", node.item.max[0]), ("max-height", node.item.max[1])];
    out.extend(named.into_iter().filter_map(|(key, v)| Some((key, px(v?.into())))));
    if let Some([w, h]) = node.item.aspect {
        out.push(("aspect-ratio", format!("{w} / {h}")));
    }
}

fn in_flow(out: &mut Css, node: &Node, kinds: [&str; 2], stack: &Stack) {
    if stack.axis != Axis::Grid {
        let along = usize::from(stack.axis == Axis::Vertical);
        if kinds[along] == "FILL" {
            out.push(("flex", "1 1 0".into()));
            // Without it, long words would keep an element from getting its share.
            let min = if along == 0 { "min-width" } else { "min-height" };
            if node.item.min[along].is_none() {
                out.push((min, "0".into()));
            }
        } else {
            out.push(("flex-shrink", "0".into()));
        }
    }
    cell(out, node, stack);
}

fn cell(out: &mut Css, node: &Node, stack: &Stack) {
    if stack.axis != Axis::Grid {
        let own = match node.item.align {
            SelfAlign::Auto => return,
            SelfAlign::Min => "flex-start",
            SelfAlign::Center => "center",
            SelfAlign::Max => "flex-end",
            SelfAlign::Stretch => "stretch",
            SelfAlign::Baseline => "baseline",
        };
        out.push(("align-self", own.into()));
        return;
    }
    let (Some(cell), Some(grid)) = (node.item.cell, &stack.grid) else { return };
    let line = |tracks: &[Track], id, span: u32| {
        let at = tracks.iter().position(|t| t.id == id)? + 1;
        Some(if span > 1 { format!("{at} / span {span}") } else { at.to_string() })
    };
    out.extend(line(&grid.columns, cell.column, cell.column_span).map(|v| ("grid-column", v)));
    out.extend(line(&grid.rows, cell.row, cell.row_span).map(|v| ("grid-row", v)));
    let fills = [node.item.grow > 0.0, node.item.align == SelfAlign::Stretch];
    for (axis, key) in ["justify-self", "align-self"].into_iter().enumerate() {
        let to = match cell.align[axis] {
            GridAlign::Auto if fills[axis] => "stretch",
            GridAlign::Auto | GridAlign::Min => "start",
            GridAlign::Center => "center",
            GridAlign::Max => "end",
        };
        out.push((key, to.into()));
    }
}

/// How a layer with auto layout places what is inside.
pub fn container(out: &mut Css, stack: &Stack) {
    if let (Axis::Grid, Some(grid)) = (stack.axis, &stack.grid) {
        let tracks = |list: &[Track]| {
            let size = |t: &Track| match t.max {
                (TrackKind::Flex, v) => format!("minmax(0, {}fr)", if v > 0.0 { v } else { 1.0 }),
                (TrackKind::Fixed, v) => px(v.into()),
                (TrackKind::Hug, _) => "max-content".into(),
            };
            list.iter().map(size).collect::<Vec<_>>().join(" ")
        };
        out.push(("display", "grid".into()));
        out.push(("grid-template-columns", tracks(&grid.columns)));
        if !grid.rows.is_empty() {
            out.push(("grid-template-rows", tracks(&grid.rows)));
        }
        out.push(("gap", format!("{} {}", px(grid.row_gap.into()), px(grid.column_gap.into()))));
    } else {
        out.push(("display", "flex".into()));
        if stack.axis == Axis::Vertical {
            out.push(("flex-direction", "column".into()));
        }
        let main = match stack.justify {
            Justify::Min => None,
            Justify::Center => Some("center"),
            Justify::Max => Some("flex-end"),
            Justify::Between | Justify::BetweenCss => Some("space-between"),
            Justify::Around => Some("space-around"),
            Justify::EvenlyCss => Some("space-evenly"),
        };
        out.extend(main.map(|v| ("justify-content", v.to_owned())));
        let cross = match stack.align {
            Align::Min => "flex-start",
            Align::Center => "center",
            Align::Max => "flex-end",
            Align::Baseline => "baseline",
        };
        out.push(("align-items", cross.into()));
        let gap = if is_spread(stack) { 0.0 } else { stack.gap.max(0.0) };
        let lines = stack.counter_gap.unwrap_or(stack.gap).max(0.0);
        if stack.wrap {
            out.push(("flex-wrap", "wrap".into()));
            out.push(("align-content", if stack.lines_between { "space-between" } else { cross }.into()));
            let [row, column] = if stack.axis == Axis::Vertical { [gap, lines] } else { [lines, gap] };
            out.push(("gap", format!("{} {}", px(row.into()), px(column.into()))));
        } else if gap > 0.0 {
            out.push(("gap", px(gap.into())));
        }
    }
    if stack.padding.iter().any(|v| *v != 0.0) {
        let [t, r, b, l] = stack.padding.map(|v| px(v.into()));
        out.push(("padding", if t == b && l == r { if t == l { t } else { format!("{t} {r}") } } else { [t, r, b, l].join(" ") }));
    }
}

fn is_spread(stack: &Stack) -> bool {
    !matches!(stack.justify, Justify::Min | Justify::Center | Justify::Max)
}

/// CSS has no gap below zero, so layers that overlap get margins, and the first may be on top.
pub fn overlap(out: &mut Css, stack: &Stack, index: usize, count: usize) {
    if stack.axis != Axis::Grid && !is_spread(stack) && stack.gap < 0.0 && index > 0 {
        out.push((if stack.axis == Axis::Vertical { "margin-top" } else { "margin-left" }, px(stack.gap.into())));
    }
    if stack.reverse_z {
        out.push(("z-index", (count - index).to_string()));
    }
}
