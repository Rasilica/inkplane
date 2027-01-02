//! Paints, effects and vector networks as JSON.

use super::value::*;
use crate::{doc::Result, id::Id, node::*};
use kurbo::{Point, Size};
use serde_json::{Value, json};
use std::sync::Arc;

pub fn var_name(target: &VarRef) -> String {
    match target {
        VarRef::Id(id) => id.to_string(),
        VarRef::Key(key) => format!("key:{key}"),
    }
}

pub fn read_var(value: &Value, what: &str) -> Result<Option<VarRef>> {
    if value.is_null() {
        return Ok(None);
    }
    let given = text(value, what)?;
    match given.strip_prefix("key:") {
        Some(key) => Ok(Some(VarRef::Key(key.into()))),
        None => given.parse::<Id>().map(|id| Some(VarRef::Id(id))),
    }
}

/// Properties a variable can set, by their public name and as the format names them.
const BOUND: &[(&str, &str)] = &[
    ("width", "WIDTH"),
    ("height", "HEIGHT"),
    ("minWidth", "MIN_WIDTH"),
    ("minHeight", "MIN_HEIGHT"),
    ("maxWidth", "MAX_WIDTH"),
    ("maxHeight", "MAX_HEIGHT"),
    ("visible", "VISIBLE"),
    ("opacity", "OPACITY"),
    ("cornerRadius", "CORNER_RADIUS"),
    ("topLeftRadius", "RECTANGLE_TOP_LEFT_CORNER_RADIUS"),
    ("topRightRadius", "RECTANGLE_TOP_RIGHT_CORNER_RADIUS"),
    ("bottomRightRadius", "RECTANGLE_BOTTOM_RIGHT_CORNER_RADIUS"),
    ("bottomLeftRadius", "RECTANGLE_BOTTOM_LEFT_CORNER_RADIUS"),
    ("strokeWeight", "STROKE_WEIGHT"),
    ("strokeTopWeight", "BORDER_TOP_WEIGHT"),
    ("strokeRightWeight", "BORDER_RIGHT_WEIGHT"),
    ("strokeBottomWeight", "BORDER_BOTTOM_WEIGHT"),
    ("strokeLeftWeight", "BORDER_LEFT_WEIGHT"),
    ("itemSpacing", "STACK_SPACING"),
    ("counterAxisSpacing", "STACK_COUNTER_SPACING"),
    ("paddingTop", "STACK_PADDING_TOP"),
    ("paddingRight", "STACK_PADDING_RIGHT"),
    ("paddingBottom", "STACK_PADDING_BOTTOM"),
    ("paddingLeft", "STACK_PADDING_LEFT"),
    ("gridRowGap", "GRID_ROW_GAP"),
    ("gridColumnGap", "GRID_COLUMN_GAP"),
    ("characters", "TEXT_DATA"),
    ("fontFamily", "FONT_FAMILY"),
    ("fontStyle", "FONT_STYLE"),
    ("fontSize", "FONT_SIZE"),
    ("lineHeight", "LINE_HEIGHT"),
    ("letterSpacing", "LETTER_SPACING"),
    ("paragraphSpacing", "PARAGRAPH_SPACING"),
    ("paragraphIndent", "PARAGRAPH_INDENT"),
];

pub fn bound_name(wire: &str) -> String {
    BOUND.iter().find(|(_, w)| *w == wire).map_or(wire, |(name, _)| name).to_owned()
}

/// The format's name for a property a variable can set.
pub fn bound_field(name: &str) -> Result<Text> {
    let found = BOUND.iter().find(|(public, wire)| *public == name || *wire == name).map(|(_, wire)| Text::from(*wire));
    found.ok_or_else(|| {
        let names: Vec<_> = BOUND.iter().map(|(name, _)| *name).collect();
        format!("a variable cannot set `{name}`; it can set {}. Give a color its variable inside fills or strokes", names.join(", "))
    })
}

pub fn show_paints(paints: &[Paint]) -> Value {
    paints.iter().map(show_paint).collect()
}

