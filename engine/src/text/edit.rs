//! Changing part of a text without losing the styles of the rest. Offsets count UTF-16 units.

use crate::node::{Run, Style, TextBlock};
use std::sync::Arc;

/// Byte offset of a UTF-16 offset. One inside a surrogate pair moves to its start.
pub fn byte_at(text: &str, unit: u32) -> usize {
    let mut units = 0;
    for (at, c) in text.char_indices() {
        if units + c.len_utf16() as u32 > unit {
            return at;
        }
        units += c.len_utf16() as u32;
    }
    text.len()
}

pub fn units(text: &str) -> u32 {
    text.encode_utf16().count() as u32
}

/// Style spans that cover the whole text, starting at 0.
fn spans(block: &TextBlock) -> Vec<Run> {
    let mut out = Vec::with_capacity(block.runs.len() + 1);
    if block.runs.first().is_none_or(|r| r.start > 0) {
        out.push(Run { start: 0, style: block.style.clone() });
    }
    out.extend(block.runs.iter().cloned());
    out
}

fn store(block: &mut TextBlock, mut spans: Vec<Run>, length: u32) {
    // Of two spans at one place the later one counts, unless the text is empty.
    spans.retain(|r| r.start < length || r.start == 0);
    spans.dedup_by(|b, a| {
        if a.start == b.start {
            a.style = b.style.clone();
            true
        } else {
            a.style == b.style
        }
    });
    if let [only] = &spans[..] {
        block.style = only.style.clone();
        spans.clear();
    }
    block.runs = spans.into();
}

/// The style of the character at `unit`, or the one typing there would continue.
pub fn style_at(block: &TextBlock, unit: u32) -> Arc<Style> {
    let found = block.runs.iter().rev().find(|r| r.start <= unit);
    found.map_or_else(|| block.style.clone(), |r| r.style.clone())
}

/// Change the style between two offsets.
pub fn restyle(block: &mut TextBlock, start: u32, end: u32, edit: impl Fn(&mut Style)) {
    let length = units(&block.characters);
    let (start, end) = (start.min(length), end.min(length));
    if start >= end {
        return;
    }
    let old = spans(block);
    let changed = |style: &Arc<Style>| {
        let mut style = Style::clone(style);
        edit(&mut style);
        Arc::new(style)
    };
    let mut out = Vec::with_capacity(old.len() + 2);
    for (index, span) in old.iter().enumerate() {
        let until = old.get(index + 1).map_or(length, |next| next.start);
        let (from, to) = (span.start.max(start), until.min(end));
        if from >= to {
            out.push(span.clone());
            continue;
        }
        if span.start < from {
            out.push(span.clone());
        }
        out.push(Run { start: from, style: changed(&span.style) });
        if to < until {
            out.push(Run { start: to, style: span.style.clone() });
        }
    }
    store(block, out, length);
}

/// Replace the characters between two offsets. The new ones take the style before them.
pub fn replace(block: &mut TextBlock, start: u32, end: u32, with: &str) {
    let length = units(&block.characters);
    let (start, end) = (start.min(length), end.clamp(start.min(length), length));
    let (from, to) = (byte_at(&block.characters, start), byte_at(&block.characters, end));
    let added = units(with);
    let typed = style_at(block, if start == end { start.saturating_sub(1) } else { start });
    let old = spans(block);
    let mut out: Vec<Run> = old.iter().filter(|r| r.start < start).cloned().collect();
    if added > 0 {
        out.push(Run { start, style: typed });
    }
    if end < length {
        out.push(Run { start: start + added, style: style_at(block, end) });
    }
    out.extend(old.iter().filter(|r| r.start > end).map(|r| Run { start: r.start - (end - start) + added, style: r.style.clone() }));
    if out.is_empty() {
        out.push(Run { start: 0, style: style_at(block, start) });
    }
    if !block.lines.is_empty() {
        let line_at = |byte: usize| block.characters[..byte].matches('\n').count();
        let (first, last) = (line_at(from), line_at(to));
        let mut lines = block.lines.to_vec();
        lines.resize(block.characters.matches('\n').count() + 1, Default::default());
        let kind = lines[first];
        lines.splice(first..=last, std::iter::repeat_n(kind, with.matches('\n').count() + 1));
        block.lines = lines.into();
    }
    let mut text = String::with_capacity(block.characters.len() + with.len());
    text.push_str(&block.characters[..from]);
    text.push_str(with);
    text.push_str(&block.characters[to..]);
    block.characters = text.into();
    store(block, out, length - (end - start) + added);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(text: &str) -> TextBlock {
        TextBlock { characters: text.into(), ..TextBlock::default() }
    }

    fn sized(size: f32) -> impl Fn(&mut Style) {
        move |s| s.size = size
    }

    /// Size of every UTF-16 unit.
    fn sizes(b: &TextBlock) -> Vec<f32> {
        (0..units(&b.characters)).map(|i| style_at(b, i).size).collect()
    }

    #[test]
    fn restyling_splits_and_joins_spans() {
        let mut b = block("abcdef");
        restyle(&mut b, 2, 4, sized(20.0));
        assert_eq!(sizes(&b), [12.0, 12.0, 20.0, 20.0, 12.0, 12.0]);
        restyle(&mut b, 0, 3, sized(20.0));
        assert_eq!(sizes(&b), [20.0, 20.0, 20.0, 20.0, 12.0, 12.0]);
        assert_eq!(b.runs.len(), 2);
        restyle(&mut b, 0, 99, sized(20.0));
        assert!(b.runs.is_empty() && b.style.size == 20.0);
    }

    #[test]
    fn typing_continues_the_style_before_the_caret() {
        let mut b = block("가나다라");
        restyle(&mut b, 0, 2, sized(30.0));
        replace(&mut b, 2, 2, "XY");
        assert_eq!((&*b.characters, sizes(&b)), ("가나XY다라", vec![30.0, 30.0, 30.0, 30.0, 12.0, 12.0]));
        replace(&mut b, 1, 5, "");
        assert_eq!((&*b.characters, sizes(&b)), ("가라", vec![30.0, 12.0]));
        replace(&mut b, 0, 2, "");
        assert_eq!(&*b.characters, "");
        replace(&mut b, 0, 0, "새 글");
        assert_eq!(sizes(&b), [30.0; 3]);
    }

    #[test]
    fn offsets_count_as_browsers_do() {
        let mut b = block("a😀b");
        assert_eq!(units(&b.characters), 4);
        replace(&mut b, 1, 3, "-");
        assert_eq!(&*b.characters, "a-b");
        assert_eq!(byte_at("a😀b", 2), 1);
    }

    #[test]
    fn list_lines_follow_line_breaks() {
        use crate::node::{Line, ListKind};
        let bullet = Line { list: ListKind::Unordered, indent: 1 };
        let mut b = TextBlock { lines: [bullet, Line::default()].into(), ..block("one\ntwo") };
        replace(&mut b, 3, 3, "\nmore");
        assert_eq!(&b.lines[..], [bullet, bullet, Line::default()]);
        replace(&mut b, 3, 9, "");
        assert_eq!((&*b.characters, &b.lines[..]), ("onetwo", &[bullet][..]));
    }
}
