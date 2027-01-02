//! What instances take over from their main component, and how they remember their own changes.

use crate::{
    doc::{Document, Result},
    fields,
    id::Id,
    node::*,
};
use crate::kiwi::Fields;
use std::sync::Arc;

/// Fields an instance shares with the root of its component until it is changed itself.
fn is_look(key: &str) -> bool {
    let placement = key.starts_with("stackChild") || key == "stackPositioning" || key.starts_with("gridChild");
    let looks = [
        "fill", "stroke", "border", "miter", "dash", "effects", "corner", "rectangle", "opacity", "blend",
        "frameMask", "stack", "grid", "layoutGrids", "styleId", "variableConsumption",
    ];
    !placement && looks.iter().any(|start| key.starts_with(start))
}

/// Record a direct edit of an instance's root, which other programs read from its overrides.
/// `root` is the component as paths write it.
pub fn remember_root(before: &Node, after: &mut Node, root: Id) {
    let (Some(old), Some(new)) = (before.instance(), after.instance()) else { return };
    if old.main != new.main {
        return;
    }
    let mut fields = fields::diff(before, after, None, &mut crate::blobs::Blobs::default());
    fields.retain(|key, _| is_look(key));
    if !fields.is_empty() {
        let path = Arc::from([root]);
        let _ = add_override(after, &path, fields);
    }
}

/// Merge fields into the override at `path`.
pub fn add_override(holder: &mut Node, path: &Arc<[Id]>, fields: Fields) -> Result<()> {
    let instance = holder.extra_mut().instance.as_mut().ok_or("the layer is not part of an instance")?;
    let instance = Arc::make_mut(instance);
    let mut list = instance.overrides.to_vec();
    let at = list.iter().position(|o| o.path == *path);
    let mut merged = at.map_or_else(Fields::new, |at| Fields::clone(&list[at].fields));
    fields::lay_over(&mut merged, &fields);
    let change = Override { path: path.clone(), fields: Arc::new(merged) };
    match at {
        Some(at) => list[at] = change,
        None => list.push(change),
    }
    instance.overrides = list.into();
    // Cached sizes were computed without this change.
    instance.derived = Arc::from([]);
    Ok(())
}

/// Carry a change of a component's root over to an instance, except where the instance differs.
pub fn follow(node: &mut Node, old: &Node, new: &Node) {
    macro_rules! carry {
        ($to:expr, $from:expr, $now:expr, $($field:ident)+) => {
            $(if $to.$field == $from.$field && $from.$field != $now.$field {
                $to.$field = $now.$field.clone();
            })+
        };
    }
    carry!(node, old, new, fills strokes effects corners smoothing clips opacity blend);
    if old.stroke != new.stroke {
        carry!(node.stroke_mut(), old.stroke, new.stroke, weight align cap join miter dash sides takes_space);
    }
    match (&mut node.stack, &old.stack, &new.stack) {
        (Some(mine), Some(old), Some(new)) => {
            let mine = Arc::make_mut(mine);
            carry!(mine, old, new, axis gap counter_gap padding justify align lines_between wrap);
            carry!(mine, old, new, hug_primary hug_counter reverse_z grid);
        }
        (mine, old, new) if mine == old => *mine = new.clone(),
        _ => {}
    }
    let blank = Arc::default();
    let refs = |n: &Node| n.extra.styles.clone().unwrap_or_else(|| Arc::clone(&blank));
    let (before, after) = (refs(old), refs(new));
    if before != after {
        let mut mine = StyleRefs::clone(&refs(node));
        carry!(mine, before, after, fill stroke text effect grid);
        node.extra_mut().styles = Some(Arc::new(mine));
    }
    if node.extra.grids == old.extra.grids && old.extra.grids != new.extra.grids {
        node.extra_mut().grids = new.extra.grids.clone();
    }
    if node.extra.bindings == old.extra.bindings && old.extra.bindings != new.extra.bindings {
        node.extra_mut().bindings = new.extra.bindings.clone();
    }
    let scale = node.instance().map_or(1.0, |i| i.scale);
    let mut size = node.size;
    for axis in 0..2 {
        if (size[axis] - old.size[axis] * scale).abs() < 0.01 {
            size[axis] = new.size[axis] * scale;
        }
    }
    crate::scene::resize(node, size);
}

/// Point overrides at the layers of another component that have the same names.
pub fn carried(doc: &Document, overrides: &[Override], old: Id, new: Id) -> Arc<[Override]> {
    let name = |id: Id| doc.get(id).map(|n| n.name.clone());
    let find = |step: Id| -> Option<Id> {
        let source = doc.subtree(old).into_iter().find(|id| {
            doc.get(*id).is_some_and(|n| n.step() == step)
        })?;
        let mut names = vec![name(source)?];
        names.extend(doc.ancestors(source).take_while(|n| n.id != old).map(|n| n.name.clone()));
        let kind = doc.get(source)?.kind;
        let start = Some(new);
        let found = names.iter().rev().fold(start, |at, name| {
            doc.children(at?).iter().copied().find(|c| doc.get(*c).is_some_and(|n| n.name == *name))
        })?;
        (doc.get(found)?.kind == kind).then_some(found)
    };
    overrides
        .iter()
        .filter_map(|change| {
            let first = *change.path.first()?;
            let to = if doc.get(old).map_or(old, |n| n.step()) == first { new } else { find(first)? };
            let to = doc.get(to).map_or(to, |n| n.step());
            let path = std::iter::once(to).chain(change.path[1..].iter().copied()).collect();
            Some(Override { path, fields: change.fields.clone() })
        })
        .collect()
}
