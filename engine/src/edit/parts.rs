//! Components, variants and instances.

use super::{Tx, inherit, props::{copy_of, property_of, reassigned}};
use crate::{
    doc::{Document, Result},
    id::Id,
    node::*,
};
use std::sync::Arc;

/// Distance between variants when a set is made.
const SET_GAP: f32 = 16.0;

impl Tx<'_> {
    /// Turn a layer into a main component. Anything but a frame is put into one.
    pub fn componentize(&mut self, id: Id) -> Result<Id> {
        self.real(id)?;
        let node = self.doc.need(id)?.clone();
        if node.component().is_some() {
            return Err("the layer already is a component".into());
        }
        let id = match node.kind {
            Kind::Frame => id,
            Kind::Group => {
                self.update(id, |n| n.kind = Kind::Frame)?;
                id
            }
            Kind::Page | Kind::Document => return Err("a page cannot be a component".into()),
            _ => {
                let wrapped = self.frame(&[id])?;
                self.update(wrapped, |n| n.name = node.name.clone())?;
                wrapped
            }
        };
        self.update(id, |n| {
            n.kind = Kind::Component;
            n.extra_mut().component = Some(Arc::default());
        })?;
        Ok(id)
    }

    /// Place an instance of a component.
    pub fn instantiate(&mut self, main: Id, parent: Id, at: [f64; 2]) -> Result<Id> {
        self.instance_at(main, parent, None, Matrix::at(at[0], at[1]))
    }

    pub fn instance_at(&mut self, main: Id, parent: Id, index: Option<usize>, transform: Matrix) -> Result<Id> {
        let source = self.doc.need(main)?.clone();
        if source.kind != Kind::Component {
            return Err("only a component can have instances".into());
        }
        let name = set_of(self.doc, main).and_then(|set| self.doc.get(set)).map_or_else(|| source.name.clone(), |s| s.name.clone());
        let order = index.map_or_else(|| "".into(), |i| self.doc.order_at(parent, i, None));
        self.insert(Node { parent, order, name, transform, ..instance_of(&source) })
    }

    /// Make variants of one component set out of several components.
    pub fn combine_variants(&mut self, ids: &[Id]) -> Result<Id> {
        let ids = self.tops(ids)?;
        if ids.len() < 2 || ids.iter().any(|id| self.doc.get(*id).is_none_or(|n| n.kind != Kind::Component)) {
            return Err("select at least two components to combine as variants".into());
        }
        let first = self.doc.need(ids[0])?.name.clone();
        let spelled = spelled(self.doc, &ids);
        let name = if spelled.is_some() { "Component" } else { first.split('/').next().unwrap_or("Component").trim() };
        let set = self.wrap(&ids, Node::new(Kind::Frame, name))?;
        let def = self.doc.new_id();
        let mut width = 0.0_f32;
        let mut y = SET_GAP;
        for (index, id) in ids.iter().enumerate() {
            let node = self.doc.need(*id)?.clone();
            width = width.max(node.size[0]);
            if spelled.is_some() {
                self.update(*id, |n| n.transform = Matrix::at(SET_GAP.into(), y.into()))?;
                y += node.size[1] + SET_GAP;
                continue;
            }
            let value = node.name.rsplit('/').next().map(str::trim).filter(|n| !n.is_empty()).unwrap_or("Variant").to_string();
            let taken = ids[..index].iter().any(|other| self.doc.get(*other).is_some_and(|n| *n.name == *format!("Property 1={value}")));
            let value = if taken { format!("{value} {}", index + 1) } else { value };
            self.update(*id, |n| {
                n.name = format!("Property 1={value}").into();
                n.transform = Matrix::at(SET_GAP.into(), y.into());
                if let Some(component) = n.extra_mut().component.as_mut() {
                    Arc::make_mut(component).variant = [(def, value.into())].into();
                }
            })?;
            y += node.size[1] + SET_GAP;
        }
        self.update(set, |n| {
            let prop = PropDef { id: def, name: "Property 1".into(), kind: PropKind::Variant, value: None, order: "!".into(), parent: None };
            n.size = [width + SET_GAP * 2.0, y];
            n.strokes = [Paint::solid(Rgba([0.592, 0.278, 1.0, 1.0]))].into();
            n.stroke = Arc::new(Stroke { dash: [10.0, 5.0].into(), align: StrokeAlign::Inside, ..Stroke::default() });
            n.corners = [5.0; 4];
            let props = if spelled.is_some() { [].into() } else { [prop].into() };
            n.extra_mut().component = Some(Arc::new(Component { is_set: true, props, ..Component::default() }));
        })?;
        for (id, values) in ids.iter().zip(spelled.unwrap_or_default()) {
            self.set_variant(*id, &values)?;
        }
        Ok(set)
    }

    /// Set what a variant stands for. Properties its set does not have yet are added.
    pub fn set_variant(&mut self, id: Id, given: &[(String, String)]) -> Result<()> {
        let set = set_of(self.doc, id).ok_or("the layer is not a variant")?;
        let clean = |text: &str| text.replace([',', '='], " ").trim().to_owned();
        let mut values = variant_values(self.doc, id);
        for (name, value) in given {
            let (name, value) = (clean(name), clean(value));
            if name.is_empty() || value.is_empty() {
                return Err("a variant property needs a name and a value".into());
            }
            match values.iter_mut().find(|(known, _)| *known == name) {
                Some(known) => known.1 = value,
                None => values.push((name, value)),
            }
        }
        let mut props = self.doc.need(set)?.component().map(|c| c.props.to_vec()).unwrap_or_default();
        let mut specs = Vec::with_capacity(values.len());
        for (name, value) in &values {
            let known = props.iter().find(|p| p.kind == PropKind::Variant && *p.name == **name).map(|p| p.id);
            let def = known.unwrap_or_else(|| {
                let id = self.doc.new_id();
                let last = props.iter().map(|p| p.order.clone()).max();
                let order = crate::order::between(last.as_deref(), None).into();
                props.push(PropDef { id, name: name.as_str().into(), kind: PropKind::Variant, value: None, order, parent: None });
                id
            });
            specs.push((def, Text::from(value.as_str())));
        }
        self.update(set, |n| {
            if let Some(component) = n.extra_mut().component.as_mut().map(Arc::make_mut) {
                component.props = props.into();
            }
        })?;
        self.update(id, |n| {
            n.name = values.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(", ").into();
            if let Some(component) = n.extra_mut().component.as_mut().map(Arc::make_mut) {
                component.variant = specs.into();
            }
        })
    }

    /// Show another component, keeping changes to layers with the same names.
    pub fn swap(&mut self, id: Id, main: Id) -> Result<()> {
        let node = self.node(id)?;
        let instance = node.instance().ok_or("only an instance can be swapped")?.clone();
        let new = self.doc.need(main)?.clone();
        if new.kind != Kind::Component {
            return Err("an instance can only show a component".into());
        }
        if instance.main == main {
            return Ok(());
        }
        let old = self.doc.get(instance.main).cloned();
        let overrides = if id.is_virtual() { instance.overrides.clone() } else { inherit::carried(self.doc, &instance.overrides, instance.main, main) };
        let assignments = reassigned(self.doc, &instance.assignments, instance.main, main);
        let same_set = set_of(self.doc, main).is_some() && set_of(self.doc, main) == set_of(self.doc, instance.main);
        self.update(id, |n| {
            let mine = n.clone();
            match &old {
                // What was changed by hand stays; the rest looks like the new component.
                Some(old) => inherit::follow(n, old, &new),
                None => crate::scene::adopt(n, None, &new),
            }
            if !same_set && old.as_ref().is_some_and(|o| o.name == mine.name) {
                n.name = new.name.clone();
            }
            if let Some(instance) = n.extra_mut().instance.as_mut() {
                let instance = Arc::make_mut(instance);
                instance.main = main;
                instance.overrides = overrides;
                instance.assignments = assignments;
                instance.derived = Arc::from([]);
            }
        })
    }

    /// Drop every change made to an instance.
    pub fn reset(&mut self, id: Id) -> Result<()> {
        if id.is_virtual() {
            return self.reset_layer(id);
        }
        let node = self.doc.need(id)?.clone();
        let instance = node.instance().ok_or("only an instance has overrides")?.clone();
        let main = self.doc.need(instance.main)?.clone();
        self.update(id, |n| {
            crate::scene::adopt(n, None, &main);
            n.size = main.size.map(|v| v * instance.scale);
            if let Some(instance) = n.extra_mut().instance.as_mut() {
                let instance = Arc::make_mut(instance);
                (instance.overrides, instance.assignments, instance.derived) = (Arc::from([]), Arc::from([]), Arc::from([]));
            }
        })?;
        // `update` noted the new look as a change of its own.
        self.write(id, false, |doc| {
            doc.update(id, |n| {
                if let Some(instance) = n.extra_mut().instance.as_mut() {
                    Arc::make_mut(instance).overrides = Arc::from([]);
                }
            })
        })
    }

    /// Drop the changes of one layer inside an instance.
    fn reset_layer(&mut self, id: Id) -> Result<()> {
        let from = self.scene.provenance(id).ok_or("the layer is no longer part of its instance")?;
        let path = self.spelled(&from.path);
        self.write(from.instance, false, |doc| {
            doc.update(from.instance, |n| {
                if let Some(instance) = n.extra_mut().instance.as_mut() {
                    let instance = Arc::make_mut(instance);
                    instance.overrides = instance.overrides.iter().filter(|o| !o.path.starts_with(&path)).cloned().collect();
                    instance.derived = Arc::from([]);
                }
            })
        })
    }

    /// Turn an instance into plain layers.
    pub fn detach(&mut self, id: Id) -> Result<Id> {
        self.real(id)?;
        let node = self.doc.need(id)?.clone();
        if node.instance().is_none() {
            return Err("only an instance can be detached".into());
        }
        let children = self.children(id);
        let mut made = Vec::new();
        for (index, child) in children.into_iter().enumerate() {
            // The parent cannot hold layers while it is an instance, so they wait beside it.
            made.push(self.materialize(child, node.parent, index)?);
        }
        self.update(id, |n| {
            n.kind = Kind::Frame;
            n.raw = None;
            n.extra_mut().instance = None;
        })?;
        for (index, child) in made.into_iter().enumerate() {
            self.place(child, id, index)?;
        }
        Ok(id)
    }

    /// Give a nested instance, taken out of its owner, the changes the owner made inside it.
    pub(super) fn collect_overrides(&mut self, id: Id, node: &mut Node) -> Result<()> {
        let from = self.scene.provenance(id).ok_or("the layer is no longer part of its instance")?;
        let path = self.spelled(&from.path);
        let holder = self.doc.need(from.instance)?.clone();
        let Some(outer) = holder.instance() else { return Ok(()) };
        for change in outer.overrides.iter().filter(|o| o.path.len() > path.len() && o.path.starts_with(&path)) {
            let rest: Arc<[Id]> = change.path[path.len()..].into();
            inherit::add_override(node, &rest, crate::kiwi::Fields::clone(&change.fields))?;
        }
        if let Some(instance) = node.extra_mut().instance.as_mut() {
            Arc::make_mut(instance).derived = Arc::from([]);
        }
        Ok(())
    }

    /// Show the layers of a frame in a slot of an instance. The instance gets a copy of them.
    pub fn fill_slot(&mut self, id: Id, def: Id, frame: Id) -> Result<()> {
        if self.node(frame)?.kind != Kind::Frame {
            return Err("a slot is filled with the layers of a frame".into());
        }
        let page = crate::api::shared_page(self)?;
        let copy = self.duplicate(frame, page, usize::MAX)?;
        self.update(copy, |n| n.extra_mut().fills_slot = true)?;
        self.assign(id, def, PropValue::slot(copy))
    }

    /// Set the value of a component property on an instance, by the property's definition.
    pub fn assign(&mut self, id: Id, def: Id, value: PropValue) -> Result<()> {
        let main = self.node(id)?.instance().ok_or("only an instance has component properties")?.main;
        let def = copy_of(self.doc, main, property_of(self.doc, main, def));
        self.update(id, |n| {
            if let Some(instance) = n.extra_mut().instance.as_mut() {
                let instance = Arc::make_mut(instance);
                instance.assignments = crate::scene::merged(&instance.assignments, &[Assignment { def, value }]);
                instance.derived = Arc::from([]);
            }
        })
    }
}

