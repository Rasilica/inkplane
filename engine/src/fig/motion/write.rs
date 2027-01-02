//! Spreading the tracks of layers out into the nodes that a file keeps them in.

use super::{KEY, OF_EFFECT, OF_PAINT, PLACES, SECOND, SPRINGS, TRACK, ends, holds, scale_of};
use crate::{
    blobs::Blobs,
    doc::Document,
    ease::{self, Spring},
    fields::{BINDINGS, NEWER_BINDINGS, items, name_at, object, wire, write_color, write_id},
    fig::Origin,
    id::Id,
    kiwi::{self, Fields, Schema, Value},
    motion::{DURATION, Field, Key, MOTION, Pace, SAME, TIMELINE, Track, Val, base, set_tracks, tracks_of},
    node::{Easing, Effect, EffectKind, Kind, Node, PageInfo, Paint, PaintKind, Rgba},
    order,
};
use rustc_hash::FxHashMap;
use std::sync::Arc;

const DATA: &str = "KEYFRAME_TRACK_PARAMETER_DATA";

/// Which tracks a file gets besides its layers.
#[derive(Default)]
pub struct Plan {
    /// What moves in a layer, and the nodes of its tracks.
    moved: FxHashMap<Id, Vec<(Made, Id)>>,
    /// How long frames play that do not say it themselves.
    frames: FxHashMap<Id, f64>,
    /// The tracks, their keyframes, and a page for them when there was none.
    pub records: Vec<Fields>,
}

/// A track as the format has it, and the fields here that it is made of.
struct Made {
    track: Track,
    of: Vec<Field>,
}

/// The tracks that the format has a place for.
fn made(node: &Node) -> Vec<Made> {
    let all: Vec<Track> = tracks_of(node).into_iter().filter(|t| t.field != Field::Path && base(node, t.field).is_some()).collect();
    let known = |field: Field| all.iter().find(|t| t.field == field);
    let one = |track: &Track| {
        let as_it_is = || Some(Made { track: track.clone(), of: vec![track.field] });
        let Field::Paint { of_stroke, index, is_color } = track.field else { return as_it_is() };
        let [tint, share] = [true, false].map(|is_color| Field::Paint { of_stroke, index, is_color });
        // Gradients and pictures have no color of their own.
        let Some(Val::Color(color)) = base(node, tint) else { return as_it_is() };
        // Said with the color, or not at all.
        if !is_color && known(tint).is_some() {
            return None;
        }
        let opacity = base(node, share).and_then(|v| v.number()).unwrap_or(1.0);
        Some(painted((known(tint), color), (known(share), opacity), tint))
    };
    all.iter().filter_map(one).collect()
}

/// What moves the color of a paint in Figma says how opaque the paint is too, and nothing else
/// does. So one track is made of both, each with what it is at rest.
fn painted((tint, color): (Option<&Track>, Rgba), (share, opacity): (Option<&Track>, f32), field: Field) -> Made {
    let is_alike = |a: &Track, b: &Track| a.keys.len() == b.keys.len() && a.keys.iter().zip(&b.keys).all(|(a, b)| a.pace == b.pace && (a.time - b.time).abs() < SAME);
    let share = share.filter(|share| tint.is_none_or(|tint| is_alike(tint, share)));
    let whole = |(at, key): (usize, &Key)| {
        let color = tint.map_or(color, |t| if let Val::Color(color) = t.keys[at].value { color } else { color });
        let Rgba([r, g, b, a]) = color;
        let share = share.and_then(|s| s.keys[at].value.number()).unwrap_or(opacity);
        Key { value: Val::Color(Rgba([r, g, b, a * share])), ..key.clone() }
    };
    let keys = tint.or(share).into_iter().flat_map(|t| t.keys.iter().enumerate()).map(whole).collect();
    Made { track: Track { field, keys }, of: [tint, share].into_iter().flatten().map(|t| t.field).collect() }
}

