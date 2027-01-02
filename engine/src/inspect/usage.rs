//! What a design is made of and how often: colors, text styles, distances, corners, and
//! structures that repeat and could be components.

use super::MOST;
use crate::{api, doc::Result, edit::Editor, id::Id, node::*};
use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::{Value, json};
use std::sync::Arc;

/// Layers named with each entry, to go to them.
const EXAMPLES: usize = 50;
/// How deep two layers are compared to tell whether they are built alike.
const DEPTH: usize = 6;
/// Colors closer than this in OKLab are hard to tell apart.
const ALIKE: f32 = 0.03;

pub const PARTS: &[&str] = &["colors", "texts", "spacing", "corners", "repeats"];

#[derive(Default)]
struct Tally {
    index: FxHashMap<String, usize>,
    /// What was seen, how often, and where.
    list: Vec<(Value, usize, Vec<Id>)>,
}

impl Tally {
    fn add(&mut self, what: Value, id: Id) {
        let at = *self.index.entry(what.to_string()).or_insert_with(|| {
            self.list.push((what, 0, Vec::new()));
            self.list.len() - 1
        });
        let (_, count, ids) = &mut self.list[at];
        *count += 1;
        if ids.len() < EXAMPLES && ids.last() != Some(&id) {
            ids.push(id);
        }
    }

    /// From the most used to the least.
    fn show(mut self, limit: usize) -> (usize, Vec<Value>) {
        let total = self.list.len();
        self.list.sort_by_key(|(_, count, _)| std::cmp::Reverse(*count));
        let one = |(mut what, count, ids): (Value, usize, Vec<Id>)| {
            what["count"] = count.into();
            what["ids"] = ids.iter().map(Id::to_string).collect();
            what
        };
        (total, self.list.into_iter().take(limit).map(one).collect())
    }
}

