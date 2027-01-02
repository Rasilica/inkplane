//! Commands that show the document as a picture, or take one in.

use super::{args::Args, query, session::Session, value::*};
use crate::{
    doc::Result,
    edit::Editor,
    export::{
        self, File, Format, Options, Scale,
        code::{Code, Flavor, Picture},
    },
    id::Id,
    motion,
    node::{Profile, Rgba},
    recipe::Recipe,
    render::{Pixmap, Renderer},
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use kurbo::Rect;
use serde_json::{Value, json};

/// Longest side of a rendering when none is asked for: enough to read a screen, little to send.
const SIDE: f64 = 1024.0;
/// Difference of a channel, out of 255, below which two pixels count as the same.
const SAME: u8 = 3;
/// Largest side of a picture that can be placed in a document.
const LARGEST: u32 = 16_384;
/// Side of a layer that a picture is made for when none is given.
const MADE: f64 = 512.0;

impl Session {
    /// Write layers as the bytes of a file. Takes the arguments of `export_image`.
    pub fn export(&mut self, params: &Value) -> Result<File> {
        let given = object(params, "the arguments")?;
        let args = Args(given);
        if let Some(library) = args.maybe_text("library")? {
            let mut plain = given.clone();
            plain.remove("library");
            return self.ed.libraries.get(library)?.session.export(&Value::Object(plain));
        }
        let ids = self.shown(args)?;
        let (ed, renderer) = self.view(args.maybe_text("transaction")?)?;
        let format = Format::named(args.maybe_text("format")?.unwrap_or("PNG"))?;
        let sides = ["scale", "width", "height", "maxSize"].map(|key| args.maybe_number(key));
        let scale = match sides {
            [Ok(None), Ok(None), Ok(None), Ok(None)] => Scale::By(1.0),
            [Ok(Some(v)), Ok(None), Ok(None), Ok(None)] => Scale::By(positive(v, "scale")?),
            [Ok(None), Ok(Some(v)), Ok(None), Ok(None)] => Scale::Width(positive(v, "width")?),
            [Ok(None), Ok(None), Ok(Some(v)), Ok(None)] => Scale::Height(positive(v, "height")?),
            [Ok(None), Ok(None), Ok(None), Ok(Some(v))] => Scale::Within(positive(v, "maxSize")?),
            _ => return Err("give one number for scale, width, height or maxSize".into()),
        };
        let quality = args.count("quality")?.unwrap_or(90).clamp(1, 100) as u8;
        let options = Options {
            format,
            scale,
            quality,
            background: background(args)?,
            area: None,
            cropped: args.flag("cropped")?,
            outline_text: args.get("outlineText").map_or(Ok(true), |v| flag(v, "outlineText"))?,
            names: args.flag("names")?,
            animated: args.flag("animated")?,
            profile: args.get("colorProfile").filter(|v| *v != "DOCUMENT").map(|v| Profile::read(v, "colorProfile")).transpose()?,
        };
        let posed = moment(args)?.map_or_else(Vec::new, |time| motion::hold(ed, &ids, time));
        let out = export::export(ed, renderer, &ids, &options);
        motion::release(ed, posed);
        out
    }

    fn shown(&mut self, args: Args) -> Result<Vec<Id>> {
        let page = self.page;
        let (ed, _) = self.view(args.maybe_text("transaction")?)?;
        query::layers(ed, args)?.map_or_else(|| Ok(vec![page]), Ok)
    }

    /// Write web code, including stories. Takes the arguments of `export_code`.
    pub fn code(&mut self, params: &Value) -> Result<Code> {
        let args = Args(object(params, "the arguments")?);
        let format = args.maybe_text("format")?.unwrap_or("HTML").to_ascii_uppercase();
        let ids = self.shown(args)?;
        let (ed, renderer) = self.view(args.maybe_text("transaction")?)?;
        let tailwind = match args.maybe_text("styles")? {
            None | Some("CSS") => false,
            Some("TAILWIND") => true,
            Some(other) => return Err(format!("`{other}` is not a kind of styles; use CSS or TAILWIND")),
        };
        if format == "DESIGN_JSX" {
            let made = crate::jsx::write(ed, &ids)?;
            let text = if args.flag("embed")? { crate::jsx::embed(&ed.origin, &made.text) } else { made.text };
            return Ok(Code { text, pictures: Vec::new(), notes: made.notes });
        }
        let embed = args.flag("embed")?;
        if format == "STORYBOOK" {
            return export::code::stories(ed, renderer, &ids, tailwind, args.get("component"), args.maybe_text("preview")?);
        }
        for name in ["component", "preview"] {
            if args.get(name).is_some() {
                return Err(format!("{name} needs the STORYBOOK format"));
            }
        }
        let flavor = match format.as_str() {
            "HTML" | "HTM" => Flavor::Html,
            "REACT" | "JSX" | "TSX" => Flavor::React,
            "VUE" => Flavor::Vue,
            "CSS" => Flavor::Css,
            other => return Err(format!("`{other}` is not a kind of code; use HTML, REACT, VUE, CSS, STORYBOOK or DESIGN_JSX")),
        };
        export::code::write(ed, renderer, &ids, flavor, embed, tailwind)
    }

    pub(super) fn export_code(&mut self, args: Args) -> Result<Value> {
        let made = self.code(&Value::Object(args.0.clone()))?;
        let scene = &self.ed.scene;
        let picture = |p: &Picture| match p.layer {
            Some(id) => json!({"file": p.file, "layer": super::show(scene, id)}),
            None => json!({"file": p.file, "bytes": p.bytes.len()}),
        };
        let pictures: Vec<Value> = made.pictures.iter().map(picture).collect();
        Ok(json!({"code": made.text, "pictures": pictures, "notes": made.notes}))
    }

    pub(super) fn export_image(&mut self, args: Args) -> Result<Value> {
        let file = self.export(&Value::Object(args.0.clone()))?;
        let [width, height] = file.size;
        let name = file.format.extension();
        Ok(json!({"format": name, "mime": file.format.mime(), "width": width, "height": height, "data": BASE64_STANDARD.encode(file.bytes)}))
    }

    pub(super) fn render_node(&mut self, args: Args) -> Result<Value> {
        let ids = self.shown(args)?;
        let area = args.get("region").map(region).transpose()?;
        let scale = Scale::Within(args.maybe_number("maxSize")?.map_or(Ok(SIDE), |v| positive(v, "maxSize"))?);
        let mut options = Options { scale, area, background: Some(background(args)?.unwrap_or(Rgba::WHITE)), ..Options::default() };
        let compared = args.flag("compare")?;
        let draft = args.maybe_text("transaction")?;
        if compared && draft.is_none() {
            return Err("compare shows a transaction beside the document; give its id".into());
        }
        if compared && options.area.is_none() {
            // Both pictures show the same part of the page.
            let after = export::area_of(self.view(draft)?.0, &ids, false).ok();
            let before = export::area_of(&mut self.ed, &ids, false).ok();
            options.area = after.into_iter().chain(before).reduce(|a, b| a.union(b));
        }
        let (ed, renderer) = self.view(draft)?;
        let posed = moment(args)?.map_or_else(Vec::new, |time| motion::hold(ed, &ids, time));
        let drawn = export::pixels(ed, renderer, &ids, &options);
        motion::release(ed, posed);
        let (after, area) = drawn?;
        let profile = ed.doc.profile();
        let mut out = json!({
            "mime": Format::Png.mime(),
            "width": after.width(),
            "height": after.height(),
            "area": super::show_box(area),
            "scale": round(f64::from(after.width()) / area.width()),
            "data": encoded(&after, profile)?,
        });
        if compared {
            let before = drawn_before(&mut self.ed, &mut self.renderer, &ids, &options, &after)?;
            out["changed"] = difference(&before, &after, area);
            out["before"] = encoded(&before, self.ed.doc.profile())?.into();
        }
        Ok(out)
    }

    pub(super) fn add_image(&mut self, args: Args) -> Result<Value> {
        let bytes = BASE64_STANDARD.decode(args.text("data")?.trim()).map_err(|e| format!("data is not base64: {e}"))?;
        let (hash, [width, height]) = self.take_image(&bytes)?;
        Ok(json!({"image": hash, "width": width, "height": height}))
    }

    /// A picture made from a mesh of colors or from code, which can be changed later.
    pub(super) fn make_picture(&mut self, args: Args) -> Result<Value> {
        let recipe = Recipe::from_json(&Value::Object(args.0.clone()))?;
        let side = |name| args.get(name).map_or(Ok(MADE as f32), |v| number(v, name)).map(|v| f64::from(v.clamp(1.0, 1e5)));
        let is_draft = args.flag("draft")?;
        let png = recipe.picture([side("width")?, side("height")?], is_draft).ok_or("this picture cannot be made")?;
        Ok(json!({"image": self.ed.origin.add_image(&png).to_string()}))
    }

    /// Keep a picture for image fills. Its name is what they refer to it by.
    pub fn take_image(&mut self, bytes: &[u8]) -> Result<(String, [u32; 2])> {
        keep_image(&self.ed.origin, bytes)
    }
}

/// Keep a picture with a document. Gives its name and size.
pub fn keep_image(origin: &crate::fig::Origin, bytes: &[u8]) -> Result<(String, [u32; 2])> {
    let size = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .into_dimensions()
        .map_err(|e| format!("this is not a picture that can be read: {e}"))?;
    if size.0.max(size.1) > LARGEST {
        return Err(format!("a picture can be at most {LARGEST} pixels wide and high"));
    }
    Ok((origin.add_image(bytes).to_string(), [size.0, size.1]))
}

pub(super) fn recipe(ed: &Editor, args: Args) -> Result<Value> {
    let png = ed.origin.image(args.text("image")?).ok_or("there is no such picture")?;
    let recipe = Recipe::of(&png).ok_or("this picture was not made from a mesh or a shader")?;
    let mut out = recipe.to_json();
    if let Recipe::Shader(shader) = &*recipe {
        out["uniforms"] = shader.uniforms().into();
    }
    Ok(out)
}

/// The document's own state of what a draft shows. Layers the draft made do not exist there.
fn drawn_before(ed: &mut Editor, renderer: &mut Renderer, ids: &[Id], options: &Options, like: &Pixmap) -> Result<Pixmap> {
    let known: Vec<Id> = ids.iter().copied().filter(|id| ed.scene.node(&ed.doc, *id).is_some()).collect();
    let (before, _) = export::pixels(ed, renderer, &known, options)?;
    debug_assert_eq!((before.width(), before.height()), (like.width(), like.height()));
    Ok(before)
}

/// In sRGB, which whoever looks at it will expect.
fn encoded(pixmap: &Pixmap, profile: Profile) -> Result<String> {
    let space = export::raster::Space::between(profile, Profile::Srgb);
    export::raster::png(pixmap, None, &space).map(|png| BASE64_STANDARD.encode(png)).ok_or_else(|| "the picture could not be encoded".into())
}

fn difference(before: &Pixmap, after: &Pixmap, area: Rect) -> Value {
    let width = usize::from(after.width());
    let mut found: Option<Rect> = None;
    let mut count = 0_usize;
    for (at, (a, b)) in before.data().iter().zip(after.data()).enumerate() {
        let far = [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)].iter().any(|(a, b)| a.abs_diff(*b) > SAME);
        if far {
            count += 1;
            let pixel = Rect::from_origin_size(((at % width) as f64, (at / width) as f64), (1.0, 1.0));
            found = Some(found.map_or(pixel, |f| f.union(pixel)));
        }
    }
    let scale = area.width() / width as f64;
    let on_page = found.map(|f| f.scale_from_origin(scale) + area.origin().to_vec2());
    json!({"share": round(count as f64 / after.data().len().max(1) as f64), "box": on_page.map(super::show_box)})
}

fn round(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

fn positive(value: f32, what: &str) -> Result<f64> {
    if value > 0.0 { Ok(value.into()) } else { Err(format!("{what} has to be above 0")) }
}

/// The second of its motion that is wanted.
fn moment(args: Args) -> Result<Option<f64>> {
    match args.maybe_number("time")? {
        Some(time) if !(0.0..=motion::LONGEST as f32).contains(&time) => Err(format!("time has to be seconds from 0 to {}", motion::LONGEST)),
        time => Ok(time.map(f64::from)),
    }
}

fn background(args: Args) -> Result<Option<Rgba>> {
    args.get("background").map(|v| color(v, "background")).transpose()
}

fn region(value: &Value) -> Result<Rect> {
    match value.as_array().map(Vec::as_slice) {
        Some([x, y, w, h]) => {
            let [x, y, w, h] = [x, y, w, h].map(|v| number(v, "region").map(f64::from));
            let area = Rect::from_origin_size((x?, y?), (w?, h?));
            if area.width() > 0.0 && area.height() > 0.0 { Ok(area) } else { Err("region has to have a width and height above 0".into()) }
        }
        _ => Err("region has to be [x, y, width, height] on the page".into()),
    }
}