/// An instance of a component that is not in a document yet.
pub fn instance_of(main: &Node) -> Node {
    let mut node = Node::new(Kind::Instance, &main.name);
    crate::scene::adopt(&mut node, None, main);
    node.size = main.size;
    node.item_mut().aspect = main.item.aspect;
    node.extra_mut().instance = Some(Arc::new(Instance { main: main.id, scale: 1.0, ..Instance::default() }));
    node
}

/// Whether copying a layer by hand into `parent` gives an instance: a component does, except
/// beside its variants, where the copy is one more of them.
pub fn copies_as_instance(doc: &Document, id: Id, parent: Id) -> bool {
    let is_set = |id: Id| doc.get(id).and_then(|n| n.component()).is_some_and(|c| c.is_set);
    doc.get(id).is_some_and(|n| n.kind == Kind::Component) && !is_set(id) && !is_set(parent)
}

/// The set a variant belongs to.
pub fn set_of(doc: &Document, main: Id) -> Option<Id> {
    let parent = doc.get(doc.get(main)?.parent)?;
    parent.component().is_some_and(|c| c.is_set).then_some(parent.id)
}

/// The component whose properties a layer inside it can follow. Variants share those of their set.
pub fn owner_of(doc: &Document, id: Id) -> Option<Id> {
    let main = doc.ancestors(id).find(|n| n.kind == Kind::Component)?.id;
    Some(set_of(doc, main).unwrap_or(main))
}

