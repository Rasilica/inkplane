//! Paints and effects.

use super::{parts::*, *};
use crate::node::{
    Adjust, Blend, Effect, EffectKind, Glass, Grain, Matrix, NoiseKind, Paint, PaintKind, Rgba, ScaleMode,
    Slot, Stop,
};
use std::{fmt::Write, sync::Arc};

pub fn read_paints(value: &Value) -> Arc<[Paint]> {
    items(value).iter().enumerate().map(|(at, v)| read_paint(v, at)).collect()
}

fn read_paint(value: &Value, at: usize) -> Paint {
    let kind = name_at(value, "type").and_then(PaintKind::from_wire).unwrap_or(PaintKind::Other);
    Paint {
        kind,
        color: value.get("color").and_then(read_color).unwrap_or(Rgba::BLACK),
        opacity: num_at(value, "opacity").unwrap_or(1.0),
        visible: value.get("visible").and_then(Value::as_bool).unwrap_or(true),
        blend: name_at(value, "blendMode").and_then(Blend::from_wire).unwrap_or(Blend::Normal),
        stops: read_stops(value),
        transform: value.get("transform").and_then(read_matrix).unwrap_or(Matrix::IDENTITY),
        image: value.get("image").and_then(|i| i.get("hash")).and_then(read_hash),
        mode: name_at(value, "imageScaleMode").and_then(ScaleMode::from_wire).unwrap_or_default(),
        scale: num_at(value, "scale").unwrap_or(1.0),
        rotation: num_at(value, "rotation").unwrap_or(0.0),
        // The second is what older files have.
        adjust: value.get("paintFilter").or_else(|| value.get("filterColorAdjust")).map(|f| Adjust::from_amounts(Adjust::NAMES.map(|k| num_at(f, k).unwrap_or(0.0)))),
        var: value.get("colorVar").and_then(var_ref),
        origin: Slot::new(at, kind == PaintKind::Other),
    }
}

fn read_stops(value: &Value) -> Arc<[Stop]> {
    let vars = value.get("stopsVar").map_or(&[][..], items);
    let stops = value.get("stops").map_or(&[][..], items);
    stops
        .iter()
        .enumerate()
        .filter_map(|(i, stop)| {
            Some(Stop {
                at: num_at(stop, "position")?,
                color: stop.get("color").and_then(read_color)?,
                var: vars.get(i).and_then(|v| v.get("colorVar")).and_then(var_ref),
            })
        })
        .collect()
}

pub fn read_hash(value: &Value) -> Option<crate::node::Text> {
    let hex = |bytes: &mut dyn Iterator<Item = u8>| {
        let mut out = String::with_capacity(40);
        for byte in bytes {
            let _ = write!(out, "{byte:02x}");
        }
        (!out.is_empty()).then(|| out.into())
    };
    match value {
        Value::Bytes(bytes) => hex(&mut bytes.iter().copied()),
        Value::Array(list) => hex(&mut list.iter().filter_map(|v| v.as_u32().map(|b| b as u8))),
        _ => None,
    }
}

fn write_hash(hash: &str) -> Value {
    let bytes = (0..hash.len() / 2).filter_map(|i| u8::from_str_radix(hash.get(i * 2..i * 2 + 2)?, 16).ok());
    Value::Bytes(bytes.collect())
}

/// Write `after`. Entries that came from the `before` record keep its unknown fields.
pub fn write_paints(after: &[Paint], raw: Option<&Value>) -> Value {
    let raw = raw.map_or(&[][..], items);
    Value::Array(after.iter().map(|paint| write_paint(paint, paint.origin.of(raw))).collect())
}

fn base(raw: Option<&Value>) -> (Fields, bool) {
    match raw {
        Some(Value::Object(fields)) => (fields.clone(), true),
        _ => (Fields::new(), false),
    }
}

