//! The computed style of every element.

use super::css::{self, Rule};
use super::dom::{Dom, Node};
use super::tailwind::{self, CHILDREN, PREFLIGHT};
use super::value::{Units, px, words};
use std::collections::HashMap;

pub type Style = HashMap<String, String>;

const INHERITED: &[&str] = &["color", "font-family", "font-size", "font-weight", "font-style", "line-height", "letter-spacing", "text-align", "text-transform", "white-space", "visibility", "list-style-type", "text-decoration"];

const AGENT: &str = "body{color:#000;font-size:16px;margin:8px} meta,link,base,source,track,param,area,col,colgroup,wbr,datalist,dialog,annotation{display:none}
h1{font-size:2em;margin:.67em 0;font-weight:700} h2{font-size:1.5em;margin:.83em 0;font-weight:700}
h3{font-size:1.17em;margin:1em 0;font-weight:700} h4{margin:1.33em 0;font-weight:700}
h5{font-size:.83em;margin:1.67em 0;font-weight:700} h6{font-size:.67em;margin:2.33em 0;font-weight:700}
p,dl{margin:1em 0} blockquote,figure{margin:1em 40px} ul,ol{margin:1em 0;padding-left:40px} li ul,li ol{margin:0}
ul{list-style-type:disc} ol{list-style-type:decimal} dd{margin-left:40px}
b,strong{font-weight:700} th{font-weight:700;text-align:center} i,em,cite{font-style:italic} u{text-decoration:underline} s,del{text-decoration:line-through}
a[href]{color:#0000EE;text-decoration:underline} code,kbd,samp,pre{font-family:monospace;font-size:13px} pre{white-space:pre;margin:1em 0}
small{font-size:.83em} mark{background-color:#FFFF00} center{text-align:center}
hr{margin:.5em 0;border-top:1px solid #808080} td,th{padding:1px}
button,input,select,textarea{font-size:13.333px;display:inline-block}
button{padding:1px 6px;border:2px solid #767676;background-color:#EFEFEF;text-align:center;border-radius:3px}
input[type=submit],input[type=reset],input[type=button]{padding:1px 6px;border:2px solid #767676;background-color:#EFEFEF;border-radius:3px}
input,select,textarea{padding:1px 2px;border:1px solid #767676;background-color:#FFF;border-radius:2px}";

/// `1 2 3 4` around a box: top, right, bottom, left.
pub fn around(v: &str) -> [String; 4] {
    let w = words(v);
    let at = |i: usize| w.get(i).copied().unwrap_or_default().to_owned();
    match w.len() {
        1 => [at(0), at(0), at(0), at(0)],
        2 => [at(0), at(1), at(0), at(1)],
        3 => [at(0), at(1), at(2), at(1)],
        _ => [at(0), at(1), at(2), at(3)],
    }
}

const SIDES: [&str; 4] = ["top", "right", "bottom", "left"];
const STYLES: &[&str] = &["none", "solid", "dashed", "dotted", "double", "hidden", "groove", "ridge", "inset", "outset"];

/// Writes a declaration as the longhands the layers are made from.
fn put(out: &mut Style, key: &str, value: &str) {
    let mut set = |k: String, v: &str| {
        out.insert(k, v.to_owned());
    };
    match key {
        "margin" | "padding" => around(value).iter().zip(SIDES).for_each(|(v, s)| set(format!("{key}-{s}"), v)),
        "inset" => around(value).iter().zip(SIDES).for_each(|(v, s)| set(s.into(), v)),
        "border-width" | "border-style" | "border-color" => around(value).iter().zip(SIDES).for_each(|(v, s)| set(format!("border-{s}-{}", &key[7..]), v)),
        "border" | "border-top" | "border-right" | "border-bottom" | "border-left" | "outline" => {
            let (mut width, mut style, mut color) = ("3px", "none", "currentcolor");
            for w in words(value) {
                if STYLES.contains(&w) {
                    style = w;
                } else if w.starts_with(|c: char| c.is_ascii_digit() || c == '.') || w.starts_with("calc") {
                    width = w;
                } else {
                    color = w;
                }
            }
            let sides: Vec<String> = match key {
                "border" => SIDES.iter().map(|s| format!("border-{s}")).collect(),
                _ => vec![key.into()],
            };
            for side in sides {
                set(format!("{side}-width"), width);
                set(format!("{side}-style"), style);
                set(format!("{side}-color"), color);
            }
        }
        "gap" | "grid-gap" => {
            let w = words(value);
            set("row-gap".into(), w.first().unwrap_or(&"0"));
            set("column-gap".into(), w.last().unwrap_or(&"0"));
        }
        "grid-column" | "grid-row" => {
            let (start, end) = value.split_once('/').unwrap_or((value, "auto"));
            set(format!("{key}-start"), start.trim());
            set(format!("{key}-end"), end.trim());
        }
        "grid-area" if value.contains('/') => {
            let keys = ["grid-row-start", "grid-column-start", "grid-row-end", "grid-column-end"];
            value.split('/').zip(keys).for_each(|(v, k)| set(k.into(), v.trim()));
        }
        "place-items" => {
            let w = words(value);
            set("align-items".into(), w.first().unwrap_or(&"stretch"));
            set("justify-items".into(), w.last().unwrap_or(&"stretch"));
        }
        "place-content" => {
            let w = words(value);
            set("align-content".into(), w.first().unwrap_or(&"normal"));
            set("justify-content".into(), w.last().unwrap_or(&"normal"));
        }
        "flex-flow" => words(value).iter().for_each(|w| set(if w.contains("wrap") { "flex-wrap" } else { "flex-direction" }.into(), w)),
        "flex" => {
            let (mut grow, mut shrink, mut basis) = ("1", "1", "0%");
            match words(value)[..] {
                ["none"] => (grow, shrink, basis) = ("0", "0", "auto"),
                ["auto"] => basis = "auto",
                [g] => grow = g,
                [g, b] if b.parse::<f32>().is_err() => (grow, basis) = (g, b),
                [g, s] => (grow, shrink) = (g, s),
                [g, s, b, ..] => (grow, shrink, basis) = (g, s, b),
                [] => {}
            }
            set("flex-grow".into(), grow);
            set("flex-shrink".into(), shrink);
            set("flex-basis".into(), basis);
        }
        "background" => {
            set("background-image".into(), value);
            set("background-color".into(), "");
        }
        "background-color" => set(key.into(), value),
        "font" => {
            let w = words(value);
            if let Some(at) = w.iter().position(|w| w.starts_with(|c: char| c.is_ascii_digit()) && w.parse::<f32>().is_err()) {
                let (size, line) = w[at].split_once('/').unwrap_or((w[at], "normal"));
                set("font-size".into(), size);
                set("line-height".into(), line);
                set("font-family".into(), &w[at + 1..].join(" "));
                for w in &w[..at] {
                    let key = if matches!(*w, "italic" | "oblique") { "font-style" } else { "font-weight" };
                    set(key.into(), w);
                }
            }
        }
        "overflow" | "overflow-x" | "overflow-y" => {
            if value != "visible" {
                set("overflow".into(), value);
            }
        }
        "list-style" => set("list-style-type".into(), words(value).first().unwrap_or(&"none")),
        "text-decoration-line" => set("text-decoration".into(), value),
        "-webkit-backdrop-filter" => set("backdrop-filter".into(), value),
        "-webkit-background-clip" => set("background-clip".into(), value),
        _ => set(key.into(), value),
    }
}

/// `value` with every `var()` replaced; nothing when one cannot be.
fn substituted(value: &str, style: &Style, depth: usize) -> Option<String> {
    let Some(at) = value.find("var(") else { return Some(value.to_owned()) };
    if depth > 16 {
        return None;
    }
    let inside = &value[at + 4..];
    let mut level = 0;
    let end = inside.find(|c| {
        level += match c { '(' => 1, ')' => -1, _ => 0 };
        level < 0
    })?;
    let (name, fallback) = inside[..end].split_once(',').map_or((&inside[..end], None), |(n, f)| (n, Some(f)));
    let found = style.get(name.trim()).map(String::as_str).or(fallback)?;
    let out = format!("{}{}{}", &value[..at], found.trim(), &inside[end + 1..]);
    if out.len() > 4000 { None } else { substituted(&out, style, depth + 1) }
}

struct Sheet {
    /// With the specificity, and the pseudo element the rule is for.
    rules: Vec<(u32, &'static str, Rule)>,
    viewport: super::Viewport,
    /// How many of the first rules are the browser's own.
    agent: usize,
    /// Where the rules of the page start, after those of Tailwind's preflight.
    author: usize,
    tailwind: bool,
}

impl Sheet {
    fn compute(&self, dom: &Dom, node: usize, pseudo: &str, parent: &Style) -> Style {
        let mut found: Vec<(bool, u8, u32, usize, &str, &str)> = Vec::new();
        for (order, (specificity, kind, rule)) in self.rules.iter().enumerate() {
            if *kind == pseudo && css::matches(dom, node, &rule.selector, 0) {
                let origin = u8::from(order >= self.agent) + u8::from(order >= self.author);
                found.extend(rule.body.iter().map(|(k, v)| (false, origin, *specificity, 2 * order + 1, k.as_str(), v.as_str())));
            }
        }
        let inline = if pseudo.is_empty() { dom.nodes[node].attr("style").map(css::declarations).unwrap_or_default() } else { Vec::new() };
        let classes = if self.tailwind && pseudo.is_empty() { self.utilities(dom, node) } else { Vec::new() };
        // One class of specificity, and before the page's rules of the same.
        found.extend(classes.iter().map(|(k, v)| (false, 2, 1 << 8, 2 * self.author, k.as_str(), v.as_str())));
        found.extend(inline.iter().map(|(k, v)| (false, 3, 0, 0, k.as_str(), v.as_str())));
        for one in &mut found {
            if let Some(v) = one.5.strip_suffix("important").and_then(|v| v.trim_end().strip_suffix('!')) {
                (one.0, one.5) = (true, v.trim_end());
            }
        }
        found.sort_by_key(|f| (f.0, f.1, f.2, f.3));
        let mut out: Style = parent.iter().filter(|(k, _)| k.starts_with("--") || INHERITED.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
        for f in found.iter().filter(|f| f.4.starts_with("--")) {
            out.insert(f.4.to_owned(), f.5.to_owned());
        }
        for f in found.iter().filter(|f| !f.4.starts_with("--")) {
            let Some(value) = substituted(f.5, &out, 0) else { continue };
            match value.trim() {
                "inherit" => match parent.get(f.4) {
                    Some(v) => put(&mut out, f.4, v),
                    None => _ = out.remove(f.4),
                },
                "initial" | "unset" | "revert" => _ = out.remove(f.4),
                v => put(&mut out, f.4, v),
            }
        }
        self.sizes(&mut out, parent);
        out
    }

    /// What the classes of a node, and `space-*` or `divide-*` of its parent, declare.
    fn utilities(&self, dom: &Dom, node: usize) -> tailwind::Decls {
        let of = |n: usize| dom.nodes[n].attr("class").unwrap_or("").split_whitespace().filter_map(|c| tailwind::parse(c, self.viewport.width));
        let fits = |n: usize, only: Option<&str>| only.is_none_or(|s| css::matches(dom, n, s, 0));
        let mut own: Vec<_> = of(node).filter(|u| fits(node, u.only)).collect();
        own.sort_by_key(|u| u.rank);
        let mut out: tailwind::Decls = Vec::new();
        if let Some(parent) = dom.nodes[node].parent.filter(|_| !css::matches(dom, node, ":last-child", 0)) {
            let mut above: Vec<_> = of(parent).collect();
            above.sort_by_key(|u| u.rank);
            out.extend(above.into_iter().flat_map(|u| u.decls).filter_map(|(k, v)| Some((k.strip_prefix(CHILDREN)?.to_owned(), v))));
        }
        out.extend(own.into_iter().flat_map(|u| u.decls).filter(|d| !d.0.starts_with(CHILDREN)));
        out
    }

    /// Font sizes and relative line heights become pixels here, so that they inherit as such.
    fn sizes(&self, out: &mut Style, parent: &Style) {
        let above = parent.get("font-size").and_then(|s| s.trim_end_matches("px").parse().ok()).unwrap_or(16.0);
        let units = Units { em: above, viewport: self.viewport, full: Some(above) };
        let size = out.get("font-size").and_then(|s| px(s, units)).unwrap_or(above).clamp(1.0, 2000.0);
        out.insert("font-size".into(), format!("{size}px"));
        let relative = out.get("line-height").filter(|l| l.ends_with('%') || l.ends_with("em"));
        if let Some(line) = relative.and_then(|l| px(l, Units { em: size, viewport: self.viewport, full: Some(size) })) {
            out.insert("line-height".into(), format!("{line}px"));
        }
    }
}

fn kind(mut rule: Rule) -> Option<(u32, &'static str, Rule)> {
    let specificity = css::specificity(&css::spaced(&rule.selector));
    let mut pseudo = "";
    for (end, name) in [("::before", "before"), (":before", "before"), ("::after", "after"), (":after", "after")] {
        if let Some(base) = rule.selector.strip_suffix(end) {
            let base = if base.is_empty() || base.ends_with([' ', '>', '+', '~']) { format!("{base}*") } else { base.to_owned() };
            (rule.selector, pseudo) = (base, name);
            break;
        }
    }
    rule.selector = css::spaced(&rule.selector);
    Some((specificity, pseudo, rule))
}

/// Styles by node, after `::before` and `::after` with words have been added as elements.
pub fn styles(dom: &mut Dom, viewport: super::Viewport) -> Vec<Style> {
    let mut rules: Vec<_> = css::sheet(AGENT, viewport).into_iter().filter_map(kind).collect();
    let agent = rules.len();
    let tailwind = tailwind::wanted(dom, viewport.width);
    if tailwind {
        rules.extend(css::sheet(PREFLIGHT, viewport).into_iter().filter_map(kind));
    }
    let author = rules.len();
    rules.extend(css::sheet(&dom.styles, viewport).into_iter().filter_map(kind));
    let sheet = Sheet { rules, viewport, agent, author, tailwind };
    let mut out = vec![Style::new(); dom.nodes.len()];
    let mut added = Vec::new();
    // Parents always come before their children.
    for node in 0..dom.nodes.len() {
        if dom.nodes[node].tag.is_empty() {
            continue;
        }
        let parent = dom.nodes[node].parent.map(|p| out[p].clone()).unwrap_or_default();
        out[node] = sheet.compute(dom, node, "", &parent);
        for pseudo in ["before", "after"] {
            if !sheet.rules.iter().any(|r| r.1 == pseudo) {
                continue;
            }
            let style = sheet.compute(dom, node, pseudo, &out[node]);
            let words = style.get("content").and_then(|c| ['"', '\''].iter().find_map(|&q| c.trim().strip_prefix(q)?.strip_suffix(q)));
            if let Some(text) = words.map(str::to_owned) {
                added.push((node, pseudo, text, style));
            }
        }
    }
    for (parent, pseudo, text, style) in added {
        let id = dom.nodes.len();
        dom.nodes.push(Node { tag: "span".into(), parent: Some(parent), kids: vec![id + 1], ..Node::default() });
        dom.nodes.push(Node { text, parent: Some(id), ..Node::default() });
        let kids = &mut dom.nodes[parent].kids;
        kids.insert(if pseudo == "before" { 0 } else { kids.len() }, id);
        out.push(style);
        out.push(Style::new());
    }
    out
}
