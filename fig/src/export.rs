use kiwi::Value as K;
use model::author::{Graft, ShapeKind};
use schema::{Field as F, PaintType, object};
use serde_json::Value;
use std::error::Error;
fn color(hex: &str) -> K {
    let rgb = u32::from_str_radix(&hex[1..], 16).unwrap();
    let channel = |shift: u32| K::Float(((rgb >> shift) & 255) as f32 / 255.);
    object([
        (F::R, channel(16)),
        (F::G, channel(8)),
        (F::B, channel(0)),
        (F::A, K::Float(1.)),
    ])
}

fn solid(hex: &str, opacity: f32) -> K {
    object([
        (F::Type, K::from(PaintType::Solid)),
        (F::Visible, K::Bool(true)),
        (F::Opacity, K::Float(opacity)),
        (F::Color, color(hex)),
    ])
}

fn paint(hex: &str, end: Option<&str>) -> K {
    let fill = if let Some(end) = end {
        let stop =
            |hex, position| object([(F::Color, color(hex)), (F::Position, K::Float(position))]);
        object([
            (F::Type, K::from(PaintType::GradientLinear)),
            (F::Visible, K::Bool(true)),
            (F::Opacity, K::Float(1.)),
            (F::Stops, K::Array(vec![stop(hex, 0.), stop(end, 1.)])),
            (
                F::Transform,
                object([
                    (F::M00, K::Float(0.5)),
                    (F::M01, K::Float(0.5)),
                    (F::M02, K::Float(0.)),
                    (F::M10, K::Float(-0.5)),
                    (F::M11, K::Float(0.5)),
                    (F::M12, K::Float(0.5)),
                ]),
            ),
        ])
    } else {
        solid(hex, 1.)
    };
    K::Array(vec![fill])
}

fn inner_shadow(shadow: &Value) -> K {
    let num = |key: &str| shadow[key].as_f64().unwrap() as f32;
    let mut tint = color(shadow["color"].as_str().unwrap());
    schema::WireMut::set(&mut tint, F::A, K::Float(num("opacity") / 100.));
    object([
        (F::Type, K::from(schema::EffectType::InnerShadow)),
        (F::Visible, K::Bool(true)),
        (F::BlendMode, K::from(schema::BlendMode::Normal)),
        (F::Color, tint),
        (
            F::Offset,
            object([(F::X, K::Float(num("x"))), (F::Y, K::Float(num("y")))]),
        ),
        (F::Radius, K::Float(num("blur"))),
        (F::Spread, K::Float(num("spread"))),
    ])
}

fn text_fields(l: &Value) -> kiwi::Fields {
    use schema::{LineType, TextAlignHorizontal as Align};
    let text = l["text"].as_str().unwrap();
    let lines = text
        .split('\n')
        .map(|_| {
            object([
                (F::LineType, K::from(LineType::Plain)),
                (F::LineStyleId, K::Int(0)),
            ])
        })
        .collect();
    let align = match l["style"]["alignText"].as_str() {
        Some("right") => Align::Right,
        Some("center") => Align::Center,
        _ => Align::Left,
    };
    let weight = if l["bold"] == true { "Bold" } else { "Regular" };
    let (family, postscript) = match l["style"]["font"].as_str().unwrap_or("") {
        "serif" => (
            "Times New Roman",
            if weight == "Bold" {
                "TimesNewRomanPS-BoldMT"
            } else {
                "TimesNewRomanPSMT"
            },
        ),
        "monospace" => (
            "Courier New",
            if weight == "Bold" {
                "CourierNewPS-BoldMT"
            } else {
                "CourierNewPSMT"
            },
        ),
        "sans-serif" => (
            "Arial",
            if weight == "Bold" {
                "Arial-BoldMT"
            } else {
                "ArialMT"
            },
        ),
        _ => (
            "Inter",
            if weight == "Bold" {
                "Inter-Bold"
            } else {
                "Inter-Regular"
            },
        ),
    };
    schema::fields([
        (
            F::TextData,
            object([
                (F::Characters, K::Str(text.into())),
                (F::Lines, K::Array(lines)),
            ]),
        ),
        (
            F::FontName,
            object([
                (F::Family, K::Str(family.into())),
                (F::Style, K::Str(weight.into())),
                (F::Postscript, K::Str(postscript.into())),
            ]),
        ),
        (
            F::FontSize,
            K::Float(
                l["style"]["fontSize"]
                    .as_u64()
                    .unwrap_or_else(|| l["h"].as_u64().unwrap()) as f32,
            ),
        ),
        // Figma stacks lines at the same baseline if this field is absent.
        (
            F::LineHeight,
            object([
                (F::Units, K::from(schema::NumberUnits::Raw)),
                (
                    F::Value,
                    K::Float(l["style"]["leading"].as_u64().unwrap_or(120) as f32 / 100.),
                ),
            ]),
        ),
        (
            F::LetterSpacing,
            object([
                (F::Units, K::from(schema::NumberUnits::Pixels)),
                (
                    F::Value,
                    K::Float(l["style"]["tracking"].as_i64().unwrap_or(0) as f32),
                ),
            ]),
        ),
        (F::TextAlignHorizontal, K::from(align)),
    ])
}

