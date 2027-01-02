//! Drawings that move. Every layer is looked at once, and at every moment only when it changes;
//! what was seen becomes parts with keyframes, which formats with animations write.

pub mod outline;
pub mod parts;
pub mod series;

use super::{Options, area_of, list, raster, walk::Walker};
use crate::{
    doc::Result,
    edit::Editor,
    id::Id,
    motion::{self, Field, Key, Pace, Reel, Track},
    node::{EffectKind, Kind, Node, Profile},
    render::Renderer,
};
use kurbo::{Affine, Point, Rect};
use list::Item;
use rustc_hash::{FxHashMap, FxHashSet};
use series::{JUMP, Score};

/// Looks at a movement in a second, and at pictures that have to be drawn anew.
const RATE: f64 = 60.0;
const PICTURES: f64 = 12.0;
/// Moments looked at, and things looked at in all of them together.
const MOMENTS: usize = 7_200;
const MOST: usize = 400_000;
/// How much more one drawing of a layer takes than its place.
const LOOK: usize = 8;

/// One layer over time.
#[derive(Default)]
pub struct Strip {
    /// Time, place, center and opacity.
    pub ways: Vec<(f64, Affine, Point, f32)>,
    /// What it draws itself.
    pub looks: Vec<(f64, list::Group)>,
}

pub struct Film {
    /// Seconds until it ends.
    pub end: f64,
    pub is_looping: bool,
    pub area: Rect,
    pub score: Score,
    /// From back to front.
    pub parts: Vec<parts::Part>,
}

/// What has to be looked at more than once.
struct Cast {
    id: Id,
    parent: Id,
    goes: bool,
    changes: bool,
}

pub fn shoot(ed: &mut Editor, renderer: &mut Renderer, ids: &[Id], options: &Options) -> Result<Film> {
    let reels = motion::reels(ed, ids);
    let moving: Vec<&Reel> = reels.iter().filter(|r| !r.is_still()).collect();
    let end = moving.iter().map(|r| r.duration).reduce(f64::max).unwrap_or(motion::DURATION);
    let tracks: FxHashMap<Id, &[Track]> = moving.iter().flat_map(|r| &r.layers).map(|(id, t)| (*id, t.as_slice())).collect();
    let score = score(&tracks, end);
    let times = moments(&tracks, &score, end)?;
    let roots = roots(ed, ids);
    let (cast, moves) = cast(ed, &roots, &tracks);
    let (goes, changes) = (cast.iter().filter(|c| c.goes).count(), cast.iter().filter(|c| c.changes).count());
    if times.len().saturating_mul(goes + changes * LOOK) > MOST {
        return Err("too much moves for too long to be saved as one animation; choose a smaller part of it".into());
    }
    let mut strips: FxHashMap<Id, Strip> = FxHashMap::default();
    let mut area: Option<Rect> = None;
    for (n, time) in times.iter().enumerate() {
        let time = *time;
        moving.iter().for_each(|reel| reel.pose(ed, time));
        let is_mark = score.marks.iter().any(|m| (m - time).abs() < 1e-9);
        for one in &cast {
            let strip = strips.entry(one.id).or_default();
            let Some(node) = ed.scene.node(&ed.doc, one.id) else { continue };
            if n == 0 || one.goes {
                let middle = Point::new(f64::from(node.size[0]) / 2.0, f64::from(node.size[1]) / 2.0);
                strip.ways.push((time, node.transform.affine(), middle, node.opacity));
            }
            let is_due = |strip: &Strip| match strip.looks.last() {
                Some((before, look)) if draws_picture(&look.items) => is_mark || (time * PICTURES).floor() > (before * PICTURES).floor(),
                _ => true,
            };
            if n == 0 || one.changes && is_due(strip) {
                let look = look(ed, renderer, &roots, &moves, one, &node).unwrap_or_default();
                strip.looks.push((time, look));
            }
        }
        if options.area.is_none() && is_mark {
            let now = area_of(ed, ids, options.cropped).ok();
            area = area.into_iter().chain(now).reduce(|a, b| a.union(b));
        }
        moving.iter().for_each(|reel| motion::release(ed, reel.layers.iter().map(|(id, _)| *id).collect()));
    }
    let area = options.area.or(area).ok_or("there is nothing visible to export")?;
    let builder = parts::Builder { strips: &strips, profile: ed.doc.profile(), end };
    let drawn = top(ed, renderer, ids, &roots, &moves);
    let mut list = builder.list(&[0.0], &[&drawn], end);
    if let Some(color) = options.background {
        let color = crate::color::within(color, ed.doc.profile(), Profile::Srgb).0.map(f64::from).to_vec();
        list.insert(0, parts::Part::Shape(Box::new(parts::Shape::plain(&area, color))));
    }
    Ok(Film { end, is_looping: moving.iter().any(|r| r.is_looping), area, score, parts: list })
}