fn show_paint(paint: &Paint) -> Value {
    let mut out = Object::new();
    out.insert("type".into(), paint.kind.public().into());
    if paint.kind == PaintKind::Solid {
        out.insert("color".into(), show_color(paint.color).into());
    }
    if !paint.stops.is_empty() {
        let stop = |s: &Stop| match &s.var {
            Some(var) => json!({"position": round(s.at), "color": show_color(s.color), "variable": var_name(var)}),
            None => json!({"position": round(s.at), "color": show_color(s.color)}),
        };
        out.insert("stops".into(), paint.stops.iter().map(stop).collect());
    }
    if let Some(image) = &paint.image {
        out.insert("image".into(), image.to_string().into());
        out.insert("scaleMode".into(), paint.mode.public().into());
        if paint.mode == ScaleMode::Tile {
            out.insert("scale".into(), round(paint.scale));
        }
        if paint.rotation != 0.0 {
            out.insert("rotation".into(), round(paint.rotation));
        }
    }
    if paint.transform != Matrix::IDENTITY {
        out.insert("transform".into(), paint.transform.0.iter().map(|v| Value::from(f64::from(*v))).collect());
    }
    if let Some(adjust) = paint.adjust {
        let shown = FILTERS.iter().zip(adjust.amounts()).filter(|(_, v)| *v != 0.0).map(|((name, most), v)| ((*name).to_owned(), round(v / most)));
        out.insert("filters".into(), Value::Object(shown.collect()));
    }
    if paint.opacity != 1.0 {
        out.insert("opacity".into(), round(paint.opacity));
    }
    if !paint.visible {
        out.insert("visible".into(), false.into());
    }
    if paint.blend != Blend::Normal {
        out.insert("blendMode".into(), paint.blend.public().into());
    }
    if let Some(var) = &paint.var {
        out.insert("variable".into(), var_name(var).into());
    }
    if let Some(at) = paint.origin.number() {
        // Keeps what this engine does not know about the paint when the list is written back.
        out.insert("origin".into(), at.into());
    }
    out.into()
}

/// A list of paints, one paint, or one color.
pub fn read_paints(value: &Value, what: &str) -> Result<Paints> {
    match value {
        Value::Array(all) => all.iter().map(|v| read_paint(v, what)).collect(),
        Value::Null => Ok(Arc::from([])),
        one => Ok([read_paint(one, what)?].into()),
    }
}

fn slot(value: &Value, is_opaque: bool) -> Slot {
    value.as_u64().map_or(Slot::NONE, |at| Slot::new(at as usize, is_opaque))
}

fn read_paint(value: &Value, what: &str) -> Result<Paint> {
    let mut paint = Paint::default();
    if value.is_string() {
        return solid(paint, color(value, what)?);
    }
    let given = object(value, what)?;
    if let Some(kind) = given.get("type") {
        paint.kind = Named::read(kind, "the type of a paint")?;
    }
    for (key, value) in given {
        match key.as_str() {
            "type" => {}
            "color" => paint.color = color(value, "color")?,
            "opacity" => paint.opacity = share(value, "opacity")?,
            "visible" => paint.visible = flag(value, "visible")?,
            "blendMode" => paint.blend = Named::read(value, "blendMode")?,
            "stops" => paint.stops = list(value, "stops")?.iter().map(read_stop).collect::<Result<_>>()?,
            "angle" => paint.transform = turned(number(value, "angle")?),
            "transform" => paint.transform = matrix(value)?,
            "image" => paint.image = Some(text(value, "image")?.into()),
            "scaleMode" => paint.mode = Named::read(value, "scaleMode")?,
            "scale" => paint.scale = number(value, "scale")?.max(0.001),
            "rotation" => paint.rotation = number(value, "rotation")?,
            "filters" => paint.adjust = filters(value)?,
            "variable" => paint.var = read_var(value, "variable")?,
            "origin" => paint.origin = slot(value, paint.kind == PaintKind::Other),
            other => return Err(format!("a paint has no property `{other}`")),
        }
    }
    let gradient = matches!(paint.kind, PaintKind::Linear | PaintKind::Radial | PaintKind::Angular | PaintKind::Diamond);
    if gradient && paint.stops.len() < 2 {
        return Err("a gradient needs at least two stops".into());
    }
    if paint.kind == PaintKind::Image && paint.image.is_none() {
        return Err("an image paint needs the hash of an image".into());
    }
    if paint.kind == PaintKind::Solid { solid(paint.clone(), paint.color) } else { Ok(paint) }
}

