//! Work on a copy of a document that comes back into the document as one step, such as the work
//! of a script. The document may have changed in the meantime: for each field the copy wins, and
//! what no longer fits is left out, as with the changes of somebody else.

use super::{
    edit::{edits_for, merge, pictures},
    wire::{pack, unpack},
};
use crate::{
    doc::{Document, Lent, Result},
    edit::Editor,
};
use rustc_hash::FxHashSet;
use std::sync::Arc;

/// What a copy began with.
pub struct Apart {
    before: Document,
    version: u64,
    pictures: FxHashSet<String>,
}

impl Apart {
    /// Begin to work on `ed`, a copy of the document that lent the ids.
    pub fn new(ed: &mut Editor, lent: Lent) -> Self {
        ed.doc.borrow_ids(lent);
        Self { before: ed.doc.mirror(), version: ed.doc.version(), pictures: ed.origin.image_names().into_iter().collect() }
    }

    /// Everything that was changed since, or nothing.
    pub fn changes(&self, ed: &mut Editor) -> Result<Vec<u8>> {
        let ids = ed.doc.changed_since(self.version);
        let mut blobs = std::mem::take(&mut ed.doc.blobs);
        let edits = edits_for(ids.iter().map(|id| (self.before.get(*id), ed.doc.get(*id))), &ed.origin, &mut blobs);
        let added: Vec<Arc<[u8]>> = pictures(&edits).iter().filter(|hash| !self.pictures.contains(*hash)).filter_map(|hash| ed.origin.image(hash)).collect();
        let body = if edits.is_empty() { Ok(Vec::new()) } else { pack(&edits, &added, &blobs, &ed.origin) };
        ed.doc.blobs = blobs;
        body
    }
}

/// Put the changes of a copy into the document. Returns how many layers they changed.
pub fn bring_in(ed: &mut Editor, label: &str, body: &[u8]) -> Result<usize> {
    ed.doc.check_open()?;
    if body.is_empty() {
        return Ok(0);
    }
    let mut copy = ed.doc.snapshot();
    let mut blobs = std::mem::take(&mut copy.blobs);
    let edits = unpack(body, &mut blobs, &ed.origin)?;
    let changes = merge(&mut copy, &mut blobs, &ed.origin, &edits);
    if changes.is_empty() {
        return Ok(0);
    }
    let changes = ed.doc.adopt(label, changes, &blobs);
    ed.scene.update(&ed.doc, &changes);
    Ok(changes.len())
}
