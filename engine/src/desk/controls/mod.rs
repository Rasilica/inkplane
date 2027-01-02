//! Controls that work while a prototype plays: switches turn, fields take text, menus open.
//! What a layer is comes from its `behaviour`; how it looks from its variants and parts.

mod change;
mod fields;
mod keys;
mod roles;

use super::play::Player;
use crate::{
    control::{self, Look},
    doc::Result,
    id::Id,
    node::{OverlayPlace, Reaction},
};
use change::Change;
use fields::Field;
use kurbo::Point;
use roles::{Role, Roles};
use rustc_hash::FxHashMap;
use serde_json::{Value, json};
use std::rc::Rc;

/// Seconds a control takes to change its look when it does not say.
#[cfg(test)]
mod tests;

/// Seconds a control takes to change its look when it does not say.
const TURNS: f64 = 0.15;

/// Content shown over the design by a control.
struct Open {
    owner: Id,
    /// The frame opened for it, when the content is not a layer of the control.
    frame: Option<Id>,
}

#[derive(Default)]
pub(super) struct Controls {
    on: FxHashMap<Id, bool>,
    numbers: FxHashMap<Id, f64>,
    fields: FxHashMap<Id, Field>,
    /// The layers under the pointer, pressed, and with the focus.
    hot: Option<Id>,
    down: Option<Id>,
    focus: Option<Id>,
    /// The focus came from the keyboard, so it has to be seen.
    by_keys: bool,
    open: Vec<Open>,
    roles: Option<Rc<Roles>>,
}

pub(super) fn kind(spec: &Value) -> &str {
    spec["kind"].as_str().unwrap_or_default()
}

impl Player {
    pub(super) fn spec(&mut self, id: Id) -> Option<Value> {
        control::of(&self.ed.doc, &mut self.ed.scene, id)
    }

    fn part(&mut self, id: Id, spec: &Value, name: &str) -> Option<Id> {
        control::part(&self.ed.doc, &mut self.ed.scene, id, spec, name)
    }

    fn is_on(&mut self, id: Id) -> bool {
        if let Some(on) = self.controls.on.get(&id) {
            return *on;
        }
        let spec = self.spec(id).unwrap_or_default();
        let shown = control::shows(&self.ed.doc, &mut self.ed.scene, id, &spec, Look::On);
        shown.unwrap_or_else(|| match self.part(id, &spec, "mark").and_then(|mark| self.node(mark)) {
            Some(mark) => mark.visible,
            None => self.is_thrown(id, &spec),
        })
    }

    fn is_off_duty(&mut self, id: Id, spec: &Value) -> bool {
        spec["disabled"] == true || control::shows(&self.ed.doc, &mut self.ed.scene, id, spec, Look::Disabled) == Some(true)
    }

    // ── The pointer ──────────────────────────────────────────────────────

    /// The frontmost layer with a role under a point of the screen.
    fn role_under(&mut self, at: Point) -> Option<(Id, Role)> {
        let (_, frame, local) = self.frame_under(at);
        let roles = self.roles();
        if roles.all.is_empty() {
            return None;
        }
        self.under(frame, local, 0, &mut |_, id| roles.all.get(&id).cloned())
    }

    pub(super) fn control_moved(&mut self, at: Point) -> Result<()> {
        if let Some(down) = self.controls.down
            && let Some(spec) = self.spec(down).filter(|s| kind(s) == "SLIDER")
        {
            return self.slide_to(down, &spec, at);
        }
        let found = self.role_under(at);
        let hot = found.as_ref().map(|(id, _)| *id);
        if hot == self.controls.hot {
            return Ok(());
        }
        let old = std::mem::replace(&mut self.controls.hot, hot);
        let roles = self.roles();
        // What opened under the pointer stays while the pointer is on it.
        let hint = match found.as_ref().and_then(|(_, role)| role.owner()).filter(|id| roles.is_hint(*id)) {
            Some(owner) => Some(owner),
            None => hot.and_then(|id| self.hint_around(id, &roles)),
        };
        let left: Vec<Id> = self.controls.open.iter().map(|o| o.owner).filter(|owner| Some(*owner) != hint && roles.is_hint(*owner)).collect();
        for owner in left {
            self.set_open(owner, false)?;
        }
        self.refresh(old.into_iter().chain(hot).collect())?;
        hint.map_or(Ok(()), |id| self.set_open(id, true))
    }

