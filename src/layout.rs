use super::{Command, Document, Layer};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Layout {
    axis: String,
    gap: u16,
    padding: u16,
    #[serde(default)]
    hug: bool,
    #[serde(default)]
    inner: String,
    #[serde(default)]
    align: String,
    #[serde(default)]
    spread: bool,
}

impl Layer {
    fn valid_link(&self, mode: &str, name: &str) -> bool {
        matches!(mode, "color" | "style" | "component")
            && !name.trim().is_empty()
            && name.len() <= 80
            && !name.chars().any(char::is_control)
            && self.image.is_none()
    }

    fn inherit(&mut self, source: &Self, mode: &str) {
        match mode {
            "component" => {
                let (x, y, hidden, group) = (self.x, self.y, self.hidden, self.group);
                self.clone_from(source);
                (self.x, self.y, self.hidden, self.group) = (x, y, hidden, group);
            }
            "style" => {
                self.color.clone_from(&source.color);
                self.stroke = source.stroke;
                let style = self.style.get_or_insert_with(Default::default);
                let other = source.style.as_deref().cloned().unwrap_or_default();
                style.gradient = other.gradient;
                style.opacity = other.opacity;
                style.shadow = other.shadow;
                style.blur = other.blur;
            }
            _ => self.color.clone_from(&source.color),
        }
    }
}

impl Document {
    pub(super) fn consistent(&self) -> bool {
        let mut sources = BTreeMap::new();
        for l in &self.layers {
            if let Some(key @ (mode, name)) = &l.link {
                if !l.valid_link(mode, name) {
                    return false;
                }
                if let Some(first) = sources.insert(key, l) {
                    let mut expected = l.clone();
                    expected.inherit(first, mode);
                    if expected != *l {
                        return false;
                    }
                }
            }
        }
        self.layout.is_none()
            || self.positions().is_ok_and(|positions| {
                self.size_for(&positions) == (self.width, self.height)
                    && positions
                        .iter()
                        .zip(&self.layers)
                        .all(|(p, l)| *p == (l.x, l.y))
            })
    }

    fn size_for(&self, positions: &[(i32, i32)]) -> (u32, u32) {
        let Some(layout) = self.layout.as_ref().filter(|l| l.hug) else {
            return (self.width, self.height);
        };
        let pad = i32::from(layout.padding);
        let (w, h) = positions
            .iter()
            .zip(&self.layers)
            .fold((1, 1), |(w, h), ((x, y), l)| {
                (w.max(x + l.w + pad), h.max(y + l.h + pad))
            });
        (w as u32, h as u32)
    }

