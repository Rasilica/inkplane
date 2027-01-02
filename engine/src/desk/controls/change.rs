//! Changing how controls look, all at once and in motion.

use super::{TURNS, kind};
use crate::{
    api::{Named, edit_text},
    control::{self, Look, Shown},
    desk::{play::Player, tween::Tween},
    doc::Result,
    id::Id,
    node::{Matrix, PropValue, Reaction, Transition},
    text::edit::units,
};
use kurbo::{Affine, Vec2};
use serde_json::Value;

/// One thing that changes in the played document.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Swap(Id, Id),
    Assign(Id, Id, PropValue),
    Show(Id, bool),
    Words(Id, String),
    Fade(Id, f32),
    Place(Id, Matrix),
    Wide(Id, f32),
}

impl Change {
    fn layer(&self) -> Id {
        match self {
            Self::Swap(id, _) | Self::Assign(id, ..) | Self::Show(id, _) | Self::Words(id, _) | Self::Fade(id, _) | Self::Place(id, _) | Self::Wide(id, _) => *id,
        }
    }
}

impl Player {
    /// What has to change for a layer to show its state.
    pub(super) fn look(&mut self, id: Id) -> Vec<Change> {
        let spec = self.spec(id).unwrap_or_default();
        let is = |which: Option<Id>| which == Some(id);
        let filled = self.controls.fields.get(&id).map(|f| !f.text.is_empty());
        let shown = Shown {
            on: filled.or_else(|| self.controls.on.get(&id).copied()),
            hover: is(self.controls.hot),
            pressed: is(self.controls.down) && is(self.controls.hot),
            focus: is(self.controls.focus) && (self.controls.by_keys || filled.is_some()),
        };
        let Some(node) = self.node(id) else { return Vec::new() };
        let mut out = Vec::new();
        // What was drawn as on stays so while the pointer only passes.
        let shown = Shown { on: shown.on.or_else(|| control::shows(&self.ed.doc, &mut self.ed.scene, id, &spec, Look::On)), ..shown };
        if let Some(instance) = node.instance() {
            if shown.on.is_some() && filled.is_none() {
                self.controls.on.entry(id).or_insert(shown.on == Some(true));
            }
            out.extend(control::variant(&self.ed.doc, instance.main, &spec, shown).map(|main| Change::Swap(id, main)));
            out.extend(control::assignments(&self.ed.doc, instance.main, &spec, shown).into_iter().map(|(def, value)| Change::Assign(id, def, value)));
        }
        let Some(on) = shown.on.filter(|_| filled.is_none()) else { return out };
        if control::shows(&self.ed.doc, &mut self.ed.scene, id, &spec, Look::On).is_some() {
            return out;
        }
        // Nothing of its component says so, but a layer may.
        if let Some(mark) = self.part(id, &spec, "mark") {
            out.push(Change::Show(mark, on));
        }
        if kind(&spec) == "SWITCH" {
            out.extend(self.thrown(id, &spec, on));
        }
        out
    }

    /// The thumb of a switch at the end where it belongs.
    fn thrown(&mut self, id: Id, spec: &Value, on: bool) -> Option<Change> {
        let thumb = self.part(id, spec, "thumb")?;
        let track = self.part(id, spec, "track").unwrap_or(id);
        let (area, it) = (self.within_screen(track), self.within_screen(thumb));
        let gap = (it.x0 - area.x0).min(area.x1 - it.x1);
        let to = if on { area.x1 - gap - it.width() } else { area.x0 + gap };
        self.shifted(thumb, to - it.x0)
    }

    /// A layer moved sideways by a distance on the screen.
    fn shifted(&mut self, id: Id, by: f64) -> Option<Change> {
        let node = self.node(id)?;
        let parent = self.ed.scene.parent(&self.ed.doc, id)?;
        let [a, b, c, d, ..] = self.place_on_screen(parent).as_coeffs();
        let linear = Affine::new([a, b, c, d, 0.0, 0.0]);
        if linear.determinant().abs() < 1e-9 {
            return None;
        }
        let by = (linear.inverse() * kurbo::Point::new(by, 0.0)).to_vec2();
        Some(Change::Place(id, Matrix::from_affine(Affine::translate(by) * node.transform.affine())))
    }

    /// Whether the thumb of a switch without variants is at its far end.
    pub(super) fn is_thrown(&mut self, id: Id, spec: &Value) -> bool {
        let Some(thumb) = self.part(id, spec, "thumb").filter(|_| kind(spec) == "SWITCH") else { return false };
        let track = self.part(id, spec, "track").unwrap_or(id);
        self.within_screen(thumb).center().x > self.within_screen(track).center().x
    }

    /// The share of its track a slider is drawn at.
    pub(super) fn drawn_share(&mut self, id: Id, spec: &Value) -> f64 {
        let track = self.part(id, spec, "track").unwrap_or(id);
        let area = self.within_screen(track);
        let end = match (self.part(id, spec, "thumb"), self.part(id, spec, "fill")) {
            (Some(thumb), _) => self.within_screen(thumb).center().x,
            (None, Some(fill)) => self.within_screen(fill).x1,
            (None, None) => area.x0,
        };
        ((end - area.x0) / area.width().max(1e-6)).clamp(0.0, 1.0)
    }

