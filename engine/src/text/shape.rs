use super::fonts::has_pictures;
use super::{Cluster, Fonts, Glyph, GlyphRun, Layout, LineBox, Rule, attributes};
use crate::node::{AlignH, AlignV, Decoration, ListKind, Style, TextBlock, TextCase, TextResize, Unit};
use parley::style::{FontFamily, FontFamilyName, FontVariations, OverflowWrap, StyleProperty};
use parley::{Alignment, AlignmentOptions, FontFeature, FontVariation, IndentOptions};
use std::borrow::Cow;
use std::ops::Range;

/// Space a text block may use. `None` lets it grow.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Limits {
    pub width: Option<f32>,
    pub height: Option<f32>,
}

/// Emoji take one em in Figma, from 0.07 em below the baseline. Ours are that large and that high when
/// the font gives them this many ems and they move by this part of the size.
const EMOJI_ADVANCE: f32 = 1.08;
const EMOJI_MOVE: [f32; 2] = [(1.0 - EMOJI_ADVANCE) / 2.0, -0.133];

/// List items are indented by this many times the font size for each level.
const LIST_INDENT: f32 = 1.5;
const ELLIPSIS: &str = "…";

/// Figma leaves this feature out for Korean. Noto Sans KR widens the spaces between words with it.
const NO_ALTERNATES: &[FontFeature] = &[FontFeature::new(parley::setting::Tag::new(b"calt"), 0)];

/// Stretches of Hangul with the spaces inside them.
fn hangul(text: &str) -> impl Iterator<Item = std::ops::Range<usize>> {
    let is_hangul = |c: char| matches!(c, '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}' | '\u{AC00}'..='\u{D7FF}');
    let mut rest = text.char_indices().peekable();
    std::iter::from_fn(move || {
        let (start, first) = rest.find(|(_, c)| is_hangul(*c))?;
        let mut end = start + first.len_utf8();
        while let Some((at, c)) = rest.next_if(|(_, c)| is_hangul(*c) || c.is_whitespace()) {
            if is_hangul(c) {
                end = at + c.len_utf8();
            }
        }
        Some(start..end)
    })
}

/// Displayed text of one paragraph and where each of its bytes comes from.
struct Display {
    text: String,
    /// UTF-16 offset in the original for every byte, plus the end.
    origin: Vec<u32>,
}

impl Display {
    fn new(source: &str, start: u32, block: &TextBlock) -> Self {
        let mut text = String::with_capacity(source.len());
        let mut origin = Vec::with_capacity(source.len() + 1);
        let mut unit = start;
        let mut word_start = true;
        for c in source.chars() {
            let before = text.len();
            // No font that comes along has the empty box for tasks, but all have a square.
            let c = if c == '☐' { '□' } else { c };
            match style_at(block, unit).case {
                TextCase::Upper => text.extend(c.to_uppercase()),
                TextCase::Lower => text.extend(c.to_lowercase()),
                TextCase::Title if word_start => text.extend(c.to_uppercase()),
                TextCase::SmallCapsForced => text.extend(c.to_lowercase()),
                _ => text.push(c),
            }
            word_start = !c.is_alphanumeric() && c != '\'' && c != '’';
            origin.resize(origin.len() + text.len() - before, unit);
            unit += c.len_utf16() as u32;
        }
        origin.push(unit);
        Self { text, origin }
    }

    fn end(&self) -> u32 {
        self.origin.last().copied().unwrap_or(0)
    }

    /// First byte that shows the character at a UTF-16 offset.
    fn byte(&self, unit: u32) -> usize {
        self.origin.partition_point(|origin| *origin < unit).min(self.text.len())
    }
}

fn style_at(block: &TextBlock, unit: u32) -> &Style {
    let index = block.runs.partition_point(|run| run.start <= unit);
    if index == 0 { &block.style } else { &block.runs[index - 1].style }
}