fn oklab(color: Rgba) -> [f32; 3] {
    let [r, g, b, _] = color.0.map(|v| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// Four sides or corners, each value once.
fn distinct(four: [f32; 4]) -> impl Iterator<Item = f32> {
    (0..4).filter(move |i| !four[..*i].contains(&four[*i])).map(move |i| four[i])
}

struct Usage<'a> {
    ed: &'a mut Editor,
    colors: Tally,
    texts: Tally,
    gaps: Tally,
    paddings: Tally,
    corners: Tally,
    /// Structure of each layer that could be a component, with its size in layers.
    built: Vec<(String, usize, Id)>,
}

impl Usage<'_> {
    fn name(&self, var: Option<&VarRef>) -> Value {
        let id = match var {
            Some(VarRef::Id(id)) => Some(*id),
            _ => None,
        };
        id.and_then(|id| self.ed.doc.get(id)).map_or(Value::Null, |n| n.name.to_string().into())
    }

    fn paint(&mut self, paints: &[Paint], style: Option<&VarRef>, id: Id) {
        let style = self.name(style);
        for paint in paints.iter().filter(|p| p.visible) {
            let stops = paint.stops.iter().filter(|_| paint.kind != PaintKind::Image).map(|s| (s.color, s.var.as_ref()));
            let solid = (paint.kind == PaintKind::Solid).then_some((paint.color, paint.var.as_ref()));
            for (color, var) in solid.into_iter().chain(stops).collect::<Vec<_>>() {
                self.color(color, var, &style, id);
            }
        }
    }

    fn color(&mut self, color: Rgba, var: Option<&VarRef>, style: &Value, id: Id) {
        let mut what = json!({"color": api::show_color(color)});
        let var = self.name(var);
        if !var.is_null() {
            what["variable"] = var;
        } else if !style.is_null() {
            what["style"] = style.clone();
        }
        self.colors.add(what, id);
    }

    fn layer(&mut self, node: &Node) {
        let id = node.id;
        let styles = node.extra.styles.clone().unwrap_or_default();
        self.paint(&node.strokes, styles.stroke.as_ref(), id);
        for effect in node.effects.iter().filter(|e| e.visible && matches!(e.kind, EffectKind::DropShadow | EffectKind::InnerShadow)) {
            let style = self.name(styles.effect.as_ref());
            self.color(effect.color, effect.var.as_ref(), &style, id);
        }
        if let Some(text) = node.text().filter(|t| !t.characters.is_empty()) {
            let all: Vec<&Arc<Style>> = if text.runs.is_empty() { vec![&text.style] } else { text.runs.iter().map(|r| &r.style).collect() };
            for style in all {
                self.paint(style.fills.as_ref().unwrap_or(&node.fills), styles.fill.as_ref(), id);
                let mut what = Value::Object(api::style(style));
                if let Some(map) = what.as_object_mut() {
                    map.retain(|key, _| !matches!(key.as_str(), "fills" | "hyperlink"));
                }
                let shared = self.name(styles.text.as_ref());
                if !shared.is_null() {
                    what["style"] = shared;
                }
                self.texts.add(what, id);
            }
        } else {
            self.paint(&node.fills, styles.fill.as_ref(), id);
        }
        if let Some(stack) = &node.stack {
            let gaps = match &stack.grid {
                Some(grid) if stack.axis == Axis::Grid => vec![grid.column_gap, grid.row_gap],
                _ if stack.wrap => vec![stack.gap, stack.counter_gap.unwrap_or(stack.gap)],
                _ => vec![stack.gap],
            };
            for gap in gaps {
                self.gaps.add(json!({"value": api::round(gap)}), id);
            }
            for padding in distinct(stack.padding) {
                self.paddings.add(json!({"value": api::round(padding)}), id);
            }
        }
        for corner in distinct(node.corners).filter(|c| *c > 0.0) {
            self.corners.add(json!({"value": api::round(corner)}), id);
        }
    }

    /// How a layer is built, whatever it says and wherever it lies. Also counts what is inside.
    fn built(&self, id: Id, depth: usize) -> (String, usize) {
        let Some(node) = self.ed.doc.get(id) else { return (String::new(), 0) };
        let mut out = node.instance().map_or_else(|| node.kind.wire().to_owned(), |i| format!("INSTANCE {}", i.main));
        if let Some(stack) = &node.stack {
            out += stack.axis.wire();
        }
        let mut size = 1;
        if depth > 0 && node.kind != Kind::Instance {
            out.push('(');
            for child in self.ed.doc.children(id) {
                let (inner, count) = self.built(*child, depth - 1);
                out += &inner;
                out.push(' ');
                size += count;
            }
            out.push(')');
        }
        (out, size)
    }

    /// Layers built alike, the largest first and without those that repeat only as a part of them.
    fn repeats(&mut self, limit: usize) -> Vec<Value> {
        let mut groups: FxHashMap<&str, (usize, Vec<Id>)> = FxHashMap::default();
        for (key, size, id) in &self.built {
            groups.entry(key).or_insert_with(|| (*size, Vec::new())).1.push(*id);
        }
        let mut groups: Vec<_> = groups.into_values().filter(|(_, ids)| ids.len() > 1).collect();
        groups.sort_by_key(|(size, ids)| (std::cmp::Reverse(*size), ids[0]));
        let mut taken: FxHashSet<Id> = FxHashSet::default();
        let mut out = Vec::new();
        for (size, ids) in groups {
            let is_part = ids.iter().all(|id| self.ed.doc.ancestors(*id).any(|n| taken.contains(&n.id)));
            if is_part {
                continue;
            }
            taken.extend(&ids);
            let nodes: Vec<_> = ids.iter().filter_map(|id| self.ed.doc.get(*id)).collect();
            let range = |axis: usize| {
                let all = nodes.iter().map(|n| n.size[axis]);
                json!([api::round(all.clone().fold(f32::MAX, f32::min)), api::round(all.fold(0.0, f32::max))])
            };
            out.push(json!({
                "name": nodes.first().map(|n| n.name.to_string()),
                "count": ids.len(),
                "layers": size,
                "width": range(0),
                "height": range(1),
                "ids": ids.iter().take(EXAMPLES).map(Id::to_string).collect::<Vec<_>>(),
            }));
        }
        // What saves the most work comes first.
        out.sort_by_key(|one| std::cmp::Reverse(one["count"].as_u64().unwrap_or(0) * one["layers"].as_u64().unwrap_or(0)));
        out.truncate(limit);
        out
    }
}

/// Colors nobody named that lie close to one used more often, as [color, closest].
fn alike(colors: &[Value]) -> Vec<Value> {
    let of = |one: &Value| one["color"].as_str().and_then(api::hex);
    let near = |a: Rgba, b: Rgba| {
        let far: f32 = oklab(a).iter().zip(oklab(b)).map(|(a, b)| (a - b) * (a - b)).sum::<f32>().sqrt();
        far < ALIKE && (a.0[3] - b.0[3]).abs() < 0.02
    };
    let mut out = Vec::new();
    for (index, one) in colors.iter().enumerate() {
        let Some(color) = of(one).filter(|_| one.get("variable").is_none() && one.get("style").is_none()) else { continue };
        let closest = colors[..index].iter().find(|other| other["color"] != one["color"] && of(other).is_some_and(|o| near(color, o)));
        if let Some(closest) = closest {
            out.push(json!({"color": one["color"], "closeTo": closest["color"], "count": one["count"], "ids": one["ids"]}));
        }
    }
    out
}

