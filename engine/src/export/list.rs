//! What a drawing consists of, in the terms SVG and PDF share.

use crate::{
    id::Id,
    node::{Blend, Rgba, Text},
};
use kurbo::{Affine, BezPath, Rect, Shape as _};
use std::{ops::Range, sync::Arc};

pub enum Item {
    Group(Box<Group>),
    Fill(Fill),
    Letters(Letters),
    Picture(Picture),
}

pub struct Fill {
    pub path: BezPath,
    pub even_odd: bool,
    pub ink: Ink,
    pub blend: Blend,
    /// Drawn along the path instead of inside it. Only drawings that move have these.
    pub pen: Option<Pen>,
}

/// A line that can grow and draw itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Pen {
    pub line: kurbo::Stroke,
    /// The share of each subpath that is drawn, from where to where.
    pub trim: [f32; 2],
}

/// Runs of a text layer on one line that look alike.
pub struct Letters {
    pub text: Arc<crate::text::Layout>,
    pub runs: Range<usize>,
    pub characters: Text,
    pub family: Text,
    pub weight: u16,
    pub italic: bool,
    pub ink: Ink,
    pub blend: Blend,
}

impl Letters {
    pub fn runs(&self) -> &[crate::text::GlyphRun] {
        &self.text.runs[self.runs.clone()]
    }
}

/// An encoded picture. `place` leads from its pixels to the group it is in.
#[derive(Clone)]
pub struct Picture {
    pub bytes: Arc<[u8]>,
    pub size: [u32; 2],
    pub place: Affine,
    pub opacity: f32,
}

pub enum Ink {
    Solid(Rgba),
    /// Along the middle of the unit square, or from its middle to its edge. `place` leads from
    /// that square to the group.
    Gradient { radial: bool, stops: Vec<(f32, Rgba)>, place: Affine },
    Tiles(Picture),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    pub offset: [f32; 2],
    pub deviation: f64,
    pub color: Rgba,
    /// Shown below the content too, where that is transparent.
    pub behind: bool,
}

pub struct Group {
    pub name: Option<Text>,
    /// The layer this stands for, when it moves on its own and is drawn apart.
    pub layer: Option<Id>,
    pub place: Affine,
    pub opacity: f32,
    pub blend: Blend,
    /// Outlines to stay within, in the group's own coordinates.
    pub clips: Vec<(BezPath, bool)>,
    /// Content whose alpha, or brightness, hides parts of the group.
    pub mask: Option<(Vec<Item>, bool)>,
    pub blur: f64,
    pub shadows: Vec<Shadow>,
    pub items: Vec<Item>,
}

impl Default for Group {
    fn default() -> Self {
        Self {
            name: None,
            layer: None,
            place: Affine::IDENTITY,
            opacity: 1.0,
            blend: Blend::PassThrough,
            clips: Vec::new(),
            mask: None,
            blur: 0.0,
            shadows: Vec::new(),
            items: Vec::new(),
        }
    }
}

impl Group {
    /// Only a place for its items, without a look of its own.
    pub fn is_plain(&self) -> bool {
        self.opacity >= 1.0
            && matches!(self.blend, Blend::PassThrough | Blend::Normal)
            && self.clips.is_empty()
            && self.mask.is_none()
            && self.blur <= 0.0
            && self.shadows.is_empty()
    }

    pub fn clipped(path: BezPath, even_odd: bool, items: Vec<Item>) -> Item {
        Item::Group(Box::new(Self { clips: vec![(path, even_odd)], items, ..Self::default() }))
    }
}

/// A box around everything items draw, before blurs. Letters count generously.
pub fn reach(items: &[Item], at: Affine) -> Option<Rect> {
    let one = |item: &Item| -> Option<Rect> {
        match item {
            Item::Group(group) => {
                let inner = reach(&group.items, at * group.place)?;
                let soft = group.shadows.iter().map(|s| s.deviation * 3.0 + f64::from(s.offset[0].abs().max(s.offset[1].abs())));
                let room = soft.fold(group.blur * 3.0, f64::max) * at.determinant().abs().sqrt();
                Some(inner.inflate(room, room))
            }
            Item::Fill(fill) => Some(at.transform_rect_bbox(fill.path.bounding_box())),
            Item::Picture(p) => {
                Some((at * p.place).transform_rect_bbox(Rect::new(0.0, 0.0, p.size[0].into(), p.size[1].into())))
            }
            Item::Letters(letters) => {
                let runs = letters.runs();
                let list = letters.text.glyphs.get(runs.first()?.glyphs.start as usize..runs.last()?.glyphs.end as usize)?;
                let room = f64::from(runs[0].size) * 2.0;
                let points = list.iter().map(|g| Rect::from_center_size((f64::from(g.x), f64::from(g.y)), (room * 2.0, room * 2.0)));
                Some(at.transform_rect_bbox(points.reduce(|a, b| a.union(b))?))
            }
        }
    };
    items.iter().filter_map(one).reduce(|a, b| a.union(b))
}