fn write_paint(paint: &Paint, raw: Option<&Value>) -> Value {
    let (mut out, known) = base(raw);
    let old = raw.map(|v| read_paint(v, usize::from(paint.origin.number().unwrap_or(0))));
    if old.as_ref() == Some(paint) {
        return Value::Object(out);
    }
    let changed = |same: fn(&Paint, &Paint) -> bool| old.as_ref().is_none_or(|o| !same(o, paint));
    if changed(|a, b| a.kind == b.kind) && !(known && paint.kind == PaintKind::Other) {
        out.insert("type", wire(paint.kind.wire()));
    }
    out.insert("opacity", Value::Float(paint.opacity));
    out.insert("visible", Value::Bool(paint.visible));
    out.insert("blendMode", wire(paint.blend.wire()));
    if paint.kind == PaintKind::Solid || changed(|a, b| a.color == b.color) {
        out.insert("color", write_color(paint.color));
    }
    if changed(|a, b| a.var == b.var) {
        match &paint.var {
            Some(var) => out.insert("colorVar", write_alias(var, "COLOR")),
            None => out.shift_remove("colorVar"),
        };
    }
    if changed(|a, b| a.stops == b.stops) && !paint.stops.is_empty() {
        write_stops(&mut out, &paint.stops);
    }
    if changed(|a, b| a.transform == b.transform) {
        out.insert("transform", write_matrix(paint.transform));
    }
    if paint.kind == PaintKind::Image {
        write_image(&mut out, paint, old.as_ref());
    }
    Value::Object(out)
}

fn write_stops(out: &mut Fields, stops: &[Stop]) {
    let plain = |s: &Stop| object([("color", write_color(s.color)), ("position", Value::Float(s.at))]);
    out.insert("stops", Value::Array(stops.iter().map(plain).collect()));
    if stops.iter().all(|s| s.var.is_none()) {
        out.shift_remove("stopsVar");
        return;
    }
    let bound = stops.iter().map(|s| {
        let mut value = plain(s);
        if let (Value::Object(fields), Some(var)) = (&mut value, &s.var) {
            fields.insert("colorVar", write_alias(var, "COLOR"));
        }
        value
    });
    out.insert("stopsVar", Value::Array(bound.collect()));
}

fn write_image(out: &mut Fields, paint: &Paint, old: Option<&Paint>) {
    if old.is_none_or(|o| o.image != paint.image) {
        for stale in ["imageThumbnail", "thumbHash", "thumbHashBase64", "animatedImage"] {
            out.shift_remove(stale);
        }
        match &paint.image {
            Some(hash) => out.insert("image", object([("hash", write_hash(hash))])),
            None => out.shift_remove("image"),
        };
    }
    out.insert("imageScaleMode", wire(paint.mode.wire()));
    out.insert("scale", Value::Float(paint.scale));
    out.insert("rotation", Value::Float(paint.rotation));
    if old.is_none_or(|o| o.adjust != paint.adjust) {
        out.shift_remove("filterColorAdjust");
        match paint.adjust {
            Some(adjust) => {
                let mut fields = match out.get("paintFilter") {
                    Some(Value::Object(fields)) => fields.clone(),
                    _ => Fields::default(),
                };
                fields.extend(Adjust::NAMES.into_iter().zip(adjust.amounts().map(Value::Float)));
                out.insert("paintFilter", Value::Object(fields));
            }
            None => _ = out.shift_remove("paintFilter"),
        }
    }
}

pub fn read_effects(value: &Value) -> Arc<[Effect]> {
    items(value).iter().enumerate().filter_map(|(at, v)| read_effect(v, at)).collect()
}

fn read_effect(value: &Value, at: usize) -> Option<Effect> {
    let kind = EffectKind::from_wire(name_at(value, "type")?)?;
    let glass = (kind == EffectKind::Glass).then(|| {
        let or = Glass::default();
        Glass {
            refraction: num_at(value, "refractionIntensity").unwrap_or(or.refraction),
            depth: num_at(value, "refractionRadius").unwrap_or(or.depth),
            dispersion: num_at(value, "chromaticAberration").unwrap_or(or.dispersion),
            light: num_at(value, "specularIntensity").unwrap_or(or.light),
            angle: num_at(value, "specularAngle").unwrap_or(or.angle),
            splay: num_at(value, "bevelSize").unwrap_or(or.splay),
        }
    });
    Some(Effect {
        kind,
        color: value.get("color").and_then(read_color).unwrap_or(Rgba([0.0, 0.0, 0.0, 0.25])),
        offset: value.get("offset").and_then(read_vector).unwrap_or(if is_shadow(kind) { [0.0; 2] } else { Effect::default().offset }),
        radius: num_at(value, "radius").unwrap_or(0.0),
        spread: num_at(value, "spread").unwrap_or(0.0),
        visible: value.get("visible").and_then(Value::as_bool).unwrap_or(true),
        blend: name_at(value, "blendMode").and_then(Blend::from_wire).unwrap_or(Blend::Normal),
        behind: is_shadow(kind) && value.get("showShadowBehindNode").and_then(Value::as_bool).unwrap_or(false),
        var: value.get("colorVar").and_then(var_ref),
        glass,
        grain: read_grain(value),
        ramp: (name_at(value, "blurOpType") == Some("PROGRESSIVE")).then(|| {
            let point = |key, or| value.get(key).and_then(read_vector).unwrap_or(or);
            let radius = num_at(value, "startRadius").unwrap_or(0.0);
            (point("startOffset", [0.5, 0.0]), point("endOffset", [0.5, 1.0]), radius)
        }),
        origin: Slot::new(at, false),
    })
}

