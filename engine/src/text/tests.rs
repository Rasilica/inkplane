use super::*;
use crate::node::{AlignH, AlignV, Decoration, Font, Length, Line, ListKind, Paint, Rgba, Run, Style, TextBlock, TextCase, TextResize, Unit};
use std::sync::Arc;

pub fn fonts() -> Fonts {
    let mut fonts = Fonts::new(false);
    fonts.add(include_bytes!("../../assets/fonts/Inter.ttf").to_vec());
    fonts.add(include_bytes!("../../assets/fonts/NotoSansKR.ttf").to_vec());
    fonts.add(include_bytes!("../../assets/fonts/PretendardVariable.ttf").to_vec());
    fonts
}

fn style(family: &str, size: f32) -> Style {
    Style { font: Font { family: family.into(), style: "Regular".into() }, size, ..Style::default() }
}

fn block(text: &str) -> TextBlock {
    TextBlock { characters: text.into(), style: Arc::new(style("Pretendard Variable", 20.0)), ..TextBlock::default() }
}

fn wide(width: f32) -> Limits {
    Limits { width: Some(width), height: None }
}

fn slices(text: &str, layout: &Layout) -> Vec<String> {
    let units: Vec<u16> = text.encode_utf16().collect();
    layout.lines.iter().map(|l| String::from_utf16_lossy(&units[l.start as usize..l.end as usize])).collect()
}

#[test]
fn hangul_wraps_between_syllables_and_keeps_every_character() {
    let text = "가나다라마바사아자차카타파하";
    let out = layout(&mut fonts(), &block(text), wide(100.0));
    assert!(out.lines.len() >= 2);
    assert_eq!(slices(text, &out).concat(), text);
    assert!(out.lines.iter().all(|line| line.width <= 100.0));
    // The next syllable did not fit on the line it left.
    let first = &out.lines[0];
    assert!(first.width + 20.0 > 100.0, "line left {} unused", 100.0 - first.width);
    assert_eq!(out.missing, 0);
}

#[test]
fn long_latin_words_break_only_when_they_cannot_fit() {
    let text = "Hello wonderful world";
    let out = layout(&mut fonts(), &block(text), wide(110.0));
    assert_eq!(slices(text, &out), ["Hello ", "wonderful ", "world"]);
    let narrow = layout(&mut fonts(), &block("wonderful"), wide(40.0));
    assert!(narrow.lines.len() > 1);
}

#[test]
fn paragraphs_stack_with_their_spacing_and_empty_ones_keep_height() {
    let mut text = block("a\n\nb");
    text.paragraph_spacing = 7.0;
    let out = layout(&mut fonts(), &text, Limits::default());
    assert_eq!(out.lines.len(), 3);
    let height = out.lines[0].height;
    assert!(height > 20.0);
    assert_eq!(out.lines[1].height, height);
    assert!((out.lines[2].top - (2.0 * height + 14.0)).abs() < 0.01);
    assert_eq!((out.lines[1].start, out.lines[1].end, out.lines[2].start), (2, 2, 3));
}

#[test]
fn texts_stand_where_they_are_aligned_and_lines_can_be_stretched() {
    let place = |valign: AlignV, height: Option<f32>| {
        let out = layout(&mut fonts(), &TextBlock { valign, ..block("one\ntwo") }, Limits { width: Some(100.0), height });
        (out.lines[0].top, out.glyphs[0].y - layout(&mut fonts(), &block("one"), wide(100.0)).glyphs[0].y, out.size[1])
    };
    let (_, _, tall) = place(AlignV::Top, Some(200.0));
    let rest = ((200.0 - tall) / 2.0).round();
    assert_eq!(place(AlignV::Top, Some(200.0)), (0.0, 0.0, tall));
    assert_eq!(place(AlignV::Center, Some(200.0)), (rest, rest, tall));
    assert_eq!(place(AlignV::Bottom, Some(200.0)).0, (200.0 - tall).round());
    assert_eq!(place(AlignV::Bottom, None).0, 0.0);

    let text = "aa bb cc aa bb cc aa bb cc";
    let out = layout(&mut fonts(), &TextBlock { align: AlignH::Justified, ..block(text) }, wide(130.0));
    let ends = |line: usize| out.clusters.iter().filter(|c| c.line as usize == line && text.as_bytes()[c.start as usize] != b' ').map(|c| c.x + c.advance).fold(0.0, f32::max);
    let last = out.lines.len() - 1;
    assert!(last > 0 && (0..last).all(|line| (ends(line) - 130.0).abs() < 0.1), "{:?}", out.lines);
    assert!(ends(last) < 125.0);
}