    /// The control that explains a layer, which may be a button inside of it.
    fn hint_around(&mut self, id: Id, roles: &Roles) -> Option<Id> {
        let mut at = Some(id);
        while let Some(id) = at.filter(|id| !roles.is_hint(*id)) {
            at = self.ed.scene.parent(&self.ed.doc, id);
        }
        at
    }

    /// Press what is under a point. Returns whether something was.
    pub(super) fn control_pressed(&mut self, at: Point) -> Result<bool> {
        let found = self.role_under(at);
        let Some((id, role)) = found else {
            self.set_focus(None, false)?;
            return Ok(false);
        };
        self.controls.down = Some(id);
        let target = match role {
            Role::Control | Role::Item { .. } => Some(id),
            Role::Trigger(owner) | Role::Step(owner, _) => Some(owner),
            Role::Content(_) | Role::Close(_) => None,
        };
        self.set_focus(target, false)?;
        self.refresh(vec![id])?;
        if let Some(spec) = target.and_then(|id| self.spec(id)) {
            match kind(&spec) {
                "SLIDER" => self.slide_to(id, &spec, at)?,
                "TEXT_FIELD" | "TEXT_AREA" | "NUMBER_FIELD" if matches!(role, Role::Control) => self.caret_to(id, at),
                _ => {}
            }
        }
        Ok(true)
    }

    /// Let go at a point. Returns whether a control took it.
    pub(super) fn control_released(&mut self, at: Point, is_click: bool) -> Result<bool> {
        let down = self.controls.down.take();
        if let Some(id) = down {
            self.refresh(vec![id])?;
        }
        let found = self.role_under(at);
        let owner = found.as_ref().and_then(|(_, role)| role.owner());
        // A click beside what is open closes it.
        let beside: Vec<Id> = self.controls.open.iter().rev().map(|o| o.owner).take_while(|o| Some(*o) != owner).collect();
        let closes = is_click && !beside.is_empty();
        for owner in beside.into_iter().filter(|_| is_click) {
            self.set_open(owner, false)?;
        }
        match found {
            Some((id, role)) if is_click && down == Some(id) => {
                self.activate(id, &role)?;
                Ok(true)
            }
            _ => Ok(closes || down.is_some()),
        }
    }

    pub(super) fn control_left(&mut self) -> Result<()> {
        let old = [self.controls.hot.take(), self.controls.down.take()];
        let roles = self.roles();
        let hints: Vec<Id> = self.controls.open.iter().map(|o| o.owner).filter(|owner| roles.is_hint(*owner)).collect();
        for owner in hints {
            self.set_open(owner, false)?;
        }
        self.refresh(old.into_iter().flatten().collect())
    }

    // ── What controls do ─────────────────────────────────────────────────

    fn activate(&mut self, id: Id, role: &Role) -> Result<()> {
        match role {
            Role::Item { group, index } => self.choose(*group, id, *index),
            Role::Trigger(owner) => {
                let is_open = self.is_open(*owner);
                self.set_open(*owner, !is_open)
            }
            Role::Close(owner) => self.set_open(*owner, false),
            Role::Step(owner, by) => self.nudge(*owner, *by),
            Role::Content(_) => Ok(()),
            Role::Control => {
                let Some(spec) = self.spec(id) else { return Ok(()) };
                match kind(&spec) {
                    "TOGGLE" | "SWITCH" | "CHECKBOX" => {
                        let on = !self.is_on(id);
                        self.turn(&spec, &[(id, on)], Vec::new())
                    }
                    "RADIO" => {
                        let beside = self.ed.scene.parent(&self.ed.doc, id).map_or_else(Vec::new, |p| self.ed.scene.children(&self.ed.doc, p));
                        let others = beside.into_iter().filter(|o| *o != id && self.spec(*o).is_some_and(|s| kind(&s) == "RADIO")).collect::<Vec<_>>();
                        self.turn(&spec, &std::iter::once((id, true)).chain(others.into_iter().map(|o| (o, false))).collect::<Vec<_>>(), Vec::new())
                    }
                    _ => Ok(()),
                }
            }
        }
    }