/// Lay out a block. Lines break between any two Hangul syllables, as they do in Figma.
pub fn layout(fonts: &mut Fonts, block: &TextBlock, limits: Limits) -> Layout {
    let mut out = Layout::default();
    let mut shaper = Shaper { fonts, block, out: &mut out, emoji: Vec::new(), width: limits.width, y: 0.0, below: 0.0, natural: 0.0 };
    let mut start = 0;
    let mut counters: Vec<u32> = Vec::new();
    let mut previous = ListKind::Plain;
    for (index, source) in block.characters.split('\n').enumerate() {
        let line = block.lines.get(index).copied().unwrap_or_default();
        if index > 0 {
            let both_lists = previous != ListKind::Plain && line.list != ListKind::Plain;
            shaper.y += if both_lists { block.list_spacing } else { block.paragraph_spacing };
        }
        let number = count(&mut counters, line.list, line.indent);
        let display = Display::new(source, start, block);
        start = shaper.paragraph(&display, line, number) + 1;
        previous = line.list;
    }
    let (natural, height) = (shaper.natural, shaper.y);
    out.size = [natural, height];
    truncate(fonts, block, limits, &mut out);
    align(block, limits.width.unwrap_or(out.size[0]), &mut out);
    if block.trim {
        let first = style_at(block, 0);
        trim(fonts.metrics(&first.font).cap_height * first.size, &mut out);
    }
    if let Some(height) = limits.height {
        let share = match block.valign {
            AlignV::Top => 0.0,
            AlignV::Center => 0.5,
            AlignV::Bottom => 1.0,
        };
        // Glyphs stay on whole pixels.
        let by = ((height - out.size[1]) * share).round();
        lower(by, &mut out);
    }
    out
}

/// Position of an item among its siblings at the same depth.
fn count(counters: &mut Vec<u32>, list: ListKind, indent: u32) -> u32 {
    if list == ListKind::Plain {
        counters.clear();
        return 0;
    }
    let depth = indent.clamp(1, 32) as usize;
    counters.resize(depth, 0);
    counters[depth - 1] += 1;
    counters[depth - 1]
}

struct Shaper<'a> {
    fonts: &'a mut Fonts,
    block: &'a TextBlock,
    out: &'a mut Layout,
    /// Emoji of the paragraph: their bytes, and how wide their font makes them at a size of one.
    emoji: Vec<(Range<usize>, f32)>,
    width: Option<f32>,
    y: f32,
    /// Room under the baseline of the line before.
    below: f32,
    natural: f32,
}

