//! Component properties as files keep them: a set defines them, and every variant has a copy of each,
//! which its layers follow and its instances set.

use super::{Round, Tx, owner_of, set_of};
use crate::{
    doc::{Document, Result},
    id::Id,
    node::*,
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

/// The property of the set that a variant's copy stands for, or `def` itself.
pub fn property_of(doc: &Document, main: Id, def: Id) -> Id {
    let copy = doc.get(main).and_then(|n| n.component()?.props.iter().find(|p| p.id == def)?.parent);
    copy.unwrap_or(def)
}

/// What an instance of `main` calls a property: a variant has a copy of those of its set.
pub fn copy_of(doc: &Document, main: Id, def: Id) -> Id {
    let copy = doc.get(main).and_then(|n| Some(n.component()?.props.iter().find(|p| p.parent == Some(def))?.id));
    copy.unwrap_or(def)
}

/// Values given to the properties of one component, for those another one has too.
pub fn reassigned(doc: &Document, given: &[Assignment], old: Id, new: Id) -> Arc<[Assignment]> {
    let (from, to) = (super::definitions(doc, old), super::definitions(doc, new));
    let carried = given.iter().filter_map(|a| {
        let id = property_of(doc, old, a.def);
        let Some(def) = from.iter().find(|d| d.id == id) else { return Some(a.clone()) };
        let twin = to.iter().find(|d| d.id == id).or_else(|| to.iter().find(|d| d.name == def.name && d.kind == def.kind))?;
        Some(Assignment { def: copy_of(doc, new, twin.id), value: a.value.clone() })
    });
    carried.collect()
}

/// Give the properties of copied components ids of their own, also where the copies refer to them.
pub fn renumber<'a>(nodes: impl Iterator<Item = &'a mut Node>, fresh: &FxHashMap<Id, Id>) {
    let to = |id: Id| fresh.get(&id).copied().unwrap_or(id);
    for node in nodes {
        let has_props = node.component().is_some_and(|c| !c.props.is_empty());
        if has_props && let Some(component) = node.extra_mut().component.as_mut().map(Arc::make_mut) {
            component.props = component.props.iter().map(|p| PropDef { id: to(p.id), parent: p.parent.map(to), ..p.clone() }).collect();
            component.variant = component.variant.iter().map(|(def, value)| (to(*def), value.clone())).collect();
        }
        if !node.extra.prop_refs.is_empty() {
            let refs = node.extra.prop_refs.iter().map(|r| PropRef { def: to(r.def), ..*r }).collect();
            node.extra_mut().prop_refs = refs;
        }
        if node.instance().is_some_and(|i| !i.assignments.is_empty())
            && let Some(instance) = node.extra_mut().instance.as_mut().map(Arc::make_mut)
        {
            instance.assignments = instance.assignments.iter().map(|a| Assignment { def: to(a.def), value: a.value.clone() }).collect();
        }
    }
}