// Called only after Editor validation and normalization.
fn opacity(style: &Value) -> Result<u8, &'static str> {
    if let Some(fields) = style.as_object() {
        for (key, value) in fields {
            let supported = match key.as_str() {
                "opacity" | "alignText" | "fontSize" => true,
                "gradient" => value.is_null() || value.is_string(),
                "shadow" | "blur" => value == 0,
                "flipX" | "flipY" => value == false,
                "mask" => value == "",
                "font" => value != "system-ui",
                "rotation" | "leading" | "tracking" | "radius" | "innerShadow" => true,
                // Inkplane composites the fill and border separately, so layer alpha can differ.
                "border" => value.is_null() || style["opacity"].as_u64().unwrap_or(100) == 100,
                _ => false,
            };
            if !supported {
                return Err("unsupported style");
            }
        }
    }
    Ok(style["opacity"].as_u64().unwrap_or(100) as u8)
}

#[test]
fn shape_opacity() {
    use serde_json::json;
    assert_eq!(opacity(&Value::Null), Ok(100));
    for percent in [0, 37, 100] {
        assert_eq!(
            opacity(&json!({"opacity":percent,"rotation":0})),
            Ok(percent)
        );
    }
    assert!(opacity(&json!({"opacity":37,"blur":1})).is_err());
    assert_eq!(opacity(&json!({"gradient":"#ffffff"})), Ok(100));
    assert!(opacity(&json!({"blend":"multiply"})).is_err());
    let border = json!({"color":"#112233","width":5,"opacity":37,"align":"center"});
    assert_eq!(opacity(&json!({"border":border,"radius":8})), Ok(100));
    assert!(opacity(&json!({"border":border,"opacity":40})).is_err());
    assert!(opacity(&json!({"border":border,"glass":{}})).is_err());
    assert!(
        opacity(&json!({"gradient":{"kind":"linear","angle":0,"end":"#112233","stops":[]}}))
            .is_err()
    );
}

#[test]
fn multiline_and_gradient() {
    use schema::Wire;
    let text = K::Object(text_fields(
        &serde_json::json!({"text":"한글\nTest","h":24,"style":{"alignText":"right"}}),
    ));
    let data = text.field(F::TextData).unwrap();
    assert_eq!(data.str(F::Characters), Some("한글\nTest"));
    assert_eq!(data.array(F::Lines).len(), 2);
    assert_eq!(text.str(F::TextAlignHorizontal), Some("RIGHT"));
    let height = text
        .field(F::LineHeight)
        .expect("missing Figma line height");
    assert_eq!(height.str(F::Units), Some("RAW"));
    assert_eq!(height.f32(F::Value), Some(1.2));
    let K::Array(fill) = paint("#000000", Some("#ffffff")) else {
        panic!()
    };
    let stops = fill[0].array(F::Stops);
    assert_eq!(stops.len(), 2);
    assert_eq!(stops[1].f32(F::Position), Some(1.));
}

fn active_frame(doc: Value) -> Result<Value, Box<dyn Error>> {
    let mut project = inkplane::Project::default();
    let key = if doc["version"] == 2 { "load" } else { "open" };
    project.apply(&serde_json::json!({(key):doc}).to_string())?;
    let mut frame = serde_json::to_value(project.current().document())?;
    let mut mapped = false;
    for layer in frame["layers"].as_array_mut().unwrap() {
        if layer["style"]["font"] == "system-ui" {
            layer["style"]["font"] = Value::String(String::new());
            mapped = true;
        }
    }
    if mapped {
        eprintln!("Mapped system-ui to Inter; verify text widths in Figma.")
    }
    Ok(frame)
}