    /// A slider at a share of its track.
    // shortcut: sliders lie flat; one that stands up needs the other axis here and in `slide_to`.
    pub(super) fn slid(&mut self, id: Id, spec: &Value, share: f64, value: f64) -> Vec<Change> {
        let track = self.part(id, spec, "track").unwrap_or(id);
        let area = self.within_screen(track);
        let length = f64::from(self.size(track)[0]);
        let mut out = Vec::new();
        if let Some(fill) = self.part(id, spec, "fill") {
            out.push(Change::Wide(fill, (length * share).max(0.01) as f32));
        }
        if let Some(thumb) = self.part(id, spec, "thumb") {
            let at = self.within_screen(thumb).center().x;
            out.extend(self.shifted(thumb, area.x0 + area.width() * share - at));
        }
        if spec["parts"]["text"].is_string()
            && let Some(text) = self.part(id, spec, "text")
        {
            out.push(Change::Words(text, value.to_string()));
        }
        out
    }

    // ── Applying ─────────────────────────────────────────────────────────

    /// Show the state of layers the pointer or the focus came to or left.
    pub(super) fn refresh(&mut self, which: Vec<Id>) -> Result<()> {
        let mut changes = Vec::new();
        let mut spec = Value::Null;
        for id in which {
            if self.node(id).is_some() {
                spec = self.spec(id).unwrap_or(spec);
                changes.extend(self.look(id));
            }
        }
        self.apply(&spec, changes)
    }

    /// Change the document, moving from the old look to the new as the control says.
    pub(super) fn apply(&mut self, spec: &Value, changes: Vec<Change>) -> Result<()> {
        let duration = spec["duration"].as_f64().unwrap_or(TURNS) as f32;
        let transition = if duration > 0.0 { Transition::SmartAnimate } else { Transition::Instant };
        let easing = Named::read(&spec["easing"], "easing").unwrap_or_default();
        self.show_changes(changes, &Reaction { transition, duration, easing, ..Reaction::default() })
    }

    pub(super) fn at_once(&mut self, changes: Vec<Change>) -> Result<()> {
        self.show_changes(changes, &Reaction::default())
    }

    fn show_changes(&mut self, changes: Vec<Change>, look: &Reaction) -> Result<()> {
        let changes: Vec<Change> = changes.into_iter().filter(|c| self.differs(c)).collect();
        let Some(first) = changes.first().map(Change::layer) else { return Ok(()) };
        let index = self.layer_of(first);
        let before = self.before(look);
        self.change(changes)?;
        self.pose_scrolls();
        let frame = if index == 0 { self.screen } else { self.overlays[index - 1].frame };
        self.tween = before.map(|ed| (index, Tween::new(ed, frame, &mut self.ed, frame)));
        self.told("STATE", look, None);
        self.change["layer"] = index.into();
        Ok(())
    }

    fn differs(&mut self, change: &Change) -> bool {
        let Some(node) = self.node(change.layer()) else { return false };
        match change {
            Change::Swap(_, main) => node.instance().is_some_and(|i| i.main != *main),
            Change::Assign(_, def, value) => {
                let Some(instance) = node.instance() else { return false };
                let set = instance.assignments.iter().find(|a| a.def == *def).map(|a| a.value.clone());
                let default = || control::default_of(&self.ed.doc, instance.main, *def);
                set.or_else(default).as_ref() != Some(value)
            }
            Change::Show(_, on) => node.visible != *on,
            Change::Words(_, words) => node.text().is_some_and(|t| *t.characters != **words),
            Change::Fade(_, opacity) => node.opacity != *opacity,
            Change::Place(_, to) => {
                let (a, b) = (node.transform.affine().translation(), to.affine().translation());
                Vec2::hypot(a - b) > 1e-3
            }
            Change::Wide(_, width) => (node.size[0] - width).abs() > 1e-3,
        }
    }

    /// Change the document without telling the window.
    pub(super) fn change(&mut self, changes: Vec<Change>) -> Result<()> {
        let changes: Vec<Change> = changes.into_iter().filter(|c| self.differs(c)).collect();
        if changes.is_empty() {
            return Ok(());
        }
        self.ed.edit("state", |tx| {
            for change in changes {
                match change {
                    Change::Swap(id, main) => tx.swap(id, main)?,
                    Change::Assign(id, def, value) => tx.assign(id, def, value)?,
                    Change::Show(id, on) => tx.update(id, |n| n.visible = on)?,
                    Change::Words(id, words) => {
                        let length = tx.node(id)?.text().map_or(0, |t| units(&t.characters));
                        edit_text(tx, id, 0, length, Some(&words), None)?;
                    }
                    Change::Fade(id, opacity) => tx.update(id, |n| n.opacity = opacity)?,
                    Change::Place(id, to) => tx.update(id, |n| n.transform = to)?,
                    Change::Wide(id, width) => {
                        let height = tx.node(id)?.size[1];
                        tx.resize(id, [width, height])?;
                    }
                }
            }
            Ok(())
        })?;
        Ok(())
    }
}
