//! Letters as paths.

use super::{GlyphRun, Layout};
use kurbo::{Affine, BezPath, Point};
use skrifa::{
    MetadataProvider,
    instance::{LocationRef, NormalizedCoord, Size},
    outline::{DrawSettings, OutlinePen},
};

struct Pen {
    path: BezPath,
    place: Affine,
}

impl Pen {
    fn at(&self, x: f32, y: f32) -> Point {
        self.place * Point::new(x.into(), y.into())
    }
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.at(x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.at(x, y));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.path.quad_to(self.at(cx, cy), self.at(x, y));
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.path.curve_to(self.at(ax, ay), self.at(bx, by), self.at(x, y));
    }
    fn close(&mut self) {
        self.path.close_path();
    }
}

/// Every letter and rule of a layout as one non-zero path.
pub fn outline(layout: &Layout) -> BezPath {
    let mut out = BezPath::new();
    for run in &layout.runs {
        out.extend(outline_run(layout, run));
    }
    for rule in &layout.rules {
        out.extend(kurbo::Shape::to_path(&rule.rect(), 0.1));
    }
    out
}

/// The letters of one run as a non-zero path.
pub fn outline_run(layout: &Layout, run: &GlyphRun) -> BezPath {
    // Font outlines point up; the page points down.
    let places = layout.glyphs_of(run).iter().map(|g| (g.id, Affine::new([1.0, 0.0, 0.0, -1.0, g.x.into(), g.y.into()])));
    draw(run, Size::new(run.size), places)
}

/// One letter of a run in units of the font size, pointing up.
pub fn outline_glyph(run: &GlyphRun, id: u32) -> BezPath {
    let Ok(font) = skrifa::FontRef::from_index(run.font.data.as_ref(), run.font.index) else { return BezPath::new() };
    let units = font.metrics(Size::unscaled(), LocationRef::default()).units_per_em;
    draw(run, Size::unscaled(), std::iter::once((id, Affine::scale(1.0 / f64::from(units.max(1))))))
}

fn draw(run: &GlyphRun, size: Size, places: impl Iterator<Item = (u32, Affine)>) -> BezPath {
    let mut pen = Pen { path: BezPath::new(), place: Affine::IDENTITY };
    let Ok(font) = skrifa::FontRef::from_index(run.font.data.as_ref(), run.font.index) else { return pen.path };
    let coords: Vec<NormalizedCoord> = run.coords.iter().map(|c| NormalizedCoord::from_bits(*c)).collect();
    let glyphs = font.outline_glyphs();
    let slant = run.skew.map_or(0.0, |degrees| f64::from(degrees).to_radians().tan());
    for (id, place) in places {
        let Some(shape) = glyphs.get(skrifa::GlyphId::new(id)) else { continue };
        pen.place = place * Affine::new([1.0, 0.0, slant, 1.0, 0.0, 0.0]);
        let _ = shape.draw(DrawSettings::unhinted(size, LocationRef::new(&coords)), &mut pen);
    }
    pen.path
}
