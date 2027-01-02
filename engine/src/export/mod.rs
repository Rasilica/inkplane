//! Layers as files other programs open: pictures, SVG, PDF, PowerPoint and Lottie.

pub mod code;
mod film;
mod list;
mod lottie;
mod moving_svg;
mod pdf;
mod pptx;
pub mod raster;
mod svg;
mod walk;

use crate::{
    doc::Result,
    edit::Editor,
    id::Id,
    motion,
    node::{Kind, Profile, Rgba},
    render::{Pixmap, Renderer, Shot},
    slides,
};
use kurbo::{Affine, Rect};
use list::Item;
use walk::Walker;

pub use walk::bounds;

/// Longest side of a picture in pixels.
pub const MAX_SIDE: f64 = 16_000.0;
/// Pixels in one picture, which keeps its memory below 400 MB.
const MAX_AREA: f64 = 100_000_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpg,
    Webp,
    Svg,
    Pdf,
    Pptx,
    /// An animation, as JSON or packed as `.lottie`.
    Lottie,
    DotLottie,
}

impl Format {
    pub fn named(name: &str) -> Result<Self> {
        Ok(match name.to_ascii_uppercase().as_str() {
            "PNG" => Self::Png,
            "JPG" | "JPEG" => Self::Jpg,
            "WEBP" => Self::Webp,
            "SVG" => Self::Svg,
            "PDF" => Self::Pdf,
            "PPTX" => Self::Pptx,
            "LOTTIE" => Self::Lottie,
            "DOTLOTTIE" => Self::DotLottie,
            _ => return Err(format!("`{name}` is not a format; use PNG, JPG, WEBP, SVG, PDF, PPTX, LOTTIE or DOTLOTTIE")),
        })
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpg => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Svg => "image/svg+xml",
            Self::Pdf => "application/pdf",
            Self::Pptx => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            Self::Lottie => "application/json",
            Self::DotLottie => "application/zip+dotlottie",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpg => "jpg",
            Self::Webp => "webp",
            Self::Svg => "svg",
            Self::Pdf => "pdf",
            Self::Pptx => "pptx",
            Self::Lottie => "json",
            Self::DotLottie => "lottie",
        }
    }
}

/// How large the pixels are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scale {
    By(f64),
    Width(f64),
    Height(f64),
    /// At most this many pixels on the longer side, and never larger than twice the layer.
    Within(f64),
}

#[derive(Debug, Clone)]
pub struct Options {
    pub format: Format,
    pub scale: Scale,
    /// JPEG quality from 1 to 100.
    pub quality: u8,
    pub background: Option<Rgba>,
    /// Only this part of the page.
    pub area: Option<Rect>,
    /// The layer's own box, without the shadows and strokes around it.
    pub cropped: bool,
    pub outline_text: bool,
    pub names: bool,
    /// An SVG that moves, when its layers do.
    pub animated: bool,
    /// Color space of pictures, the document's by default. SVG and PDF choose their own.
    pub profile: Option<Profile>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            format: Format::Png,
            scale: Scale::By(1.0),
            quality: 90,
            background: None,
            area: None,
            cropped: false,
            outline_text: true,
            names: false,
            animated: false,
            profile: None,
        }
    }
}

pub struct File {
    pub bytes: Vec<u8>,
    pub format: Format,
    /// Pixels, or units for SVG and PDF.
    pub size: [u32; 2],
}

/// Box on the page of layers that are exported together.
pub fn area_of(ed: &mut Editor, ids: &[Id], cropped: bool) -> Result<Rect> {
    let mut out: Option<Rect> = None;
    for id in ids {
        let node = ed.scene.node(&ed.doc, *id).ok_or_else(|| format!("layer {id} does not exist"))?;
        let own = if cropped && node.kind != Kind::Page { Some(node.rect()) } else { bounds(&ed.doc, &mut ed.scene, *id) };
        let Some(own) = own else { continue };
        let on_page = ed.scene.world(&ed.doc, *id).transform_rect_bbox(own);
        out = Some(out.map_or(on_page, |o| o.union(on_page)));
    }
    let out = out.filter(|r| r.is_finite() && r.width() > 0.0 && r.height() > 0.0);
    out.ok_or_else(|| "there is nothing visible to export".into())
}

fn factor(scale: Scale, area: Rect) -> f64 {
    let wanted = match scale {
        Scale::By(s) => s,
        Scale::Width(w) => w / area.width(),
        Scale::Height(h) => h / area.height(),
        Scale::Within(side) => (side / area.width().max(area.height())).min(2.0),
    };
    let fits = (MAX_SIDE / area.width().max(area.height())).min((MAX_AREA / area.area()).sqrt());
    wanted.clamp(1e-4, fits.max(1e-4))
}

/// Layers as pixels. The box is the part of the page they show.
pub fn pixels(ed: &mut Editor, renderer: &mut Renderer, ids: &[Id], options: &Options) -> Result<(Pixmap, Rect)> {
    let area = match options.area {
        Some(area) => area,
        None => area_of(ed, ids, options.cropped)?,
    };
    if !(area.width() > 0.0 && area.height() > 0.0 && area.is_finite()) {
        return Err("the area to export is empty".into());
    }
    let scale = factor(options.scale, area);
    let side = |v: f64| (v * scale).round().clamp(1.0, MAX_SIDE) as u16;
    let (width, height) = (side(area.width()), side(area.height()));
    // Exact pixels on both sides, even when the box has fractions.
    let fit = Affine::scale_non_uniform(f64::from(width) / area.width(), f64::from(height) / area.height());
    let view = fit * Affine::translate(-area.origin().to_vec2());
    let shot = Shot { view, width, height, background: options.background };
    let origin = ed.origin.clone();
    Ok((renderer.render(&ed.doc, &mut ed.scene, &*origin, ids, shot), area))
}

