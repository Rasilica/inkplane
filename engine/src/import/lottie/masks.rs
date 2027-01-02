//! What hides parts of layers: masks of their own, and other layers as mattes.

use super::{
    anim::{self, Mix as _, Prop},
    layers::Reader,
    look::BLUR,
    place::{Piece, boxed, growth},
    shapes::{Maker, Scope, fade, items},
};
use kurbo::{BezPath, Rect, Shape as _};
use serde_json::{Value, json};

/// What of another layer decides what is seen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Matte {
    Alpha,
    NoAlpha,
    Light,
    NoLight,
}

impl Matte {
    pub fn read(value: &Value) -> Option<Self> {
        [Self::Alpha, Self::NoAlpha, Self::Light, Self::NoLight].get((value.as_u64()? as usize).checked_sub(1)?).copied()
    }

    pub fn is_inverted(self) -> bool {
        matches!(self, Self::NoAlpha | Self::NoLight)
    }

    /// The mask that layers are for what is shown.
    pub fn mask(self, mut layers: Vec<Piece>, shown: &[Piece], maker: &mut Maker) -> Piece {
        if self.is_inverted() {
            // On white, the difference to what is white too is dark where that is.
            if self == Self::NoAlpha && !layers.iter_mut().all(|p| whiten(&mut p.json)) {
                maker.drawing.skip("picture in an inverted matte");
            }
            let mut matte = boxed(layers);
            matte.json["blendMode"] = json!("DIFFERENCE");
            let area = room(shown).inflate(1.0, 1.0);
            layers = vec![Piece { json: json!({"type": "RECTANGLE", "x": area.x0, "y": area.y0, "width": area.width(), "height": area.height(), "fills": "#FFFFFF", "strokes": []}), area }, matte];
        }
        let mut mask = boxed(layers);
        let kind = if self == Self::Alpha { "ALPHA" } else { "LUMINANCE" };
        (mask.json["isMask"], mask.json["maskType"], mask.json["name"]) = (json!(true), json!(kind), json!("Matte"));
        mask
    }
}

/// Paint a layer and all in it white where it is painted, and say whether that worked.
fn whiten(json: &mut Value) -> bool {
    let Some(layer) = json.as_object_mut() else { return true };
    let mut is_done = true;
    let white = |color: &mut Value| {
        let solid = color.as_str().and_then(|c| c.get(7..9)).unwrap_or("").to_owned();
        *color = json!(format!("#FFFFFF{solid}"));
    };
    for (key, value) in layer.iter_mut() {
        match key.as_str() {
            "fills" | "strokes" if value.is_string() => white(value),
            "fills" | "strokes" | "effects" => for paint in value.as_array_mut().into_iter().flatten() {
                is_done &= paint["type"] != "IMAGE";
                paint["stops"].as_array_mut().into_iter().flatten().for_each(|stop| white(&mut stop["color"]));
                if paint["stops"].is_null() {
                    paint.as_object_mut().map(|p| p.shift_remove("stops"));
                }
                if let Some(color) = paint.get_mut("color") {
                    white(color);
                }
            },
            "motion" => if let Some(tracks) = value.as_object_mut() {
                tracks.retain(|field, _| !field.ends_with("/color"));
            },
            "children" => for child in value.as_array_mut().into_iter().flatten() {
                is_done &= whiten(child);
            },
            _ => {}
        }
    }
    // Blending would make white something else.
    layer.shift_remove("blendMode");
    is_done
}

fn room(shown: &[Piece]) -> Rect {
    shown.iter().map(|p| p.area).reduce(|a, b| a.union(b)).unwrap_or(Rect::ZERO)
}

/// A frame with a mask and what is seen through it, which is as large as that.
pub fn behind(mask: Piece, shown: Vec<Piece>) -> Piece {
    let area = room(&shown);
    boxed(std::iter::once(Piece { area, ..mask }).chain(shown).collect())
}

