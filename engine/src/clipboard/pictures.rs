//! A clipboard can carry a picture in the canvas. A saved document keeps it in images/ instead.

use super::{PICTURES, between};
use crate::{
    blobs::Blobs,
    doc::Result,
    fields::read_hash,
    fig::Origin,
    kiwi::{Fields, Value},
    node::Text,
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use rustc_hash::FxHashMap;
use sha1::{Digest, Sha1};
use std::sync::Arc;

/// Paints can be nested in text runs, styles, and component overrides.
fn visit(record: &mut Fields, image: &mut impl FnMut(&mut Fields, bool)) {
    fn nested(value: &mut Value, image: &mut impl FnMut(&mut Fields, bool)) {
        match value {
            Value::Object(fields) => visit(fields, image),
            Value::Array(list) => list.iter_mut().for_each(|v| nested(v, image)),
            _ => {}
        }
    }
    for (key, value) in record.iter_mut() {
        match (key, value) {
            ("image" | "imageThumbnail" | "animatedImage", Value::Object(fields)) => image(fields, key == "image"),
            (_, other) => nested(other, image),
        }
    }
}

pub(super) struct Sending<'a> {
    origin: &'a Origin,
    room: usize,
    indices: FxHashMap<Text, Option<u32>>,
}

impl<'a> Sending<'a> {
    pub fn new(origin: &'a Origin) -> Option<Self> {
        origin.schema.field("Image", "dataBlob").ok()?;
        Some(Self { origin, room: PICTURES, indices: FxHashMap::default() })
    }

    pub fn attach(&mut self, record: &mut Fields, blobs: &mut Blobs) {
        visit(record, &mut |image, _| {
            let Some(hash) = image.get("hash").and_then(read_hash) else { return };
            let index = self.indices.entry(hash).or_insert_with_key(|hash| {
                let bytes = self.origin.image(hash).filter(|b| b.len() <= self.room)?;
                self.room -= bytes.len();
                Some(blobs.put(&bytes))
            });
            if let Some(at) = *index {
                image.insert("dataBlob", Value::Uint(at));
            }
        });
    }
}

#[derive(Default)]
pub(super) struct Receiving {
    /// Only pictures used by the layers that are actually pasted.
    wanted: FxHashMap<Text, (Option<u32>, bool)>,
    unnamed: FxHashMap<u32, Value>,
    missing: bool,
}

impl Receiving {
    pub fn collect(&mut self, record: &mut Fields, blobs: &Blobs) {
        visit(record, &mut |image, required| {
            let at = image.shift_remove("dataBlob").and_then(|v| v.as_u32());
            if let Some(index) = at && !image.contains_key("hash") {
                let Some(bytes) = blobs.get(index).filter(|b| b.len() <= PICTURES) else {
                    self.missing = true;
                    return;
                };
                let hash = self.unnamed.entry(index).or_insert_with(|| Value::Bytes(Sha1::digest(bytes).to_vec()));
                image.insert("hash", hash.clone());
            }
            let Some(hash) = image.get("hash").and_then(read_hash) else { return };
            let (blob, needed) = self.wanted.entry(hash).or_default();
            *blob = blob.or(at);
            *needed |= required;
        });
    }

    /// Validate before the edit commits. The destination's archive is outside its undo history.
    pub fn resolve(self, html: &str, blobs: &Blobs, origin: &Origin) -> Result<Vec<Arc<[u8]>>> {
        if self.missing {
            return Err("the clipboard points to a missing or oversized picture".into());
        }
        let mut room = PICTURES;
        let mut pictures = Vec::new();
        let mut legacy = None;
        for (hash, (at, required)) in self.wanted {
            if origin.image(&hash).is_some() {
                continue;
            }
            let bytes = if let Some(at) = at {
                blobs.get(at).ok_or("the clipboard points to a missing picture")?.clone()
            } else {
                let old = legacy.get_or_insert_with(|| old_pictures(html));
                let Some(text) = old.get(hash.as_ref()) else {
                    if required {
                        return Err("the clipboard is missing a picture this layer uses".into());
                    }
                    continue;
                };
                if text.len() > room.div_ceil(3) * 4 {
                    return Err("the clipboard holds too many picture bytes".into());
                }
                BASE64_STANDARD.decode(text).map_err(|_| "a clipboard picture is damaged")?.into()
            };
            room = room.checked_sub(bytes.len()).ok_or("the clipboard holds too many picture bytes")?;
            if format!("{:x}", Sha1::digest(&bytes)) != hash.as_ref() {
                return Err("a clipboard picture does not match its reference".into());
            }
            if crate::render::dimensions(&bytes).is_none() {
                return Err("the clipboard contains an unreadable picture".into());
            }
            pictures.push(bytes);
        }
        Ok(pictures)
    }
}

fn old_pictures(html: &str) -> FxHashMap<String, String> {
    between(html, "inkplane")
        .filter(|s| s.len() <= 2 * PICTURES)
        .and_then(|s| BASE64_STANDARD.decode(s).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
