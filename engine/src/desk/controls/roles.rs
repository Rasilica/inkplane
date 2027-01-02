//! What the layers of the shown screen are to its controls.

use super::kind;
use crate::{desk::play::Player, id::Id};
use rustc_hash::FxHashMap;
use serde_json::{Value, json};
use std::rc::Rc;

/// Layers looked at for controls at most.
const MOST: usize = 50_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Role {
    Control,
    /// One of a group, of the tabs or of an open menu.
    Item { group: Id, index: usize },
    /// Opens and closes the control.
    Trigger(Id),
    /// Adds to the number, or takes from it.
    Step(Id, f64),
    Close(Id),
    /// Content that covers what is behind it.
    Content(Id),
}

impl Role {
    /// The control whose content a click stays in.
    pub fn owner(&self) -> Option<Id> {
        match self {
            Self::Item { group, .. } => Some(*group),
            Self::Trigger(owner) | Self::Close(owner) | Self::Content(owner) => Some(*owner),
            Self::Control | Self::Step(..) => None,
        }
    }
}

#[derive(Default)]
pub struct Roles {
    /// The document and what was open when this was found out.
    pub(super) stamp: (u64, Vec<Id>, usize),
    pub all: FxHashMap<Id, Role>,
    specs: FxHashMap<Id, Value>,
    /// Every control in the order of the layers.
    pub owners: Vec<Id>,
    /// Where the focus stops, in order.
    pub stops: Vec<Id>,
    /// Folds of one accordion, and whether several may be open.
    pub together: FxHashMap<Id, (Id, bool)>,
}

impl Roles {
    pub fn spec(&self, id: Id) -> Value {
        self.specs.get(&id).cloned().unwrap_or_default()
    }

    pub fn is_hint(&self, id: Id) -> bool {
        self.specs.get(&id).is_some_and(|s| matches!(kind(s), "TOOLTIP" | "HOVER_CARD"))
    }

    pub fn is_field(&self, id: Id) -> bool {
        self.specs.get(&id).is_some_and(|s| matches!(kind(s), "TEXT_FIELD" | "TEXT_AREA" | "NUMBER_FIELD"))
    }

    fn add(&mut self, id: Id, role: Role) {
        self.all.entry(id).or_insert(role);
    }
}

impl Player {
    pub(super) fn roles(&mut self) -> Rc<Roles> {
        let shown = std::iter::once(self.screen).chain(self.overlays.iter().map(|o| o.frame)).collect();
        let stamp = (self.ed.doc.version(), shown, self.controls.open.len());
        if let Some(known) = self.controls.roles.as_ref().filter(|r| r.stamp == stamp) {
            return known.clone();
        }
        let mut roles = Roles::default();
        for frame in &stamp.1 {
            // Only what is on top can be reached with the keyboard.
            roles.stops.clear();
            let mut left = MOST;
            self.look_for(*frame, &mut roles, &mut left);
        }
        self.keep_to_dialog(&mut roles);
        roles.stamp = stamp;
        let roles = Rc::new(roles);
        self.controls.roles = Some(roles.clone());
        roles
    }

    /// The keyboard stays in an open dialog.
    fn keep_to_dialog(&mut self, roles: &mut Roles) {
        let open: Vec<Id> = self.controls.open.iter().filter(|o| o.frame.is_none()).map(|o| o.owner).collect();
        for owner in open.into_iter().rev() {
            let spec = roles.spec(owner);
            let Some(content) = self.content(owner, &spec).filter(|_| matches!(kind(&spec), "DIALOG" | "MENU" | "SELECT")) else { continue };
            let mut within = Vec::new();
            for id in &roles.stops {
                let mut at = Some(*id);
                while let Some(up) = at.filter(|up| *up != content) {
                    at = self.ed.scene.parent(&self.ed.doc, up);
                }
                within.extend(at.map(|_| *id));
            }
            roles.stops = within;
            return;
        }
    }

    fn look_for(&mut self, id: Id, roles: &mut Roles, left: &mut usize) {
        if self.node(id).is_none_or(|n| !n.visible) || *left == 0 {
            return;
        }
        *left -= 1;
        if let Some(spec) = self.spec(id)
            && !self.is_off_duty(id, &spec)
        {
            self.assign_roles(id, spec, roles);
        }
        for child in self.ed.scene.children(&self.ed.doc, id) {
            self.look_for(child, roles, left);
        }
    }