fn is_shadow(kind: EffectKind) -> bool {
    matches!(kind, EffectKind::DropShadow | EffectKind::InnerShadow)
}

fn read_grain(value: &Value) -> Grain {
    let or = Grain::default();
    Grain {
        kind: name_at(value, "noiseType").and_then(NoiseKind::from_wire).unwrap_or_default(),
        size: value.get("noiseSize").and_then(read_vector).unwrap_or(or.size),
        density: num_at(value, "density").unwrap_or(or.density),
        opacity: num_at(value, "opacity").unwrap_or(or.opacity),
        second: value.get("secondaryColor").and_then(read_color).unwrap_or(or.second),
        clip: value.get("clipToShape").and_then(Value::as_bool).unwrap_or(or.clip),
    }
}

/// Unknown effect kinds are not in the model, so they are carried over from the raw list.
pub fn write_effects(after: &[Effect], raw: Option<&Value>) -> Value {
    let raw = raw.map_or(&[][..], items);
    let mut out: Vec<Value> =
        after.iter().map(|effect| write_effect(effect, effect.origin.of(raw))).collect();
    out.extend(raw.iter().filter(|v| read_effect(v, 0).is_none()).cloned());
    Value::Array(out)
}

fn write_effect(effect: &Effect, raw: Option<&Value>) -> Value {
    let (mut out, _) = base(raw);
    let old = raw.and_then(|v| read_effect(v, 0));
    if old.as_ref() == Some(effect) {
        return Value::Object(out);
    }
    out.insert("type", wire(effect.kind.wire()));
    out.insert("radius", Value::Float(effect.radius));
    out.insert("visible", Value::Bool(effect.visible));
    out.insert("blendMode", wire(effect.blend.wire()));
    let or = Effect::default();
    if is_shadow(effect.kind) || (effect.offset, effect.spread, effect.behind) != (or.offset, or.spread, or.behind) {
        out.insert("offset", vector(effect.offset[0], effect.offset[1]));
        out.insert("spread", Value::Float(effect.spread));
        out.insert("showShadowBehindNode", Value::Bool(effect.behind));
    }
    if !matches!(effect.kind, EffectKind::LayerBlur | EffectKind::BackgroundBlur) || effect.color != or.color {
        out.insert("color", write_color(effect.color));
    }
    if matches!(effect.kind, EffectKind::Noise | EffectKind::Texture) || effect.grain != or.grain {
        let grain = effect.grain;
        out.insert("noiseSize", vector(grain.size[0], grain.size[1]));
        out.insert("density", Value::Float(grain.density));
        out.insert("opacity", Value::Float(grain.opacity));
        out.insert("noiseType", wire(grain.kind.wire()));
        out.insert("secondaryColor", write_color(grain.second));
        out.insert("clipToShape", Value::Bool(grain.clip));
    }
    if let Some((start, end, radius)) = effect.ramp {
        out.insert("blurOpType", wire("PROGRESSIVE"));
        out.insert("startOffset", vector(start[0], start[1]));
        out.insert("endOffset", vector(end[0], end[1]));
        out.insert("startRadius", Value::Float(radius));
    } else if out.contains_key("blurOpType") {
        out.insert("blurOpType", wire("NORMAL"));
    }
    match &effect.var {
        Some(var) => out.insert("colorVar", write_alias(var, "COLOR")),
        None => out.shift_remove("colorVar"),
    };
    if let Some(glass) = effect.glass {
        for (key, value) in [
            ("refractionIntensity", glass.refraction),
            ("refractionRadius", glass.depth),
            ("chromaticAberration", glass.dispersion),
            ("specularIntensity", glass.light),
            ("specularAngle", glass.angle),
            ("bevelSize", glass.splay),
        ] {
            out.insert(key, Value::Float(value));
        }
    }
    Value::Object(out)
}
