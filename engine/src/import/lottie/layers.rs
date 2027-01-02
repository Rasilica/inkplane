//! Layers of a composition with their parents, times, masks and mattes.

use super::{
    anim::{self, Clock, Prop},
    look::{self, Looks},
    masks::{Matte, behind},
    place::{Piece, Shell, Way, boxed, growth, nest},
    shapes::{Maker, Scope, fade, name},
};
use kurbo::Affine;
use serde_json::{Value, json};
use std::collections::HashMap;

/// How deep compositions and parents may go.
const DEEPEST: usize = 24;

/// One composition and how it is placed.
pub struct Comp<'a> {
    pub layers: &'a [Value],
    pub clock: Clock,
    pub by: Affine,
    pub depth: usize,
}

/// Pictures beside the animation in its archive, by their names.
pub type Files = HashMap<String, Vec<u8>>;

pub struct Reader<'a> {
    pub maker: Maker,
    pub assets: HashMap<&'a str, &'a Value>,
    pub fonts: &'a Value,
    pub files: &'a Files,
}

impl<'a> Reader<'a> {
    /// The layers of a composition from back to front.
    pub fn comp(&mut self, comp: &Comp<'a>) -> Result<Vec<Piece>, String> {
        if comp.depth > DEEPEST {
            return Err("the compositions of the animation are too deep".into());
        }
        let mut out = Vec::new();
        for (at, layer) in comp.layers.iter().enumerate().rev() {
            // A matte only shows through what it is the matte of, unless the file says otherwise.
            if layer["hd"].as_bool().unwrap_or_else(|| layer["td"].as_f64() == Some(1.0)) {
                continue;
            }
            let Some((shells, mut piece)) = self.layer(comp, layer)? else { continue };
            let Some(kind) = Matte::read(&layer["tt"]) else {
                out.push((shells, piece));
                continue;
            };
            let source = layer["tp"].as_i64().and_then(|ind| comp.layers.iter().find(|l| l["ind"].as_i64() == Some(ind))).or_else(|| comp.layers.get(at.checked_sub(1)?));
            let Some(source) = source else { continue };
            let matte = self.layer(comp, source)?;
            // Where there is no matte, nothing shows.
            if matte.is_none() && !kind.is_inverted() {
                continue;
            }
            let title = piece.json["name"].clone();
            let blend = piece.json.as_object_mut().and_then(|json| json.shift_remove("blendMode"));
            let shown = nest(vec![(shells, piece)]);
            let mut whole = match matte {
                Some(matte) => behind(kind.mask(nest(vec![matte]), &shown, &mut self.maker), shown),
                None => boxed(shown),
            };
            whole.json["name"] = title;
            // It blends with what is behind both.
            if let Some(blend) = blend {
                whole.json["blendMode"] = blend;
            }
            self.maker.made()?;
            out.push((Vec::new(), whole));
        }
        Ok(nest(out))
    }

    /// The transforms of a layer's parents from the outside in, each with a key of its own.
    fn parents(&mut self, comp: &Comp<'a>, layer: &'a Value) -> Vec<((i64, usize), Way)> {
        let mut chain = Vec::new();
        let mut next = layer["parent"].as_i64();
        while let Some(parent) = next.and_then(|ind| comp.layers.iter().find(|l| l["ind"].as_i64() == Some(ind))) {
            chain.push(parent);
            if chain.len() > DEEPEST {
                self.maker.drawing.skip("layer that is its own parent");
                return Vec::new();
            }
            next = parent["parent"].as_i64();
        }
        let ways = |layer: &&Value| {
            let ind = layer["ind"].as_i64().unwrap_or(0);
            Way::read(&layer["ks"], &comp.clock, self.maker.step).into_iter().enumerate().map(|(n, way)| ((ind, n), way)).collect::<Vec<_>>()
        };
        chain.iter().rev().flat_map(ways).collect()
    }

