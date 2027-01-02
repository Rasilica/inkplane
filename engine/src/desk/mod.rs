//! What an editor window needs besides the commands: the visible rows of the layer tree, what
//! is under the pointer, drags with snapping, and carets in texts.

mod board;
mod controls;
mod drag;
mod motion;
mod paint;
mod place;
mod play;
mod present;
mod rows;
mod script;
mod share;
mod tween;
mod view;
mod words;

use crate::{
    api::{
        Args, Session,
        catalog::{ENTRIES, Entry, TOOLS},
        find, list, number, object, show,
    },
    doc::Result,
    id::Id,
    text::Fonts,
};
use drag::{Drag, Mode};
pub use share::Sent;
use kurbo::{Affine, Point, Rect};
use rustc_hash::FxHashSet;
use serde_json::{Value, json};
use std::io::Read as _;

/// Every command, for a language model that works in the window.
fn commands() -> Value {
    let describe = |entry: &Entry| {
        let mut schema = entry.schema();
        if let Some(properties) = schema["properties"].as_object_mut() {
            properties.shift_remove("transaction");
        }
        json!({"name": entry.name, "role": format!("{:?}", entry.role), "about": entry.about, "schema": schema, "isTool": TOOLS.contains(&entry.name)})
    };
    ENTRIES.iter().filter(|e| !matches!(e.name, "begin_transaction" | "validate_changes" | "rollback_transaction")).map(describe).collect()
}

pub struct Desk {
    pub session: Session,
    /// Layers whose children are listed.
    open: FxHashSet<Id>,
    rows: rows::Rows,
    drag: Option<Drag>,
    player: Option<play::Player>,
    share: share::Share,
    /// The frame whose timeline is open.
    stage: Option<motion::Stage>,
    /// What this document was when it began as a copy for a script.
    apart: Option<crate::sync::Apart>,
}

impl Desk {
    pub fn new(session: Session) -> Self {
        Self { session, open: FxHashSet::default(), rows: rows::Rows::default(), drag: None, player: None, share: share::Share::default(), stage: None, apart: None }
    }

    /// Answer a question of the window, or run a command.
    pub fn ask(&mut self, name: &str, params: &Value) -> Result<Value> {
        if self.sees_moment(name) { self.answer(name, params) } else { self.as_drawn(name, |desk| desk.answer(name, params)) }
    }

    fn answer(&mut self, name: &str, params: &Value) -> Result<Value> {
        let empty = crate::api::Object::new();
        let args = Args(if params.is_null() { &empty } else { object(params, "the arguments")? });
        match name {
            "state" => Ok(self.state()),
            "commands" => Ok(commands()),
            "damage" => Ok(self.damage()),
            "page_box" => Ok(self.page_box()),
            "siblings" => self.siblings(args),
            "inside" => self.inside(args),
            "placed" => self.placed(args),
            "font_styles" => self.font_styles(args),
            "labels" => Ok(self.labels()),
            "layout_grids" => Ok(self.layout_grids()),
            "links" => Ok(self.links()),
            "boxes" => self.boxes(args),
            "rows" => self.list(args),
            "fold" => self.fold(args),
            "reveal" => self.reveal(args),
            "pick" => self.pick(args),
            "join_at" => self.join_at(args),
            "write_on" => self.write_on(args),
            "marquee" => self.marquee(args),
            "select" => self.select(args),
            "caret" => self.caret(args),
            "caret_at" => self.caret_at(args),
            "caret_step" => self.caret_step(args),
            "drag" => self.drag_start(args),
            "drag_to" => self.drag_to(args),
            "drag_end" => self.drag_end(args),
            "gesture" => {
                self.session.begin_gesture();
                Ok(Value::Null)
            }
            "gesture_end" => {
                self.session.end_gesture(args.flag("keep")?);
                Ok(Value::Null)
            }
            "motion_show" => self.motion_show(args),
            "type_text" => self.type_text(args),
            "draw_path" => self.draw_path(args),
            "place_nodes" => self.place_nodes(args),
            "drop_nodes" => self.drop_nodes(args),
            "play" => self.play(args),
            "play_stop" => {
                self.player = None;
                Ok(Value::Null)
            }
            name if name.starts_with("play_") => self.play_step(name, args),
            command => self.session.call(command, params),
        }
    }

