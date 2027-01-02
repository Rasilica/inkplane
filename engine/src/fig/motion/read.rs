//! Gathering the tracks of a file into the layers they move.

use super::{KEY, OF_EFFECT, OF_PAINT, PAIRS, PLACES, SECOND, SPRINGS, TRACK, ends, holds, scale_of};
use crate::{
    blobs::Blobs,
    ease::{self, Spring},
    fields::{self, BINDINGS, NEWER_BINDINGS, items, name, name_at, num_at, read_color, read_id, read_vector},
    fig::{Translate, read_node, translate},
    id::Id,
    kiwi::{self, Fields, Schema, Value},
    motion::{DURATION, Field, Key, LONGEST, Pace, TIMELINE, Track, Val, base, set_tracks, show_time, tracks_of},
    node::{Easing, EffectKind, Kind, Node, Raw, Rgba},
};
use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::json;

/// A track as it is stored.
struct Stored {
    /// What its values are added to or multiplied with, when not taken as they are.
    operation: String,
    keys: Vec<Fields>,
    nodes: Vec<Id>,
}

type Tracks = FxHashMap<Id, Stored>;

/// Tracks that something still names.
struct Named<'a> {
    tracks: &'a Tracks,
    found: FxHashSet<Id>,
}

impl Translate for Named<'_> {
    fn node(&mut self, id: Id) -> Id {
        if self.tracks.contains_key(&id) {
            self.found.insert(id);
        }
        id
    }
}

fn decode(node: &Node, schema: &Schema) -> Option<Fields> {
    match kiwi::decode_message("NodeChange", node.raw.as_ref()?.bytes(), schema).ok()? {
        Value::Object(fields) => Some(fields),
        _ => None,
    }
}

/// Give layers the tracks that move them, and take the nodes away that held these.
pub fn take(nodes: &mut Vec<Node>, schema: &Schema, blobs: &mut Blobs) {
    let tracks = stored(nodes, schema);
    if tracks.is_empty() {
        return;
    }
    let (mut used, mut named) = (FxHashSet::default(), Named { tracks: &tracks, found: FxHashSet::default() });
    for node in nodes.iter_mut() {
        let Some(mut fields) = decode(node, schema) else { continue };
        if matches!(fields.get("type").and_then(name), Some(TRACK | KEY)) {
            continue;
        }
        if let Some((moved, mine)) = gather(node, &fields, &tracks, schema, blobs) {
            *node = moved;
            used.extend(mine);
            fields = decode(node, schema).unwrap_or_default();
        }
        translate(&mut Value::Object(fields), &mut named);
    }
    let gone: FxHashSet<Id> = used.difference(&named.found).filter_map(|id| tracks.get(id)).flat_map(|t| t.nodes.iter().copied()).collect();
    nodes.retain(|n| !gone.contains(&n.id));
    times(nodes, schema, blobs);
}

fn stored(nodes: &[Node], schema: &Schema) -> Tracks {
    let others = || nodes.iter().filter(|n| n.kind == Kind::Other);
    let mut keys = Vec::new();
    let mut out = Tracks::default();
    for node in others() {
        let Some(fields) = decode(node, schema) else { continue };
        match fields.get("type").and_then(name) {
            Some(TRACK) => {
                let operation = fields.get("keyframeOperation").and_then(name).unwrap_or("SET").to_owned();
                out.insert(node.id, Stored { operation, keys: Vec::new(), nodes: vec![node.id] });
            }
            Some(KEY) => keys.push((node.id, node.parent, fields)),
            _ => {}
        }
    }
    for (id, parent, fields) in keys {
        if let Some(track) = out.get_mut(&parent) {
            track.keys.push(fields);
            track.nodes.push(id);
        }
    }
    out
}

