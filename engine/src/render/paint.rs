//! Fills and blend modes in the path renderer's terms.

use super::{Painter, pixels};
use crate::node::{Blend, Paint, PaintKind, Rgba, ScaleMode, Stop};
use kurbo::{Affine, Point, Rect, Size};
use std::sync::Arc;
use vello_cpu::{
    Image, ImageSource, Pixmap,
    color::{AlphaColor, Srgb},
    peniko::{BlendMode, ColorStop, Compose, Extend, Gradient, ImageQuality, InterpolationAlphaSpace, ImageSampler, Mix},
};

pub fn color(c: Rgba, alpha: f32) -> AlphaColor<Srgb> {
    let [r, g, b, a] = c.0.map(|v| v.clamp(0.0, 1.0));
    AlphaColor::new([r, g, b, a * alpha])
}

pub fn blend(mode: Blend) -> BlendMode {
    let mix = match mode {
        Blend::PassThrough | Blend::Normal => Mix::Normal,
        // Adding light is a way to composite, not to mix.
        Blend::LinearDodge => return BlendMode::new(Mix::Normal, Compose::PlusLighter),
        Blend::Darken => Mix::Darken,
        // The closest one where only the path renderer can mix.
        Blend::Multiply | Blend::LinearBurn => Mix::Multiply,
        Blend::ColorBurn => Mix::ColorBurn,
        Blend::Lighten => Mix::Lighten,
        Blend::Screen => Mix::Screen,
        Blend::ColorDodge => Mix::ColorDodge,
        Blend::Overlay => Mix::Overlay,
        Blend::SoftLight => Mix::SoftLight,
        Blend::HardLight => Mix::HardLight,
        Blend::Difference => Mix::Difference,
        Blend::Exclusion => Mix::Exclusion,
        Blend::Hue => Mix::Hue,
        Blend::Saturation => Mix::Saturation,
        Blend::Color => Mix::Color,
        Blend::Luminosity => Mix::Luminosity,
    };
    BlendMode::new(mix, Compose::SrcOver)
}

/// Whether the path renderer does not have a mode the way Figma mixes it.
pub fn is_missing(mode: Blend) -> bool {
    matches!(mode, Blend::LinearBurn | Blend::SoftLight)
}

/// Whether a mode needs a layer of its own.
pub fn is_plain(mode: Blend) -> bool {
    matches!(mode, Blend::PassThrough | Blend::Normal)
}

fn stops(list: &[Stop], alpha: f32) -> Vec<ColorStop> {
    let mut sorted: Vec<&Stop> = list.iter().collect();
    sorted.sort_by(|a, b| a.at.total_cmp(&b.at));
    sorted
        .iter()
        .map(|s| ColorStop::from((s.at.clamp(0.0, 1.0), color(s.color, alpha))))
        .collect()
}

/// From the paint's own unit square to the layer.
pub fn from_unit(paint: &Paint, size: Size) -> Option<Affine> {
    let inner = paint.transform.affine();
    let usable = inner.determinant().abs() > 1e-9 && inner.is_finite();
    usable.then(|| Affine::scale_non_uniform(size.width, size.height) * inner.inverse())
}

/// Place of the full-size picture of a paint in the layer, for pictures of `iw` by `ih` pixels.
pub fn placement(paint: &Paint, size: Size, [iw, ih]: [f64; 2]) -> Option<Affine> {
    let turned = (paint.rotation / 90.0).round() as i32 % 2 != 0;
    let (rw, rh) = if turned { (ih, iw) } else { (iw, ih) };
    let centered = |scale: f64| {
        Affine::translate((size.width / 2.0, size.height / 2.0))
            * Affine::rotate(f64::from(paint.rotation).to_radians())
            * Affine::scale(scale)
            * Affine::translate((-iw / 2.0, -ih / 2.0))
    };
    Some(match paint.mode {
        ScaleMode::Fill => centered((size.width / rw).max(size.height / rh)),
        ScaleMode::Fit => centered((size.width / rw).min(size.height / rh)),
        ScaleMode::Stretch => from_unit(paint, size)? * Affine::scale_non_uniform(1.0 / iw, 1.0 / ih),
        ScaleMode::Tile => Affine::scale(f64::from(paint.scale).max(1e-3)),
    })
}

pub(super) fn sampler(quality: ImageQuality, alpha: f32) -> ImageSampler {
    ImageSampler { x_extend: Extend::Pad, y_extend: Extend::Pad, quality, alpha }
}