impl Plan {
    pub fn of(document: &mut Document, origin: &Origin) -> Self {
        let mut out = Self::default();
        let mut layers: Vec<Arc<Node>> = document.nodes().filter(|n| n.has_own(MOTION) || n.has_own(TIMELINE)).cloned().collect();
        if layers.is_empty() || !knows(&origin.schema) {
            return out;
        }
        // The same document is always written the same way.
        layers.sort_by_key(|n| n.id);
        out.frames = ends(|id| document.get(id).map(|n| &**n), document.nodes().map(|n| &**n));
        out.frames.retain(|id, _| document.get(*id).and_then(|n| document.get(n.parent)).is_some_and(|p| holds(p)));
        for frame in layers.iter().filter(|n| n.has_own(TIMELINE)) {
            out.frames.entry(frame.id).or_insert(DURATION);
        }
        let tracks: Vec<(Id, Made)> = layers.iter().flat_map(|n| made(n).into_iter().map(|t| (n.id, t))).collect();
        if tracks.is_empty() {
            return out;
        }
        let mut ids = document.spare_ids();
        let known = document.pages().find(|p| p.extra.page.as_ref().is_some_and(|p| p.internal)).cloned();
        let last = document.children(known.as_ref().map_or(Id::NONE, |p| p.id)).last().and_then(|id| document.get(*id)).map(|n| n.order.clone());
        let new = known.is_none().then(|| Node {
            id: ids.next().unwrap_or(Id::NONE),
            parent: Id::ROOT,
            order: order::between(document.pages().last().map(|p| &*p.order), None).into(),
            visible: false,
            ..Node::new(Kind::Page, "Internal Only Canvas")
        });
        let page = known.as_ref().map_or_else(|| new.as_ref().map_or(Id::NONE, |p| p.id), |p| p.id);
        let orders = order::spread(last.as_deref(), None, tracks.len());
        for ((layer, made), order) in tracks.into_iter().zip(orders) {
            let id = ids.next().unwrap_or(Id::NONE);
            let track = &made.track;
            out.records.push(record(id, (page, order), TRACK, "Keyframe Track"));
            let orders = order::spread(None, None, track.keys.len());
            for (at, (key, order)) in track.keys.iter().zip(orders).enumerate() {
                let mut fields = record(ids.next().unwrap_or(Id::NONE), (id, order), KEY, "Keyframe");
                keyframe(&mut fields, key, scale_of(track.field), at == 0);
                out.records.push(fields);
            }
            out.moved.entry(layer).or_default().push((made, id));
        }
        drop(ids);
        if let Some(mut page) = new {
            page.extra_mut().page = Some(Arc::new(PageInfo { internal: true, ..PageInfo::default() }));
            out.records.insert(0, origin.record(&page, &mut document.blobs));
        }
        out
    }

    /// Whether a layer is written otherwise than it is kept.
    pub fn concerns(&self, id: Id) -> bool {
        self.moved.contains_key(&id) || self.frames.contains_key(&id)
    }

    /// The record of such a layer.
    pub fn record(&self, origin: &Origin, node: &Node, blobs: &mut Blobs) -> Result<Fields, String> {
        let mut rest = node.clone();
        let moved = self.moved.get(&node.id).map_or(&[][..], Vec::as_slice);
        if !moved.is_empty() {
            // Only what the format has no place for stays with the layer.
            let left: Vec<Track> = tracks_of(node).into_iter().filter(|t| !moved.iter().any(|(m, _)| m.of.contains(&t.field))).collect();
            set_tracks(&mut rest, &left)?;
        }
        // Without any track, nobody would look for it.
        if !self.moved.is_empty() {
            rest.set_own(TIMELINE, &serde_json::Value::Null)?;
        }
        let mut out = origin.record(&rest, blobs);
        for (made, track) in moved {
            animate(&mut out, node, made.track.field, *track);
        }
        // Figma does not look at the tracks of a layer without it.
        if moved.iter().any(|(m, _)| matches!(m.track.field, Field::TrimStart | Field::TrimEnd)) && !out.contains_key("pathTrim") {
            let whole = object([("x", Value::Float(0.0)), ("y", Value::Float(1.0))]);
            out.insert("pathTrim", object([("value", whole)]));
        }
        if let Some(end) = self.frames.get(&node.id) {
            play(&mut out, node, *end);
        }
        Ok(out)
    }
}