/// The format keeps the transparency of a solid color in the opacity of its paint.
fn solid(paint: Paint, color: Rgba) -> Result<Paint> {
    let [r, g, b, a] = color.0;
    Ok(Paint { color: Rgba([r, g, b, 1.0]), opacity: paint.opacity * a, ..paint })
}

fn read_stop(value: &Value) -> Result<Stop> {
    let given = object(value, "a gradient stop")?;
    let at = share(given.get("position").unwrap_or(&Value::Null), "the position of a stop")?;
    let color = color(given.get("color").unwrap_or(&Value::Null), "the color of a stop")?;
    let var = given.get("variable").map_or(Ok(None), |v| read_var(v, "variable"))?;
    Ok(Stop { at, color, var })
}

fn matrix(value: &Value) -> Result<Matrix> {
    let parts = list(value, "transform")?;
    let mut out = [0.0; 6];
    if parts.len() != 6 {
        return Err("transform has to be six numbers: a, c, e, b, d, f".into());
    }
    for (to, from) in out.iter_mut().zip(parts) {
        *to = number(from, "transform")?;
    }
    Ok(Matrix(out))
}

/// Names of the adjustments and what a file holds for 1, in the order of `Adjust::NAMES`.
const FILTERS: [(&str, f32); 7] = [
    ("tint", 1.0), ("shadows", 1.0), ("highlights", 1.0), ("exposure", 1.0), ("temperature", 1.0), ("saturation", 1.0), ("contrast", 0.3),
];

fn filters(value: &Value) -> Result<Option<Adjust>> {
    let mut out = [0.0; 7];
    for (key, value) in object(value, "filters")? {
        let at = FILTERS.iter().position(|(name, _)| name == key).ok_or_else(|| format!("filters have no property `{key}`"))?;
        out[at] = number(value, key)?.clamp(-1.0, 1.0) * FILTERS[at].1;
    }
    Ok(out.iter().any(|v| *v != 0.0).then(|| Adjust::from_amounts(out)))
}

/// Gradient direction in degrees: 0 runs to the right, 90 down, inside the unit square.
fn turned(degrees: f32) -> Matrix {
    let (sin, cos) = degrees.to_radians().sin_cos();
    // Long enough that the ends reach the corners the direction points at.
    let reach = cos.abs() + sin.abs();
    let (a, c) = (cos / reach, sin / reach);
    Matrix([a, c, 0.5 - (a + c) / 2.0, -sin / reach, cos / reach, 0.5 - (cos - sin) / (2.0 * reach)])
}

pub fn show_effects(effects: &[Effect]) -> Value {
    effects.iter().map(show_effect).collect()
}

