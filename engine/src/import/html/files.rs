//! The style sheets and pictures of a web page that are files of their own, by their addresses.

use super::css::{split, without_comments};
use std::{cell::RefCell, collections::{BTreeSet, HashMap}};

/// Sheets that import others go this deep.
const DEEPEST: usize = 8;

#[derive(Debug, Default)]
pub struct Files {
    /// The address of the page, which the others are relative to.
    pub base: String,
    all: HashMap<String, (String, Vec<u8>)>,
    /// What was asked for and is not here.
    missing: RefCell<BTreeSet<String>>,
}

/// An address as a page at `base` means it.
pub fn join(base: &str, reference: &str) -> String {
    let reference = reference.trim();
    let scheme = reference.split([':', '/', '?', '#']).next().unwrap_or_default();
    if reference[scheme.len()..].starts_with(':') && scheme.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return reference.to_owned();
    }
    let Some((kind, rest)) = base.split_once("://") else { return reference.to_owned() };
    if let Some(other) = reference.strip_prefix("//") {
        return format!("{kind}://{other}");
    }
    let plain = rest.split(['?', '#']).next().unwrap_or_default();
    let (host, path) = plain.split_once('/').unwrap_or((plain, ""));
    if reference.starts_with(['?', '#']) || reference.is_empty() {
        return format!("{kind}://{host}/{path}{reference}");
    }
    let (way, query) = reference.find(['?', '#']).map_or((reference, ""), |at| reference.split_at(at));
    let mut parts: Vec<&str> = if way.starts_with('/') { Vec::new() } else { path.split('/').collect() };
    parts.pop();
    for part in way.trim_start_matches('/').split('/') {
        match part {
            "." => {}
            ".." => _ = parts.pop(),
            _ => parts.push(part),
        }
    }
    format!("{kind}://{host}/{}{query}", parts.join("/"))
}

impl Files {
    pub fn add(&mut self, url: &str, kind: &str, bytes: Vec<u8>) {
        let kind = kind.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
        self.all.insert(url.split('#').next().unwrap_or_default().to_owned(), (kind, bytes));
    }

    /// The kind of a file and what is in it. `url` may be relative to the page.
    pub fn get(&self, url: &str) -> Option<(&str, &[u8])> {
        let url = join(&self.base, url);
        let url = url.split('#').next().unwrap_or_default();
        let found = self.all.get(url).map(|(kind, bytes)| (kind.as_str(), bytes.as_slice()));
        if found.is_none() && ["http://", "https://"].iter().any(|scheme| url.starts_with(scheme)) {
            self.missing.borrow_mut().insert(url.to_owned());
        }
        found
    }

    /// The addresses that were asked for in vain.
    pub fn missing(&self) -> Vec<String> {
        self.missing.borrow().iter().cloned().collect()
    }

    /// The sheets of the page as one, with addresses that do not depend on where they were written.
    /// Also how many of them are not here.
    pub fn sheet(&self, css: &str) -> (String, usize) {
        let mut lost = 0;
        (self.gathered(css, &self.base, 0, &mut lost), lost)
    }

    fn gathered(&self, css: &str, base: &str, depth: usize, lost: &mut usize) -> String {
        let css = without_comments(css);
        let (mut out, mut rest) = (String::with_capacity(css.len()), css.as_str());
        // How much is left where the next of each begins.
        let next = |rest: &str, word: &str| rest.find(word).map_or(0, |at| rest.len() - at);
        let (mut import, mut address) = (next(rest, "@import"), next(rest, "url("));
        loop {
            if import > rest.len() {
                import = next(rest, "@import");
            }
            if address > rest.len() {
                address = next(rest, "url(");
            }
            let left = import.max(address);
            if left == 0 {
                break;
            }
            let (before, from) = rest.split_at(rest.len() - left);
            out.push_str(before);
            rest = from;
            if let Some(after) = rest.strip_prefix("url(") {
                let (url, used) = inside(after);
                out.push_str(&format!("url(\"{}\"", join(base, url).replace('"', "%22")));
                rest = &after[used..];
                continue;
            }
            let rule = split(rest, |c| c == ';')[0];
            rest = rest[rule.len()..].strip_prefix(';').unwrap_or("");
            let (target, media) = target(&rule["@import".len()..]);
            let url = join(base, target);
            match self.get(&url).filter(|_| depth < DEEPEST) {
                Some((_, bytes)) => {
                    let inner = self.gathered(&String::from_utf8_lossy(bytes), &url, depth + 1, lost);
                    out.push_str(&if media.is_empty() { format!("{inner}\n") } else { format!("@media {media} {{{inner}}}\n") });
                }
                None => *lost += 1,
            }
        }
        out + rest
    }
}