fn record(id: Id, (parent, order): (Id, String), kind: &'static str, name: &str) -> Fields {
    let place = object([("guid", write_id(parent)), ("position", Value::Str(order))]);
    let all = [("guid", write_id(id)), ("phase", wire("CREATED")), ("parentIndex", place), ("type", wire(kind)), ("name", Value::Str(name.into())), ("visible", Value::Bool(true))];
    all.into_iter().collect()
}

/// A value as the format has it, with the name of its type.
fn plain(value: &Val, scale: f32) -> (Value, &'static str) {
    match value {
        Val::Number(n) => (object([("floatValue", Value::Float(n * scale))]), "FLOAT"),
        Val::Color(color) => (object([("colorValue", write_color(*color))]), "COLOR"),
        Val::Path(_) => (object([]), "FLOAT"),
    }
}

fn keyframe(out: &mut Fields, key: &Key, scale: f32, is_first: bool) {
    let time = (key.time * SECOND).round() as i64;
    if time != 0 {
        out.insert("timelinePosition", Value::Int64(time));
    }
    let (value, kind) = plain(&key.value, scale);
    out.insert("keyframeValue", object([("value", value), ("valueType", wire(kind))]));
    // Nothing leads to the first one.
    if !is_first || key.pace != Pace::default() {
        out.insert("easingData", write_pace(key.pace));
    }
}

fn write_pace(pace: Pace) -> Value {
    let curve = |name, points: [f64; 4]| {
        let [a, b, c, d] = points.map(|n| Value::Float(n as f32));
        object([("easingType", wire(name)), ("easingValue", object([("bezierEasing", object([("p1x", a), ("p1y", b), ("p2x", c), ("p2y", d)]))]))])
    };
    let spring = |spring: Spring| {
        let name = SPRINGS.iter().find(|(_, s)| *s == spring).map_or("CUSTOM_SPRING", |(name, _)| name);
        let numbers = object([("stiffness", Value::Float(spring.stiffness)), ("damping", Value::Float(spring.damping)), ("mass", Value::Float(spring.mass))]);
        object([("easingType", wire(name)), ("easingValue", object([("springEasing", numbers)]))])
    };
    match pace {
        Pace::Hold => object([("easingType", wire("HOLD"))]),
        Pace::Named(Easing::Gentle) => spring(Spring::GENTLE),
        Pace::Spring(given) => spring(given),
        // Keyframes have a name of their own for it. Figma does not know the one of prototypes here.
        Pace::Named(Easing::In) => curve("EASE_IN", ease::points(Easing::In)),
        Pace::Named(named) => curve(named.wire(), ease::points(named)),
        Pace::Curve(points) => curve("CUSTOM_CUBIC", points),
    }
}

/// Let a track move a field from what it is otherwise, which may be the value of a variable.
fn wrap(holder: &mut Fields, key: &'static str, still: &Val, scale: f32, track: Id) {
    let (value, kind) = plain(still, scale);
    let still = match holder.get(key) {
        Some(old) => unmoved(old).clone(),
        None => object([("value", value), ("dataType", wire(kind)), ("resolvedDataType", wire(kind))]),
    };
    let manual = object([("manual", object([("keyframeTrackId", object([("guid", write_id(track))]))]))]);
    let by = object([("parameters", Value::Array(vec![object([("value", manual), ("type", wire("MANUAL"))])]))]);
    let by = object([("value", object([("keyframeTrackParameterValue", by)])), ("dataType", wire(DATA)), ("resolvedDataType", wire(DATA))]);
    let made = object([("expressionFunction", wire("KEYFRAME")), ("expressionArguments", Value::Array(vec![still, by]))]);
    holder.insert(key, object([("value", object([("expressionValue", made)])), ("dataType", wire("EXPRESSION")), ("resolvedDataType", wire(kind))]));
}

/// A value without the calculation that moved it before.
fn unmoved(data: &Value) -> &Value {
    let made = data.get("value").and_then(|v| v.get("expressionValue")).filter(|v| name_at(v, "expressionFunction") == Some("KEYFRAME"));
    made.and_then(|v| items(v.get("expressionArguments")?).first()).unwrap_or(data)
}

