//! From layers to the shape tree of a slide, in slide coordinates (EMU).

use super::{
    geometry::{Frame, preset},
    package::{Media, Rel},
    parts::{TREE_HEAD, Used},
    xml::{self, escape},
};
use crate::{
    doc::Document,
    edit::Editor,
    export::{bounds, raster},
    geometry as outlines,
    id::Id,
    node::*,
    render::{Images, Renderer, Shot, cast, shown},
    scene::Scene,
};
use kurbo::{Affine, Rect, Size};
use std::sync::Arc;

pub(super) const PIXEL: f64 = 9525.0;
const SIDE: [f64; 2] = [914_400.0, 51_206_400.0];
const MAX_SHAPES: u32 = 20_000;
pub(super) const MAX_DEPTH: u32 = 64;
const MAX_PICTURE: f64 = 4096.0;
const DETAIL: f64 = 2.0;

pub struct Deck<'a> {
    pub(super) doc: &'a Document,
    pub(super) scene: &'a mut Scene,
    pub(super) images: Arc<dyn Images>,
    pub(super) renderer: &'a mut Renderer,
    pub(super) profile: Profile,
    pub(super) media: Vec<Media>,
    pub(super) used: Used,
    pub(super) rels: Vec<Rel>,
    /// Width and height of every slide.
    pub(super) size: [i64; 2],
    shapes: u32,
    /// From the frame of the slide in hand to the slide, and back to its page.
    place: Affine,
    frame: Affine,
}

/// What a layer inherits from the layers around it.
#[derive(Clone, Copy)]
pub struct Around {
    /// From the parent to the slide.
    pub world: Affine,
    pub alpha: f32,
    pub clip: Option<Rect>,
    pub depth: u32,
}

impl<'a> Deck<'a> {
    pub fn new(ed: &'a mut Editor, renderer: &'a mut Renderer, first: Id) -> Result<Self, String> {
        let images: Arc<dyn Images> = ed.origin.clone();
        let node = ed.scene.node(&ed.doc, first).ok_or("a slide names a layer that does not exist")?;
        let side = node.size.map(|v| (f64::from(v).max(1.0)) * PIXEL);
        let grow = (SIDE[0] / side[0].min(side[1])).max(1.0).min(SIDE[1] / side[0].max(side[1]));
        let size = side.map(|v| (v * grow).clamp(SIDE[0], SIDE[1]).round() as i64);
        let profile = ed.doc.profile();
        Ok(Self {
            doc: &ed.doc,
            scene: &mut ed.scene,
            images,
            renderer,
            profile,
            media: Vec::new(),
            used: Used::default(),
            rels: Vec::new(),
            size,
            shapes: 0,
            place: Affine::IDENTITY,
            frame: Affine::IDENTITY,
        })
    }

