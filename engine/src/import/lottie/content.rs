//! What layers show: compositions, plain colors, pictures, shapes and texts.

use super::{
    anim::{self, Clock, Mix as _},
    layers::{Comp, Reader},
    place::{Piece, growth, parts, seat},
    shapes::{Scope, items},
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use kurbo::Affine;
use serde_json::{Value, json};

/// How far below the middle of a line its letters stand, as a share of their size.
const BASELINE: f64 = 0.36;

impl<'a> Reader<'a> {
    pub fn content(&mut self, comp: &Comp<'a>, layer: &'a Value, scope: &Scope<'a>) -> Result<Vec<Piece>, String> {
        let size = |w: &str, h: &str| [w, h].map(|key| layer[key].as_f64().filter(|v| (0.0..=1e5).contains(v)).unwrap_or(0.0));
        let piece = match layer["ty"].as_u64() {
            Some(0) => self.nested(comp, layer, scope, size("w", "h"))?,
            Some(1) => {
                let color = layer["sc"].as_str().filter(|c| c.starts_with('#') && c.is_ascii()).unwrap_or("#000000");
                Some(self.sized(json!({"type": "RECTANGLE", "fills": color, "strokes": []}), scope, size("sw", "sh")))
            }
            Some(2) => self.picture(layer, scope),
            Some(4) => return self.maker.shapes(items(&layer["shapes"]), scope),
            Some(5) => self.text(layer, scope),
            Some(3) => None,
            Some(6) => { self.maker.drawing.skip("sound"); None }
            Some(13) => { self.maker.drawing.skip("camera"); None }
            _ => { self.maker.drawing.skip("kind of layer"); None }
        };
        Ok(piece.into_iter().collect())
    }

    fn sized(&mut self, mut json: Value, scope: &Scope, size: [f64; 2]) -> Piece {
        let (area, _, is_rough) = seat(&mut json, scope.by, size);
        if is_rough {
            self.maker.drawing.skip("skew");
        }
        Piece { json, area }
    }

    fn nested(&mut self, comp: &Comp<'a>, layer: &'a Value, scope: &Scope<'a>, size: [f64; 2]) -> Result<Option<Piece>, String> {
        let Some(asset) = layer["refId"].as_str().and_then(|id| self.assets.get(id).copied()) else {
            self.maker.drawing.skip("composition that is not in the file");
            return Ok(None);
        };
        let clock = match anim::number(&layer["tm"], 0, &comp.clock) {
            Some(seconds) => Clock::told(&seconds, self.maker.step),
            None => comp.clock.inside(layer["st"].as_f64().unwrap_or(0.0), layer["sr"].as_f64().filter(|s| s.abs() > 1e-6).unwrap_or(1.0), self.maker.end),
        };
        let scale = parts(scope.by).scale;
        let layers = self.comp(&Comp { layers: items(&asset["layers"]), clock, by: Affine::scale_non_uniform(scale.x, scale.y), depth: comp.depth + 1 })?;
        if layers.is_empty() || size.contains(&0.0) {
            return Ok(None);
        }
        let children: Vec<Value> = layers.into_iter().map(|p| p.json).collect();
        Ok(Some(self.sized(json!({"type": "FRAME", "fills": [], "clipsContent": true, "children": children}), scope, size)))
    }

    fn picture(&mut self, layer: &'a Value, scope: &Scope) -> Option<Piece> {
        let id = layer["refId"].as_str()?;
        let asset = self.assets.get(id).copied()?;
        let size = ["w", "h"].map(|key| asset[key].as_f64().filter(|v| (0.0..=1e5).contains(v)).unwrap_or(100.0));
        let mut json = json!({"type": "RECTANGLE", "fills": "#D9D9D9", "strokes": []});
        let is_known = self.maker.drawing.pictures.iter().any(|(name, _)| name == id);
        let bytes = if is_known { None } else { self.bytes(asset) };
        if let Some(bytes) = bytes {
            self.maker.drawing.pictures.push((id.to_owned(), bytes));
        } else if !is_known {
            self.maker.drawing.skip("picture that is not in the file");
            return Some(self.sized(json, scope, size));
        }
        json["fills"] = json!([{"type": "IMAGE", "image": id, "scaleMode": "CROP"}]);
        Some(self.sized(json, scope, size))
    }

    /// A picture in the text of the file or beside it in its archive. Others are not looked up.
    fn bytes(&self, asset: &Value) -> Option<Vec<u8>> {
        let path = asset["p"].as_str()?;
        if let Some(data) = path.strip_prefix("data:") {
            return BASE64_STANDARD.decode(data.split_once(";base64,")?.1.trim()).ok();
        }
        self.files.get(path.rsplit('/').next()?).cloned()
    }

    fn text(&mut self, layer: &'a Value, scope: &Scope) -> Option<Piece> {
        let data = &layer["t"];
        let states = items(&data["d"]["k"]);
        if states.len() > 1 {
            self.maker.drawing.skip("text that changes");
        }
        if !items(&data["a"]).is_empty() {
            self.maker.drawing.skip("letters that move");
        }
        if data["p"]["m"].is_number() {
            self.maker.drawing.skip("text along a path");
        }
        let given = &states.first()?["s"];
        let words = given["t"].as_str()?.replace("\r\n", "\n").replace(['\r', '\u{3}'], "\n");
        if words.trim().is_empty() {
            return None;
        }
        let number = |key: &str, or: f64| given[key].as_f64().unwrap_or(or);
        let grown = growth(scope.by);
        let size = number("s", 16.0).clamp(0.1, 5000.0);
        let height = Some(number("lh", 0.0)).filter(|h| *h > 0.0).unwrap_or(size * 1.2);
        let color = |key: &str| anim::list(&json!({"k": given[key]})).filter(|c| c.len() >= 3).map(|c| anim::Tint([c[0], c[1], c[2]]).hex());
        let font = given["f"].as_str().unwrap_or("");
        let (family, weight, is_italic) = self.font(font);
        let align = match given["j"].as_u64() { Some(1) => "RIGHT", Some(2) => "CENTER", Some(3..=6) => "JUSTIFIED", _ => "LEFT" };
        let longest = words.lines().map(|l| l.chars().count()).max().unwrap_or(1) as f64;
        let room = |key: &str| Some([given[key][0].as_f64()?, given[key][1].as_f64()?]);
        // A line without a box begins, ends or has its middle at the origin, and stands on it.
        let raise = number("ls", 0.0);
        let track = number("tr", 0.0) / 1000.0 * size;
        // What comes after the last letter does not count.
        let share = match align { "RIGHT" => 1.0, "CENTER" => 0.5, _ => 0.0 };
        let top = -height / 2.0 - size * BASELINE - raise;
        let (at, wide) = if let Some(space) = room("sz") {
            let [x, y] = room("ps").unwrap_or([0.0, 0.0]);
            // The first line hangs from the top, however far it is to the next.
            ([x + track * share, y + self.ascent(font) * size + top], space)
        } else {
            let width = longest * size * 1.1 + size;
            ([(track - width) * share, top], [width, height * words.lines().count() as f64])
        };
        let mut json = json!({"type": "TEXT", "characters": words, "fontFamily": family, "fontWeight": weight, "italic": is_italic, "fontSize": (size * grown).show(),
            "lineHeight": (height * grown).show(), "letterSpacing": (track * grown).show(), "textAlignHorizontal": align,
            "fills": color("fc").map_or_else(|| json!([]), Value::from)});
        if let Some(line) = color("sc").filter(|_| number("sw", 0.0) > 0.0) {
            (json["strokes"], json["strokeWeight"], json["strokeAlign"]) = (json!(line), (number("sw", 1.0) * grown).show(), json!("CENTER"));
        }
        if number("ca", 0.0) == 1.0 {
            json["textCase"] = json!("UPPER");
        }
        let place = Scope { by: scope.by * Affine::translate((at[0], at[1])), ..scope.clone() };
        let mut piece = self.sized(json, &place, wide);
        if align == "LEFT" && room("sz").is_none() {
            // As wide as its words, whatever the font.
            piece.json["textAutoResize"] = json!("WIDTH_AND_HEIGHT");
        }
        Some(piece)
    }

    /// How far the first line of a box is from its top, as a share of the size of its letters.
    fn ascent(&self, name: &str) -> f64 {
        let known = items(&self.fonts["list"]).iter().find(|f| f["fName"] == name);
        known.and_then(|f| f["ascent"].as_f64()).filter(|a| (1.0..200.0).contains(a)).unwrap_or(75.0) / 100.0
    }

    fn font(&self, name: &str) -> (String, u64, bool) {
        let known = items(&self.fonts["list"]).iter().find(|f| f["fName"] == name);
        let family = known.and_then(|f| f["fFamily"].as_str()).unwrap_or_else(|| name.split('-').next().unwrap_or(name)).to_owned();
        let style = known.and_then(|f| f["fStyle"].as_str()).unwrap_or_else(|| name.split_once('-').map_or("", |n| n.1)).to_lowercase().replace([' ', '-'], "");
        const WEIGHTS: [(&str, u64); 13] = [("thin", 100), ("extralight", 200), ("ultralight", 200), ("semibold", 600), ("demibold", 600), ("extrabold", 800),
            ("ultrabold", 800), ("light", 300), ("medium", 500), ("black", 900), ("heavy", 900), ("bold", 700), ("regular", 400)];
        let weight = WEIGHTS.iter().find(|(word, _)| style.contains(word)).map_or(400, |w| w.1);
        (if family.is_empty() { "Inter".into() } else { family }, weight, style.contains("italic") || style.contains("oblique"))
    }
}
