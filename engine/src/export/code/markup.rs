//! A tree of elements as an HTML page or a component of React or Vue.

use super::super::svg::escape;
use super::tailwind;
use rustc_hash::FxHashMap;
use std::fmt::Write as _;

pub type Css = Vec<(&'static str, String)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    Html,
    React,
    /// A single-file component.
    Vue,
    /// Only the rules of the layers themselves, in the place they have now.
    Css,
}

#[derive(Debug, Default)]
pub struct Element {
    pub tag: &'static str,
    /// Name of the layer, which its class is made from.
    pub name: String,
    pub css: Css,
    pub attributes: Vec<(&'static str, String)>,
    pub inside: Vec<Inside>,
}

#[derive(Debug)]
pub enum Inside {
    Element(Element),
    Text(String),
}

/// Words of a name in a class. Names of texts can be whole sentences.
const WORDS: usize = 6;

/// Lowercase words with dashes, which need no escaping in a class or a variable.
pub fn slug(name: &str) -> String {
    let words = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    let out = words.collect::<Vec<_>>().join("-").to_lowercase();
    match out.chars().next() {
        None => "layer".into(),
        Some(c) if c.is_numeric() => format!("layer-{out}"),
        _ => out,
    }
}

fn class(name: &str) -> String {
    slug(name).split('-').take(WORDS).collect::<Vec<_>>().join("-")
}

pub fn component_name(name: &str) -> String {
    class(name).split('-').filter_map(|w| w.chars().next().map(|c| c.to_uppercase().chain(w.chars().skip(1)).collect::<String>())).collect()
}

/// Classes by the name they start from: elements that look the same share one.
#[derive(Default)]
struct Classes {
    made: FxHashMap<String, Vec<String>>,
    sheet: String,
    tailwind: bool,
    prefix: String,
}

impl Classes {
    fn of(&mut self, element: &Element) -> Option<String> {
        if self.tailwind {
            return Some(tailwind::classes(&element.css)).filter(|c| !c.is_empty()).map(|c| escape(&c));
        }
        let mut rules = String::new();
        for (key, value) in &element.css {
            // Nothing in a value can end the stylesheet it stands in.
            let _ = writeln!(rules, "  {key}: {};", value.replace('<', "\\3c "));
        }
        if rules.is_empty() {
            return None;
        }
        let base = self.prefix.clone() + &class(&element.name);
        let made = self.made.entry(base.clone()).or_default();
        let at = made.iter().position(|r| *r == rules).unwrap_or(made.len());
        // A name such as “card 2” may already be what a second “card” would be called.
        let class = if at == 0 { base } else { format!("{base}--{}", at + 1) };
        if at == made.len() {
            let _ = write!(self.sheet, ".{class} {{\n{rules}}}\n");
            made.push(rules);
        }
        Some(class)
    }
}

/// The rules of elements without what is inside them.
pub fn rules(elements: &[Element]) -> String {
    let mut classes = Classes::default();
    for element in elements {
        classes.of(element);
    }
    classes.sheet
}

fn parts(root: &Element, flavor: Flavor, tailwind: bool, prefix: String) -> (String, String) {
    let mut classes = Classes { tailwind, prefix, ..Classes::default() };
    let mut body = String::new();
    let depth = if matches!(flavor, Flavor::Html | Flavor::Vue) { 1 } else { 3 };
    element(root, flavor, depth, &mut classes, &mut body);
    let top = classes.prefix + &class(&root.name);
    let reset = format!(":where(.{top}, .{top} *) {{\n  box-sizing: border-box;\n  margin: 0;\n  padding: 0;\n}}\n");
    // Tailwind's preflight already does what the reset does.
    let sheet = if tailwind { String::new() } else { reset + &classes.sheet };
    (sheet, body)
}

/// Stories can appear side by side on the same docs page.
pub(super) fn story(root: &Element, tailwind: bool, prefix: String) -> String {
    let (sheet, body) = parts(root, Flavor::React, tailwind, prefix);
    let style = if sheet.is_empty() { String::new() } else { format!("      <style>{{{}}}</style>\n", serde_json::Value::String(sheet)) };
    format!("<>\n{style}{body}    </>")
}

pub fn write(root: &Element, flavor: Flavor, tailwind: bool) -> String {
    let (sheet, body) = parts(root, flavor, tailwind, String::new());
    let script = if tailwind { "<script src=\"https://cdn.tailwindcss.com\"></script>\n" } else { "" };
    match flavor {
        Flavor::Css => sheet,
        Flavor::Html => {
            let is_korean = body.chars().any(|c| ('가'..='힣').contains(&c));
            let lang = if is_korean { "ko" } else { "en" };
            let title = escape(&root.name);
            format!(
                "<!doctype html>\n<html lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width\">\n<title>{title}</title>\n{script}<style>\nbody {{ margin: 0; }}\n{sheet}</style>\n</head>\n<body>\n{body}</body>\n</html>\n"
            )
        }
        Flavor::Vue => {
            let style = if sheet.is_empty() { String::new() } else { format!("\n<style scoped>\n{sheet}</style>\n") };
            format!("<template>\n{body}</template>\n{style}")
        }
        Flavor::React if tailwind => {
            let name = component_name(&root.name);
            format!("export function {name}() {{\n  return (\n    <>\n{body}    </>\n  )\n}}\n")
        }
        Flavor::React => {
            let sheet = sheet.replace('\\', "\\\\").replace('`', "\\`").replace("${", "\\${");
            let name = component_name(&root.name);
            format!(
                "const css = `\n{sheet}`\n\nexport function {name}() {{\n  return (\n    <>\n      <style dangerouslySetInnerHTML={{{{ __html: css }}}} />\n{body}    </>\n  )\n}}\n"
            )
        }
    }
}

fn element(el: &Element, flavor: Flavor, depth: usize, classes: &mut Classes, out: &mut String) {
    let pad = "  ".repeat(depth);
    out.push_str(&pad);
    open(el, flavor, classes, out);
    if is_void(el.tag) {
        out.push('\n');
        return;
    }
    let is_text = el.inside.iter().any(|i| matches!(i, Inside::Text(_)));
    if !is_text && !el.inside.is_empty() {
        out.push('\n');
        for inside in &el.inside {
            if let Inside::Element(inner) = inside {
                element(inner, flavor, depth + 1, classes, out);
            }
        }
        out.push_str(&pad);
    } else {
        inline(el, flavor, classes, out);
    }
    let _ = writeln!(out, "</{}>", el.tag);
}

/// What is inside a text, without the line breaks that would be shown.
fn inline(el: &Element, flavor: Flavor, classes: &mut Classes, out: &mut String) {
    for inside in &el.inside {
        match inside {
            Inside::Text(text) => out.push_str(&words(text, flavor)),
            Inside::Element(inner) => {
                open(inner, flavor, classes, out);
                inline(inner, flavor, classes, out);
                let _ = write!(out, "</{}>", inner.tag);
            }
        }
    }
}

fn open(el: &Element, flavor: Flavor, classes: &mut Classes, out: &mut String) {
    let _ = write!(out, "<{}", el.tag);
    if let Some(class) = classes.of(el) {
        let _ = write!(out, " {}=\"{class}\"", if flavor == Flavor::React { "className" } else { "class" });
    }
    for (key, value) in &el.attributes {
        let key = match (*key, flavor) {
            ("tabindex", Flavor::React) => "tabIndex",
            ("value", Flavor::React) => "defaultValue",
            (key, _) => key,
        };
        let _ = write!(out, " {key}=\"{}\"", escape(value));
    }
    out.push_str(if is_void(el.tag) && flavor == Flavor::React { " />" } else { ">" });
}

fn is_void(tag: &str) -> bool {
    matches!(tag, "img" | "input")
}

fn words(text: &str, flavor: Flavor) -> String {
    let is_plain = text.trim() == text && !text.contains(['{', '}', '<', '>', '&', '\n']);
    match flavor {
        Flavor::Html | Flavor::Css => escape(text),
        Flavor::React if is_plain => text.into(),
        Flavor::Vue if is_plain && !text.contains("  ") => text.into(),
        // So does one in a template of Vue, where nothing may look like its end or like a tag.
        Flavor::Vue => {
            let text = serde_json::to_string(text).unwrap_or_default();
            format!("{{{{ {} }}}}", text.replace('<', "\\u003c").replace('&', "\\u0026").replace('}', "\\u007d"))
        }
        // An expression keeps spaces, line breaks and signs that mean something in JSX.
        Flavor::React => format!("{{{}}}", serde_json::to_string(text).unwrap_or_default()),
    }
}
