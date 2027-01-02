//! Writing a drawing as SVG.

use super::list::*;
use crate::{
    color::{css_p3, is_common, within},
    node::{Blend, Profile, Rgba},
    scene::as_rect,
    text::outline_run,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use kurbo::{Affine, BezPath, PathEl, Point, Rect};
use rustc_hash::FxHashMap;
use std::fmt::Write as _;

pub struct Options {
    /// Letters as paths, which look the same without the fonts.
    pub outline_text: bool,
    /// Layer names as ids.
    pub names: bool,
    /// Start of every id, so several drawings can be on one page.
    pub prefix: String,
    /// What the numbers of the colors mean.
    pub profile: Profile,
}

pub fn write(items: &[Item], area: Rect, options: Options) -> String {
    let mut w = Writer { options, body: String::new(), defs: String::new(), made: 0, pictures: FxHashMap::default() };
    w.items(items, Affine::translate(-area.origin().to_vec2()));
    let (width, height) = (num(area.width()), num(area.height()));
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" fill=\"none\">\n"
    );
    out.push_str(&w.body);
    if !w.defs.is_empty() {
        let _ = write!(out, "<defs>\n{}</defs>\n", w.defs);
    }
    out.push_str("</svg>\n");
    out
}

struct Writer {
    options: Options,
    body: String,
    defs: String,
    made: u32,
    /// Pictures written so far, by the address of their bytes.
    pictures: FxHashMap<usize, String>,
}

/// At most four decimals, without the zeros at the end.
pub(super) fn num(v: f64) -> String {
    let v = (v * 1e4).round() / 1e4;
    if v == 0.0 || !v.is_finite() { "0".into() } else { v.to_string() }
}

pub(super) fn path_data(path: &BezPath) -> String {
    let mut out = String::new();
    let mut put = |letter: char, points: &[Point]| {
        out.push(letter);
        for (i, p) in points.iter().enumerate() {
            let _ = write!(out, "{}{} {}", if i > 0 { " " } else { "" }, num(p.x), num(p.y));
        }
    };
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => put('M', &[p]),
            PathEl::LineTo(p) => put('L', &[p]),
            PathEl::QuadTo(a, p) => put('Q', &[a, p]),
            PathEl::CurveTo(a, b, p) => put('C', &[a, b, p]),
            PathEl::ClosePath => put('Z', &[]),
        }
    }
    out
}

pub(super) fn matrix(m: Affine) -> String {
    let [a, b, c, d, e, f] = m.as_coeffs();
    // Scales of large pictures are small, so they need more digits than places.
    let part = |v: f64| num_fine(v);
    format!("matrix({} {} {} {} {} {})", part(a), part(b), part(c), part(d), num(e), num(f))
}

pub(super) fn num_fine(v: f64) -> String {
    let v = (v * 1e8).round() / 1e8;
    if v == 0.0 || !v.is_finite() { "0".into() } else { v.to_string() }
}

/// A color every program knows, the nearest one when sRGB lacks it.
fn hex(c: Rgba, profile: Profile) -> String {
    let [r, g, b, _] = within(c, profile, Profile::Srgb).0.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// An opacity attribute, or nothing when it is full.
pub(super) fn alpha(name: &str, value: f32) -> String {
    if value >= 1.0 { String::new() } else { format!(" {name}=\"{}\"", num(value.max(0.0).into())) }
}

pub fn mode(blend: Blend) -> Option<&'static str> {
    Some(match blend {
        Blend::PassThrough | Blend::Normal => return None,
        // The nearest mode a browser has.
        Blend::LinearBurn | Blend::Multiply => "multiply",
        Blend::LinearDodge => "plus-lighter",
        Blend::Darken => "darken",
        Blend::ColorBurn => "color-burn",
        Blend::Lighten => "lighten",
        Blend::Screen => "screen",
        Blend::ColorDodge => "color-dodge",
        Blend::Overlay => "overlay",
        Blend::SoftLight => "soft-light",
        Blend::HardLight => "hard-light",
        Blend::Difference => "difference",
        Blend::Exclusion => "exclusion",
        Blend::Hue => "hue",
        Blend::Saturation => "saturation",
        Blend::Color => "color",
        Blend::Luminosity => "luminosity",
    })
}

