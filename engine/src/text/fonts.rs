//! Font collection: bundled files, files the user adds and, on the desktop, system fonts.

use crate::node::Font;
use parley::fontique::{
    Attributes, Blob, Collection, CollectionOptions, FallbackKey, FontInfoOverride, FontStyle, FontWeight, FontWidth, QueryFamily, QueryStatus, Script, SourceCache,
};
use parley::{FontContext, GenericFamily, LayoutContext};
use rustc_hash::FxHashMap;
use skrifa::MetadataProvider;
use std::sync::Arc;

/// Scripts whose missing characters are looked up in the added fonts.
const SCRIPTS: [&[u8; 4]; 12] = [
    b"Latn", b"Hang", b"Hani", b"Hira", b"Kana", b"Cyrl", b"Grek", b"Zyyy", b"Zinh", b"Arab", b"Hebr", b"Thai",
];

/// Families of the system with signs that few others have, such as those of mathematics.
const SIGNS: [&str; 7] = ["Apple Symbols", "STIX Two Math", "Segoe UI Symbol", "Cambria Math", "Noto Sans Math", "Noto Sans Symbols 2", "DejaVu Sans"];

/// Families for which Figma leaves 1.2 of their size to a line, and not the 1.448 their files ask for.
const FIGMA_LINES: [&str; 5] = ["Noto Sans KR", "Noto Sans JP", "Noto Sans SC", "Noto Sans TC", "Noto Sans HK"];

/// Vertical metrics for a font size of one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Metrics {
    pub ascent: f32,
    pub descent: f32,
    pub gap: f32,
    pub cap_height: f32,
    /// Which file the face comes from.
    pub file: Option<u64>,
}

impl Default for Metrics {
    fn default() -> Self {
        Self { ascent: 0.95, descent: 0.25, gap: 0.0, cap_height: 0.7, file: None }
    }
}

/// Whether the letters of a font have colors of their own, as emoji do.
pub(super) fn has_pictures(face: &skrifa::FontRef) -> bool {
    use skrifa::raw::TableProvider;
    face.colr().is_ok() || face.sbix().is_ok() || face.cbdt().is_ok()
}

pub struct Fonts {
    pub(super) fonts: FontContext,
    pub(super) layouts: LayoutContext<u16>,
    known: FxHashMap<Arc<str>, bool>,
    metrics: FxHashMap<Font, Metrics>,
    /// Families that fill in for missing ones, best first.
    fallback: Vec<String>,
    /// Families made of the letters that a document keeps of its fonts.
    pub(super) kept: FxHashMap<Font, String>,
    /// Grows when the set of fonts changes, so cached layouts can be dropped.
    pub revision: u32,
}

impl Fonts {
    pub fn new(system: bool) -> Self {
        let options = CollectionOptions { shared: false, system_fonts: system };
        let mut collection = Collection::new(options);
        if system {
            let signs: Vec<_> = SIGNS.iter().filter_map(|name| collection.family_id(name)).collect();
            for script in SCRIPTS {
                // Asked for now, since the system is not asked about a script that has fonts.
                let key = FallbackKey::new(Script::from_bytes(*script), None);
                let _ = collection.fallback_families(key).count();
                collection.append_fallbacks(key, signs.iter().copied());
            }
        }
        Self {
            fonts: FontContext { collection, source_cache: SourceCache::default() },
            layouts: LayoutContext::new(),
            known: FxHashMap::default(),
            metrics: FxHashMap::default(),
            fallback: Vec::new(),
            kept: FxHashMap::default(),
            revision: 0,
        }
    }

    /// The same fonts for another scene. Font files are shared.
    pub fn fork(&self) -> Self {
        Self {
            fonts: self.fonts.clone(),
            layouts: LayoutContext::new(),
            known: self.known.clone(),
            metrics: self.metrics.clone(),
            fallback: self.fallback.clone(),
            kept: self.kept.clone(),
            revision: self.revision,
        }
    }

