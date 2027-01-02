//! Mind maps: topics stand beside the one they belong to, and go with it.

use super::topic_of;
use crate::{
    doc::Result,
    edit::{Round, Tx},
    id::Id,
    node::*,
};
use rustc_hash::{FxHashMap, FxHashSet};

/// Between a topic and those that belong to it, and between these.
const ACROSS: f64 = 72.0;
const BETWEEN: f64 = 16.0;

/// The topics that belong to each one.
type Family = FxHashMap<Id, Vec<Id>>;

impl Tx<'_> {
    /// Follow topics that were moved, resized, added or removed in this round.
    pub(crate) fn keep_topics(&mut self, round: &Round) -> Result<()> {
        let is_topic = |n: &&std::sync::Arc<Node>| !n.extra.own.is_empty() && topic_of(n).is_some();
        let mut again: Vec<Id> = Vec::new();
        for entry in round.values() {
            let change = &entry.change;
            let sides = [change.before.as_ref().filter(is_topic), change.after.as_ref().filter(is_topic)];
            match sides {
                [None, None] => {}
                [Some(old), _] if change.after.is_none() => {
                    self.drop_topic(old)?;
                    again.extend(topic_of(old).flatten());
                }
                [Some(old), Some(new)] if old.size == new.size && old.parent == new.parent && topic_of(old) == topic_of(new) => {
                    let by = [new.transform.x() - old.transform.x(), new.transform.y() - old.transform.y()];
                    if !entry.laid && by != [0.0; 2] {
                        self.take_along(new, by, round)?;
                    }
                }
                [None, Some(_)] if entry.laid => {}
                _ => again.push(change.id),
            }
        }
        let mut done = FxHashSet::default();
        for id in again {
            if let Some(root) = self.root_topic(id).filter(|root| done.insert(*root)) {
                self.arrange_topics(root)?;
            }
        }
        Ok(())
    }

    /// The first topic of the map `id` is in.
    pub fn root_topic(&self, id: Id) -> Option<Id> {
        let mut seen = FxHashSet::default();
        let mut at = id;
        let parent = self.doc.get(id)?.parent;
        while seen.insert(at) {
            match topic_of(self.doc.get(at)?)?.filter(|of| self.doc.get(*of).is_some_and(|n| n.parent == parent && topic_of(n).is_some())) {
                Some(of) => at = of,
                None => return Some(at),
            }
        }
        None
    }

    fn family(&self, parent: Id) -> Family {
        let mut out = Family::default();
        for id in self.doc.children(parent) {
            if let Some(of) = self.doc.get(*id).and_then(|n| topic_of(n)).flatten() {
                out.entry(of).or_default().push(*id);
            }
        }
        out
    }

    /// Topics below `id`, without itself.
    pub fn topics_under(&self, id: Id) -> Vec<Id> {
        let Some(node) = self.doc.get(id) else { return Vec::new() };
        under(&self.family(node.parent), id)
    }

    /// What belonged to a removed topic goes too, with the lines that led there.
    fn drop_topic(&mut self, gone: &Node) -> Result<()> {
        let is_free = |id: Id| self.doc.get(id).is_none_or(|n| topic_of(n).is_some());
        let joins = |line: &super::Connector| line.joins(gone.id) && line.ends.iter().flatten().all(|j| is_free(j.node));
        let lines: Vec<Id> = self.doc.connectors().filter(|(_, line)| joins(line)).map(|(id, _)| id).collect();
        for id in lines.into_iter().chain(under(&self.family(gone.parent), gone.id)) {
            if self.doc.get(id).is_some() {
                self.remove(id)?;
            }
        }
        Ok(())
    }

    fn take_along(&mut self, moved: &Node, by: [f64; 2], round: &Round) -> Result<()> {
        for id in under(&self.family(moved.parent), moved.id) {
            // It was selected as well.
            if round.get(&id).is_some_and(|e| !e.laid) {
                continue;
            }
            self.write(id, true, |doc| doc.update(id, |n| n.transform = n.transform.moved_to(n.transform.x() + by[0], n.transform.y() + by[1])))?;
        }
        Ok(())
    }

    /// Put every topic of a map in its place. Their order comes from where they stand.
    pub fn arrange_topics(&mut self, root: Id) -> Result<()> {
        let parent = self.doc.need(root)?.parent;
        let mut family = self.family(parent);
        let boxes: FxHashMap<Id, kurbo::Rect> = std::iter::once(root)
            .chain(under(&family, root))
            .filter_map(|id| Some((id, self.doc.get(id)?)))
            .map(|(id, n)| (id, n.transform.affine().transform_rect_bbox(n.rect())))
            .collect();
        let middle = |id: &Id| boxes.get(id).map_or(0.0, |r| r.center().y);
        family.values_mut().for_each(|list| list.sort_by(|a, b| middle(a).total_cmp(&middle(b))));
        let Some(home) = boxes.get(&root).copied() else { return Ok(()) };
        let (left, right): (Vec<Id>, Vec<Id>) = family.remove(&root).unwrap_or_default().into_iter().partition(|id| boxes.get(id).is_some_and(|r| r.center().x < home.center().x));
        let mut tree = Arranged { family, boxes, heights: FxHashMap::default(), places: Vec::new() };
        for (list, side) in [(left, -1.0), (right, 1.0)] {
            tree.stand(&list, home, side);
        }
        for (id, x, y) in tree.places {
            let now = self.doc.need(id)?.transform;
            if (now.x() - x).abs() > 1e-3 || (now.y() - y).abs() > 1e-3 {
                self.write(id, true, |doc| doc.update(id, |n| n.transform = n.transform.moved_to(x, y)))?;
            }
        }
        Ok(())
    }
}

