mod assets;
mod export;
mod media;
use model::{FillType, NodeType as N, SceneNode};
use serde_json::{Value, json};
use std::{
    error::Error,
    fs::File,
    io::{Read, Write},
};

fn solid(n: &SceneNode) -> Option<(String, f32)> {
    let fill = n.fills.iter().rev().find(|f| f.visible)?;
    if fill.fill_type != FillType::Solid {
        return None;
    }
    let c = fill.color?;
    Some((c.to_hex(), c.a * fill.opacity))
}
// A plain frame fill belongs to the artboard, not to its editable children.
fn frame_background(n: &SceneNode) -> Option<String> {
    let normal = |mode: Option<&str>| matches!(mode, None | Some("NORMAL" | "PASS_THROUGH"));
    if n.node_type != N::Frame
        || !n.visible
        || n.internal_only
        || n.is_mask
        || n.flip_x
        || n.opacity != 1.
        || !n.corner_radii.is_zero()
        || !normal(n.blend_mode.as_deref())
        || n.visible_strokes().next().is_some()
        || n.effects.iter().any(|e| e.visible)
    {
        return None;
    }
    let mut paints = n.fills.iter().filter(|f| f.visible);
    let fill = paints.next()?;
    if paints.next().is_some()
        || fill.fill_type != FillType::Solid
        || !normal(fill.blend_mode.as_deref())
        || fill.opacity != 1.
    {
        return None;
    }
    fill.color.filter(|c| c.a == 1.).map(|c| c.to_hex())
}

/// The single stroke of a shape, if it can be kept as an exact solid line.
fn line(n: &SceneNode) -> Option<&model::Fill> {
    let mut strokes = n.visible_strokes();
    let stroke = strokes.next()?;
    let w = n.stroke_weight;
    (matches!(n.node_type, N::Rectangle | N::RoundedRectangle | N::Ellipse)
        && strokes.next().is_none()
        && (1.0..=128.).contains(&w)
        && w.fract() == 0.
        && n.stroke_weights
            .is_none_or(|s| [s.0, s.1, s.2, s.3] == [w; 4])
        && n.dash_pattern.is_empty()
        && stroke.blend_mode.as_deref().is_none_or(|m| m == "NORMAL")
        && stroke.fill_type == FillType::Solid)
        .then_some(stroke)
}
fn outline(n: &SceneNode) -> Option<&model::Fill> {
    line(n).filter(|_| n.stroke_align == "INSIDE" && !n.fills.iter().any(|f| f.visible))
}
fn border(n: &SceneNode, fill: &model::Fill) -> Option<Value> {
    let opaque = fill.opacity >= 1.
        && match fill.fill_type {
            FillType::Solid => fill.color.is_some_and(|c| c.a >= 1.),
            FillType::GradientLinear => fill.gradient_stops.iter().all(|s| s.color.a >= 1.),
            FillType::Image => true,
            _ => false,
        };
    let stroke = line(n).filter(|_| opaque)?;
    let color = stroke.color?;
    let percent = (color.a * stroke.opacity * 100.).round();
    let align = match n.stroke_align.as_str() {
        "INSIDE" => "inside",
        "CENTER" => "center",
        "OUTSIDE" => "outside",
        _ => return None,
    };
    (1.0..=100.).contains(&percent).then(|| {
        json!({"color":color.to_hex(),"width":n.stroke_weight as u8,
            "opacity":percent as u8,"align":align})
    })
}

// One editable shadow per filled shape. Never silently pick from a stack.
fn inner_shadow(n: &SceneNode) -> Option<Value> {
    let mut shadows = n
        .effects
        .iter()
        .filter(|e| e.visible && e.effect_type == model::EffectType::InnerShadow);
    let e = shadows.next()?;
    let color = e.color?;
    let opacity = (color.a * 100.).round();
    if shadows.next().is_some()
        || !(1.0..=100.).contains(&opacity)
        || ![e.offset_x, e.offset_y]
            .iter()
            .all(|v| (-128.0..=128.).contains(v))
        || ![e.radius, e.spread].iter().all(|v| (0.0..=64.).contains(v))
    {
        return None;
    }
    Some(json!({"color":color.to_hex(),"opacity":opacity as u8,
        "x":e.offset_x.round() as i32,"y":e.offset_y.round() as i32,
        "blur":e.radius.round() as u8,"spread":e.spread.round() as u8}))
}

