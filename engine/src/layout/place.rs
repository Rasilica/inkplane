//! Children outside the flow: constraints, groups that scale and absolute layers.

use super::{MIN_SIZE, Tree};
use crate::node::{Constraint, Kind, Matrix};
use kurbo::{Affine, Rect};

/// New start and length of a child on one axis after its parent went from `was` to `now`.
pub fn constrain(rule: Constraint, start: f32, length: f32, was: f32, now: f32) -> (f32, f32) {
    let grown = now - was;
    match rule {
        Constraint::Min => (start, length),
        Constraint::Max => (start + grown, length),
        Constraint::Center => (start + grown / 2.0, length),
        Constraint::Stretch => (start, (length + grown).max(MIN_SIZE)),
        Constraint::Scale if was > 0.0 => (start * now / was, (length * now / was).max(MIN_SIZE)),
        Constraint::Scale => (start, length),
    }
}

/// Box of a layer in its parent.
pub fn bounds(transform: Matrix, size: [f32; 2]) -> Rect {
    transform.affine().transform_rect_bbox(Rect::new(0.0, 0.0, size[0].into(), size[1].into()))
}

impl Tree<'_> {
    /// Adjust the children the flow does not place to the layer's new size.
    pub(super) fn settle(&mut self, i: usize) {
        let item = &self.items[i];
        let (was, now, kind) = (item.was, item.size, item.node.kind);
        let in_flow = item.node.stack.is_some();
        let resized = (was[0] - now[0]).abs() > 1e-4 || (was[1] - now[1]).abs() > 1e-4;
        for child in item.children.clone() {
            let node = self.items[child].node.clone();
            if in_flow && !node.item.absolute {
                // Hidden layers keep their place but may have changed inside.
                if !node.visible && self.items[child].dirty {
                    self.arrange(child, [None, None]);
                }
                continue;
            }
            if !resized || self.items[child].placed {
                self.arrange(child, [None, None]);
                continue;
            }
            if matches!(kind, Kind::Group | Kind::Boolean) {
                self.scale_child(child, was, now);
                continue;
            }
            self.constrain_child(child, [0.0; 2], was, now);
        }
    }

    /// `offset` is where the child's own parent stands in the frame that was resized. Constraints
    /// look through groups: their children answer to the frame, and the group fits them again.
    fn constrain_child(&mut self, child: usize, offset: [f32; 2], was: [f32; 2], now: [f32; 2]) {
        let item = &self.items[child];
        let (transform, size, rules) = (item.transform, item.size, item.node.constraints);
        let turned = !transform.is_translation();
        if item.placed {
            self.arrange(child, [None, None]);
            return;
        }
        if item.node.kind == Kind::Group && !turned {
            self.unfold(child);
        }
        let item = &self.items[child];
        if item.node.kind == Kind::Group && !turned && !item.children.is_empty() {
            let inside = [offset[0] + transform.x() as f32, offset[1] + transform.y() as f32];
            for inner in self.items[child].children.clone() {
                self.constrain_child(inner, inside, was, now);
            }
            self.fit(child);
            let item = &mut self.items[child];
            (item.was, item.dirty, item.measure) = (item.size, false, false);
            return;
        }
        let old = bounds(transform, size);
        let mut start = [old.x0 as f32 + offset[0], old.y0 as f32 + offset[1]];
        let mut want = [None, None];
        for axis in 0..2 {
            let length = if axis == 0 { old.width() } else { old.height() } as f32;
            let (at, new) = constrain(rules[axis], start[axis], length, was[axis], now[axis]);
            start[axis] = at - offset[axis];
            if !turned && (new - length).abs() > 1e-4 {
                want[axis] = Some(new);
            }
        }
        let size = self.arrange(child, want);
        if let ([Some(_), None] | [None, Some(_)], Some(_)) = (want, self.items[child].node.item.aspect) {
            // Its proportions changed the other side too: from where the layer is held, not its start.
            let axis = usize::from(want[0].is_some());
            let grown = size[axis] - if axis == 0 { old.width() } else { old.height() } as f32;
            start[axis] -= match rules[axis] {
                Constraint::Center => grown / 2.0,
                Constraint::Max => grown,
                _ => 0.0,
            };
        }
        self.move_to(child, start);
    }

    /// Move and size a group so that it encloses its children, which stay where they are. What a mask
    /// covers does not count, only the mask.
    pub(super) fn fit(&mut self, i: usize) {
        let children = self.items[i].children.clone();
        let shown = |c: &&usize| self.items[**c].node.visible;
        let any = children.iter().any(|c| shown(&c));
        let mut is_masked = false;
        let counts = |c: &&usize| {
            let is_mask = self.items[**c].node.mask.is_some();
            is_masked |= is_mask;
            is_mask || !is_masked
        };
        let boxes = children.iter().filter(|c| !any || shown(c)).filter(counts).map(|c| {
            let item = &self.items[*c];
            bounds(item.transform, item.size)
        });
        let Some(all) = boxes.reduce(|a, b| a.union(b)) else { return };
        self.items[i].size = [all.width() as f32, all.height() as f32];
        if all.x0.abs() < 1e-4 && all.y0.abs() < 1e-4 {
            return;
        }
        let shift = |m: Matrix, by: Affine| Matrix::from_affine(by * m.affine());
        for child in children {
            let item = &mut self.items[child];
            item.transform = shift(item.transform, Affine::translate((-all.x0, -all.y0)));
        }
        let own = self.items[i].transform.affine() * Affine::translate((all.x0, all.y0));
        self.items[i].transform = Matrix::from_affine(own);
    }

    fn scale_child(&mut self, child: usize, was: [f32; 2], now: [f32; 2]) {
        let part = |axis: usize| if was[axis] > 0.0 { f64::from(now[axis] / was[axis]) } else { 1.0 };
        let (sx, sy) = (part(0), part(1));
        let item = &self.items[child];
        let [a, b, c, d, e, f] = item.transform.affine().as_coeffs();
        // Along its own axes a turned layer grows by the length of its scaled unit vectors.
        let along = |x: f64, y: f64| {
            let (before, after) = (x.hypot(y), (x * sx).hypot(y * sy));
            if before > 0.0 { after / before } else { 1.0 }
        };
        let (kx, ky) = (along(a, b), along(c, d));
        let size = [item.size[0] * kx as f32, item.size[1] * ky as f32];
        self.items[child].transform = Matrix::from_affine(Affine::new([a, b, c, d, e * sx, f * sy]));
        self.arrange(child, [Some(size[0]), Some(size[1])]);
    }

    /// Put the corner of a layer's box at a point of its parent.
    pub(super) fn move_to(&mut self, i: usize, at: [f32; 2]) {
        let item = &mut self.items[i];
        if item.transform.is_translation() {
            item.transform = item.transform.moved_to(at[0].into(), at[1].into());
            return;
        }
        let now = bounds(item.transform, item.size);
        let (dx, dy) = (f64::from(at[0]) - now.x0, f64::from(at[1]) - now.y0);
        item.transform = item.transform.moved_to(item.transform.x() + dx, item.transform.y() + dy);
    }

    /// Width and height of the box a layer takes in its parent.
    pub(super) fn outer(&self, i: usize) -> [f32; 2] {
        let item = &self.items[i];
        if item.transform.is_translation() {
            return item.size;
        }
        let b = bounds(item.transform, item.size);
        [b.width() as f32, b.height() as f32]
    }
}
