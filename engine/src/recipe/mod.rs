//! Pictures that are worked out: mesh gradients and shader code.
//!
//! Such a paint is an ordinary picture for every other program. What it is made from is kept in the
//! picture file itself, so it goes wherever the picture goes and can be changed later.

pub mod mesh;
mod parse;
pub mod shader;

use crate::node::Rgba;
use mesh::Mesh;
use serde_json::{Value, json};
use shader::Shader;
use std::sync::Arc;

/// Chunk of a PNG file. Programs that do not know it leave it alone.
const CHUNK: &[u8; 4] = b"inKp";
const LARGEST: usize = 256 << 10;
/// Longest side of the picture other programs see.
const STILL: f64 = 1024.0;
const DRAFT: f64 = 64.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Recipe {
    Mesh(Mesh),
    Shader(Shader),
}

impl Recipe {
    pub fn from_json(value: &Value) -> Result<Self, String> {
        match (value.get("mesh"), value.get("shader")) {
            (Some(mesh), None) => Mesh::from_json(mesh).map(Self::Mesh),
            (None, Some(shader)) => Shader::from_json(shader).map(Self::Shader),
            _ => Err("give either a mesh or a shader".into()),
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            Self::Mesh(mesh) => json!({"mesh": mesh.to_json()}),
            Self::Shader(shader) => json!({"shader": shader.to_json()}),
        }
    }

    /// Straight colors in sRGB for a layer of `size`, `width` by `height` pixels.
    pub fn draw(&self, size: [f64; 2], width: usize, height: usize) -> Vec<u8> {
        match self {
            Self::Mesh(mesh) => mesh.draw(width, height),
            Self::Shader(shader) => shader.draw(size, width, height),
        }
    }

    /// The picture for a layer of `size`, with the recipe inside. A draft is only seen in here.
    pub fn picture(&self, size: [f64; 2], is_draft: bool) -> Option<Vec<u8>> {
        let scale = if is_draft { DRAFT } else { STILL } / size[0].max(size[1]).max(1.0);
        // A mesh is smooth, so fewer pixels do.
        let scale = if matches!(self, Self::Mesh(_)) { scale / 2.0 } else { scale };
        let [width, height] = size.map(|v| (v * scale).round().clamp(1.0, STILL) as u32);
        let pixels = image::RgbaImage::from_raw(width, height, self.draw(size, width as usize, height as usize))?;
        let png = crate::export::raster::encode_png(&pixels, &Default::default())?;
        Some(put_chunk(&png, self.to_json().to_string().as_bytes()))
    }

    /// What a picture is made from.
    pub fn of(png: &[u8]) -> Option<Arc<Self>> {
        let data = find_chunk(png)?;
        Self::from_json(&serde_json::from_slice(data).ok()?).ok().map(Arc::new)
    }
}

/// Chunks start after the signature: length, name, data and a checksum.
const START: usize = 8;

fn find_chunk(png: &[u8]) -> Option<&[u8]> {
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let mut at = START;
    loop {
        let length = u32::from_be_bytes(png.get(at..at + 4)?.try_into().ok()?) as usize;
        let data = png.get(at + 8..(at + 8).checked_add(length)?)?;
        match png.get(at + 4..at + 8)? {
            name if name == CHUNK => return (length <= LARGEST).then_some(data),
            // It is written before the pixels.
            b"IDAT" => return None,
            _ => at += 12 + length,
        }
    }
}

fn put_chunk(png: &[u8], data: &[u8]) -> Vec<u8> {
    let after_header = START + 25;
    let named = [CHUNK, data].concat();
    [&png[..after_header], &(data.len() as u32).to_be_bytes(), &named, &checksum(&named).to_be_bytes(), &png[after_header..]].concat()
}

fn checksum(data: &[u8]) -> u32 {
    !data.iter().fold(!0_u32, |sum, byte| (0..8).fold(sum ^ u32::from(*byte), |s, _| if s & 1 == 1 { (s >> 1) ^ 0xEDB8_8320 } else { s >> 1 }))
}

fn to_bytes(color: [f32; 4]) -> [u8; 4] {
    color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn color(value: &Value) -> Result<Rgba, String> {
    crate::api::value::color(value, "a color")
}

#[cfg(test)]
mod tests;
