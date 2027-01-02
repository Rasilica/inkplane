//! Pictures for the window: parts of the page and thumbnails.

use super::Desk;
use crate::{
    api::{Session, find},
    doc::Result,
    node::{Kind, Rgba},
    render::{self, Pixmap, Shot},
};
use kurbo::Affine;

/// Color of a page that has none of its own.
const PAPER: Rgba = Rgba([0.118, 0.118, 0.118, 1.0]);

impl Desk {
    /// The part of the page that begins at `x`, `y`, at `zoom` pixels for each unit.
    pub fn picture(&mut self, zoom: f64, x: f64, y: f64, width: u16, height: u16) -> Pixmap {
        self.page_pixels(zoom, x, y, width, height, false)
    }

    pub(crate) fn page_pixels(&mut self, zoom: f64, x: f64, y: f64, width: u16, height: u16, draft: bool) -> Pixmap {
        let page = self.session.page;
        let ed = &mut self.session.ed;
        let paper = ed.doc.get(page).and_then(|n| n.extra.page.as_ref()).map_or(PAPER, |p| p.background);
        let shot = Shot { view: Affine::scale(zoom) * Affine::translate((-x, -y)), width, height, background: Some(Rgba([paper.0[0], paper.0[1], paper.0[2], 1.0])) };
        if draft {
            // Missing pictures in the preview must never enter the document cache.
            return render::Renderer::default().render(&ed.doc, &mut ed.scene, &render::NoImages, &[page], shot);
        }
        self.session.renderer.render(&ed.doc, &mut ed.scene, &*ed.origin, &[page], shot)
    }

    /// Pixels around a part of the page that have to be drawn along with it.
    pub fn margin(&mut self, zoom: f64, x: f64, y: f64, width: u16, height: u16) -> f64 {
        let ed = &mut self.session.ed;
        let shot = Shot { view: Affine::scale(zoom) * Affine::translate((-x, -y)), width, height, background: None };
        render::margin(&ed.doc, &mut ed.scene, &[self.session.page], shot)
    }

    /// A layer of the document or of an open library in a square of `side` pixels at most, on nothing.
    pub fn thumbnail(&mut self, library: Option<&str>, id: &str, side: u16) -> Result<Pixmap> {
        match library {
            Some(name) => thumbnail(&mut self.session.ed.libraries.get(name)?.session, id, side),
            None => thumbnail(&mut self.session, id, side),
        }
    }

    /// What a design of the first Inkplane looks like, without adding it to the document.
    pub fn preview(&self, design: &str, side: u16) -> Result<Pixmap> {
        let mut other = Session::from_design(design, self.fonts())?;
        let page = other.page.to_string();
        thumbnail(&mut other, &page, side)
    }
}

fn thumbnail(session: &mut Session, id: &str, side: u16) -> Result<Pixmap> {
    let ed = &mut session.ed;
    let id = find(&ed.doc, &mut ed.scene, id)?;
    let is_page = ed.doc.get(id).is_some_and(|n| n.kind == Kind::Page);
    let area = if is_page { ed.scene.extent(&ed.doc, id).ink } else { ed.scene.bounds(&ed.doc, id) };
    let zoom = (f64::from(side) / area.width().max(area.height()).max(1.0)).min(4.0);
    let [width, height] = [area.width(), area.height()].map(|v| (v * zoom).ceil().clamp(1.0, side.into()) as u16);
    let shot = Shot { view: Affine::scale(zoom) * Affine::translate(-area.origin().to_vec2()), width, height, background: None };
    Ok(session.renderer.render(&ed.doc, &mut ed.scene, &*ed.origin, &[id], shot))
}