impl Shaper<'_> {
    /// Returns the UTF-16 offset of the paragraph's end.
    fn paragraph(&mut self, display: &Display, line: crate::node::Line, number: u32) -> u32 {
        let start = display.origin[0];
        let first = style_at(self.block, start);
        let inset = first.size * LIST_INDENT * line.level() as f32;
        let room = self.width.map(|width| (width - inset).max(0.0));
        self.emoji.clear();
        let mut paragraph = self.shape(display);
        self.emoji = emoji(self.block, &mut paragraph, &display.text);
        if !self.emoji.is_empty() {
            paragraph = self.shape(display);
        }
        if self.block.paragraph_indent != 0.0 && inset == 0.0 && start > 0 {
            paragraph.set_text_indent(self.block.paragraph_indent, IndentOptions::default());
        }
        // Lines are stretched as they are broken, so this comes first.
        if self.block.align == AlignH::Justified && room.is_some() {
            paragraph.set_alignment(Alignment::Justify, AlignmentOptions::default());
        }
        paragraph.break_all_lines(room);
        let first_line = self.out.lines.len();
        let runs_before = self.out.runs.len();
        let count = paragraph.len();
        for (index, line) in paragraph.lines().enumerate() {
            self.line(&line, display, inset, index + 1 == count);
        }
        if inset > 0.0 {
            self.marker(first, line, number, inset, first_line, runs_before);
        }
        display.end()
    }

    fn shape(&mut self, display: &Display) -> parley::Layout<u16> {
        let (start, end) = (display.origin[0], display.end());
        let substituted = std::cell::Cell::new(false);
        let mut spans: Vec<(usize, usize, u16, &Style)> = vec![(0, display.text.len(), 0, &self.block.style)];
        for (index, run) in self.block.runs.iter().enumerate() {
            let until = self.block.runs.get(index + 1).map_or(u32::MAX, |next| next.start);
            if run.start < end.max(start + 1) && until > start {
                spans.push((display.byte(run.start), display.byte(until), index as u16 + 1, &run.style));
            }
        }
        let families: Vec<Vec<FontFamilyName>> =
            spans.iter().map(|(.., style)| family_list(self.fonts, style, &substituted)).collect();
        let Fonts { fonts, layouts, .. } = &mut *self.fonts;
        // Fractions of a pixel are kept: the canvas scales freely.
        let mut builder = layouts.ranged_builder(fonts, &display.text, 1.0, false);
        builder.push_default(StyleProperty::OverflowWrap(OverflowWrap::Anywhere));
        for ((from, to, index, style), family) in spans.iter().zip(&families) {
            for property in properties(style, *index, family) {
                if *index == 0 {
                    builder.push_default(property);
                } else if from < to {
                    builder.push(property, *from..*to);
                }
            }
        }
        for (range, advance) in &self.emoji {
            let Some((.., style)) = spans.iter().rfind(|(from, to, ..)| (*from..*to).contains(&range.start)) else { continue };
            builder.push(StyleProperty::FontSize(style.size * EMOJI_ADVANCE / advance), range.clone());
            builder.push(StyleProperty::LetterSpacing(spacing(style) + style.size * (1.0 - EMOJI_ADVANCE)), range.clone());
        }
        for range in hangul(&display.text) {
            builder.push(StyleProperty::FontFeatures(NO_ALTERNATES.into()), range);
        }
        // An empty paragraph is as tall as the style the caret would type with.
        if display.text.is_empty()
            && let (Some((_, _, index, style)), Some(family)) = (spans.last(), families.last())
        {
            for property in properties(style, *index, family) {
                builder.push_default(property);
            }
        }
        let layout = builder.build(&display.text);
        self.out.substituted |= substituted.get();
        layout
    }

    fn line(&mut self, line: &parley::Line<'_, u16>, display: &Display, inset: f32, last: bool) {
        let metrics = line.metrics();
        let index = self.out.lines.len() as u32;
        let (above, below) = self.leading(line, display);
        // From one baseline to the next is the height of the lower line, whatever is above it.
        let baseline = self.y + if index == 0 { above } else { above + below - self.below };
        // Glyphs stand on whole pixels.
        let foot = baseline.round();
        let left = inset + metrics.offset.max(metrics.indent);
        let mut x = left;
        // No rule runs under the space where a line was broken.
        let shown = line.text_range().start + display.text[line.text_range()].trim_end().len();
        for run in line.runs() {
            let mut open: Option<u16> = None;
            for cluster in run.visual_clusters() {
                let style = cluster.style().brush;
                if open != Some(style) {
                    let at = self.out.glyphs.len() as u32;
                    self.out.runs.push(glyph_run(self.fonts, style_of(self.block, style), &run, style, at));
                    open = Some(style);
                }
                let number = self.out.clusters.len() as u32;
                let range = cluster.text_range();
                let size = style_of(self.block, style).size;
                let [right, down] = match self.emoji.iter().any(|(at, _)| at.start == range.start) {
                    true => EMOJI_MOVE.map(|by| by * size),
                    false => [0.0; 2],
                };
                for glyph in cluster.glyphs() {
                    self.out.missing += u32::from(glyph.id == 0);
                    self.out.glyphs.push(Glyph { id: glyph.id, x: x + glyph.x + right, y: foot + glyph.y + down, cluster: number });
                }
                if let Some(open) = self.out.runs.last_mut() {
                    open.glyphs.end = self.out.glyphs.len() as u32;
                }
                let advance = cluster.advance();
                self.out.clusters.push(Cluster {
                    start: display.origin[range.start],
                    end: display.origin[range.end].max(display.origin[range.start]),
                    line: index,
                    x,
                    advance,
                    rtl: cluster.is_rtl(),
                });
                if last || range.start < shown {
                    self.rule(style, x, advance, foot, &run);
                }
                x += advance;
            }
        }
        let width = (metrics.advance - metrics.hanging_advance).max(0.0);
        let range = line.text_range();
        self.out.lines.push(LineBox {
            top: baseline - above,
            height: above + below,
            baseline,
            x: left,
            width,
            start: display.origin[range.start],
            end: display.origin[range.end],
            last,
        });
        self.natural = self.natural.max(left + if self.width.is_none() { metrics.advance } else { width });
        self.y = baseline + below;
        self.below = below;
    }

    /// Room a line takes above and below its baseline. Only the fonts the styles name count:
    /// a fallback font must not push lines apart.
    fn leading(&mut self, line: &parley::Line<'_, u16>, display: &Display) -> (f32, f32) {
        let mut seen: Option<u16> = None;
        let (mut ascent, mut descent, mut height) = (0.0_f32, 0.0_f32, 0.0_f32);
        let mut add = |fonts: &mut Fonts, style: &Style| {
            let m = fonts.metrics(&style.font);
            ascent = ascent.max(m.ascent * style.size);
            descent = descent.max(m.descent * style.size);
            height = height.max(line_height(style, (m.ascent + m.descent + m.gap) * style.size));
        };
        for run in line.runs() {
            for cluster in run.clusters() {
                let style = cluster.style().brush;
                if seen != Some(style) {
                    add(self.fonts, style_of(self.block, style));
                    seen = Some(style);
                }
            }
        }
        if seen.is_none() {
            let start = display.origin[0].saturating_sub(u32::from(display.text.is_empty() && display.origin[0] > 0));
            add(self.fonts, style_at(self.block, start));
        }
        let above = ascent + (height - ascent - descent) / 2.0;
        (above, height - above)
    }

    fn rule(&mut self, style: u16, x: f32, width: f32, baseline: f32, run: &parley::Run<'_, u16>) {
        let metrics = run.font_metrics();
        let decoration = style_of(self.block, style).decoration;
        let (y, thickness) = match decoration {
            Decoration::None => return,
            Decoration::Underline => (baseline - metrics.underline_offset + metrics.underline_size / 2.0, metrics.underline_size),
            Decoration::Strikethrough => (baseline - metrics.strikethrough_offset, metrics.strikethrough_size),
        };
        match self.out.rules.last_mut() {
            Some(last) if last.style == style && last.y == y && (last.x + last.width - x).abs() < 0.01 => {
                last.width += width;
            }
            _ => self.out.rules.push(Rule { x, y, width, thickness, style }),
        }
    }

    /// Draw the bullet or number of a list item at the end of its indent.
    fn marker(&mut self, style: &Style, line: crate::node::Line, number: u32, inset: f32, at: usize, before: usize) {
        let text = match line.list {
            ListKind::Unordered => "•".to_owned(),
            ListKind::Ordered => format!("{}.", ordinal(number, line.indent)),
            ListKind::Plain => return,
        };
        let Some(baseline) = self.out.lines.get(at).map(|line| line.baseline.round()) else { return };
        let style_index = self.out.runs.get(before).map_or(0, |run| run.style);
        let (runs, glyphs, width) = shape_plain(self.fonts, &text, 0, style, style_index);
        // In the middle of the last step of the indent, unless it is too wide for that.
        let x = (inset - (width + LIST_INDENT * style.size).max(width * 2.0) / 2.0).max(0.0);
        append(self.out, runs, &glyphs, x, baseline);
    }
}

