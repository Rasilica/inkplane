//! Text that stays text: one box for each text layer.

use super::{draw::Deck, paint::line, xml};
use crate::{node::*, render::shown, text::attributes};
use kurbo::Affine;

/// Lines up to this many font sizes apart leave only the descent below the first baseline.
const TIGHT: f64 = 1.22;
/// Indent of a list level in font sizes, as the engine lays it out.
const LIST_INDENT: f64 = 1.5;

impl Deck<'_> {
    pub(super) fn text(&mut self, node: &Node, world: Affine, alpha: f32) -> Result<String, String> {
        let Some(block) = node.text() else { return Ok(String::new()) };
        let layout = self.layout_of(node, block);
        let unit = world.determinant().abs().sqrt();
        let size = crate::geometry::size(node);
        let mut frame = Self::box_of(size, world);
        let spacing = layout.lines.first().map_or(0.0, |l| f64::from(l.height));
        if let Some(first) = layout.lines.first() {
            // Move the box so that the first baselines meet. PowerPoint keeps a quarter of the
            // spacing below it, as measured in version 16 with five fonts at thirteen spacings.
            let style = style_at(block, 0);
            let (size, descent) = (f64::from(style.size), f64::from(self.scene.texts.descent(&style.font, style.size)));
            let below = if spacing <= size * TIGHT { descent.min(spacing / 4.0) } else { spacing / 4.0 };
            let down = f64::from(first.baseline) - (spacing - below) - f64::from(first.top);
            let top = if block.valign == AlignV::Top { f64::from(first.top) } else { 0.0 };
            let by = (down + top) * unit;
            let turn = frame.turn.to_radians();
            frame.area = frame.area + kurbo::Vec2::new(-turn.sin() * by, turn.cos() * by);
        }
        let mut paragraphs = String::new();
        let mut start = 0;
        for (index, source) in block.characters.split('\n').enumerate() {
            let line = block.lines.get(index).copied().unwrap_or_default();
            // Exact spacing is taken from the first line the engine set for the paragraph.
            let height = layout.lines.iter().find(|l| l.start >= start).map_or(spacing, |l| f64::from(l.height));
            paragraphs += &self.paragraph(node, block, source, start, line, height * unit, alpha, unit);
            start += source.encode_utf16().count() as u32 + 1;
        }
        let wrap = if block.resize == TextResize::WidthAndHeight { "none" } else { "square" };
        let anchor = match block.valign {
            AlignV::Top => "t",
            AlignV::Center => "ctr",
            AlignV::Bottom => "b",
        };
        let body = format!(
            r#"<p:txBody><a:bodyPr wrap="{wrap}" lIns="0" tIns="0" rIns="0" bIns="0" anchor="{anchor}"><a:noAutofit/></a:bodyPr><a:lstStyle/>{paragraphs}</p:txBody>"#
        );
        self.text_shape(&node.name, &frame, &body)
    }

    #[allow(clippy::too_many_arguments)]
    fn paragraph(&mut self, node: &Node, block: &TextBlock, source: &str, start: u32, line: Line, height: f64, alpha: f32, unit: f64) -> String {
        let points = |emu: f64| (emu / 12_700.0 * 100.0).round() as i64;
        let align = match block.align {
            AlignH::Left => "l",
            AlignH::Center => "ctr",
            AlignH::Right => "r",
            AlignH::Justified => "just",
        };
        let style = style_at(block, start);
        let mut attrs = format!(r#"algn="{align}""#);
        let mut bullet = "<a:buNone/>".to_string();
        let (step, level) = (f64::from(style.size) * LIST_INDENT * unit, line.level().min(9));
        if line.list != ListKind::Plain {
            attrs += &format!(r#" marL="{}" indent="{}" lvl="{}""#, xml::emu(step * f64::from(level)), -xml::emu(step), level - 1);
            bullet = match line.list {
                ListKind::Ordered => r#"<a:buFont typeface="+mj-lt"/><a:buAutoNum type="arabicPeriod"/>"#.to_string(),
                _ => r#"<a:buFont typeface="Arial"/><a:buChar char="•"/>"#.to_string(),
            };
        } else if level > 0 {
            attrs += &format!(r#" marL="{}""#, xml::emu(step * f64::from(level)));
        } else if block.paragraph_indent != 0.0 {
            attrs += &format!(r#" indent="{}""#, xml::emu(f64::from(block.paragraph_indent) * unit));
        }
        let before = if start == 0 { 0.0 } else { f64::from(block.paragraph_spacing) * unit };
        let mut runs = String::new();
        // A new run starts where the style changes and around every soft break.
        let (mut at, mut piece, mut current) = (start, String::new(), style);
        for c in source.chars() {
            let next = style_at(block, at);
            let breaks = matches!(c, '\u{2028}' | '\u{b}' | '\r');
            if !std::ptr::eq(next, current) || breaks {
                runs += &self.run(node, block, &piece, current, alpha, unit);
                piece.clear();
                current = next;
            }
            if breaks {
                runs += "<a:br/>";
            } else {
                piece.push(c);
            }
            at += c.len_utf16() as u32;
        }
        runs += &self.run(node, block, &piece, current, alpha, unit);
        let end = self.properties("a:endParaRPr", node, block, current, alpha, unit);
        format!(
            r#"<a:p><a:pPr {attrs}><a:lnSpc><a:spcPts val="{}"/></a:lnSpc><a:spcBef><a:spcPts val="{}"/></a:spcBef>{bullet}</a:pPr>{runs}{end}</a:p>"#,
            points(height).clamp(0, 158_400),
            points(before)
        )
    }

    fn run(&mut self, node: &Node, block: &TextBlock, text: &str, style: &Style, alpha: f32, unit: f64) -> String {
        if text.is_empty() {
            return String::new();
        }
        let cased = match style.case {
            TextCase::Upper => text.to_uppercase(),
            TextCase::Lower => text.to_lowercase(),
            TextCase::Title => title(text),
            _ => text.to_string(),
        };
        let properties = self.properties("a:rPr", node, block, style, alpha, unit);
        format!("<a:r>{properties}<a:t>{}</a:t></a:r>", xml::escape(&cased).replace("&#9;", "\t"))
    }

    fn properties(&mut self, tag: &str, node: &Node, block: &TextBlock, style: &Style, alpha: f32, unit: f64) -> String {
        let (weight, _, slant) = attributes(&style.font.style);
        // Hundredths of a point; a pixel of the slide is three quarters of a point.
        let size = (f64::from(style.size) * unit / 127.0).round().clamp(100.0, 400_000.0);
        let spacing = match style.letter_spacing.unit {
            Unit::Percent => f64::from(style.letter_spacing.value) / 100.0 * f64::from(style.size),
            _ => f64::from(style.letter_spacing.value),
        };
        let mut attrs = format!(r#"lang="ko-KR" altLang="en-US" sz="{size}" spc="{}""#, (spacing * unit / 127.0).round());
        attrs += if weight.value() >= 600.0 { r#" b="1""# } else { r#" b="0""# };
        if slant != Default::default() {
            attrs += r#" i="1""#;
        }
        match style.decoration {
            Decoration::Underline => attrs += r#" u="sng""#,
            Decoration::Strikethrough => attrs += r#" strike="sngStrike""#,
            Decoration::None => {}
        }
        if matches!(style.case, TextCase::SmallCaps | TextCase::SmallCapsForced) {
            attrs += r#" cap="small""#;
        }
        let paints = style.fills.as_ref().or(block.style.fills.as_ref()).unwrap_or(&node.fills).clone();
        let fill = shown(&paints)
            .last()
            .and_then(|p| self.fill(p, alpha, crate::geometry::size(node), unit))
            .unwrap_or_else(|| "<a:noFill/>".into());
        // PowerPoint centers the outline of letters, whatever side the engine puts it on.
        let outline = shown(&node.strokes)
            .next()
            .filter(|_| node.stroke.weight > 0.0)
            .and_then(|p| self.fill(p, alpha, crate::geometry::size(node), unit))
            .map_or(String::new(), |ink| line(node, &ink, [Cap::None; 2], unit));
        let shadow = self.effects(node, alpha, unit);
        self.used.font(&style.font.family);
        let family = xml::escape(&style.font.family);
        let link = style.link.as_ref().map_or(String::new(), |url| self.link(url));
        format!(r#"<{tag} {attrs}>{outline}{fill}{shadow}<a:latin typeface="{family}"/><a:ea typeface="{family}"/><a:cs typeface="{family}"/>{link}</{tag}>"#)
    }
}

fn style_at(block: &TextBlock, at: u32) -> &Style {
    let run = block.runs.partition_point(|r| r.start <= at);
    run.checked_sub(1).map_or(&block.style, |i| &block.runs[i].style)
}

fn title(text: &str) -> String {
    let mut start = true;
    text.chars()
        .flat_map(|c| {
            let out: Vec<char> = if start { c.to_uppercase().collect() } else { vec![c] };
            start = c.is_whitespace();
            out
        })
        .collect()
}
