//! Pixso `.pix` files: a Zip archive of a Kiwi schema, a message of records much like those of
//! `.fig` files, and pictures. Nothing is extracted to disk.

mod records;

use super::drawing::{self, Zip, bytes_of};
use crate::{
    fig::{self, Opened},
    kiwi::{Decoder, Schema, Value},
};
use records::Records;
use ruzstd::decoding::StreamingDecoder;
use std::io::Read;

const HEADER: &[u8] = b"pixso-kw\0\x02\rcompress:zstd";
/// Bytes of the document and its pictures together.
const LARGEST: usize = 256 << 20;

/// A document with its pictures, and how many of what could not be kept.
pub(crate) struct Design {
    pub opened: Opened,
    pub pictures: Vec<Vec<u8>>,
    pub skipped: Vec<(String, usize)>,
}

/// Whether the members of an archive are those of a `.pix` file.
pub(crate) fn is_archive(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK") && drawing::archive(bytes).is_ok_and(|zip| zip.index_for_name("pixso.binary").is_some())
}

pub(crate) fn read(bytes: &[u8]) -> Result<Design, String> {
    open(&mut drawing::archive(bytes)?).map_err(|e| format!("Pixso: {e}"))
}

fn open(zip: &mut Zip<'_>) -> Result<Design, String> {
    let mut names = Vec::new();
    for name in zip.file_names() {
        names.push(name.map_err(|_| "invalid member name")?.into_owned());
    }
    let mut documents = names.iter().filter(|name| name.to_ascii_lowercase().ends_with(".pix"));
    let (Some(name), None) = (documents.next(), documents.next()) else {
        return Err("it must have one .pix member".into());
    };
    // The first major version counted the heights of lines differently.
    let version = bytes_of(zip, "VERSION", &mut 4096).unwrap_or_default();
    let version: serde_json::Value = serde_json::from_slice(&version).unwrap_or_default();
    let is_first = version["app_version"].as_str().is_some_and(|v| v.trim_start_matches('v').starts_with("1."));
    let schema = Schema::for_message(&bytes_of(zip, "pixso.binary", &mut (1 << 20))?, "PixsoMsg")?;
    let mut left = LARGEST;
    let message = unpacked(&bytes_of(zip, name, &mut left)?, &mut left)?;
    let (mut records, blobs) = message_of(&message, &schema, is_first)?;
    drop(message);
    let mut pictures = Vec::new();
    for hash in std::mem::take(&mut records.pictures) {
        let found = names.iter().find(|name| name.split('.').next() == Some(&hash) && !name.contains(".thumb."));
        let bytes = found.map(|name| bytes_of(zip, name, &mut left)).transpose()?;
        match bytes.filter(|bytes| image::guess_format(bytes).is_ok()) {
            Some(bytes) => pictures.push(bytes),
            None => records.skip("missing image"),
        }
    }
    let skipped = std::mem::take(&mut records.skipped);
    Ok(Design { opened: fig::open_records(records.finish()?, blobs)?, pictures, skipped })
}

fn unpacked(packed: &[u8], left: &mut usize) -> Result<Vec<u8>, String> {
    let data = packed.strip_prefix(HEADER).ok_or("invalid native header")?;
    let mut stream = StreamingDecoder::new(data).map_err(|_| "invalid Zstd frame")?;
    let mut out = Vec::new();
    (&mut stream).take(*left as u64 + 1).read_to_end(&mut out).map_err(|_| "damaged Zstd frame")?;
    *left = left.checked_sub(out.len()).ok_or("the uncompressed document is too large")?;
    if !stream.into_inner().is_empty() {
        return Err("trailing data after the Zstd frame".into());
    }
    Ok(out)
}

/// The records one by one, since all of them with their cached glyphs and outlines take many
/// times the size of the file.
fn message_of(bytes: &[u8], schema: &Schema, is_first: bool) -> Result<(Records, Vec<Vec<u8>>), String> {
    let mut records = Records::new(is_first);
    let mut blobs = Vec::new();
    let mut read = Decoder::new(bytes, schema);
    while let Some(field) = read.next("PixsoMsg")? {
        match field.name {
            "pixsoNodes" | "blobs" => {
                for _ in 0..read.input.read_var_uint()? {
                    let Value::Object(mut entry) = read.entry(field)? else { return Err("damaged record".into()) };
                    if field.name == "pixsoNodes" {
                        records.add(entry);
                    } else {
                        blobs.push(if let Some(Value::Bytes(bytes)) = entry.shift_remove("bytes") { bytes } else { Vec::new() });
                    }
                }
            }
            _ => read.skip(field)?,
        }
    }
    if read.input.remaining() != 0 {
        return Err("trailing message data".into());
    }
    Ok((records, blobs))
}