impl Painter<'_> {
    /// Select a paint for shapes of a layer of `size`. `world` is the layer's place on the canvas.
    /// Returns false when the paint draws nothing, and a box when it covers only part of the layer.
    pub(super) fn select(&mut self, paint: &Paint, size: Size, world: Affine) -> Option<Option<Rect>> {
        self.ctx.reset_paint_transform();
        self.ctx.set_blend_mode(blend(if self.solid { Blend::Normal } else { paint.blend }));
        match paint.kind {
            PaintKind::Image if self.solid => return self.picture(&Paint { opacity: 1.0, ..paint.clone() }, size, world),
            PaintKind::Other => return None,
            _ if self.solid => self.ctx.set_paint(color(Rgba::BLACK, 1.0)),
            PaintKind::Solid => self.ctx.set_paint(color(paint.color, paint.opacity)),
            PaintKind::Linear | PaintKind::Radial | PaintKind::Angular => self.gradient(paint, size),
            PaintKind::Diamond => self.diamond(paint, size, world)?,
            PaintKind::Image => return self.picture(paint, size, world),
        }
        Some(None)
    }

    fn gradient(&mut self, paint: &Paint, size: Size) {
        let last = || paint.stops.last().map_or(Rgba::default(), |s| s.color);
        let Some(place) = from_unit(paint, size).filter(|_| paint.stops.len() > 1) else {
            self.ctx.set_paint(color(last(), paint.opacity));
            return;
        };
        let middle = Point::new(0.5, 0.5);
        let gradient = match paint.kind {
            PaintKind::Linear => Gradient::new_linear((0.0, 0.5), (1.0, 0.5)),
            PaintKind::Radial => Gradient::new_radial(middle, 0.5),
            _ => Gradient::new_sweep(middle, 0.0, std::f32::consts::TAU),
        };
        // Transparent stops keep their colour, as in the design tools and in SVG and PDF.
        let gradient = gradient.with_interpolation_alpha_space(InterpolationAlphaSpace::Unpremultiplied);
        self.ctx.set_paint(gradient.with_stops(stops(&paint.stops, paint.opacity).as_slice()));
        self.ctx.set_paint_transform(place);
    }

    /// Diamonds are not a gradient the renderer knows, so the visible part is computed per pixel.
    fn diamond(&mut self, paint: &Paint, size: Size, world: Affine) -> Option<()> {
        let to_unit = (world * from_unit(paint, size)?).inverse();
        let area = world.transform_rect_bbox(Rect::from_origin_size(Point::ZERO, size)).intersect(self.canvas());
        let (x0, y0) = (area.x0.floor(), area.y0.floor());
        let (w, h) = ((area.x1.ceil() - x0) as usize, (area.y1.ceil() - y0) as usize);
        if w == 0 || h == 0 || paint.stops.is_empty() {
            return None;
        }
        let mut list: Vec<&Stop> = paint.stops.iter().collect();
        list.sort_by(|a, b| a.at.total_cmp(&b.at));
        let mut out = pixels::Buffer::new(w, h);
        for (i, px) in out.data.iter_mut().enumerate() {
            let point = Point::new(x0 + (i % w) as f64 + 0.5, y0 + (i / w) as f64 + 0.5);
            let p = to_unit * point;
            let t = (((p.x - 0.5).abs() + (p.y - 0.5).abs()) * 2.0) as f32;
            let [r, g, b, a] = at_stop(&list, t);
            let a = a * paint.opacity * 255.0;
            *px = [r * a, g * a, b * a, a];
        }
        self.image_at(out.into_pixmap(), (x0, y0), world);
        Some(())
    }

    /// Use canvas pixels, already in place, as the paint for a layer.
    pub(super) fn image_at(&mut self, pixmap: Pixmap, at: (f64, f64), world: Affine) {
        let image = Image { image: ImageSource::Pixmap(Arc::new(pixmap)), sampler: sampler(ImageQuality::Low, 1.0) };
        self.ctx.set_paint(image);
        self.ctx.set_paint_transform(world.inverse() * Affine::translate(at));
    }

    /// Place of a picture without transparent parts, where it is drawn once.
    pub(super) fn opaque_picture(&mut self, paint: &Paint, size: Size) -> Option<Rect> {
        let hash = paint.image.as_ref().filter(|_| paint.kind == PaintKind::Image)?;
        let full = self.tools.images.full(self.images, hash, size)?;
        let place = placement(paint, size, full)?;
        // The size that is drawn, so that it is not decoded twice.
        let shown = (self.root.view * place).determinant().abs().sqrt();
        let picture = self.tools.images.get(self.images, hash, size, shown, paint.adjust, false)?;
        let whole = if paint.mode == ScaleMode::Tile { Rect::from_origin_size(Point::ZERO, size) } else { place.transform_rect_bbox(Rect::new(0.0, 0.0, full[0], full[1])) };
        (!picture.pixmap.may_have_transparency()).then_some(whole)
    }

    fn picture(&mut self, paint: &Paint, size: Size, world: Affine) -> Option<Option<Rect>> {
        let hash = paint.image.as_ref()?;
        let [iw, ih] = self.tools.images.full(self.images, hash, size)?;
        let place = placement(paint, size, [iw, ih])?;
        let extend = if paint.mode == ScaleMode::Tile { Extend::Repeat } else { Extend::Pad };
        let shown = (world * place).determinant().abs().sqrt();
        let picture = self.tools.images.get(self.images, hash, size, shown, paint.adjust, self.solid)?;
        let (pw, ph) = (f64::from(picture.pixmap.width()), f64::from(picture.pixmap.height()));
        let sampler = ImageSampler {
            x_extend: extend,
            y_extend: extend,
            quality: ImageQuality::Medium,
            alpha: paint.opacity,
        };
        self.ctx.set_paint(Image { image: ImageSource::Pixmap(picture.pixmap.clone()), sampler });
        self.ctx.set_paint_transform(place * Affine::scale_non_uniform(iw / pw, ih / ph));
        let covers = matches!(paint.mode, ScaleMode::Fill | ScaleMode::Tile);
        Some((!covers).then(|| place.transform_rect_bbox(Rect::new(0.0, 0.0, iw, ih))))
    }
}

/// Colour of sorted stops at `t`, not premultiplied.
pub fn at_stop(stops: &[&Stop], t: f32) -> [f32; 4] {
    let next = stops.partition_point(|s| s.at <= t);
    match (next.checked_sub(1).map(|i| stops[i]), stops.get(next)) {
        (Some(a), Some(b)) => {
            let f = (t - a.at) / (b.at - a.at).max(1e-6);
            std::array::from_fn(|i| a.color.0[i] + (b.color.0[i] - a.color.0[i]) * f)
        }
        (Some(a), None) => a.color.0,
        (None, Some(b)) => b.color.0,
        (None, None) => [0.0; 4],
    }
}
