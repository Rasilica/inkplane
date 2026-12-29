use base64::{Engine, engine::general_purpose::STANDARD};
use kiwi::Value as K;
use schema::{Field as F, object};
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::{collections::BTreeMap, error::Error};

pub fn embed(
    doc: &Value,
    assets: &Value,
    images: &mut Vec<(String, Vec<u8>)>,
) -> Result<BTreeMap<u64, Vec<u8>>, Box<dyn Error>> {
    let mut hashes = BTreeMap::new();
    for l in doc["layers"].as_array().unwrap() {
        if l["kind"] != "image" {
            continue;
        }
        let crop = &l["image"];
        if crop["zoom"] != 100
            || crop["fx"] != 50
            || crop["fy"] != 50
            || !l["style"]["gradient"].is_null()
        {
            return Err("only centered images without zoom or gradients".into());
        }
        let id = crop["id"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or("invalid image ID")?;
        if hashes.contains_key(&id) {
            continue;
        }
        let (mime, data) = assets[id.to_string()]
            .as_str()
            .and_then(|s| s.split_once(','))
            .ok_or("missing image")?;
        let bytes = STANDARD.decode(data)?;
        let valid = match mime {
            "data:image/png;base64" => {
                bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.ends_with(b"IEND\xaeB\x60\x82")
            }
            "data:image/jpeg;base64" => {
                bytes.starts_with(&[255, 216, 255]) && bytes.ends_with(&[255, 217])
            }
            _ => false,
        };
        if !valid || hashes.len() >= 1000 {
            return Err("invalid or excessive image assets".into());
        }
        let hash = Sha1::digest(&bytes);
        let name = format!("{hash:x}");
        if let Some((_, old)) = images.iter().find(|(key, _)| key == &name) {
            if *old != bytes {
                return Err("conflicting image".into());
            }
        } else {
            images.push((name, bytes));
        }
        hashes.insert(id, hash.to_vec());
    }
    Ok(hashes)
}

pub fn bitmap(hash: &[u8]) -> K {
    K::Array(vec![object([
        (F::Type, K::from(schema::PaintType::Image)),
        (F::Visible, K::Bool(true)),
        (F::Opacity, K::Float(1.)),
        (F::ImageScaleMode, K::from(schema::ImageScaleMode::Fill)),
        (F::Image, object([(F::Hash, K::Bytes(hash.to_vec()))])),
    ])])
}

pub fn polygon(
    g: &mut model::author::Graft,
    l: &Value,
    (w, h): (f32, f32),
) -> Result<kiwi::Fields, Box<dyn Error>> {
    use std::fmt::Write;
    let points = l["points"].as_array().ok_or("missing points")?;
    if l["open"] == true || l["stroke"] != 0 || !l["boolean"].is_null() || points.len() < 3 {
        return Err("expected a closed solid polygon".into());
    }
    let mut d = String::new();
    for (i, p) in points.iter().enumerate() {
        if p[2] != 0 || p[3] != 0 {
            return Err("curves unsupported".into());
        }
        write!(
            d,
            "{} {} {} ",
            if i == 0 { "M" } else { "L" },
            p[0].as_f64().unwrap() * w as f64 / 10000.,
            p[1].as_f64().unwrap() * h as f64 / 10000.
        )?;
    }
    d.push('Z');
    let path = model::path::Path::parse(&d)?;
    let network = g.add_blob(path.network_blob(true))?;
    let commands = g.add_blob(path.commands_blob())?;
    Ok(schema::fields([
        (
            F::VectorData,
            object([
                (F::VectorNetworkBlob, K::Uint(network)),
                (
                    F::NormalizedSize,
                    object([(F::X, K::Float(w)), (F::Y, K::Float(h))]),
                ),
            ]),
        ),
        (
            F::FillGeometry,
            K::Array(vec![object([
                (F::CommandsBlob, K::Uint(commands)),
                (F::WindingRule, K::from(schema::WindingRule::Nonzero)),
            ])]),
        ),
    ]))
}
