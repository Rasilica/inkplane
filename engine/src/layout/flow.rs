//! Horizontal, vertical and wrapping auto layout.

use super::{Tree, limit, stretches};
use crate::node::{Align, Axis, Justify, Node, SelfAlign, Stack, StrokeAlign};

struct Line {
    items: Vec<usize>,
    /// Length along the primary axis with gaps, and across.
    length: f32,
    across: f32,
    /// Baseline of the line, for baseline alignment.
    ascent: f32,
}

/// Figma never shrinks a filling layer below one pixel.
const MIN_FILL: f32 = 1.0;

/// Padding with the room borders take: top, right, bottom, left.
pub(super) fn insets(node: &Node, stack: &Stack) -> [f32; 4] {
    let border = border_insets(node);
    std::array::from_fn(|i| stack.padding[i] + border[i])
}

fn border_insets(node: &Node) -> [f32; 4] {
    let mut out = [0.0; 4];
    if node.stroke.takes_space && node.strokes.iter().any(|paint| paint.visible) {
        let share = match node.stroke.align {
            StrokeAlign::Inside => 1.0,
            StrokeAlign::Center => 0.5,
            StrokeAlign::Outside => 0.0,
        };
        let sides = node.stroke.sides.unwrap_or([node.stroke.weight; 4]);
        for (inset, side) in out.iter_mut().zip(sides) {
            *inset += side * share;
        }
    }
    out
}