fn append(out: &mut Layout, runs: Vec<GlyphRun>, glyphs: &[Glyph], x: f32, baseline: f32) {
    let shift = out.glyphs.len() as u32;
    out.glyphs.extend(glyphs.iter().map(|g| Glyph { x: g.x + x, y: g.y + baseline, ..*g }));
    out.runs.extend(runs.into_iter().map(|mut run| {
        run.glyphs = run.glyphs.start + shift..run.glyphs.end + shift;
        run
    }));
}

/// Numbers, letters and roman numerals take turns as lists nest.
fn ordinal(number: u32, indent: u32) -> String {
    match indent.saturating_sub(1) % 3 {
        0 => number.to_string(),
        1 => letters(number),
        _ => roman(number),
    }
}

fn letters(mut number: u32) -> String {
    let mut out = Vec::new();
    while number > 0 {
        number -= 1;
        out.push(char::from(b'a' + (number % 26) as u8));
        number /= 26;
    }
    out.iter().rev().collect()
}

fn roman(mut number: u32) -> String {
    const PARTS: [(u32, &str); 13] = [
        (1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"),
        (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i"),
    ];
    let mut out = String::new();
    for (value, text) in PARTS {
        while number >= value {
            out.push_str(text);
            number -= value;
        }
    }
    out
}

pub(super) fn style_of(block: &TextBlock, index: u16) -> &Style {
    match index.checked_sub(1).and_then(|i| block.runs.get(usize::from(i))) {
        Some(run) => &run.style,
        None => &block.style,
    }
}

fn glyph_run(fonts: &mut Fonts, named: &Style, run: &parley::Run<'_, u16>, style: u16, at: u32) -> GlyphRun {
    let synthesis = run.synthesis();
    // Letters that the named font lacks and another one lends stay upright, as in Figma.
    let skew = synthesis.skew().filter(|_| fonts.metrics(&named.font).file == Some(run.font().data.id()));
    GlyphRun {
        font: run.font().clone(),
        size: run.font_size(),
        coords: run.normalized_coords().iter().map(|c| c.to_bits()).collect(),
        embolden: synthesis.embolden(),
        skew,
        style,
        glyphs: at..at,
    }
}

fn family_list<'a>(fonts: &mut Fonts, style: &'a Style, substituted: &std::cell::Cell<bool>) -> Vec<FontFamilyName<'a>> {
    if !fonts.has(&style.font.family) {
        substituted.set(true);
    }
    let mut names = vec![FontFamilyName::Named(Cow::Borrowed(&*style.font.family))];
    names.extend(fonts.kept(&style.font).map(|name| FontFamilyName::Named(Cow::Owned(name))));
    names.extend(fonts.even(&style.font.family).map(|name| FontFamilyName::Named(Cow::Borrowed(name))));
    names.extend(fonts.fallback().iter().map(|name| FontFamilyName::Named(Cow::Owned(name.clone()))));
    names
}