    fn assign_roles(&mut self, id: Id, spec: Value, roles: &mut Roles) {
        roles.specs.insert(id, spec.clone());
        roles.owners.push(id);
        let in_group = matches!(roles.all.get(&id), Some(Role::Item { .. }));
        match kind(&spec) {
            "RADIO_GROUP" | "TOGGLE_GROUP" | "TABS" => {
                let items = self.items(id, &spec);
                let on = items.iter().copied().find(|item| self.is_on(*item));
                roles.stops.extend(on.or(items.first().copied()));
                for (index, item) in items.into_iter().enumerate() {
                    roles.add(item, Role::Item { group: id, index });
                }
            }
            "ACCORDION" => {
                for item in self.items(id, &spec) {
                    roles.together.insert(item, (id, spec["multiple"] == true));
                    if self.spec(item).is_none() {
                        self.assign_roles(item, json!({"kind": "COLLAPSIBLE"}), roles);
                    }
                }
            }
            "COLLAPSIBLE" => {
                let first = self.ed.scene.children(&self.ed.doc, id).first().copied();
                roles.add(self.part(id, &spec, "trigger").or(first).unwrap_or(id), Role::Trigger(id));
                roles.stops.push(id);
            }
            "POPOVER" | "MENU" | "SELECT" | "DIALOG" => {
                roles.stops.push(id);
                self.opening_roles(id, &spec, roles);
            }
            "TAB" | "PROGRESS" => {}
            "TOOLTIP" | "HOVER_CARD" => {
                roles.add(id, Role::Control);
                if let Some(content) = self.shown_content(id, &spec) {
                    roles.add(content, Role::Content(id));
                }
            }
            kind => {
                roles.add(id, Role::Control);
                if !in_group {
                    roles.stops.push(id);
                }
                if kind == "NUMBER_FIELD" {
                    for (name, by) in [("increase", 1.0), ("decrease", -1.0)] {
                        if let Some(step) = self.part(id, &spec, name) {
                            roles.add(step, Role::Step(id, by));
                        }
                    }
                }
            }
        }
    }

    fn opening_roles(&mut self, id: Id, spec: &Value, roles: &mut Roles) {
        roles.add(self.part(id, spec, "trigger").unwrap_or(id), Role::Trigger(id));
        let Some(content) = self.shown_content(id, spec) else { return };
        if let "MENU" | "SELECT" = kind(spec) {
            for (index, item) in self.items(id, spec).into_iter().enumerate() {
                roles.add(item, Role::Item { group: id, index });
                roles.stops.push(item);
            }
        }
        if let Some(close) = self.part(content, spec, "close") {
            roles.add(close, Role::Close(id));
        }
        roles.add(content, Role::Content(id));
    }

    /// The content of a control while it is open: a layer of it, or the frame opened for it.
    fn shown_content(&mut self, id: Id, spec: &Value) -> Option<Id> {
        let open = self.controls.open.iter().find(|o| o.owner == id)?;
        open.frame.or_else(|| self.content(id, spec))
    }

    /// The items of a group: the controls in it, or what can be on, or simply its layers.
    pub(super) fn items(&mut self, group: Id, spec: &Value) -> Vec<Id> {
        let list = match kind(spec) {
            "MENU" | "SELECT" => self.shown_content(group, spec).or_else(|| self.content(group, spec)),
            _ => None,
        };
        let holder = list.unwrap_or(group);
        let named = self.part(holder, spec, "items");
        // Tabs without a named list have it before their panels.
        let first = self.ed.scene.children(&self.ed.doc, holder).first().copied().filter(|_| kind(spec) == "TABS");
        let holder = named.or(first).unwrap_or(holder);
        let fitting: &[&str] = match kind(spec) {
            "RADIO_GROUP" => &["RADIO", "TOGGLE", "CHECKBOX"],
            "TOGGLE_GROUP" => &["TOGGLE", "CHECKBOX", "RADIO"],
            "TABS" => &["TAB", "TOGGLE", "RADIO", "BUTTON"],
            "ACCORDION" => &["COLLAPSIBLE"],
            _ => &["BUTTON", "TOGGLE", "CHECKBOX", "RADIO", "TAB"],
        };
        let controls = self.nearest(holder, &mut |p, id| p.spec(id).is_some_and(|s| fitting.contains(&kind(&s))));
        if !controls.is_empty() {
            return controls;
        }
        if kind(spec) != "ACCORDION" {
            let able = self.nearest(holder, &mut |p, id| crate::control::shows(&p.ed.doc, &mut p.ed.scene, id, &Value::Null, crate::control::Look::On).is_some());
            if !able.is_empty() {
                return able;
            }
        }
        self.ed.scene.children(&self.ed.doc, holder).into_iter().filter(|id| self.node(*id).is_some_and(|n| n.visible)).collect()
    }

    /// Layers below `id` that pass, without what is inside of them.
    fn nearest(&mut self, id: Id, test: &mut dyn FnMut(&mut Self, Id) -> bool) -> Vec<Id> {
        let mut out = Vec::new();
        for child in self.ed.scene.children(&self.ed.doc, id) {
            if test(self, child) {
                out.push(child);
            } else {
                out.extend(self.nearest(child, test));
            }
        }
        out
    }
}
