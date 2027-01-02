//! Frames as the slides of a PowerPoint file (ECMA-376), native where PowerPoint can show the same.

mod draw;
mod fallback;
mod geometry;
mod package;
mod paint;
mod parts;
mod shapes;
mod text;
mod xml;

use crate::{edit::Editor, id::Id, render::Renderer, slides::about};

const MAX_SLIDES: usize = 500;

pub fn write(ed: &mut Editor, renderer: &mut Renderer, slides: &[Id], title: &str) -> Result<Vec<u8>, String> {
    if slides.is_empty() {
        return Err("choose at least one frame to save as a slide".into());
    }
    if slides.len() > MAX_SLIDES {
        return Err(format!("a presentation can have at most {MAX_SLIDES} slides"));
    }
    let abouts: Vec<_> = slides.iter().map(|id| about(&ed.doc, *id)).collect();
    let mut deck = draw::Deck::new(ed, renderer, slides[0])?;
    let mut pages = Vec::with_capacity(slides.len());
    for (id, about) in slides.iter().zip(abouts) {
        let (xml, rels) = deck.slide(*id)?;
        pages.push(package::Page { xml, rels, about });
    }
    package::zip(&pages, &deck.media, &deck.used, deck.size, title)
}

#[cfg(test)]
mod tests;