#[test]
fn line_heights_follow_their_unit() {
    let height = |length: Length| {
        let mut text = block("가");
        text.style = Arc::new(Style { line_height: length, ..style("Pretendard Variable", 20.0) });
        layout(&mut fonts(), &text, Limits::default()).size[1]
    };
    assert_eq!(height(Length::px(31.0)), 31.0);
    assert_eq!(height(Length { value: 1.5, unit: crate::node::Unit::Raw }), 30.0);
    let auto = height(Length::AUTO);
    // Pretendard is 1.193 em tall: 23.86 rounds up.
    assert_eq!(auto, 24.0);
    assert!((height(Length { value: 200.0, unit: crate::node::Unit::Percent }) - auto * 2.0).abs() < 0.01);
}

#[test]
fn caret_positions_round_trip_through_mixed_scripts_and_emoji() {
    let text = "A가👩‍👩‍👧b";
    let out = layout(&mut fonts(), &block(text), Limits::default());
    let units = text.encode_utf16().count() as u32;
    // The family emoji is one stop.
    assert_eq!(out.clusters.iter().map(|c| c.start).collect::<Vec<_>>(), [0, 1, 2, units - 1]);
    for index in [0, 1, 2, units - 1, units] {
        let [x, top, height] = out.caret(index);
        assert_eq!(out.index_at(x, top + height / 2.0), index, "at {index}");
    }
}

#[test]
fn caret_after_a_soft_wrap_stays_on_the_line_that_was_clicked() {
    let text = "Hello wonderful world";
    let out = layout(&mut fonts(), &block(text), wide(110.0));
    let index = out.index_on_line(0, 1000.0);
    assert_eq!((index, out.line_of(index)), (5, 0));
    assert_eq!(out.line_of(6), 1);
    let boxes = out.selection(3, 8);
    assert_eq!(boxes.len(), 2);
    assert!(boxes[0][1] < boxes[1][1]);
}

#[test]
fn mixed_styles_use_their_own_size_and_index() {
    let mut text = block("small BIG");
    let big = Style { size: 60.0, fills: Some(Arc::from([Paint::solid(Rgba::WHITE)])), ..style("Inter", 60.0) };
    text.runs = Arc::from([Run { start: 6, style: Arc::new(big) }]);
    let out = layout(&mut fonts(), &text, Limits::default());
    let sizes: Vec<(u16, f32)> = out.runs.iter().map(|run| (run.style, run.size)).collect();
    assert_eq!(sizes, [(0, 20.0), (1, 60.0)]);
    assert!(out.size[1] > 60.0);
}

#[test]
fn alignment_moves_glyphs_clusters_and_lines_together() {
    let mut text = block("가나\n가");
    text.align = AlignH::Right;
    let out = layout(&mut fonts(), &text, wide(200.0));
    for line in &out.lines {
        assert!((line.x + line.width - 200.0).abs() < 0.01);
    }
    assert!((out.clusters[2].x - out.lines[1].x).abs() < 0.01);
    assert!(out.glyphs[2].x >= out.lines[1].x - 1.0);
    // Without a fixed width the widest line sets the box.
    let hug = layout(&mut fonts(), &text, Limits::default());
    assert_eq!(hug.lines[0].x, 0.0);
    assert!(hug.lines[1].x > 0.0);
}

#[test]
fn truncation_ends_with_an_ellipsis_inside_the_box() {
    let mut text = block("가나다라마바사아자차카타파하 가나다라마바사");
    text.truncate = true;
    text.max_lines = Some(2);
    text.resize = TextResize::Height;
    let out = layout(&mut fonts(), &text, wide(120.0));
    assert!(out.truncated);
    assert_eq!(out.lines.len(), 2);
    let end = out.lines[1];
    assert!(end.x + end.width <= 120.0 + 0.01);
    assert_eq!(out.size[1], end.top + end.height);
    let boxed = layout(&mut fonts(), &TextBlock { max_lines: None, ..text.clone() }, Limits { width: Some(120.0), height: Some(30.0) });
    assert_eq!(boxed.lines.len(), 1);
    let fits = layout(&mut fonts(), &TextBlock { max_lines: Some(9), ..text.clone() }, wide(120.0));
    assert!(!fits.truncated);
    // The number of lines belongs to texts that choose their own height.
    let fixed = TextBlock { max_lines: Some(1), resize: TextResize::None, ..text };
    assert!(!layout(&mut fonts(), &fixed, Limits { width: Some(120.0), height: Some(200.0) }).truncated);
}