fn layer(
    n: &SceneNode,
    x: f32,
    y: f32,
    alpha: f32,
    assets: &mut media::Assets,
    images: &[(String, Vec<u8>)],
) -> Option<Value> {
    let edge = outline(n);
    let fill = edge.or_else(|| n.fills.iter().rev().find(|f| f.visible))?;
    let kind = match n.node_type {
        N::Rectangle | N::RoundedRectangle if fill.fill_type == FillType::Image => "image",
        N::Vector if n.fill_geometry.len() == 1 => "path",
        N::Frame | N::Rectangle | N::RoundedRectangle | N::Component | N::Instance => "rect",
        N::Ellipse => "ellipse",
        N::Text => "text",
        _ => return None,
    };
    let (color, a) = if kind == "image" {
        ("#000000".into(), fill.opacity)
    } else if fill.fill_type == FillType::GradientLinear && fill.gradient_stops.len() >= 2 {
        let c = fill.gradient_stops.first()?.color;
        (c.to_hex(), c.a * fill.opacity)
    } else {
        if let Some(edge) = edge {
            let c = edge.color?;
            (c.to_hex(), c.a * edge.opacity)
        } else {
            solid(n)?
        }
    };
    let font = n.text_style.as_ref();
    let size = font.map(|f| f.font_size.round() as i32);
    let mut l = json!({"kind":kind,"x":x.round() as i32,"y":y.round() as i32,
 "w":(n.width.round() as i32).max(1),"h":(n.height.round() as i32).max(1),
 "color":color,"text":n.text.as_deref().unwrap_or_default(),
 "bold":font.is_some_and(|f|f.font_weight>=600),"stroke":if edge.is_some(){n.stroke_weight.round() as i32}else{0},
 "style":{"opacity":(100.*alpha*a).round() as i32,"fontSize":size}});
    if inkplane::valid_layer_name(&n.name) {
        l["name"] = json!(n.name);
    }
    if let Some(text) = font {
        let size = text.font_size.max(1.);
        if let Some(d) = text.line_height {
            let percent = match d.unit {
                model::Unit::Pixels => d.value * 100. / size,
                model::Unit::Percent => d.value,
                model::Unit::Raw => d.value * 100.,
            };
            l["style"]["leading"] = json!(percent.round().clamp(50., 300.) as i32);
        }
        if let Some(d) = text.letter_spacing {
            let px = match d.unit {
                model::Unit::Pixels => d.value,
                model::Unit::Percent => d.value * size / 100.,
                model::Unit::Raw => d.value * size,
            };
            l["style"]["tracking"] = json!(px.round().clamp(-100., 100.) as i32);
        }
        l["style"]["font"] = json!(match text.font_family.as_str() {
            "Times New Roman" | "Georgia" => "serif",
            "Courier New" | "Menlo" | "Roboto Mono" => "monospace",
            "Arial" => "sans-serif",
            _ => "",
        });
        match text.text_align_horizontal.as_str() {
            "CENTER" => l["style"]["alignText"] = json!("center"),
            "RIGHT" => l["style"]["alignText"] = json!("right"),
            _ => {}
        }
    }
    if edge.is_none()
        && matches!(kind, "rect" | "ellipse" | "image")
        && let Some(shadow) = inner_shadow(n)
    {
        l["style"]["innerShadow"] = shadow;
    }
    for effect in n
        .effects
        .iter()
        .filter(|e| e.visible && e.radius.is_finite())
    {
        let key = match effect.effect_type {
            model::EffectType::LayerBlur => "blur",
            model::EffectType::DropShadow => "shadow",
            _ => continue,
        };
        l["style"][key] = json!(effect.radius.round().clamp(0., 64.) as u8);
    }
    if fill.fill_type == FillType::GradientLinear {
        l["style"]["gradient"] = json!(fill.gradient_stops.last()?.color.to_hex());
    }
    l["style"]["rotation"] = json!(n.rotation.round() as i32);
    if edge.is_none()
        && let Some(border) = border(n, fill)
    {
        l["style"]["border"] = border;
    }
    let radius = n.corner_radii.top_left;
    if matches!(n.node_type, N::Rectangle | N::RoundedRectangle)
        && n.corner_radii.is_uniform()
        && (1.0..=8192.).contains(&radius)
        && radius.fract() == 0.
    {
        l["style"]["radius"] = json!(radius as u16);
    }
    if kind == "image" {
        l["image"] = assets.image(fill.image_hash.as_ref()?, images)?
    }
    if kind == "path" {
        l["points"] = media::polygon(&n.fill_geometry[0].d, n.width, n.height)?
    }
    Some(l)
}
fn selection(range: Option<&str>, count: usize) -> Result<std::ops::Range<usize>, String> {
    let Some(range) = range else {
        if count > 8 {
            return Err(format!(
                "{count} visible frames. Select at most 8 with --frames 1-8 or --frames 9"
            ));
        }
        return Ok(0..count);
    };
    let (a, b) = range.split_once('-').unwrap_or((range, range));
    let parse = |s: &str| s.parse::<usize>().map_err(|_| "expected --frames N or N-M");
    let (first, last) = (parse(a)?, parse(b)?);
    if first == 0 || last < first || last > count || last - first >= 8 {
        return Err(format!(
            "invalid range for {count} visible frames (maximum 8 per import)"
        ));
    }
    Ok(first - 1..last)
}

