//! Scripts run on a copy of the document in an engine of their own. The document lends the copy
//! ids, and takes what the script changed as one step.

use super::{Desk, matrix};
use crate::{
    api::{Args, show_box, type_name},
    doc::Result,
    node::Kind,
    sync::{Apart, bring_in},
};
use serde_json::{Value, json};

impl Desk {
    /// `lend` and `take` are steps of the document, `begin` and `changes` of its copy.
    pub fn script_step(&mut self, step: &str, data: &[u8]) -> Result<Vec<u8>> {
        let ed = &mut self.session.ed;
        match step {
            "lend" => {
                ed.doc.check_open()?;
                serde_json::to_vec(&ed.doc.lend_ids()).map_err(|e| e.to_string())
            }
            "begin" => {
                let lent = serde_json::from_slice(data).map_err(|e| e.to_string())?;
                self.apart = Some(Apart::new(ed, lent));
                Ok(Vec::new())
            }
            "changes" => self.apart.as_ref().ok_or("no script was begun")?.changes(ed),
            "take" => {
                let cut = data.iter().position(|b| *b == b'\n').ok_or("the changes have no name")?;
                let label = std::str::from_utf8(&data[..cut]).map_err(|e| e.to_string())?;
                let count = bring_in(ed, label, &data[cut + 1..])?;
                self.session.settle();
                Ok(json!({"changed": count}).to_string().into_bytes())
            }
            other => Err(format!("there is no step `{other}`")),
        }
    }

    /// Id, kind, name and visibility of the layers right inside one, from back to front.
    pub(super) fn inside(&mut self, args: Args) -> Result<Value> {
        let id = self.id(args, "id")?;
        let ed = &mut self.session.ed;
        let all: Vec<_> = ed.scene.children(&ed.doc, id).into_iter().filter_map(|id| Some((id, ed.scene.node(&ed.doc, id)?))).collect();
        Ok(all.iter().filter(|(_, n)| !crate::api::internal(n)).map(|(id, n)| json!([self.show(*id), type_name(n), &*n.name, n.visible])).collect())
    }

    /// Where a layer is: on its page, in the frame around it past groups, and the box it fills
    /// there with what is drawn outside of it.
    pub(super) fn placed(&mut self, args: Args) -> Result<Value> {
        let id = self.id(args, "id")?;
        let world = self.world(id);
        let ed = &mut self.session.ed;
        let mut around = ed.scene.parent(&ed.doc, id);
        while let Some(parent) = around {
            if !ed.scene.node(&ed.doc, parent).is_some_and(|n| matches!(n.kind, Kind::Group | Kind::Boolean)) {
                break;
            }
            around = ed.scene.parent(&ed.doc, parent);
        }
        let frame = around.map(|parent| ed.scene.world(&ed.doc, parent)).unwrap_or_default();
        let ink = ed.scene.extent(&ed.doc, id).ink;
        Ok(json!({
            "world": matrix(world),
            "local": matrix(frame.inverse() * world),
            "box": show_box(ed.scene.bounds(&ed.doc, id)),
            "ink": (ink.area() > 0.0).then(|| show_box(world.transform_rect_bbox(ink))),
        }))
    }

    /// The styles of every font, or of one family.
    pub(super) fn font_styles(&mut self, args: Args) -> Result<Value> {
        let fonts = &mut self.session.ed.scene.texts.fonts;
        let families = args.maybe_text("family")?.map_or_else(|| fonts.families(), |name| vec![name.to_owned()]);
        Ok(families.into_iter().map(|family| json!({"styles": fonts.styles(&family), "family": family})).collect())
    }
}