/// The color itself for browsers, where sRGB lacks it.
fn wide(property: &str, c: Rgba, profile: Profile) -> String {
    if !profile.is_wide() || is_common(c) { String::new() } else { format!("{property}:{}", css_p3(Rgba([c.0[0], c.0[1], c.0[2], 1.0]), 1.0)) }
}

pub(super) fn blending(blend: Blend) -> String {
    mode(blend).map_or(String::new(), |m| format!("mix-blend-mode:{m}"))
}

pub(super) fn style(parts: &[&str]) -> String {
    let list: Vec<&str> = parts.iter().copied().filter(|p| !p.is_empty()).collect();
    if list.is_empty() { String::new() } else { format!(" style=\"{}\"", list.join(";")) }
}

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // XML has no way to write these at all.
            c if c.is_control() && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

pub fn mime(bytes: &[u8]) -> &'static str {
    match bytes {
        [0xFF, 0xD8, ..] => "image/jpeg",
        [b'G', b'I', b'F', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', ..] => "image/webp",
        _ => "image/png",
    }
}

fn scale_of(m: Affine) -> f64 {
    m.determinant().abs().sqrt()
}

impl Writer {
    fn id(&mut self) -> String {
        self.made += 1;
        format!("{}{}", self.options.prefix, self.made)
    }

    fn items(&mut self, items: &[Item], at: Affine) {
        for item in items {
            match item {
                Item::Group(group) => self.group(group, at),
                Item::Fill(fill) => self.fill(fill, at),
                Item::Letters(letters) => self.letters(letters, at),
                Item::Picture(picture) => {
                    let id = self.picture(picture);
                    let place = matrix(at * picture.place);
                    let _ = writeln!(
                        self.body,
                        "<use href=\"#{id}\" transform=\"{place}\"{}/>",
                        alpha("opacity", picture.opacity)
                    );
                }
            }
        }
    }

    /// Write into the definitions instead of the drawing.
    fn aside(&mut self, write: impl FnOnce(&mut Self)) -> String {
        let body = std::mem::take(&mut self.body);
        write(self);
        std::mem::replace(&mut self.body, body)
    }

    fn picture(&mut self, picture: &Picture) -> String {
        let key = picture.bytes.as_ptr() as usize;
        if let Some(id) = self.pictures.get(&key) {
            return id.clone();
        }
        let id = self.id();
        let [w, h] = picture.size;
        let _ = writeln!(
            self.defs,
            "<image id=\"{id}\" width=\"{w}\" height=\"{h}\" preserveAspectRatio=\"none\" href=\"data:{};base64,{}\"/>",
            mime(&picture.bytes),
            STANDARD.encode(&picture.bytes)
        );
        self.pictures.insert(key, id.clone());
        id
    }

    fn group(&mut self, group: &Group, at: Affine) {
        let at = at * group.place;
        let name = group.name.as_ref().filter(|_| self.options.names).map(|n| format!(" id=\"{}\"", escape(n)));
        if group.is_plain() && name.is_none() {
            return self.items(&group.items, at);
        }
        // One shape carries the look of its group itself.
        let mut open = 0;
        let mut look = name.unwrap_or_default();
        look += &alpha("opacity", group.opacity);
        look += &style(&[&blending(group.blend)]);
        if let Some((items, luminance)) = &group.mask {
            let id = self.id();
            let inner = self.aside(|w| w.items(items, at));
            let kind = if *luminance { "luminance" } else { "alpha" };
            let _ = write!(
                self.defs,
                "<mask id=\"{id}\" style=\"mask-type:{kind}\" maskUnits=\"userSpaceOnUse\" x=\"-1e5\" y=\"-1e5\" width=\"2e5\" height=\"2e5\">\n{inner}</mask>\n"
            );
            let _ = write!(look, " mask=\"url(#{id})\"");
        }
        if group.blur > 0.0 || !group.shadows.is_empty() {
            let id = self.filter(group, at);
            let _ = write!(look, " filter=\"url(#{id})\"");
        }
        if !look.is_empty() {
            let _ = writeln!(self.body, "<g{look}>");
            open += 1;
        }
        for (path, even_odd) in &group.clips {
            let id = self.id();
            let rule = if *even_odd { " clip-rule=\"evenodd\"" } else { "" };
            let shape = shape(&(at * path.clone()));
            let _ = writeln!(self.defs, "<clipPath id=\"{id}\"><{shape}{rule}/></clipPath>");
            let _ = writeln!(self.body, "<g clip-path=\"url(#{id})\">");
            open += 1;
        }
        self.items(&group.items, at);
        for _ in 0..open {
            self.body.push_str("</g>\n");
        }
    }

