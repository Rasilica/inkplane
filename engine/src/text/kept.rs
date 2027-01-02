//! Fonts made of the letters a document keeps. Figma stores how each text looked, so a text whose
//! font is not here is shown with its own letters and can still be edited with them.

use super::{Fonts, attributes};
use crate::node::Font;
use kurbo::{BezPath, CubicBez, PathEl, Point, Shape as _};
use parley::fontique::{Blob, FontInfoOverride};
use std::collections::BTreeMap;

const UNITS: f64 = 4096.0;
/// How far a curve may move when it becomes one of this format, in sizes.
const ACCURACY: f64 = 0.000_2;
/// Contours and points of a letter are counted in 16 bits.
const MOST_POINTS: usize = 30_000;
/// The table of pairs counts its bytes in 16 bits.
const MOST_PAIRS: usize = 10_000;

/// A letter in units of the font size, pointing up.
#[derive(Debug, Clone, Default)]
pub struct Letter {
    pub advance: f32,
    pub outline: BezPath,
}

#[derive(Debug, Clone, Default)]
pub struct Letters {
    pub letters: BTreeMap<char, Letter>,
    /// What two letters next to each other add to the advance of the first.
    pub pairs: BTreeMap<(char, char), f32>,
    /// Ascent and descent.
    pub lines: Option<[f32; 2]>,
}

/// Names that begin with a dot are not listed for designers.
fn hidden_name(font: &Font) -> String {
    format!(".kept {} {}", font.family, font.style)
}

impl Fonts {
    /// Show texts in `font` with these letters as long as the font is missing.
    pub fn keep(&mut self, font: &Font, letters: &Letters) {
        let name = hidden_name(font);
        let (weight, width, style) = attributes(&font.style);
        let info = FontInfoOverride { family_name: Some(&name), width: Some(width), style: Some(style), weight: Some(weight), ..FontInfoOverride::default() };
        if self.fonts.collection.register_fonts(Blob::from(file(letters)), Some(info)).is_empty() {
            return;
        }
        self.kept.insert(font.clone(), name);
        self.changed();
    }

    /// The family that stands for a missing one.
    pub(super) fn kept(&mut self, font: &Font) -> Option<String> {
        if self.kept.is_empty() || self.has(&font.family) { None } else { self.kept.get(font).cloned() }
    }
}

#[derive(Default)]
struct Out(Vec<u8>);

impl Out {
    fn u16(&mut self, values: &[u16]) -> &mut Self {
        values.iter().for_each(|v| self.0.extend(v.to_be_bytes()));
        self
    }

    fn i16(&mut self, values: &[i16]) -> &mut Self {
        values.iter().for_each(|v| self.0.extend(v.to_be_bytes()));
        self
    }

    fn u32(&mut self, values: &[u32]) -> &mut Self {
        values.iter().for_each(|v| self.0.extend(v.to_be_bytes()));
        self
    }
}

fn units(value: f64) -> i16 {
    (value * UNITS).round() as i16
}

/// Points of each contour and whether the curve goes through them.
fn contours(path: &BezPath) -> Vec<Vec<(i16, i16, bool)>> {
    let mut out: Vec<Vec<(i16, i16, bool)>> = Vec::new();
    let mut at = Point::ZERO;
    for element in path.elements() {
        let to = |p: Point, on| (units(p.x), units(p.y), on);
        if let PathEl::MoveTo(p) = element {
            out.push(vec![to(*p, true)]);
        }
        let Some(line) = out.last_mut() else { continue };
        match *element {
            PathEl::MoveTo(_) | PathEl::ClosePath => {}
            PathEl::LineTo(p) => line.push(to(p, true)),
            PathEl::QuadTo(a, p) => line.extend([to(a, false), to(p, true)]),
            PathEl::CurveTo(a, b, p) => {
                let curve = CubicBez::new(at, a, b, p);
                line.extend(curve.to_quads(ACCURACY).flat_map(|(.., q)| [to(q.p1, false), to(q.p2, true)]));
            }
        }
        at = element.end_point().unwrap_or(at);
    }
    for line in &mut out {
        line.dedup();
        if line.len() > 1 && line.first() == line.last() {
            line.pop();
        }
    }
    out.retain(|line| line.len() > 2);
    out
}