    /// Turn several layers on or off at once, with whatever else changes.
    fn turn(&mut self, spec: &Value, which: &[(Id, bool)], more: Vec<Change>) -> Result<()> {
        self.controls.on.extend(which.iter().copied());
        let mut changes: Vec<Change> = which.iter().flat_map(|(id, _)| self.look(*id)).collect();
        changes.extend(more);
        self.apply(spec, changes)
    }

    /// Choose an item of a group, a list of tabs, a menu or a select.
    fn choose(&mut self, group: Id, item: Id, index: usize) -> Result<()> {
        let Some(spec) = self.spec(group) else { return Ok(()) };
        let items = self.items(group, &spec);
        match kind(&spec) {
            "TOGGLE_GROUP" if spec["multiple"] == true => {
                let on = self.is_on(item);
                self.turn(&spec, &[(item, !on)], Vec::new())
            }
            "MENU" => self.set_open(group, false),
            "SELECT" => {
                let label = self.words_in(item);
                let content = self.part(group, &spec, "content");
                let text = self.label_of(group, &spec, content);
                let which: Vec<_> = items.into_iter().map(|id| (id, id == item)).collect();
                self.turn(&spec, &which, text.zip(label).map(|(id, words)| Change::Words(id, words)).into_iter().collect())?;
                self.set_open(group, false)
            }
            kind => {
                let which: Vec<_> = items.into_iter().map(|id| (id, id == item)).collect();
                let panels = if kind == "TABS" { self.panels(group, &spec, item, index) } else { Vec::new() };
                self.turn(&spec, &which, panels)
            }
        }
    }

    /// The panels of tabs: the one named like the tab is shown, or the one in its place.
    fn panels(&mut self, group: Id, spec: &Value, item: Id, index: usize) -> Vec<Change> {
        let Some(content) = self.part(group, spec, "content") else { return Vec::new() };
        let panels = self.ed.scene.children(&self.ed.doc, content);
        let name = |p: &mut Self, id: Id| p.node(id).map(|n| n.name.clone());
        let (wanted, label) = (name(self, item), self.words_in(item));
        let named = panels.iter().position(|id| {
            let panel = name(self, *id);
            panel == wanted || panel.is_some_and(|p| label.as_deref() == Some(&*p))
        });
        let shown = named.unwrap_or(index);
        panels.into_iter().enumerate().map(|(i, id)| Change::Show(id, i == shown)).collect()
    }

    fn is_open(&mut self, owner: Id) -> bool {
        if self.controls.open.iter().any(|o| o.owner == owner) {
            return true;
        }
        let spec = self.roles().spec(owner);
        kind(&spec) == "COLLAPSIBLE" && self.controls.on.get(&owner).copied().unwrap_or_else(|| self.shows_content(owner, &spec))
    }

    fn shows_content(&mut self, owner: Id, spec: &Value) -> bool {
        let content = self.content(owner, spec);
        content.and_then(|id| self.node(id)).is_some_and(|n| n.visible)
    }

    /// The layer a control opens, which an unfolding one has after its trigger.
    fn content(&mut self, owner: Id, spec: &Value) -> Option<Id> {
        let named = self.part(owner, spec, "content");
        if named.is_some() || kind(spec) != "COLLAPSIBLE" {
            return named;
        }
        self.ed.scene.children(&self.ed.doc, owner).get(1).copied()
    }