fn show_effect(effect: &Effect) -> Value {
    let mut out = Object::new();
    let mut put = |key: &str, value: Value| {
        out.insert(key.into(), value);
    };
    put("type", effect.kind.public().into());
    let shadow = matches!(effect.kind, EffectKind::DropShadow | EffectKind::InnerShadow);
    if shadow {
        put("offset", json!({"x": round(effect.offset[0]), "y": round(effect.offset[1])}));
        put("spread", round(effect.spread));
    }
    if shadow || effect.kind == EffectKind::Noise {
        put("color", show_color(effect.color).into());
    }
    put("radius", round(effect.radius));
    if let Some(glass) = effect.glass {
        put("refraction", round(glass.refraction));
        put("depth", round(glass.depth));
        put("dispersion", round(glass.dispersion));
        put("lightIntensity", round(glass.light));
        put("lightAngle", round(glass.angle));
        put("splay", round(glass.splay));
    }
    if matches!(effect.kind, EffectKind::Noise | EffectKind::Texture) {
        put("noiseType", effect.grain.kind.public().into());
        put("noiseSize", round(effect.grain.size[0]));
        put("density", round(effect.grain.density));
        put("secondaryColor", show_color(effect.grain.second).into());
        put("opacity", round(effect.grain.opacity));
        put("clipToShape", effect.grain.clip.into());
    }
    if let Some((from, to, start)) = effect.ramp {
        put("blurType", "PROGRESSIVE".into());
        put("startRadius", round(start));
        put("startOffset", json!({"x": round(from[0]), "y": round(from[1])}));
        put("endOffset", json!({"x": round(to[0]), "y": round(to[1])}));
    }
    if !effect.visible {
        put("visible", false.into());
    }
    if effect.blend != Blend::Normal {
        put("blendMode", effect.blend.public().into());
    }
    if effect.behind {
        put("showShadowBehindNode", true.into());
    }
    if let Some(var) = &effect.var {
        put("variable", var_name(var).into());
    }
    if let Some(at) = effect.origin.number() {
        put("origin", at.into());
    }
    out.into()
}

pub fn read_effects(value: &Value) -> Result<Arc<[Effect]>> {
    list(value, "effects")?.iter().map(read_effect).collect()
}

fn point(value: &Value, what: &str) -> Result<[f32; 2]> {
    let given = object(value, what)?;
    let part = |key: &str| given.get(key).map_or(Ok(0.0), |v| number(v, what));
    Ok([part("x")?, part("y")?])
}

fn read_effect(value: &Value) -> Result<Effect> {
    let given = object(value, "an effect")?;
    let kind: EffectKind = Named::read(given.get("type").unwrap_or(&Value::Null), "the type of an effect")?;
    let mut effect = Effect { kind, ..Effect::default() };
    let mut glass = Glass::default();
    let mut ramp = ([0.5, 0.0], [0.5, 1.0], 0.0);
    for (key, value) in given {
        match key.as_str() {
            "type" => {}
            "color" => effect.color = color(value, "color")?,
            "offset" => effect.offset = point(value, "offset")?,
            "radius" => effect.radius = positive(value, "radius")?.min(500.0),
            "spread" => effect.spread = number(value, "spread")?,
            "visible" => effect.visible = flag(value, "visible")?,
            "blendMode" => effect.blend = Named::read(value, "blendMode")?,
            "showShadowBehindNode" => effect.behind = flag(value, "showShadowBehindNode")?,
            "variable" => effect.var = read_var(value, "variable")?,
            "refraction" => glass.refraction = share(value, "refraction")?,
            "depth" => glass.depth = positive(value, "depth")?,
            "dispersion" => glass.dispersion = share(value, "dispersion")?,
            "lightIntensity" => glass.light = share(value, "lightIntensity")?,
            "lightAngle" => glass.angle = number(value, "lightAngle")?,
            "splay" => glass.splay = share(value, "splay")?,
            "noiseType" => effect.grain.kind = Named::read(value, "noiseType")?,
            "noiseSize" => effect.grain.size = [positive(value, "noiseSize")?.max(0.1); 2],
            "density" => effect.grain.density = share(value, "density")?,
            "secondaryColor" => effect.grain.second = color(value, "secondaryColor")?,
            "opacity" => effect.grain.opacity = share(value, "opacity")?,
            "clipToShape" => effect.grain.clip = flag(value, "clipToShape")?,
            "blurType" => {}
            "startRadius" => ramp.2 = positive(value, "startRadius")?,
            "startOffset" => ramp.0 = point(value, "startOffset")?,
            "endOffset" => ramp.1 = point(value, "endOffset")?,
            "origin" => effect.origin = slot(value, false),
            other => return Err(format!("an effect has no property `{other}`")),
        }
    }
    effect.glass = (kind == EffectKind::Glass).then_some(glass);
    let progressive = given.get("blurType").and_then(Value::as_str) == Some("PROGRESSIVE");
    effect.ramp = (progressive && matches!(kind, EffectKind::LayerBlur | EffectKind::BackgroundBlur)).then_some(ramp);
    Ok(effect)
}

