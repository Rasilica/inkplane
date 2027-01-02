//! Layers that do nothing, and copies of components that are not instances.

use super::{Inspector, Severity};
use crate::{id::Id, node::*};
use rustc_hash::FxHashMap;
use serde_json::json;

fn draws(node: &Node) -> bool {
    let seen = |paints: &Paints| paints.iter().any(|p| p.visible && p.opacity > 0.0);
    seen(&node.fills) || seen(&node.strokes) || node.effects.iter().any(|e| e.visible)
}

impl Inspector<'_> {
    pub(super) fn leftovers(&mut self, index: usize) {
        let seen = &self.seen[index];
        if seen.id.is_virtual() || seen.parent.is_none() {
            return;
        }
        let (id, node) = (seen.id, seen.node.clone());
        let children = seen.children.len();
        let has_inside = !self.ed.doc.children(id).is_empty();
        let remove = Some(json!({"name": "delete_node", "args": {"id": id.to_string()}}));
        let message = if node.opacity == 0.0 {
            Some("the layer is fully transparent")
        } else if node.text().is_some_and(|t| t.characters.trim().is_empty()) {
            Some("the text is empty")
        } else if node.kind == Kind::Frame && !has_inside && !draws(&node) {
            Some("the frame is empty")
        } else if node.rect().area() == 0.0 && node.kind != Kind::Line && node.kind != Kind::Vector {
            Some("the layer has no size")
        } else {
            None
        };
        if let Some(message) = message {
            self.report("unneeded", Severity::Info, id, &node, None, message.into(), remove);
        } else if node.kind == Kind::Group && children == 1 && node.opacity == 1.0 && node.mask.is_none() && node.effects.is_empty() {
            let fix = json!({"name": "ungroup", "args": {"id": id.to_string()}});
            self.report("unneeded", Severity::Info, id, &node, None, "the group holds a single layer".into(), Some(fix));
        }
    }

    /// Frames built like a component but not linked to it.
    pub(super) fn copies(&mut self) {
        let mut known: FxHashMap<Text, (Id, Vec<Text>)> = FxHashMap::default();
        for node in self.ed.doc.nodes().filter(|n| n.kind == Kind::Component) {
            let inside = self.names_inside(node.id);
            if !inside.is_empty() {
                known.insert(node.name.clone(), (node.id, inside));
            }
        }
        if known.is_empty() {
            return;
        }
        for index in 0..self.seen.len() {
            let seen = &self.seen[index];
            if !seen.wanted || seen.id.is_virtual() || !matches!(seen.node.kind, Kind::Frame | Kind::Group) {
                continue;
            }
            let Some((main, inside)) = known.get(&seen.node.name) else { continue };
            if self.names_inside(seen.id) == *inside {
                let (id, node, main) = (seen.id, seen.node.clone(), *main);
                let message = "it looks like a component but is not an instance of it".into();
                self.report("component-copy", Severity::Warning, id, &node, Some(main), message, None);
            }
        }
    }

    fn names_inside(&self, id: Id) -> Vec<Text> {
        self.ed.doc.children(id).iter().filter_map(|c| self.ed.doc.get(*c)).map(|n| n.name.clone()).collect()
    }
}