/// The layer with the tracks its fields name, and which these were.
fn gather(node: &Node, fields: &Fields, tracks: &Tracks, schema: &Schema, blobs: &mut Blobs) -> Option<(Node, Vec<Id>)> {
    // Of one that starts later or not at all, only the whole makes sense.
    if fields.contains_key("timelineOffset") || fields.get("timelineDisabled").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let mut fields = fields.clone();
    let mut taken = Taken { node, tracks, found: Vec::new(), ids: Vec::new() };
    for map in [NEWER_BINDINGS, BINDINGS] {
        let Some(Value::Array(entries)) = fields.get_mut(map).and_then(|m| if let Value::Object(m) = m { m.get_mut("entries") } else { None }) else { continue };
        entries.retain_mut(|entry| {
            let wanted = entry_fields(entry);
            let Value::Object(entry) = entry else { return true };
            taken.field(entry, "variableData", &wanted) != Some(false)
        });
    }
    for (list, of_stroke) in [("fillPaints", false), ("strokePaints", true)] {
        let Some(Value::Array(paints)) = fields.get_mut(list) else { continue };
        for (index, paint) in (0..).zip(paints) {
            let Value::Object(paint) = paint else { continue };
            for (is_color, key) in OF_PAINT {
                if taken.field(paint, key, &[Field::Paint { of_stroke, index, is_color }]) == Some(false) {
                    paint.shift_remove(key);
                }
            }
        }
    }
    if let Some(Value::Array(effects)) = fields.get_mut("effects") {
        // Effects of kinds this engine does not know are not counted.
        let known = effects.iter_mut().filter(|e| name_at(e, "type").and_then(EffectKind::from_wire).is_some());
        for (index, effect) in (0..).zip(known) {
            let Value::Object(effect) = effect else { continue };
            for (part, key) in OF_EFFECT {
                if taken.field(effect, key, &[Field::Effect { index, part }]) == Some(false) {
                    effect.shift_remove(key);
                }
            }
        }
    }
    let Taken { found, ids, .. } = taken;
    if ids.is_empty() {
        return None;
    }
    // Tracks kept with the layer are those that the format has no place for.
    let kept: Vec<Track> = tracks_of(node).into_iter().filter(|t| found.iter().all(|f| f.field != t.field)).collect();
    let all: Vec<Track> = found.into_iter().chain(kept).collect();
    Some((with(fields, schema, blobs, |n| set_tracks(n, &all))?, ids))
}

/// A node read anew from changed fields, with something kept beside them.
fn with(mut fields: Fields, schema: &Schema, blobs: &mut Blobs, set: impl FnOnce(&mut Node) -> Result<(), String>) -> Option<Node> {
    let before = read_node(&fields, None, blobs);
    let mut after = before.clone();
    set(&mut after).ok()?;
    let changed = fields::diff(&before, &after, Some(&fields), blobs);
    fields::lay_over(&mut fields, &changed);
    let raw = kiwi::encode_message("NodeChange", &Value::Object(fields), schema).ok()?;
    Some(Node { raw: Some(Raw::from(raw)), ..after })
}

fn entry_fields(entry: &Value) -> Vec<Field> {
    let Some(name) = name_at(entry, "variableField") else { return Vec::new() };
    let pair = PAIRS.iter().find(|(n, _)| *n == name).map(|(_, pair)| pair.to_vec());
    pair.unwrap_or_else(|| PLACES.iter().filter(|(_, n, _)| *n == name).map(|(f, ..)| *f).collect())
}

struct Taken<'a> {
    node: &'a Node,
    tracks: &'a Tracks,
    found: Vec<Track>,
    ids: Vec<Id>,
}

impl Taken<'_> {
    /// Put what a field is when nothing moves it in place of its calculation. Returns whether
    /// something is left of it, or nothing when it is not moved in a way known here.
    fn field(&mut self, holder: &mut Fields, key: &str, wanted: &[Field]) -> Option<bool> {
        let (still, id) = moved_by(holder.get(key)?)?;
        let stored = self.tracks.get(&id).filter(|_| !wanted.is_empty())?;
        let found = (0..).zip(wanted).map(|(axis, field)| {
            let axis = (wanted.len() > 1).then_some(axis);
            read_track(stored, *field, axis, base(self.node, *field))
        });
        let found = found.collect::<Option<Vec<_>>>()?;
        let new = found.into_iter().flat_map(|t| parted(self.node, t)).filter(|t| !self.found.iter().any(|f| f.field == t.field) && !t.keys.is_empty()).collect::<Vec<_>>();
        self.found.extend(new);
        self.ids.push(id);
        // A plain value is that of the layer itself, which is there already.
        let is_bound = still.get("value").is_some_and(|v| v.get("alias").is_some() || v.get("expressionValue").is_some());
        let still = still.clone();
        if is_bound {
            holder.insert(key, still);
        }
        Some(is_bound)
    }
}

