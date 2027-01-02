//! Decoded pictures at the size they are needed, within a memory budget.

use super::adjust::Adjuster;
use crate::{color::Shift, node::{Adjust, Profile, Text}, recipe::Recipe};
use image::ImageDecoder;
use kurbo::Size;
use rustc_hash::FxHashMap;
use std::sync::Arc;
use vello_cpu::{PixelMetadata, Pixmap, color::PremulRgba8, peniko::ImageAlphaType};

/// Largest number of pixels a picture may have. Beyond it the file is damaged or hostile.
const MAX_PIXELS: u64 = 268_000_000;
/// Pixels of a picture that is worked out here, which takes a while for each of them.
const MOST_MADE: f64 = (2048 * 2048) as f64;
/// Decoded bytes kept before the least recently used pictures are dropped.
const BUDGET: usize = 192 << 20;

/// Where encoded pictures come from.
pub trait Images {
    fn image(&self, hash: &str) -> Option<Arc<[u8]>>;
}

impl Images for crate::fig::Origin {
    fn image(&self, hash: &str) -> Option<Arc<[u8]>> {
        crate::fig::Origin::image(self, hash)
    }
}

/// For documents without pictures.
pub struct NoImages;

impl Images for NoImages {
    fn image(&self, _: &str) -> Option<Arc<[u8]>> {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    hash: Text,
    level: i8,
    /// Colour adjustments as bits.
    adjust: Option<[u32; 7]>,
    is_form: bool,
    /// Size of the layer as bits, for a picture that is worked out for it.
    layer: Option<[u64; 2]>,
}

pub struct Picture {
    pub pixmap: Arc<Pixmap>,
}

struct Entry {
    picture: Option<Arc<Picture>>,
    bytes: usize,
    used: u64,
}

#[derive(Default)]
pub struct ImageCache {
    entries: FxHashMap<Key, Entry>,
    planning: bool,
    pub(crate) dispatch: Option<fn(usize, u8, bool, &[u8]) -> bool>,
    jobs: Vec<Key>,
    // Recipe, dimensions and decoding usually need the same archive entry in succession.
    pending: Option<(Text, Arc<[u8]>)>,
    sizes: FxHashMap<Text, Option<[u32; 2]>>,
    recipes: FxHashMap<Text, Option<Arc<Recipe>>>,
    bytes: usize,
    clock: u64,
    profile: Profile,
}

impl ImageCache {
    /// Pictures are kept in the color space of the document they are drawn in.
    pub fn set_profile(&mut self, profile: Profile) {
        if self.profile.is_wide() != profile.is_wide() {
            self.entries.clear();
            self.bytes = 0;
        }
        self.profile = profile;
    }

    fn encoded(&mut self, images: &dyn Images, hash: &Text, keep: bool) -> Option<Arc<[u8]>> {
        let data = match self.pending.take() {
            Some((key, bytes)) if key == *hash => bytes,
            _ => images.image(hash)?,
        };
        if keep && data.len() <= 8 << 20 {
            self.pending = Some((hash.clone(), data.clone()));
        }
        Some(data)
    }

    /// Pixel size of a picture, read from its header.
    pub fn size(&mut self, images: &dyn Images, hash: &Text) -> Option<[u32; 2]> {
        if let Some(known) = self.sizes.get(hash) {
            return *known;
        }
        let found = self.encoded(images, hash, true).and_then(|bytes| dimensions(&bytes));
        self.sizes.insert(hash.clone(), found);
        found
    }

    pub fn recipe(&mut self, images: &dyn Images, hash: &Text) -> Option<Arc<Recipe>> {
        if let Some(known) = self.recipes.get(hash) {
            return known.clone();
        }
        let found = Recipe::of(&self.encoded(images, hash, true)?);
        self.recipes.insert(hash.clone(), found.clone());
        found
    }

    /// Full size of a picture in a layer. One that is worked out is as big as the layer.
    pub fn full(&mut self, images: &dyn Images, hash: &Text, layer: Size) -> Option<[f64; 2]> {
        match self.recipe(images, hash) {
            Some(_) => (layer.width > 0.0 && layer.height > 0.0).then_some([layer.width, layer.height]),
            None => Some(self.size(images, hash)?.map(f64::from)),
        }
    }