    /// Show or hide what belongs to a control.
    fn set_open(&mut self, owner: Id, on: bool) -> Result<()> {
        if self.is_open(owner) == on {
            return Ok(());
        }
        let roles = self.roles();
        let spec = roles.spec(owner);
        let content = self.content(owner, &spec);
        if kind(&spec) == "COLLAPSIBLE" {
            let mut which = vec![(owner, on)];
            if on && let Some((group, _)) = roles.together.get(&owner).filter(|(_, many)| !many) {
                which.extend(roles.together.iter().filter(|(id, (g, _))| g == group && **id != owner).map(|(id, _)| (*id, false)));
            }
            let mut more = Vec::new();
            for (id, on) in &which {
                let spec = roles.spec(*id);
                more.extend(self.content(*id, &spec).map(|c| Change::Show(c, *on)));
            }
            return self.turn(&spec, &which, more);
        }
        if on {
            let frame = if content.is_none() { self.frame_named(&spec) } else { None };
            self.controls.open.push(Open { owner, frame });
            if let Some(frame) = frame {
                self.turn(&spec, &[(owner, true)], Vec::new())?;
                self.open(owner, frame, &Reaction::default())?;
                if let Some(overlay) = self.overlays.last_mut().filter(|o| o.look == Default::default() && kind(&spec) != "DIALOG") {
                    overlay.look.place = OverlayPlace::Manual;
                    let area = self.within_screen(owner);
                    self.overlays.last_mut().expect("it was just opened").at = kurbo::Vec2::new(area.x0, area.y1);
                }
                return Ok(());
            }
        } else {
            let at = self.controls.open.iter().position(|o| o.owner == owner);
            if let Some(frame) = at.and_then(|at| self.controls.open.remove(at).frame) {
                let was = self.overlays.len();
                self.overlays.retain(|o| o.frame != frame);
                self.turn(&spec, &[(owner, false)], Vec::new())?;
                if self.overlays.len() < was {
                    self.told("CLOSE", &Reaction::default(), None);
                }
                return Ok(());
            }
        }
        self.turn(&spec, &[(owner, on)], content.map(|c| Change::Show(c, on)).into_iter().collect())
    }

    /// Layers of a shown frame that its controls opened, which are drawn over the rest.
    pub(in crate::desk) fn lifted(&mut self, frame: Id) -> Vec<Id> {
        let owners: Vec<Id> = self.controls.open.iter().filter(|o| o.frame.is_none()).map(|o| o.owner).collect();
        let mut out = Vec::new();
        for owner in owners {
            let index = self.layer_of(owner);
            if frame != if index == 0 { self.screen } else { self.overlays[index - 1].frame } {
                continue;
            }
            let spec = self.spec(owner).unwrap_or_default();
            out.extend(self.content(owner, &spec));
        }
        out
    }

    /// A frame of the page that a control names as its content.
    fn frame_named(&mut self, spec: &Value) -> Option<Id> {
        let name = spec["parts"]["content"].as_str()?;
        let page = self.ed.scene.parent(&self.ed.doc, self.screen)?;
        let frames = self.ed.doc.children(page).to_vec();
        frames.into_iter().find(|id| *id != self.screen && self.ed.doc.get(*id).is_some_and(|n| *n.name == *name && n.text().is_none()))
    }

    /// Close what is open before another screen comes.
    pub(super) fn close_controls(&mut self) -> Result<()> {
        while let Some(owner) = self.controls.open.last().map(|o| o.owner) {
            self.set_open(owner, false)?;
        }
        Ok(())
    }

    /// Frames opened by controls that something else has closed.
    pub(super) fn sync_open(&mut self) {
        let shown: Vec<Id> = self.overlays.iter().map(|o| o.frame).collect();
        let (gone, kept) = std::mem::take(&mut self.controls.open).into_iter().partition(|o| o.frame.is_some_and(|f| !shown.contains(&f)));
        self.controls.open = kept;
        for Open { owner, .. } in gone {
            self.controls.on.insert(owner, false);
            let changes = self.look(owner);
            // The look of a trigger is not worth failing for.
            let _ = self.change(changes);
        }
    }

    // ── Numbers ──────────────────────────────────────────────────────────

    fn range(spec: &Value) -> [f64; 3] {
        let min = spec["min"].as_f64().unwrap_or(0.0);
        let max = spec["max"].as_f64().unwrap_or(if kind(spec) == "SLIDER" { 100.0 } else { 1e9 });
        [min, max.max(min), spec["step"].as_f64().unwrap_or(1.0)]
    }

    fn number(&mut self, id: Id, spec: &Value) -> f64 {
        if let Some(known) = self.controls.numbers.get(&id) {
            return *known;
        }
        let [min, max, _] = Self::range(spec);
        if let Some(given) = spec["value"].as_f64() {
            return given.clamp(min, max);
        }
        if kind(spec) == "NUMBER_FIELD" {
            return self.field(id, spec).text.trim().parse().unwrap_or(min);
        }
        min + (max - min) * self.drawn_share(id, spec)
    }

