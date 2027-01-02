//! Controls by keyboard: Tab goes from one to the next, the arrows move inside of them.

use super::{kind, roles::Role};
use crate::{desk::play::Player, doc::Result, id::Id};
use serde_json::Value;

impl Player {
    /// Do what a key means for the controls. Returns whether it meant something.
    pub fn key(&mut self, key: &str, back: bool) -> Result<bool> {
        if key == "Tab" {
            return self.step_focus(back);
        }
        if key == "Escape" {
            return self.escape();
        }
        let Some(id) = self.controls.focus.filter(|id| self.node(*id).is_some()) else { return Ok(false) };
        let roles = self.roles();
        let role = roles.all.get(&id).copied();
        let spec = roles.spec(id);
        self.controls.by_keys = true;
        match (key, role) {
            (" " | "Enter", _) if roles.is_field(id) => Ok(false),
            (" " | "Enter", _) => {
                let role = match kind(&spec) {
                    "COLLAPSIBLE" | "POPOVER" | "MENU" | "SELECT" | "DIALOG" => Role::Trigger(id),
                    _ => role.unwrap_or(Role::Control),
                };
                self.press(id, &role)
            }
            ("ArrowDown" | "ArrowUp", _) if matches!(kind(&spec), "MENU" | "SELECT") && !matches!(role, Some(Role::Item { .. })) => self.press(id, &Role::Trigger(id)),
            (_, Some(Role::Item { group, index })) => self.step_item(key, group, index),
            (_, _) if matches!(kind(&spec), "SLIDER" | "NUMBER_FIELD") => self.step_number(id, key, &spec),
            _ => Ok(false),
        }
    }

    /// Activate a control, and go into what it opened or back out of it.
    fn press(&mut self, id: Id, role: &Role) -> Result<bool> {
        let was = self.controls.open.len();
        self.activate(id, role)?;
        if self.controls.open.len() > was {
            let owner = self.controls.open.last().map(|o| o.owner);
            let first = self.roles().stops.iter().copied().find(|stop| Some(*stop) != owner);
            // A page of controls beside a popover is not what it opened.
            let inside = first.filter(|stop| self.is_inside_open(*stop));
            self.set_focus(inside.or(owner), true)?;
        } else if self.controls.open.len() < was {
            let owner = match role {
                Role::Item { group, .. } => *group,
                Role::Trigger(owner) | Role::Close(owner) => *owner,
                _ => id,
            };
            self.set_focus(Some(owner), true)?;
        } else {
            self.set_focus(Some(id), true)?;
        }
        Ok(true)
    }

    fn is_inside_open(&mut self, id: Id) -> bool {
        let Some(owner) = self.controls.open.last().map(|o| (o.owner, o.frame)) else { return false };
        let mut at = Some(id);
        while let Some(up) = at {
            if up == owner.0 || Some(up) == owner.1 {
                return true;
            }
            at = self.ed.scene.parent(&self.ed.doc, up);
        }
        false
    }

    fn step_focus(&mut self, back: bool) -> Result<bool> {
        let stops = self.roles().stops.clone();
        let count = stops.len();
        let at = self.controls.focus.and_then(|id| self.stop_of(id, &stops));
        let next = match (at, back) {
            (None, false) => (count > 0).then_some(0),
            (None, true) => count.checked_sub(1),
            (Some(at), false) => (at + 1 < count).then_some(at + 1),
            (Some(at), true) => at.checked_sub(1),
        };
        // The keyboard stays in what covers the rest.
        let holds = self.roles().stops.first().is_some_and(|id| self.controls.open.last().is_some_and(|o| o.owner != *id)) && self.is_inside_open(stops[0]);
        let next = next.or(if !holds { None } else if back { count.checked_sub(1) } else { Some(0) });
        self.set_focus(next.map(|at| stops[at]), true)?;
        Ok(next.is_some())
    }

    /// The stop of a layer, which for an item of a group is any other one of it.
    fn stop_of(&mut self, id: Id, stops: &[Id]) -> Option<usize> {
        let direct = stops.iter().position(|stop| *stop == id);
        direct.or_else(|| {
            let roles = self.roles();
            let group = |id: &Id| match roles.all.get(id) {
                Some(Role::Item { group, .. }) => Some(*group),
                _ => None,
            };
            let mine = group(&id)?;
            stops.iter().position(|stop| group(stop) == Some(mine))
        })
    }

    fn escape(&mut self) -> Result<bool> {
        if let Some(owner) = self.controls.open.last().map(|o| o.owner) {
            self.set_open(owner, false)?;
            self.set_focus(Some(owner), true)?;
            return Ok(true);
        }
        let had = self.controls.focus.is_some();
        self.set_focus(None, false)?;
        Ok(had)
    }

    fn step_item(&mut self, key: &str, group: Id, index: usize) -> Result<bool> {
        let Some(spec) = self.spec(group) else { return Ok(false) };
        let items = self.items(group, &spec);
        let count = items.len().max(1);
        let to = match key {
            "ArrowRight" | "ArrowDown" => (index + 1) % count,
            "ArrowLeft" | "ArrowUp" => (index + count - 1) % count,
            "Home" => 0,
            "End" => count - 1,
            _ => return Ok(false),
        };
        let Some(item) = items.get(to).copied() else { return Ok(false) };
        if let "RADIO_GROUP" | "TABS" = kind(&spec) {
            self.choose(group, item, to)?;
        }
        self.set_focus(Some(item), true)?;
        Ok(true)
    }

    fn step_number(&mut self, id: Id, key: &str, spec: &Value) -> Result<bool> {
        let is_field = kind(spec) == "NUMBER_FIELD";
        let [min, max, _] = Self::range(spec);
        match key {
            "ArrowUp" => self.nudge(id, 1.0)?,
            "ArrowDown" => self.nudge(id, -1.0)?,
            "PageUp" => self.nudge(id, 10.0)?,
            "PageDown" => self.nudge(id, -10.0)?,
            _ if is_field => return Ok(false),
            "ArrowRight" => self.nudge(id, 1.0)?,
            "ArrowLeft" => self.nudge(id, -1.0)?,
            "Home" => self.set_number(id, spec, min)?,
            "End" => self.set_number(id, spec, max)?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Give the focus to a control, or to none.
    pub(super) fn set_focus(&mut self, id: Option<Id>, by_keys: bool) -> Result<()> {
        let old = self.controls.focus;
        let was = std::mem::replace(&mut self.controls.by_keys, by_keys);
        if old == id && was == by_keys {
            return Ok(());
        }
        let roles = self.roles();
        if let Some(old) = old.filter(|o| Some(*o) != id && roles.is_field(*o)) {
            self.leave_field(old, &roles.spec(old))?;
        }
        self.controls.focus = id;
        if let Some(id) = id.filter(|id| Some(*id) != old && roles.is_field(*id)) {
            self.select_all(id, &roles.spec(id));
        }
        self.refresh(old.into_iter().chain(id).collect())
    }
}
