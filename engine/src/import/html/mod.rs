//! A page of HTML and CSS as layers, without a browser.

mod archive;
pub(super) mod backdrop;
mod cascade;
mod css;
mod dom;
pub(super) mod files;
mod fit;
mod float;
mod flow;
mod grid;
mod look;
mod palette;
mod replaced;
mod sizing;
mod space;
pub(crate) mod tailwind;
mod tailwind_names;
mod text;
mod value;
pub(crate) mod web;

use super::drawing::{Drawing, LARGEST};
use cascade::Style;
use dom::Dom;
use files::Files;
use serde_json::{Value, json};

/// The four values of a box shorthand: top, right, bottom, left.
pub(crate) fn around_values(value: &str) -> Option<[String; 4]> {
    (1..=4).contains(&value::words(value).len()).then(|| cascade::around(value))
}

/// The letters that names such as `&amp;` in markup stand for.
pub(crate) fn entities(text: &str) -> String {
    dom::entities(text)
}

/// A color or gradients as paints from back to front. `None` for what cannot be read.
pub(crate) fn css_paints(value: &str) -> Option<Vec<Value>> {
    if let Some(color) = css_color(value) {
        return Some(vec![color.into()]);
    }
    let mut drawing = Drawing::default();
    let style = Style::from([("background-image".to_owned(), value.to_owned())]);
    let paints = look::fills(&style, look::units(&style, Viewport { width: 0.0, height: 0.0 }, None), &mut drawing);
    (!paints.is_empty() && drawing.skipped.is_empty() && drawing.pictures.is_empty()).then_some(paints)
}

/// Shadows as `box-shadow` has them.
pub(crate) fn css_shadows(value: &str) -> Option<Vec<Value>> {
    let style = Style::from([("box-shadow".to_owned(), value.to_owned())]);
    let units = look::units(&style, Viewport { width: 0.0, height: 0.0 }, None);
    let shadows = look::effects(&style, units, &mut Drawing::default());
    (shadows.len() == value::commas(value).len()).then_some(shadows)
}

/// A color of a style sheet as `#RRGGBBAA`.
pub(crate) fn css_color(value: &str) -> Option<String> {
    value::color(value, "#000000FF")
}

#[derive(Clone, Copy)]
pub(crate) struct Viewport {
    pub width: f32,
    pub height: f32,
}

pub(crate) struct Page<'a> {
    dom: Dom,
    styles: Vec<Style>,
    viewport: Viewport,
    floats: Vec<float::Float>,
    drawing: &'a mut Drawing,
}

/// `width` is that of the screen in px.
pub fn read(text: &str, width: f32) -> Result<Drawing, String> {
    let viewport = Viewport { width, height: 900.0 };
    if !is_archive(text) {
        return layout(text, Files::default(), viewport);
    }
    let (page, files) = archive::read(text)?;
    let source = web::address(&files.base).ok().map(|url| json!({"url": url, "viewport": {"width": width as u64, "height": 900}}));
    let mut drawing = layout(&page, files, viewport)?;
    if let Some(source) = source.filter(|source| web::check(source).is_ok()) {
        drawing.pages[0].1[0]["webPage"] = source;
    }
    Ok(drawing)
}

pub(crate) use archive::is_archive;

/// Lay out a page with the files it names, as far as they came with it.
pub(crate) fn layout(text: &str, files: Files, viewport: Viewport) -> Result<Drawing, String> {
    if text.len() > LARGEST {
        return Err("the HTML file is too large".into());
    }
    if !(1.0..=100_000.0).contains(&viewport.width) {
        return Err("the width of the screen has to be between 1 and 100000".into());
    }
    let mut dom = dom::parse(text);
    if dom.nodes.iter().skip(1).all(|n| n.tag.is_empty()) {
        return Err("the file has no HTML elements".into());
    }
    let dom_config = dom.configured;
    let (sheet, lost) = files.sheet(&dom.styles);
    dom.styles = sheet;
    let styles = cascade::styles(&mut dom, viewport);
    let title = if dom.title.is_empty() { "Page".to_owned() } else { dom.title.chars().take(200).collect() };
    let mut drawing = Drawing { files, ..Drawing::default() };
    (0..lost).for_each(|_| drawing.skip("style sheet in another file"));
    let mut page = Page { dom, styles, viewport, floats: Vec::new(), drawing: &mut drawing };
    float::find(&mut page);
    if dom_config {
        page.drawing.skip("tailwind.config");
    }
    flow::unsupported(&mut page);
    let mut root = flow::root(&mut page);
    root["name"] = json!(title.clone());
    drawing.pages.push((title, vec![root]));
    Ok(drawing)
}
