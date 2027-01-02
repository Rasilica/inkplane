//! Layers as code for the web. Auto layout, text and plain boxes become elements with CSS; what CSS
//! cannot draw becomes an SVG picture in its place.

mod markup;
mod place;
mod stories;
mod style;
mod tailwind;

pub use markup::{Flavor, component_name, slug};
pub use stories::stories;

use super::{svg, walk::{Walker, bounds}};
use crate::{
    api::sizing,
    control,
    doc::{Document, Result},
    edit::Editor,
    id::Id,
    node::{Text, *},
    render::{Renderer, shown},
    scene::{Library, text_limits},
    text::edit::{byte_at, units},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use kurbo::Affine;
use serde_json::Value;
use markup::{Css, Element, Inside};
use std::sync::Arc;

/// Layers in one piece of code.
const MOST: usize = 5000;

pub struct Code {
    pub text: String,
    /// Pictures the code refers to by address, when they are not inside it.
    pub pictures: Vec<Picture>,
    /// What looks different from the design.
    pub notes: Vec<String>,
}

pub struct Picture {
    pub file: String,
    pub bytes: Arc<[u8]>,
    /// The layer it was drawn from; pictures of the design itself have none.
    pub layer: Option<Id>,
}

/// Write layers as one page or component. With `embed` the pictures are part of the code.
pub fn write(ed: &mut Editor, renderer: &mut Renderer, ids: &[Id], flavor: Flavor, embed: bool, tailwind: bool) -> Result<Code> {
    check_count(ids.len())?;
    let is_css = flavor == Flavor::Css;
    let mut builder = Builder { ed, renderer, found: Found { embed, pictures: Vec::new(), notes: Vec::new() }, count: 0, field: None, is_css };
    if is_css {
        let list: Vec<Element> = ids.iter().filter_map(|id| builder.alone(*id)).collect();
        return Ok(Code { text: markup::rules(&list), pictures: Vec::new(), notes: builder.found.notes });
    }
    let root = builder.root(ids)?;
    let Found { pictures, notes, .. } = builder.found;
    Ok(Code { text: markup::write(&root, flavor, tailwind), pictures, notes })
}

struct Builder<'a> {
    ed: &'a mut Editor,
    renderer: &'a mut Renderer,
    found: Found,
    count: usize,
    /// The text of the field around the current layer, and how the field behaves.
    field: Option<(Id, Value)>,
    /// Leave out what is inside.
    is_css: bool,
}

struct Found {
    embed: bool,
    pictures: Vec<Picture>,
    notes: Vec<String>,
}

impl Found {
    fn note(&mut self, node: &Node, what: &str) {
        let note = format!("{}: {what}", node.name);
        if !self.notes.contains(&note) && self.notes.len() < 50 {
            self.notes.push(note);
        }
    }

    /// The address of a picture for the code.
    fn keep(&mut self, name: &str, kind: &str, bytes: Arc<[u8]>, layer: Option<Id>) -> String {
        let ending = if kind == "svg+xml" { "svg" } else { kind };
        if self.embed {
            return format!("data:image/{kind};base64,{}", STANDARD.encode(bytes));
        }
        if let Some(known) = self.pictures.iter().find(|p| p.bytes == bytes) {
            return known.file.clone();
        }
        let file = (1..).map(|n| if n == 1 { format!("images/{name}.{ending}") } else { format!("images/{name}-{n}.{ending}") });
        let file = file.into_iter().find(|f| self.pictures.iter().all(|p| p.file != *f)).unwrap_or_default();
        self.pictures.push(Picture { file: file.clone(), bytes, layer });
        file
    }
}

struct Names<'a> {
    doc: &'a Document,
    library: &'a Library,
    origin: &'a crate::fig::Origin,
    found: &'a mut Found,
}

impl style::Names for Names<'_> {
    fn profile(&self) -> Profile {
        self.doc.profile()
    }

    fn variable(&self, var: &VarRef) -> Option<String> {
        self.library.find(self.doc, var).map(|n| n.name.to_string())
    }

    fn picture(&mut self, hash: &str) -> Option<(String, [u32; 2])> {
        let bytes = self.origin.image(hash)?;
        let size = crate::render::dimensions(&bytes)?;
        let kind = image::guess_format(&bytes).ok()?.to_mime_type().strip_prefix("image/")?;
        Some((self.found.keep(&hash[..hash.len().min(12)], kind, bytes.clone(), None), size))
    }
}