impl<'a> Reader<'a> {
    /// All masks of a layer as one. Each goes on from what those before it let through.
    pub fn masks(&mut self, layer: &'a Value, scope: &Scope, shown: &[Piece]) -> Result<Option<Piece>, String> {
        let mut out: Option<Vec<Piece>> = None;
        for one in items(&layer["masksProperties"]) {
            let is_inverted = one["inv"] == true;
            let mode = one["mode"].as_str().unwrap_or("a");
            if mode == "n" {
                continue;
            }
            let Some(path) = anim::path(&one["pt"], &scope.clock).map(|p| anim::placed(&p, scope.by)) else {
                self.maker.drawing.skip("path that cannot be read");
                continue;
            };
            let opacity = self.maker.number(&one["o"], &scope.clock, 100.0).map(|o| (o / 100.0).clamp(0.0, 1.0));
            let cover = match mode {
                "a" | "l" => {
                    let cover = self.cover(one, &path, is_inverted, &opacity, scope, shown)?;
                    out.get_or_insert_default().extend(cover);
                    continue;
                }
                "i" | "d" => self.cover(one, &path, is_inverted, &opacity, scope, shown)?.into_iter().collect(),
                "s" => {
                    let mut cover = self.cover(one, &path, !is_inverted, &Prop::still(1.0), scope, shown)?.into_iter().collect::<Vec<_>>();
                    // What is cut away by half is still there by half.
                    let rest = opacity.map(|o| 1.0 - o);
                    if rest.peak() > 0.0 {
                        cover.extend(self.cover(one, &path, is_inverted, &rest, scope, shown)?);
                    }
                    cover
                }
                "f" => match out.take() {
                    None => self.cover(one, &path, is_inverted, &opacity, scope, shown)?.into_iter().collect(),
                    Some(before) => {
                        // What only one of the two lets through.
                        let other: Vec<Piece> = self.cover(one, &path, is_inverted, &opacity, scope, shown)?.into_iter().collect();
                        let mut both = Vec::new();
                        for (inside, outside) in [(&before, &other), (&other, &before)] {
                            both.push(if outside.is_empty() { inside.clone() } else { vec![behind(Matte::NoAlpha.mask(outside.clone(), shown, &mut self.maker), inside.clone())] });
                        }
                        both.concat()
                    }
                },
                _ => {
                    self.maker.drawing.skip("kind of mask");
                    continue;
                }
            };
            if mode == "f" {
                out = Some(cover);
                continue;
            }
            out = Some(match out {
                Some(before) if !before.is_empty() => vec![behind(masking(cover, room(shown)), before)],
                Some(none) => none,
                None => cover,
            });
        }
        Ok(out.map(|pieces| masking(pieces, room(shown))))
    }

    /// A white layer where a mask is, or everywhere else.
    fn cover(&mut self, one: &Value, path: &Prop<BezPath>, is_inverted: bool, opacity: &Prop<f64>, scope: &Scope, shown: &[Piece]) -> Result<Option<Piece>, String> {
        if anim::number(&one["x"], 0, &scope.clock).is_some_and(|x| !x.is_still() || *x.first() != 0.0) {
            self.maker.drawing.skip("mask that is grown");
        }
        let room = room(shown);
        // What an inverted mask lets through lies between it and a box around everything.
        let path = if is_inverted {
            let far = path.keys.iter().fold(room, |room, k| room.union(k.value.bounding_box())).inflate(room.width().max(100.0), room.height().max(100.0));
            let around = BezPath::from_vec(far.path_elements(0.1).collect());
            path.map(|p| around.iter().chain(p.iter()).collect())
        } else {
            path.clone()
        };
        let bounds = path.first().bounding_box();
        if !bounds.is_finite() || bounds.is_zero_area() && path.is_still() {
            return Ok(None);
        }
        let placed = anim::placed(&path, kurbo::Affine::translate(-bounds.origin().to_vec2()));
        let mut json = json!({"type": "VECTOR", "name": "Mask", "x": bounds.x0.show(), "y": bounds.y0.show(),
            "svgPath": placed.first().show(), "fillRule": if is_inverted { "EVENODD" } else { "NONZERO" }, "fills": "#FFFFFF", "strokes": []});
        if let Some(keys) = placed.show(self.maker.end) {
            json["motion"] = json!({"path": keys});
        }
        fade(&mut json, opacity, self.maker.end);
        if anim::list(&one["f"]).is_some_and(|f| f.len() > 1 && f[0] != f[1]) {
            self.maker.drawing.skip("mask that is softer along one side");
        }
        let soft = self.maker.number(&one["f"], &scope.clock, 0.0).map(|f| (f * BLUR * growth(scope.by)).clamp(0.0, 500.0));
        if soft.peak() > 0.0 {
            json["effects"] = json!([{"type": "LAYER_BLUR", "radius": soft.first().show()}]);
            if let Some(keys) = soft.show(self.maker.end) {
                json["motion"]["effects/0/radius"] = keys;
            }
        }
        self.maker.made()?;
        Ok(Some(Piece { json, area: room }))
    }
}

/// Layers as a mask.
fn masking(mut pieces: Vec<Piece>, area: Rect) -> Piece {
    let mut mask = if pieces.len() == 1 && pieces[0].json["type"] == "VECTOR" { pieces.remove(0) } else if pieces.is_empty() {
        // Nothing gets through.
        Piece { json: json!({"type": "FRAME", "fills": [], "x": area.x0, "y": area.y0, "width": area.width().max(0.01), "height": area.height().max(0.01)}), area }
    } else {
        boxed(pieces)
    };
    (mask.json["isMask"], mask.json["maskType"], mask.json["name"]) = (json!(true), json!("ALPHA"), json!("Mask"));
    mask
}