    fn set_number(&mut self, id: Id, spec: &Value, value: f64) -> Result<()> {
        let [min, max, step] = Self::range(spec);
        // Steps count from the least value.
        let value = (min + ((value - min) / step).round() * step).clamp(min, max);
        let value = (value * 1e6).round() / 1e6;
        if self.controls.numbers.get(&id) == Some(&value) {
            return Ok(());
        }
        self.controls.numbers.insert(id, value);
        if kind(spec) == "NUMBER_FIELD" {
            return self.write_field(id, spec, &value.to_string());
        }
        let changes = self.slid(id, spec, if max > min { (value - min) / (max - min) } else { 0.0 }, value);
        self.at_once(changes)
    }

    fn nudge(&mut self, id: Id, by: f64) -> Result<()> {
        let Some(spec) = self.spec(id) else { return Ok(()) };
        let value = self.number(id, &spec) + by * Self::range(&spec)[2];
        self.set_number(id, &spec, value)
    }

    fn slide_to(&mut self, id: Id, spec: &Value, at: Point) -> Result<()> {
        let track = self.part(id, spec, "track").unwrap_or(id);
        let area = self.within_screen(track);
        let share = ((at.x - area.x0) / area.width().max(1e-6)).clamp(0.0, 1.0);
        let [min, max, _] = Self::range(spec);
        self.set_number(id, spec, min + share * (max - min))
    }

    // ── A new screen, and what the window has to know ────────────────────

    /// Get the controls of a frame ready: menus closed, one tab shown, sliders at their value.
    pub(super) fn prepare(&mut self) -> Result<()> {
        self.controls.hot = None;
        self.controls.down = None;
        self.controls.focus = None;
        let roles = self.roles();
        let mut changes = Vec::new();
        for owner in &roles.owners {
            let spec = roles.spec(*owner);
            match kind(&spec) {
                "TABS" => {
                    let items = self.items(*owner, &spec);
                    let at = items.iter().position(|id| self.is_on(*id)).unwrap_or(0);
                    if let Some(item) = items.get(at) {
                        self.controls.on.entry(*item).or_insert(true);
                        changes.extend(self.look(*item));
                        changes.extend(self.panels(*owner, &spec, *item, at));
                    }
                }
                "SLIDER" if spec["value"].is_number() && !self.controls.numbers.contains_key(owner) => {
                    let ([min, max, _], value) = (Self::range(&spec), self.number(*owner, &spec));
                    changes.extend(self.slid(*owner, &spec, if max > min { (value - min) / (max - min) } else { 0.0 }, value));
                }
                "TOOLTIP" | "HOVER_CARD" | "POPOVER" | "MENU" | "SELECT" | "DIALOG" if self.controls.open.iter().all(|o| o.owner != *owner) => {
                    if self.is_on(*owner) {
                        self.controls.open.push(Open { owner: *owner, frame: None });
                    } else {
                        changes.extend(self.content(*owner, &spec).map(|c| Change::Show(c, false)));
                    }
                }
                _ => {}
            }
        }
        self.change(changes)
    }

    pub(super) fn controls_state(&mut self) -> Value {
        let roles = self.roles();
        if roles.all.is_empty() {
            return Value::Null;
        }
        let focus = self.controls.focus.map(|id| {
            let area = self.within_screen(id);
            let spec = roles.spec(id);
            let text = if kind(&spec).ends_with("_FIELD") || kind(&spec) == "TEXT_AREA" { self.field_state(id, &spec) } else { Value::Null };
            json!({"id": id.to_string(), "kind": kind(&spec), "box": [area.x0, area.y0, area.width(), area.height()], "seen": self.controls.by_keys, "text": text})
        });
        let hot = self.controls.hot.and_then(|id| roles.all.get(&id).map(|role| (id, role)));
        let cursor = match hot {
            Some((id, Role::Control)) if roles.is_field(id) => "text",
            Some((_, Role::Content(_))) | None => "default",
            Some(_) => "pointer",
        };
        json!({"focus": focus, "stops": roles.stops.len(), "cursor": cursor, "open": self.controls.open.len()})
    }
}
