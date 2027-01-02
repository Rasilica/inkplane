//! Writing drawings as the pages of a PDF, with text that can be selected.

use super::list::*;
use crate::{
    color::within,
    node::{Blend, Profile, Rgba},
    text::{Glyph, GlyphRun, outline_run},
};
use krilla::{
    Data, Document, SerializeSettings,
    blend::BlendMode,
    color::rgb,
    geom::{Path, PathBuilder, Point, Size, Transform},
    image::Image,
    mask::{Mask, MaskType},
    metadata::Metadata,
    num::NormalizedF32,
    page::PageSettings,
    paint::{self, FillRule, LinearGradient, Paint, Pattern, RadialGradient, SpreadMethod, Stop},
    surface::Surface,
    text::{Font, GlyphId, KrillaGlyph, Tag},
};
use kurbo::{Affine, BezPath, PathEl, Rect};
use rustc_hash::FxHashMap;
use skrifa::MetadataProvider;
use std::sync::Arc;

/// Longest side of a page. Readers refuse more.
pub const MAX_PAGE: f64 = 14_400.0;

type FontKey = (u64, u32, Arc<[i16]>);

#[derive(Default)]
struct Files {
    fonts: FxHashMap<FontKey, Option<Font>>,
    /// Pictures by the address of their bytes.
    images: FxHashMap<usize, Option<Image>>,
}

/// Each page is a list of items and the area it shows.
pub fn write(pages: &[(Vec<Item>, Rect)], title: &str, profile: Profile) -> Result<Vec<u8>, String> {
    let mut document = Document::new_with(SerializeSettings::default());
    document.set_metadata(Metadata::new().title(title.to_owned()).creator("Inkplane".to_owned()));
    let mut files = Files::default();
    for (items, area) in pages {
        let shrink = (MAX_PAGE / area.width().max(area.height())).min(1.0);
        let settings = PageSettings::from_wh((area.width() * shrink) as f32, (area.height() * shrink) as f32);
        let settings = settings.ok_or("the layer has no size")?;
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        let at = Affine::scale(shrink) * Affine::translate(-area.origin().to_vec2());
        Writer { surface: &mut surface, files: &mut files, profile }.items(items, at);
        surface.finish();
        page.finish();
    }
    document.finish().map_err(|e| format!("the PDF could not be written: {e:?}"))
}

struct Writer<'a, 'b> {
    surface: &'a mut Surface<'b>,
    files: &'a mut Files,
    /// What the numbers of the colors mean.
    profile: Profile,
}

fn transform(m: Affine) -> Transform {
    let [a, b, c, d, e, f] = m.as_coeffs().map(|v| v as f32);
    Transform::from_row(a, b, c, d, e, f)
}

fn part(v: f32) -> NormalizedF32 {
    NormalizedF32::new(v.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE)
}

fn color(c: Rgba, profile: Profile) -> rgb::Color {
    let [r, g, b, _] = within(c, profile, Profile::Srgb).0.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    rgb::Color::new(r, g, b)
}

fn rule(even_odd: bool) -> FillRule {
    if even_odd { FillRule::EvenOdd } else { FillRule::NonZero }
}

fn outline(path: &BezPath) -> Option<Path> {
    let mut out = PathBuilder::new();
    let xy = |p: kurbo::Point| (p.x as f32, p.y as f32);
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => out.move_to(xy(p).0, xy(p).1),
            PathEl::LineTo(p) => out.line_to(xy(p).0, xy(p).1),
            PathEl::QuadTo(a, p) => out.quad_to(xy(a).0, xy(a).1, xy(p).0, xy(p).1),
            PathEl::CurveTo(a, b, p) => out.cubic_to(xy(a).0, xy(a).1, xy(b).0, xy(b).1, xy(p).0, xy(p).1),
            PathEl::ClosePath => out.close(),
        }
    }
    out.finish()
}

fn mode(blend: Blend) -> Option<BlendMode> {
    Some(match blend {
        Blend::PassThrough | Blend::Normal => return None,
        // PDF has neither of the linear modes; these are the nearest.
        Blend::LinearBurn | Blend::Multiply => BlendMode::Multiply,
        Blend::LinearDodge | Blend::Screen => BlendMode::Screen,
        Blend::Darken => BlendMode::Darken,
        Blend::ColorBurn => BlendMode::ColorBurn,
        Blend::Lighten => BlendMode::Lighten,
        Blend::ColorDodge => BlendMode::ColorDodge,
        Blend::Overlay => BlendMode::Overlay,
        Blend::SoftLight => BlendMode::SoftLight,
        Blend::HardLight => BlendMode::HardLight,
        Blend::Difference => BlendMode::Difference,
        Blend::Exclusion => BlendMode::Exclusion,
        Blend::Hue => BlendMode::Hue,
        Blend::Saturation => BlendMode::Saturation,
        Blend::Color => BlendMode::Color,
        Blend::Luminosity => BlendMode::Luminosity,
    })
}

