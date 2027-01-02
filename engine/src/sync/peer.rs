//! One window's side of a shared document.

use super::{
    edit::{Edit, edits_for, merge, pictures, rebase, unmerge},
    wire::{Message, VERSION, decode_batch, pack, unpack},
};
use crate::{
    doc::{Change, Document, Result},
    edit::Editor,
    fields,
    fig::{Contents, Opened},
    id::Id,
    node::Node,
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
};

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub name: String,
    pub color: String,
    pub can_edit: bool,
    /// What the window of this person sent, as JSON.
    pub state: String,
}

/// What a message meant for the window.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The document was joined. Unconfirmed changes may be sent now.
    Joined,
    /// Load the document again with [`Peer::reload`], as the room no longer knows what changed.
    Reload,
    /// The whole document at a point of its history.
    File { seq: u64, bytes: Vec<u8> },
    /// Somebody changed these layers.
    Changed(Vec<Id>),
    /// Unconfirmed changes here replace values somebody else has just set.
    Overlap(Vec<Id>),
    People,
    Refused(String),
}

struct Batch {
    n: u32,
    edits: Vec<Edit>,
    body: Vec<u8>,
    /// Layers it touches on top of the state of the room.
    ids: Vec<Id>,
    /// Version of the document up to which it holds the changes.
    version: u64,
}

pub struct Peer {
    client: u64,
    epoch: u64,
    seq: u64,
    n: u32,
    session: u32,
    /// The document as the room has it. Its blobs live in the document of the window.
    shadow: Document,
    waiting: VecDeque<Batch>,
    /// Layers with unconfirmed changes as they were when those were taken.
    known: FxHashMap<Id, Option<Arc<Node>>>,
    /// Version of the document up to which changes were taken.
    version: u64,
    /// Version up to which the room has confirmed them.
    settled: u64,
    /// Pictures the room has.
    sent: FxHashSet<String>,
    people: BTreeMap<u32, Person>,
    connection: u32,
    is_joined: bool,
    /// The document is on its way, so changes that come before it are part of it.
    is_loading: bool,
    /// Last batch the document on its way holds, and its epoch.
    held: u32,
    next_epoch: u64,
    can_edit: bool,
    /// Containers in which somebody changed layers beside unconfirmed changes from here.
    crossed: FxHashSet<Id>,
    /// Copies that had to be corrected and layouts that failed. Always 0 unless a rule is broken.
    pub repairs: usize,
}

/// What a window keeps to go on after it was closed: the numbers and the unconfirmed changes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stored {
    pub client: u64,
    pub epoch: u64,
    pub seq: u64,
    pub session: u32,
    pub n: u32,
    pub waiting: Vec<(u32, Vec<u8>)>,
}

impl Peer {
    /// Share `ed`, which holds the document as it was at `seq`. `client` is a random number.
    pub fn new(ed: &mut Editor, client: u64, epoch: u64, seq: u64) -> Self {
        ed.doc.share();
        Self {
            client,
            epoch,
            seq,
            n: 0,
            session: 0,
            shadow: ed.doc.mirror(),
            waiting: VecDeque::new(),
            known: FxHashMap::default(),
            version: ed.doc.version(),
            settled: ed.doc.version(),
            sent: ed.origin.image_names().into_iter().collect(),
            people: BTreeMap::new(),
            connection: 0,
            is_joined: false,
            is_loading: false,
            held: 0,
            next_epoch: epoch,
            can_edit: true,
            crossed: FxHashSet::default(),
            repairs: 0,
        }
    }

    pub fn seq(&self) -> u64 {
        self.seq
    }

    pub fn is_joined(&self) -> bool {
        self.is_joined
    }

    pub fn can_edit(&self) -> bool {
        self.can_edit
    }

