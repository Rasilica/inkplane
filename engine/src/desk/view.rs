//! What the window draws over the canvas, and which layer a click means.

use super::{Desk, area, matrix, point};
use crate::{
    api::{Args, find, list, show_box, show_color, type_name},
    board::is_whole,
    doc::Result,
    geometry::network::all_edges,
    id::Id,
    node::*,
    pick,
    scene::Redraw,
};
use kurbo::{Affine, PathEl, Point, Rect};
use serde_json::{Value, json};

/// Outlines drawn at most. A larger selection shows only the box around it.
const OUTLINES: usize = 300;
/// Names drawn over the canvas at most.
const LABELS: usize = 2000;
/// Layers looked through for layout guides at most, and frames shown with them.
const WALKED: usize = 50_000;
const GUIDED: usize = 500;

impl Desk {
    /// Version, page, selection and history, sent after every change.
    pub(super) fn state(&mut self) -> Value {
        let selection = self.session.selection.clone();
        let ids: Vec<String> = selection.iter().map(|id| self.show(*id)).collect();
        let outlines: Vec<Value> = selection.iter().take(OUTLINES).filter_map(|id| self.outline(*id)).collect();
        let ed = &mut self.session.ed;
        let around = selection.iter().map(|id| ed.scene.bounds(&ed.doc, *id)).reduce(|a, b| a.union(b));
        json!({
            "version": ed.doc.version(),
            "page": self.session.page.to_string(),
            "selection": ids,
            "outlines": outlines,
            "box": around.map(show_box),
            "undo": ed.doc.kept().0,
            "redo": ed.doc.kept().1,
            "frozen": ed.doc.check_open().is_err(),
            "wide": ed.doc.profile().is_wide(),
        })
    }

    /// A layer's box with the way it is turned.
    fn outline(&mut self, id: Id) -> Option<Value> {
        let world = self.world(id);
        let ed = &mut self.session.ed;
        let node = ed.scene.node(&ed.doc, id)?;
        let mut out = json!({"id": self.show(id), "type": type_name(&node), "matrix": matrix(world), "size": node.size});
        if node.locked {
            out["locked"] = true.into();
        }
        if id.is_virtual() {
            out["inside"] = true.into();
        }
        if let Some(kind) = crate::board::kind_of(&node) {
            out["board"] = kind.into();
        }
        if self.session.ed.doc.connector(id).is_some() {
            out["lines"] = lines(&node, world);
        }
        Some(out)
    }

    pub(super) fn boxes(&mut self, args: Args) -> Result<Value> {
        // Somebody else may have selected a layer that is not here any more.
        let ids: Vec<Id> = list(args.need("ids"), "ids")?
            .iter()
            .filter_map(|v| {
                let ed = &mut self.session.ed;
                find(&ed.doc, &mut ed.scene, v.as_str()?).ok()
            })
            .collect();
        Ok(ids.into_iter().take(OUTLINES).filter_map(|id| self.outline(id)).collect())
    }

    /// Parts of the page to draw again, or `all`.
    pub(super) fn damage(&mut self) -> Value {
        let page = self.session.page;
        let ed = &mut self.session.ed;
        match ed.scene.redraw(&ed.doc) {
            Redraw::Everything => "all".into(),
            Redraw::Boxes(list) => list.into_iter().filter(|(at, _)| *at == page).map(|(_, area)| show_box(area)).collect(),
        }
    }

    /// Box around everything on the page.
    pub(super) fn page_box(&mut self) -> Value {
        let page = self.session.page;
        let ed = &mut self.session.ed;
        let ink = ed.scene.extent(&ed.doc, page).ink;
        if ink.area() > 0.0 { json!({"box": show_box(ink)}) } else { Value::Null }
    }

    /// The layers directly in front of and behind a layer.
    pub(super) fn siblings(&mut self, args: Args) -> Result<Value> {
        let id = self.id(args, "id")?;
        let ed = &mut self.session.ed;
        let parent = ed.scene.parent(&ed.doc, id).ok_or("the layer has no parent")?;
        let all = ed.scene.children(&ed.doc, parent);
        let at = all.iter().position(|c| *c == id).ok_or("the layer is not in its parent")?;
        let show = |at: Option<usize>| at.and_then(|at| all.get(at)).map(|id| self.show(*id));
        Ok(json!({"front": show(at.checked_add(1)), "back": show(at.checked_sub(1))}))
    }

