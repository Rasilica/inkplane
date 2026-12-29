use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::collections::BTreeMap;
pub fn polygon(d: &str, w: f32, h: f32) -> Option<Value> {
    let mut tokens = d.split_ascii_whitespace();
    let mut points = vec![];
    if tokens.next()? != "M" || w <= 0. || h <= 0. {
        return None;
    }
    loop {
        let mut coord = |size: f32| {
            let n = (tokens.next()?.parse::<f32>().ok()? * 10000. / size).round();
            (n.abs() <= 40000.).then_some(n as i32)
        };
        points.push([coord(w)?, coord(h)?, 0, 0]);
        if points.len() > 32 {
            return None;
        }
        match tokens.next()? {
            "L" => (),
            "Z" if tokens.next().is_none() && points.len() >= 3 => return Some(json!(points)),
            _ => return None,
        }
    }
}
#[derive(Default)]
pub struct Assets {
    ids: BTreeMap<String, usize>,
    bytes: usize,
    pub data: BTreeMap<usize, String>,
}
impl Assets {
    pub fn image(&mut self, hash: &str, images: &[(String, Vec<u8>)]) -> Option<Value> {
        let id = if let Some(id) = self.ids.get(hash) {
            *id
        } else {
            let bytes = &images.iter().find(|(name, _)| name == hash)?.1;
            let kind = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                "png"
            } else if bytes.starts_with(&[255, 216, 255]) {
                "jpeg"
            } else {
                return None;
            };
            let id = self.data.len() + 1;
            if id > 1000 || self.bytes + bytes.len().div_ceil(3) * 4 + 24 > 16000000 {
                return None;
            }
            let uri = format!("data:image/{kind};base64,{}", STANDARD.encode(bytes));
            self.bytes += uri.len();
            self.ids.insert(hash.to_owned(), id);
            self.data.insert(id, uri);
            id
        };
        Some(json!({"id":id,"zoom":100,"fx":50,"fy":50}))
    }
}
#[test]
fn shapes_and_assets() {
    assert_eq!(
        polygon("M 0 0 L 5 10 L 10 0 Z", 10., 10.).unwrap()[1],
        json!([5000, 10000, 0, 0])
    );
    assert!(polygon("M 0 0 C 1 2 Z", 10., 10.).is_none());
    let mut a = Assets::default();
    let src = [("hash".to_string(), b"\x89PNG\r\n\x1a\n".to_vec())];
    assert!(a.image("absent", &src).is_none());
    assert_eq!(a.image("hash", &src).unwrap()["id"], 1);
    assert_eq!(a.image("hash", &src).unwrap()["id"], 1);
    assert_eq!(a.data.len(), 1)
}
