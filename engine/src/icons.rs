//! The Lucide icons, by name and by words, without a network.

use std::{io::Read, sync::OnceLock};

static PACKED: &[u8] = include_bytes!("../assets/icons/lucide.zst");

pub struct Icon {
    /// The current name first, then older ones.
    pub names: &'static str,
    tags: &'static str,
    /// What is inside its SVG, 24 pixels wide and high.
    pub body: &'static str,
}

impl Icon {
    pub fn name(&self) -> &'static str {
        self.names.split(',').next().unwrap_or("")
    }

    /// A whole drawing. `color` is one that CSS knows.
    pub fn svg(&self, color: &str, weight: f32) -> String {
        let color = color.replace(['"', '<', '&'], "");
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="{color}" stroke-width="{weight}" stroke-linecap="round" stroke-linejoin="round">{}</svg>"#,
            self.body
        )
    }

    /// How well a word names the icon; lower is better.
    fn rank(&self, word: &str) -> Option<usize> {
        let in_list = |list: &str, fits: fn(&str, &str) -> bool| list.split(',').any(|one| fits(one, word));
        if in_list(self.names, |a, b| a == b) {
            return Some(0);
        }
        if in_list(self.names, |a, b| a.split('-').any(|part| part == b)) {
            return Some(1);
        }
        if in_list(self.tags, |a, b| a == b) {
            return Some(2);
        }
        if self.names.contains(word) {
            return Some(3);
        }
        self.tags.contains(word).then_some(4)
    }
}

pub fn all() -> &'static [Icon] {
    static ALL: OnceLock<Vec<Icon>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut text = String::new();
        if let Ok(mut decoder) = ruzstd::decoding::StreamingDecoder::new(PACKED) {
            // The file is part of the program, and a test reads it.
            let _ = decoder.read_to_string(&mut text);
        }
        let text: &'static str = text.leak();
        text.lines()
            .filter_map(|line| {
                let mut parts = line.split('\t');
                Some(Icon { names: parts.next()?, tags: parts.next()?, body: parts.next()? })
            })
            .collect()
    })
}

/// An icon by one of its names; `lucide:heart` and `Heart` are understood too.
pub fn find(name: &str) -> Option<&'static Icon> {
    let name = name.rsplit([':', '/']).next().unwrap_or(name).trim();
    let mut plain = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            plain.push('-');
        }
        plain.extend(if matches!(c, '_' | ' ') { '-' } else { c }.to_lowercase());
    }
    let has = |name: &str| all().iter().find(|icon| icon.names.split(',').any(|n| n == name));
    has(&plain).or_else(|| has(plain.strip_prefix("lucide-")?))
}

/// The icons that all words of `query` lead to, the best first.
pub fn search(query: &str) -> Vec<&'static Icon> {
    let words: Vec<String> = query.split([' ', '-', ',']).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    let rank = |icon: &Icon| words.iter().map(|w| icon.rank(w)).sum::<Option<usize>>();
    let mut found: Vec<_> = all().iter().filter_map(|icon| Some((rank(icon)?, icon.name().len(), icon))).collect();
    found.sort_by_key(|f| (f.0, f.1, f.2.names));
    found.into_iter().map(|f| f.2).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_can_be_found_and_drawn() {
        assert!(all().len() > 2000);
        let mut texts = crate::text::Texts::new(crate::text::Fonts::new(false));
        for icon in all() {
            let drawing = crate::import::svg::read(&icon.svg("#112233", 2.0), &crate::fig::Origin::blank(), &mut texts).unwrap();
            assert!(drawing.skipped.is_empty() && find(icon.name()).is_some(), "{}", icon.names);
        }
    }

    #[test]
    fn names_are_found_in_every_spelling_and_by_words() {
        for name in ["house", "home", "lucide:home", "lucide/house", "House", "lucide-house"] {
            assert_eq!(find(name).unwrap().name(), "house", "{name}");
        }
        assert_eq!(find("CircleAlert").unwrap().names, find("alert-circle").unwrap().names);
        assert!(find("no-such-icon").is_none());
        assert_eq!(search("heart")[0].name(), "heart");
        assert!(search("delete").iter().any(|i| i.name() == "trash"));
        assert!(search("arrow left").iter().take(5).all(|i| i.names.contains("arrow") && i.names.contains("left")));
        assert!(search("zzz").is_empty());
    }
}