/// Layers as one file. A PDF gets a page for each of them and a presentation a slide.
pub fn export(ed: &mut Editor, renderer: &mut Renderer, ids: &[Id], options: &Options) -> Result<File> {
    if ids.is_empty() {
        return Err("choose at least one layer to export".into());
    }
    let format = options.format;
    match format {
        Format::Png | Format::Jpg | Format::Webp => {
            let (pixmap, _) = pixels(ed, renderer, ids, options)?;
            let own = ed.doc.profile();
            let space = raster::Space::between(own, options.profile.unwrap_or(own));
            let bytes = match format {
                Format::Jpg => raster::jpg(&pixmap, options.background, options.quality, &space),
                Format::Webp => raster::webp(&pixmap, options.background, &space),
                _ => raster::png(&pixmap, options.background, &space),
            };
            let bytes = bytes.ok_or("the picture could not be encoded")?;
            Ok(File { bytes, format, size: [pixmap.width().into(), pixmap.height().into()] })
        }
        Format::Svg if options.animated && motion::reels(ed, ids).iter().any(|r| !r.is_still()) => {
            let film = film::shoot(ed, renderer, ids, options)?;
            let size = whole(film.area);
            Ok(File { bytes: moving_svg::write(&film, options.names, prefix(ids)).into_bytes(), format, size })
        }
        Format::Svg => {
            let area = options.area.map_or_else(|| area_of(ed, ids, options.cropped), Ok)?;
            let items = drawing(ed, renderer, ids, true, area, options.background);
            let options = svg::Options { outline_text: options.outline_text, names: options.names, prefix: prefix(ids), profile: ed.doc.profile() };
            Ok(File { bytes: svg::write(&items, area, options).into_bytes(), format, size: whole(area) })
        }
        Format::Pdf => {
            let mut pages = Vec::with_capacity(ids.len());
            for id in ids {
                let area = options.area.map_or_else(|| area_of(ed, &[*id], options.cropped), Ok)?;
                pages.push((drawing(ed, renderer, &[*id], false, area, options.background), area));
            }
            let title = ed.doc.get(ids[0]).map(|n| n.name.to_string()).unwrap_or_default();
            Ok(File { bytes: pdf::write(&pages, &title, ed.doc.profile())?, format, size: whole(pages[0].1) })
        }
        Format::Lottie | Format::DotLottie => {
            let film = film::shoot(ed, renderer, ids, options)?;
            let title = ed.doc.get(ids[0]).map(|n| n.name.to_string()).unwrap_or_default();
            let bytes = if format == Format::Lottie { lottie::write(&film, &title) } else { lottie::pack(&film, &title)? };
            Ok(File { bytes, format, size: whole(film.area) })
        }
        Format::Pptx => {
            let is_page = |id: Id| ed.doc.get(id).is_some_and(|n| n.kind == Kind::Page);
            let pages: Vec<Id> = ids.iter().copied().filter(|id| is_page(*id)).collect();
            let of_page: Vec<_> = pages.iter().map(|page| (*page, slides::of_page(&ed.doc, &mut ed.scene, *page))).collect();
            let all = |id: &Id| of_page.iter().find(|(page, _)| page == id).map_or_else(|| vec![*id], |(_, list)| list.clone());
            let list: Vec<Id> = ids.iter().flat_map(all).collect();
            let first = list.first().ok_or("there is no frame to show as a slide")?;
            let area = area_of(ed, &[*first], true)?;
            let title = ed.doc.get(ids[0]).map(|n| n.name.to_string()).unwrap_or_default();
            Ok(File { bytes: pptx::write(ed, renderer, &list, &title)?, format, size: whole(area) })
        }
    }
}

/// The start of every id in an SVG, so that several can be on one page.
fn prefix(ids: &[Id]) -> String {
    format!("i{}-{}-", ids[0].session, ids[0].local)
}

fn whole(area: Rect) -> [u32; 2] {
    [area.width().round() as u32, area.height().round() as u32]
}

fn drawing(ed: &mut Editor, renderer: &mut Renderer, ids: &[Id], soft: bool, area: Rect, background: Option<Rgba>) -> Vec<Item> {
    let origin = ed.origin.clone();
    let space = raster::Space::of(&ed.doc);
    let mut walker =
        Walker { doc: &ed.doc, scene: &mut ed.scene, images: &*origin, renderer, roots: ids, soft, detail: 2.0, space: &space, moving: None };
    let mut out = Vec::new();
    if let Some(color) = background {
        let path = kurbo::Shape::to_path(&area, 0.0);
        let blend = crate::node::Blend::Normal;
        out.push(Item::Fill(list::Fill { path, even_odd: false, ink: list::Ink::Solid(color), blend, pen: None }));
    }
    for id in ids {
        let is_page = walker.doc.get(*id).is_some_and(|n| n.kind == Kind::Page);
        if is_page {
            out.extend(walker.children(*id, Affine::IDENTITY));
            continue;
        }
        let parent = walker.scene.parent(walker.doc, *id);
        let place = parent.map_or(Affine::IDENTITY, |p| walker.scene.world(walker.doc, p));
        if let Some(item) = walker.layer(*id, place) {
            out.push(Item::Group(Box::new(list::Group { place, items: vec![item], ..list::Group::default() })));
        }
    }
    out
}

#[cfg(test)]
mod tests;