fn properties<'a>(style: &'a Style, index: u16, family: &'a [FontFamilyName<'a>]) -> Vec<StyleProperty<'a, u16>> {
    let (mut weight, width, slant) = attributes(&style.font.style);
    let variations: Vec<FontVariation> = style
        .variations
        .iter()
        .map(|(tag, value)| FontVariation::new(parley::setting::Tag::new(tag), *value))
        .collect();
    if let Some((_, value)) = style.variations.iter().find(|(tag, _)| tag == b"wght") {
        weight = parley::FontWeight::new(*value);
    }
    let mut out = vec![
        StyleProperty::FontFamily(FontFamily::List(Cow::Borrowed(family))),
        StyleProperty::FontSize(style.size.clamp(0.1, 10_000.0)),
        StyleProperty::FontWeight(weight),
        StyleProperty::FontWidth(width),
        StyleProperty::FontStyle(slant),
        StyleProperty::LetterSpacing(spacing(style)),
        StyleProperty::Brush(index),
        StyleProperty::FontVariations(FontVariations::List(Cow::Owned(variations))),
    ];
    let caps: &[FontFeature] = match style.case {
        TextCase::SmallCaps => const { &[FontFeature::new(parley::setting::Tag::new(b"smcp"), 1)] },
        TextCase::SmallCapsForced => const { &[FontFeature::new(parley::setting::Tag::new(b"smcp"), 1)] },
        _ => &[],
    };
    out.push(StyleProperty::FontFeatures(caps.into()));
    out
}

pub(crate) fn spacing(style: &Style) -> f32 {
    let length = style.letter_spacing;
    match length.unit {
        Unit::Pixels => length.value,
        Unit::Percent => style.size * length.value / 100.0,
        // Figma writes this unit but lays the text out as if there were no spacing.
        Unit::Raw => 0.0,
    }
}