    /// Add a font file and return the family names in it. Damaged files add nothing.
    pub fn add(&mut self, data: Vec<u8>) -> Vec<String> {
        self.register(Blob::from(data))
    }

    /// Add a font that is part of the program, without a copy in memory.
    pub fn add_static(&mut self, data: &'static [u8]) -> Vec<String> {
        self.register(Blob::new(Arc::new(data)))
    }

    fn register(&mut self, data: Blob<u8>) -> Vec<String> {
        let blob = data.clone();
        let mut ids: Vec<_> = self.fonts.collection.register_fonts(data.clone(), None).iter().map(|(id, _)| *id).collect();
        // Designers pick “Pretendard” whichever of its files is installed.
        let short = ids
            .first()
            .and_then(|id| self.fonts.collection.family_name(*id))
            .and_then(|name| name.strip_suffix(" Variable"))
            .map(str::to_owned);
        if let Some(short) = short {
            let name = FontInfoOverride { family_name: Some(&short), ..FontInfoOverride::default() };
            ids.splice(0..0, self.fonts.collection.register_fonts(data, Some(name)).iter().map(|(id, _)| *id));
        }
        let names: Vec<String> =
            ids.iter().filter_map(|id| self.fonts.collection.family_name(*id).map(str::to_owned)).collect();
        for name in &names {
            if !self.fallback.contains(name) {
                self.fallback.push(name.clone());
            }
        }
        if skrifa::FontRef::from_index(blob.as_ref(), 0).is_ok_and(|face| has_pictures(&face)) {
            self.fonts.collection.append_generic_families(GenericFamily::Emoji, ids.iter().copied());
        }
        for script in SCRIPTS {
            let key = FallbackKey::new(Script::from_bytes(*script), None);
            self.fonts.collection.append_fallbacks(key, ids.iter().copied());
        }
        self.changed();
        names
    }

    pub(super) fn changed(&mut self) {
        self.known.clear();
        self.metrics.clear();
        self.revision += 1;
    }

    pub fn has(&mut self, family: &str) -> bool {
        if let Some(known) = self.known.get(family) {
            return *known;
        }
        let found = self.fonts.collection.family_id(family).is_some();
        self.known.insert(family.into(), found);
        found
    }

    /// A font whose letters have one width, for a missing one that is named like such a font.
    pub(super) fn even(&mut self, family: &str) -> Option<&'static str> {
        const NAMED: [&str; 6] = ["mono", "code", "courier", "consol", "menlo", "monaco"];
        const COMMON: [&str; 7] = ["Roboto Mono", "JetBrains Mono", "Menlo", "Consolas", "DejaVu Sans Mono", "Liberation Mono", "Courier New"];
        if self.has(family) {
            return None;
        }
        let name = family.to_lowercase();
        NAMED.iter().any(|w| name.contains(w)).then(|| COMMON.into_iter().find(|f| self.has(f))).flatten()
    }

    /// Vertical metrics of the face a style names, whatever font its characters end up using.
    pub(super) fn metrics(&mut self, font: &Font) -> Metrics {
        if let Some(found) = self.metrics.get(font) {
            return *found;
        }
        let (weight, width, style) = attributes(&font.style);
        let (kept, even) = (self.kept(font), self.even(&font.family));
        let FontContext { collection, source_cache } = &mut self.fonts;
        let mut query = collection.query(source_cache);
        let names = std::iter::once(&*font.family).chain(kept.as_deref()).chain(even).chain(self.fallback.iter().map(String::as_str));
        query.set_families(names.map(QueryFamily::Named));
        query.set_attributes(Attributes { width, style, weight });
        let mut out = Metrics::default();
        query.matches_with(|found| {
            let Ok(face) = skrifa::FontRef::from_index(found.blob.as_ref(), found.index) else {
                return QueryStatus::Continue;
            };
            let m = face.metrics(skrifa::instance::Size::new(1.0), skrifa::instance::LocationRef::default());
            out = Metrics {
                ascent: m.ascent,
                descent: -m.descent,
                gap: m.leading,
                cap_height: m.cap_height.unwrap_or(out.cap_height),
                file: Some(found.blob.id()),
            };
            QueryStatus::Stop
        });
        if FIGMA_LINES.contains(&&*font.family) {
            (out.ascent, out.descent, out.gap) = (1.0, 0.2, 0.0);
        }
        self.metrics.insert(font.clone(), out);
        out
    }

    pub(super) fn fallback(&self) -> &[String] {
        &self.fallback
    }

    pub fn families(&mut self) -> Vec<String> {
        let mut names: Vec<String> = self.fonts.collection.family_names().map(str::to_owned).collect();
        names.retain(|name| !name.starts_with('.'));
        names.sort_unstable_by_key(|name| name.to_lowercase());
        names.dedup();
        names
    }

    /// Style names a family offers, in Figma's spelling.
    pub fn styles(&mut self, family: &str) -> Vec<String> {
        let Some(info) = self.fonts.collection.family_by_name(family) else { return Vec::new() };
        let mut faces: Vec<(bool, u16)> = Vec::new();
        for font in info.fonts() {
            let italic = !matches!(font.style(), FontStyle::Normal);
            match font.axes().iter().find(|axis| &axis.tag.to_be_bytes() == b"wght") {
                Some(axis) => faces.extend(
                    WEIGHTS
                        .iter()
                        .map(|(_, weight)| *weight)
                        .filter(|w| (axis.min..=axis.max).contains(&f32::from(*w)))
                        .map(|w| (italic, w)),
                ),
                None => faces.push((italic, font.weight().value() as u16)),
            }
        }
        faces.sort_unstable();
        faces.dedup();
        faces.into_iter().map(|(italic, weight)| style_name(weight, italic)).collect()
    }
}