/// Fonts draw it in the middle beside Hangul and on the baseline beside Latin letters.
#[test]
fn an_added_ellipsis_looks_like_a_typed_one() {
    for (cut, typed) in [("가나다라마바사아자차카타파하", "가…"), ("abcdefghijklmnopqrstuvwxyz", "a…")] {
        let noto = |text| TextBlock { style: Arc::new(style("Noto Sans KR", 20.0)), ..block(text) };
        let mut text = noto(cut);
        text.truncate = true;
        text.max_lines = Some(1);
        text.resize = TextResize::Height;
        let added = layout(&mut fonts(), &text, wide(100.0));
        let typed = layout(&mut fonts(), &noto(typed), Limits::default());
        assert!(added.truncated);
        assert_eq!(added.glyphs.last().unwrap().id, typed.glyphs.last().unwrap().id, "{cut}");
    }
}

#[test]
fn letter_case_changes_the_picture_but_not_the_offsets() {
    let mut text = block("straße x");
    text.style = Arc::new(Style { case: TextCase::Upper, ..style("Inter", 20.0) });
    let out = layout(&mut fonts(), &text, Limits::default());
    let last = out.clusters.last().unwrap();
    assert_eq!((last.start, last.end), (7, 8));
    assert_eq!(out.clusters.len(), 9);
}

#[test]
fn lists_indent_and_number_their_items() {
    let mut text = block("one\ntwo");
    let item = Line { list: ListKind::Ordered, indent: 1 };
    text.lines = Arc::from([item, item]);
    let out = layout(&mut fonts(), &text, Limits::default());
    assert!(out.lines.iter().all(|line| line.x == 30.0));
    // Two digits and two full stops besides the six letters.
    assert_eq!(out.glyphs.len(), 10);
    // Other paragraphs can be indented, too.
    text.lines = Arc::from([Line { indent: 2, ..Line::default() }, Line::default()]);
    let out = layout(&mut fonts(), &text, Limits::default());
    assert_eq!(out.lines.iter().map(|line| line.x).collect::<Vec<_>>(), [60.0, 0.0]);
}

#[test]
fn list_marks_stand_where_figma_puts_them() {
    let mark = |family: &str, list| {
        let style = Arc::new(style(family, 100.0));
        let out = layout(&mut fonts(), &TextBlock { lines: Arc::from([Line { list, indent: 1 }]), style, ..block("가") }, Limits::default());
        out.glyphs[out.runs.last().expect("the mark").glyphs.start as usize].x
    };
    // The first is from a file saved by Figma, the second from its screen.
    let dot = mark("Pretendard", ListKind::Unordered);
    assert!((dot - 49.51).abs() < 0.1, "{dot}");
    assert!((mark("Noto Sans KR", ListKind::Ordered) - 33.4).abs() < 0.5);
}

#[test]
fn a_missing_family_still_draws_every_character() {
    let text = TextBlock { style: Arc::new(style("No Such Family", 20.0)), ..block("한글 abc") };
    let out = layout(&mut fonts(), &text, Limits::default());
    assert!(out.substituted);
    assert_eq!(out.missing, 0);
    assert_eq!(out.clusters.len(), 6);
}

#[test]
fn family_styles_are_listed_from_the_weight_axis() {
    let mut fonts = fonts();
    let styles = fonts.styles("Pretendard Variable");
    assert!(styles.contains(&"Regular".to_owned()) && styles.contains(&"Bold".to_owned()));
    assert!(fonts.add(b"not a font".to_vec()).is_empty());
}

#[test]
fn fallback_fonts_do_not_push_lines_apart() {
    let mut latin = block("abc");
    latin.style = Arc::new(style("Inter", 11.0));
    let hangul = TextBlock { characters: "한글".into(), ..latin.clone() };
    let [a, b] = [latin, hangul].map(|text| layout(&mut fonts(), &text, Limits::default()));
    assert_eq!((a.size[1], a.lines[0].baseline), (b.size[1], b.lines[0].baseline));
    // Inter is 1.21 em tall: 13.31 rounds down.
    assert_eq!(a.size[1], 13.0);
}