/// Emoji that a font with colors draws. Ones that the font of the text has as plain letters stay as they are.
fn emoji(block: &TextBlock, paragraph: &mut parley::Layout<u16>, text: &str) -> Vec<(Range<usize>, f32)> {
    if !text.chars().any(|c| c >= '\u{203C}' && !('\u{2E80}'..='\u{D7FF}').contains(&c)) {
        return Vec::new();
    }
    paragraph.break_all_lines(None);
    let mut out = Vec::new();
    for run in paragraph.lines().flat_map(|line| line.runs().collect::<Vec<_>>()) {
        let font = run.font();
        if !skrifa::FontRef::from_index(font.data.as_ref(), font.index).is_ok_and(|face| has_pictures(&face)) {
            continue;
        }
        // Flags are two letters that are no emoji on their own.
        let flag = |at: usize| text[at..].starts_with(|c| ('\u{1F1E6}'..='\u{1F1FF}').contains(&c));
        for cluster in run.clusters().filter(|c| c.is_emoji() || flag(c.text_range().start)) {
            let width = cluster.advance() - spacing(style_of(block, cluster.style().brush));
            if width > 0.0 {
                out.push((cluster.text_range(), width / run.font_size()));
            }
        }
    }
    out
}

/// Line height in pixels, whole unless it was given in pixels.
pub(crate) fn line_height(style: &Style, natural: f32) -> f32 {
    let value = style.line_height.value.max(0.0);
    match style.line_height.unit {
        Unit::Pixels => value,
        Unit::Raw => (style.size * value).round(),
        Unit::Percent => (natural * value / 100.0).round(),
    }
}

/// Shape a short string on one line, at the origin. Its first `skip` bytes only tell the script.
fn shape_plain(fonts: &mut Fonts, text: &str, skip: usize, style: &Style, index: u16) -> (Vec<GlyphRun>, Vec<Glyph>, f32) {
    let substituted = std::cell::Cell::new(false);
    let family = family_list(fonts, style, &substituted);
    let Fonts { fonts: context, layouts, .. } = &mut *fonts;
    let mut builder = layouts.ranged_builder(context, text, 1.0, false);
    for property in properties(style, index, &family) {
        builder.push_default(property);
    }
    let mut layout = builder.build(text);
    layout.break_all_lines(None);
    let (mut runs, mut glyphs, mut x) = (Vec::new(), Vec::new(), 0.0);
    for line in layout.lines() {
        for run in line.runs() {
            let mut out = glyph_run(fonts, style, &run, index, glyphs.len() as u32);
            for cluster in run.visual_clusters().filter(|c| c.text_range().start >= skip) {
                glyphs.extend(cluster.glyphs().map(|g| Glyph { id: g.id, x: x + g.x, y: g.y, cluster: Glyph::ADDED }));
                x += cluster.advance();
            }
            out.glyphs.end = glyphs.len() as u32;
            if !out.glyphs.is_empty() {
                runs.push(out);
            }
        }
    }
    (runs, glyphs, x)
}

