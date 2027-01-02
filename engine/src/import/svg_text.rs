//! Text of a drawing. The library that reads the shapes would turn it into nothing, so each piece
//! of text is replaced by a small box that takes part in transforms, paints and order.

use crate::doc::Result;
use simplecss::{AttributeOperator, DeclarationTokenizer, PseudoClass, StyleSheet};
use std::{collections::BTreeMap, fmt::Write as _};
use usvg::roxmltree::{Document, Node, ParsingOptions};

/// What the id of such a box begins with. The number of the text and of the span follow.
const MARK: &str = "inkplane-text-";
const NODES: u32 = 2_000_000;
/// Attributes that only make sense on the text itself.
const OWN: [&str; 8] = ["x", "y", "dx", "dy", "rotate", "textLength", "lengthAdjust", "style"];
/// Properties of a span its box needs to be painted like it.
const PAINTED: [&str; 11] = [
    "fill", "fill-opacity", "stroke", "stroke-opacity", "stroke-width", "stroke-linecap", "stroke-linejoin", "stroke-dasharray",
    "stroke-miterlimit", "color", "visibility",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub text: String,
    /// Families in order of preference.
    pub families: Vec<String>,
    pub weight: u16,
    pub italic: bool,
    pub size: f64,
    pub spacing: f64,
    pub underline: bool,
    pub struck: bool,
    /// Paints set between the text and the characters, as a style attribute.
    paint: String,
}

/// Spans that follow each other from one position.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Chunk {
    pub at: [f64; 2],
    /// 0 when it starts there, 1 when it ends there.
    pub anchor: f64,
    /// Number of its first span within the text.
    pub first: usize,
    pub spans: Vec<Span>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Label {
    pub chunks: Vec<Chunk>,
}

pub struct Prepared {
    pub source: String,
    pub labels: Vec<Label>,
    pub title: Option<String>,
    /// Text along a path and pictures outside the file.
    pub on_paths: usize,
    pub linked: usize,
}

/// The number of a text and of a span in it that an id stands for.
pub fn mark(id: &str) -> Option<(usize, usize)> {
    let (text, span) = id.strip_prefix(MARK)?.split_once('-')?;
    Some((text.parse().ok()?, span.parse().ok()?))
}

/// How many of these chunks, from the first, are lines of one text: below each other, evenly
/// spaced and aligned.
pub fn paragraph(chunks: &[&Chunk]) -> usize {
    let size = |c: &Chunk| c.spans.first().map_or(0.0, |s| s.size);
    let first = chunks[0];
    let Some(second) = chunks.get(1) else { return 1 };
    let step = second.at[1] - first.at[1];
    if !(0.8 * size(first)..=3.0 * size(first)).contains(&step) {
        return 1;
    }
    let belongs = |pair: &[&Chunk]| {
        let (a, b) = (pair[0], pair[1]);
        (b.at[0] - a.at[0]).abs() < 0.01 * size(first)
            && (b.at[1] - a.at[1] - step).abs() < 0.02 * step
            && a.anchor == b.anchor
            && (size(a) - size(b)).abs() < 1e-6
    };
    1 + chunks.windows(2).take_while(|pair| belongs(pair)).count()
}

type Props = BTreeMap<String, String>;

#[derive(Clone, Copy)]
struct Element<'a, 'input>(Node<'a, 'input>);

impl simplecss::Element for Element<'_, '_> {
    fn parent_element(&self) -> Option<Self> {
        self.0.parent_element().map(Element)
    }

    fn prev_sibling_element(&self) -> Option<Self> {
        self.0.prev_sibling_element().map(Element)
    }

    fn has_local_name(&self, name: &str) -> bool {
        self.0.tag_name().name() == name
    }

    fn attribute_matches(&self, name: &str, operator: AttributeOperator<'_>) -> bool {
        self.0.attribute(name).is_some_and(|value| operator.matches(value))
    }

    fn pseudo_class_matches(&self, class: PseudoClass<'_>) -> bool {
        matches!(class, PseudoClass::FirstChild) && self.0.prev_sibling_element().is_none()
    }
}

struct Reader<'a> {
    sheet: StyleSheet<'a>,
}

