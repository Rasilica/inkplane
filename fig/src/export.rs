use kiwi::Value as K;
use model::author::{Graft, ShapeKind};
use schema::{Field as F, PaintType, object};
use serde_json::Value;
use std::error::Error;
fn paint(hex: &str) -> K {
    let rgb = u32::from_str_radix(&hex[1..], 16).unwrap();
    let channel = |shift: u32| K::Float(((rgb >> shift) & 255) as f32 / 255.);
    K::Array(vec![object([
        (F::Type, K::from(PaintType::Solid)),
        (F::Visible, K::Bool(true)),
        (F::Opacity, K::Float(1.)),
        (
            F::Color,
            object([
                (F::R, channel(16)),
                (F::G, channel(8)),
                (F::B, channel(0)),
                (F::A, K::Float(1.)),
            ]),
        ),
    ])])
}
pub fn append(data: &[u8], project: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    let doc: Value = serde_json::from_slice(project)?;
    let mut editor = inkplane::Editor::default();
    editor.apply(&serde_json::json!({"open":doc}).to_string())?;
    let doc = serde_json::to_value(editor.document())?;
    let mut file = figfile::parse_fig(data)?;
    if file.product != figfile::Product::Design {
        return Err("expected design".into());
    }
    let mut g = Graft::resume(&mut file)?;
    let page = g.add_page("Inkplane")?;
    let num = |v: &Value| v.as_f64().unwrap() as f32;
    let frame = g.add_frame(page, "Inkplane", (num(&doc["width"]), num(&doc["height"])))?;
    g.set_fields(
        frame,
        vec![(F::FillPaints, paint(doc["background"].as_str().unwrap()))],
    )?;
    for l in doc["layers"].as_array().unwrap() {
        let kind = match l["kind"].as_str() {
            Some("rect") => ShapeKind::Rectangle,
            Some("ellipse") => ShapeKind::Ellipse,
            _ => return Err("only plain rectangles and ellipses supported".into()),
        };
        if l["stroke"] != 0 || l["hidden"] == true || !l["style"].is_null() {
            return Err("unsupported style or visibility".into());
        }
        g.add_shape_at(
            frame,
            kind,
            "Inkplane",
            (num(&l["w"]), num(&l["h"])),
            (num(&l["x"]), num(&l["y"])),
            vec![(F::FillPaints, paint(l["color"].as_str().unwrap()))],
        )?;
    }
    let out = figfile::write_fig(&file)?;
    let graph = model::build_scene_graph(&figfile::parse_fig(&out)?)?;
    if graph.children(frame).count() != doc["layers"].as_array().unwrap().len() {
        return Err("incomplete export".into());
    }
    for (n, l) in graph.children(frame).zip(doc["layers"].as_array().unwrap()) {
        let kind = match n.node_type {
            model::NodeType::Ellipse => "ellipse",
            model::NodeType::Rectangle | model::NodeType::RoundedRectangle => "rect",
            _ => return Err("wrong shape".into()),
        };
        if l["kind"] != kind
            || (n.x, n.y, n.width, n.height)
                != (num(&l["x"]), num(&l["y"]), num(&l["w"]), num(&l["h"]))
            || super::solid(n).map(|(c, _)| c)
                != Some(l["color"].as_str().unwrap().to_ascii_uppercase())
        {
            return Err("shape mismatch".into());
        }
    }
    Ok(out)
}