const WEIGHTS: [(&str, u16); 9] = [
    ("Thin", 100),
    ("ExtraLight", 200),
    ("Light", 300),
    ("Regular", 400),
    ("Medium", 500),
    ("SemiBold", 600),
    ("Bold", 700),
    ("ExtraBold", 800),
    ("Black", 900),
];

pub fn style_name(weight: u16, italic: bool) -> String {
    let name = WEIGHTS.iter().min_by_key(|(_, w)| w.abs_diff(weight)).map_or("Regular", |(name, _)| *name);
    match (italic, name) {
        (true, "Regular") => "Italic".to_owned(),
        (true, name) => format!("{name} Italic"),
        (false, name) => name.to_owned(),
    }
}

/// Weight, width and slant from a style name such as “Semi Bold Condensed Italic”.
pub fn attributes(style: &str) -> (FontWeight, FontWidth, FontStyle) {
    let name: String = style.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    // Longer words first: “extrabold” also contains “bold”.
    let weight = if has(&["extralight", "ultralight"]) {
        200.0
    } else if has(&["thin", "hairline"]) {
        100.0
    } else if has(&["semibold", "demibold", "demi"]) {
        600.0
    } else if has(&["extrabold", "ultrabold"]) {
        800.0
    } else if has(&["black", "heavy"]) {
        900.0
    } else if has(&["light"]) {
        300.0
    } else if has(&["medium"]) {
        500.0
    } else if has(&["bold"]) {
        700.0
    } else {
        name.chars().filter(char::is_ascii_digit).collect::<String>().parse::<f32>().map_or(400.0, |w| w.clamp(1.0, 1000.0))
    };
    let width = if has(&["extracondensed"]) {
        0.625
    } else if has(&["semicondensed"]) {
        0.875
    } else if has(&["condensed", "narrow"]) {
        0.75
    } else if has(&["extended", "expanded"]) {
        1.25
    } else {
        1.0
    };
    let slant = if has(&["italic"]) {
        FontStyle::Italic
    } else if has(&["oblique"]) {
        FontStyle::Oblique(None)
    } else {
        FontStyle::Normal
    };
    (FontWeight::new(weight), FontWidth::from_ratio(width), slant)
}