/// Make a text the place where one types, which looks the same.
fn input(out: &mut Element, spec: &Value, characters: &str) {
    let kind = spec["kind"].as_str().unwrap_or_default();
    let holds = control::holds_value(spec, characters);
    let value = if holds { characters.to_string() } else { String::new() };
    out.tag = if kind == "TEXT_AREA" { "textarea" } else { "input" };
    out.inside.clear();
    if kind == "TEXT_AREA" {
        out.inside.push(Inside::Text(value));
        out.css.push(("resize", "none".into()));
    } else {
        let number = if kind == "NUMBER_FIELD" { "number" } else { "text" };
        out.attributes.push(("type", if spec["secret"] == true { "password" } else { number }.into()));
        out.attributes.extend((!value.is_empty()).then_some(("value", value)));
    }
    for key in ["min", "max", "step"] {
        out.attributes.extend(spec[key].as_f64().filter(|_| kind == "NUMBER_FIELD").map(|v| (key, v.to_string())));
    }
    out.attributes.push(("placeholder", spec["placeholder"].as_str().filter(|_| holds).unwrap_or(characters).to_string()));
    out.css.extend([("border", "0".into()), ("background", "none".into()), ("outline", "none".into())]);
    if out.css.iter().all(|(key, _)| *key != "width") {
        out.css.push(("width", "100%".into()));
    }
}

fn is_shape(node: &Node) -> bool {
    match node.kind {
        Kind::Vector | Kind::Star | Kind::Polygon | Kind::Boolean | Kind::Line => true,
        Kind::Ellipse => matches!(node.shape, Shape::Arc([from, to, hole]) if hole > 0.0 || (to - from).abs() < std::f32::consts::TAU - 1e-3),
        _ => false,
    }
}

fn is_drawn(node: &Node) -> bool {
    node.visible && !matches!(node.kind, Kind::Slice | Kind::Variable | Kind::VariableSet)
}

fn check_count(count: usize) -> Result<()> {
    if count > MOST { Err(format!("this is more than {MOST} layers; choose fewer")) } else { Ok(()) }
}