    /// Whether every change taken so far is stored by the room.
    pub fn is_settled(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Everybody else, by connection.
    pub fn people(&self) -> impl Iterator<Item = (u32, &Person)> {
        self.people.iter().filter(|(id, _)| **id != self.connection).map(|(id, p)| (*id, p))
    }

    /// The first message of a connection.
    pub fn hello(&mut self) -> Vec<u8> {
        (self.is_joined, self.is_loading, self.held) = (false, false, 0);
        self.people.clear();
        Message::Hello { version: VERSION, client: self.client, epoch: self.epoch, since: self.seq, session: self.session }.encode()
    }

    /// Take what changed since the last call as a batch. Returns its message, to be sent while
    /// the window is connected.
    pub fn collect(&mut self, ed: &mut Editor) -> Result<Option<Vec<u8>>> {
        if self.version == ed.doc.version() {
            return Ok(None);
        }
        let ids = ed.doc.changed_since(self.version);
        let mut blobs = std::mem::take(&mut ed.doc.blobs);
        let pairs = ids.iter().map(|id| {
            let old = self.known.get(id).map_or_else(|| self.shadow.get(*id), Option::as_ref);
            (old, ed.doc.get(*id))
        });
        let edits = edits_for(pairs, &ed.origin, &mut blobs);
        let body = self.packed(&edits, &blobs, ed);
        ed.doc.blobs = blobs;
        let body = body?;
        self.version = ed.doc.version();
        if edits.is_empty() {
            return Ok(None);
        }
        for id in &ids {
            self.known.insert(*id, ed.doc.get(*id).cloned());
        }
        self.n += 1;
        let message = Message::Batch { n: self.n, body: body.clone() }.encode();
        self.waiting.push_back(Batch { n: self.n, edits, body, ids, version: self.version });
        Ok(self.is_joined.then_some(message))
    }

    fn packed(&mut self, edits: &[Edit], blobs: &crate::blobs::Blobs, ed: &Editor) -> Result<Vec<u8>> {
        let mut added = Vec::new();
        let mut hashes = Vec::new();
        for hash in pictures(edits) {
            if !self.sent.contains(&hash)
                && let Some(bytes) = ed.origin.image(&hash)
            {
                added.push(bytes);
                hashes.push(hash);
            }
        }
        let body = pack(edits, &added, blobs, &ed.origin)?;
        self.sent.extend(hashes);
        Ok(body)
    }

    /// Say where the person of this window is, as JSON.
    pub fn here(&self, state: &str) -> Option<Vec<u8>> {
        self.is_joined.then(|| Message::Here { state: state.to_owned() }.encode())
    }

    /// Ask for the whole document. Changes wait here until it was loaded.
    pub fn fetch(&mut self) -> Vec<u8> {
        if !self.is_loading {
            self.held = self.n - self.waiting.len() as u32;
        }
        (self.is_joined, self.is_loading) = (false, true);
        Message::Fetch.encode()
    }

    /// Take a message of the room. `out` receives messages to send.
    pub fn receive(&mut self, ed: &mut Editor, bytes: &[u8], out: &mut Vec<Vec<u8>>) -> Result<Vec<Event>> {
        match Message::decode(bytes)? {
            Message::Welcome { epoch, session, last, must_reload, can_edit, connection, .. } => {
                (self.connection, self.can_edit, self.session) = (connection, can_edit, session);
                (self.is_joined, self.is_loading) = (!must_reload, must_reload);
                ed.doc.freeze(!can_edit);
                if ed.doc.session() != session {
                    ed.doc.set_session(session);
                }
                self.next_epoch = epoch;
                if must_reload {
                    // The room has these; the document it sends holds them already.
                    self.held = last;
                    return Ok(vec![Event::Reload]);
                }
                out.extend(self.waiting.iter().filter(|b| b.n > last).map(message));
                Ok(vec![Event::Joined])
            }
            Message::Taken { n, .. } if self.is_loading => {
                self.held = n;
                Ok(Vec::new())
            }
            Message::Applied { .. } if self.is_loading => Ok(Vec::new()),
            Message::Taken { seq, n } => {
                if !self.follows(seq)? {
                    return Ok(Vec::new());
                }
                self.confirmed(ed, n)?;
                self.seq = seq;
                out.extend(self.collect(ed)?);
                Ok(Vec::new())
            }
            Message::Applied { seq, body, .. } => {
                if !self.follows(seq)? {
                    return Ok(Vec::new());
                }
                // Changes made since the last call belong on top of this one.
                out.extend(self.collect(ed)?);
                let events = self.theirs(ed, &body)?;
                self.seq = seq;
                Ok(events)
            }
            Message::Person { connection, name, color, can_edit, state } => {
                if connection == self.connection {
                    self.can_edit = can_edit;
                    ed.doc.freeze(!can_edit);
                }
                self.people.insert(connection, Person { name, color, can_edit, state });
                Ok(vec![Event::People])
            }
            Message::Gone { connection } => {
                self.people.remove(&connection);
                Ok(vec![Event::People])
            }
            Message::File { seq, bytes } => Ok(vec![Event::File { seq, bytes }]),
            Message::Refused { reason } => {
                self.give_up(ed);
                Ok(vec![Event::Refused(reason)])
            }
            _ => Err("a message is not one a room sends".into()),
        }
    }

    fn follows(&self, seq: u64) -> Result<bool> {
        if seq > self.seq + 1 {
            return Err(format!("the change {} is missing", self.seq + 1));
        }
        Ok(seq == self.seq + 1)
    }

    /// The room took the oldest unconfirmed batch.
    fn confirmed(&mut self, ed: &mut Editor, n: u32) -> Result<()> {
        let batch = self.waiting.pop_front_if(|b| b.n == n).ok_or("the room confirmed a change that was not made here")?;
        let mut blobs = std::mem::take(&mut ed.doc.blobs);
        let changes = merge(&mut self.shadow, &mut blobs, &ed.origin, &batch.edits);
        ed.doc.blobs = blobs;
        self.settled = batch.version;
        if !self.waiting.is_empty() {
            return Ok(());
        }
        // Everything is confirmed, so both copies have to be the same now.
        let ids: Vec<Id> = changes.iter().map(|c| c.id).chain(batch.ids).collect();
        let fresh: FxHashSet<Id> = ed.doc.changed_since(self.version).into_iter().collect();
        self.known.clear();
        let wrong = self.differing(ed, ids.into_iter().filter(|id| !fresh.contains(id)));
        self.repairs += wrong.len();
        ed.accept(&wrong);
        let crossed: Vec<Id> = self.crossed.drain().collect();
        if !crossed.is_empty() && ed.lay_out_again(&crossed).is_err() {
            // The layers stay where both sides put them.
            self.repairs += 1;
        }
        Ok(())
    }

    /// Put changes of somebody else below the unconfirmed ones.
    fn theirs(&mut self, ed: &mut Editor, body: &[u8]) -> Result<Vec<Event>> {
        let mut blobs = std::mem::take(&mut ed.doc.blobs);
        let edits = unpack(body, &mut blobs, &ed.origin);
        let edits = match edits {
            Ok(edits) => edits,
            Err(error) => {
                ed.doc.blobs = blobs;
                return Err(error);
            }
        };
        self.sent.extend(pictures(&edits));
        let mut events = Vec::new();
        let overlap = self.overlap(&edits);
        if !overlap.is_empty() {
            events.push(Event::Overlap(overlap));
        }
        let theirs = merge(&mut self.shadow, &mut blobs, &ed.origin, &edits);
        let mut touched: Vec<Id> = theirs.iter().map(|c| c.id).collect();
        events.push(Event::Changed(touched.clone()));
        if !self.waiting.is_empty() {
            self.cross(&theirs);
            rebase(ed.doc.steps_since(self.settled), &theirs, &ed.origin, &mut blobs);
        }
        self.replay(ed, &mut blobs, &mut touched);
        ed.doc.blobs = blobs;
        Ok(events)
    }

    /// Show the state of the room with the unconfirmed changes on top for the layers in `touched`
    /// and those the unconfirmed changes touch.
    fn replay(&mut self, ed: &mut Editor, blobs: &mut crate::blobs::Blobs, touched: &mut Vec<Id>) {
        let mut done = Vec::new();
        for batch in &mut self.waiting {
            touched.extend(&batch.ids);
            let changes = merge(&mut self.shadow, blobs, &ed.origin, &batch.edits);
            batch.ids = changes.iter().map(|c| c.id).collect();
            touched.extend(&batch.ids);
            done.push(changes);
        }
        touched.sort_unstable();
        touched.dedup();
        let wrong = self.differing(ed, touched.iter().copied());
        ed.accept(&wrong);
        self.known.clear();
        for id in self.waiting.iter().flat_map(|b| &b.ids) {
            self.known.insert(*id, ed.doc.get(*id).cloned());
        }
        for changes in done.iter().rev() {
            unmerge(&mut self.shadow, changes);
        }
    }

    /// Layers that look different in the shadow.
    fn differing(&self, ed: &Editor, ids: impl Iterator<Item = Id>) -> Vec<Change> {
        let same = |a: &Arc<Node>, b: &Arc<Node>| {
            // The numbers of blobs do not matter for the question.
            Arc::ptr_eq(a, b) || a.raw.is_some() == b.raw.is_some() && a == b || fields::diff(a, b, None, &mut Default::default()).is_empty()
        };
        ids.filter_map(|id| {
            let (before, after) = (ed.doc.get(id), self.shadow.get(id));
            let is_same = match (before, after) {
                (None, None) => true,
                (Some(a), Some(b)) => same(a, b),
                _ => false,
            };
            (!is_same).then(|| Change { id, before: before.cloned(), after: after.cloned() })
        })
        .collect()
    }

    fn overlap(&self, theirs: &[Edit]) -> Vec<Id> {
        if self.waiting.is_empty() {
            return Vec::new();
        }
        let mine: FxHashSet<_> = self.waiting.iter().flat_map(|b| &b.edits).flat_map(|e| e.keys().into_iter().map(|k| (e.id(), k))).collect();
        let hit = |edit: &&Edit| edit.keys().into_iter().any(|key| mine.contains(&(edit.id(), key)));
        theirs.iter().filter(hit).map(Edit::id).collect()
    }

    /// Remember containers in which both sides changed something. Each side arranged them without
    /// knowing of the other, so the later one, which is this, does it again.
    fn cross(&mut self, theirs: &[Change]) {
        let parents = |change: &Change| [&change.before, &change.after].into_iter().flatten().map(|n| n.parent).collect::<Vec<_>>();
        let mut mine: FxHashSet<Id> = FxHashSet::default();
        for id in self.waiting.iter().flat_map(|b| &b.ids) {
            let states = [self.shadow.get(*id), self.known.get(id).and_then(Option::as_ref)];
            mine.insert(*id);
            mine.extend(states.into_iter().flatten().map(|n| n.parent));
        }
        self.crossed.extend(theirs.iter().flat_map(|c| parents(c).into_iter().chain([c.id])).filter(|id| mine.contains(id)));
    }

    /// Drop unconfirmed changes.
    fn give_up(&mut self, ed: &mut Editor) {
        let mut ids: Vec<Id> = self.waiting.drain(..).flat_map(|b| b.ids).chain(ed.doc.changed_since(self.version)).collect();
        ids.extend(self.known.drain().map(|(id, _)| id));
        ids.sort_unstable();
        ids.dedup();
        let wrong = self.differing(ed, ids.into_iter());
        ed.accept(&wrong);
        self.version = ed.doc.version();
    }

    /// Go on with a document loaded again, as it was at `seq`. Unconfirmed changes are kept.
    pub fn reload(&mut self, ed: &mut Editor, mut opened: Opened, seq: u64, out: &mut Vec<Vec<u8>>) -> Result<()> {
        // Take what is not taken yet while the old document is there to compare with.
        self.is_joined = false;
        self.collect(ed)?;
        // The replacement may have a different schema. Keep the old document until all edits fit.
        let edits = self.waiting.iter().filter(|b| b.n > self.held)
            .map(|b| unpack(&b.body, &mut opened.document.blobs, &opened.origin))
            .collect::<Result<Vec<_>>>()?;
        self.n = self.held.checked_add(edits.len() as u32).ok_or("too many pending changes")?;
        self.waiting.retain(|batch| batch.n > self.held);
        // A room that began anew counts from the start.
        for (i, (batch, edits)) in self.waiting.iter_mut().zip(edits).enumerate() {
            batch.n = self.held + i as u32 + 1;
            batch.edits = edits;
        }
        ed.replace(opened);
        ed.doc.share();
        ed.doc.set_session(self.session.max(1));
        self.shadow = ed.doc.mirror();
        self.sent = ed.origin.image_names().into_iter().collect();
        (self.epoch, self.seq) = (self.next_epoch, seq);
        self.crossed.clear();
        let mut blobs = std::mem::take(&mut ed.doc.blobs);
        self.replay(ed, &mut blobs, &mut Vec::new());
        ed.doc.blobs = blobs;
        self.version = ed.doc.version();
        ed.doc.freeze(!self.can_edit);
        (self.is_joined, self.is_loading) = (true, false);
        out.extend(self.waiting.iter().map(message));
        Ok(())
    }

    /// What to keep for the time after this window is closed. The document that belongs to it is
    /// the one from [`Peer::save_shadow`].
    pub fn store(&mut self, ed: &mut Editor) -> Result<Stored> {
        let was_joined = std::mem::replace(&mut self.is_joined, false);
        let taken = self.collect(ed);
        self.is_joined = was_joined;
        taken?;
        let waiting = self.waiting.iter().map(|b| (b.n, b.body.clone())).collect();
        Ok(Stored { client: self.client, epoch: self.epoch, seq: self.seq, session: self.session, n: self.n, waiting })
    }

    /// Go on with what a closed window left. `ed` holds the document as the room had it.
    pub fn resume(ed: &mut Editor, stored: Stored) -> Result<Self> {
        if stored.waiting.len() > stored.n as usize || stored.waiting.iter().rev().enumerate().any(|(i, (n, _))| *n != stored.n - i as u32) {
            return Err("the kept changes are damaged".into());
        }
        // Cloning the index shares the underlying bytes. Nothing is installed on failure.
        let mut blobs = ed.doc.blobs.clone();
        let mut pictures = Vec::new();
        let mut waiting = VecDeque::new();
        for (n, body) in stored.waiting {
            let edits = decode_batch(&body, &mut blobs, &ed.origin, &mut pictures)?;
            waiting.push_back(Batch { n, edits, body, ids: Vec::new(), version: 0 });
        }
        let mut peer = Self::new(ed, stored.client, stored.epoch, stored.seq);
        (peer.session, peer.n, peer.waiting) = (stored.session, stored.n, waiting);
        ed.doc.set_session(stored.session.max(1));
        for picture in pictures {
            ed.origin.add_image(&picture);
        }
        peer.replay(ed, &mut blobs, &mut Vec::new());
        ed.doc.blobs = blobs;
        Ok(peer)
    }

    /// Write the document as the room has it.
    pub fn save_shadow<W: std::io::Write>(&mut self, ed: &mut Editor, contents: Contents, out: W) -> Result<W> {
        let origin = ed.origin.clone();
        std::mem::swap(&mut self.shadow.blobs, &mut ed.doc.blobs);
        let done = origin.save(&mut self.shadow, None, contents, out);
        std::mem::swap(&mut self.shadow.blobs, &mut ed.doc.blobs);
        done
    }
}

fn message(batch: &Batch) -> Vec<u8> {
    Message::Batch { n: batch.n, body: batch.body.clone() }.encode()
}
