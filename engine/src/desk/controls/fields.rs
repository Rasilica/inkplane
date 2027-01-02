//! Text fields of a prototype: what was typed, and where the caret stands.

use super::{change::Change, kind};
use crate::{
    api::Args,
    control,
    desk::play::Player,
    doc::Result,
    id::Id,
    scene::text_limits,
    text::{Layout, edit::units},
};
use kurbo::{Point, Rect};
use serde_json::{Value, json};
use std::sync::Arc;

/// Characters a field takes at most.
const LONGEST: usize = 100_000;

pub struct Field {
    pub text: String,
    start: u32,
    end: u32,
    /// The characters the design shows, and how much one sees through them.
    given: String,
    opacity: f32,
}

impl Player {
    /// The text of a control that shows its value.
    pub(super) fn label_of(&mut self, id: Id, spec: &Value, except: Option<Id>) -> Option<Id> {
        control::label(&self.ed.doc, &mut self.ed.scene, id, spec, except)
    }

    /// The words on an item.
    pub(super) fn words_in(&mut self, id: Id) -> Option<String> {
        let text = control::first_text(&self.ed.doc, &mut self.ed.scene, id, None)?;
        self.node(text)?.text().map(|t| t.characters.to_string())
    }

    pub(super) fn field(&mut self, id: Id, spec: &Value) -> &mut Field {
        if !self.controls.fields.contains_key(&id) {
            let text = self.label_of(id, spec, None).and_then(|text| self.node(text));
            let given = text.as_ref().and_then(|n| n.text().map(|t| t.characters.to_string())).unwrap_or_default();
            // With a placeholder of its own the design shows a value, and else the placeholder.
            let holds = control::holds_value(spec, &given);
            let field = Field { text: if holds { given.clone() } else { String::new() }, start: 0, end: 0, given, opacity: text.map_or(1.0, |n| n.opacity) };
            self.controls.fields.insert(id, field);
        }
        self.controls.fields.get_mut(&id).expect("it was just put there")
    }

    /// Put another text into a field and show it, or the placeholder when it is empty.
    pub(super) fn write_field(&mut self, id: Id, spec: &Value, text: &str) -> Result<()> {
        let is_line = kind(spec) != "TEXT_AREA";
        let text: String = text.chars().filter(|c| !(is_line && matches!(c, '\n' | '\r'))).take(LONGEST).collect();
        let field = self.field(id, spec);
        field.text = text.clone();
        let length = units(&text);
        (field.start, field.end) = (field.start.min(length), field.end.min(length));
        let (given, opacity) = (field.given.clone(), field.opacity);
        let placeholder = spec["placeholder"].as_str();
        let words = match (text.is_empty(), placeholder) {
            (true, Some(placeholder)) => placeholder.to_string(),
            (true, None) => given,
            (false, _) if spec["secret"] == true => "•".repeat(length as usize),
            (false, _) => text.clone(),
        };
        let faded = if text.is_empty() && placeholder.is_some() { opacity * 0.5 } else { opacity };
        let mut changes = self.look(id);
        // Another variant may have another layer for the text, so that is looked up after it.
        if changes.iter().any(|c| matches!(c, Change::Swap(..))) {
            self.at_once(std::mem::take(&mut changes))?;
        }
        if let Some(label) = self.label_of(id, spec, None) {
            changes.extend([Change::Words(label, words), Change::Fade(label, faded)]);
        }
        self.at_once(changes)
    }

    fn lines(&mut self, text: Id) -> Option<Arc<Layout>> {
        let node = self.node(text)?;
        let block = node.text()?;
        Some(self.ed.scene.texts.layout(block, text_limits(&node, block)))
    }

    /// Put the caret where a field was clicked.
    pub(super) fn caret_to(&mut self, id: Id, at: Point) {
        let Some(spec) = self.spec(id) else { return };
        let length = units(&self.field(id, &spec).text);
        let index = self.label_of(id, &spec, None).and_then(|text| {
            let to = self.place_on_screen(text);
            let local = if to.determinant().abs() > 1e-12 { to.inverse() * at } else { Point::ZERO };
            Some(self.lines(text)?.index_at(local.x as f32, local.y as f32))
        });
        let index = index.unwrap_or(length).min(length);
        let field = self.field(id, &spec);
        (field.start, field.end) = (index, index);
    }

    /// Select all of a field that was come to with the keyboard.
    pub(super) fn select_all(&mut self, id: Id, spec: &Value) {
        let field = self.field(id, spec);
        (field.start, field.end) = (0, units(&field.text));
    }

    /// Take what the window typed into the field with the focus.
    pub fn typed(&mut self, args: Args) -> Result<()> {
        let id = self.controls.focus.ok_or("no field has the focus")?;
        let spec = self.spec(id).unwrap_or_default();
        if !self.roles().is_field(id) {
            return Err("no field has the focus".into());
        }
        if let Some(text) = args.maybe_text("text")? {
            self.controls.numbers.remove(&id);
            self.write_field(id, &spec, text)?;
        }
        let field = self.field(id, &spec);
        let length = units(&field.text);
        let place = |key: &str, or: u32| -> Result<u32> { Ok(args.count(key)?.map_or(or, |v| v.min(length as usize) as u32)) };
        (field.start, field.end) = (place("start", field.start)?, place("end", field.end)?);
        Ok(())
    }

    /// Leave a field: a number that is none goes back to the least one.
    pub(super) fn leave_field(&mut self, id: Id, spec: &Value) -> Result<()> {
        if kind(spec) != "NUMBER_FIELD" || self.field(id, spec).text.is_empty() {
            return Ok(());
        }
        let value = self.number(id, spec);
        self.set_number(id, spec, value)
    }

    pub(super) fn field_state(&mut self, id: Id, spec: &Value) -> Value {
        let field = self.field(id, spec);
        let (value, start, end) = (field.text.clone(), field.start, field.end);
        let mut out = json!({"value": value, "start": start, "end": end, "many": kind(spec) == "TEXT_AREA", "secret": spec["secret"] == true});
        if let Some(text) = self.label_of(id, spec, None)
            && let Some(lines) = self.lines(text)
        {
            let to = self.place_on_screen(text);
            let place = |x: f32, y: f32, w: f32, h: f32| {
                let r = to.transform_rect_bbox(Rect::new(x.into(), y.into(), f64::from(x + w), f64::from(y + h)));
                [r.x0, r.y0, r.width(), r.height()]
            };
            let [x, y, height] = lines.caret(end);
            out["caret"] = json!(place(x, y, 0.0, height));
            let covered = if end > start { lines.selection(start, end) } else { Vec::new() };
            out["covered"] = covered.into_iter().map(|[x, y, w, h]| json!(place(x, y, w, h))).collect();
        }
        out
    }
}
