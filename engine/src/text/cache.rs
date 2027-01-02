//! Laid out text, shared between measuring, drawing and editing.

use super::{Fonts, Layout, Limits, layout};
use crate::node::{Font, TextBlock};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// Layouts kept before the ones not used recently are dropped.
const CAPACITY: usize = 6000;

/// Address of a block, its limits as bits and the font revision.
type Key = (usize, [u32; 2], u32);

struct Entry {
    /// Keeps the address in the key from being reused.
    _block: Arc<TextBlock>,
    layout: Arc<Layout>,
    used: u64,
}

pub struct Texts {
    pub fonts: Fonts,
    entries: FxHashMap<Key, Entry>,
    clock: u64,
    /// Something laid out since the fonts last changed has a character that none of them has.
    pub lacks: bool,
}

impl Texts {
    pub fn new(fonts: Fonts) -> Self {
        Self { fonts, entries: FxHashMap::default(), clock: 0, lacks: false }
    }

    pub fn layout(&mut self, block: &Arc<TextBlock>, limits: Limits) -> Arc<Layout> {
        let bits = |v: Option<f32>| v.map_or(u32::MAX, f32::to_bits);
        let key = (Arc::as_ptr(block) as usize, [bits(limits.width), bits(limits.height)], self.fonts.revision);
        self.clock += 1;
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.used = self.clock;
            return entry.layout.clone();
        }
        let made = Arc::new(layout(&mut self.fonts, block, limits));
        self.lacks |= made.missing > 0;
        if self.entries.len() >= CAPACITY {
            let limit = self.clock - (CAPACITY / 2) as u64;
            self.entries.retain(|_, entry| entry.used > limit);
        }
        self.entries.insert(key, Entry { _block: block.clone(), layout: made.clone(), used: self.clock });
        made
    }

    /// How far a font reaches below the baseline at this size.
    pub fn descent(&mut self, font: &Font, size: f32) -> f32 {
        self.fonts.metrics(font).descent * size
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.lacks = false;
    }
}
