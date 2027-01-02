//! Layers as shapes of plain colors, traced from how they look.

use super::{args::Args, ids, query, session::Session};
use crate::{
    doc::Result,
    edit::shaped,
    export::{self, Options, Scale, raster},
    id::Id,
    node::*,
    render::dimensions,
    vectorize::{self, Shape},
};
use kurbo::{Affine, Rect};
use serde_json::{Value, json};
use std::fmt::Write as _;

/// Longest side of the picture that is traced.
const SIDE: f64 = 1024.0;
/// How much a small layer is enlarged for it at most.
const LARGER: f64 = 4.0;
/// Shapes that one layer may become.
const MOST: usize = 5000;

impl Session {
    pub(super) fn vectorize(&mut self, args: Args) -> Result<Value> {
        let id = query::find(&mut self.ed, args, "id")?;
        let normal = vectorize::Options::default();
        let options = vectorize::Options {
            colors: args.count("colors")?.unwrap_or(normal.colors),
            simplify: args.maybe_number("simplify")?.map_or(normal.simplify, f64::from),
            smooth: args.maybe_number("smooth")?.map_or(normal.smooth, f64::from),
            drop_background: args.flag("dropBackground")?,
        };
        let (shapes, area) = self.traced(id, &options)?;
        if shapes.is_empty() {
            return Err("nothing of this layer can be seen".into());
        }
        if shapes.len() > MOST {
            return Err(format!("this would make {} shapes and {MOST} is the most; use fewer colors or simplify more", shapes.len()));
        }
        let mut out = json!({"shapes": shapes.len()});
        if args.flag("preview")? {
            out["svg"] = picture(&shapes, area).into();
            return Ok(out);
        }
        let keep = args.flag("keep")?;
        let made = self.extend("vectorize", |tx| {
            let old = tx.node(id)?;
            let (parent, index) = (old.parent, tx.doc.children(old.parent).iter().position(|c| *c == id).ok_or("a layer inside an instance cannot be traced; trace the instance")?);
            let into = tx.world(parent).inverse();
            let mut frame = Node {
                parent,
                size: [area.width() as f32, area.height() as f32],
                transform: Matrix::from_affine(into * Affine::translate((area.x0, area.y0))),
                order: tx.doc.order_at(parent, index + 1, None),
                item: old.item.clone(),
                constraints: old.constraints,
                ..Node::new(Kind::Frame, &old.name)
            };
            frame.fills = Paints::default();
            let frame = tx.insert(frame)?;
            for shape in &shapes {
                let [r, g, b, a] = shape.color.map(|c| f32::from(c) / 255.0);
                let fill = Paint::solid(Rgba([r, g, b, a]));
                let part = Node { parent: frame, fills: [fill].into(), ..Node::new(Kind::Vector, "Vector") };
                let part = Node { constraints: [Constraint::Scale; 2], ..shaped(part, &shape.path, false)? };
                tx.insert(part)?;
            }
            if !keep {
                tx.remove(id)?;
            }
            Ok(frame)
        })?;
        self.selection = vec![made];
        out["id"] = ids::show(&self.ed.scene, made).into();
        Ok(out)
    }

    /// Longest side of the largest picture that fills a layer.
    fn picture_side(&mut self, id: Id) -> Option<f64> {
        let node = self.ed.scene.node(&self.ed.doc, id)?;
        let hashes = node.fills.iter().filter(|p| p.visible).filter_map(|p| p.image.as_ref());
        hashes.filter_map(|hash| dimensions(&self.ed.origin.image(hash)?)).map(|[w, h]| f64::from(w.max(h))).reduce(f64::max)
    }

    /// The shapes in units of the page, from the corner of the area they cover.
    fn traced(&mut self, id: Id, options: &vectorize::Options) -> Result<(Vec<Shape>, Rect)> {
        let area = export::area_of(&mut self.ed, &[id], true)?;
        let long = area.width().max(area.height());
        // A picture is traced pixel by pixel, not enlarged.
        let own = self.picture_side(id).map_or(LARGER, |side| side / long);
        let scale = own.min(SIDE / long);
        let drawn = Options { scale: Scale::By(scale), area: Some(area), cropped: true, ..Options::default() };
        let (picture, area) = export::pixels(&mut self.ed, &mut self.renderer, &[id], &drawn)?;
        let (width, height) = (usize::from(picture.width()), usize::from(picture.height()));
        // Colors stay the numbers of the document.
        let pixels = raster::straight(&picture, None, &raster::Space::default());
        let mut shapes = vectorize::trace(&pixels, width, height, options)?;
        let back = Affine::scale_non_uniform(area.width() / width as f64, area.height() / height as f64);
        shapes.iter_mut().for_each(|s| s.path.apply_affine(back));
        Ok((shapes, area))
    }
}

/// The shapes as an SVG, to look at before they are made.
fn picture(shapes: &[Shape], area: Rect) -> String {
    let [w, h] = [area.width(), area.height()];
    let mut out = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}">"#);
    for shape in shapes {
        let [r, g, b, a] = shape.color;
        // Writing to a string cannot fail.
        let _ = write!(out, r##"<path fill="#{r:02x}{g:02x}{b:02x}{a:02x}" d="{}"/>"##, shape.path.to_svg());
    }
    out + "</svg>"
}