pub fn prepare(source: &str) -> Result<Prepared> {
    let options = ParsingOptions { allow_dtd: true, nodes_limit: NODES, ..ParsingOptions::default() };
    let doc = Document::parse_with_options(source, options).map_err(|e| format!("the SVG cannot be read: {e}"))?;
    let mut sheet = StyleSheet::new();
    for style in doc.descendants().filter(|n| n.has_tag_name("style") || n.tag_name().name() == "style") {
        sheet.parse_more(style.text().unwrap_or(""));
    }
    let reader = Reader { sheet };
    let mut labels = Vec::new();
    let mut edits = Vec::new();
    let mut on_paths = 0;
    let texts = doc.descendants().filter(|n| n.is_element() && n.tag_name().name() == "text");
    for text in texts.filter(|n| !n.ancestors().skip(1).any(|a| a.tag_name().name() == "text")) {
        on_paths += usize::from(text.descendants().any(|n| n.tag_name().name() == "textPath"));
        let label = reader.label(text);
        edits.push((text.range(), reader.stand_in(text, &label, labels.len(), &source[text.range()])));
        labels.push(label);
    }
    let mut out = source.to_owned();
    for (range, with) in edits.into_iter().rev() {
        out.replace_range(range, &with);
    }
    let link = |n: &Node| n.attributes().find(|a| a.name() == "href").is_some_and(|a| !a.value().trim_start().starts_with("data:"));
    let linked = doc.descendants().filter(|n| n.tag_name().name() == "image" && link(n)).count();
    let title = doc.root_element().children().find(|n| n.tag_name().name() == "title");
    let title = title.and_then(|n| n.text()).map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
    Ok(Prepared { source: out, labels, title, on_paths, linked })
}

impl Reader<'_> {
    /// Properties set on the element itself, later ones replacing earlier ones.
    fn own(&self, node: Node) -> Props {
        let mut out: Props = node.attributes().filter(|a| a.name() != "style").map(|a| (a.name().into(), a.value().into())).collect();
        for rule in self.sheet.rules.iter().filter(|r| r.selector.matches(&Element(node))) {
            out.extend(rule.declarations.iter().map(|d| (d.name.into(), d.value.into())));
        }
        out.extend(DeclarationTokenizer::from(node.attribute("style").unwrap_or("")).map(|d| (d.name.into(), d.value.into())));
        out
    }

    fn inherited(&self, node: Node, name: &str) -> Option<String> {
        node.ancestors().filter(Node::is_element).find_map(|n| self.own(n).remove(name).filter(|v| v != "inherit"))
    }

    fn font_size(&self, node: Node) -> f64 {
        let Some(at) = node.ancestors().filter(Node::is_element).find(|n| self.own(*n).contains_key("font-size")) else { return 16.0 };
        let given = self.own(at).remove("font-size").unwrap_or_default();
        let outer = || at.parent_element().map_or(16.0, |p| self.font_size(p));
        match given.trim() {
            "inherit" | "medium" => outer(),
            other => match other.strip_suffix('%') {
                Some(share) => share.trim().parse::<f64>().map_or(16.0, |v| v / 100.0 * outer()),
                None if other.ends_with("em") => length(other, outer()).unwrap_or(16.0),
                None => length(other, 16.0).unwrap_or(16.0),
            },
        }
    }

    fn span(&self, node: Node, text: String) -> Span {
        let get = |name: &str| self.inherited(node, name);
        let size = self.font_size(node);
        let family = get("font-family").unwrap_or_default();
        let clean = |f: &str| f.trim().trim_matches(['"', '\'']).trim().to_owned();
        let weight = match get("font-weight").as_deref().map(str::trim) {
            Some("bold" | "bolder") => 700,
            Some("lighter") => 300,
            Some(number) => number.parse().unwrap_or(400),
            None => 400,
        };
        // Lines are drawn by the element that asks for them and by everything around it.
        let lines: Vec<String> = node
            .ancestors()
            .filter(Node::is_element)
            .filter_map(|n| {
                let mut own = self.own(n);
                own.remove("text-decoration").or_else(|| own.remove("text-decoration-line"))
            })
            .collect();
        let inside: Vec<Node> = node.ancestors().take_while(|n| n.tag_name().name() != "text").collect();
        let paint = inside.into_iter().rev().flat_map(|n| self.own(n)).filter(|(k, _)| PAINTED.contains(&k.as_str())).collect();
        Span {
            text,
            paint: written(&paint),
            families: family.split(',').map(clean).filter(|f| !f.is_empty()).collect(),
            weight,
            italic: get("font-style").is_some_and(|s| s.contains("italic") || s.contains("oblique")),
            size,
            spacing: get("letter-spacing").and_then(|v| length(&v, size)).unwrap_or(0.0),
            underline: lines.iter().any(|l| l.contains("underline")),
            struck: lines.iter().any(|l| l.contains("line-through")),
        }
    }

    fn label(&self, text: Node) -> Label {
        let mut label = Label::default();
        let mut count = 0;
        self.walk(text, &mut label, &mut count);
        // Spaces at the ends of a line of text are not shown.
        for chunk in &mut label.chunks {
            while let Some(last) = chunk.spans.last_mut() {
                last.text.truncate(last.text.trim_end_matches(' ').len());
                if !last.text.is_empty() {
                    break;
                }
                chunk.spans.pop();
            }
        }
        label
    }

    fn walk(&self, node: Node, label: &mut Label, count: &mut usize) {
        let size = self.font_size(node);
        let own = |name: &str| node.attribute(name).and_then(|v| v.split([' ', ',']).find(|v| !v.is_empty())).and_then(|v| length(v, size));
        let before = label.chunks.last().map_or([0.0; 2], |c| c.at);
        let is_text = node.tag_name().name() == "text";
        if is_text || own("x").is_some() || (own("y").is_some() || own("dy").is_some()) && label.chunks.last().is_some_and(|c| c.spans.is_empty()) {
            let at = [own("x").unwrap_or(before[0]) + own("dx").unwrap_or(0.0), own("y").unwrap_or(before[1]) + own("dy").unwrap_or(0.0)];
            let anchor = match self.inherited(node, "text-anchor").as_deref().map(str::trim) {
                Some("middle") => 0.5,
                Some("end") => 1.0,
                _ => 0.0,
            };
            label.chunks.push(Chunk { at, anchor, first: *count, spans: Vec::new() });
        }
        let kept = self.inherited(node, "white-space").is_some_and(|v| v.starts_with("pre"))
            || node.ancestors().find_map(|n| n.attribute(("http://www.w3.org/XML/1998/namespace", "space"))) == Some("preserve");
        for child in node.children() {
            if child.is_element() && matches!(child.tag_name().name(), "tspan" | "a") {
                self.walk(child, label, count);
                continue;
            }
            let Some(raw) = child.text().filter(|_| child.is_text()) else { continue };
            let Some(chunk) = label.chunks.last_mut() else { continue };
            let after_space = chunk.spans.last().is_none_or(|s| s.text.ends_with(' '));
            let shown = if kept { raw.replace(['\n', '\t', '\r'], " ") } else { collapsed(raw, after_space) };
            if shown.is_empty() {
                continue;
            }
            chunk.spans.push(self.span(node, shown));
            *count += 1;
        }
    }

    /// The boxes that take the place of a text.
    fn stand_in(&self, text: Node, label: &Label, number: usize, raw: &str) -> String {
        let prefix = raw[1..].split([' ', '>', '\n', '\t', '\r', '/']).next().and_then(|tag| tag.strip_suffix("text")).unwrap_or("");
        let is_font = |name: &str| name.starts_with("font") || name.starts_with("text-") || name.starts_with("letter") || name == "class" || name == "id";
        let style: Props = self.own(text).into_iter().filter(|(k, _)| !OWN.contains(&k.as_str()) && !is_font(k) && k != "transform").collect();
        let mut out = format!("<{prefix}g");
        for name in ["id", "transform"] {
            if let Some(value) = text.attribute(name) {
                let _ = write!(out, " {name}=\"{}\"", escaped(value));
            }
        }
        let _ = write!(out, " style=\"{}\">", written(&style));
        for chunk in &label.chunks {
            let width: f64 = chunk.spans.iter().map(guess).sum();
            let tall = chunk.spans.iter().map(|s| s.size).fold(1.0, f64::max);
            let (x, y) = (chunk.at[0] - width * chunk.anchor, chunk.at[1] - tall * 0.95);
            let (width, height) = (width.max(1.0), tall * 1.2);
            for (index, span) in chunk.spans.iter().enumerate() {
                let (id, style) = (chunk.first + index, &span.paint);
                let _ = write!(
                    out,
                    "<{prefix}rect id=\"{MARK}{number}-{id}\" x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" style=\"{style}\"/>",
                );
            }
        }
        out + &format!("</{prefix}g>")
    }
}