fn under(family: &Family, id: Id) -> Vec<Id> {
    let mut out = Vec::new();
    let mut seen = FxHashSet::from_iter([id]);
    let mut queue = vec![id];
    while let Some(at) = queue.pop() {
        for id in family.get(&at).into_iter().flatten().filter(|id| seen.insert(**id)) {
            out.push(*id);
            queue.push(*id);
        }
    }
    out
}

struct Arranged {
    family: Family,
    boxes: FxHashMap<Id, kurbo::Rect>,
    heights: FxHashMap<Id, f64>,
    places: Vec<(Id, f64, f64)>,
}

impl Arranged {
    /// Room a topic takes with everything that belongs to it.
    fn height(&mut self, id: Id) -> f64 {
        if let Some(known) = self.heights.get(&id) {
            return *known;
        }
        let own = self.boxes.get(&id).map_or(0.0, |r| r.height());
        // Topics that belong to each other in a circle end here.
        self.heights.insert(id, own);
        let inside = self.family.get(&id).cloned().unwrap_or_default();
        let all = self.total(&inside).max(own);
        self.heights.insert(id, all);
        all
    }

    fn total(&mut self, list: &[Id]) -> f64 {
        list.iter().map(|id| self.height(*id)).sum::<f64>() + BETWEEN * list.len().saturating_sub(1) as f64
    }

    /// Stack topics beside the one at `home`.
    fn stand(&mut self, list: &[Id], home: kurbo::Rect, side: f64) {
        let mut top = home.center().y - self.total(list) / 2.0;
        for id in list {
            let room = self.height(*id);
            let Some(size) = self.boxes.get(id).map(|r| r.size()) else { continue };
            let x = if side > 0.0 { home.x1 + ACROSS } else { home.x0 - ACROSS - size.width };
            let y = top + (room - size.height) / 2.0;
            self.places.push((*id, x, y));
            let inside = self.family.remove(id).unwrap_or_default();
            self.stand(&inside, kurbo::Rect::from_origin_size((x, y), size), side);
            top += room + BETWEEN;
        }
    }
}