impl Files {
    fn image(&mut self, picture: &Picture) -> Option<Image> {
        let key = picture.bytes.as_ptr() as usize;
        let read = || {
            let data: Data = picture.bytes.to_vec().into();
            match &*picture.bytes {
                [0xFF, 0xD8, ..] => Image::from_jpeg(data, true),
                [b'G', b'I', b'F', ..] => Image::from_gif(data, true),
                [b'R', b'I', b'F', b'F', ..] => Image::from_webp(data, true),
                _ => Image::from_png(data, true),
            }
            .ok()
        };
        self.images.entry(key).or_insert_with(read).clone()
    }

    fn font(&mut self, run: &GlyphRun) -> Option<Font> {
        let key = (run.font.data.id(), run.font.index, run.coords.clone());
        let read = || {
            let place = user_coords(run)?;
            let bytes: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(run.font.data.clone());
            Font::new_variable(bytes.into(), run.font.index, &place)
        };
        self.fonts.entry(key).or_insert_with(read).clone()
    }
}

/// Settings of a variable font as its axes count, found from the normalized ones.
/// None when its licence bits forbid embedding.
fn user_coords(run: &GlyphRun) -> Option<Vec<(Tag, f32)>> {
    use skrifa::raw::TableProvider;
    const RESTRICTED: u16 = 0x0002;
    let font = skrifa::FontRef::from_index(run.font.data.as_ref(), run.font.index).ok()?;
    if font.os2().is_ok_and(|os2| os2.fs_type() & 0x000F == RESTRICTED) {
        return None;
    }
    let axes = font.axes();
    let find = |(index, axis): (usize, skrifa::Axis)| {
        let target = run.coords.get(index).copied().unwrap_or(0);
        let (mut low, mut high) = (axis.min_value(), axis.max_value());
        if target == 0 {
            return (Tag::new(&axis.tag().to_be_bytes()), axis.default_value());
        }
        for _ in 0..24 {
            let middle = (low + high) / 2.0;
            let here = axes.location([(axis.tag(), middle)]).coords().get(index).map_or(0, |c| c.to_bits());
            if here < target { low = middle } else { high = middle }
        }
        // Whole numbers are what designers set.
        let found = if (high - high.round()).abs() < 0.05 { high.round() } else { high };
        (Tag::new(&axis.tag().to_be_bytes()), found)
    };
    Some(axes.iter().enumerate().map(find).collect())
}

impl Writer<'_, '_> {
    fn items(&mut self, items: &[Item], at: Affine) {
        for item in items {
            match item {
                Item::Group(group) => self.group(group, at),
                Item::Fill(fill) => {
                    if let Some(path) = outline(&(at * fill.path.clone())) {
                        self.painted(&fill.ink, fill.even_odd, fill.blend, at, |w| w.surface.draw_path(&path));
                    }
                }
                Item::Letters(letters) => self.letters(letters, at),
                Item::Picture(picture) => self.picture(picture, at),
            }
        }
    }

    fn picture(&mut self, picture: &Picture, at: Affine) {
        let [w, h] = picture.size.map(|v| v as f32);
        let (Some(image), Some(size)) = (self.files.image(picture), Size::from_wh(w, h)) else { return };
        self.surface.push_transform(&transform(at * picture.place));
        self.surface.push_opacity(part(picture.opacity));
        self.surface.draw_image(image, size);
        self.surface.pop();
        self.surface.pop();
    }

    fn group(&mut self, group: &Group, at: Affine) {
        let at = at * group.place;
        let mut open = 0;
        if let Some(mode) = mode(group.blend) {
            self.surface.push_blend_mode(mode);
            open += 1;
        }
        if group.opacity < 1.0 {
            self.surface.push_opacity(part(group.opacity));
            open += 1;
        } else if open > 0 {
            self.surface.push_isolated();
            open += 1;
        }
        if let Some((items, luminance)) = &group.mask {
            let mut builder = self.surface.stream_builder();
            let mut surface = builder.surface();
            Writer { surface: &mut surface, files: self.files, profile: self.profile }.items(items, at);
            surface.finish();
            let stream = builder.finish();
            let kind = if *luminance { MaskType::Luminosity } else { MaskType::Alpha };
            self.surface.push_mask(Mask::new(stream, kind));
            open += 1;
        }
        for (path, even_odd) in &group.clips {
            // An empty outline lets nothing through.
            let Some(path) = outline(&(at * path.clone())) else {
                (0..open).for_each(|_| self.surface.pop());
                return;
            };
            self.surface.push_clip_path(&path, &rule(*even_odd));
            open += 1;
        }
        self.items(&group.items, at);
        (0..open).for_each(|_| self.surface.pop());
    }