    /// Fonts that became available after the document was opened.
    pub fn add_font(&mut self, data: Vec<u8>) -> Result<()> {
        let data = unpacked(data)?;
        let ed = &mut self.session.ed;
        ed.libraries.add_font(&data);
        ed.scene.texts.fonts.add(data);
        ed.scene.texts.clear();
        ed.scene.recompute(&ed.doc);
        Ok(())
    }

    /// Come after the document `before`: take over the open libraries and the fonts added since,
    /// and count versions on from its own, so nobody takes one document for the other.
    pub fn follow(&mut self, before: &mut Desk) {
        let (ed, old) = (&mut self.session.ed, &mut before.session.ed);
        ed.libraries = std::mem::take(&mut old.libraries);
        ed.doc.follow(&old.doc);
        if ed.scene.texts.fonts.revision != old.scene.texts.fonts.revision {
            ed.scene.texts.fonts = old.scene.texts.fonts.fork();
            ed.scene.texts.clear();
            ed.scene.recompute(&ed.doc);
        }
    }

    /// Whether something shown has a character that no font has.
    pub fn lacks_letters(&self) -> bool {
        self.session.ed.scene.texts.lacks
    }

    /// The fonts in use, for the next document.
    pub fn fonts(&self) -> Fonts {
        self.session.ed.scene.texts.fonts.fork()
    }

    fn id(&mut self, args: Args, key: &str) -> Result<Id> {
        let ed = &mut self.session.ed;
        find(&ed.doc, &mut ed.scene, args.text(key)?)
    }

    fn ids(&mut self, args: Args, key: &str) -> Result<Vec<Id>> {
        let ed = &mut self.session.ed;
        list(args.need(key), key)?.iter().map(|v| find(&ed.doc, &mut ed.scene, v.as_str().ok_or("an id has to be text")?)).collect()
    }

    fn show(&self, id: Id) -> String {
        show(&self.session.ed.scene, id)
    }

    fn world(&mut self, id: Id) -> Affine {
        let ed = &mut self.session.ed;
        ed.scene.world(&ed.doc, id)
    }
}

/// Largest font taken in.
const MAX_FONT: u64 = 128 << 20;

/// A font as it is, or unpacked from gzip.
fn unpacked(data: Vec<u8>) -> Result<Vec<u8>> {
    if !data.starts_with(&[0x1f, 0x8b]) {
        return Ok(data);
    }
    // Gzip ISIZE is only a hint. Bound it and leave room for the EOF probe.
    let hint = data.last_chunk::<4>().map_or(0, |n| u32::from_le_bytes(*n) as usize);
    let mut out = Vec::with_capacity(hint.min(16 << 20).min(data.len().saturating_mul(8)) + 1);
    let mut reader = flate2::read::GzDecoder::new(&data[..]).take(MAX_FONT + 1);
    reader.read_to_end(&mut out).map_err(|_| "the font is damaged")?;
    if out.len() as u64 > MAX_FONT { Err("the font is too large".into()) } else { Ok(out) }
}

fn point(args: Args, key: &str) -> Result<Point> {
    let [x, y] = numbers(args, key)?;
    Ok(Point::new(x, y))
}

/// A box given as [x, y, width, height].
fn area(args: Args, key: &str) -> Result<Rect> {
    let [x, y, w, h] = numbers(args, key)?;
    Ok(Rect::new(x, y, x + w, y + h).abs())
}

fn numbers<const N: usize>(args: Args, key: &str) -> Result<[f64; N]> {
    let given = list(args.need(key), key)?;
    let all = given.iter().map(|v| number(v, key).map(f64::from)).collect::<Result<Vec<_>>>()?;
    all.try_into().map_err(|_| format!("{key} has to be a list of {N} numbers"))
}

fn matrix(affine: Affine) -> Value {
    json!(affine.as_coeffs())
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_board;
#[cfg(test)]
mod tests_motion;
#[cfg(test)]
mod tests_play;
#[cfg(test)]
mod tests_script;
#[cfg(test)]
mod tests_share;
