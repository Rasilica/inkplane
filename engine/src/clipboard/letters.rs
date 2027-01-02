//! Letters as Figma stores them. It draws pasted text from this until somebody edits it.

use crate::{
    blobs::Blobs,
    fields::{object, vector},
    kiwi::{Fields, Value},
    network,
    node::TextBlock,
    text::{GlyphRun, Layout, Rule, outline_glyph},
};
use kurbo::{Rect, Shape as _};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// Font file, face, axes, slant and number of a letter.
type Shape = (u64, u32, Arc<[i16]>, u32, u32);

/// Where an emoji goes. Figma has its own pictures and draws them over this outline.
const EMOJI: Rect = Rect::new(0.0, -0.07, 1.0, 0.93);

/// Outlines written so far.
#[derive(Default)]
pub struct Letters(FxHashMap<Shape, u32>);

impl Letters {
    fn outline(&mut self, run: &GlyphRun, id: u32, blobs: &mut Blobs) -> u32 {
        let slant = run.skew.map_or(0, f32::to_bits);
        *self.0.entry((run.font.data.id(), run.font.index, run.coords.clone(), slant, id)).or_insert_with(|| {
            let path = if run.has_colors() { EMOJI.to_path(0.1) } else { outline_glyph(run, id) };
            // A closing without a path stands at the start, also of a space.
            blobs.put(&[&[0], &network::encode_commands(&path)[..]].concat())
        })
    }

    /// `record` is the one of the text, which numbers its styles.
    pub fn stored(&mut self, text: &TextBlock, layout: &Layout, record: &Fields, blobs: &mut Blobs) -> Value {
        // The format counts code points, the layout UTF-16 units.
        let mut count: Vec<u32> = Vec::with_capacity(text.characters.len());
        for (at, c) in (0..).zip(text.characters.chars()) {
            count.extend(std::iter::repeat_n(at, c.len_utf16()));
        }
        let count = |unit: u32| count.get(unit as usize).copied().unwrap_or(0);
        let styles = match record.get("textData").and_then(|t| t.get("characterStyleIDs")) {
            Some(Value::Array(list)) => &list[..],
            _ => &[],
        };
        let style = |run: u16| {
            let run = usize::from(run).checked_sub(1).and_then(|at| text.runs.get(at));
            Value::Uint(run.and_then(|r| styles.get(count(r.start) as usize)?.as_u32()).unwrap_or(0))
        };
        let mut glyphs = Vec::with_capacity(layout.glyphs.len());
        for run in &layout.runs {
            for glyph in layout.glyphs_of(run) {
                let mut out = object([
                    ("commandsBlob", Value::Uint(self.outline(run, glyph.id, blobs))),
                    ("position", vector(glyph.x, glyph.y)),
                    ("fontSize", Value::Float(run.size)),
                ]);
                let Value::Object(fields) = &mut out else { continue };
                match layout.clusters.get(glyph.cluster as usize) {
                    Some(cluster) => {
                        let from = count(cluster.start);
                        fields.insert("firstCharacter", Value::Uint(from));
                        if run.has_colors() {
                            let points = text.characters.chars().skip(from as usize).take((count(cluster.end.max(1) - 1) + 1).saturating_sub(from) as usize);
                            fields.insert("emojiCodePoints", Value::Array(points.map(|c| Value::Uint(c.into())).collect()));
                        }
                    }
                    // A bullet stands for no character.
                    None => _ = fields.insert("styleID", style(run.style)),
                }
                glyphs.push(out);
            }
        }
        let rect = |r: &Rule| object([("x", Value::Float(r.x)), ("y", Value::Float(r.y)), ("w", Value::Float(r.width)), ("h", Value::Float(r.thickness))]);
        let line = |r: &Rule| object([("rects", Value::Array(vec![rect(r)])), ("styleID", style(r.style))]);
        object([
            ("layoutSize", vector(layout.size[0], layout.size[1])),
            ("glyphs", Value::Array(glyphs)),
            ("decorations", Value::Array(layout.rules.iter().map(line).collect())),
        ])
    }
}
