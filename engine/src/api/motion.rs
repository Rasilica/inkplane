//! Commands about layers that move by themselves.

use super::{args::Args, ids, query, value::*};
use crate::{
    doc::Result,
    edit::{Editor, Tx},
    id::Id,
    motion::{self, Pace, Reel, SAME, TIMELINE, Track, presets},
    node::Node,
};
use serde_json::{Value, json};

/// What moves in the frame around a layer, and with `time` what everything is then.
pub fn get(ed: &mut Editor, args: Args) -> Result<Value> {
    let id = query::find(ed, args, "id")?;
    let frame = motion::frame_of(&ed.doc, &mut ed.scene, id).ok_or("the layer is in no frame")?;
    let time = args.maybe_number("time")?.map(f64::from);
    Ok(Reel::of(ed, frame).show(ed, time))
}

/// The frame a layer moves in.
fn frame_of(tx: &mut Tx, id: Id) -> Result<Id> {
    let name = tx.node(id)?.name.clone();
    motion::frame_of(tx.doc, tx.scene, id).ok_or_else(|| format!("“{name}” is in no frame; put it into one, which says how long the movement takes"))
}

fn change(tx: &mut Tx, id: Id, edit: impl FnOnce(&mut Node) -> Result<()>) -> Result<()> {
    let mut outcome = Ok(());
    tx.update(id, |n| outcome = edit(n))?;
    outcome
}

/// Keep the new tracks, and make the frame as long as they are.
fn keep(tx: &mut Tx, id: Id, tracks: &[Track]) -> Result<Id> {
    let frame = frame_of(tx, id)?;
    change(tx, id, |n| motion::set_tracks(n, tracks))?;
    let end = tracks.iter().map(Track::end).fold(0.0, f64::max);
    let mut own = tx.node(frame)?.own(TIMELINE).unwrap_or(Value::Null);
    if own["duration"].as_f64().is_some_and(|d| d + SAME < end) {
        own["duration"] = json!(end);
        change(tx, frame, |n| n.set_own(TIMELINE, &own))?;
    }
    Ok(frame)
}

fn done(tx: &Tx, frame: Option<Id>, ids: &[Id]) -> Value {
    json!({"frame": frame.map(|id| ids::show(tx.scene, id)), "ids": ids.iter().map(|id| ids::show(tx.scene, *id)).collect::<Vec<_>>()})
}

/// Keyframes without a value get what the layer has at that moment.
fn filled(keys: &Value, node: &Node, tracks: &[Track], field: motion::Field) -> Value {
    let mut out = keys.clone();
    for key in out.as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut).filter(|k| !k.contains_key("value")) {
        let time = key.get("time").and_then(Value::as_f64).unwrap_or(0.0);
        let now = tracks.iter().find(|t| t.field == field).map(|t| t.at(time)).or_else(|| motion::base(node, field));
        if let Some(now) = now {
            key.insert("value".into(), now.show());
        }
    }
    out
}

pub fn set_keyframes(tx: &mut Tx, args: Args) -> Result<Value> {
    let ids = args.layers(tx)?;
    let field = motion::Field::named(args.text("field")?)?;
    let given = args.need("keyframes");
    let replaces = args.flag("replace")?;
    let mut frame = None;
    for id in &ids {
        let node = tx.node(*id)?;
        let mut tracks = motion::tracks_of(&node);
        let keys = motion::read_keys(field, &filled(given, &node, &tracks, field), "keyframes")?;
        if replaces {
            tracks.retain(|t| t.field != field);
        }
        if !keys.is_empty() {
            presets::check_field(&node, field)?;
            presets::merge(&mut tracks, vec![Track { field, keys }]);
        }
        frame = Some(keep(tx, *id, &tracks)?);
    }
    Ok(done(tx, frame, &ids))
}

pub fn remove_keyframes(tx: &mut Tx, args: Args) -> Result<Value> {
    let ids = args.layers(tx)?;
    let field = args.maybe_text("field")?.map(motion::Field::named).transpose()?;
    let times: Option<Vec<f64>> = args.get("times").map(|v| list(v, "times")?.iter().map(|t| t.as_f64().ok_or_else(|| "times has to be a list of seconds".to_owned())).collect()).transpose()?;
    for id in &ids {
        let node = tx.node(*id)?;
        let mut tracks = motion::tracks_of(&node);
        for track in tracks.iter_mut().filter(|t| field.is_none_or(|f| f == t.field)) {
            track.keys.retain(|k| times.as_ref().is_some_and(|all| !all.iter().any(|t| (t - k.time).abs() < SAME)));
        }
        change(tx, *id, |n| motion::set_tracks(n, &tracks))?;
    }
    Ok(done(tx, None, &ids))
}

/// Give layers a common movement, one after the other with `stagger`.
pub fn animate(tx: &mut Tx, args: Args) -> Result<Value> {
    let ids = args.layers(tx)?;
    let seconds = |key: &str, other: f64| -> Result<f64> {
        let given = args.maybe_number(key)?.map_or(other, |n| (f64::from(n) * 1e4).round() / 1e4);
        if (0.0..=motion::LONGEST).contains(&given) { Ok(given) } else { Err(format!("{key} has to be seconds from 0 to {}", motion::LONGEST)) }
    };
    let preset = args.text("preset")?;
    let side = args.maybe_text("side")?.unwrap_or("BOTTOM");
    if !presets::SIDES.contains(&side) {
        return Err(format!("side cannot be `{side}`; use one of {}", presets::SIDES.join(", ")));
    }
    let long = matches!(preset, "SPIN" | "PULSE" | "BLINK" | "DRAW");
    let (start, duration, stagger) = (seconds("start", 0.0)?, seconds("duration", if long { 1.0 } else { 0.5 })?.max(0.01), seconds("stagger", 0.0)?);
    let pace = args.get("easing").map(|v| Pace::read(v, "easing")).transpose()?;
    let mut frame = None;
    for (i, id) in ids.iter().enumerate() {
        let node = tx.node(*id)?;
        let wish = presets::Wish {
            preset,
            start: start + stagger * i as f64,
            duration,
            side,
            distance: args.maybe_number("distance")?.unwrap_or(40.0),
            times: args.count("times")?.unwrap_or(1) as u32,
            pace,
        };
        if wish.start + duration > motion::LONGEST {
            return Err(format!("a movement can last at most {} seconds", motion::LONGEST));
        }
        let mut tracks = motion::tracks_of(&node);
        presets::merge(&mut tracks, presets::tracks(&node, &wish)?);
        frame = Some(keep(tx, *id, &tracks)?);
    }
    Ok(done(tx, frame, &ids))
}