/// What components stand for when all of their names say so already, each in its own way:
/// `Size=Large, State=Hover`.
fn spelled(doc: &Document, ids: &[Id]) -> Option<Vec<Vec<(String, String)>>> {
    let all: Vec<_> = ids.iter().map(|id| variant_values(doc, *id)).collect();
    let keys = |values: &[(String, String)]| values.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>();
    let is_whole = |(id, values): (&Id, &Vec<(String, String)>)| doc.get(*id).is_some_and(|n| n.name.split(',').count() == values.len());
    let alike = ids.iter().zip(&all).all(is_whole) && all.iter().all(|values| keys(values) == keys(&all[0]));
    let differ = all.iter().enumerate().all(|(i, values)| !all[..i].contains(values));
    (alike && differ).then_some(all)
}

/// Values of a variant as its name spells them: `Size=Large, State=Hover`.
pub fn variant_values(doc: &Document, id: Id) -> Vec<(String, String)> {
    let Some(node) = doc.get(id) else { return Vec::new() };
    let pair = |part: &str| part.split_once('=').map(|(k, v)| (k.trim().to_string(), v.trim().to_string()));
    node.name.split(',').filter_map(pair).collect()
}

/// The variant beside `main` that differs in one property, or the closest one that has it.
pub fn variant_with(doc: &Document, main: Id, name: &str, value: &str) -> Option<Id> {
    let now = variant_values(doc, main);
    let others = doc.children(set_of(doc, main)?).iter().map(|id| (*id, variant_values(doc, *id)));
    let has = |values: &[(String, String)]| values.iter().any(|(k, v)| k == name && v == value);
    let alike = |values: &[(String, String)]| values.iter().filter(|pair| now.contains(pair)).count();
    others.filter(|(_, values)| has(values)).max_by_key(|(_, values)| alike(values)).map(|(id, _)| id)
}