/// What a calculation gives when nothing moves it, and the one track of the layer it names.
fn moved_by(data: &Value) -> Option<(&Value, Id)> {
    let made = data.get("value")?.get("expressionValue")?;
    let (Some("KEYFRAME"), [still, by]) = (name_at(made, "expressionFunction"), items(made.get("expressionArguments")?)) else { return None };
    let [one] = items(by.get("value")?.get("keyframeTrackParameterValue")?.get("parameters")?) else { return None };
    let manual = one.get("value")?.get("manual")?;
    if manual.get("timelineDefId").is_some() {
        return None;
    }
    Some((still, read_id(manual.get("keyframeTrackId")?)?))
}

/// What moves the color of a paint says how opaque the paint is too, instead of what the paint
/// says. Here these are two tracks, of which one that changes nothing is left out.
fn parted(node: &Node, track: Track) -> Vec<Track> {
    let Field::Paint { of_stroke, index, is_color: true } = track.field else { return vec![track] };
    let share = Field::Paint { of_stroke, index, is_color: false };
    let (Some(Val::Color(color)), Some(opacity)) = (base(node, track.field), base(node, share).and_then(|v| v.number())) else { return vec![track] };
    // The opacity of a paint cannot bring back a color that is clear at rest.
    let is_clear = color.0[3] <= 0.0;
    let rest = if is_clear { 1.0 } else { color.0[3] };
    let is_near = |a: f32, b: f32| (a - b).abs() < 1e-4;
    let of = |key: &Key| if let Val::Color(Rgba(color)) = key.value { color } else { color.0 };
    let (is_tinted, is_shared) = (
        is_clear || track.keys.iter().any(|k| !(0..3).all(|i| is_near(of(k)[i], color.0[i]))),
        track.keys.iter().any(|k| !is_near(of(k)[3], rest * opacity)),
    );
    let with = |field: Field, value: &dyn Fn([f32; 4]) -> Val| Track { field, keys: track.keys.iter().map(|k| Key { value: value(of(k)), ..k.clone() }).collect() };
    let tint = with(track.field, &|[r, g, b, _]| Val::Color(Rgba([r, g, b, rest])));
    let share = with(share, &|[.., a]| Val::Number((a / rest).min(1.0)));
    match (is_tinted, is_shared) {
        (_, false) => vec![tint],
        (false, true) => vec![share],
        (true, true) => vec![tint, share],
    }
}

fn read_track(stored: &Stored, field: Field, axis: Option<usize>, base: Option<Val>) -> Option<Track> {
    let scale = scale_of(field);
    let value = |fields: &Fields| -> Option<Val> {
        let value = fields.get("keyframeValue")?.get("value")?;
        let number = match axis {
            Some(axis) => read_vector(value.get("vectorValue")?).map(|v| v[axis]),
            None => num_at(value, "floatValue"),
        };
        let Some(number) = number else {
            return (stored.operation == "SET").then(|| value.get("colorValue").and_then(read_color).map(Val::Color))?;
        };
        let rest = || base.as_ref().and_then(Val::number);
        let number = match stored.operation.as_str() {
            "SET" => number / scale,
            "OFFSET" => rest()? + number / scale,
            "SCALE" => rest()? * number,
            _ => return None,
        };
        Some(Val::Number(field.within(number)))
    };
    let keys = stored.keys.iter().map(|fields| {
        if fields.contains_key("keyframeValueRef") || fields.get("timelinePositionType").and_then(name) == Some("RELATIVE") {
            return None;
        }
        let time = match fields.get("timelinePosition") {
            Some(Value::Int64(time)) => *time as f64 / SECOND,
            _ => 0.0,
        };
        let is_fine = (0.0..=LONGEST).contains(&time);
        Some(Key { time, value: value(fields).filter(|_| is_fine)?, pace: read_pace(fields.get("easingData")) })
    });
    let mut track = Track { field, keys: Vec::new() };
    track.put(keys.collect::<Option<Vec<_>>>()?);
    // Nothing leads to the first one.
    if let Some(first) = track.keys.first_mut().filter(|k| k.pace == Pace::Curve(USUAL)) {
        first.pace = Pace::default();
    }
    Some(track)
}