impl Builder<'_> {
    fn node(&mut self, id: Id) -> Option<Arc<Node>> {
        self.ed.scene.node(&self.ed.doc, id)
    }

    fn drawn_children(&mut self, id: Id) -> Vec<Id> {
        let list = self.ed.scene.children(&self.ed.doc, id);
        list.into_iter().filter(|id| self.node(*id).is_some_and(|n| is_drawn(&n))).collect()
    }

    /// A layer by itself, where it is in its parent.
    fn alone(&mut self, id: Id) -> Option<Element> {
        let node = self.node(id)?;
        let parent = self.ed.scene.parent(&self.ed.doc, id).and_then(|p| self.node(p)).filter(|p| p.kind != Kind::Page);
        let place = if parent.is_some() { node.transform.affine() } else { Affine::IDENTITY };
        self.element(id, parent.as_deref(), place)
    }

    fn root(&mut self, ids: &[Id]) -> Result<Element> {
        let root = self.tree(ids);
        check_count(self.count)?;
        root
    }

    fn tree(&mut self, ids: &[Id]) -> Result<Element> {
        let first = ids.first().copied().ok_or("choose at least one layer")?;
        let node = self.node(first).ok_or("this layer does not exist")?;
        let is_page = node.kind == Kind::Page;
        if ids.len() == 1 && !is_page {
            let place = Affine::IDENTITY;
            return self.element(first, None, place).ok_or_else(|| "this layer is hidden".into());
        }
        // Several layers keep their places on the page inside a box around them.
        let list = if is_page { self.drawn_children(first) } else { ids.to_vec() };
        let area = super::area_of(self.ed, &list, true)?;
        let place = Affine::translate(-area.origin().to_vec2());
        let mut page = Node::new(Kind::Page, if is_page { &node.name } else { "Selection" });
        page.size = [area.width() as f32, area.height() as f32];
        let mut out = Element { tag: "div", name: page.name.to_string(), ..Element::default() };
        out.css = vec![("position", "relative".into()), ("width", place::px(area.width())), ("height", place::px(area.height()))];
        if let Some(info) = node.extra.page.as_ref().filter(|_| is_page) {
            out.css.push(("background", style::color(self.ed.doc.profile(), info.background, 1.0)));
        }
        for id in list {
            let world = self.ed.scene.world(&self.ed.doc, id);
            out.inside.extend(self.element(id, Some(&page), place * world).map(Inside::Element));
        }
        Ok(out)
    }

    fn element(&mut self, id: Id, parent: Option<&Node>, at: Affine) -> Option<Element> {
        self.count += 1;
        if self.count > MOST {
            return None;
        }
        let node = self.node(id).filter(|n| is_drawn(n))?;
        let spec = control::of(&self.ed.doc, &mut self.ed.scene, id);
        if let Some(spec) = spec.as_ref().filter(|s| matches!(s["kind"].as_str(), Some("TEXT_FIELD" | "TEXT_AREA" | "NUMBER_FIELD"))) {
            let text = control::label(&self.ed.doc, &mut self.ed.scene, id, spec, None);
            self.field = text.map(|text| (text, spec.clone()));
        }
        let mut out = if let Some(block) = node.text() {
            self.text(&node, &block.clone(), at, parent)
        } else if node.kind == Kind::Line && parent.is_some() && self.is_rule(&node, at) {
            self.rule(&node, at, parent)
        } else if self.is_picture(id, &node) {
            self.picture(id, &node, at, parent)?
        } else {
            self.container(id, &node, at, parent)
        };
        out.name = node.name.to_string();
        if let Some(spec) = spec {
            out.attributes.extend(control::aria(&self.ed.doc, &mut self.ed.scene, id, &spec));
        }
        if let Some((_, spec)) = self.field.take_if(|(text, _)| *text == id) {
            input(&mut out, &spec, &node.text().map(|t| t.characters.to_string()).unwrap_or_default());
        }
        let link = node.extra.reactions.iter().find(|r| r.connection == Connection::Url && is_address(&r.url));
        if let Some(link) = link.filter(|_| out.tag != "img") {
            out.tag = "a";
            out.attributes.push(("href", link.url.to_string()));
            out.css.push(("text-decoration", "none".into()));
        }
        Some(out)
    }

    fn container(&mut self, id: Id, node: &Arc<Node>, at: Affine, parent: Option<&Node>) -> Element {
        let mut css = place::layer(node, at, parent);
        self.report(node);
        style::boxed(&mut css, node, &mut self.names());
        if node.clips {
            let [x, y] = node.extra.scroll.map(|on| if on { "auto" } else { "hidden" });
            css.push(("overflow", if x == y { x.into() } else { format!("{x} {y}") }));
        }
        if let Some(stack) = &node.stack {
            place::container(&mut css, stack);
        }
        let list = if self.is_css { Vec::new() } else { self.drawn_children(id) };
        let flowing: Vec<Id> = list.iter().copied().filter(|id| node.stack.is_some() && self.node(*id).is_some_and(|n| !n.item.absolute)).collect();
        let mut inside = Vec::new();
        for child in list {
            let place = self.node(child).map_or(Affine::IDENTITY, |n| n.transform.affine());
            let Some(mut element) = self.element(child, Some(node), place) else { continue };
            if let (Some(stack), Some(index)) = (&node.stack, flowing.iter().position(|id| *id == child)) {
                place::overlap(&mut element.css, stack, index, flowing.len());
            }
            inside.push(Inside::Element(element));
        }
        Element { tag: "div", css, inside, ..Element::default() }
    }

    fn names(&mut self) -> Names<'_> {
        Names { doc: &self.ed.doc, library: &self.ed.scene.library, origin: &self.ed.origin, found: &mut self.found }
    }

    /// Say what CSS leaves out of a box that has layers inside and so cannot be a picture.
    fn report(&mut self, node: &Node) {
        if shown(&node.fills).any(|p| !style::is_plain(p, node.size)) {
            self.found.note(node, "a fill CSS cannot draw is left out");
        }
        if !style::is_plain_border(node) {
            self.found.note(node, "the border has one color instead of several or a gradient");
        }
        if node.effects.iter().any(|e| e.visible && matches!(e.kind, EffectKind::Glass | EffectKind::Noise | EffectKind::Texture)) {
            self.found.note(node, "glass is only blurred, and grain is left out");
        }
    }

    /// Whether only a picture shows this layer as it is: shapes, icons and masks.
    fn is_picture(&mut self, id: Id, node: &Node) -> bool {
        if is_shape(node) {
            return true;
        }
        let inside = self.drawn_children(id);
        let is_plain = shown(&node.fills).all(|p| style::is_plain(p, node.size)) && style::is_plain_border(node);
        let has_grain = node.effects.iter().any(|e| e.visible && (matches!(e.kind, EffectKind::Noise | EffectKind::Texture) || e.ramp.is_some()));
        if inside.is_empty() {
            return !is_plain || has_grain;
        }
        if inside.iter().any(|id| self.node(*id).is_some_and(|n| n.mask.is_some())) {
            return true;
        }
        let is_bare = node.stack.is_none() && shown(&node.fills).next().is_none() && shown(&node.strokes).next().is_none();
        is_bare && self.is_drawing(id, 0)
    }

    /// Nothing but shapes, down to every layer: an icon.
    fn is_drawing(&mut self, id: Id, depth: usize) -> bool {
        depth < 8
            && self.drawn_children(id).into_iter().all(|id| {
                let Some(node) = self.node(id) else { return false };
                let has_picture = shown(&node.fills).any(|p| p.kind == PaintKind::Image);
                !has_picture && (is_shape(&node) || matches!(node.kind, Kind::Frame | Kind::Group) && !self.drawn_children(id).is_empty() && self.is_drawing(id, depth + 1))
            })
    }

    fn picture(&mut self, id: Id, node: &Node, at: Affine, parent: Option<&Node>) -> Option<Element> {
        let own = bounds(&self.ed.doc, &mut self.ed.scene, id)?;
        let area = at.transform_rect_bbox(own);
        if !area.is_finite() || area.width() < 0.01 || area.height() < 0.01 {
            return None;
        }
        let origin = self.ed.origin.clone();
        let world = self.ed.scene.world(&self.ed.doc, id) * node.transform.affine().inverse();
        let space = super::raster::Space::of(&self.ed.doc);
        let mut walker = Walker { space: &space, doc: &self.ed.doc, scene: &mut self.ed.scene, images: &*origin, renderer: self.renderer, roots: &[id], soft: true, detail: 2.0, moving: None };
        // The layer puts itself in its parent; `at` may put it somewhere else.
        let place = at * node.transform.affine().inverse();
        let item = walker.layer(id, world)?;
        let group = super::list::Group { place, items: vec![item], ..Default::default() };
        let options = svg::Options { outline_text: true, names: false, prefix: String::new(), profile: self.ed.doc.profile() };
        let bytes = svg::write(&[super::list::Item::Group(Box::new(group))], area, options).into_bytes();
        let source = self.found.keep(&slug(&node.name), "svg+xml", bytes.into(), Some(id));
        let css = place::picture(node, area, at.transform_rect_bbox(node.rect()), parent);
        Some(Element { tag: "img", css, attributes: vec![("src", source), ("alt", String::new())], ..Element::default() })
    }

    /// A straight line of one color is a thin box, which can grow with its parent.
    fn is_rule(&self, node: &Node, at: Affine) -> bool {
        let [a, b, c, d, ..] = at.as_coeffs();
        let is_level = b.abs() < 1e-4 && c.abs() < 1e-4 && a > 0.0 && d > 0.0;
        let is_solid = shown(&node.strokes).count() == 1 && shown(&node.strokes).all(|p| p.kind == PaintKind::Solid);
        is_level && is_solid && node.stroke.dash.is_empty() && matches!(node.stroke.cap, Cap::None) && node.effects.iter().all(|e| !e.visible)
    }

    fn rule(&mut self, node: &Node, at: Affine, parent: Option<&Node>) -> Element {
        // The whole width of a line is above it.
        let weight = f64::from(node.stroke.weight);
        let mut thin = node.clone();
        thin.size[1] = node.stroke.weight;
        thin.kind = Kind::Rectangle;
        thin.fills = node.strokes.clone();
        thin.strokes = Arc::from([]);
        let mut css = place::layer(&thin, at * Affine::translate((0.0, -weight)), parent);
        style::boxed(&mut css, &thin, &mut self.names());
        if parent.is_some_and(|p| p.stack.is_some()) && !node.item.absolute {
            // It takes no room across.
            css.push(("margin", format!("{} 0 0", place::px(-weight))));
        }
        debug_assert_eq!(sizing(&thin, parent, 0), sizing(node, parent, 0));
        Element { tag: "div", css, ..Element::default() }
    }

    fn text(&mut self, node: &Arc<Node>, block: &Arc<TextBlock>, at: Affine, parent: Option<&Node>) -> Element {
        let layout = self.ed.scene.texts.layout(block, text_limits(node, block));
        let line = layout.lines.first().map(|l| l.height);
        let is_cut = block.truncate || block.max_lines.is_some();
        let fits = (node.size[1] / line.unwrap_or(1.0).max(1.0)).round().max(1.0) as u32;
        let lines = is_cut.then(|| block.max_lines.unwrap_or(fits));
        let mut css = place::layer(node, at, parent);
        let mut names = self.names();
        let whole = style::letters(&block.style, &node.fills, node.size, line, &mut names);
        css.extend(whole.iter().cloned());
        style::text(&mut css, node, block, lines, names.doc.profile());
        let paragraphs = paragraphs(&block.characters);
        let spaced = block.paragraph_spacing > 0.0 && paragraphs.len() > 1;
        let has_list = block.lines.iter().any(|l| l.level() > 0);
        let mut pieces = Pieces { node, block, whole: &whole, line, names };
        if !spaced && !has_list {
            let inside = pieces.between(0, units(&block.characters));
            return Element { tag: "p", css, inside, ..Element::default() };
        }
        let mut inside: Vec<Inside> = Vec::new();
        for (index, (from, to)) in paragraphs.into_iter().enumerate() {
            let own = block.lines.get(index).copied().unwrap_or_default();
            let mut paragraph = Element { tag: "p", name: format!("{} line", node.name), inside: pieces.between(from, to), ..Element::default() };
            let gap = if own.list == ListKind::Plain { block.paragraph_spacing } else { block.list_spacing };
            if index > 0 && gap > 0.0 {
                paragraph.css.push(("margin-top", place::px(gap.into())));
            }
            let tag = match own.list {
                ListKind::Plain => {
                    if own.indent > 0 {
                        paragraph.css.push(("margin-left", format!("{}em", f64::from(own.indent) * 1.5)));
                    }
                    inside.push(Inside::Element(paragraph));
                    continue;
                }
                ListKind::Ordered => "ol",
                ListKind::Unordered => "ul",
            };
            paragraph.tag = "li";
            if own.indent > 1 {
                paragraph.css.push(("margin-left", format!("{}em", f64::from(own.indent - 1) * 1.5)));
            }
            match inside.last_mut() {
                Some(Inside::Element(list)) if list.tag == tag => list.inside.push(Inside::Element(paragraph)),
                _ => inside.push(Inside::Element(Element { tag, name: format!("{} list", node.name), css: vec![("padding-left", "1.5em".into())], inside: vec![Inside::Element(paragraph)], ..Element::default() })),
            }
        }
        Element { tag: "div", css, inside, ..Element::default() }
    }
}