/// The command line has the fonts of the computer as well. The window has only its own.
#[cfg(target_os = "macos")]
#[test]
fn fonts_of_the_system_draw_what_the_added_ones_lack() {
    for (system, missing) in [(false, true), (true, false)] {
        let mut fonts = Fonts::new(system);
        fonts.add(include_bytes!("../../assets/fonts/Inter.ttf").to_vec());
        for text in ["a\u{22C5}b", "\u{211D}", "ไทย", "العربية"] {
            assert_eq!(layout(&mut fonts, &block(text), Limits::default()).missing > 0, missing, "{text} {system}");
        }
    }
}

#[test]
fn a_space_between_hangul_is_no_wider_than_any_other() {
    let mut fonts = fonts();
    let mut width = |text: &str| layout(&mut fonts, &TextBlock { style: Arc::new(style("Noto Sans KR", 100.0)), ..block(text) }, Limits::default()).lines[0].width;
    // The font has a wider space for Korean, which Figma does not use.
    assert!((width("가 나") - width("가나") - 22.4).abs() < 0.1);
    assert!((width("가 나 Hello 다 라") - width("가나Hello다라") - 89.6).abs() < 0.1);
}

/// Baselines and boxes read from a file that Figma saved.
#[test]
fn every_line_has_a_whole_height_as_in_figma() {
    let mut fonts = fonts();
    let mut lines = |text: &str, style: Style| {
        let out = layout(&mut fonts, &TextBlock { style: Arc::new(style), ..block(text) }, Limits::default());
        let tenth = |v: f32| (v * 10.0).round() / 10.0;
        (out.lines.iter().map(|l| tenth(l.baseline)).collect::<Vec<_>>(), out.size[1])
    };
    let raw = |value| Length { value, unit: Unit::Raw };
    assert_eq!(lines("가\n나\n다", style("Noto Sans KR", 11.0)), (vec![10.9, 23.9, 36.9], 39.0));
    assert_eq!(lines("가\n나", style("Inter", 40.0)), (vec![38.5, 86.5], 96.0));
    assert_eq!(lines("가", Style { line_height: raw(1.5), ..style("Noto Sans KR", 11.0) }), (vec![12.9], 17.0));
    assert_eq!(lines("가\n나", Style { line_height: raw(1.6), ..style("Noto Sans KR", 14.0) }), (vec![16.6, 38.6], 44.0));
    assert_eq!(lines("가", Style { line_height: Length::px(18.4), ..style("Noto Sans KR", 11.0) }).1, 18.4);
    // Styles on one line share a baseline without making it taller than either of them.
    let mut mixed = block("가 Ag");
    mixed.style = Arc::new(Style { line_height: Length::px(26.0), ..style("Noto Sans KR", 16.0) });
    let latin = Style { font: Font { family: "Inter".into(), ..mixed.style.font.clone() }, ..(*mixed.style).clone() };
    mixed.runs = vec![Run { start: 0, style: mixed.style.clone() }, Run { start: 2, style: Arc::new(latin) }].into();
    let line = &layout(&mut self::fonts(), &mixed, Limits::default()).lines[0];
    assert!((line.height, (line.baseline - 19.068).abs() < 1e-3) == (26.0, true), "{line:?}");

    // From one baseline to the next is the height of the lower line.
    let mut sizes = block("가\n나\n다");
    sizes.style = Arc::new(Style { line_height: raw(1.2), ..style("Pretendard Variable", 16.0) });
    let large = Style { size: 20.0, ..(*sizes.style).clone() };
    sizes.runs = vec![Run { start: 0, style: sizes.style.clone() }, Run { start: 2, style: Arc::new(large) }, Run { start: 4, style: sizes.style.clone() }].into();
    let lines = layout(&mut self::fonts(), &sizes, Limits::default()).lines;
    assert_eq!(lines.iter().map(|l| l.baseline).collect::<Vec<_>>(), [15.1875, 39.1875, 58.1875]);
}

