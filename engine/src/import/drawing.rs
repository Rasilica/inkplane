//! What a file of another program becomes, before it is put into a document.

use serde_json::Value;
use std::io::Read;

/// Largest file taken in, and the most layers one file may make.
pub const LARGEST: usize = 64 << 20;
pub const MOST: usize = 100_000;

pub(crate) type Zip<'a> = zip::ZipArchive<std::io::Cursor<&'a [u8]>>;

pub(crate) fn archive(bytes: &[u8]) -> Result<Zip<'_>, String> {
    if bytes.len() > LARGEST {
        return Err("the file is too large".into());
    }
    zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("the archive cannot be read: {e}"))
}

pub(super) fn bytes_of(zip: &mut Zip, name: &str, left: &mut usize) -> Result<Vec<u8>, String> {
    let entry = zip.by_name(name).map_err(|e| format!("“{name}” cannot be read: {e}"))?;
    let mut out = Vec::new();
    entry.take(*left as u64 + 1).read_to_end(&mut out).map_err(|e| format!("“{name}” cannot be read: {e}"))?;
    *left = left.checked_sub(out.len()).ok_or("the file is too large when unpacked")?;
    Ok(out)
}

/// Layers as the `create_node` command takes them, with children from back to front.
///
/// A layer with `"ref": "name"` can be named by layers that come after it, on any page, as in
/// `{"type": "INSTANCE", "mainComponent": "$name"}`. An instance may also have
/// `"overrides": [{"layer": "ref of a layer in the component", "set": {…}}]`, with refs joined by `/`
/// for a layer in an instance there. A paint of the type `IMAGE` names an entry of `pictures` as
/// its `image`.
#[derive(Debug, Default)]
pub struct Drawing {
    pub pages: Vec<(String, Vec<Value>)>,
    pub pictures: Vec<(String, Vec<u8>)>,
    /// Files that a web page names and that came with it.
    pub(super) files: super::html::files::Files,
    /// Pictures behind elements of a web page, by their address.
    pub(super) backdrops: std::collections::HashMap<String, super::html::backdrop::Backdrop>,
    /// What could not be kept, once for each kind, with how often: `("gradient on text", 3)`.
    pub skipped: Vec<(String, usize)>,
    /// The first page holds components that have no place of their own.
    pub has_parts: bool,
}

impl Drawing {
    pub fn skip(&mut self, what: &str) {
        match self.skipped.iter_mut().find(|(known, _)| known == what) {
            Some((_, times)) => *times += 1,
            None => self.skipped.push((what.to_owned(), 1)),
        }
    }
}
