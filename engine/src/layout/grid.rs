//! Grid auto layout: fixed, flexible and content-sized tracks with spans.

use super::{Tree, flow::insets, limit, stretches};
use crate::node::{Grid, GridAlign, Stack, Track, TrackKind};

struct Placed {
    item: usize,
    /// First track and number of tracks: columns, then rows.
    at: [usize; 2],
    span: [usize; 2],
    align: [GridAlign; 2],
}

impl Tree<'_> {
    pub(super) fn grid(&mut self, i: usize, stack: &Stack, grid: &Grid, want: [Option<f32>; 2]) -> [f32; 2] {
        let node = self.items[i].node.clone();
        let stored = self.items[i].size;
        let [top, right, bottom, left] = insets(&node, stack);
        let pads = [left + right, top + bottom];
        let gaps = [grid.column_gap, grid.row_gap];
        let limit = |axis: usize, value: f32| limit(&node, axis, value);
        let hugs = [stack.hug_primary, stack.hug_counter];
        let known = |axis: usize| want[axis].or_else(|| (!hugs[axis]).then(|| limit(axis, stored[axis])));
        let children = self.flowing(i);
        let placed = self.assign(&children, grid);
        let rows = placed.iter().map(|c| c.at[1] + c.span[1]).max().unwrap_or(0).max(grid.rows.len());
        let mut size = [0.0; 2];
        let mut tracks: [Vec<f32>; 2] = Default::default();
        // Column widths come first because heights of texts depend on them.
        for axis in 0..2 {
            let specs = if axis == 0 { &grid.columns } else { &grid.rows };
            let count = if axis == 0 { specs.len().max(1) } else { rows.max(1) };
            for cell in &placed {
                let mut inside = [None, None];
                if axis == 1 && fills(&self.items[cell.item].node, cell, 0) {
                    inside[0] = Some(span(&tracks[0], gaps[0], cell.at[0], cell.span[0]));
                }
                self.arrange(cell.item, inside);
            }
            let room = known(axis).map(|v| (v - pads[axis]).max(0.0));
            tracks[axis] = self.sizes(&placed, specs, count, axis, gaps[axis], room);
            let used = span(&tracks[axis], gaps[axis], 0, count);
            size[axis] = known(axis).unwrap_or_else(|| limit(axis, used + pads[axis]));
        }
        for cell in &placed {
            let node = self.items[cell.item].node.clone();
            let mut at = [left, top];
            let mut want = [None, None];
            let area = [0, 1].map(|a| span(&tracks[a], gaps[a], cell.at[a], cell.span[a]));
            for axis in 0..2 {
                if fills(&node, cell, axis) {
                    want[axis] = Some(area[axis]);
                }
            }
            self.arrange(cell.item, want);
            let outer = self.outer(cell.item);
            for axis in 0..2 {
                at[axis] += span(&tracks[axis], gaps[axis], 0, cell.at[axis]);
                at[axis] += if cell.at[axis] > 0 { gaps[axis] } else { 0.0 };
                at[axis] += match cell.align[axis] {
                    GridAlign::Auto | GridAlign::Min => 0.0,
                    GridAlign::Center => (area[axis] - outer[axis]) / 2.0,
                    GridAlign::Max => area[axis] - outer[axis],
                };
            }
            self.move_to(cell.item, at);
        }
        size
    }

    /// Children with a cell go there; the others take the free cells in reading order.
    fn assign(&self, children: &[usize], grid: &Grid) -> Vec<Placed> {
        let columns = grid.columns.len().max(1);
        let find = |tracks: &[Track], id| tracks.iter().position(|t: &Track| t.id == id);
        let mut taken: Vec<[usize; 2]> = Vec::new();
        let mut out: Vec<Placed> = Vec::with_capacity(children.len());
        let mut waiting = Vec::new();
        for item in children {
            let cell = self.items[*item].node.item.cell;
            let spans = cell.map_or([1, 1], |c| [c.column_span.clamp(1, 1000) as usize, c.row_span.clamp(1, 1000) as usize]);
            let align = cell.map_or([GridAlign::Auto; 2], |c| c.align);
            let at = cell.and_then(|c| Some([find(&grid.columns, c.column)?, find(&grid.rows, c.row)?]));
            let Some(at) = at else {
                waiting.push((out.len(), spans));
                out.push(Placed { item: *item, at: [0, 0], span: spans, align });
                continue;
            };
            let span = [spans[0].min(columns - at[0]), spans[1]];
            taken.extend(cells(at, span));
            out.push(Placed { item: *item, at, span, align });
        }
        let mut next = 0;
        for (index, spans) in waiting {
            let span = [spans[0].min(columns), spans[1]];
            loop {
                let at = [next % columns, next / columns];
                next += 1;
                if at[0] + span[0] <= columns && !cells(at, span).any(|c| taken.contains(&c)) {
                    taken.extend(cells(at, span));
                    (out[index].at, out[index].span) = (at, span);
                    break;
                }
            }
        }
        out
    }

    fn sizes(&self, placed: &[Placed], specs: &[Track], count: usize, axis: usize, gap: f32, room: Option<f32>) -> Vec<f32> {
        // Rows added for overflowing children fit their content.
        let kind = |t: usize| specs.get(t).map_or((TrackKind::Hug, 0.0), |s| s.max);
        let content = |t: usize| {
            let own = placed.iter().filter(|c| c.at[axis] == t && c.span[axis] == 1);
            own.map(|c| self.outer(c.item)[axis]).fold(0.0, f32::max)
        };
        let mut out: Vec<f32> = (0..count)
            .map(|t| match (kind(t), room) {
                ((TrackKind::Fixed, size), _) => size.max(0.0),
                ((TrackKind::Flex, _), Some(_)) => 0.0,
                _ => content(t),
            })
            .collect();
        if let Some(room) = room {
            let flex: f32 = (0..count).filter(|t| kind(*t).0 == TrackKind::Flex).map(|t| kind(t).1.max(0.0)).sum();
            let free = (room - out.iter().sum::<f32>() - gap * (count as f32 - 1.0)).max(0.0);
            for (t, size) in out.iter_mut().enumerate() {
                if let (TrackKind::Flex, share) = kind(t)
                    && flex > 0.0
                {
                    *size = free * share.max(0.0) / flex;
                }
            }
        }
        out
    }
}

fn cells(at: [usize; 2], span: [usize; 2]) -> impl Iterator<Item = [usize; 2]> {
    (0..span[0] * span[1]).map(move |k| [at[0] + k % span[0], at[1] + k / span[0]])
}

fn span(tracks: &[f32], gap: f32, from: usize, count: usize) -> f32 {
    let part = tracks.iter().skip(from).take(count);
    part.sum::<f32>() + gap * (count.min(tracks.len().saturating_sub(from)) as f32 - 1.0).max(0.0)
}

fn fills(node: &crate::node::Node, cell: &Placed, axis: usize) -> bool {
    let by_item = if axis == 0 { node.item.grow > 0.0 } else { stretches(node) };
    by_item && cell.align[axis] == GridAlign::Auto
}