    fn filter(&mut self, group: &Group, at: Affine) -> String {
        let profile = self.options.profile;
        let id = self.id();
        let scale = scale_of(at);
        let far = group.shadows.iter().map(|s| s.deviation * 3.0 + f64::from(s.offset[0].hypot(s.offset[1])));
        let room = far.fold(group.blur * 3.0, f64::max) * scale + 1.0;
        let area = reach(&group.items, at).unwrap_or(Rect::ZERO).inflate(room, room).expand();
        let _ = writeln!(
            self.defs,
            "<filter id=\"{id}\" filterUnits=\"userSpaceOnUse\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" color-interpolation-filters=\"sRGB\">",
            area.x0,
            area.y0,
            area.width(),
            area.height()
        );
        if !group.shadows.is_empty() {
            // Transparent content casts a whole shadow.
            self.defs.push_str("<feColorMatrix in=\"SourceAlpha\" values=\"0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 127 0\" result=\"form\"/>\n");
        }
        for (i, shadow) in group.shadows.iter().enumerate() {
            let [a, b, c, d, ..] = at.as_coeffs();
            let (x, y) = (f64::from(shadow.offset[0]), f64::from(shadow.offset[1]));
            let _ = writeln!(
                self.defs,
                "<feGaussianBlur in=\"form\" stdDeviation=\"{}\"/><feOffset dx=\"{}\" dy=\"{}\" result=\"o{i}\"/><feFlood flood-color=\"{}\"{}{}/><feComposite in2=\"o{i}\" operator=\"in\"{}/>{}",
                num(shadow.deviation * scale),
                num(a * x + c * y),
                num(b * x + d * y),
                hex(shadow.color, profile),
                alpha("flood-opacity", shadow.color.0[3]),
                style(&[&wide("flood-color", shadow.color, profile)]),
                if shadow.behind { format!(" result=\"s{i}\"") } else { String::new() },
                if shadow.behind { String::new() } else { format!("<feComposite in2=\"form\" operator=\"out\" result=\"s{i}\"/>") },
            );
        }
        if !group.shadows.is_empty() {
            self.defs.push_str("<feMerge>");
            for i in 0..group.shadows.len() {
                let _ = write!(self.defs, "<feMergeNode in=\"s{i}\"/>");
            }
            self.defs.push_str("<feMergeNode in=\"SourceGraphic\"/></feMerge>\n");
        }
        if group.blur > 0.0 {
            let _ = writeln!(self.defs, "<feGaussianBlur stdDeviation=\"{}\"/>", num(group.blur * scale));
        }
        self.defs.push_str("</filter>\n");
        id
    }

    /// Value of a `fill` with its opacity, and what its style says beyond that.
    fn ink(&mut self, ink: &Ink, at: Affine) -> (String, String) {
        let profile = self.options.profile;
        let plain = match ink {
            Ink::Solid(color) => {
                let known = format!("fill=\"{}\"{}", hex(*color, profile), alpha("fill-opacity", color.0[3]));
                return (known, wide("fill", *color, profile));
            }
            Ink::Gradient { radial, stops, place } => {
                let id = self.id();
                let place = matrix(at * *place);
                let (tag, line) = if *radial {
                    ("radialGradient", "cx=\"0.5\" cy=\"0.5\" r=\"0.5\"")
                } else {
                    ("linearGradient", "x1=\"0\" y1=\"0.5\" x2=\"1\" y2=\"0.5\"")
                };
                let _ = write!(
                    self.defs,
                    "<{tag} id=\"{id}\" gradientUnits=\"userSpaceOnUse\" {line} gradientTransform=\"{place}\">"
                );
                for (offset, color) in stops {
                    let _ = write!(
                        self.defs,
                        "<stop offset=\"{}\" stop-color=\"{}\"{}{}/>",
                        num((*offset).into()),
                        hex(*color, profile),
                        alpha("stop-opacity", color.0[3]),
                        style(&[&wide("stop-color", *color, profile)])
                    );
                }
                let _ = writeln!(self.defs, "</{tag}>");
                format!("fill=\"url(#{id})\"")
            }
            Ink::Tiles(picture) => {
                let image = self.picture(picture);
                let id = self.id();
                let [w, h] = picture.size;
                let _ = writeln!(
                    self.defs,
                    "<pattern id=\"{id}\" patternUnits=\"userSpaceOnUse\" width=\"{w}\" height=\"{h}\" patternTransform=\"{}\"><use href=\"#{image}\"/></pattern>",
                    matrix(at * picture.place)
                );
                format!("fill=\"url(#{id})\"{}", alpha("fill-opacity", picture.opacity))
            }
        };
        (plain, String::new())
    }