    /// Select an ink, draw, and leave no blend mode behind.
    fn painted(&mut self, ink: &Ink, even_odd: bool, blend: Blend, at: Affine, draw: impl FnOnce(&mut Self)) {
        let Some((paint, opacity)) = self.ink(ink, at) else { return };
        self.surface.set_fill(Some(paint::Fill { paint, opacity: part(opacity), rule: rule(even_odd) }));
        self.surface.set_stroke(None);
        let mode = mode(blend);
        if let Some(mode) = mode {
            self.surface.push_blend_mode(mode);
        }
        draw(self);
        if mode.is_some() {
            self.surface.pop();
        }
    }

    fn ink(&mut self, ink: &Ink, at: Affine) -> Option<(Paint, f32)> {
        match ink {
            Ink::Solid(c) => Some((color(*c, self.profile).into(), c.0[3])),
            Ink::Gradient { radial, stops, place } => {
                let stops = stops
                    .iter()
                    .map(|(offset, c)| Stop { offset: part(*offset), color: color(*c, self.profile).into(), opacity: part(c.0[3]) })
                    .collect();
                let transform = transform(at * *place);
                let spread_method = SpreadMethod::Pad;
                let paint = if *radial {
                    let (fx, fy, fr, cx, cy, cr) = (0.5, 0.5, 0.0, 0.5, 0.5, 0.5);
                    RadialGradient { fx, fy, fr, cx, cy, cr, transform, spread_method, stops, anti_alias: false }.into()
                } else {
                    let (x1, y1, x2, y2) = (0.0, 0.5, 1.0, 0.5);
                    LinearGradient { x1, y1, x2, y2, transform, spread_method, stops, anti_alias: false }.into()
                };
                Some((paint, 1.0))
            }
            Ink::Tiles(picture) => {
                let [width, height] = picture.size.map(|v| v as f32);
                let image = self.files.image(picture)?;
                let mut builder = self.surface.stream_builder();
                let mut surface = builder.surface();
                surface.draw_image(image, Size::from_wh(width, height)?);
                surface.finish();
                let pattern = Pattern { stream: builder.finish(), transform: transform(at * picture.place), width, height };
                Some((pattern.into(), picture.opacity))
            }
        }
    }

    fn letters(&mut self, letters: &Letters, at: Affine) {
        for run in letters.runs() {
            self.run(letters, run, at);
        }
    }

    fn run(&mut self, letters: &Letters, run: &GlyphRun, at: Affine) {
        let font = self.files.font(run).filter(|_| !run.embolden);
        let Some(font) = font else {
            // Letters of a font that cannot be embedded are drawn as shapes.
            if let Some(path) = outline(&(at * outline_run(&letters.text, run))) {
                self.painted(&letters.ink, false, letters.blend, at, |w| w.surface.draw_path(&path));
            }
            return;
        };
        let list = &letters.text.glyphs[run.glyphs.start as usize..run.glyphs.end as usize];
        let Some(first) = list.first() else { return };
        let (text, glyphs) = shaped(letters, list, run.size);
        let slant = run.skew.map_or(0.0, |degrees| f64::from(degrees).to_radians().tan());
        let origin = Affine::translate((f64::from(first.x), f64::from(first.y)));
        let place = at * origin * Affine::new([1.0, 0.0, -slant, 1.0, 0.0, 0.0]);
        // The ink is given in the page's coordinates, the letters in their own.
        self.surface.push_transform(&transform(place));
        self.painted(&letters.ink, false, letters.blend, place.inverse() * at, |w| {
            w.surface.draw_glyphs(Point::from_xy(0.0, 0.0), &glyphs, font, &text, run.size, false);
        });
        self.surface.pop();
    }
}

/// Glyphs relative to the first one, with the characters each of them stands for.
fn shaped(letters: &Letters, list: &[Glyph], size: f32) -> (String, Vec<KrillaGlyph>) {
    let units: Vec<u16> = letters.characters.encode_utf16().collect();
    let first = list[0];
    let mut text = String::new();
    let mut ranges: FxHashMap<u32, std::ops::Range<usize>> = FxHashMap::default();
    let mut glyphs = Vec::with_capacity(list.len());
    for (i, glyph) in list.iter().enumerate() {
        let range = ranges.get(&glyph.cluster).cloned().unwrap_or_else(|| {
            let cluster = letters.text.clusters.get(glyph.cluster as usize);
            let part = cluster.and_then(|c| units.get(c.start as usize..c.end as usize)).map(String::from_utf16_lossy);
            let from = text.len();
            text.push_str(part.as_deref().filter(|p| !p.is_empty()).unwrap_or(" "));
            ranges.insert(glyph.cluster, from..text.len());
            from..text.len()
        });
        let advance = list.get(i + 1).map_or(0.0, |next| next.x - glyph.x);
        let rise = (first.y - glyph.y) / size;
        glyphs.push(KrillaGlyph::new(GlyphId::new(glyph.id), advance / size, 0.0, rise, 0.0, range, None));
    }
    (text, glyphs)
}