#[test]
fn selection_limits() {
    assert_eq!(selection(None, 8).unwrap(), 0..8);
    assert!(selection(None, 9).is_err());
    assert_eq!(selection(Some("2-9"), 9).unwrap(), 1..9);
    assert_eq!(selection(Some("9"), 9).unwrap(), 8..9);
    for bad in ["0", "1-9", "9-8", "10", "1-2-3", ""] {
        assert!(selection(Some(bad), 9).is_err());
    }
}

// Only a single flat artboard gets the editor's full layer budget.
fn visit_limit<'a>(
    single: bool,
    count: usize,
    mut children: impl Iterator<Item = &'a SceneNode>,
) -> usize {
    if single
        && (20_000..=100_000).contains(&count)
        && children.all(|n| {
            n.children.is_empty()
                && n.effects.is_empty()
                && n.text.is_none()
                && n.fills.len() == 1
                && n.fills[0].fill_type == FillType::Solid
                && n.visible_strokes().next().is_none()
                && (matches!(n.node_type, N::Rectangle | N::RoundedRectangle | N::Ellipse)
                    || n.node_type == N::Vector
                        && n.fill_geometry.len() == 1
                        && n.fill_geometry[0].d.len() <= 512)
        })
    {
        count + 1
    } else {
        20_000
    }
}

#[test]
fn large_import_budget_is_only_for_flat_shapes() {
    let mut n = SceneNode::new(
        schema::Guid {
            session_id: 1,
            local_id: 2,
        },
        "square",
        N::Rectangle,
    );
    n.fills.push(model::Fill::solid(model::Color {
        r: 1.,
        g: 0.,
        b: 0.,
        a: 1.,
    }));
    let budget =
        |one, count, node: &SceneNode| visit_limit(one, count, std::iter::repeat_n(node, count));
    assert_eq!(budget(true, 100_000, &n), 100_001);
    assert_eq!(budget(true, 100_001, &n), 20_000);
    assert_eq!(budget(false, 100_000, &n), 20_000);
    n.children.push(n.id);
    assert_eq!(budget(true, 100_000, &n), 20_000);
}

