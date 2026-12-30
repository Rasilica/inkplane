use super::Document;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Pin {
    #[default]
    Start,
    Center,
    End,
    Stretch,
}

impl Pin {
    fn delta(self, old: u32, new: u32) -> (i32, i32) {
        let (a, b) = (old as i32, new as i32);
        match self {
            Self::Start => (0, 0),
            // Subtract rounded centers so odd-size resizes and their inverses cancel.
            Self::Center => (b / 2 - a / 2, 0),
            Self::End => (b - a, 0),
            Self::Stretch => (0, b - a),
        }
    }
}

impl Document {
    pub(super) fn resize_free(&mut self, w: u32, h: u32) -> Result<(), &'static str> {
        if self.layout.is_some() || (w, h) == (self.width, self.height) {
            return Ok(());
        }
        let delta =
            |s: &super::Style| (s.pin_x.delta(self.width, w), s.pin_y.delta(self.height, h));
        // Preflight the entire frame before mutating any member of a linked set.
        for l in &self.layers {
            let Some(s) = l.style.as_deref() else {
                continue;
            };
            let ((dx, dw), (dy, dh)) = delta(s);
            if !l.can_move(dx, dy) || !l.valid_size(l.w + dw, l.h + dh) {
                return Err("invalid constrained size");
            }
        }
        for l in &mut self.layers {
            let Some(s) = l.style.as_deref() else {
                continue;
            };
            let ((dx, dw), (dy, dh)) = delta(s);
            l.x += dx;
            l.y += dy;
            l.w += dw;
            l.h += dh;
        }
        Ok(())
    }
}