    /// Select from the selection: ALL beside it, those ALIKE on the page, what is INSIDE it, or
    /// the NEXT or PREVIOUS one beside it.
    pub(super) fn select(&mut self, args: Args) -> Result<Value> {
        let crate::api::Session { page, selection, ed, .. } = &mut self.session;
        let first = selection.first().copied();
        let parent = first.and_then(|id| ed.scene.parent(&ed.doc, id)).unwrap_or(*page);
        let kind = first.and_then(|id| ed.scene.node(&ed.doc, id)).map(|n| type_name(&n));
        let what = args.text("what")?;
        let around = match (what, first) {
            ("ALIKE", Some(_)) => ed.doc.subtree(*page).into_iter().filter(|id| id != page).collect(),
            ("INSIDE", Some(id)) => ed.scene.children(&ed.doc, id),
            ("ALL", _) | ("NEXT" | "PREVIOUS", Some(_)) => ed.scene.children(&ed.doc, parent),
            ("ALIKE" | "INSIDE" | "NEXT" | "PREVIOUS", None) => Vec::new(),
            _ => return Err("select takes ALL, ALIKE, INSIDE, NEXT or PREVIOUS".into()),
        };
        let mut is_free = |id: &Id| ed.scene.node(&ed.doc, *id).is_some_and(|n| n.visible && !n.locked && (what != "ALIKE" || Some(type_name(&n)) == kind));
        let mut found: Vec<Id> = around.into_iter().filter(|id| Some(*id) == first || is_free(id)).collect();
        if let Some(by) = match what { "NEXT" => Some(1), "PREVIOUS" => Some(found.len().saturating_sub(1)), _ => None } {
            // The first in the list is the one at the back, so going on means going to the front.
            let at = found.iter().position(|id| Some(*id) == first).unwrap_or(0);
            found = found.get((at + by) % found.len().max(1)).copied().into_iter().collect();
        }
        if !found.is_empty() {
            *selection = found;
        }
        Ok(json!({"count": selection.len()}))
    }

    /// Names of the frames on the page and where they stand.
    pub(super) fn labels(&mut self) -> Value {
        let page = self.session.page;
        let ed = &mut self.session.ed;
        let statuses = crate::status::list(&ed.doc);
        let mut out = Vec::new();
        let mut queue = ed.doc.children(page).to_vec();
        while let Some(id) = queue.pop().filter(|_| out.len() < LABELS) {
            let Some(node) = ed.doc.get(id).cloned().filter(|n| n.visible) else { continue };
            if !matches!(node.kind, Kind::Frame | Kind::Component | Kind::Instance | Kind::Section) || is_whole(&node) {
                continue;
            }
            if node.kind == Kind::Section {
                queue.extend(ed.doc.children(id));
            }
            let area = ed.scene.bounds(&ed.doc, id);
            let mut label = json!({"id": id.to_string(), "name": &*node.name, "type": type_name(&node), "box": show_box(area)});
            if let Some(status) = crate::status::shown(&ed.doc, &node, &statuses) {
                label["status"] = status;
            }
            out.push(label);
        }
        out.into()
    }

    /// Frames of the page with layout guides, and where the guides lie in them.
    pub(super) fn layout_grids(&mut self) -> Value {
        let page = self.session.page;
        let ed = &mut self.session.ed;
        let has = |n: &Node| !n.extra.grids.is_empty() || n.extra.styles.as_ref().is_some_and(|s| s.grid.is_some());
        let holders: Vec<Id> = ed.doc.nodes().filter(|n| has(n)).map(|n| n.id).collect();
        if holders.is_empty() {
            return json!([]);
        }
        // Looking into every instance is slow, so only when a component has guides inside.
        let in_parts = holders.iter().any(|id| crate::edit::owner_of(&ed.doc, *id).is_some_and(|owner| owner != *id));
        let (mut queue, mut walked, mut found) = (vec![page], 0, Vec::new());
        while let Some(id) = queue.pop().filter(|_| walked < WALKED && found.len() < GUIDED) {
            walked += 1;
            let Some(node) = ed.scene.node(&ed.doc, id).filter(|n| n.visible) else { continue };
            if node.extra.grids.iter().any(|g| g.visible) {
                found.push((id, node.clone()));
            }
            if node.kind != Kind::Instance || in_parts {
                queue.extend(ed.scene.children(&ed.doc, id));
            }
        }
        let one = |grid: &LayoutGrid, size| {
            let stripes: Vec<_> = grid.stripes(size).into_iter().map(|(across, start, end)| json!([u8::from(!across), start, end])).collect();
            json!({"color": show_color(grid.color), "stripes": stripes})
        };
        let frames = found.into_iter().map(|(id, node)| {
            let grids: Vec<_> = node.extra.grids.iter().filter(|g| g.visible).map(|g| one(g, node.size)).collect();
            json!({"id": self.show(id), "matrix": matrix(self.world(id)), "size": node.size, "grids": grids})
        });
        frames.collect()
    }

    /// Prototype connections that begin on the page.
    pub(super) fn links(&mut self) -> Value {
        let page = self.session.page;
        let ed = &mut self.session.ed;
        let from: Vec<Id> = ed.doc.subtree(page).into_iter().filter(|id| ed.doc.get(*id).is_some_and(|n| !n.extra.reactions.is_empty())).collect();
        let mut out = Vec::new();
        for id in from {
            let Some(node) = ed.doc.get(id).cloned() else { continue };
            let start = show_box(ed.scene.bounds(&ed.doc, id));
            for (index, reaction) in node.extra.reactions.iter().enumerate() {
                let Some(target) = reaction.target.filter(|t| ed.doc.page_of(*t) == Some(page)) else { continue };
                let end = show_box(ed.scene.bounds(&ed.doc, target));
                out.push(json!({"id": id.to_string(), "index": index, "target": target.to_string(), "from": start, "to": end}));
            }
        }
        out.into()
    }