fn convert(data: &[u8], range: Option<&str>) -> Result<Value, Box<dyn Error>> {
    let mut file = figfile::parse_fig(data)?;
    if file.product != figfile::Product::Design {
        return Err("expected Figma Design".into());
    }
    let graph = model::build_scene_graph(&file)?;
    let images = std::mem::take(&mut file.images);
    drop(file);
    let mut assets = media::Assets::default();
    let mut frames = vec![];
    let roots = || {
        graph
            .visible_pages()
            .flat_map(|p| graph.children(p.id))
            .filter(|n| {
                n.visible && !n.internal_only && matches!(n.node_type, N::Frame | N::Component)
            })
    };
    let selected = selection(range, roots().count())?;
    for (index, root) in roots()
        .enumerate()
        .skip(selected.start)
        .take(selected.len())
    {
        let limit = visit_limit(
            selected.len() == 1 && root.node_type == N::Frame,
            root.children.len(),
            graph.children(root.id),
        );
        if root.children.len() >= limit {
            return Err("too many nodes".into());
        }
        let background = frame_background(root);
        let mut skipped = 0;
        let mut strokes = 0;
        let mut effects = 0;
        let mut fonts = 0;
        let mut names = 0;
        let mut groups = std::collections::BTreeMap::new();
        let mut stack = vec![(root, 0., 0., 0_f32, 1., None)];
        let mut layers = vec![];
        let mut visited = 0;
        while let Some((n, px, py, angle, a, group)) = stack.pop() {
            visited += 1;
            if visited > limit {
                return Err("too many nodes".into());
            }
            if !n.visible || n.internal_only || n.flip_x || n.is_mask {
                skipped += 1;
                continue;
            }
            let (sin, cos) = angle.to_radians().sin_cos();
            let (hw, hh) = (n.width / 2., n.height / 2.);
            let (cx, cy, rotation) = if n.id == root.id {
                (hw, hh, 0.)
            } else {
                (
                    px + cos * (n.x + hw) - sin * (n.y + hh),
                    py + sin * (n.x + hw) + cos * (n.y + hh),
                    (angle + n.rotation) % 360.,
                )
            };
            let (x, y, alpha) = (cx - hw, cy - hh, a * n.opacity);
            let (sin, cos) = rotation.to_radians().sin_cos();
            let origin = (cx - cos * hw + sin * hh, cy - sin * hw - cos * hh);
            let group = group.or_else(|| {
                matches!(n.node_type, N::Component | N::Instance | N::Group).then_some(visited)
            });
            let backdrop = n.id == root.id && background.is_some();
            let mapped = if backdrop {
                None
            } else {
                layer(n, x, y, alpha, &mut assets, &images)
            };
            let kept_stroke = mapped.as_ref().is_some_and(|l| {
                l["stroke"].as_i64() != Some(0) || !l["style"]["border"].is_null()
            });
            if let Some(mut l) = mapped {
                names += usize::from(!n.name.is_empty() && l.get("name").is_none());
                l["style"]["rotation"] = json!(rotation.round() as i32);
                if let Some(g) = group {
                    l["group"] = json!(g);
                    *groups.entry(g).or_insert(0) += 1;
                }
                layers.push(l)
            } else if !backdrop && n.fills.iter().any(|f| f.visible) {
                skipped += 1;
            }
            strokes += usize::from(n.visible_strokes().next().is_some() && !kept_stroke);
            effects += usize::from(
                n.effects.iter().any(|e| e.visible)
                    || n.fills
                        .iter()
                        .any(|f| f.visible && f.fill_type == FillType::GradientLinear),
            );
            fonts += usize::from(n.text_style.is_some());
            let start = stack.len();
            stack.extend(
                graph
                    .children(n.id)
                    .map(|child| (child, origin.0, origin.1, rotation, alpha, group)),
            );
            stack[start..].reverse();
        }
        if layers.is_empty() && background.is_none() {
            return Err(format!("frame {} has no supported layers", index + 1).into());
        }
        for l in &mut layers {
            if let Some(g) = l["group"].as_i64()
                && groups[&(g as usize)] == 1
            {
                l.as_object_mut().unwrap().remove("group");
            }
        }
        eprintln!(
            "Frame {}: {} layers from {} visited nodes. Skipped nodes/subtrees: {skipped}, omitted strokes: {strokes}, approximate effects/gradients: {effects}, mapped fonts: {fonts}, omitted layer names: {names}. Clipping, unsupported corners and links may be lost.",
            index + 1,
            layers.len(),
            visited
        );
        let mut frame = json!({"version":1,"width":root.width.round() as i32,"height":root.height.round() as i32,"background":background.as_deref().unwrap_or("#FFFFFF")});
        frame["layers"] = Value::Array(layers);
        frames.push(frame);
    }
    drop(graph);
    drop(images);
    let mut doc = match frames.len() {
        0 => return Err("no supported frame".into()),
        1 => frames.remove(0),
        _ => {
            let mut book = json!({"version":2,"active":0});
            book["frames"] = Value::Array(frames);
            book
        }
    };
    let cmd = if doc["version"] == 2 { "load" } else { "open" };
    let mut input = json!({});
    input[cmd] = doc;
    inkplane::Project::default().apply(&input.to_string())?;
    doc = input[cmd].take();
    if !assets.data.is_empty() {
        doc["assets"] = json!(assets.data)
    }
    Ok(doc)
}
fn main() -> Result<(), Box<dyn Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let (input, output, project, range) = match &args[..] {
        [i, o] => (i, o, None, None),
        [flag, r, i, o] if flag == "--frames" => {
            (i, o, None, Some(r.to_str().ok_or("invalid frame range")?))
        }
        [flag, i, p, o] if flag == "--append" => (i, o, Some(p), None),
        _ => {
            return Err(
                "inkplane-fig [--frames N-M] input.fig output.json | --append base.fig project.json new.fig"
                    .into(),
            );
        }
    };
    let mut data = Vec::new();
    const LIMIT: u64 = 16 * 1024 * 1024;
    File::open(input)?.take(LIMIT + 1).read_to_end(&mut data)?;
    if data.len() as u64 > LIMIT {
        return Err("file exceeds 16 MiB".into());
    }
    let bytes = if let Some(p) = project {
        let mut buf = vec![];
        File::open(p)?.take(4194305).read_to_end(&mut buf)?;
        if buf.len() > 4194304 {
            return Err("project exceeds 4 MiB".into());
        }
        export::append(&data, &buf)?
    } else {
        serde_json::to_vec(&convert(&data, range)?)?
    };
    File::create_new(output)?.write_all(&bytes)?;
    Ok(())
}
#[test]
fn rejects_invalid_archive() {
    assert!(convert(b"PK", None).is_err());
}
#[test]
fn rotated_gradient() {
    use model::{Color, Fill, GradientStop};
    let red = Color {
        r: 1.,
        g: 0.,
        b: 0.,
        a: 1.,
    };
    let blue = Color {
        r: 0.,
        b: 1.,
        ..red
    };
    let mut fill = Fill::solid(red);
    fill.fill_type = FillType::GradientLinear;
    fill.gradient_stops = vec![
        GradientStop {
            color: red,
            position: 0.,
        },
        GradientStop {
            color: blue,
            position: 1.,
        },
    ];
    let mut n = SceneNode::new(
        schema::Guid {
            session_id: 1,
            local_id: 2,
        },
        "rect",
        N::Rectangle,
    );
    n.fills.push(fill);
    n.rotation = 45.;
    n.node_type = N::Text;
    n.text_style = Some(model::TextStyle {
        text_align_horizontal: "CENTER".into(),
        ..Default::default()
    });
    for (effect_type, radius, visible) in [
        (model::EffectType::LayerBlur, 8.6, true),
        (model::EffectType::DropShadow, 80., true),
        (model::EffectType::LayerBlur, 50., false),
    ] {
        n.effects.push(model::Effect {
            effect_type,
            radius,
            visible,
            color: None,
            offset_x: 0.,
            offset_y: 0.,
            spread: 0.,
        });
    }
    let l = layer(&n, 1., 2., 1., &mut media::Assets::default(), &[]).unwrap();
    assert_eq!(l["style"]["gradient"], "#0000FF");
    assert_eq!(l["style"]["rotation"], 45);
    assert_eq!(l["style"]["blur"], 9);
    assert_eq!(l["style"]["alignText"], "center");
    assert_eq!(l["style"]["shadow"], 64);
}