/// What a property goes by among those of its component: one that shares its name with an earlier one adds its id.
pub fn called(all: &[PropDef], def: &PropDef) -> String {
    let first = all.iter().find(|d| d.name == def.name);
    if first.is_none_or(|d| d.id == def.id) { def.name.to_string() } else { format!("{}#{}", def.name, def.id) }
}

/// The frame inside a component whose layers a property replaces.
pub fn slot_in(doc: &Document, main: Id, def: Id) -> Option<&Arc<Node>> {
    let shows = |n: &&Arc<Node>| n.extra.prop_refs.iter().any(|r| r.field == PropField::Slot && property_of(doc, main, r.def) == property_of(doc, main, def));
    doc.subtree(main).into_iter().filter_map(|id| doc.get(id)).find(shows)
}

/// Definitions an instance or component offers: those of its set for a variant.
pub fn definitions(doc: &Document, main: Id) -> Vec<PropDef> {
    let own = doc.get(main).and_then(|n| n.component().cloned());
    let set = set_of(doc, main).and_then(|id| doc.get(id)).and_then(|n| n.component().cloned());
    let from = |c: Option<Arc<Component>>| c.map_or_else(Vec::new, |c| c.props.to_vec());
    let mut out = from(set);
    for def in from(own) {
        if out.iter().all(|known| known.id != def.id && Some(known.id) != def.parent) {
            out.push(def);
        }
    }
    out
}