/// Start and end of each paragraph, in UTF-16 units and without the line break.
fn paragraphs(text: &str) -> Vec<(u32, u32)> {
    let mut start = 0;
    let part = |part: &str| {
        let from = start;
        start += units(part) + 1;
        (from, start - 1)
    };
    text.split('\n').map(part).collect()
}

struct Pieces<'a> {
    node: &'a Node,
    block: &'a TextBlock,
    /// Style of the whole text, which its parts only add to.
    whole: &'a Css,
    line: Option<f32>,
    names: Names<'a>,
}

impl Pieces<'_> {
    fn between(&mut self, from: u32, to: u32) -> Vec<Inside> {
        let block = self.block;
        let text = |a: u32, b: u32| block.characters[byte_at(&block.characters, a)..byte_at(&block.characters, b)].to_owned();
        let mut out = Vec::new();
        let first = block.runs.first().map_or(to, |r| r.start.min(to));
        if first > from {
            out.push(Inside::Text(text(from, first)));
        }
        for (index, run) in block.runs.iter().enumerate() {
            let end = block.runs.get(index + 1).map_or(to, |r| r.start).min(to);
            let start = run.start.max(from);
            if start >= end {
                continue;
            }
            let mut css = style::letters(&run.style, &self.node.fills, self.node.size, self.line, &mut self.names);
            css.retain(|rule| !self.whole.contains(rule));
            if let Some((_, back)) = self.whole.iter().find(|(key, _)| *key == "letter-spacing").filter(|_| run.style.letter_spacing.value == 0.0) {
                debug_assert!(!back.is_empty());
                css.push(("letter-spacing", "0".into()));
            }
            let link: Option<&Text> = run.style.link.as_ref().filter(|url| is_address(url));
            if css.is_empty() && link.is_none() {
                out.push(Inside::Text(text(start, end)));
                continue;
            }
            let attributes = link.map(|url| ("href", url.to_string())).into_iter().collect();
            let tag = if link.is_some() { "a" } else { "span" };
            out.push(Inside::Element(Element { tag, name: format!("{} part", self.node.name), css, attributes, inside: vec![Inside::Text(text(start, end))] }));
        }
        out
    }
}

/// Addresses that open a page and never run anything.
fn is_address(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    ["https://", "http://", "mailto:", "tel:", "#", "/"].iter().any(|start| lower.starts_with(start))
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_stories;