pub fn show_network(net: &Network, size: [f32; 2]) -> Value {
    // Points are given in the layer's own size, whatever size they were drawn at.
    let part = |to: f32, from: f64| if from > 0.0 { f64::from(to) / from } else { 1.0 };
    let (sx, sy) = (part(size[0], net.size.width), part(size[1], net.size.height));
    let at = |p: Point| [p.x * sx, p.y * sy].map(|v| (v * 1000.0).round() / 1000.0);
    let vertices: Vec<Value> = net
        .vertices
        .iter()
        .map(|v| {
            let [x, y] = at(v.at);
            let mut out = json!({"x": x, "y": y});
            if v.style != 0 {
                out["style"] = v.style.into();
            }
            if let Some(cap) = net.styles.iter().find(|s| s.id == v.style).and_then(|s| s.cap) {
                out["strokeCap"] = cap.public().into();
            }
            out
        })
        .collect();
    let segment = |s: &Segment| {
        let mut out = json!({"start": s.start, "end": s.end});
        if s.start_handle != Point::ZERO || s.end_handle != Point::ZERO {
            out["tangentStart"] = json!(at(s.start_handle));
            out["tangentEnd"] = json!(at(s.end_handle));
        }
        out
    };
    let region = |r: &Region| json!({"windingRule": if r.even_odd { "EVENODD" } else { "NONZERO" }, "loops": r.loops, "style": r.style});
    json!({
        "vertices": vertices,
        "segments": net.segments.iter().map(segment).collect::<Vec<_>>(),
        "regions": net.regions.iter().map(region).collect::<Vec<_>>(),
    })
}

/// The id of a style like `id` that ends lines this way.
fn with_cap(styles: &mut Vec<VectorStyle>, id: u32, cap: Cap) -> u32 {
    let own = styles.iter().find(|s| s.id == id).cloned().unwrap_or_default();
    let alike = |s: &&VectorStyle| VectorStyle { id: 0, ..(*s).clone() } == VectorStyle { id: 0, cap: Some(cap), ..own.clone() };
    if let Some(known) = styles.iter().find(alike) {
        return known.id;
    }
    let next = styles.iter().map(|s| s.id).max().unwrap_or(0) + 1;
    styles.push(VectorStyle { id: next, cap: Some(cap), ..own });
    next
}

