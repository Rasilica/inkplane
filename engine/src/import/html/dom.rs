//! A forgiving HTML reader: it never fails, it only drops what it cannot place.

const DEEPEST: usize = 96;
const ELEMENTS: usize = 20_000;

#[derive(Default)]
pub struct Node {
    /// Empty for a text node.
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub text: String,
    pub kids: Vec<usize>,
    pub parent: Option<usize>,
}

impl Node {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == name).map(|a| a.1.as_str())
    }
}

pub struct Dom {
    /// Node 0 is a made-up `body` that holds everything.
    pub nodes: Vec<Node>,
    pub styles: String,
    /// A script or a sheet loads Tailwind; another configures it.
    pub tailwind: bool,
    pub configured: bool,
    pub title: String,
}

const VOID: &[&str] = &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"];

/// Whether a start tag `new` ends the open element `open`.
fn ends(open: &str, new: &str) -> bool {
    match open {
        "p" => matches!(new, "p" | "div" | "ul" | "ol" | "table" | "section" | "article" | "header" | "footer" | "nav" | "main" | "aside" | "form" | "pre" | "blockquote" | "figure" | "hr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"),
        "li" => new == "li",
        "td" | "th" => matches!(new, "td" | "th" | "tr" | "tbody" | "tfoot"),
        "tr" => matches!(new, "tr" | "tbody" | "tfoot"),
        "thead" | "tbody" => matches!(new, "tbody" | "tfoot"),
        "option" => matches!(new, "option" | "optgroup"),
        "dt" | "dd" => matches!(new, "dt" | "dd"),
        _ => false,
    }
}

pub fn entities(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let len = rest[1..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '#')).map_or(rest.len(), |i| i + 1);
        let name = &rest[1..len];
        let found = match name {
            "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'), "quot" => Some('"'), "apos" => Some('\''),
            "nbsp" => Some('\u{a0}'), "copy" => Some('©'), "reg" => Some('®'), "trade" => Some('™'), "middot" => Some('·'),
            "bull" => Some('•'), "hellip" => Some('…'), "mdash" => Some('—'), "ndash" => Some('–'), "times" => Some('×'),
            "larr" => Some('←'), "rarr" => Some('→'), "uarr" => Some('↑'), "darr" => Some('↓'), "check" => Some('✓'),
            "lsquo" => Some('‘'), "rsquo" => Some('’'), "ldquo" => Some('“'), "rdquo" => Some('”'), "laquo" => Some('«'), "raquo" => Some('»'),
            _ => name.strip_prefix('#').and_then(|n| match n.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok(),
                None => n.parse().ok(),
            }).and_then(char::from_u32),
        };
        match found {
            Some(c) => {
                out.push(c);
                rest = &rest[len..];
                rest = rest.strip_prefix(';').unwrap_or(rest);
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// Where `</name` starts in `s`, ignoring case.
fn closing(s: &str, name: &str) -> Option<usize> {
    s.match_indices("</").find(|(i, _)| s.as_bytes().get(i + 2..i + 2 + name.len()).is_some_and(|b| b.eq_ignore_ascii_case(name.as_bytes()))).map(|m| m.0)
}

/// The inside of a start tag up to `>`: attributes and how many bytes they took.
fn attributes(s: &str) -> (Vec<(String, String)>, usize) {
    let b = s.as_bytes();
    let (mut i, mut out) = (0, Vec::new());
    let until = |mut i: usize, stop: &dyn Fn(u8) -> bool| {
        while i < b.len() && !stop(b[i]) {
            i += 1;
        }
        i
    };
    let space = |c: u8| c.is_ascii_whitespace();
    while i < b.len() && b[i] != b'>' {
        if space(b[i]) || b[i] == b'/' {
            i += 1;
            continue;
        }
        let end = until(i + 1, &|c| space(c) || matches!(c, b'=' | b'>' | b'/'));
        let name = s[i..end].to_ascii_lowercase();
        i = until(end, &|c| !space(c));
        let mut value = "";
        if b.get(i) == Some(&b'=') {
            i = until(i + 1, &|c| !space(c));
            if let Some(&q) = b.get(i).filter(|c| matches!(c, b'"' | b'\'')) {
                let end = until(i + 1, &|c| c == q);
                value = &s[i + 1..end];
                i = (end + 1).min(b.len());
            } else {
                let end = until(i, &|c| space(c) || c == b'>');
                value = &s[i..end];
                i = end;
            }
        }
        if out.len() < 64 {
            out.push((name, entities(value)));
        }
    }
    (out, (i + 1).min(b.len()))
}

impl Dom {
    /// Sheets count in the order they come in, and maybe only for some media.
    fn add_styles(&mut self, attrs: &[(String, String)], css: &str) {
        let media = attrs.iter().find(|a| a.0 == "media").map_or("", |a| a.1.trim());
        self.styles.push_str(&match (media, css.strip_suffix(';').filter(|rule| rule.starts_with("@import \""))) {
            ("" | "all", _) => format!("{css}\n"),
            (_, Some(rule)) => format!("{rule} {media};\n"),
            _ => format!("@media {media} {{{css}}}\n"),
        });
    }

    fn add(&mut self, parent: usize, mut node: Node) -> usize {
        node.parent = Some(parent);
        let id = self.nodes.len();
        self.nodes.push(node);
        self.nodes[parent].kids.push(id);
        id
    }
}

pub fn parse(source: &str) -> Dom {
    let root = Node { tag: "body".into(), ..Node::default() };
    let mut dom = Dom { nodes: vec![root], styles: String::new(), title: String::new(), tailwind: false, configured: false };
    let mut open = vec![0usize];
    let mut rest = source;
    while !rest.is_empty() && dom.nodes.len() < ELEMENTS {
        let top = *open.last().unwrap_or(&0);
        let next = rest.as_bytes().get(1).copied().unwrap_or(0);
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |i| &rest[i + 3..]);
        } else if rest.starts_with('<') && (next == b'!' || next == b'?') {
            rest = rest.find('>').map_or("", |i| &rest[i + 1..]);
        } else if rest.starts_with("</") {
            let end = rest.find('>').unwrap_or(rest.len());
            let name = rest[2..end].trim().to_ascii_lowercase();
            if let Some(at) = open.iter().rposition(|&n| dom.nodes[n].tag == name).filter(|&at| at > 0) {
                open.truncate(at);
            }
            rest = rest.get(end + 1..).unwrap_or("");
        } else if rest.starts_with('<') && next.is_ascii_alphabetic() {
            rest = start_tag(&mut dom, &mut open, &rest[1..]);
        } else {
            let first = rest.chars().next().map_or(1, char::len_utf8);
            let end = rest[first..].find('<').map_or(rest.len(), |i| i + first);
            let node = Node { text: entities(&rest[..end]), ..Node::default() };
            dom.add(top, node);
            rest = &rest[end..];
        }
    }
    dom
}