impl Tx<'_> {
    /// Bring the variants of every set changed in this round in line with it.
    pub(super) fn share_props(&mut self, round: &Round) -> Result<()> {
        let mut sets: Vec<Id> = Vec::new();
        for change in round.values().map(|e| &e.change) {
            let Some(node) = &change.after else { continue };
            let props = |n: &Node| n.component().map(|c| c.props.clone());
            let refs = |n: &Node| n.extra.prop_refs.clone();
            let is_same = match &change.before {
                Some(old) => old.parent == node.parent && props(old) == props(node) && refs(old) == refs(node),
                None => props(node).is_none() && refs(node).is_empty(),
            };
            if !is_same {
                let own = node.component().filter(|c| c.is_set).map(|_| node.id);
                sets.extend(own.or_else(|| set_of(self.doc, node.id)).or_else(|| owner_of(self.doc, node.id)));
            }
            if !is_same && node.kind == Kind::Component && set_of(self.doc, node.id).is_none() {
                self.own_props(node.id)?;
            }
        }
        sets.sort_unstable();
        sets.dedup();
        sets.into_iter().try_for_each(|set| self.share_props_of(set))
    }

    /// A variant taken out of its set defines the properties it had from it.
    fn own_props(&mut self, id: Id) -> Result<()> {
        let Some(component) = self.doc.get(id).and_then(|n| n.component().cloned()) else { return Ok(()) };
        if component.props.iter().all(|p| p.parent.is_none()) {
            return Ok(());
        }
        let known: Vec<PropDef> = self.doc.nodes().filter_map(|n| n.component()).filter(|c| c.is_set).flat_map(|c| c.props.to_vec()).collect();
        let own = |p: &PropDef| match known.iter().find(|k| Some(k.id) == p.parent) {
            Some(def) => PropDef { id: p.id, parent: None, ..def.clone() },
            None => p.clone(),
        };
        let props: Arc<[PropDef]> = component.props.iter().map(own).collect();
        self.update(id, |n| {
            if let Some(component) = n.extra_mut().component.as_mut().map(Arc::make_mut) {
                component.props = props;
            }
        })
    }

    fn share_props_of(&mut self, set: Id) -> Result<()> {
        let Some(component) = self.doc.get(set).and_then(|n| n.component().cloned()).filter(|c| c.is_set) else { return Ok(()) };
        let mut props = component.props.to_vec();
        for variant in self.doc.children(set).to_vec() {
            let Some(own) = self.doc.get(variant).filter(|n| n.kind == Kind::Component).and_then(|n| n.component().cloned()) else { continue };
            let mut copies: Vec<PropDef> = Vec::with_capacity(own.props.len());
            let mut gone: FxHashSet<Id> = FxHashSet::default();
            for def in own.props.iter() {
                let known = |p: &&PropDef| Some(p.id) == def.parent || def.parent.is_none() && p.name == def.name && p.kind == def.kind;
                let found = props.iter().find(known).map(|p| p.id);
                let parent = match found {
                    Some(id) => id,
                    None if def.parent.is_some() => {
                        gone.insert(def.id);
                        continue;
                    }
                    None => {
                        let last = props.iter().map(|p| p.order.clone()).max();
                        let order = crate::order::between(last.as_deref(), None).into();
                        props.push(PropDef { id: self.doc.new_id(), order, ..def.clone() });
                        props[props.len() - 1].id
                    }
                };
                copies.push(copy(def.id, parent));
            }
            self.write_copies(variant, &props, copies, &own.props, &gone)?;
        }
        if *props != *component.props {
            self.update(set, |n| {
                if let Some(component) = n.extra_mut().component.as_mut().map(Arc::make_mut) {
                    component.props = props.clone().into();
                }
            })?;
            // A property one variant brought along is one of the others too.
            return self.share_props_of(set);
        }
        Ok(())
    }

    /// Complete the copies of a variant and tie its layers to them.
    fn write_copies(&mut self, variant: Id, props: &[PropDef], mut copies: Vec<PropDef>, old: &[PropDef], gone: &FxHashSet<Id>) -> Result<()> {
        for def in props.iter().filter(|p| p.kind != PropKind::Variant) {
            if copies.iter().all(|c| c.parent != Some(def.id)) {
                copies.push(copy(self.doc.new_id(), def.id));
            }
        }
        if *copies != *old {
            self.update(variant, |n| {
                if let Some(component) = n.extra_mut().component.as_mut().map(Arc::make_mut) {
                    component.props = copies.clone().into();
                }
            })?;
        }
        let own: FxHashMap<Id, Id> = copies.iter().filter_map(|c| Some((c.parent?, c.id))).collect();
        for id in self.doc.subtree(variant) {
            let Some(node) = self.doc.get(id).filter(|n| !n.extra.prop_refs.is_empty()) else { continue };
            let refs: Arc<[PropRef]> = node.extra.prop_refs.iter().filter(|r| !gone.contains(&r.def)).map(|r| PropRef { def: own.get(&r.def).copied().unwrap_or(r.def), ..*r }).collect();
            if refs != node.extra.prop_refs {
                self.update(id, |n| n.extra_mut().prop_refs = refs)?;
            }
        }
        Ok(())
    }
}

fn copy(id: Id, parent: Id) -> PropDef {
    PropDef { id, name: "".into(), kind: PropKind::default(), value: None, order: "".into(), parent: Some(parent) }
}