/// Places read from a file that Figma saved.
#[test]
fn glyphs_and_their_rules_start_from_a_whole_baseline() {
    let mut fonts = fonts();
    let mut rules = |family: &str, size: f32, decoration| {
        let text = TextBlock { style: Arc::new(Style { decoration, ..style(family, size) }), ..block("가 A") };
        let out = layout(&mut fonts, &text, Limits::default());
        assert!(out.glyphs.iter().all(|g| g.y == out.lines[0].baseline.round()));
        out.rules.iter().map(|r| ((r.y * 100.0).round() / 100.0, (r.thickness * 100.0).round() / 100.0)).collect::<Vec<_>>()
    };
    assert_eq!(rules("Inter", 40.0, Decoration::Underline), [(45.0, 2.0), (46.95, 2.73)]);
    assert_eq!(rules("Inter", 16.0, Decoration::Underline), [(17.4, 0.8), (18.18, 1.09)]);
    assert_eq!(rules("Noto Sans KR", 16.0, Decoration::Underline), [(18.4, 0.8)]);
    assert_eq!(rules("Inter", 40.0, Decoration::Strikethrough), [(26.0, 2.0), (25.9, 2.73)]);
}

/// Heights read from Figma, which does not use the font's own 1.448 for these families.
#[test]
fn noto_sans_for_korean_has_the_line_height_figma_gives_it() {
    let mut fonts = fonts();
    let line = |fonts: &mut Fonts, style: Style| {
        let block = TextBlock { characters: "가".into(), style: Arc::new(style), ..TextBlock::default() };
        let line = layout(fonts, &block, wide(100.0)).lines[0];
        ((line.height * 10.0).round() / 10.0, (line.baseline * 10.0).round() / 10.0)
    };
    assert_eq!(line(&mut fonts, style("Noto Sans KR", 20.0)), (24.0, 20.0));
    let fixed = Style { line_height: Length { value: 16.0, unit: Unit::Pixels }, ..style("Noto Sans KR", 12.0) };
    assert_eq!(line(&mut fonts, fixed), (16.0, 12.8));
}

/// Compared with a picture exported by Figma.
#[test]
fn letters_that_another_font_lends_stay_upright_in_an_italic_text() {
    let slants = |family: &str| {
        let italic = Style { font: Font { family: family.into(), style: "Italic".into() }, ..style(family, 20.0) };
        let out = layout(&mut fonts(), &TextBlock { style: Arc::new(italic), ..block("Hi 한글") }, Limits::default());
        out.runs.iter().map(|run| run.skew.is_some()).collect::<Vec<_>>()
    };
    // Inter has an italic of its own.
    assert_eq!(slants("Inter"), [false, false]);
    assert_eq!(slants("Not installed"), [false, false]);
    assert!(slants("Noto Sans KR").iter().all(|slanted| *slanted));
}

#[test]
fn a_rule_ends_with_the_last_letter_of_a_wrapped_line() {
    let under = Style { decoration: Decoration::Underline, ..style("Pretendard Variable", 20.0) };
    let out = layout(&mut fonts(), &TextBlock { style: Arc::new(under), ..block("Hello wonderful ") }, wide(110.0));
    let ends: Vec<bool> = out.rules.iter().zip(&out.lines).map(|(r, l)| (r.x + r.width - l.x - l.width).abs() < 0.01).collect();
    assert_eq!((out.lines.len(), ends), (2, vec![true, true]), "{:?} {:?}", out.rules, out.lines);
}

#[test]
fn emoji_are_as_wide_as_the_font_size() {
    let mut fonts = fonts();
    fonts.add(include_bytes!("../../assets/fonts/NotoColorEmoji.ttf").to_vec());
    let text = |spacing| TextBlock { style: Arc::new(Style { letter_spacing: Length::px(spacing), ..style("Inter", 20.0) }), ..block("a😀👍🏽🇰🇷b") };
    for spacing in [0.0, 3.0] {
        let out = layout(&mut fonts, &text(spacing), Limits::default());
        let widths: Vec<f32> = out.clusters[1..4].iter().map(|c| c.advance).collect();
        assert!(widths.iter().all(|w| (w - 20.0 - spacing).abs() < 0.01), "{widths:?}");
        assert_eq!(out.lines[0].height, 24.0);
    }
}

#[test]
fn the_first_paragraph_is_not_indented() {
    let text = TextBlock { paragraph_indent: 15.0, ..block("one\ntwo\nthree") };
    let out = layout(&mut fonts(), &text, wide(200.0));
    assert_eq!(out.lines.iter().map(|l| l.x).collect::<Vec<_>>(), [0.0, 15.0, 15.0]);
}
