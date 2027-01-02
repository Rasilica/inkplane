//! Fills, lines, effects and the pictures they use.

use super::{draw::Deck, xml};
use crate::{
    node::{Cap, Effect, EffectKind, Join, Node, Paint, PaintKind, ScaleMode, Shape},
    render,
};
use kurbo::{Affine, Point, Rect, Size, Vec2};
use sha1::{Digest, Sha1};

/// Side in pixels of a gradient DrawingML does not know.
const SAMPLED: u32 = 512;

impl Deck<'_> {
    /// The fill element of a paint over a box of `size` layer units, `unit` EMU each.
    /// None when DrawingML has no fill that looks the same.
    pub(super) fn fill(&mut self, paint: &Paint, alpha: f32, size: Size, unit: f64) -> Option<String> {
        let alpha = alpha * paint.opacity;
        match paint.kind {
            PaintKind::Solid => {
                self.used.color(xml::hex(paint.color, self.profile));
                Some(format!("<a:solidFill>{}</a:solidFill>", xml::color(paint.color, alpha, self.profile)))
            }
            PaintKind::Linear | PaintKind::Radial => self.gradient(paint, alpha, size),
            PaintKind::Image if paint.adjust.is_none() => self.blip(paint, alpha, size, unit),
            _ => None,
        }
    }

    fn gradient(&mut self, paint: &Paint, alpha: f32, size: Size) -> Option<String> {
        let place = render::from_unit(paint, size)?;
        let from = place * Point::new(0.0, 0.5);
        let to = place * Point::new(1.0, 0.5);
        // Lines of one color run along the unit y axis, which need not be square to the way.
        let [_, _, c, d, ..] = place.as_coeffs();
        let mut across = Vec2::new(d, -c);
        if across.dot(to - from) < 0.0 {
            across = -across;
        }
        let mut stops: Vec<_> = paint.stops.iter().map(|s| (f64::from(s.at), s.color)).collect();
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        let shade = if paint.kind == PaintKind::Radial {
            let middle = place * Point::new(0.5, 0.5);
            let radii = [(to - from).hypot(), (place * Point::new(0.5, 1.0) - place * Point::new(0.5, 0.0)).hypot()];
            let centered = (middle - size.to_rect().center()).hypot() < 0.5;
            // path="circle" reaches the corners of the box, so the stops are drawn inwards.
            let corner = size.width.hypot(size.height) / 2.0;
            if !centered || (radii[0] - radii[1]).abs() > 0.5 || corner <= 0.0 {
                return None;
            }
            let share = radii[0] / 2.0 / corner;
            if share > 1.001 {
                return None;
            }
            stops.iter_mut().for_each(|s| s.0 *= share);
            r#"<a:path path="circle"><a:fillToRect l="50000" t="50000" r="50000" b="50000"/></a:path>"#.to_string()
        } else {
            let length = across.hypot();
            if length <= 0.0 {
                return None;
            }
            let way = across / length;
            // DrawingML runs from corner to corner of the box along the angle.
            let span = size.width * way.x.abs() + size.height * way.y.abs();
            let start = size.to_rect().center() - way * (span / 2.0);
            let reach = [from, to].map(|p| (p - start).dot(way) / span.max(1e-9));
            stops.iter_mut().for_each(|s| s.0 = reach[0] + (reach[1] - reach[0]) * s.0);
            format!(r#"<a:lin ang="{}" scaled="0"/>"#, xml::angle(way.y.atan2(way.x).to_degrees()))
        };
        let stops = within_line(&stops)?;
        let list: String = stops
            .iter()
            .map(|(at, c)| format!(r#"<a:gs pos="{}">{}</a:gs>"#, (at * 100_000.0).round() as u32, xml::color(*c, alpha, self.profile)))
            .collect();
        Some(format!(r#"<a:gradFill rotWithShape="1"><a:gsLst>{list}</a:gsLst>{shade}</a:gradFill>"#))
    }

    fn blip(&mut self, paint: &Paint, alpha: f32, size: Size, unit: f64) -> Option<String> {
        let hash = paint.image.as_ref()?;
        let [w, h] = self.renderer.full_size(&*self.images, hash, size)?;
        let bytes = self.images.image(hash)?;
        let place = render::placement(paint, size, [w, h])?;
        let [a, b, c, d, ..] = place.as_coeffs();
        if b.abs() > 1e-6 || c.abs() > 1e-6 || a <= 0.0 || d <= 0.0 {
            return None;
        }
        let rid = self.picture_rel(&bytes)?;
        let how = if paint.mode == ScaleMode::Tile {
            // PowerPoint takes a picture without a density as 96 pixels for each inch.
            let scale = (a * unit / 9525.0 * 100_000.0).round() as i64;
            format!(r#"<a:tile tx="0" ty="0" sx="{scale}" sy="{scale}" flip="none" algn="tl"/>"#)
        } else {
            let shown: Rect = place.inverse().transform_rect_bbox(size.to_rect());
            let part = |v: f64| (v * 100_000.0).round() as i64;
            let src = format!(
                r#"<a:srcRect l="{}" t="{}" r="{}" b="{}"/>"#,
                part(shown.x0 / w),
                part(shown.y0 / h),
                part(1.0 - shown.x1 / w),
                part(1.0 - shown.y1 / h)
            );
            src + "<a:stretch><a:fillRect/></a:stretch>"
        };
        Some(picture_fill(&rid, alpha, &how))
    }

    /// The picture of a gradient around a point or in a diamond, and of other odd ones.
    pub(super) fn sampled(&mut self, paint: &Paint, alpha: f32, size: Size) -> Option<String> {
        if matches!(paint.kind, PaintKind::Image | PaintKind::Other | PaintKind::Solid) {
            return None;
        }
        let to_unit = render::from_unit(paint, size)?.inverse() * Affine::scale_non_uniform(size.width, size.height);
        let mut stops: Vec<_> = paint.stops.iter().collect();
        stops.sort_by(|a, b| a.at.total_cmp(&b.at));
        let profile = self.profile;
        let pixels = image::RgbaImage::from_fn(SAMPLED, SAMPLED, |x, y| {
            let at = Point::new((f64::from(x) + 0.5) / f64::from(SAMPLED), (f64::from(y) + 0.5) / f64::from(SAMPLED));
            let p = to_unit * at - Vec2::new(0.5, 0.5);
            let t = match paint.kind {
                PaintKind::Diamond => (p.x.abs() + p.y.abs()) * 2.0,
                PaintKind::Angular => p.y.atan2(p.x).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU,
                PaintKind::Radial => p.x.hypot(p.y) * 2.0,
                _ => p.x + 0.5,
            };
            let rgba = crate::node::Rgba(render::at_stop(&stops, t as f32));
            let rgba = crate::color::within(rgba, profile, Default::default());
            image::Rgba(rgba.0.map(|v| (v * 255.0).round() as u8))
        });
        let bytes = crate::export::raster::encode_png(&pixels, &Default::default())?;
        let rid = self.picture_rel(&bytes)?;
        Some(picture_fill(&rid, alpha * paint.opacity, "<a:stretch><a:fillRect/></a:stretch>"))
    }

    /// PNG and JPEG stay as they are, others become PNG. The same picture is stored once.
    pub(super) fn picture_rel(&mut self, bytes: &[u8]) -> Option<String> {
        let (kind, data) = if bytes.starts_with(b"\x89PNG") {
            ("png", bytes.to_vec())
        } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            ("jpeg", bytes.to_vec())
        } else {
            let pixels = image::load_from_memory(bytes).ok()?.into_rgba8();
            ("png", crate::export::raster::encode_png(&pixels, &Default::default())?)
        };
        let hash: [u8; 20] = Sha1::digest(&data).into();
        let at = match self.media.iter().position(|m| m.hash == hash) {
            Some(at) => at,
            None => {
                self.media.push(super::package::Media { hash, kind, data });
                self.media.len() - 1
            }
        };
        Some(self.rel("image", format!("../media/image{}.{}", at + 1, kind), false))
    }

    /// The first drop shadow and the first inner shadow; PowerPoint holds one of each, and of
    /// several drop shadows the widest is the one kept.
    pub(super) fn effects(&self, node: &Node, alpha: f32, unit: f64) -> String {
        let of = |kind| node.effects.iter().filter(move |e: &&Effect| e.visible && e.kind == kind);
        let shadow = |tag: &str, e: &Effect, more: &str| {
            let (x, y) = (f64::from(e.offset[0]), f64::from(e.offset[1]));
            format!(
                r#"<a:{tag} blurRad="{}" dist="{}" dir="{}"{more}>{}</a:{tag}>"#,
                xml::emu(f64::from(e.radius) * unit),
                xml::emu(x.hypot(y) * unit),
                xml::angle(y.atan2(x).to_degrees()),
                xml::color(e.color, alpha, self.profile)
            )
        };
        let mut out = String::new();
        if let Some(e) = of(EffectKind::InnerShadow).next() {
            out += &shadow("innerShdw", e, "");
        }
        if let Some(e) = of(EffectKind::DropShadow).max_by(|a, b| a.radius.total_cmp(&b.radius)) {
            out += &shadow("outerShdw", e, r#" algn="ctr" rotWithShape="0""#);
        }
        if out.is_empty() { out } else { format!("<a:effectLst>{out}</a:effectLst>") }
    }
}

/// Stops inside 0 to 100 percent with the colors the ends would have there.
fn within_line(stops: &[(f64, crate::node::Rgba)]) -> Option<Vec<(f64, crate::node::Rgba)>> {
    let at = |t: f64| {
        let next = stops.partition_point(|s| s.0 <= t);
        match (next.checked_sub(1).map(|i| stops[i]), stops.get(next)) {
            (Some(a), Some(b)) => {
                let f = ((t - a.0) / (b.0 - a.0).max(1e-9)) as f32;
                crate::node::Rgba(std::array::from_fn(|i| a.1.0[i] + (b.1.0[i] - a.1.0[i]) * f))
            }
            (Some(a), None) => a.1,
            (None, Some(b)) => b.1,
            (None, None) => Default::default(),
        }
    };
    if stops.is_empty() {
        return None;
    }
    let mut out = vec![(0.0, at(0.0))];
    out.extend(stops.iter().filter(|s| s.0 > 0.0 && s.0 < 1.0).copied());
    out.push((1.0, at(1.0)));
    Some(out)
}

fn picture_fill(rid: &str, alpha: f32, how: &str) -> String {
    let fade = if alpha < 1.0 { format!(r#"<a:alphaModFix amt="{}"/>"#, (alpha.max(0.0) * 100_000.0) as u32) } else { String::new() };
    format!(r#"<a:blipFill rotWithShape="1"><a:blip r:embed="{rid}">{fade}</a:blip>{how}</a:blipFill>"#)
}

fn head(cap: Cap) -> Option<&'static str> {
    match cap {
        Cap::LineArrow => Some("arrow"),
        Cap::TriangleArrow | Cap::Triangle => Some("triangle"),
        Cap::Diamond => Some("diamond"),
        Cap::Circle => Some("oval"),
        _ => None,
    }
}

/// Caps at the start and the end of a line.
pub(super) fn ends(node: &Node, styles: [u32; 2]) -> [Cap; 2] {
    styles.map(|id| {
        let own = match &node.shape {
            Shape::Vector(network) => network.styles.iter().find(|s| s.id == id).and_then(|s| s.cap),
            _ => None,
        };
        own.unwrap_or(node.stroke.cap)
    })
}

/// A centered stroke as `a:ln` around `fill`.
pub(super) fn line(node: &Node, fill: &str, caps: [Cap; 2], unit: f64) -> String {
    let stroke = &*node.stroke;
    let weight = f64::from(stroke.weight);
    let cap = match caps[0] {
        Cap::Round => "rnd",
        Cap::Square => "sq",
        _ => "flat",
    };
    let mut dash = String::new();
    for pair in stroke.dash.chunks(2).filter(|_| weight > 0.0) {
        let part = |v: f32| (f64::from(v) / weight * 100_000.0).round() as i64;
        let gap = pair.get(1).copied().unwrap_or(pair[0]);
        dash += &format!(r#"<a:ds d="{}" sp="{}"/>"#, part(pair[0]), part(gap));
    }
    if !dash.is_empty() {
        dash = format!("<a:custDash>{dash}</a:custDash>");
    }
    let join = match stroke.join {
        Join::Round => "<a:round/>".to_string(),
        Join::Bevel => "<a:bevel/>".to_string(),
        Join::Miter => format!(r#"<a:miter lim="{}"/>"#, (f64::from(stroke.miter).max(1.0) * 100_000.0) as i64),
    };
    let arrow = |tag, cap| head(cap).map_or(String::new(), |kind| format!(r#"<a:{tag} type="{kind}" w="lg" len="lg"/>"#));
    format!(
        r#"<a:ln w="{}" cap="{cap}">{fill}{dash}{join}{}{}</a:ln>"#,
        xml::emu(weight * unit).clamp(0, 20_116_800),
        arrow("headEnd", caps[0]),
        arrow("tailEnd", caps[1])
    )
}
