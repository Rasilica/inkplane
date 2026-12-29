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
fn layer(
    n: &SceneNode,
    x: f32,
    y: f32,
    alpha: f32,
    assets: &mut media::Assets,
    images: &[(String, Vec<u8>)],
) -> Option<Value> {
    let fill = n.fills.iter().rev().find(|f| f.visible)?;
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
        solid(n)?
    };
    let font = n.text_style.as_ref();
    let size = font.map(|f| f.font_size.round() as i32);
    let mut l = json!({"kind":kind,"x":x.round() as i32,"y":y.round() as i32,
 "w":(n.width.round() as i32).max(1),"h":(n.height.round() as i32).max(1),
 "color":color,"text":n.text.as_deref().unwrap_or_default(),
 "bold":font.is_some_and(|f|f.font_weight>=600),"stroke":0,
 "style":{"opacity":(100.*alpha*a).round() as i32,"fontSize":size}});
    if let Some(text) = font {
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
fn convert(data: &[u8]) -> Result<Value, Box<dyn Error>> {
    let file = figfile::parse_fig(data)?;
    if file.product != figfile::Product::Design {
        return Err("expected Figma Design".into());
    }
    let graph = model::build_scene_graph(&file)?;
    let mut assets = media::Assets::default();
    let mut frames = vec![];
    for root in graph
        .visible_pages()
        .flat_map(|p| graph.children(p.id))
        .filter(|n| n.visible && !n.internal_only && matches!(n.node_type, N::Frame | N::Component))
        .take(8)
    {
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
            let group = group
                .or_else(|| matches!(n.node_type, N::Component | N::Instance).then_some(visited));
            if let Some(mut l) = layer(n, x, y, alpha, &mut assets, &file.images) {
                l["style"]["rotation"] = json!(rotation.round() as i32);
                if let Some(g) = group {
                    l["group"] = json!(g);
                    *groups.entry(g).or_insert(0) += 1;
                }
                layers.push(l)
            }
            let start = stack.len();
            stack.extend(
                graph
                    .children(n.id)
                    .map(|child| (child, origin.0, origin.1, rotation, alpha, group)),
            );
            stack[start..].reverse();
        }
        if layers.is_empty() {
            continue;
        }
        for l in &mut layers {
            if let Some(g) = l["group"].as_i64()
                && groups[&(g as i32)] == 1
            {
                l.as_object_mut().unwrap().remove("group");
            }
        }
        eprintln!(
            "{} layers from {} visited nodes (simplified).",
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
    let (input, output, project) = match &args[..] {
        [i, o] => (i, o, None),
        [flag, i, p, o] if flag == "--append" => (i, o, Some(p)),
        _ => {
            return Err(
                "inkplane-fig input.fig output.json | --append base.fig project.json new.fig"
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
        serde_json::to_vec(&convert(&data)?)?
    };
    File::create_new(output)?.write_all(&bytes)?;
    Ok(())
}
#[test]
fn rejects_invalid_archive() {
    assert!(convert(b"PK").is_err());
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