/// The inside of a text that begins with a quote.
fn quoted(text: &str) -> Option<&str> {
    let quote = text.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    text[1..].split(quote).next()
}

/// The address after `url(`, and how much of the text comes before the bracket that closes it.
fn inside(text: &str) -> (&str, usize) {
    let lead = text.len() - text.trim_start().len();
    match quoted(&text[lead..]) {
        Some(url) => (url, (lead + url.len() + 2).min(text.len())),
        None => {
            let url = text.split(')').next().unwrap_or_default();
            (url.trim(), url.len())
        }
    }
}

/// What an `@import` names, and the media it is for.
fn target(rule: &str) -> (&str, String) {
    let rule = rule.trim();
    let (target, rest) = match rule.strip_prefix("url(") {
        Some(after) => {
            let (url, used) = inside(after);
            (url, after[used..].trim_start().trim_start_matches(')'))
        }
        None => quoted(rule).map_or((rule, ""), |url| (url, rule.get(url.len() + 2..).unwrap_or_default())),
    };
    let media = split(rest, char::is_whitespace).into_iter().filter(|word| !word.is_empty() && !word.starts_with("layer") && !word.starts_with("supports("));
    (target.trim(), media.collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_read_like_a_browser_does() {
        let base = "https://example.com/a/b/page.html?q=1#top";
        for (reference, url) in [
            ("c.css", "https://example.com/a/b/c.css"), ("../c.css?v=1", "https://example.com/a/c.css?v=1"), ("./x/../c.css", "https://example.com/a/b/c.css"),
            ("/c.css", "https://example.com/c.css"), ("//cdn.test/c.css", "https://cdn.test/c.css"), ("http://o.test/c", "http://o.test/c"), ("cid:css-1@mhtml.blink", "cid:css-1@mhtml.blink"),
            ("data:image/png;base64,AA", "data:image/png;base64,AA"), ("#part", "https://example.com/a/b/page.html#part"), ("../../../../c", "https://example.com/c"),
        ] {
            assert_eq!(join(base, reference), url, "{reference}");
        }
        assert_eq!(join("", "a/b.png"), "a/b.png");
        assert_eq!(join("https://example.com", "a.css"), "https://example.com/a.css");
    }

    #[test]
    fn sheets_are_put_together_with_their_own_addresses() {
        let mut files = Files { base: "https://a.test/x/".into(), ..Files::default() };
        files.add("https://a.test/css/main.css", "text/css; charset=utf-8", b"@import 'more.css' screen and (min-width:1px);a{background:url(../i/a.png)}".to_vec());
        files.add("https://a.test/css/more.css", "text/css", b"b{background:url( 'b(1).png' ) no-repeat}@import url(main.css);".to_vec());
        let (css, lost) = files.sheet("@import url(\"/css/main.css\") layer(base);@import url(gone.css);c{d:e}");
        assert!(css.contains("@media screen and (min-width:1px) {b{background:url(\"https://a.test/css/b(1).png\" ) no-repeat}"), "{css}");
        assert!(css.contains("a{background:url(\"https://a.test/i/a.png\")}") && css.ends_with("c{d:e}"), "{css}");
        // Sheets that import each other come to an end.
        assert_eq!(lost, 2);
    }
}
