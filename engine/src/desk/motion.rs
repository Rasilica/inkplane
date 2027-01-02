//! Frames that move: one moment of a frame on the canvas while its timeline is open, edits that
//! become keyframes of that moment, and motion in a running prototype.

use super::{Desk, play::Player};
use crate::{
    api::Args,
    doc::Result,
    id::Id,
    motion::{Reel, frame_of, record, set_tracks, tracks_of},
};
use serde_json::{Value, json};

/// Questions about what is seen, which are answered as the frame stands at its moment. Everything
/// else works on the document as it is.
const VIEWS: &[&str] = &[
    "state", "damage", "page_box", "siblings", "labels", "layout_grids", "links", "boxes", "rows", "fold", "reveal", "pick", "marquee", "select", "caret", "caret_at", "caret_step", "motion_show", "set_selection",
];
/// Edits that change how a layer looks and nothing about what there is.
const RECORDED: &[&str] = &["drag_end", "gesture_end", "update_node", "move_node", "align", "distribute", "rotate"];

/// The frame whose timeline is open.
pub(super) struct Stage {
    reel: Reel,
    time: f64,
    /// Of the document when the reel was read.
    version: u64,
    /// Whether edits become keyframes.
    records: bool,
    /// Steps in the history that are looked at already.
    depth: usize,
}

impl Desk {
    pub(super) fn sees_moment(&self, name: &str) -> bool {
        self.stage.is_none() || VIEWS.contains(&name) || name.starts_with("play")
    }

    /// Work on the document as it is, and go back to the moment that is shown.
    pub fn as_drawn<T>(&mut self, name: &str, work: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let Some(mut stage) = self.stage.take() else { return work(self) };
        let version = self.session.ed.doc.version();
        self.spoil(&stage);
        self.lift(&stage);
        let out = work(self);
        let depth = self.session.ed.doc.undo_depth();
        if stage.records && !self.session.is_in_gesture() && depth > stage.depth && RECORDED.contains(&name) {
            self.keep_moment(&stage, stage.depth)?;
        }
        if !self.session.is_in_gesture() {
            stage.depth = self.session.ed.doc.undo_depth();
        }
        // Opening another document closes the timeline.
        if self.session.ed.doc.get(stage.reel.root).is_none() || self.stage.is_some() {
            return out;
        }
        let now = self.session.ed.doc.version();
        if now != stage.version {
            stage.reel = Reel::of(&mut self.session.ed, stage.reel.root);
            stage.time = stage.time.min(stage.reel.duration);
            stage.version = now;
        }
        stage.reel.pose(&mut self.session.ed, stage.time);
        if name == "drag" {
            self.drag_from_seen();
        }
        if now == version {
            self.session.ed.scene.unspoil();
        } else {
            self.spoil(&stage);
        }
        self.stage = Some(stage);
        out
    }

    fn lift(&mut self, stage: &Stage) {
        let ed = &mut self.session.ed;
        for (id, _) in &stage.reel.layers {
            ed.scene.pose(&ed.doc, *id, None);
        }
    }

    /// Everything the frame shows now has to be drawn again.
    fn spoil(&mut self, stage: &Stage) {
        let ed = &mut self.session.ed;
        ed.scene.spoil(&ed.doc, stage.reel.root);
    }

    /// Show a frame as it is at `time`, or every frame as it is.
    pub(super) fn motion_show(&mut self, args: Args) -> Result<Value> {
        let frame = match args.maybe_text("id")? {
            None => None,
            Some(_) => {
                let id = self.id(args, "id")?;
                let ed = &mut self.session.ed;
                Some(frame_of(&ed.doc, &mut ed.scene, id).filter(|id| !id.is_virtual()).ok_or("the layer is in no frame")?)
            }
        };
        let old = self.stage.take();
        // What an unfinished gesture began is still to be recorded.
        let depth = old.as_ref().filter(|_| self.session.is_in_gesture()).map_or_else(|| self.session.ed.doc.undo_depth(), |s| s.depth);
        if let Some(stage) = &old {
            self.spoil(stage);
            self.lift(stage);
        }
        let Some(frame) = frame else { return Ok(Value::Null) };
        let ed = &mut self.session.ed;
        let version = ed.doc.version();
        let reel = match old {
            Some(old) if old.reel.root == frame && old.version == version => old.reel,
            _ => Reel::of(ed, frame),
        };
        let time = args.maybe_number("time")?.map_or(0.0, f64::from).clamp(0.0, reel.duration);
        let stage = Stage { time, version, records: args.flag("record")?, depth, reel };
        self.spoil(&stage);
        stage.reel.pose(&mut self.session.ed, time);
        self.spoil(&stage);
        self.stage = Some(stage);
        Ok(json!({"id": frame.to_string(), "time": time}))
    }

    /// Turn the steps after `depth` into keyframes.
    fn keep_moment(&mut self, stage: &Stage, depth: usize) -> Result<()> {
        let ed = &mut self.session.ed;
        ed.doc.squash(depth);
        let changes = ed.doc.last_step().map(|s| s.changes.clone()).unwrap_or_default();
        let mut found = Vec::new();
        for change in changes {
            let (Some(before), Some(after)) = (change.before, change.after) else { continue };
            if frame_of(&ed.doc, &mut ed.scene, change.id) != Some(stage.reel.root) {
                continue;
            }
            if let Some(mut new) = record(&before, &after, &tracks_of(&after), stage.time, change.id == stage.reel.root) {
                set_tracks(&mut new.node, &new.tracks)?;
                found.push(new.node);
            }
        }
        if found.is_empty() {
            return Ok(());
        }
        ed.edit("Keyframe", |tx| found.into_iter().try_for_each(|node| tx.replace(node)))?;
        ed.doc.squash(depth);
        Ok(())
    }
}

impl Player {
    /// What moves in a frame that is shown.
    fn reel(&mut self, frame: Id) -> &Reel {
        let version = self.ed.doc.version();
        if self.reels.get(&frame).is_none_or(|(at, _)| *at != version) {
            let reel = Reel::of(&mut self.ed, frame);
            self.reels.insert(frame, (version, reel));
        }
        &self.reels[&frame].1
    }

    fn frames(&self) -> Vec<Id> {
        std::iter::once(self.screen).chain(self.overlays.iter().map(|o| o.frame)).collect()
    }

    /// The shown frames that move, by their place among the layers.
    pub(super) fn motions(&mut self) -> Value {
        let mut out = Vec::new();
        for (layer, frame) in self.frames().into_iter().enumerate() {
            let reel = self.reel(frame);
            if !reel.is_still() {
                out.push(json!({"layer": layer, "duration": reel.duration, "loop": reel.is_looping, "autoplay": reel.starts_alone}));
            }
        }
        out.into()
    }

    /// Put a frame where it is `seconds` after it began to move. Returns whether it does.
    pub(super) fn tick(&mut self, frame: Id, seconds: Option<f64>) -> bool {
        let old = self.clock.get(&frame).copied();
        match seconds.filter(|_| !self.reel(frame).is_still()) {
            Some(time) => _ = self.clock.insert(frame, time),
            None => _ = self.clock.remove(&frame),
        }
        self.clock.get(&frame).copied() != old
    }

    /// Pose what moves in the shown frames, over what is posed already.
    pub(super) fn pose_motions(&mut self) {
        for frame in self.frames() {
            if let Some(seconds) = self.clock.get(&frame).copied() {
                let reel = self.reel(frame).clone();
                reel.pose(&mut self.ed, reel.moment(seconds));
            }
        }
    }
}