fn draws_picture(items: &[Item]) -> bool {
    items.iter().any(|item| match item {
        Item::Picture(_) => true,
        Item::Group(g) => draws_picture(&g.items) || g.mask.as_ref().is_some_and(|m| draws_picture(&m.0)),
        _ => false,
    })
}

/// What a page or a layer inside it shows, with an empty group for every layer.
fn top(ed: &mut Editor, renderer: &mut Renderer, ids: &[Id], roots: &[Id], moves: &FxHashSet<Id>) -> Vec<Item> {
    let origin = ed.origin.clone();
    let space = raster::Space::of(&ed.doc);
    let mut walker = Walker { doc: &ed.doc, scene: &mut ed.scene, images: &*origin, renderer, roots, soft: true, detail: 2.0, space: &space, moving: Some(moves) };
    let mut out = Vec::new();
    for id in ids {
        if walker.doc.get(*id).is_some_and(|n| n.kind == Kind::Page) {
            out.extend(walker.children(*id, Affine::IDENTITY));
            continue;
        }
        let parent = walker.scene.parent(walker.doc, *id);
        let place = parent.map_or(Affine::IDENTITY, |p| walker.scene.world(walker.doc, p));
        let layer = list::Group { layer: Some(*id), ..list::Group::default() };
        out.push(Item::Group(Box::new(list::Group { place, items: vec![Item::Group(Box::new(layer))], ..list::Group::default() })));
    }
    out
}

/// What one layer draws itself at this moment.
fn look(ed: &mut Editor, renderer: &mut Renderer, roots: &[Id], moves: &FxHashSet<Id>, one: &Cast, node: &std::sync::Arc<Node>) -> Option<list::Group> {
    // Where a layer becomes a picture, its opacity must not be in that.
    let is_faint = node.opacity != 1.0 && node.effects.iter().any(|e| e.visible);
    let was_posed = is_faint && ed.scene.posed().contains(&one.id);
    if is_faint {
        ed.scene.pose(&ed.doc, one.id, Some(Node { opacity: 1.0, ..Node::clone(node) }.into()));
    }
    let origin = ed.origin.clone();
    let space = raster::Space::of(&ed.doc);
    let parent = ed.scene.world(&ed.doc, one.parent);
    let mut walker = Walker { doc: &ed.doc, scene: &mut ed.scene, images: &*origin, renderer, roots, soft: true, detail: 2.0, space: &space, moving: Some(moves) };
    let out = walker.layer(one.id, parent);
    if is_faint {
        ed.scene.pose(&ed.doc, one.id, was_posed.then(|| node.clone()));
    }
    if let Some(Item::Group(group)) = out { Some(*group) } else { None }
}

fn roots(ed: &Editor, ids: &[Id]) -> Vec<Id> {
    let is_page = |id: &Id| ed.doc.get(*id).is_some_and(|n| n.kind == Kind::Page);
    ids.iter().flat_map(|id| if is_page(id) { ed.doc.children(*id).to_vec() } else { vec![*id] }).collect()
}