#[test]
fn filled_shape_strokes_and_corners() {
    let rgb = model::Color {
        r: 1.,
        g: 0.,
        b: 0.,
        a: 1.,
    };
    let mut shape = SceneNode::new(
        schema::Guid {
            session_id: 1,
            local_id: 3,
        },
        "panel",
        N::Rectangle,
    );
    shape.width = 50.;
    shape.height = 40.;
    shape.corner_radii = model::CornerRadii {
        top_left: 8.,
        top_right: 8.,
        bottom_left: 8.,
        bottom_right: 8.,
    };
    shape.fills.push(model::Fill::solid(rgb));
    shape.strokes.push(model::Fill::solid(model::Color {
        b: 1.,
        a: 0.5,
        ..rgb
    }));
    shape.strokes[0].opacity = 0.74;
    shape.stroke_weight = 5.;
    let read = |s: &SceneNode| layer(s, 3., 4., 0.8, &mut media::Assets::default(), &[]).unwrap();
    assert_eq!(read(&shape)["name"], "panel");
    for bad in ["", " ", "x\ny", " 앞", &"x".repeat(81)] {
        shape.name = bad.to_owned();
        assert!(read(&shape).get("name").is_none());
    }
    shape.name = "Panel / FM".to_owned();
    for align in ["INSIDE", "CENTER", "OUTSIDE"] {
        shape.stroke_align = align.to_owned();
        let l = read(&shape);
        assert_eq!(l["style"]["radius"], 8);
        assert_eq!(l["style"]["opacity"], 80);
        assert_eq!(
            l["style"]["border"],
            json!({"color":"#FF00FF","width":5,"opacity":37,"align":align.to_ascii_lowercase()})
        );
        assert_eq!(l["stroke"], 0);
    }
    shape.corner_radii.top_left = 7.;
    assert!(read(&shape)["style"]["radius"].is_null());
    shape.node_type = N::Ellipse;
    for weight in [0., 1.5, 129., f32::NAN] {
        shape.stroke_weight = weight;
        assert!(read(&shape)["style"]["border"].is_null());
    }
    shape.stroke_weight = 1.;
    shape.stroke_align = "INSIDE".into();
    shape.stroke_weights = Some((1., 2., 1., 1.));
    assert!(read(&shape)["style"]["border"].is_null());
    shape.stroke_weights = None;
    shape.strokes[0].blend_mode = Some("MULTIPLY".into());
    assert!(read(&shape)["style"]["border"].is_null());
    shape.strokes[0].blend_mode = None;
    shape.strokes.push(model::Fill::solid(rgb));
    assert!(read(&shape)["style"]["border"].is_null());
    shape.strokes[1].visible = false;
    assert_eq!(read(&shape)["style"]["border"]["width"], 1);
    shape.fills[0].opacity = 0.6;
    assert!(read(&shape)["style"]["border"].is_null());
    shape.fills[0].opacity = 1.;
    shape.dash_pattern = vec![4., 3.];
    assert!(read(&shape)["style"]["border"].is_null());
    shape.fills.clear();
    assert!(outline(&shape).is_none());
    shape.dash_pattern.clear();
    assert!(outline(&shape).is_some());
}