    fn positions(&self) -> Result<Vec<(i32, i32)>, &'static str> {
        let Some(layout) = &self.layout else {
            return Ok(vec![]);
        };
        if !matches!(layout.axis.as_str(), "row" | "column")
            || layout.padding > 4096
            || layout.gap > 4096
        {
            return Err("invalid layout");
        }
        if !matches!(layout.inner.as_str(), "" | "row" | "column")
            || !matches!(layout.align.as_str(), "" | "start" | "center" | "end")
        {
            return Err("invalid alignment");
        }
        let row = layout.axis == "row";
        let pad = i64::from(layout.padding);
        let gap = i64::from(layout.gap);
        let mut positions = vec![(0, 0); self.layers.len()];
        let mut boxes: Vec<(i64, i64, Vec<usize>)> = vec![];
        let mut groups = BTreeMap::new();
        for (i, l) in self.layers.iter().enumerate() {
            let j = match l.group {
                Some(_) if layout.inner.is_empty() => return Err("choose group axis"),
                Some(g) => *groups.entry(g).or_insert(boxes.len()),
                None => boxes.len(),
            };
            if j == boxes.len() {
                boxes.push((0, 0, vec![]))
            }
            let (w, h, ids) = &mut boxes[j];
            let offset = if ids.is_empty() { 0 } else { gap };
            let (x, y) = if layout.inner == "column" {
                (0, *h + offset)
            } else {
                (*w + offset, 0)
            };
            positions[i] = (x, y);
            *w = (*w).max(x + i64::from(l.w));
            *h = (*h).max(y + i64::from(l.h));
            ids.push(i);
        }
        let (main, cross) = if row {
            (self.width, self.height)
        } else {
            (self.height, self.width)
        };
        let count = boxes.len().saturating_sub(1) as i64;
        let used: i64 = boxes
            .iter()
            .map(|(w, h, _)| if row { *w } else { *h })
            .sum();
        let extra = if layout.spread && !layout.hug {
            (i64::from(main) - 2 * pad - used - gap * count).max(0)
        } else {
            0
        };
        let mut cursor = pad;
        for (i, (w, h, ids)) in boxes.into_iter().enumerate() {
            let free = if layout.hug {
                0
            } else {
                (i64::from(cross) - 2 * pad - if row { h } else { w }).max(0)
            };
            let side = pad
                + match layout.align.as_str() {
                    "center" => free / 2,
                    "end" => free,
                    _ => 0,
                };
            let along = cursor + extra * i as i64 / count.max(1);
            let (dx, dy) = if row { (along, side) } else { (side, along) };
            for id in ids {
                positions[id].0 += dx;
                positions[id].1 += dy;
            }
            cursor += gap + if row { w } else { h };
        }
        positions
            .into_iter()
            .map(|(x, y)| {
                if x.max(y) > i64::from(super::MAX_COORD) {
                    return Err("invalid layout");
                }
                Ok((x as i32, y as i32))
            })
            .collect()
    }

    pub(super) fn edit(&mut self, op: Command) -> Result<Command, &'static str> {
        if self.layout.is_some() && matches!(op, Command::Move(..) | Command::Group(_)) {
            return Err("layout controls position");
        }
        let inverse = self.raw_edit(op)?;
        if self.layout.is_some() {
            let Ok(positions) = self.positions() else {
                self.raw_edit(inverse)?;
                return Err("invalid layout");
            };
            let size = self.size_for(&positions);
            if size.0 > 4096 || size.1 > 4096 {
                self.raw_edit(inverse)?;
                return Err("frame too large");
            }
            (self.width, self.height) = size;
            for (l, (x, y)) in self.layers.iter_mut().zip(positions) {
                (l.x, l.y) = (x, y)
            }
        }
        Ok(inverse)
    }

    pub(super) fn place(
        &mut self,
        next: Option<Layout>,
        positions: Vec<(i32, i32)>,
        size: (u32, u32),
    ) -> Command {
        let previous_size = (self.width, self.height);
        (self.width, self.height) = size;
        let previous = self.layers.iter().map(|l| (l.x, l.y)).collect();
        for (l, pos) in self.layers.iter_mut().zip(positions) {
            (l.x, l.y) = pos
        }
        Command::Place(
            std::mem::replace(&mut self.layout, next),
            previous,
            previous_size,
        )
    }

    pub(super) fn linked_set(
        &mut self,
        i: usize,
        mut next: Layer,
    ) -> Result<Command, &'static str> {
        let mut changes = vec![];
        if let Some((mode, name)) = next.link.clone() {
            if !next.valid_link(&mode, &name) {
                return Err("invalid link");
            }
            for (j, l) in self.layers.iter().enumerate() {
                if i == j || l.link != next.link {
                    continue;
                }
                if self.layers[i].link != next.link {
                    next.inherit(l, &mode);
                    break;
                }
                let mut peer = l.clone();
                peer.inherit(&next, &mode);
                if peer != *l {
                    changes.push((j, peer))
                }
            }
            if mode == "style" {
                next.style.get_or_insert_with(Default::default);
            }
        }
        changes.push((i, next));
        if changes.iter().any(|(_, l)| !l.valid()) {
            return Err("invalid style");
        }
        Ok(self.exchange(changes))
    }

    pub(super) fn exchange(&mut self, mut changes: Vec<(usize, Layer)>) -> Command {
        for (i, l) in &mut changes {
            std::mem::swap(&mut self.layers[*i], l)
        }
        Command::Exchange(changes)
    }
}
