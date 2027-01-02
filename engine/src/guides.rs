//! Where the layout guides of a frame lie.

use crate::node::{GuideAlign, GuideKind, LayoutGrid, Rgba, Slot};

impl Default for LayoutGrid {
    fn default() -> Self {
        Self {
            kind: GuideKind::Columns,
            align: GuideAlign::Stretch,
            visible: true,
            count: Some(5),
            offset: 0.0,
            size: 10.0,
            gutter: 20.0,
            color: Rgba([1.0, 0.0, 0.0, 0.1]),
            origin: Slot::NONE,
        }
    }
}

impl LayoutGrid {
    /// Sections or lines of one guide at most.
    const MOST: usize = 2000;

    /// Where the columns or rows begin and end in a frame, as (across, start, end) with `across`
    /// for columns. The lines of squares begin and end at the same place.
    pub fn stripes(&self, frame: [f32; 2]) -> Vec<(bool, f32, f32)> {
        if self.kind == GuideKind::Grid {
            let lines = |across: bool, length: f32| {
                let first = self.offset.rem_euclid(self.size.max(0.01));
                let count = if self.size < 0.5 { 0 } else { ((length - first) / self.size).max(-1.0) as usize + 1 };
                (0..count.min(Self::MOST)).map(move |i| first + i as f32 * self.size).map(move |at| (across, at, at))
            };
            return lines(true, frame[0]).chain(lines(false, frame[1])).collect();
        }
        let across = self.kind == GuideKind::Columns;
        let length = frame[usize::from(!across)];
        let stretches = self.align == GuideAlign::Stretch;
        let count = match self.count {
            Some(count) => count as usize,
            None if stretches || self.size <= 0.0 => 0,
            None => {
                let offset = if self.align == GuideAlign::Center { 0.0 } else { self.offset };
                ((length - offset + self.gutter) / (self.size + self.gutter)).max(0.0) as usize
            }
        };
        let count = count.min(Self::MOST);
        let gutters = count.saturating_sub(1) as f32 * self.gutter;
        let size = if stretches { (length - self.offset * 2.0 - gutters) / count.max(1) as f32 } else { self.size };
        if size <= 0.0 {
            return Vec::new();
        }
        let whole = size * count as f32 + gutters;
        let first = match self.align {
            GuideAlign::Center => (length - whole) / 2.0 + self.offset,
            GuideAlign::Max => length - whole - self.offset,
            _ => self.offset,
        };
        (0..count).map(|i| first + i as f32 * (size + self.gutter)).map(|start| (across, start, start + size)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(grid: &LayoutGrid, frame: [f32; 2]) -> Vec<(f32, f32)> {
        grid.stripes(frame).into_iter().map(|(_, start, end)| (start, end)).collect()
    }

    #[test]
    fn columns_stretch_center_and_repeat() {
        let base = LayoutGrid { count: Some(3), gutter: 10.0, offset: 20.0, size: 40.0, ..LayoutGrid::default() };
        assert_eq!(places(&base, [300.0, 50.0]), [(20.0, 100.0), (110.0, 190.0), (200.0, 280.0)]);
        let at = |align| places(&LayoutGrid { align, ..base.clone() }, [300.0, 50.0]);
        assert_eq!(at(GuideAlign::Min)[0], (20.0, 60.0));
        assert_eq!(at(GuideAlign::Max)[2], (240.0, 280.0));
        assert_eq!(at(GuideAlign::Center)[1], (150.0, 190.0));
        // As many as fit: 20 + 5 * 40 + 4 * 10 = 260, and a sixth would end at 310.
        let auto = LayoutGrid { count: None, align: GuideAlign::Min, ..base.clone() };
        assert_eq!(places(&auto, [300.0, 50.0]).len(), 5);
        assert!(places(&LayoutGrid { count: None, ..base.clone() }, [300.0, 50.0]).is_empty(), "stretching ones need a number");
        assert!(places(&base, [30.0, 50.0]).is_empty(), "no room");
        let rows = LayoutGrid { kind: GuideKind::Rows, ..base };
        assert_eq!(rows.stripes([10.0, 300.0])[0], (false, 20.0, 100.0));
    }

    #[test]
    fn squares_cover_the_frame_and_have_a_limit() {
        let grid = LayoutGrid { kind: GuideKind::Grid, size: 10.0, offset: 0.0, ..LayoutGrid::default() };
        let lines = grid.stripes([30.0, 20.0]);
        assert_eq!(lines.iter().filter(|l| l.0).count(), 4);
        assert_eq!(lines.iter().filter(|l| !l.0).count(), 3);
        assert!(LayoutGrid { size: 0.5, ..grid.clone() }.stripes([1e6, 1e6]).len() <= 4000);
        assert!(LayoutGrid { size: 0.0, ..grid }.stripes([1e6, 1e6]).is_empty());
    }
}