fn start_tag<'a>(dom: &mut Dom, open: &mut Vec<usize>, s: &'a str) -> &'a str {
    let end = s.find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/').unwrap_or(s.len());
    let tag = s[..end].to_ascii_lowercase();
    let (attrs, used) = attributes(&s[end..]);
    let mut rest = &s[end + used..];
    if matches!(tag.as_str(), "script" | "style" | "textarea" | "title" | "noscript" | "template" | "svg") {
        let close = closing(rest, &tag).unwrap_or(rest.len());
        let inner = &rest[..close];
        let after = rest[close..].find('>').map_or("", |i| &rest[close + i + 1..]);
        let top = *open.last().unwrap_or(&0);
        match tag.as_str() {
            "style" => dom.add_styles(&attrs, inner),
            "title" => dom.title = entities(inner.trim()),
            "textarea" => {
                let id = dom.add(top, Node { tag, attrs, ..Node::default() });
                dom.add(id, Node { text: entities(inner), ..Node::default() });
            }
            // The drawing is handed on as written.
            "svg" => {
                let whole = format!("<svg{}{inner}</svg>", &s[end..end + used]);
                let self_closed = s[end..end + used].ends_with("/>");
                let text = if self_closed { format!("<svg{}", &s[end..end + used]) } else { whole };
                dom.add(top, Node { tag, attrs, text, ..Node::default() });
                if self_closed {
                    return rest;
                }
            }
            "script" => {
                dom.tailwind |= attrs.iter().any(|(k, v)| k == "src" && v.contains("tailwindcss"));
                dom.configured |= inner.contains("tailwind.config");
            }
            _ => {}
        }
        return after;
    }
    if matches!(tag.as_str(), "html" | "head" | "body") {
        if tag == "body" {
            dom.nodes[0].attrs = attrs;
        }
        return rest;
    }
    if tag == "link" {
        let value = |name: &str| attrs.iter().find(|a| a.0 == name).map_or("", |a| a.1.as_str());
        dom.tailwind |= value("href").contains("tailwindcss");
        let kinds = value("rel").to_ascii_lowercase();
        let (is_sheet, is_other) = (kinds.split_whitespace().any(|k| k == "stylesheet"), kinds.contains("alternate"));
        if is_sheet && !is_other && !value("href").is_empty() && attrs.iter().all(|a| a.0 != "disabled") {
            let rule = format!("@import \"{}\";", value("href").replace('"', "%22"));
            dom.add_styles(&attrs, &rule);
        }
        return rest;
    }
    if let Some(at) = open.iter().skip(1).rposition(|&n| ends(&dom.nodes[n].tag, &tag)).map(|i| i + 1) {
        // Only the innermost run: a list inside an item does not end that item.
        if open[at..].iter().all(|&n| !matches!(dom.nodes[n].tag.as_str(), "ul" | "ol" | "table" | "select")) {
            open.truncate(at);
        }
    }
    let top = *open.last().unwrap_or(&0);
    let void = VOID.contains(&tag.as_str());
    let id = dom.add(top, Node { tag, attrs, ..Node::default() });
    if !void && open.len() < DEEPEST {
        open.push(id);
    }
    rest = rest.strip_prefix('\n').filter(|_| dom.nodes[id].tag == "pre").unwrap_or(rest);
    rest
}