/// A network in the layer's own coordinates. Styles and regions of `old` are kept where they fit.
pub fn read_network(value: &Value, old: Option<&Network>) -> Result<Network> {
    let given = object(value, "vectorNetwork")?;
    let index = |v: Option<&Value>| {
        v.and_then(Value::as_u64).and_then(|v| u32::try_from(v).ok()).ok_or("a segment needs the numbers of its start and end point")
    };
    let pair = |v: Option<&Value>| -> Result<Point> {
        let Some(v) = v else { return Ok(Point::ZERO) };
        if v.is_object() {
            let [x, y] = point(v, "a tangent")?;
            return Ok(Point::new(x.into(), y.into()));
        }
        match list(v, "a tangent")? {
            [x, y] => Ok(Point::new(number(x, "a tangent")?.into(), number(y, "a tangent")?.into())),
            _ => Err("a tangent has to be two numbers".into()),
        }
    };
    let mut net = Network { styles: old.map_or_else(Vec::new, |n| n.styles.clone()), ..Network::default() };
    for vertex in list(given.get("vertices").unwrap_or(&Value::Null), "vertices")? {
        let mut style = vertex.get("style").and_then(Value::as_u64).unwrap_or(0) as u32;
        if let Some(cap) = vertex.get("strokeCap") {
            style = with_cap(&mut net.styles, style, Named::read(cap, "strokeCap")?);
        }
        let [x, y] = point(vertex, "a vertex")?;
        net.vertices.push(Vertex { at: Point::new(x.into(), y.into()), style });
    }
    for segment in given.get("segments").map_or(Ok(&[][..]), |v| list(v, "segments"))? {
        net.segments.push(Segment {
            start: index(segment.get("start"))?,
            end: index(segment.get("end"))?,
            start_handle: pair(segment.get("tangentStart"))?,
            end_handle: pair(segment.get("tangentEnd"))?,
            style: 0,
        });
    }
    if net.vertices.len() > 100_000 || net.segments.len() > 200_000 {
        return Err("the vector has too many points".into());
    }
    net.regions = old.map_or_else(Vec::new, |n| n.regions.clone());
    net.size = Size::ZERO;
    Ok(net)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paints_round_trip() {
        let given = json!([
            {"type": "SOLID", "color": "#FF0000", "opacity": 0.5},
            {"type": "GRADIENT_LINEAR", "stops": [{"position": 0, "color": "#FFFFFF"}, {"position": 1, "color": "#00000080"}], "blendMode": "MULTIPLY"},
            {"type": "IMAGE", "image": "abc", "scaleMode": "CROP", "visible": false},
        ]);
        let paints = read_paints(&given, "fills").unwrap();
        assert_eq!(show_paints(&paints), given);
        assert_eq!(read_paints(&json!("#00FF0080"), "fills").unwrap()[0].color, Rgba([0.0, 1.0, 0.0, 1.0]));
    }

    #[test]
    fn wrong_paints_say_what_is_wrong() {
        for (given, part) in [
            (json!([{"type": "GRADIENT_LINEAR", "stops": []}]), "two stops"),
            (json!([{"type": "IMAGE"}]), "hash"),
            (json!([{"type": "PLAID"}]), "SOLID"),
            (json!([{"colour": "#fff"}]), "colour"),
            (json!(["blue"]), "#RRGGBB"),
        ] {
            let error = read_paints(&given, "fills").unwrap_err();
            assert!(error.contains(part), "{error}");
        }
    }

    #[test]
    fn effects_round_trip() {
        let given = json!([
            {"type": "DROP_SHADOW", "color": "#00000040", "offset": {"x": 0, "y": 4}, "radius": 8, "spread": 2},
            {"type": "LAYER_BLUR", "radius": 6},
            {"type": "GLASS", "radius": 4, "refraction": 0.5, "depth": 20, "dispersion": 0.25, "lightIntensity": 1, "lightAngle": -45, "splay": 0.5},
        ]);
        assert_eq!(show_effects(&read_effects(&given).unwrap()), given);
    }

    #[test]
    fn a_gradient_angle_points_where_it_says() {
        for (degrees, start, end) in [(0.0, (0.0, 0.5), (1.0, 0.5)), (90.0, (0.5, 0.0), (0.5, 1.0)), (45.0, (0.0, 0.0), (1.0, 1.0))] {
            let to = turned(degrees).affine();
            let at = |(x, y): (f64, f64)| (to * Point::new(x, y)).x;
            assert!(at(start).abs() < 1e-6 && (at(end) - 1.0).abs() < 1e-6, "{degrees}: {} {}", at(start), at(end));
        }
    }

    #[test]
    fn networks_round_trip_in_layer_size() {
        let given = json!({
            "vertices": [{"x": 0, "y": 0}, {"x": 10, "y": 0}, {"x": 10, "y": 10}],
            "segments": [{"start": 0, "end": 1}, {"start": 1, "end": 2, "tangentStart": [2, 0], "tangentEnd": [0, -2]}],
        });
        let mut net = read_network(&given, None).unwrap();
        net.size = Size::new(10.0, 10.0);
        let shown = show_network(&net, [20.0, 10.0]);
        assert_eq!(shown["vertices"][1]["x"], json!(20.0));
        assert_eq!(shown["segments"][1]["tangentStart"], json!([4.0, 0.0]));
        assert!(read_network(&json!({"vertices": [{"x": 0, "y": 0}], "segments": [{"start": 0}]}), None).is_err());
    }
}