    /// The `p:cSld` of one frame and what it refers to.
    pub fn slide(&mut self, id: Id) -> Result<(String, Vec<Rel>), String> {
        let node = self.scene.node(self.doc, id).ok_or("a slide names a layer that does not exist")?;
        let size = outlines::size(&node);
        let slide = self.size.map(|v| v as f64);
        let fit = (slide[0] / size.width.max(1.0)).min(slide[1] / size.height.max(1.0));
        let offset = ((slide[0] - size.width * fit) / 2.0, (slide[1] - size.height * fit) / 2.0);
        self.place = Affine::translate(offset) * Affine::scale(fit);
        self.frame = self.scene.world(self.doc, id);
        self.rels = Vec::new();
        self.shapes = 1;
        let (background, body) = self.sheet(id, &node, size, fit)?;
        let tree = format!(
            r#"<p:spTree>{TREE_HEAD}{body}</p:spTree>"#
        );
        let name = escape(&node.name);
        Ok((format!(r#"<p:cSld name="{name}">{background}{tree}</p:cSld>"#), std::mem::take(&mut self.rels)))
    }

    /// The background of the slide and the shapes on it.
    fn sheet(&mut self, id: Id, node: &Arc<Node>, size: Size, fit: f64) -> Result<(String, String), String> {
        let area = self.place.transform_rect_bbox(size.to_rect());
        let around = Around { world: self.place, alpha: node.opacity, clip: node.clips.then_some(area), depth: 0 };
        if self.odd_inside(id, node) {
            let outside = Around { world: self.place * node.transform.affine().inverse(), alpha: 1.0, clip: Some(area), depth: 0 };
            return Ok((String::new(), self.picture(id, node, outside)?));
        }
        let fills: Vec<&Paint> = shown(&node.fills).collect();
        let simple = fills.len() == 1
            && fills[0].kind != PaintKind::Image
            && matches!(fills[0].blend, Blend::Normal)
            && node.corners == [0.0; 4];
        let background = simple.then(|| self.fill(fills[0], node.opacity, size, fit)).flatten();
        let mut body = String::new();
        if background.is_none() && !fills.is_empty() {
            body = self.own(id, &Arc::new(without_strokes(node)), self.place, node.opacity, None)?;
        }
        let stroke = match shown(&node.strokes).next() {
            Some(_) => self.own(id, &Arc::new(only_strokes(node)), self.place, node.opacity, None)?,
            None => String::new(),
        };
        let under = cast::strokes_first(node);
        if under {
            body += &stroke;
        }
        body += &self.inside(id, node, around)?;
        if !under {
            body += &stroke;
        }
        let background = background.map_or(String::new(), |fill| format!("<p:bg><p:bgPr>{fill}<a:effectLst/></p:bgPr></p:bg>"));
        Ok((background, body))
    }

    pub(super) fn rel(&mut self, kind: &'static str, target: String, external: bool) -> String {
        let at = match self.rels.iter().position(|r| r.kind == kind && r.target == target) {
            Some(at) => at,
            None => {
                self.rels.push(Rel { kind, target, external });
                self.rels.len() - 1
            }
        };
        // The first relationship of a slide is its layout.
        format!("rId{}", at + 2)
    }

    fn number(&mut self) -> Result<u32, String> {
        self.shapes += 1;
        if self.shapes > MAX_SHAPES {
            return Err(format!("a slide can have at most {MAX_SHAPES} shapes"));
        }
        Ok(self.shapes)
    }

    /// The layers inside, from back to front.
    fn inside(&mut self, id: Id, node: &Node, around: Around) -> Result<String, String> {
        if node.kind == Kind::Boolean {
            return Ok(String::new());
        }
        let mut list = self.scene.children(self.doc, id);
        if node.stack.as_ref().is_some_and(|s| s.reverse_z) {
            list.reverse();
        }
        let mut out = String::new();
        for child in list {
            out += &self.layer(child, around)?;
        }
        Ok(out)
    }

    fn layer(&mut self, id: Id, around: Around) -> Result<String, String> {
        let Some(node) = self.scene.node(self.doc, id) else { return Ok(String::new()) };
        if !node.visible || node.opacity <= 0.0 || matches!(node.kind, Kind::Slice | Kind::Variable | Kind::VariableSet) {
            return Ok(String::new());
        }
        // A mask that holds all it masks changes nothing; its siblings were judged by the parent.
        if node.mask.is_some() {
            return Ok(String::new());
        }
        let world = around.world * node.transform.affine();
        if self.needs_picture(id, &node, world, &around) {
            return self.picture(id, &node, around);
        }
        let alpha = around.alpha * node.opacity;
        let holds = !self.scene.children(self.doc, id).is_empty() && node.kind != Kind::Boolean;
        let size = outlines::size(&node);
        let area = world.transform_rect_bbox(size.to_rect());
        let clip = match (node.clips, around.clip) {
            (true, Some(outer)) => Some(outer.intersect(area)),
            (true, None) => Some(area),
            (false, outer) => outer,
        };
        // A clipping frame draws its stroke over what it holds.
        let over = holds && !cast::strokes_first(&node) && node.kind != Kind::Group && shown(&node.strokes).next().is_some();
        let mut out = if node.kind == Kind::Group {
            String::new()
        } else if node.kind == Kind::Text {
            self.text(&node, world, alpha)?
        } else if over {
            self.own(id, &Arc::new(without_strokes(&node)), world, alpha, around.clip)?
        } else {
            self.own(id, &node, world, alpha, around.clip)?
        };
        if !holds {
            return Ok(out);
        }
        out += &self.inside(id, &node, Around { world, alpha, clip, depth: around.depth + 1 })?;
        if over {
            out += &self.own(id, &Arc::new(only_strokes(&node)), world, alpha, around.clip)?;
        }
        self.group(&node.name, out)
    }

    fn group(&mut self, name: &str, body: String) -> Result<String, String> {
        if body.is_empty() {
            return Ok(body);
        }
        let number = self.number()?;
        Ok(format!(
            r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="{number}" name="{}"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{body}</p:grpSp>"#,
            escape(name)
        ))
    }

    /// A layer that only pixels can show, at 2 pixels for each unit.
    pub(super) fn picture(&mut self, id: Id, node: &Node, around: Around) -> Result<String, String> {
        let Some(ink) = bounds(self.doc, self.scene, id) else { return Ok(String::new()) };
        let local = self.place.inverse() * around.world * node.transform.affine();
        let mut area = local.transform_rect_bbox(ink);
        if let Some(clip) = around.clip {
            area = area.intersect(self.place.inverse().transform_rect_bbox(clip));
        }
        let longest = area.width().max(area.height());
        let detail = DETAIL.min(MAX_PICTURE / longest.max(1.0));
        let (w, h) = ((area.width() * detail).ceil(), (area.height() * detail).ceil());
        if !(w >= 1.0 && h >= 1.0) || self.frame.determinant().abs() < 1e-9 {
            return Ok(String::new());
        }
        let view = Affine::scale(detail) * Affine::translate(-area.origin().to_vec2()) * self.frame.inverse();
        let shot = Shot { view, width: w as u16, height: h as u16, background: None };
        let pixmap = self.renderer.render(self.doc, self.scene, &*self.images, &[id], shot);
        let space = raster::Space::between(self.profile, Profile::default());
        let bytes = raster::png(&pixmap, None, &space).ok_or("a picture could not be encoded")?;
        let rid = self.picture_rel(&bytes).ok_or("a picture could not be encoded")?;
        let area = Rect::from_origin_size(area.origin(), (w / detail, h / detail));
        let frame = Frame::upright(self.place.transform_rect_bbox(area));
        let alpha = if around.alpha < 1.0 {
            format!(r#"<a:alphaModFix amt="{}"/>"#, (around.alpha * 100_000.0) as u32)
        } else {
            String::new()
        };
        let fill = format!(r#"<p:blipFill><a:blip r:embed="{rid}">{alpha}</a:blip><a:stretch><a:fillRect/></a:stretch></p:blipFill>"#);
        self.pic(node, &fill, &(frame.xfrm("a:xfrm") + &preset("rect", None)))
    }

    fn pic(&mut self, node: &Node, fill: &str, look: &str) -> Result<String, String> {
        let number = self.number()?;
        let about = node.extra.component.as_ref().map_or("", |c| &c.description);
        let descr = if about.is_empty() { String::new() } else { format!(r#" descr="{}""#, escape(about)) };
        Ok(format!(
            r#"<p:pic><p:nvPicPr><p:cNvPr id="{number}" name="{}"{descr}/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>{fill}<p:spPr>{look}</p:spPr></p:pic>"#,
            escape(&node.name)
        ))
    }

    pub(super) fn sp(&mut self, name: &str, look: &str) -> Result<String, String> {
        let number = self.number()?;
        Ok(format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{number}" name="{}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{look}</p:spPr></p:sp>"#,
            escape(name)
        ))
    }

    pub(super) fn text_shape(&mut self, name: &str, frame: &Frame, body: &str) -> Result<String, String> {
        let number = self.number()?;
        Ok(format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{number}" name="{}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr>{}{}<a:noFill/></p:spPr>{body}</p:sp>"#,
            escape(name),
            frame.xfrm("a:xfrm"),
            preset("rect", None)
        ))
    }

    pub(super) fn layout_of(&mut self, node: &Node, block: &Arc<TextBlock>) -> Arc<crate::text::Layout> {
        self.scene.texts.layout(block, crate::scene::text_limits(node, block))
    }

    pub(super) fn link(&mut self, url: &str) -> String {
        let id = self.rel("hyperlink", xml::escape(url), true);
        format!(r#"<a:hlinkClick r:id="{id}"/>"#)
    }

    pub(super) fn box_of(size: Size, world: Affine) -> Frame {
        Frame::new(world, size)
    }
}

fn without_strokes(node: &Node) -> Node {
    Node { strokes: Default::default(), ..node.clone() }
}

fn only_strokes(node: &Node) -> Node {
    Node { fills: Default::default(), effects: Default::default(), ..node.clone() }
}