fn glyph(path: &BezPath) -> Vec<u8> {
    let lines = contours(path);
    let points: Vec<_> = lines.iter().flatten().copied().collect();
    if points.is_empty() || points.len() > MOST_POINTS {
        return Vec::new();
    }
    let range = |of: fn(&(i16, i16, bool)) -> i16| (points.iter().map(of).min().unwrap_or(0), points.iter().map(of).max().unwrap_or(0));
    let ((x0, x1), (y0, y1)) = (range(|p| p.0), range(|p| p.1));
    let mut out = Out::default();
    out.i16(&[lines.len() as i16, x0, y0, x1, y1]);
    let mut end = 0;
    for line in &lines {
        end += line.len();
        out.u16(&[(end - 1) as u16]);
    }
    out.u16(&[0]);
    out.0.extend(points.iter().map(|p| u8::from(p.2)));
    for of in [|p: &(i16, i16, bool)| p.0, |p: &(i16, i16, bool)| p.1] {
        let mut last = 0i16;
        for point in &points {
            out.i16(&[of(point).wrapping_sub(last)]);
            last = of(point);
        }
    }
    out.0.resize(out.0.len().next_multiple_of(4), 0);
    out.0
}

/// A TrueType file with the tables that laying out, drawing and embedding need.
fn file(kept: &Letters) -> Vec<u8> {
    let (mut glyf, mut loca, mut hmtx, mut cmap) = (Vec::new(), Out::default(), Out::default(), Out::default());
    // The first glyph stands for characters that the font lacks.
    loca.u32(&[0, 0]);
    hmtx.u16(&[(UNITS / 2.0) as u16, 0]);
    let count = kept.letters.len().min(usize::from(u16::MAX) - 1);
    cmap.u16(&[0, 1, 3, 10]).u32(&[12]).u16(&[12, 0]).u32(&[16 + 12 * count as u32, 0, count as u32]);
    let mut numbers = BTreeMap::new();
    for (index, (c, letter)) in (1u16..).zip(kept.letters.iter().take(count)) {
        glyf.extend(glyph(&letter.outline));
        loca.u32(&[glyf.len() as u32]);
        let left = letter.outline.bounding_box().x0;
        hmtx.u16(&[(f64::from(letter.advance) * UNITS).round() as u16]).i16(&[units(left)]);
        cmap.u32(&[u32::from(*c), u32::from(*c), index.into()]);
        numbers.insert(*c, index);
    }
    let pairs: Vec<_> = kept.pairs.iter().filter_map(|((a, b), by)| Some((*numbers.get(a)?, *numbers.get(b)?, units((*by).into())))).filter(|p| p.2 != 0).take(MOST_PAIRS).collect();
    let mut kern = Out::default();
    let (most, steps) = (1u16 << pairs.len().max(1).ilog2(), pairs.len().max(1).ilog2() as u16);
    kern.u16(&[0, 1, 0, 14 + 6 * pairs.len() as u16, 1, pairs.len() as u16, most.wrapping_mul(6), steps, (pairs.len() as u16).wrapping_sub(most).wrapping_mul(6)]);
    pairs.iter().for_each(|(a, b, by)| _ = kern.u16(&[*a, *b]).i16(&[*by]));

    let [up, down] = kept.lines.unwrap_or([0.95, 0.25]).map(|v| units(v.into()));
    let capital = "HEIZTFL".chars().find_map(|c| kept.letters.get(&c)).map_or(0.7, |l| l.outline.bounding_box().y1);
    let mut head = Out::default();
    head.u32(&[0x1_0000, 0, 0, 0x5F0F_3CF5]).u16(&[0, UNITS as u16]).u32(&[0; 4]).i16(&[0, -down, UNITS as i16, up]).u16(&[0, 8]).i16(&[2, 1, 0]);
    let mut hhea = Out::default();
    hhea.u32(&[0x1_0000]).i16(&[up, -down, 0, UNITS as i16, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]).u16(&[count as u16 + 1]);
    let mut maxp = Out::default();
    maxp.u32(&[0x1_0000]).u16(&[count as u16 + 1, u16::MAX, u16::MAX, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]);
    let mut os2 = Out::default();
    let part = |share: f64| units(share);
    os2.u16(&[4]).i16(&[part(0.5)]).u16(&[400, 5, 0]).i16(&[part(0.6), part(0.6), 0, part(0.1), part(0.6), part(0.6), 0, part(0.4), part(0.05), part(0.3), 0]);
    os2.u16(&[0; 5]).u32(&[0; 4]).u32(&[0]).u16(&[0x40, 0, u16::MAX]).i16(&[up, -down, 0, up, down]).u32(&[0, 0]).i16(&[part(capital * 0.72), part(capital)]).u16(&[0, 32, 2]);
    let mut post = Out::default();
    post.u32(&[0x3_0000, 0]).i16(&[part(-0.1), part(0.05)]).u32(&[0; 5]);

    let mut name = Out::default();
    name.u16(&[0, 0, 6]);

    let tables = [(b"OS/2", os2.0), (b"cmap", cmap.0), (b"glyf", glyf), (b"head", head.0), (b"hhea", hhea.0), (b"hmtx", hmtx.0), (b"kern", kern.0), (b"loca", loca.0), (b"maxp", maxp.0), (b"name", name.0), (b"post", post.0)];
    let mut out = Out::default();
    let count = tables.len() as u16;
    out.u32(&[0x1_0000]).u16(&[count, 128, 3, count * 16 - 128]);
    let mut at = 12 + 16 * tables.len();
    for (tag, data) in &tables {
        out.0.extend(*tag);
        out.u32(&[0, at as u32, data.len() as u32]);
        at += data.len().next_multiple_of(4);
    }
    for (_, data) in tables {
        out.0.extend(data);
        out.0.resize(out.0.len().next_multiple_of(4), 0);
    }
    out.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        node::{Length, Style, TextBlock, Unit},
        text::{Limits, layout, outline_run},
    };
    use kurbo::Rect;
    use std::sync::Arc;

    fn letter(advance: f32, height: f64) -> Letter {
        let outline = if height > 0.0 { Rect::new(0.1, 0.0, 0.5, height).to_path(0.1) } else { BezPath::new() };
        Letter { advance, outline }
    }

    #[test]
    fn a_missing_font_is_replaced_by_the_letters_of_the_document() {
        let letters = Letters {
            letters: [('H', letter(0.6, 0.75)), ('i', letter(0.3, 0.5)), (' ', letter(0.25, 0.0)), ('글', letter(1.0, 0.8))].into(),
            pairs: [(('H', 'i'), -0.05)].into(),
            lines: Some([0.9, 0.3]),
        };
        let font = Font { family: "Gone Grotesk".into(), style: "Bold".into() };
        let mut fonts = Fonts::new(false);
        fonts.add(include_bytes!("../../assets/fonts/Inter.ttf").to_vec());
        fonts.keep(&font, &letters);
        assert!(!fonts.has("Gone Grotesk") && fonts.families().iter().all(|name| !name.contains("Gone")));
        let style = |line_height| Style { font: font.clone(), size: 100.0, line_height, ..Style::default() };
        let block = |text: &str, line_height| TextBlock { characters: text.into(), style: Arc::new(style(line_height)), ..TextBlock::default() };
        let out = layout(&mut fonts, &block("Hi 글", Length::AUTO), Limits::default());
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.1, "{a} {b}");
        near(out.size[0], 60.0 - 5.0 + 30.0 + 25.0 + 100.0);
        near(out.lines[0].height, 120.0);
        near(out.lines[0].baseline, 90.0);
        assert!(out.substituted && out.missing == 0);
        let drawn = out.runs.iter().map(|r| outline_run(&out, r).bounding_box()).reduce(|a, b| a.union(b)).unwrap();
        assert!((drawn.x0 - 10.0).abs() < 0.1 && (drawn.y0 - 10.0).abs() < 0.1 && !out.runs[0].embolden, "{drawn:?}");
        // A letter that no text has comes from another font.
        let more = layout(&mut fonts, &block("Ha", Length { value: 100.0, unit: Unit::Percent }), Limits::default());
        assert!(more.runs.len() == 2 && more.missing == 0);
    }

    #[test]
    fn curves_of_both_kinds_keep_their_shape() {
        let round = kurbo::Circle::new((0.5, 0.4), 0.3).to_path(1e-4);
        let kept = Letters { letters: [('o', Letter { advance: 1.0, outline: round.clone() })].into(), ..Letters::default() };
        let data = file(&kept);
        let font = skrifa::FontRef::new(&data).unwrap();
        use skrifa::MetadataProvider as _;
        let id = font.charmap().map('o').unwrap();
        assert_eq!(font.metrics(skrifa::instance::Size::new(1.0), skrifa::instance::LocationRef::default()).units_per_em, UNITS as u16);
        assert_eq!(id.to_u32(), 1);
        assert!(glyph(&round).len() > 40 && contours(&round)[0].iter().any(|p| !p.2));
    }
}