pub fn append(data: &[u8], project: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut doc: Value = serde_json::from_slice(project)?;
    let assets = doc
        .as_object_mut()
        .ok_or("invalid document")?
        .remove("assets")
        .unwrap_or_default();
    let doc = active_frame(doc)?;
    let mut file = figfile::parse_fig(data)?;
    if file.product != figfile::Product::Design {
        return Err("expected design".into());
    }
    let hashes = super::assets::embed(&doc, &assets, &mut file.images)?;
    let mut g = Graft::resume(&mut file)?;
    let page = g.add_page("Inkplane")?;
    let num = |v: &Value| v.as_f64().unwrap() as f32;
    let frame = g.add_frame(page, "Inkplane", (num(&doc["width"]), num(&doc["height"])))?;
    g.set_fields(
        frame,
        vec![(
            F::FillPaints,
            paint(doc["background"].as_str().unwrap(), None),
        )],
    )?;
    let layers = doc["layers"].as_array().unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for run in layers.chunk_by(|a, b| a["group"] == b["group"]) {
        let (parent, ox, oy) = if let Some(group) = run[0]["group"].as_u64() {
            if !seen.insert(group) {
                return Err("group members must be adjacent to preserve layer order".into());
            }
            let bounds = |key: &str, extent: &str| {
                let start = run
                    .iter()
                    .map(|l| num(&l[key]))
                    .fold(f32::INFINITY, f32::min);
                let end = run
                    .iter()
                    .map(|l| num(&l[key]) + num(&l[extent]))
                    .fold(f32::NEG_INFINITY, f32::max);
                (start, end - start)
            };
            let (x, w) = bounds("x", "w");
            let (y, h) = bounds("y", "h");
            let id = g.add_frame_at(frame, "Group", (w, h), (x, y))?;
            g.set_fields(
                id,
                vec![
                    (F::ResizeToFit, K::Bool(true)),
                    (F::FillPaints, K::Array(vec![])),
                ],
            )?;
            (id, x, y)
        } else {
            (frame, 0., 0.)
        };
        for l in run {
            if l["hidden"] == true || (l["stroke"] != 0 && !l["style"]["gradient"].is_null()) {
                return Err("unsupported gradient stroke or hidden layer".into());
            }
            let size = (num(&l["w"]), num(&l["h"]));
            let at = (num(&l["x"]) - ox, num(&l["y"]) - oy);
            let style = &l["style"];
            let mut extra = vec![
                (
                    F::FillPaints,
                    paint(l["color"].as_str().unwrap(), style["gradient"].as_str()),
                ),
                (F::Opacity, K::Float(f32::from(opacity(style)?) / 100.)),
            ];
            if l["stroke"] != 0 {
                extra[0].0 = F::StrokePaints;
                extra.push((F::FillPaints, K::Array(vec![])));
                extra.push((F::StrokeWeight, K::Float(num(&l["stroke"]))));
            }
            if let Some(radius) = style["radius"].as_u64() {
                extra.push((F::CornerRadius, K::Float(radius as f32)));
            }
            let border = &style["border"];
            if border.is_object() {
                use schema::StrokeAlign;
                let align = match border["align"].as_str() {
                    Some("inside") => StrokeAlign::Inside,
                    Some("center") => StrokeAlign::Center,
                    Some("outside") => StrokeAlign::Outside,
                    _ => return Err("unsupported border alignment".into()),
                };
                let hex = border["color"].as_str().ok_or("missing border color")?;
                let stroke = solid(hex, num(&border["opacity"]) / 100.);
                extra.extend([
                    (F::StrokePaints, K::Array(vec![stroke])),
                    (F::StrokeWeight, K::Float(num(&border["width"]))),
                    (F::StrokeAlign, K::from(align)),
                ]);
            }
            let shadow = &style["innerShadow"];
            if shadow.is_object() {
                extra.push((F::Effects, K::Array(vec![inner_shadow(shadow)])));
            }
            let name = l["name"].as_str().unwrap_or_default();
            let id = match l["kind"].as_str() {
                Some("image") => {
                    extra[0].1 =
                        super::assets::bitmap(&hashes[&l["image"]["id"].as_u64().unwrap()]);
                    g.add_shape_at(parent, ShapeKind::Rectangle, name, size, at, extra)?
                }
                Some("path") => {
                    let fields = super::assets::polygon(&mut g, l, size)?;
                    let id = g.add_vector_at(parent, name, size, at, fields)?;
                    g.set_fields(id, extra)?;
                    id
                }
                Some("text") => {
                    if style["fontSize"].is_null() && size.1 > 1024. {
                        return Err("set a font size up to 1024".into());
                    }
                    let id = g.add_text_at(parent, name, size, at, text_fields(l))?;
                    g.set_fields(id, extra)?;
                    id
                }
                Some(kind @ ("rect" | "ellipse")) => {
                    let shape = if kind == "rect" {
                        ShapeKind::Rectangle
                    } else {
                        ShapeKind::Ellipse
                    };
                    g.add_shape_at(parent, shape, name, size, at, extra)?
                }
                _ => return Err("unsupported layer type".into()),
            };
            let degrees = style["rotation"].as_i64().unwrap_or(0);
            if degrees != 0 {
                let (sin, cos) = (degrees as f32).to_radians().sin_cos();
                let (w, h) = (size.0 / 2., size.1 / 2.);
                let transform = object([
                    (F::M00, K::Float(cos)),
                    (F::M01, K::Float(-sin)),
                    (F::M02, K::Float(at.0 + w * (1. - cos) + sin * h)),
                    (F::M10, K::Float(sin)),
                    (F::M11, K::Float(cos)),
                    (F::M12, K::Float(at.1 + h * (1. - cos) - sin * w)),
                ]);
                g.set_fields(id, vec![(F::Transform, transform)])?;
            }
        }
    }
    let out = figfile::write_fig(&file)?;
    if out.len() > 16 * 1024 * 1024 {
        return Err("result exceeds 16 MiB".into());
    }
    let parsed = figfile::parse_fig(&out)?;
    let graph = model::build_scene_graph(&parsed)?;
    let mut decoded = super::media::Assets::default();
    let mut nodes = Vec::with_capacity(layers.len());
    for n in graph.children(frame) {
        if n.node_type == model::NodeType::Group {
            nodes.extend(graph.children(n.id).map(|child| (child, n.x, n.y, true)));
        } else {
            nodes.push((n, 0., 0., false));
        }
    }
    if nodes.len() != layers.len() {
        return Err("incomplete export".into());
    }
    for ((n, ox, oy, grouped), l) in nodes.into_iter().zip(layers) {
        if grouped != l["group"].is_number() {
            return Err("group mismatch".into());
        }
        let read = super::layer(n, n.x, n.y, n.opacity, &mut decoded, &parsed.images)
            .ok_or("missing layer")?;
        let end = l["style"]["gradient"].as_str().map(str::to_ascii_uppercase);
        let mut border = l["style"]["border"].clone();
        if let Some(hex) = border["color"].as_str().map(str::to_ascii_uppercase) {
            border["color"] = hex.into();
        }
        let mut shadow = l["style"]["innerShadow"].clone();
        if let Some(hex) = shadow["color"].as_str().map(str::to_ascii_uppercase) {
            shadow["color"] = hex.into();
        }
        if read["style"]["opacity"] != opacity(&l["style"])?
            || read["style"]["innerShadow"] != shadow
            || read["style"]["border"] != border
            || read["style"]["radius"] != l["style"]["radius"]
            || read["kind"] != l["kind"]
            || read["name"] != l["name"]
            || read["style"]["gradient"].as_str() != end.as_deref()
            || (l["kind"] == "text"
                && (read["text"] != l["text"]
                    || read["bold"] != l["bold"]
                    || read["style"]["leading"] != l["style"]["leading"].as_u64().unwrap_or(120)
                    || read["style"]["tracking"] != l["style"]["tracking"].as_i64().unwrap_or(0)
                    || read["style"]["font"] != l["style"]["font"].as_str().unwrap_or("")
                    || read["style"]["fontSize"].as_u64()
                        != l["style"]["fontSize"].as_u64().or(l["h"].as_u64())
                    || read["style"]["alignText"].as_str().unwrap_or("left")
                        != l["style"]["alignText"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .unwrap_or("left")))
            || read["stroke"] != l["stroke"]
            || (n.rotation.round() as i64 - l["style"]["rotation"].as_i64().unwrap_or(0)) % 360 != 0
            || ((n.x + ox).round(), (n.y + oy).round(), n.width, n.height)
                != (num(&l["x"]), num(&l["y"]), num(&l["w"]), num(&l["h"]))
            || (l["kind"] == "path" && read["points"] != l["points"])
            || (l["kind"] == "image"
                && decoded.data[&(read["image"]["id"].as_u64().unwrap() as usize)]
                    != assets[l["image"]["id"].to_string()])
            || (l["kind"] != "image"
                && read["color"] != l["color"].as_str().unwrap().to_ascii_uppercase())
        {
            return Err("shape mismatch".into());
        }
    }
    Ok(out)
}

#[test]
fn active_design_frame_only() {
    let f = serde_json::json!({"version":1,"width":300,"height":200,"background":"#ffffff","layers":[]});
    let mut selected = f.clone();
    selected["layers"] = serde_json::json!([{"kind":"text","x":12,"y":12,"w":100,"h":18,"text":"Title","style":{"font":"system-ui"},"color":"#112233"}]);
    let mut book = serde_json::json!({"version":2,"active":1,"frames":[f,selected]});
    let doc = active_frame(book.clone()).unwrap();
    assert_eq!(doc["layers"][0]["text"], "Title");
    assert_eq!(doc["layers"][0]["style"]["font"], "");
    book["active"] = serde_json::json!(2);
    assert!(active_frame(book).is_err());
}