    /// The picture reduced by powers of two, but never below `scale` of its full size. `is_form`
    /// asks for a black one that is opaque wherever anything shows.
    pub fn get(&mut self, images: &dyn Images, hash: &Text, layer: Size, scale: f64, adjust: Option<Adjust>, is_form: bool) -> Option<Arc<Picture>> {
        let recipe = self.recipe(images, hash);
        // One that is worked out can also be bigger than the layer.
        let least = if recipe.is_some() { -6.0 } else { 0.0 };
        let level = if scale > 0.0 { (1.0 / scale).log2().floor().clamp(least, 12.0) as i8 } else { 12 };
        let bits = recipe.is_some().then(|| [layer.width, layer.height].map(f64::to_bits));
        let key = Key { hash: hash.clone(), level, adjust: adjust.map(|a| a.amounts().map(f32::to_bits)), is_form, layer: bits };
        self.clock += 1;
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.used = self.clock;
            return entry.picture.clone();
        }
        if self.planning {
            let limit = if self.dispatch.is_some() { 4_000_000 } else { 2_000_000 };
            if recipe.is_none() && !is_form && adjust.is_none() && self.jobs.len() < 256
                && let Some(Some([w, h])) = self.sizes.get(hash)
                && (65536..=limit).contains(&(w * h))
                && w.div_ceil(1 << level) * h.div_ceil(1 << level) <= 262144
                && !self.jobs.contains(&key)
            {
                let index = self.jobs.len();
                self.jobs.push(key.clone());
                if let Some(dispatch) = self.dispatch
                    && let Some(data) = self.encoded(images, hash, true)
                    && data.len() <= 2 << 20
                    && !dispatch(index, level as u8, self.profile.is_wide(), &data)
                    && let Some(picture) = decode(&data, level as u8, None, self.profile, limit as u64)
                {
                    self.insert(key, Some(Arc::new(picture)));
                }
            }
            return None;
        }
        let picture = if is_form {
            self.get(images, hash, layer, scale, adjust, false).map(|p| Arc::new(form(&p)))
        } else if let Some(recipe) = recipe {
            make(&recipe, layer, level, adjust, self.profile).map(Arc::new)
        } else {
            self.encoded(images, hash, false).and_then(|bytes| decode(&bytes, level as u8, adjust, self.profile, MAX_PIXELS)).map(Arc::new)
        };
        self.insert(key, picture.clone());
        picture
    }