fn written(props: &Props) -> String {
    props.iter().map(|(k, v)| format!("{k}:{};", escaped(v))).collect()
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
}

/// Runs of white space as one space, or as none after another.
fn collapsed(raw: &str, after_space: bool) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut space = after_space;
    for c in raw.chars() {
        let is_space = matches!(c, ' ' | '\n' | '\t' | '\r');
        if !is_space {
            out.push(c);
        } else if !space {
            out.push(' ');
        }
        space = is_space;
    }
    out
}

/// About how wide a span is. Only gradients that measure the text depend on it.
fn guess(span: &Span) -> f64 {
    span.text.chars().map(|c| if c as u32 > 0x1100 { 0.95 } else { 0.55 }).sum::<f64>() * span.size
}

/// A length in pixels. `em` is the font size it refers to.
fn length(text: &str, em: f64) -> Option<f64> {
    let text = text.trim();
    let end = text.find(|c: char| c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E') || c == '%').unwrap_or(text.len());
    // The `e` of `em` and `ex` is a unit, the one of `1e3` is not.
    let end = if text[..end].ends_with(['e', 'E']) { end - 1 } else { end };
    let value: f64 = text[..end].trim().parse().ok()?;
    let factor = match text[end..].trim() {
        "" | "px" => 1.0,
        "em" | "rem" => em,
        "ex" => em / 2.0,
        "pt" => 96.0 / 72.0,
        "pc" => 16.0,
        "in" => 96.0,
        "cm" => 96.0 / 2.54,
        "mm" => 96.0 / 25.4,
        _ => return None,
    };
    Some(value * factor).filter(|v| v.is_finite())
}
