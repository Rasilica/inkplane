//! Pixels as picture files.

use crate::{
    color::{Shift, p3_icc},
    doc::Document,
    node::{Profile, Rgba},
    render::Pixmap,
};
use image::{ExtendedColorType, ImageEncoder, RgbaImage, codecs};

/// What the numbers in a file mean, and how to get to them.
#[derive(Default)]
pub struct Space {
    shift: Option<Shift>,
    icc: Option<Vec<u8>>,
}

impl Space {
    /// The numbers of a document as they are.
    pub fn of(doc: &Document) -> Self {
        Self::between(doc.profile(), doc.profile())
    }

    pub fn between(from: Profile, to: Profile) -> Self {
        let icc = |p: Profile| p.is_wide().then(p3_icc);
        Self { shift: Shift::new(icc(from).as_deref(), to), icc: icc(to) }
    }

    fn name(&self, encoder: &mut impl ImageEncoder) {
        if let Some(icc) = &self.icc {
            // Every format written here can hold one.
            let _ = encoder.set_icc_profile(icc.clone());
        }
    }
}

/// Straight colours, over a background when there is one.
pub fn straight(pixmap: &Pixmap, background: Option<Rgba>, space: &Space) -> RgbaImage {
    let base = background.map(|b| b.0.map(|v| v.clamp(0.0, 1.0) * 255.0));
    let mut out = Vec::with_capacity(pixmap.data().len() * 4);
    for p in pixmap.data() {
        let premultiplied = [p.r, p.g, p.b];
        let [r, g, b, a] = match base {
            // Behind an opaque background nothing of the transparency is left.
            Some(base) => {
                let rest = 1.0 - f32::from(p.a) / 255.0;
                let [r, g, b] = std::array::from_fn(|i| (f32::from(premultiplied[i]) + base[i] * rest).round() as u8);
                [r, g, b, 255]
            }
            None if p.a == 0 => [0; 4],
            None => {
                let [r, g, b] = premultiplied.map(|v| ((u32::from(v) * 255 + u32::from(p.a) / 2) / u32::from(p.a)).min(255) as u8);
                [r, g, b, p.a]
            }
        };
        let [r, g, b] = space.shift.as_ref().map_or([r, g, b], |s| s.apply([r, g, b]));
        out.extend_from_slice(&[r, g, b, a]);
    }
    RgbaImage::from_raw(pixmap.width().into(), pixmap.height().into(), out).unwrap_or_default()
}

/// `space` only names what the numbers mean already.
pub fn encode_png(pixels: &RgbaImage, space: &Space) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = codecs::png::PngEncoder::new(&mut out);
    space.name(&mut encoder);
    encoder.write_image(pixels, pixels.width(), pixels.height(), ExtendedColorType::Rgba8).ok()?;
    Some(out)
}

pub fn png(pixmap: &Pixmap, background: Option<Rgba>, space: &Space) -> Option<Vec<u8>> {
    encode_png(&straight(pixmap, background, space), space)
}

pub fn webp(pixmap: &Pixmap, background: Option<Rgba>, space: &Space) -> Option<Vec<u8>> {
    let pixels = straight(pixmap, background, space);
    let mut out = Vec::new();
    let mut encoder = codecs::webp::WebPEncoder::new_lossless(&mut out);
    space.name(&mut encoder);
    encoder.write_image(&pixels, pixels.width(), pixels.height(), ExtendedColorType::Rgba8).ok()?;
    Some(out)
}

/// JPEG knows no transparency, so without a background it is white.
pub fn jpg(pixmap: &Pixmap, background: Option<Rgba>, quality: u8, space: &Space) -> Option<Vec<u8>> {
    let pixels = straight(pixmap, Some(background.unwrap_or(Rgba([1.0; 4]))), space);
    let pixels = image::DynamicImage::ImageRgba8(pixels).into_rgb8();
    let mut out = Vec::new();
    let mut encoder = codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.clamp(1, 100));
    space.name(&mut encoder);
    encoder.write_image(&pixels, pixels.width(), pixels.height(), ExtendedColorType::Rgb8).ok()?;
    Some(out)
}