    fn insert(&mut self, key: Key, picture: Option<Arc<Picture>>) {
        let bytes = picture.as_ref().map_or(0, |p| p.pixmap.data().len() * 4);
        self.bytes += bytes;
        self.entries.insert(key, Entry { picture, bytes, used: self.clock });
        self.shrink();
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn begin_jobs(&mut self) {
        self.jobs.clear();
        self.planning = true;
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn end_jobs(&mut self) -> usize {
        self.planning = false;
        self.dispatch = None;
        self.jobs.len()
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn job(&self, i: usize, images: &dyn Images) -> Option<Vec<u8>> {
        let key = self.jobs.get(i)?;
        let bytes = images.image(&key.hash)?;
        if bytes.len() > 2 << 20 { return None; }
        let mut data = vec![key.level as u8, self.profile.is_wide() as u8];
        data.extend_from_slice(&bytes);
        Some(data)
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn local_job(&mut self, i: usize, images: &dyn Images) {
        let Some(key) = self.jobs.get(i).cloned() else { return };
        if self.entries.contains_key(&key) { return; }
        let Some(bytes) = self.encoded(images, &key.hash, false) else { return };
        if bytes.len() > 2 << 20 { return; }
        if let Some(picture) = decode(&bytes, key.level as u8, None, self.profile, 2_000_000) {
            self.insert(key, Some(Arc::new(picture)));
        }
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn decode_job(data: &[u8]) -> Option<Vec<u8>> {
        Self::decode_limited(data, 2_000_000)
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn decode_limited(data: &[u8], limit: u64) -> Option<Vec<u8>> {
        let [level, wide, bytes @ ..] = data else { return None };
        if *level > 12 { return None; }
        let profile = if *wide == 1 { Profile::DisplayP3 } else { Profile::Srgb };
        let picture = decode(bytes, *level, None, profile, limit)?;
        Some(Arc::unwrap_or_clone(picture.pixmap).take_rgba8(ImageAlphaType::AlphaPremultiplied))
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn accept(&mut self, i: usize, data: Vec<u8>) {
        let Some(key) = self.jobs.get(i).cloned() else { return };
        let Some(Some(size)) = self.sizes.get(&key.hash) else { return };
        let [w, h] = size.map(|n| n.div_ceil(1 << key.level));
        if data.len() != (w * h * 4) as usize || self.entries.contains_key(&key) { return; }
        let clear = data.chunks_exact(4).any(|p| p[3] < 255);
        let metadata = PixelMetadata::new(ImageAlphaType::AlphaPremultiplied, clear);
        let pixmap = Arc::new(Pixmap::from_parts(data, w as u16, h as u16, metadata));
        self.insert(key, Some(Arc::new(Picture { pixmap })));
    }

    fn shrink(&mut self) {
        while self.bytes > BUDGET && self.entries.len() > 1 {
            let Some(oldest) = self.entries.iter().min_by_key(|(_, e)| e.used).map(|(k, _)| k.clone()) else { return };
            if let Some(entry) = self.entries.remove(&oldest) {
                self.bytes -= entry.bytes;
            }
        }
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

pub fn dimensions(bytes: &[u8]) -> Option<[u32; 2]> {
    let (w, h) = checked_decoder(bytes, MAX_PIXELS)?.dimensions();
    Some([w, h])
}

fn checked_decoder(bytes: &[u8], max_pixels: u64) -> Option<impl ImageDecoder + '_> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let decoder = reader.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    (w > 0 && h > 0 && u64::from(w) * u64::from(h) <= max_pixels).then_some(decoder)
}

fn decode(bytes: &[u8], level: u8, adjust: Option<Adjust>, profile: Profile, max_pixels: u64) -> Option<Picture> {
    let mut decoder = checked_decoder(bytes, max_pixels)?;
    let (w, h) = decoder.dimensions();
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_PIXELS * 4);
    decoder.set_limits(limits).ok()?;
    let shift = Shift::new(decoder.icc_profile().ok().flatten().as_deref(), profile);

    // Pictures wider than the renderer's coordinates are always reduced.
    let mut level = level;
    while w.max(h) >> level > 16_000 {
        level += 1;
    }
    // Reduce RGB before allocating an alpha channel for the entire source.
    let mut picture = if level > 0 && bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        && let Some(half) = reduced_png(bytes, (w, h))
    {
        level -= 1;
        half
    } else {
        match image::DynamicImage::from_decoder(decoder).ok()? {
            image::DynamicImage::ImageRgb8(rgb) if level > 0 => {
                level -= 1;
                halve::<3>(&rgb, rgb.dimensions())
            }
            other => other.into_rgba8(),
        }
    };
    for _ in 0..level {
        if picture.width() <= 1 && picture.height() <= 1 {
            break;
        }
        picture = halve::<4>(&picture, picture.dimensions());
    }
    Some(finish(picture, shift, adjust))
}

/// Work a picture out for a layer, `level` halvings below one pixel for each unit.
fn make(recipe: &Recipe, layer: Size, level: i8, adjust: Option<Adjust>, profile: Profile) -> Option<Picture> {
    let scale = f64::from(-level).exp2().min((MOST_MADE / layer.area()).sqrt());
    let [width, height] = [layer.width, layer.height].map(|side| (side * scale).ceil().clamp(1.0, 16_000.0) as u32);
    let data = recipe.draw([layer.width, layer.height], width as usize, height as usize);
    Some(finish(image::RgbaImage::from_raw(width, height, data)?, Shift::new(None, profile), adjust))
}

fn finish(mut picture: image::RgbaImage, shift: Option<Shift>, adjust: Option<Adjust>) -> Picture {
    if let Some(shift) = shift {
        recolor(&mut picture, |color| shift.apply(color));
    }
    if let Some(adjust) = adjust {
        let adjuster = Adjuster::new(adjust);
        recolor(&mut picture, |color| adjuster.apply(color));
    }
    let (w, h) = picture.dimensions();
    let is_clear = picture.pixels().any(|p| p.0[3] < 255);
    let mut data = picture.into_raw();
    data.shrink_to_fit();
    let pixmap = Pixmap::from_parts(data, w as u16, h as u16, PixelMetadata::new(ImageAlphaType::Alpha, is_clear));
    Picture { pixmap: Arc::new(pixmap) }
}

fn recolor(picture: &mut image::RgbaImage, change: impl Fn([u8; 3]) -> [u8; 3]) {
    // Neighbours are often the same.
    let mut last = ([0; 3], change([0; 3]));
    for image::Rgba([r, g, b, _]) in picture.pixels_mut() {
        if last.0 != [*r, *g, *b] {
            last = ([*r, *g, *b], change([*r, *g, *b]));
        }
        [*r, *g, *b] = last.1;
    }
}

fn form(picture: &Picture) -> Picture {
    let mut pixmap = Pixmap::clone(&picture.pixmap);
    // The factor of the shadows in SVG files that Figma writes.
    pixmap.data_mut().iter_mut().for_each(|p| *p = PremulRgba8 { r: 0, g: 0, b: 0, a: p.a.saturating_mul(127) });
    Picture { pixmap: Arc::new(pixmap) }
}

// The decoder worker needs only two source rows, even for a multi-megapixel PNG.
fn reduced_png(bytes: &[u8], (w, h): (u32, u32)) -> Option<image::RgbaImage> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    if info.size() != (w, h) || info.interlaced || info.animation_control.is_some() {
        return None;
    }
    let channels = match reader.output_color_type() {
        (png::ColorType::Rgb, png::BitDepth::Eight) => 3,
        (png::ColorType::Rgba, png::BitDepth::Eight) => 4,
        _ => return None,
    };
    let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
    let mut out = Vec::with_capacity((nw * nh * 4) as usize);
    let stride = w as usize * channels;
    let mut rows = vec![0; stride * 2];
    for y in (0..h).step_by(2) {
        reader.read_row(&mut rows[..stride]).ok()??;
        let height = (h - y).min(2);
        if height == 2 { reader.read_row(&mut rows[stride..]).ok()??; }
        let pair = &rows[..height as usize * stride];
        match channels {
            3 => halve_into::<3>(pair, (w, height), &mut out),
            _ => halve_into::<4>(pair, (w, height), &mut out),
        }
    }
    reader.finish().ok()?;
    image::RgbaImage::from_raw(nw, nh, out)
}

/// Average blocks of two by two pixels, weighted by opacity.
fn halve<const N: usize>(from: &[u8], (w, h): (u32, u32)) -> image::RgbaImage {
    let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
    let mut out = Vec::with_capacity((nw * nh * 4) as usize);
    halve_into::<N>(from, (w, h), &mut out);
    image::RgbaImage::from_raw(nw, nh, out).expect("four bytes for each pixel")
}

fn halve_into<const N: usize>(from: &[u8], (w, h): (u32, u32), out: &mut Vec<u8>) {
    let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
    let pixels = from.as_chunks::<N>().0;
    let average = |block: [[u8; N]; 4]| {
        let opacity = |p: &[u8; N]| u32::from(p.get(3).copied().unwrap_or(255));
        let alpha: u32 = block.iter().map(opacity).sum();
        let rgb = |c: usize| {
            if alpha == 4 * 255 {
                let sum: u32 = block.iter().map(|p| u32::from(p[c])).sum();
                return ((sum + 2) / 4) as u8;
            }
            let sum: u32 = block.iter().map(|p| u32::from(p[c]) * opacity(p)).sum();
            (sum + alpha / 2).checked_div(alpha).unwrap_or(0) as u8
        };
        [rgb(0), rgb(1), rgb(2), ((alpha + 2) / 4) as u8]
    };
    // Complete pairs need no edge checks. Repeat the last row for odd heights.
    if w.is_multiple_of(2) && w > 0 {
        let stride = w as usize;
        for rows in pixels.chunks(2 * stride) {
            let top = &rows[..stride];
            let bottom = rows.get(stride..2 * stride).unwrap_or(top);
            for (a, b) in top.as_chunks::<2>().0.iter().zip(bottom.as_chunks::<2>().0) {
                out.extend_from_slice(&average([a[0], a[1], b[0], b[1]]));
            }
        }
        return;
    }
    for y in 0..nh {
        let top = y * 2 * w;
        let bottom = (y * 2 + 1).min(h - 1) * w;
        for x in 0..nw {
            let left = x * 2;
            let right = (left + 1).min(w - 1);
            let block = [pixels[(top + left) as usize], pixels[(top + right) as usize],
                         pixels[(bottom + left) as usize], pixels[(bottom + right) as usize]];
            out.extend_from_slice(&average(block));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_rgba_matches_clamped_blocks() {
        for w in [2, 4, 18, 512] {
            for h in [1, 2, 5] {
                let rgba = image::RgbaImage::from_fn(w, h, |x, y| {
                    let alpha = [0, 255, 127, 1, 254][(x / 2 % 5) as usize];
                    image::Rgba([(x * 99 + y) as u8, (x + 37 * y) as u8, 255, alpha])
                });
                // An extra column forces the odd-width fallback without changing complete pairs.
                let padded = image::RgbaImage::from_fn(w + 1, h, |x, y| *rgba.get_pixel(x.min(w - 1), y));
                let expected = halve::<4>(&padded, padded.dimensions());
                let actual = halve::<4>(&rgba, rgba.dimensions());
                for (x, y, pixel) in actual.enumerate_pixels() {
                    assert_eq!(pixel, expected.get_pixel(x, y));
                }
            }
        }
    }

    #[test]
    fn parallel_picture_keeps_premultiplied_alpha() {
        struct Source(Arc<[u8]>);
        impl Images for Source {
            fn image(&self, _: &str) -> Option<Arc<[u8]>> { Some(self.0.clone()) }
        }
        let mut data = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(256, 256, image::Rgba([200, 40, 2, 128]))
            .write_to(&mut data, image::ImageFormat::Png).unwrap();
        let source = Source(data.into_inner().into());
        let mut cache = ImageCache::default();
        let hash = Text::from("test");
        let layer = Size::new(128.0, 128.0);
        cache.size(&source, &hash);
        cache.begin_jobs();
        assert!(cache.get(&source, &hash, layer, 0.5, None, false).is_none());
        assert_eq!(cache.end_jobs(), 1);
        let pixels = ImageCache::decode_job(&cache.job(0, &source).unwrap()).unwrap();
        cache.local_job(0, &source);
        let local = cache.get(&NoImages, &hash, layer, 0.5, None, false).unwrap();
        assert_eq!(local.pixmap.data_as_u8_slice(), pixels);
        cache.entries.clear();
        cache.bytes = 0;
        cache.begin_jobs();
        cache.dispatch = Some(|_, _, _, _| false);
        cache.get(&source, &hash, layer, 0.5, None, false);
        assert_eq!(cache.end_jobs(), 1);
        assert!(cache.entries.contains_key(&cache.jobs[0]));
        let local = cache.get(&NoImages, &hash, layer, 0.5, None, false).unwrap();
        assert_eq!(local.pixmap.data_as_u8_slice(), pixels);
        cache.entries.clear();
        cache.bytes = 0;
        cache.accept(0, pixels.clone());
        let picture = cache.get(&NoImages, &hash, layer, 0.5, None, false).unwrap();
        assert_eq!(&picture.pixmap.data_as_u8_slice()[..4], &pixels[..4]);
    }

    #[test]
    fn first_draw_reads_picture_once() {
        use std::cell::Cell;
        struct Source(Cell<usize>);
        impl Images for Source {
            fn image(&self, _: &str) -> Option<Arc<[u8]>> {
                self.0.set(self.0.get() + 1);
                let mut data = std::io::Cursor::new(Vec::new());
                image::RgbaImage::new(4, 4).write_to(&mut data, image::ImageFormat::Png).unwrap();
                Some(data.into_inner().into())
            }
        }
        let source = Source(Cell::new(0));
        let mut cache = ImageCache::default();
        let hash = Text::from("picture");
        let layer = Size::new(2.0, 2.0);
        assert_eq!(cache.full(&source, &hash, layer), Some([4.0, 4.0]));
        for _ in 0..2 {
            assert!(cache.get(&source, &hash, layer, 0.5, None, false).is_some());
        }
        assert_eq!(source.0.get(), 1);
        assert!(cache.pending.is_none());
    }

    #[test]
    fn opaque_rows_match_rounded_channel_averages() {
        for w in [1, 2, 7, 8, 9, 31, 32, 33, 1920] {
            let rgb = image::RgbImage::from_fn(w, 5, |x, y| {
                image::Rgb([(x * 91 + y * 53) as u8, (x * 17 + y) as u8, 255])
            });
            let half = halve::<3>(&rgb, rgb.dimensions());
            for (x, y, pixel) in half.enumerate_pixels() {
                let channel = |c: usize| {
                    let at = |dx: u32, dy: u32| u32::from(rgb.get_pixel((2 * x + dx).min(w - 1), (2 * y + dy).min(4))[c]);
                    ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8
                };
                assert_eq!(pixel.0, [channel(0), channel(1), channel(2), 255]);
            }
        }
    }

    #[test]
    fn reduced_png_reads_pairs_with_odd_edges_and_alpha() {
        for (w, h) in [(1, 1), (17, 12), (32, 15), (257, 255)] {
            let raw = image::RgbaImage::from_fn(w, h, |x, y| {
                image::Rgba([x as u8, y as u8, 90, (x * 37 + y * 53) as u8])
            });
            let mut data = std::io::Cursor::new(Vec::new());
            raw.write_to(&mut data, image::ImageFormat::Png).unwrap();
            let bytes = data.get_ref();
            assert_eq!(reduced_png(bytes, (w, h)).unwrap(), halve::<4>(&raw, (w, h)));
            assert!(reduced_png(&bytes[..bytes.len() / 2], (w, h)).is_none());
        }
    }

    #[test]
    fn rgb_png_matches_rgba_at_every_scale() {
        for (w, h) in [(1, 1), (7, 1), (1, 5), (6, 4), (7, 5)] {
            let rgb = image::RgbImage::from_fn(w, h, |x, y| {
                image::Rgb([(31 * x + y) as u8, (x + 57 * y) as u8, 255])
            });
            let rgba = image::DynamicImage::ImageRgb8(rgb.clone()).into_rgba8();
            let mut a = std::io::Cursor::new(Vec::new());
            let mut b = std::io::Cursor::new(Vec::new());
            rgb.write_to(&mut a, image::ImageFormat::Png).unwrap();
            rgba.write_to(&mut b, image::ImageFormat::Png).unwrap();
            for level in 0..=4 {
                let read = |bytes: &[u8]| decode(bytes, level, None, Profile::Srgb, MAX_PIXELS).unwrap().pixmap;
                let (actual, expected) = (read(a.get_ref()), read(b.get_ref()));
                assert_eq!(actual.width(), expected.width());
                assert_eq!(actual.height(), expected.height());
                assert_eq!(actual.data(), expected.data());
            }
        }
    }

    #[test]
    fn halving_rounds_opaque_pixels_and_repeats_odd_edges() {
        let image = image::RgbaImage::from_raw(3, 1, vec![
            0, 254, 1, 255, 1, 255, 3, 255, 42, 0, 5, 128,
        ]).unwrap();
        let half = halve::<4>(&image, image.dimensions());
        assert_eq!(half.as_raw(), &[1, 255, 2, 255, 42, 0, 5, 128]);
    }

    #[test]
    fn halving_ignores_the_colour_of_clear_pixels() {
        let mut picture = image::RgbaImage::new(3, 2);
        picture.put_pixel(0, 0, image::Rgba([200, 0, 0, 255]));
        picture.put_pixel(2, 0, image::Rgba([0, 80, 0, 255]));
        let half = halve::<4>(&picture, picture.dimensions());
        assert_eq!(half.dimensions(), (2, 1));
        assert_eq!(half.get_pixel(0, 0).0, [200, 0, 0, 64]);
        assert_eq!(half.get_pixel(1, 0).0, [0, 80, 0, 128]);
    }

    #[test]
    fn helper_checks_original_png_size_before_reduction() {
        for width in [2000, 2001, 4000, 4001] {
            let mut data = std::io::Cursor::new(Vec::new());
            image::RgbImage::new(width, 1000).write_to(&mut data, image::ImageFormat::Png).unwrap();
            let mut job = vec![4, 0];
            job.extend_from_slice(data.get_ref());
            assert_eq!(ImageCache::decode_job(&job).is_some(), width == 2000);
            assert_eq!(ImageCache::decode_limited(&job, 4_000_000).is_some(), width <= 4000);
            assert!(decode(data.get_ref(), 4, None, Profile::Srgb, MAX_PIXELS).is_some());
            job.truncate(job.len() / 2);
            assert!(ImageCache::decode_job(&job).is_none());
        }
    }

    #[test]
    fn damaged_pictures_are_reported_as_missing() {
        assert!(dimensions(b"not a picture").is_none());
        assert!(decode(b"\x89PNG\r\n\x1a\nbroken", 0, None, Profile::Srgb, MAX_PIXELS).is_none());
    }
}
