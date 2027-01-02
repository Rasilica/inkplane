//! The `fig-kiwi` container: magic, version, then length-prefixed chunks.

use flate2::read::{DeflateDecoder, DeflateEncoder};
use std::io::Read;

const MAGICS: [&[u8; 8]; 4] = [b"fig-kiwi", b"fig-deck", b"fig-jam.", b"fig-site"];
const ZSTD: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
const MAX_SCHEMA: u64 = 16 << 20;
/// Largest message accepted, and the largest growth over its packed size.
const MAX_MESSAGE: u64 = 1 << 30;
const MAX_RATIO: u64 = 4096;

#[derive(Debug, Clone)]
pub struct Container {
    pub magic: [u8; 8],
    pub version: u32,
    /// Schema chunk exactly as stored: written back untouched.
    pub schema: Vec<u8>,
    pub trailing: Vec<Vec<u8>>,
}

fn bounded(reader: impl Read, limit: u64, what: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    reader.take(limit + 1).read_to_end(&mut out).map_err(|e| format!("damaged {what}: {e}"))?;
    if out.len() as u64 > limit {
        return Err(format!("{what} expands beyond {limit} bytes"));
    }
    Ok(out)
}

pub fn inflate_schema(chunk: &[u8]) -> Result<Vec<u8>, String> {
    bounded(DeflateDecoder::new(chunk), MAX_SCHEMA, "schema")
}

/// Split a canvas and unpack its message.
pub fn read(canvas: &[u8]) -> Result<(Container, Vec<u8>), String> {
    let short = || "the canvas data is truncated".to_owned();
    let (magic, rest) = canvas.split_first_chunk::<8>().ok_or_else(short)?;
    if !MAGICS.contains(&magic) {
        return Err("this is not a .fig file".into());
    }
    let (version, mut rest) = rest.split_first_chunk::<4>().ok_or_else(short)?;
    let mut chunks = Vec::new();
    while let Some((len, tail)) = rest.split_first_chunk::<4>() {
        let len = u32::from_le_bytes(*len) as usize;
        let (chunk, tail) = tail.split_at_checked(len).ok_or_else(short)?;
        chunks.push(chunk);
        rest = tail;
    }
    let [schema, message, trailing @ ..] = &chunks[..] else { return Err(short()) };
    let limit = (message.len() as u64 * MAX_RATIO).clamp(1 << 20, MAX_MESSAGE);
    let unpacked = if message.starts_with(&ZSTD) {
        let decoder = ruzstd::decoding::StreamingDecoder::new(*message)
            .map_err(|e| format!("damaged message: {e}"))?;
        bounded(decoder, limit, "message")?
    } else {
        bounded(DeflateDecoder::new(*message), limit, "message")?
    };
    let container = Container {
        magic: *magic,
        version: u32::from_le_bytes(*version),
        schema: schema.to_vec(),
        trailing: trailing.iter().map(|c| c.to_vec()).collect(),
    };
    Ok((container, unpacked))
}

/// Whether it is a board or a deck. It is saved as a design from now on.
pub fn leave_board(container: &mut Container) -> bool {
    let is_board = matches!(&container.magic, b"fig-jam." | b"fig-deck");
    if is_board {
        container.magic = *MAGICS[0];
    }
    is_board
}

pub fn write(container: &Container, message: &[u8], trailing: &[Vec<u8>]) -> Result<Vec<u8>, String> {
    let mut packed = Vec::with_capacity(message.len() / 3);
    DeflateEncoder::new(message, flate2::Compression::new(6))
        .read_to_end(&mut packed)
        .map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(packed.len() + container.schema.len() + 64);
    out.extend(container.magic);
    out.extend(container.version.to_le_bytes());
    let chunks = [&container.schema, &packed].into_iter().chain(trailing);
    for chunk in chunks {
        let len = u32::try_from(chunk.len()).map_err(|_| "the document is too large to save")?;
        out.extend(len.to_le_bytes());
        out.extend(chunk);
    }
    Ok(out)
}
