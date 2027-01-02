//! Carets and selections in a text. Offsets count UTF-16 units, as in a browser.

use super::{Desk, matrix, point};
use crate::{
    api::{Args, edit_text},
    doc::Result,
    id::Id,
    scene::text_limits,
    text::Layout,
};
use serde_json::{Value, json};
use std::sync::Arc;

impl Desk {
    fn lines(&mut self, id: Id) -> Result<Arc<Layout>> {
        let ed = &mut self.session.ed;
        let node = ed.scene.node(&ed.doc, id).ok_or("the text does not exist")?;
        let block = node.text().ok_or("the layer is not a text")?;
        Ok(ed.scene.texts.layout(block, text_limits(&node, block)))
    }

    fn index(args: Args, key: &str) -> Result<u32> {
        Ok(args.count(key)?.unwrap_or(0).min(u32::MAX as usize) as u32)
    }

    /// Where a caret stands and what a selection covers, in the coordinates of the text.
    /// `matrix` leads from there to the page.
    pub(super) fn caret(&mut self, args: Args) -> Result<Value> {
        let id = self.id(args, "id")?;
        let lines = self.lines(id)?;
        let (start, end) = (Self::index(args, "start")?, Self::index(args, "end")?);
        let covered = if end > start { lines.selection(start, end) } else { Vec::new() };
        let caret = if args.flag("atStart")? { start } else { end };
        Ok(json!({"matrix": matrix(self.world(id)), "caret": lines.caret(caret), "boxes": covered, "size": lines.size}))
    }

    /// Type or style inside a gesture, on top of what was typed before.
    pub(super) fn type_text(&mut self, args: Args) -> Result<Value> {
        let id = self.id(args, "id")?;
        let (start, end) = (Self::index(args, "start")?, Self::index(args, "end")?);
        let with = args.maybe_text("text")?;
        let style = args.get("style").map(|_| args.object("style")).transpose()?;
        self.session.extend("set_text", |tx| edit_text(tx, id, start, end, with, style))?;
        Ok(Value::Null)
    }

    /// The caret offset nearest to a point of the page.
    pub(super) fn caret_at(&mut self, args: Args) -> Result<Value> {
        let id = self.id(args, "id")?;
        let world = self.world(id);
        if world.determinant().abs() < 1e-12 {
            return Ok(json!({"index": 0}));
        }
        let at = world.inverse() * point(args, "at")?;
        Ok(json!({"index": self.lines(id)?.index_at(at.x as f32, at.y as f32)}))
    }

    /// Where a caret goes with an arrow key up or down, or to the start or end of its line.
    /// `x` keeps the column while moving over short lines.
    pub(super) fn caret_step(&mut self, args: Args) -> Result<Value> {
        let id = self.id(args, "id")?;
        let lines = self.lines(id)?;
        let from = Self::index(args, "index")?;
        let line = lines.line_of(from);
        let x = args.maybe_number("x")?.unwrap_or(lines.caret(from)[0]);
        let edges = lines.lines.get(line).map_or([0.0; 2], |l| [l.x, l.x + l.width]);
        let index = match args.text("to")? {
            "UP" if line == 0 => 0,
            "UP" => lines.index_on_line(line - 1, x),
            "DOWN" if line + 1 >= lines.lines.len() => lines.lines.last().map_or(0, |l| l.end),
            "DOWN" => lines.index_on_line(line + 1, x),
            "LINE_START" => lines.index_on_line(line, edges[0]),
            "LINE_END" => lines.index_on_line(line, edges[1]),
            other => return Err(format!("to cannot be `{other}`; use UP, DOWN, LINE_START or LINE_END")),
        };
        Ok(json!({"index": index, "x": x}))
    }
}
