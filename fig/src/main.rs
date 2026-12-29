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
fn outline(n: &SceneNode) -> Option<&model::Fill> {
    let mut strokes = n.visible_strokes();
    let stroke = strokes.next()?;
    (matches!(n.node_type, N::Rectangle | N::RoundedRectangle | N::Ellipse)
        && !n.fills.iter().any(|f| f.visible)
        && strokes.next().is_none()
        && n.stroke_align == "INSIDE"
        && (1.0..=128.).contains(&n.stroke_weight)
        && stroke.fill_type == FillType::Solid)
        .then_some(stroke)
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

fn convert(data: &[u8], range: Option<&str>) -> Result<Value, Box<dyn Error>> {
    let file = figfile::parse_fig(data)?;
    if file.product != figfile::Product::Design {
        return Err("expected Figma Design".into());
    }
    let graph = model::build_scene_graph(&file)?;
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
        let mut skipped = 0;
        let mut strokes = 0;
        let mut effects = 0;
        let mut fonts = 0;
        let mut groups = std::collections::BTreeMap::new();
        let mut stack = vec![(root, 0., 0., 0_f32, 1., None)];
        let mut layers = vec![];
        let mut visited = 0;
        while let Some((n, px, py, angle, a, group)) = stack.pop() {
            visited += 1;
            if visited > 20000 {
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
            if let Some(mut l) = layer(n, x, y, alpha, &mut assets, &file.images) {
                l["style"]["rotation"] = json!(rotation.round() as i32);
                if let Some(g) = group {
                    l["group"] = json!(g);
                    *groups.entry(g).or_insert(0) += 1;
                }
                layers.push(l)
            } else if n.fills.iter().any(|f| f.visible) {
                skipped += 1;
            }
            strokes += usize::from(n.visible_strokes().next().is_some() && outline(n).is_none());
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
        if layers.is_empty() {
            return Err(format!("frame {} has no supported layers", index + 1).into());
        }
        for l in &mut layers {
            if let Some(g) = l["group"].as_i64()
                && groups[&(g as i32)] == 1
            {
                l.as_object_mut().unwrap().remove("group");
            }
        }
        eprintln!(
            "Frame {}: {} layers from {} visited nodes. Skipped nodes/subtrees: {skipped}, omitted strokes: {strokes}, approximate effects/gradients: {effects}, mapped fonts: {fonts}. Clipping, corners and links may be lost.",
            index + 1,
            layers.len(),
            visited
        );
        frames.push(json!({"version":1,"width":root.width.round() as i32,"height":root.height.round() as i32,"background":"#FFFFFF","layers":layers}));
    }
    let mut doc = match frames.len() {
        0 => return Err("no supported frame".into()),
        1 => frames.remove(0),
        _ => json!({"version":2,"active":0,"frames":frames}),
    };
    let cmd = if doc["version"] == 2 { "load" } else { "open" };
    inkplane::Project::default().apply(&json!({(cmd):doc}).to_string())?;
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