    /// One layer inside the moving frames of its parents, or nothing when it is never seen.
    fn layer(&mut self, comp: &Comp<'a>, layer: &'a Value) -> Result<Option<(Vec<Shell>, Piece)>, String> {
        let end = self.maker.end;
        let time = |key: &str, or: f64| layer[key].as_f64().map_or(or, |frame| comp.clock.seconds(frame));
        let (from, to) = (time("ip", f64::NEG_INFINITY), time("op", f64::INFINITY));
        // One that runs backwards has them the other way around.
        let (from, to) = (from.min(to), from.max(to));
        let mut opacity = self.maker.number(&layer["ks"]["o"], &comp.clock, 100.0).map(|o| (o / 100.0).clamp(0.0, 1.0));
        if comp.clock.is_warped() {
            let window = comp.clock.window(from, to);
            let solid = opacity;
            opacity = Prop::of(&[solid.beats(), window.beats()], self.maker.step, 1e-3, |t| solid.at(t) * window.at(t));
        } else if to <= 0.0 || from >= end {
            return Ok(None);
        }
        if to <= from || opacity.peak() <= 0.0 {
            return Ok(None);
        }
        self.unknown(layer);
        let (mut shells, mut by) = (Vec::new(), comp.by);
        for (key, way) in self.parents(comp, layer) {
            let (moving, inner) = self.maker.enter(&[way], by);
            shells.extend(moving.into_iter().map(|s| Shell { key: Some(key), ..s }));
            by = inner;
        }
        let (own, by) = self.maker.enter(&Way::read(&layer["ks"], &comp.clock, self.maker.step), by);
        if by.determinant().abs() < 1e-12 {
            return Ok(None);
        }
        let scope = Scope { by, clock: comp.clock.clone(), modifiers: Vec::new(), depth: 0 };
        let mut pieces = self.content(comp, layer, &scope)?;
        if pieces.is_empty() {
            return Ok(None);
        }
        if let Some(mask) = self.masks(layer, &scope, &pieces)? {
            pieces = vec![behind(mask, pieces)];
        }
        if !comp.clock.is_warped() {
            opacity = opacity.within(from, to, end);
        }
        let blend = look::blend(&layer["bm"]);
        // Shapes and texts are turned before they get their effects, all others after.
        let is_drawn = matches!(layer["ty"].as_u64(), Some(4 | 5));
        let around = growth(comp.by);
        let mut looks = self.maker.effects(layer, &comp.clock, if is_drawn { around } else { growth(scope.by) });
        let mut outer = if is_drawn { std::mem::take(&mut looks) } else { Looks::default() };
        self.maker.styles(layer, &comp.clock, around, &mut outer);
        let is_plain = |p: &Piece| ["opacity", "effects", "blendMode", "motion", "isMask"].iter().all(|key| p.json.get(key).is_none());
        let needs_none = looks.effects.is_empty() && outer.effects.is_empty() && blend.is_none() && opacity.is_still() && *opacity.first() >= 1.0;
        let own_is_still = own.is_empty();
        let mut piece = if own_is_still && pieces.len() == 1 && (needs_none || is_plain(&pieces[0])) {
            pieces.remove(0)
        } else if own_is_still {
            boxed(pieces)
        } else {
            own.into_iter().rfold(pieces, |inside, shell| vec![shell.around(inside)]).remove(0)
        };
        self.maker.made()?;
        looks.put(&mut piece);
        let is_turned = !own_is_still || piece.json.get("rotation").is_some();
        if !outer.effects.is_empty() && (is_turned || piece.json.get("effects").is_some()) {
            piece = boxed(vec![piece]);
        }
        outer.put(&mut piece);
        fade(&mut piece.json, &opacity, end);
        if let Some(blend) = blend {
            piece.json["blendMode"] = json!(blend);
        }
        name(&mut piece.json, layer);
        Ok(Some((shells, piece)))
    }

    /// Say what of a layer is not taken over.
    fn unknown(&mut self, layer: &Value) {
        let transform = &layer["ks"];
        let turns = |key: &str| anim::is_moving(&transform[key]) || anim::list(&transform[key]).is_some_and(|l| l.iter().any(|v| *v != 0.0));
        let is_deep = layer["ddd"].as_f64() == Some(1.0) && ["rx", "ry", "or"].iter().any(|key| turns(key));
        for (is_there, what) in [(is_deep, "turn in space"), (layer["ao"].as_f64() == Some(1.0), "turn along the way of a layer"), (has_code(transform), "value from an expression")] {
            if is_there {
                self.maker.drawing.skip(what);
            }
        }
    }
}

fn has_code(transform: &Value) -> bool {
    transform.as_object().is_some_and(|map| map.values().any(|v| v["x"].is_string()))
}
