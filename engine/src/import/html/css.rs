//! Style sheets as flat rules, and whether a selector fits a node.

use super::dom::Dom;

#[derive(Clone)]
pub struct Rule {
    pub selector: String,
    pub body: Vec<(String, String)>,
}

const RULES: usize = 5_000;

/// Splits at `by` outside of brackets and quotes.
pub fn split(s: &str, by: impl Fn(char) -> bool) -> Vec<&str> {
    let (mut out, mut start, mut depth, mut quote) = (Vec::new(), 0, 0u32, None);
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth = depth.saturating_sub(1),
            _ if depth == 0 && by(c) => {
                out.push(&s[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

pub fn declarations(s: &str) -> Vec<(String, String)> {
    split(s, |c| c == ';').into_iter().filter_map(|d| {
        let (k, v) = d.split_once(':')?;
        let k = k.trim();
        let k = if k.starts_with("--") { k.to_owned() } else { k.to_ascii_lowercase() };
        Some((k, v.trim().to_owned()))
    }).collect()
}

/// The text up to the `}` that closes a block that is already open, and what follows.
fn block(s: &str) -> (&str, &str) {
    let mut depth = 0u32;
    for (i, c) in s.char_indices() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => return (&s[..i], &s[i + 1..]),
            '}' => depth -= 1,
            _ => {}
        }
    }
    (s, "")
}

fn media(query: &str, super::Viewport { width, height }: super::Viewport) -> bool {
    split(query, |c| c == ',').iter().any(|q| {
        let q = q.to_ascii_lowercase();
        if q.contains("print") || q.contains("dark") {
            return false;
        }
        let px = |v: &str| v.trim().trim_end_matches("px").trim_end_matches("em").parse::<f32>().ok().map(|n| if v.ends_with("em") { n * 16.0 } else { n });
        q.split('(').skip(1).all(|f| match f.split(')').next().unwrap_or("").split_once(':') {
            Some((k, v)) if k.trim() == "min-width" => px(v.trim()).is_some_and(|n| width >= n),
            Some((k, v)) if k.trim() == "max-width" => px(v.trim()).is_some_and(|n| width <= n),
            Some((k, v)) if k.trim() == "min-height" => px(v.trim()).is_some_and(|n| height >= n),
            Some((k, v)) if k.trim() == "max-height" => px(v.trim()).is_some_and(|n| height <= n),
            Some((k, v)) if k.trim() == "orientation" => v.trim() == if height >= width { "portrait" } else { "landscape" },
            _ => true,
        })
    })
}

pub fn without_comments(source: &str) -> String {
    let (mut clean, mut rest) = (String::with_capacity(source.len()), source);
    while let Some(i) = rest.find("/*") {
        clean.push_str(&rest[..i]);
        rest = rest[i + 2..].find("*/").map_or("", |j| &rest[i + j + 4..]);
    }
    clean + rest
}

pub fn sheet(source: &str, viewport: super::Viewport) -> Vec<Rule> {
    let mut out = Vec::new();
    rules(&without_comments(source), "", viewport, 0, &mut out);
    out
}

/// Where the letters that a selector escapes are kept, so that they do not mean anything there.
const ESCAPED: u32 = 0xF_0000;

/// `.md\:p-1\/2` with each escaped letter as one that no selector uses.
fn without_escapes(selector: &str) -> String {
    let (mut out, mut rest) = (String::new(), selector);
    while let Some((before, after)) = rest.split_once('\\') {
        out.push_str(before);
        let digits = after.bytes().take(6).take_while(u8::is_ascii_hexdigit).count();
        let (code, used) = match u32::from_str_radix(&after[..digits], 16) {
            // One space ends a number.
            Ok(code) => (Some(code), digits + usize::from(after[digits..].starts_with(' '))),
            Err(_) => after.chars().next().map_or((None, 0), |c| (Some(c as u32), c.len_utf8())),
        };
        out.extend(code.and_then(|code| char::from_u32(if code < 0x1_0000 { ESCAPED + code } else { code })));
        rest = &after[used..];
    }
    out + rest
}

/// Whether a name of a selector is a name in the page.
fn is_name(selector: &str, name: &str) -> bool {
    selector.chars().map(|c| if c as u32 >= ESCAPED { char::from_u32(c as u32 - ESCAPED).unwrap_or(c) } else { c }).eq(name.chars())
}

/// The rules in `s`, with `outer` as the selector that nested ones hang on.
fn rules(s: &str, outer: &str, viewport: super::Viewport, depth: usize, out: &mut Vec<Rule>) {
    let mut rest = s;
    let mut own = String::new();
    while let Some(i) = rest.find(['{', ';']) {
        if rest.as_bytes()[i] == b';' {
            own.push_str(&rest[..=i]);
            rest = &rest[i + 1..];
            continue;
        }
        let head = rest[..i].trim();
        let (body, after) = block(&rest[i + 1..]);
        rest = after;
        if depth > 8 || out.len() >= RULES {
            continue;
        }
        if let Some(at) = head.strip_prefix('@') {
            let name = at.split(|c: char| c.is_whitespace() || c == '(').next().unwrap_or_default();
            let applies = match name.to_ascii_lowercase().as_str() {
                "media" => media(&at[name.len()..], viewport),
                "layer" | "supports" => true,
                _ => false,
            };
            if applies {
                rules(body, outer, viewport, depth + 1, out);
            }
            continue;
        }
        let selectors: Vec<String> = split(&without_escapes(head), |c| c == ',').iter().take(64).map(|part| {
            let part = part.trim();
            match outer {
                "" => part.to_owned(),
                _ if part.contains('&') => part.replace('&', outer),
                _ => format!("{outer} {part}"),
            }
        }).filter(|s| s.len() < 500).collect();
        for selector in selectors {
            rules(body, &selector, viewport, depth + 1, out);
        }
    }
    own.push_str(rest);
    if !outer.is_empty() && out.len() < RULES {
        // Own declarations come before the nested rules that were just added; order only matters between equals.
        out.push(Rule { selector: outer.to_owned(), body: declarations(&own) });
    }
}

/// Compound selectors from right to left, each with the combinator on its left.
fn compounds(selector: &str) -> Vec<(&str, char)> {
    let mut out: Vec<(&str, char)> = Vec::new();
    let mut combinator = ' ';
    let parts = split(selector, char::is_whitespace);
    for part in parts.into_iter().filter(|p| !p.is_empty()) {
        if matches!(part, ">" | "+" | "~") {
            combinator = part.chars().next().unwrap_or(' ');
        } else {
            out.push((part, combinator));
            combinator = ' ';
        }
    }
    out.reverse();
    out
}

/// `a>b` written without spaces gets them.
pub fn spaced(selector: &str) -> String {
    let (mut out, mut depth) = (String::new(), 0i32);
    let mut chars = selector.chars().peekable();
    while let Some(c) = chars.next() {
        depth += match c { '(' | '[' => 1, ')' | ']' => -1, _ => 0 };
        if depth == 0 && (c == '>' || c == '+' || c == '~' && chars.peek() != Some(&'=')) {
            out.extend([' ', c, ' ']);
        } else {
            out.push(c);
        }
    }
    out
}

/// The simple selectors of a compound: `a.b:not(c)` is `a`, `.b`, `:not(c)`.
fn simples(compound: &str) -> Vec<&str> {
    let (mut out, mut start, mut depth) = (Vec::new(), 0, 0i32);
    let mut last = ' ';
    for (i, c) in compound.char_indices() {
        if depth == 0 && i > start && matches!(c, '.' | '#' | '[' | ':') && !(c == ':' && last == ':') {
            out.push(&compound[start..i]);
            start = i;
        }
        depth += match c { '(' | '[' => 1, ')' | ']' => -1, _ => 0 };
        last = c;
    }
    out.push(&compound[start..]);
    out
}

pub fn specificity(selector: &str) -> u32 {
    compounds(selector).iter().flat_map(|c| simples(c.0)).map(|s| {
        let inner = || s.split_once('(').map_or(0, |(_, a)| split(a.trim_end_matches(')'), |c| c == ',').iter().map(|x| if x.len() < s.len() { specificity(x.trim()) } else { 0 }).max().unwrap_or(0));
        match s.as_bytes().first() {
            Some(b'#') => 1 << 16,
            Some(b'.' | b'[') => 1 << 8,
            _ if s.starts_with(":where(") => 0,
            _ if s.starts_with(":not(") || s.starts_with(":is(") => inner(),
            _ if s.starts_with("::") => 1,
            Some(b':') => 1 << 8,
            Some(b'*') | None => 0,
            _ => 1,
        }
    }).sum()
}

fn elements(dom: &Dom, node: usize) -> (Vec<usize>, usize) {
    let kids = dom.nodes[node].parent.map_or(vec![node], |p| dom.nodes[p].kids.iter().copied().filter(|&k| !dom.nodes[k].tag.is_empty()).collect());
    let at = kids.iter().position(|&k| k == node).unwrap_or(0);
    (kids, at)
}

fn nth(formula: &str, position: i64) -> bool {
    let f: String = formula.chars().filter(|c| !c.is_whitespace()).collect();
    let (a, b) = match f.as_str() {
        "odd" => (2, 1),
        "even" => (2, 0),
        _ => match f.split_once('n') {
            Some((a, b)) => (match a { "" | "+" => 1, "-" => -1, _ => a.parse().unwrap_or(0) }, b.parse().unwrap_or(0)),
            None => (0, f.parse().unwrap_or(0)),
        },
    };
    let left = position.saturating_sub(b);
    if a == 0i64 { left == 0 } else { left % a == 0 && left / a >= 0 }
}

fn simple(dom: &Dom, node: usize, s: &str, depth: usize) -> bool {
    let n = &dom.nodes[node];
    if let Some(class) = s.strip_prefix('.') {
        return n.attr("class").is_some_and(|c| c.split_whitespace().any(|x| is_name(class, x)));
    }
    if let Some(id) = s.strip_prefix('#') {
        return n.attr("id").is_some_and(|have| is_name(id, have));
    }
    if let Some(a) = s.strip_prefix('[') {
        let a = a.trim_end_matches(']');
        let Some((name, value)) = a.split_once('=') else { return n.attr(a).is_some() };
        let value = value.trim_matches(['"', '\'']);
        let op = name.chars().last().filter(|c| "^$*~".contains(*c));
        let Some(have) = n.attr(name.trim_end_matches(['^', '$', '*', '~'])) else { return false };
        return match op {
            Some('^') => have.starts_with(value),
            Some('$') => have.ends_with(value),
            Some('*') => have.contains(value),
            Some('~') => have.split_whitespace().any(|x| x == value),
            _ => have == value,
        };
    }
    if let Some(p) = s.strip_prefix(':') {
        let (name, arg) = p.split_once('(').map_or((p, ""), |(n, a)| (n, a.strip_suffix(')').unwrap_or(a)));
        let any = || depth < 4 && split(arg, |c| c == ',').iter().any(|x| matches(dom, node, x.trim(), depth + 1));
        let (kids, at) = elements(dom, node);
        return match name {
            "root" => node == 0,
            "first-child" => node != 0 && at == 0,
            "last-child" => node != 0 && at + 1 == kids.len(),
            "nth-child" => node != 0 && nth(arg, at as i64 + 1),
            "not" => !any(),
            "is" | "where" => any(),
            _ => false,
        };
    }
    s == "*" || s.is_empty() || n.tag.eq_ignore_ascii_case(s) || s.eq_ignore_ascii_case("html") && node == 0
}

pub fn matches(dom: &Dom, node: usize, selector: &str, depth: usize) -> bool {
    let parts = compounds(selector);
    !parts.is_empty() && fits(dom, node, &parts, depth, &mut 2_000)
}

/// `budget` bounds the backtracking that long descendant chains can cause.
fn fits(dom: &Dom, node: usize, parts: &[(&str, char)], depth: usize, budget: &mut u32) -> bool {
    let Some(&(compound, combinator)) = parts.first() else { return true };
    *budget = budget.saturating_sub(1);
    if *budget == 0 || !simples(compound).iter().all(|s| simple(dom, node, s, depth)) {
        return false;
    }
    let rest = &parts[1..];
    if rest.is_empty() {
        return true;
    }
    let parent = dom.nodes[node].parent;
    match combinator {
        '>' => parent.is_some_and(|p| fits(dom, p, rest, depth, budget)),
        ' ' => std::iter::successors(parent, |&p| dom.nodes[p].parent).any(|p| fits(dom, p, rest, depth, budget)),
        _ => {
            let (kids, at) = elements(dom, node);
            let before = kids[..at].iter().rev();
            before.take(if combinator == '+' { 1 } else { 64 }).any(|&k| fits(dom, k, rest, depth, budget))
        }
    }
}