impl Tree<'_> {
    pub(super) fn flow(&mut self, i: usize, stack: &Stack, want: [Option<f32>; 2]) -> [f32; 2] {
        let node = self.items[i].node.clone();
        let stored = self.items[i].size;
        let (p, c) = if stack.axis == Axis::Vertical { (1, 0) } else { (0, 1) };
        let [top, right, bottom, left] = insets(&node, stack);
        let pads = [left + right, top + bottom];
        let starts = [left, top];
        let limit = |axis: usize, value: f32| limit(&node, axis, value);
        let hugs = |axis: usize| if axis == p { stack.hug_primary } else { stack.hug_counter };
        // Size known before looking at the children, per axis.
        let known = |axis: usize| {
            want[axis].or_else(|| (!hugs(axis)).then(|| limit(axis, stored[axis])))
        };
        let inner = [known(0).map(|v| (v - pads[0]).max(0.0)), known(1).map(|v| (v - pads[1]).max(0.0))];
        let children = self.flowing(i);
        if children.is_empty() {
            // Without children an automatic size keeps what it had.
            return [known(0).unwrap_or(stored[0]), known(1).unwrap_or(stored[1])];
        }
        let between = matches!(stack.justify, Justify::Between | Justify::BetweenCss);
        let gap = if between && known(p).is_none() { 0.0 } else { stack.gap };
        for child in &children {
            self.first_size(*child, c, inner[c], stack.wrap);
        }
        // A hugging container with a maximum still has to share out what is left.
        let mut room = inner[p];
        if room.is_none() {
            let natural = self.length(&children, p, gap);
            let limited = limit(p, natural + pads[p]) - pads[p];
            if !stack.wrap && (limited - natural).abs() > 1e-3 {
                room = Some(limited.max(0.0));
            } else if stack.wrap && limited < natural {
                room = Some(limited);
            }
        }
        let mut lines = self.break_lines(&children, p, gap, if stack.wrap { room } else { None });
        if let Some(room) = room {
            for line in &lines {
                self.share(&line.items, p, c, room, if between { 0.0 } else { gap }, inner[c], stack.wrap);
            }
        }
        for line in &mut lines {
            self.measure_line(line, p, c, gap, stack);
        }
        let counter_gap = stack.counter_gap.unwrap_or(stack.gap).max(0.0) * f32::from(u8::from(stack.wrap));
        let content = lines.iter().map(|l| l.across).sum::<f32>() + counter_gap * (lines.len() as f32 - 1.0);
        let across = known(c).unwrap_or_else(|| limit(c, content + pads[c]));
        // Padding larger than the layer leaves negative room, which still centres its content.
        let inside = across - pads[c];
        if !stack.wrap {
            lines[0].across = inside;
        }
        let longest = lines.iter().map(|l| l.length).fold(0.0, f32::max);
        let along = known(p).unwrap_or_else(|| limit(p, longest.max(room.unwrap_or(0.0).min(longest)) + pads[p]));
        let free = inside - content;
        let (mut at, extra) = match (stack.wrap, stack.lines_between && lines.len() > 1) {
            (false, _) => (0.0, 0.0),
            (true, true) => (0.0, free.max(0.0) / (lines.len() as f32 - 1.0)),
            (true, false) => match stack.align {
                Align::Center => (free / 2.0, 0.0),
                Align::Max => (free, 0.0),
                _ => (0.0, 0.0),
            },
        };
        for line in &lines {
            self.position(line, stack, (p, c), along - pads[p], gap, [starts[p], starts[c] + at]);
            at += line.across + counter_gap + extra;
        }
        let mut size = [0.0; 2];
        size[p] = along;
        size[c] = across;
        size
    }

    /// Give a child its size before free space is shared out.
    fn first_size(&mut self, child: usize, c: usize, inner: Option<f32>, wrap: bool) {
        let mut want = [None, None];
        if stretches(&self.items[child].node) && !wrap {
            want[c] = inner;
        }
        self.arrange(child, want);
    }

    fn length(&self, items: &[usize], p: usize, gap: f32) -> f32 {
        items.iter().map(|i| self.outer(*i)[p]).sum::<f32>() + gap * (items.len() as f32 - 1.0)
    }

    fn break_lines(&self, items: &[usize], p: usize, gap: f32, room: Option<f32>) -> Vec<Line> {
        let mut lines: Vec<Line> = Vec::new();
        let mut used = 0.0;
        for item in items {
            let length = self.outer(*item)[p];
            let fits = room.is_none_or(|room| used + gap + length <= room + 0.01);
            match lines.last_mut() {
                Some(line) if fits => {
                    line.items.push(*item);
                    used += gap + length;
                }
                _ => {
                    lines.push(Line { items: vec![*item], length: 0.0, across: 0.0, ascent: 0.0 });
                    used = length;
                }
            }
        }
        lines
    }

    /// Divide the free space of a line between the children that fill it.
    #[allow(clippy::too_many_arguments)] // one caller, and each of them is a plain number
    fn share(&mut self, items: &[usize], p: usize, c: usize, room: f32, gap: f32, inner: Option<f32>, wrap: bool) {
        let mut growing: Vec<usize> = items.iter().copied().filter(|i| self.items[*i].node.item.grow > 0.0).collect();
        if growing.is_empty() {
            return;
        }
        let taken: f32 = items.iter().filter(|i| !growing.contains(i)).map(|i| self.outer(*i)[p]).sum();
        let mut free = (room - taken - gap * (items.len() as f32 - 1.0)).max(0.0);
        // Fill distributes content space; each frame also needs its own border.
        let border = |i: usize| {
            let node = &self.items[i].node;
            if node.stack.is_none() { return 0.0 }
            let sides = border_insets(node);
            sides[1 - p] + sides[3 - p]
        };
        let mut borders = growing.iter().map(|i| border(*i)).sum::<f32>();
        let mut sizes: Vec<(usize, f32)> = Vec::with_capacity(growing.len());
        // Layers that hit a limit are settled first; the others share what remains.
        loop {
            let content = ((free - borders) / growing.len() as f32).max(0.0);
            let share = |i: usize| (content + border(i)).max(MIN_FILL);
            let stuck = growing.iter().position(|i| {
                let node = &self.items[*i].node;
                (limit(node, p, share(*i)) - share(*i)).abs() > 0.001
            });
            let Some(at) = stuck else {
                sizes.extend(growing.iter().map(|i| (*i, share(*i))));
                break;
            };
            let index = growing.remove(at);
            let size = limit(&self.items[index].node, p, share(index));
            borders -= border(index);
            sizes.push((index, size));
            free = (free - size).max(0.0);
            if growing.is_empty() {
                break;
            }
        }
        for (index, size) in sizes {
            let mut want = [None, None];
            want[p] = Some(size);
            if stretches(&self.items[index].node) && !wrap {
                want[c] = inner;
            }
            self.arrange(index, want);
        }
    }

    fn measure_line(&mut self, line: &mut Line, p: usize, c: usize, gap: f32, stack: &Stack) {
        line.length = self.length(&line.items, p, gap);
        line.across = line.items.iter().map(|i| self.outer(*i)[c]).fold(0.0, f32::max);
        if stack.align == Align::Baseline && c == 1 {
            let (mut above, mut below) = (0.0_f32, 0.0_f32);
            for i in line.items.clone() {
                let baseline = self.baseline(i);
                above = above.max(baseline);
                below = below.max(self.outer(i)[c] - baseline);
            }
            line.ascent = above;
            line.across = above + below;
        }
    }

    fn position(&mut self, line: &Line, stack: &Stack, (p, c): (usize, usize), room: f32, gap: f32, at: [f32; 2]) {
        for i in &line.items {
            let node = self.items[*i].node.clone();
            if stretches(&node) && (self.outer(*i)[c] - line.across.max(0.0)).abs() > 1e-3 {
                let mut want = [None, None];
                want[c] = Some(line.across.max(0.0));
                want[p] = (node.item.grow > 0.0).then_some(self.items[*i].size[p]);
                self.arrange(*i, want);
            }
        }
        let length = self.length(&line.items, p, gap);
        let count = line.items.len() as f32;
        let free = room - length;
        let packed = room - (length - gap * (count - 1.0));
        let (mut along, step) = match stack.justify {
            Justify::Min => (0.0, gap),
            Justify::Center => (free / 2.0, gap),
            Justify::Max => (free, gap),
            Justify::Between | Justify::BetweenCss if count > 1.0 => (0.0, packed.max(0.0) / (count - 1.0)),
            Justify::Between | Justify::BetweenCss => (0.0, 0.0),
            Justify::Around => (packed / count / 2.0, packed / count),
            Justify::EvenlyCss => (packed / (count + 1.0), packed / (count + 1.0)),
        };
        for i in &line.items {
            let outer = self.outer(*i);
            let rule = match self.items[*i].node.item.align {
                SelfAlign::Auto => stack.align,
                SelfAlign::Min => Align::Min,
                // One that its maximum keeps from filling the line is aligned like the others.
                SelfAlign::Stretch if stack.align == Align::Baseline => Align::Min,
                SelfAlign::Stretch => stack.align,
                SelfAlign::Center => Align::Center,
                SelfAlign::Max => Align::Max,
                SelfAlign::Baseline => Align::Baseline,
            };
            let across = match rule {
                Align::Min => 0.0,
                Align::Center => (line.across - outer[c]) / 2.0,
                Align::Max => line.across - outer[c],
                Align::Baseline if c == 1 => line.ascent - self.baseline(*i),
                Align::Baseline => 0.0,
            };
            let mut to = [0.0; 2];
            to[p] = at[0] + along;
            to[c] = at[1] + across;
            self.move_to(*i, to);
            along += outer[p] + step;
        }
    }
}
