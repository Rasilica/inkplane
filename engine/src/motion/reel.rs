//! Everything that moves in one frame, ready to be shown at any moment.

use super::{DURATION, TIMELINE, Track, Val, posed, tracks_of};
use crate::{doc::Document, edit::Editor, id::Id, node::Kind, scene::Scene};
use serde_json::{Map, Value, json};

/// Layers looked through at most.
const MOST: usize = 50_000;

/// The frame on the page, or in a section, that a layer moves in.
pub fn frame_of(doc: &Document, scene: &mut Scene, id: Id) -> Option<Id> {
    let mut at = id;
    loop {
        let parent = scene.parent(doc, at)?;
        if doc.get(parent).is_some_and(|n| matches!(n.kind, Kind::Page | Kind::Section)) {
            let kind = scene.node(doc, at)?.kind;
            return matches!(kind, Kind::Frame | Kind::Component | Kind::Instance | Kind::Group).then_some(at);
        }
        at = parent;
    }
}

/// The frames around these layers, or all on a page.
pub fn reels(ed: &mut Editor, ids: &[Id]) -> Vec<Reel> {
    let is_page = |ed: &Editor, id: &Id| ed.doc.get(*id).is_some_and(|n| matches!(n.kind, Kind::Page | Kind::Section));
    let mut frames: Vec<Id> = Vec::new();
    for id in ids {
        let found = if is_page(ed, id) { ed.doc.children(*id).to_vec() } else { frame_of(&ed.doc, &mut ed.scene, *id).into_iter().collect() };
        frames.extend(found.into_iter().filter(|f| !frames.contains(f)).collect::<Vec<_>>());
    }
    frames.into_iter().map(|frame| Reel::of(ed, frame)).collect()
}

/// Show the frames around these layers, or all on a page, as they are at `time`. The layers that
/// were posed for it are given back to [`release`].
pub fn hold(ed: &mut Editor, ids: &[Id], time: f64) -> Vec<Id> {
    let reels = reels(ed, ids);
    reels.iter().for_each(|reel| reel.pose(ed, time));
    reels.into_iter().flat_map(|reel| reel.layers).map(|(id, _)| id).collect()
}

pub fn release(ed: &mut Editor, posed: Vec<Id>) {
    for id in posed {
        ed.scene.pose(&ed.doc, id, None);
    }
}

#[derive(Debug, Clone)]
pub struct Reel {
    pub root: Id,
    /// Seconds until it ends.
    pub duration: f64,
    pub is_looping: bool,
    pub starts_alone: bool,
    /// Layers with their tracks, from back to front.
    pub layers: Vec<(Id, Vec<Track>)>,
}

impl Reel {
    /// What moves in a frame, which may be nothing.
    pub fn of(ed: &mut Editor, root: Id) -> Self {
        let mut layers = Vec::new();
        let (mut stack, mut seen) = (vec![root], 0);
        while let Some(id) = stack.pop() {
            let Some(node) = ed.scene.node(&ed.doc, id).filter(|_| seen < MOST) else { continue };
            seen += 1;
            let tracks = tracks_of(&node);
            if !tracks.is_empty() {
                layers.push((id, tracks));
            }
            stack.extend(ed.scene.children(&ed.doc, id).into_iter().rev());
        }
        let own = ed.scene.node(&ed.doc, root).and_then(|n| n.own(TIMELINE)).unwrap_or(Value::Null);
        let end = layers.iter().flat_map(|(_, t)| t).map(Track::end).fold(DURATION, f64::max);
        let flag = |key: &str| own[key].as_bool().unwrap_or(true);
        Self { root, duration: own["duration"].as_f64().unwrap_or(end), is_looping: flag("loop"), starts_alone: flag("autoplay"), layers }
    }

    pub fn is_still(&self) -> bool {
        self.layers.is_empty()
    }

    /// The moment of the frame `seconds` after it began to play.
    pub fn moment(&self, seconds: f64) -> f64 {
        if self.is_looping { seconds.rem_euclid(self.duration) } else { seconds.clamp(0.0, self.duration) }
    }

    /// Show every layer as it is at `time`, on top of what it is posed as.
    pub fn pose(&self, ed: &mut Editor, time: f64) {
        for (id, tracks) in &self.layers {
            if let Some(node) = ed.scene.node(&ed.doc, *id) {
                ed.scene.pose(&ed.doc, *id, Some(posed(&node, tracks, time).into()));
            }
        }
    }

    pub fn show(&self, ed: &mut Editor, time: Option<f64>) -> Value {
        let layers: Vec<Value> = self
            .layers
            .iter()
            .filter_map(|(id, tracks)| {
                let node = ed.scene.node(&ed.doc, *id)?;
                let mut out = json!({"id": crate::api::show(&ed.scene, *id), "name": &*node.name, "tracks": super::track::show_all(tracks)});
                if let Some(time) = time {
                    out["values"] = tracks.iter().map(|t| (t.field.name(), t.at(time).show())).collect::<Map<_, _>>().into();
                }
                Some(out)
            })
            .collect();
        json!({"frame": crate::api::show(&ed.scene, self.root), "duration": self.duration, "loop": self.is_looping, "autoplay": self.starts_alone, "layers": layers})
    }

    /// What a layer's field is at a moment, moved or not.
    pub fn value(&self, ed: &mut Editor, id: Id, field: super::Field, time: f64) -> Option<Val> {
        let track = self.layers.iter().find(|(at, _)| *at == id).and_then(|(_, t)| t.iter().find(|t| t.field == field));
        match track {
            Some(track) => Some(track.at(time)),
            None => super::base(&*ed.scene.node(&ed.doc, id)?, field),
        }
    }
}
