//! Text layout. Measuring, drawing and caret movement all read the same [`Layout`].

mod cache;
pub mod edit;
mod fonts;
mod kept;
mod outline;
mod shape;

pub use cache::Texts;
pub use fonts::{Fonts, attributes, style_name};
pub use kept::{Letter, Letters};
pub use outline::{outline, outline_glyph, outline_run};
pub(crate) use shape::{line_height, spacing};
pub use shape::{Limits, layout};

use parley::FontData;
use std::ops::Range;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    /// Index of the cluster it draws, or [`Glyph::ADDED`].
    pub cluster: u32,
}

impl Glyph {
    /// Bullets, numbers and ellipses stand for no character of the text.
    pub const ADDED: u32 = u32::MAX;
}

/// Glyphs that share a font face, size and style.
#[derive(Debug, Clone)]
pub struct GlyphRun {
    pub font: FontData,
    pub size: f32,
    pub coords: Arc<[i16]>,
    pub embolden: bool,
    /// Degrees of slant added to an upright face.
    pub skew: Option<f32>,
    /// 0 for the block's own style, otherwise one more than the index of the run.
    pub style: u16,
    pub glyphs: Range<u32>,
}

impl GlyphRun {
    /// Whether the letters bring their own colors, as emoji do.
    pub fn has_colors(&self) -> bool {
        use skrifa::raw::{TableProvider, types::Tag};
        let Ok(font) = skrifa::FontRef::from_index(self.font.data.as_ref(), self.font.index) else { return false };
        [b"COLR", b"CBDT", b"sbix", b"SVG "].iter().any(|tag| font.data_for_tag(Tag::new(tag)).is_some())
    }
}

/// One user-perceived character. Offsets count UTF-16 units, as the format and browsers do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cluster {
    pub start: u32,
    pub end: u32,
    pub line: u32,
    pub x: f32,
    pub advance: f32,
    pub rtl: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineBox {
    pub top: f32,
    pub height: f32,
    pub baseline: f32,
    pub x: f32,
    /// Width without the spaces that hang past the end.
    pub width: f32,
    pub start: u32,
    pub end: u32,
    /// The line ends its paragraph.
    pub last: bool,
}

/// An underline or a strikethrough.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rule {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub thickness: f32,
    pub style: u16,
}

impl Rule {
    pub fn rect(&self) -> kurbo::Rect {
        let (x, y) = (f64::from(self.x), f64::from(self.y));
        kurbo::Rect::new(x, y, x + f64::from(self.width), y + f64::from(self.thickness))
    }
}

#[derive(Debug, Clone, Default)]
pub struct Layout {
    pub size: [f32; 2],
    pub glyphs: Vec<Glyph>,
    pub runs: Vec<GlyphRun>,
    pub clusters: Vec<Cluster>,
    pub lines: Vec<LineBox>,
    pub rules: Vec<Rule>,
    /// A family the text asks for is not installed.
    pub substituted: bool,
    /// Characters no available font can draw.
    pub missing: u32,
    pub truncated: bool,
}

impl Layout {
    pub fn glyphs_of(&self, run: &GlyphRun) -> &[Glyph] {
        &self.glyphs[run.glyphs.start as usize..run.glyphs.end as usize]
    }

    /// Caret position before the character at `index`: x, top and height.
    pub fn caret(&self, index: u32) -> [f32; 3] {
        let line = self.line_of(index);
        let Some(l) = self.lines.get(line) else { return [0.0; 3] };
        let on_line = |c: &&Cluster| c.line as usize == line;
        let x = match self.clusters.iter().filter(on_line).find(|c| (c.start..c.end).contains(&index)) {
            Some(c) if c.rtl => c.x + c.advance,
            Some(c) => c.x,
            None => match self.clusters.iter().filter(on_line).filter(|c| c.end <= index).max_by_key(|c| c.end) {
                Some(c) if c.rtl => c.x,
                Some(c) => c.x + c.advance,
                None => l.x,
            },
        };
        [x, l.top, l.height]
    }

    /// The line a caret at `index` stands on. A soft wrap belongs to the line it starts.
    pub fn line_of(&self, index: u32) -> usize {
        self.lines.partition_point(|line| line.start <= index).saturating_sub(1)
    }

    /// The caret index nearest to a point.
    pub fn index_at(&self, x: f32, y: f32) -> u32 {
        let line = self.lines.partition_point(|l| l.top <= y).saturating_sub(1);
        self.index_on_line(line, x)
    }

    pub fn index_on_line(&self, line: usize, x: f32) -> u32 {
        let Some(l) = self.lines.get(line) else { return 0 };
        let candidates = self.clusters.iter().filter(|c| c.line as usize == line).flat_map(|c| {
            let (left, right) = if c.rtl { (c.end, c.start) } else { (c.start, c.end) };
            [(c.x, left), (c.x + c.advance, right)]
        });
        // A caret after a soft wrap would jump to the next line, so it stops before the last space.
        let limit = if l.last { l.end } else { l.end.saturating_sub(1).max(l.start) };
        candidates
            .filter(|(_, index)| *index <= limit)
            .min_by(|a, b| (a.0 - x).abs().total_cmp(&(b.0 - x).abs()))
            .map_or(l.start, |(_, index)| index)
    }

    /// Rectangles covering a range: x, y, width, height.
    pub fn selection(&self, start: u32, end: u32) -> Vec<[f32; 4]> {
        let mut out: Vec<[f32; 4]> = Vec::new();
        for (index, line) in self.lines.iter().enumerate() {
            if line.start >= end || (line.end < start) {
                continue;
            }
            let covered = self.clusters.iter().filter(|c| c.line as usize == index && c.start < end && c.end > start);
            let (mut left, mut right) = (f32::MAX, f32::MIN);
            for c in covered {
                left = left.min(c.x);
                right = right.max(c.x + c.advance);
            }
            // Show that the paragraph break itself is selected.
            if line.last && (start..end).contains(&line.end) {
                let edge = if right > left { right } else { line.x };
                left = left.min(edge);
                right = edge + line.height * 0.25;
            }
            if right > left {
                out.push([left, line.top, right - left, line.height]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