/// Count what is used in a layer or page. The inside of an instance belongs to its component.
pub fn usage(ed: &mut Editor, within: Id, parts: &[String], limit: usize) -> Result<Value> {
    if let Some(unknown) = parts.iter().find(|p| !PARTS.contains(&p.as_str())) {
        return Err(format!("there is nothing to count called `{unknown}`; use {}", PARTS.join(", ")));
    }
    let wants = |part: &str| parts.is_empty() || parts.iter().any(|p| p == part);
    let mut all = Usage {
        ed,
        colors: Tally::default(),
        texts: Tally::default(),
        gaps: Tally::default(),
        paddings: Tally::default(),
        corners: Tally::default(),
        built: Vec::new(),
    };
    let ids: Vec<Id> = all.ed.doc.subtree(within).into_iter().filter(|id| *id != Id::ROOT).take(MOST).collect();
    let mut layers = 0;
    for id in ids {
        let Some(node) = all.ed.scene.node(&all.ed.doc, id) else { continue };
        let is_shown = !matches!(node.kind, Kind::Page | Kind::Document | Kind::Variable | Kind::VariableSet) && node.extra.style_kind == StyleKind::None;
        if !is_shown {
            continue;
        }
        layers += 1;
        all.layer(&node);
        let could_be = matches!(node.kind, Kind::Frame | Kind::Group) && !all.ed.doc.children(id).is_empty() && crate::edit::owner_of(&all.ed.doc, id).is_none();
        if could_be && wants("repeats") {
            let (key, size) = all.built(id, DEPTH);
            all.built.push((key, size, id));
        }
    }
    let mut out = json!({"layers": layers});
    if wants("repeats") {
        out["repeats"] = all.repeats(limit).into();
    }
    if wants("colors") {
        let (total, colors) = all.colors.show(usize::MAX);
        out["colorCount"] = total.into();
        out["similarColors"] = alike(&colors).into();
        out["colors"] = colors.into_iter().take(limit).collect();
    }
    for (part, key, tally) in [("texts", "textStyles", all.texts), ("spacing", "gaps", all.gaps), ("spacing", "paddings", all.paddings), ("corners", "cornerRadii", all.corners)] {
        if wants(part) {
            out[key] = tally.show(limit).1.into();
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use crate::api::session_for_tests as session;
    use serde_json::json;

    #[test]
    fn a_design_is_counted() {
        let mut s = session();
        let card = |title: &str, fill: &str, height: u32| {
            json!({"type": "FRAME", "name": "Card", "layoutMode": "VERTICAL", "itemSpacing": 8, "padding": [16, 16, 12, 16], "cornerRadius": 12, "height": height, "layoutSizingVertical": "FIXED", "fills": fill, "children": [
                {"type": "TEXT", "characters": title, "fontSize": 14, "fills": "#111111"},
                {"type": "FRAME", "name": "Inner", "width": 10, "height": 10, "children": [{"type": "RECTANGLE", "width": 4, "height": 4, "fills": "#FF0000"}]},
            ]})
        };
        for one in [card("하나", "#FFFFFF", 90), card("둘", "#FFFFFF", 120), card("셋", "#FEFEFE", 90)] {
            s.call("create_node", &one).unwrap();
        }
        let out = s.call("analyze_design", &json!({})).unwrap();
        assert_eq!(out["layers"], 12);
        assert_eq!((&out["colors"][0]["color"], &out["colors"][0]["count"]), (&json!("#111111"), &json!(3)), "{}", out["colors"]);
        assert_eq!(out["similarColors"][0]["closeTo"], "#FFFFFF");
        assert_eq!((&out["gaps"][0]["value"], &out["gaps"][0]["count"]), (&json!(8), &json!(3)));
        assert_eq!((&out["paddings"][0]["value"], &out["paddings"][0]["count"]), (&json!(16), &json!(3)));
        assert_eq!((&out["cornerRadii"][0]["value"], &out["cornerRadii"][0]["count"]), (&json!(12), &json!(3)));
        assert_eq!((&out["textStyles"][0]["fontSize"], &out["textStyles"][0]["count"]), (&json!(14), &json!(3)));
        // The inner frames repeat only as a part of the cards.
        assert_eq!(out["repeats"].as_array().unwrap().len(), 1);
        assert_eq!((&out["repeats"][0]["count"], &out["repeats"][0]["layers"], &out["repeats"][0]["height"]), (&json!(3), &json!(4), &json!([90, 120])));
        let one = s.call("analyze_design", &json!({"parts": ["corners"]})).unwrap();
        assert!(one.get("colors").is_none() && one["cornerRadii"].is_array());
        assert!(s.call("analyze_design", &json!({"parts": ["smell"]})).unwrap_err().contains("repeats"));
    }

    #[test]
    fn named_colors_are_told_apart() {
        let mut s = session();
        let set = s.call("create_collection", &json!({"name": "Theme"})).unwrap()["id"].clone();
        let var = s.call("create_variable", &json!({"collection": set, "name": "ink", "type": "COLOR", "value": "#222222"})).unwrap()["id"].clone();
        s.call("create_node", &json!({"type": "RECTANGLE", "width": 9, "height": 9, "fills": [{"type": "SOLID", "color": "#222222", "variable": var}]})).unwrap();
        s.call("create_node", &json!({"type": "RECTANGLE", "width": 9, "height": 9, "fills": "#222222"})).unwrap();
        let out = s.call("analyze_design", &json!({"parts": ["colors"]})).unwrap();
        let named: Vec<_> = out["colors"].as_array().unwrap().iter().map(|c| c.get("variable").is_some()).collect();
        assert_eq!((named.len(), named.iter().filter(|n| **n).count()), (2, 1), "{out}");
    }
}