    fn fill(&mut self, fill: &Fill, at: Affine) {
        let path = at * fill.path.clone();
        if path.elements().is_empty() {
            return;
        }
        let (ink, css) = self.ink(&fill.ink, at);
        let rule = if fill.even_odd { " fill-rule=\"evenodd\"" } else { "" };
        let _ = writeln!(self.body, "<{} {ink}{rule}{}/>", shape(&path), style(&[&css, &blending(fill.blend)]));
    }

    fn letters(&mut self, letters: &Letters, at: Affine) {
        let run = &letters.runs()[0];
        let (ink, css) = self.ink(&letters.ink, at);
        let blend = blending(letters.blend);
        if self.options.outline_text {
            let path: BezPath = letters.runs().iter().flat_map(|r| outline_run(&letters.text, r)).collect();
            let path = at * path;
            if path.elements().is_empty() {
                return;
            }
            // A font without a bold face is drawn with a line around its letters.
            let bold = if run.embolden {
                let width = num(f64::from(run.size) / 24.0 * scale_of(at));
                format!(" {} stroke-width=\"{width}\"", ink.replacen("fill", "stroke", 2))
            } else {
                String::new()
            };
            let line = if run.embolden { css.replace("fill", "stroke") } else { String::new() };
            let look = style(&[&css, &line, &blend]);
            let _ = writeln!(self.body, "<path d=\"{}\" {ink}{bold}{look}/>", path_data(&path));
            return;
        }
        let end = letters.runs().last().map_or(0, |r| r.glyphs.end);
        let list = &letters.text.glyphs[run.glyphs.start as usize..end as usize];
        let Some(first) = list.first() else { return };
        let units: Vec<u16> = letters.characters.encode_utf16().collect();
        let mut text = String::new();
        let mut places: Vec<String> = Vec::new();
        let mut last = None;
        for glyph in list {
            let Some(cluster) = letters.text.clusters.get(glyph.cluster as usize) else {
                text.push(if text.is_empty() { '•' } else { '…' });
                places.push(num(glyph.x.into()));
                continue;
            };
            if last == Some(glyph.cluster) {
                continue;
            }
            last = Some(glyph.cluster);
            let part = String::from_utf16_lossy(units.get(cluster.start as usize..cluster.end as usize).unwrap_or(&[]));
            // Each character of the element takes one place; the ones after the first stay beside it.
            places.push(num(cluster.x.into()));
            places.extend(part.encode_utf16().skip(1).map(|_| num(f64::from(cluster.x + cluster.advance))));
            text.push_str(&part);
        }
        let slant = if letters.italic || run.skew.is_some() { " font-style=\"italic\"" } else { "" };
        let _ = writeln!(
            self.body,
            "<text transform=\"{}\" y=\"{}\" x=\"{}\" font-family=\"{}\" font-size=\"{}\" font-weight=\"{}\"{slant} {ink}{} xml:space=\"preserve\">{}</text>",
            matrix(at),
            num(first.y.into()),
            places.join(" "),
            escape(&letters.family),
            num(run.size.into()),
            letters.weight,
            style(&[&css, &blend]),
            escape(&text)
        );
    }
}

/// A rectangle when it is one, otherwise a path.
pub(super) fn shape(path: &BezPath) -> String {
    match as_rect(path) {
        Some(r) => {
            let place = if r.x0 == 0.0 && r.y0 == 0.0 { String::new() } else { format!(" x=\"{}\" y=\"{}\"", num(r.x0), num(r.y0)) };
            format!("rect{place} width=\"{}\" height=\"{}\"", num(r.width()), num(r.height()))
        }
        None => format!("path d=\"{}\"", path_data(path)),
    }
}