/// Cut lines that do not fit and end the last one with an ellipsis.
fn truncate(fonts: &mut Fonts, block: &TextBlock, limits: Limits, out: &mut Layout) {
    if !block.truncate {
        return;
    }
    let by_height = limits.height.map_or(usize::MAX, |height| {
        out.lines.iter().take_while(|line| line.top + line.height <= height + 0.5).count().max(1)
    });
    // The number of lines belongs to texts that choose their own height.
    let most = block.max_lines.filter(|_| block.resize != TextResize::None);
    let keep = by_height.min(most.map_or(usize::MAX, |n| n.max(1) as usize));
    let overflow = keep >= out.lines.len();
    let Some(last) = out.lines.get(keep.min(out.lines.len()).saturating_sub(1)).copied() else { return };
    if overflow {
        return;
    }
    let style = out.clusters.iter().rfind(|c| c.line as usize == keep - 1).map_or(0, |c| c.start);
    let index = block.runs.partition_point(|run| run.start <= style) as u16;
    // Fonts may draw it differently beside other scripts, so it is shaped after a letter of its line.
    let units: Vec<u16> = block.characters.encode_utf16().take(last.end as usize).skip(last.start as usize).collect();
    let before: String = String::from_utf16_lossy(&units).chars().rfind(|c| c.is_alphabetic()).into_iter().collect();
    let (runs, glyphs, width) = shape_plain(fonts, &(before.clone() + ELLIPSIS), before.len(), style_of(block, index), index);
    let room = limits.width.unwrap_or(f32::MAX) - width;
    let (mut end, mut cut) = (last.x, last.start);
    for cluster in out.clusters.iter().filter(|c| c.line as usize == keep - 1) {
        if cluster.x + cluster.advance > room {
            break;
        }
        let blank = block.characters.encode_utf16().nth(cluster.start as usize).is_some_and(|c| c == 0x20);
        if !blank {
            end = cluster.x + cluster.advance;
            cut = cluster.end;
        }
    }
    let bottom = last.top + last.height;
    // Glyphs keep their order, so everything after the cut goes at once.
    let keep_glyph = |g: &Glyph| g.y < bottom && (g.y < last.top || g.x < end - 0.01);
    let mut kept: Vec<Glyph> = Vec::with_capacity(out.glyphs.len());
    for run in &mut out.runs {
        let from = kept.len() as u32;
        kept.extend(out.glyphs[run.glyphs.start as usize..run.glyphs.end as usize].iter().filter(|g| keep_glyph(g)));
        run.glyphs = from..kept.len() as u32;
    }
    out.glyphs = kept;
    out.runs.retain(|run| !run.glyphs.is_empty());
    out.clusters.retain(|c| (c.line as usize) < keep && (c.line as usize + 1 < keep || c.end <= cut));
    out.rules.retain(|rule| rule.y < bottom);
    out.lines.truncate(keep);
    if let Some(line) = out.lines.last_mut() {
        line.width = end + width - line.x;
        line.last = true;
    }
    append(out, runs, &glyphs, end, last.baseline);
    out.size[1] = bottom;
    out.truncated = true;
}

/// Shift lines sideways for centre and right alignment.
fn align(block: &TextBlock, width: f32, out: &mut Layout) {
    let share = match block.align {
        AlignH::Left | AlignH::Justified => return,
        AlignH::Center => 0.5,
        AlignH::Right => 1.0,
    };
    let shifts: Vec<f32> = out.lines.iter().map(|line| (width - line.x - line.width) * share).collect();
    let bottoms: Vec<f32> = out.lines.iter().map(|line| line.top + line.height).collect();
    for cluster in &mut out.clusters {
        cluster.x += shifts[cluster.line as usize];
    }
    let shift_at = |y: f32| shifts.get(bottoms.partition_point(|b| *b <= y).min(shifts.len().saturating_sub(1))).copied().unwrap_or(0.0);
    let baselines: Vec<f32> = out.lines.iter().map(|line| line.baseline).collect();
    // Glyphs may sit off the baseline, so they follow the run they belong to.
    let mut line = 0;
    for run in &out.runs {
        let range = run.glyphs.start as usize..run.glyphs.end as usize;
        if let Some(first) = out.glyphs.get(range.start) {
            line = nearest(&baselines, first.y).unwrap_or(line);
        }
        for glyph in &mut out.glyphs[range] {
            glyph.x += shifts[line];
        }
    }
    for rule in &mut out.rules {
        rule.x += shift_at(rule.y);
    }
    for (line, shift) in out.lines.iter_mut().zip(&shifts) {
        line.x += shift;
    }
}

fn nearest(values: &[f32], to: f32) -> Option<usize> {
    (0..values.len()).min_by(|a, b| (values[*a] - to).abs().total_cmp(&(values[*b] - to).abs()))
}

/// Remove the space above the first capitals and below the last baseline.
fn trim(cap: f32, out: &mut Layout) {
    let Some(first) = out.lines.first().copied() else { return };
    let Some(last) = out.lines.last().copied() else { return };
    let up = (first.baseline - cap).max(0.0);
    lower(-up, out);
    out.size[1] = last.baseline - up;
}

/// Move everything down.
fn lower(by: f32, out: &mut Layout) {
    for line in &mut out.lines {
        line.top += by;
        line.baseline += by;
    }
    out.glyphs.iter_mut().for_each(|g| g.y += by);
    out.rules.iter_mut().for_each(|r| r.y += by);
}