/// Every layer that is drawn, and those something moves in.
fn cast(ed: &mut Editor, roots: &[Id], tracks: &FxHashMap<Id, &[Track]>) -> (Vec<Cast>, FxHashSet<Id>) {
    let mut found: Vec<(Id, Id, std::sync::Arc<Node>)> = Vec::new();
    let mut moves = FxHashSet::default();
    let mut stack: Vec<(Id, Id)> = Vec::new();
    for root in roots {
        let parent = ed.scene.parent(&ed.doc, *root).unwrap_or(*root);
        stack.push((*root, parent));
    }
    while let Some((id, parent)) = stack.pop() {
        let Some(node) = ed.scene.node(&ed.doc, id).filter(|n| n.visible) else { continue };
        if tracks.contains_key(&id) {
            let mut at = Some(id);
            while let Some(one) = at.filter(|one| moves.insert(*one)) {
                at = ed.scene.parent(&ed.doc, one);
            }
        }
        stack.extend(ed.scene.children(&ed.doc, id).into_iter().map(|child| (child, id)));
        found.push((id, parent, node));
    }
    let is_inside = |id: Id, parents: &FxHashMap<Id, Id>, of: &FxHashSet<Id>| std::iter::successors(parents.get(&id), |p| parents.get(p)).any(|p| of.contains(p));
    let parents: FxHashMap<Id, Id> = found.iter().map(|(id, parent, _)| (*id, *parent)).collect();
    let joined: FxHashSet<Id> = found.iter().filter(|(_, _, n)| n.kind == Kind::Boolean).map(|(id, ..)| *id).collect();
    let masks: FxHashSet<Id> = found.iter().filter(|(id, _, n)| n.mask.is_some() && moves.contains(id)).map(|(_, parent, _)| *parent).collect();
    let cast = found
        .into_iter()
        // What a boolean is made of is not drawn itself.
        .filter(|(id, ..)| !is_inside(*id, &parents, &joined))
        .map(|(id, parent, node)| {
            let own = tracks.get(&id).copied().unwrap_or_default();
            let is_way = |f: Field| matches!(f, Field::X | Field::Y | Field::Rotation | Field::ScaleX | Field::ScaleY | Field::Opacity);
            let shows = |kinds: &[EffectKind]| node.effects.iter().any(|e| e.visible && (kinds.is_empty() || kinds.contains(&e.kind)));
            let depends = moves.contains(&id) && (shows(&[]) || node.kind == Kind::Boolean || masks.contains(&id))
                || !tracks.is_empty() && shows(&[EffectKind::BackgroundBlur, EffectKind::Glass]);
            Cast { id, parent, goes: own.iter().any(|t| is_way(t.field) || matches!(t.field, Field::Width | Field::Height)), changes: depends || own.iter().any(|t| !is_way(t.field)) }
        })
        .collect();
    (cast, moves)
}

fn score(tracks: &FxHashMap<Id, &[Track]>, end: f64) -> Score {
    let keys = || tracks.values().flat_map(|t| t.iter()).flat_map(|t| &t.keys);
    let mut marks: Vec<f64> = keys().map(|k| k.time).filter(|t| *t < end).chain([0.0, end]).collect();
    marks.sort_by(f64::total_cmp);
    marks.dedup_by(|a, b| *a - *b < JUMP);
    let mut curves: Vec<[f64; 4]> = Vec::new();
    for curve in keys().filter_map(|k| k.pace.points()) {
        if !curves.contains(&curve) {
            curves.push(curve);
        }
    }
    Score { marks, curves }
}

/// When to look: at every keyframe, often while something moves, and on both sides of a jump.
fn moments(tracks: &FxHashMap<Id, &[Track]>, score: &Score, end: f64) -> Result<Vec<f64>> {
    let pairs = || tracks.values().flat_map(|t| t.iter()).flat_map(|t| t.keys.windows(2)).map(|w| (&w[0], &w[1])).filter(|(a, b)| a.value != b.value && a.time < end);
    let is_jump = |k: &Key| k.pace == Pace::Hold;
    let jumps = pairs().filter(|(_, b)| is_jump(b)).map(|(_, b)| b.time - JUMP).filter(|t| *t > 0.0 && *t < end);
    let mut frames = FxHashSet::default();
    for (a, b) in pairs().filter(|(_, b)| !is_jump(b)) {
        let (from, to) = ((a.time * RATE).ceil() as u64, (b.time.min(end) * RATE).floor() as u64);
        frames.extend(from..=to);
        if frames.len() > MOMENTS {
            return Err(format!("only {} seconds of movement can be saved as one animation", MOMENTS / RATE as usize));
        }
    }
    let mut out: Vec<f64> = score.marks.iter().copied().chain(jumps).chain(frames.into_iter().map(|f| f as f64 / RATE)).collect();
    out.sort_by(f64::total_cmp);
    // A keyframe is more exact than the look beside it.
    let is_mark = |t: f64| score.marks.iter().any(|m| (m - t).abs() < 1e-9);
    out.dedup_by(|b, a| {
        let is_same = *b - *a < JUMP * 0.5;
        if is_same && is_mark(*b) {
            *a = *b;
        }
        is_same
    });
    Ok(out)
}