    /// The layer a click selects. A plain click takes a layer beside the selected one or directly
    /// inside a frame on the page, `enter` goes one level into the selection, `deep` all the way.
    pub(super) fn pick(&mut self, args: Args) -> Result<Value> {
        let at = point(args, "at")?;
        let slack = args.maybe_number("slack")?.map_or(0.0, f64::from);
        let page = self.session.page;
        let path = pick::path_at(&mut self.session.ed, page, at, slack);
        let selection = self.session.selection.clone();
        let found = self.meant(&path, &selection, args.flag("deep")?, args.flag("enter")?);
        let Some(id) = found else { return Ok(json!({"id": null})) };
        let outline = self.outline(id);
        let path: Vec<String> = path.iter().map(|id| self.show(*id)).collect();
        Ok(json!({"id": self.show(id), "outline": outline, "path": path}))
    }

    /// The layer of a path that a click at its end is meant for.
    pub(super) fn meant(&mut self, path: &[Id], selection: &[Id], deep: bool, enter: bool) -> Option<Id> {
        let last = *path.last()?;
        if deep {
            return Some(last);
        }
        let at = |id: &Id| path.iter().position(|p| p == id);
        if let Some(level) = selection.iter().filter_map(at).max().filter(|_| enter) {
            // A note is written on as a whole.
            let is_note = self.session.ed.doc.get(path[level]).is_some_and(|n| is_whole(n));
            return Some(path.get(level + usize::from(!is_note)).copied().unwrap_or(last));
        }
        let ed = &mut self.session.ed;
        // Beside the selection: below the innermost layer that also holds something selected.
        let mut beside = None;
        for id in selection {
            let mut up = ed.scene.parent(&ed.doc, *id);
            while let Some(parent) = up {
                if let Some(level) = at(&parent) {
                    beside = beside.max(Some(level + 1));
                    break;
                }
                up = ed.scene.parent(&ed.doc, parent);
            }
        }
        // Frames on the page and sections are places to work in, not things to grab.
        let is_place = |id: Id| ed.doc.get(id).is_some_and(|n| match n.kind {
            Kind::Section => true,
            Kind::Frame => !is_whole(n) && ed.doc.get(n.parent).is_some_and(|p| matches!(p.kind, Kind::Page | Kind::Section)),
            _ => false,
        });
        let first = path.iter().position(|id| !is_place(*id)).unwrap_or(path.len() - 1);
        let level = beside.map_or(first, |level| level.max(first)).min(path.len() - 1);
        let is_selected = |id: &Id| selection.contains(id);
        // A selected layer keeps what is dragged, unless something inside it was meant.
        Some(path[..=level].iter().rev().find(|id| is_selected(id)).copied().unwrap_or(path[level]))
    }

    /// Layers a selection box touches.
    pub(super) fn marquee(&mut self, args: Args) -> Result<Value> {
        let page = self.session.page;
        let found = pick::inside(&mut self.session.ed, page, area(args, "area")?);
        self.session.selection = if args.flag("add")? {
            let mut all = self.ids(args, "with")?;
            all.extend(found.iter().filter(|id| !all.contains(id)).copied().collect::<Vec<_>>());
            all
        } else {
            found
        };
        Ok(json!({"count": self.session.selection.len()}))
    }

    /// The innermost frame under a point that can take layers, leaving out what is being moved.
    pub(super) fn frame_at(&mut self, at: Point, moving: &[Id]) -> Id {
        let moving: rustc_hash::FxHashSet<Id> = moving.iter().copied().collect();
        let mut inside = self.session.page;
        let mut holder = inside;
        let mut at = at;
        loop {
            let ed = &mut self.session.ed;
            let below = ed.doc.children(inside).iter().rev().find_map(|id| {
                let node = ed.doc.get(*id)?;
                let holds = matches!(node.kind, Kind::Frame | Kind::Component | Kind::Section | Kind::Group);
                if !holds || is_whole(node) || !node.visible || node.locked || moving.contains(id) {
                    return None;
                }
                let affine = node.transform.affine();
                let local = (affine.determinant().abs() > 1e-12).then(|| affine.inverse() * at)?;
                let area = Rect::new(0.0, 0.0, node.size[0].into(), node.size[1].into());
                area.contains(local).then_some((*id, local, node.kind != Kind::Group))
            });
            let Some((id, local, takes)) = below else { return holder };
            if takes {
                holder = id;
            }
            (inside, at) = (id, local);
        }
    }
}

/// The parts of a line as points on the page.
fn lines(node: &Node, world: Affine) -> Value {
    let Shape::Vector(net) = &node.shape else { return Value::Null };
    let path = all_edges(net, node.rect().size(), node.corners[0].into());
    let mut parts: Vec<Vec<[f64; 2]>> = Vec::new();
    kurbo::flatten(world * &path, 0.5, |step| match step {
        PathEl::MoveTo(p) => parts.push(vec![[p.x, p.y]]),
        PathEl::LineTo(p) => parts.last_mut().into_iter().for_each(|part| part.push([p.x, p.y])),
        _ => {}
    });
    json!(parts)
}