#[test]
fn only_a_simple_opaque_frame_becomes_the_background() {
    let color = model::Color {
        r: 0.,
        g: 1.,
        b: 0.,
        a: 1.,
    };
    let mut frame = SceneNode::new(
        schema::Guid {
            session_id: 1,
            local_id: 2,
        },
        "art",
        N::Frame,
    );
    frame.fills.push(model::Fill::solid(color));
    assert_eq!(frame_background(&frame).as_deref(), Some("#00FF00"));
    frame.fills[0].opacity = 0.5;
    assert_eq!(frame_background(&frame), None);
    frame.fills[0].opacity = 1.;
    frame.fills[0].blend_mode = Some("SCREEN".into());
    assert_eq!(frame_background(&frame), None);
    frame.fills[0].blend_mode = None;
    frame.fills.push(model::Fill::solid(color));
    assert_eq!(frame_background(&frame), None);
    frame.fills[1].visible = false;
    assert!(frame_background(&frame).is_some());
    frame.corner_radii.top_left = 8.;
    assert_eq!(frame_background(&frame), None);
    frame.corner_radii.top_left = 0.;
    frame.strokes.push(model::Fill::solid(color));
    assert_eq!(frame_background(&frame), None);
    frame.strokes.clear();
    frame.node_type = N::Component;
    assert_eq!(frame_background(&frame), None);
}

#[test]
fn editable_inner_shadow() {
    let mut n = SceneNode::new(
        schema::Guid {
            session_id: 1,
            local_id: 4,
        },
        "Card",
        N::Rectangle,
    );
    let color = model::Color {
        r: 1.,
        g: 0.,
        b: 0.,
        a: 0.4,
    };
    n.fills
        .push(model::Fill::solid(model::Color { a: 1., ..color }));
    let effect = model::Effect {
        effect_type: model::EffectType::InnerShadow,
        color: Some(color),
        offset_x: -2.2,
        offset_y: 4.,
        radius: 6.6,
        spread: 1.,
        visible: true,
    };
    let read = |node: &SceneNode| {
        layer(node, 0., 0., 1., &mut media::Assets::default(), &[]).unwrap()["style"]["innerShadow"]
            .clone()
    };
    n.effects = vec![
        effect.clone(),
        model::Effect {
            visible: false,
            ..effect.clone()
        },
    ];
    assert_eq!(
        read(&n),
        json!({"color":"#FF0000","opacity":40,"x":-2,"y":4,"blur":7,"spread":1})
    );
    n.effects[1].visible = true;
    assert!(read(&n).is_null());
    n.effects = vec![effect];
    n.effects[0].spread = -1.;
    assert!(read(&n).is_null());
    n.effects[0].spread = 0.;
    n.effects[0].offset_x = f32::NAN;
    assert!(read(&n).is_null());
    n.effects[0].offset_x = 0.;
    n.node_type = N::Text;
    assert!(read(&n).is_null());
}
