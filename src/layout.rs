use super::{Color, Command, Document, Layer, Style, selection};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Layout {
    axis: String,
    pub(super) gap: u16,
    pub(super) padding: u16,
    #[serde(default)]
    hug: bool,
    #[serde(default)]
    inner: String,
    #[serde(default)]
    align: String,
    #[serde(default)]
    spread: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    wrap: bool,
    #[serde(default, rename = "innerGap", skip_serializing_if = "Option::is_none")]
    inner_gap: Option<u16>,
    #[serde(
        default,
        rename = "innerAlign",
        skip_serializing_if = "String::is_empty"
    )]
    inner_align: String,
    #[serde(default, rename = "lineGap", skip_serializing_if = "Option::is_none")]
    line_gap: Option<u16>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    justify: String,
}

fn valid_align(value: &str) -> bool {
    matches!(value, "" | "start" | "center" | "end")
}

/// Leading offset that aligns content inside `free` leftover space.
fn lead(align: &str, free: i64) -> i64 {
    match align {
        "center" => free / 2,
        "end" => free,
        _ => 0,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Appearance {
    to: Vec<usize>,
    color: Color,
    stroke: i32,
    style: Box<Style>,
}

pub(super) fn valid_link_name(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 80 && !name.chars().any(char::is_control)
}

pub(super) type Effect = (usize, Color, i32, Option<Box<Style>>);

impl Layer {
    fn valid_link(&self, mode: &str, name: &str) -> bool {
        matches!(mode, "color" | "style" | "component")
            && valid_link_name(name)
            && self.image.is_none()
    }

    pub(super) fn valid_asset(&self) -> bool {
        self.valid() && self.group.is_none() && self.link.is_none() && self.image.is_none()
    }

    fn set_paint(&mut self, color: Color, stroke: i32, source: &Style) {
        self.color = color;
        self.stroke = stroke;
        let style = self.style.get_or_insert_with(Default::default);
        style.gradient.clone_from(&source.gradient);
        style.blend.clone_from(&source.blend);
        style.opacity = source.opacity;
        style.shadow = source.shadow;
        style.blur = source.blur;
        style.radius = source.radius;
        style.glass.clone_from(&source.glass);
        style.border.clone_from(&source.border);
        style.inner_shadow.clone_from(&source.inner_shadow);
    }

    pub(super) fn inherit(&mut self, source: &Self, mode: &str) {
        match mode {
            "component" => {
                let (x, y, hidden, group) = (self.x, self.y, self.hidden, self.group);
                let name = self.name.take();
                self.clone_from(source);
                self.name = name;
                (self.x, self.y, self.hidden, self.group) = (x, y, hidden, group);
            }
            "style" => self.set_paint(
                source.color,
                source.stroke,
                source.style.as_deref().unwrap_or(&Style::default()),
            ),
            _ => self.color.clone_from(&source.color),
        }
    }
}

impl Document {
    pub(super) fn apply_effects(&mut self, batch: Vec<Effect>) -> Result<Command, &'static str> {
        if batch.len() > 4096 {
            return Err("too many effects");
        }
        selection(batch.iter().map(|e| e.0).collect(), &self.layers)?;
        let mut changes = Vec::new();
        for (i, color, stroke, style) in batch {
            let old = &self.layers[i];
            if old.hidden || old.link.is_some() {
                return Err("invalid effect target");
            }
            if old.image.is_some() {
                let mut expected = old.style.as_deref().cloned().unwrap_or_default();
                let proposed = style.as_deref().ok_or("missing mask")?;
                expected.mask.clone_from(&proposed.mask);
                if color != old.color || stroke != old.stroke || expected != *proposed {
                    return Err("invalid effect target");
                }
            }
            let next = Layer {
                color,
                stroke,
                style,
                ..old.clone()
            };
            if !next.valid() {
                return Err("incompatible effect");
            }
            if next != *old {
                changes.push((i, next));
            }
        }
        if changes.is_empty() {
            return Err("unchanged effects");
        }
        Ok(self.exchange(changes))
    }

    pub(super) fn apply_appearance(&mut self, input: Appearance) -> Result<Command, &'static str> {
        let changes = self.appearance_changes(input.to, input.color, input.stroke, &input.style)?;
        Ok(self.exchange(changes))
    }

    fn appearance_changes(
        &self,
        to: Vec<usize>,
        color: Color,
        stroke: i32,
        style: &Style,
    ) -> Result<Vec<(usize, Layer)>, &'static str> {
        if !style.valid() || !(0..=128).contains(&stroke) {
            return Err("invalid style");
        }
        // Direct selection can target a single member inside a group.
        let ids = if to.len() == 1 && to[0] < self.layers.len() {
            to
        } else {
            selection(to, &self.layers)?
        };
        let mut changes = Vec::new();
        for i in ids {
            let layer = &self.layers[i];
            if layer.link.is_some() || layer.hidden || layer.image.is_some() {
                return Err("cannot paste style on this layer");
            }
            let mut next = layer.clone();
            next.set_paint(color, stroke, style);
            if next == *layer {
                continue;
            }
            if next.style.as_deref() == Some(&Style::default()) {
                next.style = None;
            }
            if !next.valid() {
                return Err("incompatible style");
            }
            if next != *layer {
                changes.push((i, next));
            }
        }
        if changes.is_empty() {
            return Err("unchanged style");
        }
        Ok(changes)
    }

    /// Prepare the UI's paste-style edit from one layer, without touching the document.
    pub(super) fn style_copy(
        &self,
        from: usize,
        to: Vec<usize>,
    ) -> Result<Vec<(usize, Layer)>, &'static str> {
        if !(1..=32).contains(&to.len()) || to.contains(&from) {
            return Err("invalid selection");
        }
        let source = self.layers.get(from).ok_or("invalid layer index")?;
        if source.hidden || source.image.is_some() {
            return Err("cannot copy style from this layer");
        }
        self.appearance_changes(
            to,
            source.color,
            source.stroke,
            source.style.as_deref().unwrap_or(&Style::default()),
        )
    }

    pub(super) fn consistent(&self) -> bool {
        let mut sources = BTreeMap::new();
        for l in &self.layers {
            if let Some(key @ (mode, name)) = l.link.as_deref() {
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
            || layout.inner_gap.is_some_and(|g| g > 4096)
            || layout.line_gap.is_some_and(|g| g > 4096)
            || (layout.hug && layout.wrap)
        {
            return Err("invalid layout");
        }
        if !matches!(layout.inner.as_str(), "" | "row" | "column")
            || ![&layout.align, &layout.inner_align, &layout.justify]
                .into_iter()
                .all(|a| valid_align(a))
        {
            return Err("invalid alignment");
        }
        let row = layout.axis == "row";
        let pad = i64::from(layout.padding);
        let gap = i64::from(layout.gap);
        let inner_gap = layout.inner_gap.map_or(gap, i64::from);
        let line_gap = layout.line_gap.map_or(gap, i64::from);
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
            let offset = if ids.is_empty() { 0 } else { inner_gap };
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
        // Align group members against the group's largest member, independent of hug.
        for (w, h, ids) in &boxes {
            for &i in ids {
                let l = &self.layers[i];
                if layout.inner == "column" {
                    positions[i].0 += lead(&layout.inner_align, w - i64::from(l.w));
                } else {
                    positions[i].1 += lead(&layout.inner_align, h - i64::from(l.h));
                }
            }
        }
        let (main, cross) = if row {
            (self.width, self.height)
        } else {
            (self.height, self.width)
        };
        let extent = |b: &(i64, i64, Vec<usize>)| if row { (b.0, b.1) } else { (b.1, b.0) };
        let avail = i64::from(main) - 2 * pad;
        let mut start = 0;
        let mut line_side = pad;
        while start < boxes.len() {
            // An oversized box still takes a line of its own.
            let (mut used, mut tallest) = extent(&boxes[start]);
            let mut end = start + 1;
            while end < boxes.len() {
                let (len, height) = extent(&boxes[end]);
                if layout.wrap && used + gap + len > avail {
                    break;
                }
                used += gap + len;
                tallest = tallest.max(height);
                end += 1;
            }
            let count = (end - start - 1) as i64;
            let extra = if layout.spread && !layout.hug {
                (avail - used).max(0)
            } else {
                0
            };
            let room = if layout.wrap {
                tallest
            } else {
                i64::from(cross) - 2 * pad
            };
            let mut cursor = pad;
            if !layout.spread && !layout.hug {
                cursor += lead(&layout.justify, (avail - used).max(0));
            }
            for (i, b) in boxes[start..end].iter().enumerate() {
                let (len, height) = extent(b);
                let free = if layout.hug {
                    0
                } else {
                    (room - height).max(0)
                };
                let side = line_side + lead(&layout.align, free);
                let along = cursor + extra * i as i64 / count.max(1);
                let (dx, dy) = if row { (along, side) } else { (side, along) };
                for &id in &b.2 {
                    positions[id].0 += dx;
                    positions[id].1 += dy;
                }
                cursor += gap + len;
            }
            line_side += tallest + line_gap;
            start = end;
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
        if let Some((mode, name)) = next.link.as_deref().cloned() {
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