fn animate(out: &mut Fields, node: &Node, field: Field, track: Id) {
    let Some(still) = base(node, field) else { return };
    let nth = |list: Option<&mut Value>, index: u16, counts: fn(&Value) -> bool, key: &'static str| {
        let Some(Value::Array(list)) = list else { return };
        if let Some(Value::Object(holder)) = list.iter_mut().filter(|v| counts(v)).nth(index.into()) {
            wrap(holder, key, &still, 1.0, track);
        }
    };
    match field {
        Field::Paint { of_stroke, index, is_color } => {
            let key = OF_PAINT.iter().find(|(c, _)| *c == is_color).map_or("", |(_, key)| key);
            nth(out.get_mut(if of_stroke { "strokePaints" } else { "fillPaints" }), index, |_| true, key);
        }
        Field::Effect { index, part } => {
            let key = OF_EFFECT.iter().find(|(p, _)| *p == part).map_or("", |(_, key)| key);
            nth(out.get_mut("effects"), index, |v| name_at(v, "type").and_then(EffectKind::from_wire).is_some(), key);
        }
        _ => {
            let Some((_, name, scale)) = PLACES.iter().find(|(f, ..)| *f == field) else { return };
            let mut entries = [NEWER_BINDINGS, BINDINGS].iter().find_map(|map| out.get(map)?.get("entries")).map_or_else(Vec::new, |v| items(v).to_vec());
            let at = entries.iter().position(|e| name_at(e, "variableField") == Some(name)).unwrap_or(entries.len());
            if at == entries.len() {
                entries.push(object([("variableField", wire(name))]));
            }
            if let Value::Object(entry) = &mut entries[at] {
                wrap(entry, "variableData", &still, *scale, track);
            }
            out.insert(NEWER_BINDINGS, object([("entries", Value::Array(entries))]));
        }
    }
}

fn play(out: &mut Fields, node: &Node, end: f64) {
    let own = node.own(TIMELINE).unwrap_or_default();
    let length = own["duration"].as_f64().unwrap_or(end);
    out.insert("timelineDuration", Value::Uint64((length * SECOND).round() as u64));
    let mut plays = match out.get("videoPlayback") {
        Some(Value::Object(old)) => old.clone(),
        _ => Fields::new(),
    };
    for (key, name) in [("autoplay", "autoplay"), ("loop", "mediaLoop")] {
        plays.insert(name, Value::Bool(own[key].as_bool().unwrap_or(true)));
    }
    out.insert("videoPlayback", Value::Object(plays));
}

/// Whether files with this schema have a place for all of it, which older ones do not.
fn knows(schema: &Schema) -> bool {
    let paints: Arc<[Paint]> = [Paint { kind: PaintKind::Solid, ..Paint::default() }].into();
    let node = Node { fills: paints.clone(), strokes: paints, effects: [Effect::default()].into(), ..Node::default() };
    let list = |fields| Value::Array(vec![fields]);
    let mut layer: Fields = [("fillPaints", list(object([]))), ("strokePaints", list(object([]))), ("effects", list(object([("type", wire(Effect::default().kind.wire()))])))].into_iter().collect();
    let parts = OF_PAINT.iter().flat_map(|(is_color, _)| [false, true].map(|of_stroke| Field::Paint { of_stroke, index: 0, is_color: *is_color }));
    let all = PLACES.iter().map(|(field, ..)| *field).chain(parts).chain(OF_EFFECT.iter().map(|(part, _)| Field::Effect { index: 0, part: *part }));
    all.for_each(|field| animate(&mut layer, &node, field, Id::ROOT));
    play(&mut layer, &node, DURATION);
    let paces = SPRINGS.iter().map(|(_, s)| Pace::Spring(*s)).chain([Pace::Hold, Pace::Curve([0.0; 4]), Pace::Spring(Spring { stiffness: 1.0, damping: 1.0, mass: 1.0 })]);
    let paces = paces.chain(Easing::ALL.iter().map(|e| Pace::Named(*e)));
    let keys = paces.map(|pace| {
        let mut out = record(Id::ROOT, (Id::ROOT, String::new()), KEY, "");
        keyframe(&mut out, &Key { time: 1.0, value: Val::Color(Rgba([0.0; 4])), pace }, 1.0, false);
        out
    });
    let track = record(Id::ROOT, (Id::ROOT, String::new()), TRACK, "");
    keys.chain([layer, track]).all(|fields| kiwi::encode_message("NodeChange", &Value::Object(fields), schema).is_ok())
}