/// How a value goes when the file does not say.
const USUAL: [f64; 4] = [0.5, 0.0, 0.5, 1.0];

fn read_pace(data: Option<&Value>) -> Pace {
    let Some(kind) = data.and_then(|d| name_at(d, "easingType")) else { return Pace::Curve(USUAL) };
    let given = data.and_then(|d| d.get("easingValue"));
    if kind == "HOLD" {
        return Pace::Hold;
    }
    if kind.contains("SPRING") {
        let preset = SPRINGS.iter().find(|(name, _)| *name == kind).map(|(_, s)| *s);
        let usual = preset.unwrap_or(Spring { stiffness: 100.0, damping: 20.0, mass: 1.0 });
        let spring = given.and_then(|v| v.get("springEasing")).map_or(usual, |v| Spring {
            stiffness: num_at(v, "stiffness").unwrap_or(0.0).clamp(0.01, 1e5),
            damping: num_at(v, "damping").unwrap_or(0.0).clamp(0.0, 1e5),
            mass: num_at(v, "mass").unwrap_or(1.0).clamp(0.01, 1e5),
        });
        return if spring == Spring::GENTLE { Pace::Named(Easing::Gentle) } else { Pace::Spring(spring) };
    }
    let named = if kind == "EASE_IN" { Some(Easing::In) } else { Easing::from_wire(kind) };
    let curve = given.and_then(|v| v.get("bezierEasing")).map(|v| {
        let of = |key, least, most| f64::from(num_at(v, key).unwrap_or(0.0).clamp(least, most));
        [of("p1x", 0.0, 1.0), of("p1y", -100.0, 100.0), of("p2x", 0.0, 1.0), of("p2y", -100.0, 100.0)]
    });
    let is_near = |a: [f64; 4], b: [f64; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4);
    match (named, curve) {
        (Some(named), Some(curve)) if !is_near(ease::points(named), curve) => Pace::Curve(curve),
        (Some(named), _) => Pace::Named(named),
        (None, curve) => Pace::Curve(curve.unwrap_or(USUAL)),
    }
}

/// How long frames play and whether they begin again.
fn times(nodes: &mut [Node], schema: &Schema, blobs: &mut Blobs) {
    let places: FxHashMap<Id, usize> = nodes.iter().enumerate().map(|(at, n)| (n.id, at)).collect();
    let ends = ends(|id| places.get(&id).map(|at| &nodes[*at]), nodes.iter());
    let tops: Vec<usize> = (0..nodes.len()).filter(|at| places.get(&nodes[*at].parent).is_some_and(|p| holds(&nodes[*p])) && nodes[*at].kind != Kind::Other).collect();
    for at in tops {
        let node = &nodes[at];
        let Some(mut fields) = decode(node, schema) else { continue };
        let says = ["timelineDuration", "videoPlayback"].iter().any(|key| fields.contains_key(key));
        if !says && !ends.contains_key(&node.id) && !node.has_own(TIMELINE) {
            continue;
        }
        let length = match fields.shift_remove("timelineDuration") {
            Some(Value::Uint64(length)) => Some((length as f64 / SECOND).clamp(0.05, LONGEST)),
            _ => None,
        };
        let mut plays = match fields.shift_remove("videoPlayback") {
            Some(Value::Object(plays)) => plays,
            _ => Fields::new(),
        };
        let mut own = serde_json::Map::new();
        // One that ends with its last keyframe goes on doing so when there are more.
        let length = length.unwrap_or(DURATION);
        if (length - ends.get(&node.id).copied().unwrap_or(DURATION)).abs() > 1e-3 {
            own.insert("duration".into(), show_time(length));
        }
        for (key, name) in [("autoplay", "autoplay"), ("loop", "mediaLoop")] {
            if plays.shift_remove(name).and_then(|v| v.as_bool()) == Some(false) {
                own.insert(key.into(), json!(false));
            }
        }
        if !plays.is_empty() {
            fields.insert("videoPlayback", Value::Object(plays));
        }
        let own = if own.is_empty() { serde_json::Value::Null } else { own.into() };
        if let Some(new) = with(fields, schema, blobs, |n| n.set_own(TIMELINE, &own)) {
            nodes[at] = new;
        }
    }
}
