//! The copy of a document that decides the order of changes.
//!
//! A room does no input or output. Its host brings it messages, stores what [`Reply::store`]
//! holds, and only then sends [`Reply::out`], so that nothing confirmed can be lost.

use super::{
    edit::{edits_for, merge},
    wire::{Message, VERSION, pack, unpack},
};
use crate::{
    doc::{Document, Result},
    fig::{Contents, Opened, Origin, Same},
    id::Id,
    node::Node,
};
use rustc_hash::FxHashSet;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
};

/// Changes kept for peers that come back after a break.
const LOG_BYTES: usize = 64 << 20;
const LOG_LENGTH: usize = 20_000;
/// Longest description of where somebody is.
const MOST_STATE: usize = 64 << 10;
/// The author of changes the host makes itself.
const HOST: u64 = 0;

/// What has to be stored beside the document to go on with it later.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// Names this history. Another one means that peers have to load the document again.
    pub epoch: u64,
    pub seq: u64,
    pub next_session: u32,
    /// Last batch taken from each peer.
    pub clients: BTreeMap<u64, u32>,
}

#[derive(Debug, Clone, Default)]
pub struct Member {
    pub name: String,
    pub color: String,
    pub can_edit: bool,
}

struct Connection {
    member: Member,
    client: Option<u64>,
    state: String,
}

struct Entry {
    seq: u64,
    client: u64,
    n: u32,
    /// An encoded [`Message::Applied`].
    bytes: Arc<[u8]>,
}

/// Bytes for one connection.
#[derive(Debug, Clone)]
pub struct Out {
    pub to: u32,
    pub bytes: Arc<[u8]>,
}

#[derive(Debug, Default)]
pub struct Reply {
    /// To be stored before anything is sent.
    pub store: Option<Arc<[u8]>>,
    pub out: Vec<Out>,
}

pub struct Room {
    pub doc: Document,
    pub origin: Arc<Origin>,
    state: State,
    log: VecDeque<Entry>,
    log_bytes: usize,
    connections: BTreeMap<u32, Connection>,
    next_connection: u32,
}

impl Room {
    /// Go on with a stored document. `journal` holds what [`Reply::store`] gave since then.
    pub fn new(opened: Opened, state: State, journal: impl IntoIterator<Item = Vec<u8>>) -> Result<Self> {
        let Opened { document: doc, origin, .. } = opened;
        let mut room = Self { doc, origin: Arc::new(origin), state, log: VecDeque::new(), log_bytes: 0, connections: BTreeMap::new(), next_connection: 1 };
        room.state.next_session = room.state.next_session.max(room.doc.session());
        for bytes in journal {
            let Message::Applied { seq, client, n, body } = Message::decode(&bytes)? else { return Err("the journal holds something else than changes".into()) };
            if seq <= room.state.seq {
                continue;
            }
            if seq != room.state.seq + 1 {
                return Err(format!("the journal lacks the change {}", room.state.seq + 1));
            }
            room.apply(&body)?;
            room.log(client, n, bytes.into());
        }
        Ok(room)
    }

    /// A room for a document that is open here already. It has its own copy of the layers.
    pub fn beside(doc: &Document, origin: Arc<Origin>, mut state: State) -> Self {
        let own = doc.snapshot();
        state.next_session = state.next_session.max(doc.session());
        Self { doc: own, origin, state, log: VecDeque::new(), log_bytes: 0, connections: BTreeMap::new(), next_connection: 1 }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn seq(&self) -> u64 {
        self.state.seq
    }

    pub fn is_empty(&self) -> bool {
        self.connections.is_empty()
    }

    /// The document as a file, with its state.
    pub fn save(&mut self, contents: Contents) -> Result<(State, Vec<u8>)> {
        Ok((self.state.clone(), self.origin.save(&mut self.doc, None, contents, Vec::new())?))
    }

    /// The document as it is now, to be saved while others go on.
    pub fn snapshot(&self) -> (State, Document, Arc<Origin>) {
        (self.state.clone(), self.doc.snapshot(), self.origin.clone())
    }

    pub fn enter(&mut self, member: Member) -> u32 {
        let connection = self.next_connection;
        self.next_connection += 1;
        self.connections.insert(connection, Connection { member, client: None, state: String::new() });
        connection
    }

    pub fn leave(&mut self, connection: u32) -> Vec<Out> {
        let was_known = self.connections.remove(&connection).is_some_and(|c| c.client.is_some());
        if was_known { self.all_but(connection, &Message::Gone { connection }) } else { Vec::new() }
    }

    /// Change what somebody may do while they are here.
    pub fn allow(&mut self, connection: u32, can_edit: bool) -> Vec<Out> {
        let Some(known) = self.connections.get_mut(&connection).filter(|c| c.member.can_edit != can_edit) else { return Vec::new() };
        known.member.can_edit = can_edit;
        self.introduce(connection)
    }

    /// Take a message. After an error the host closes the connection.
    pub fn receive(&mut self, connection: u32, bytes: &[u8]) -> Result<Reply> {
        let known = self.connections.get(&connection).ok_or("the connection is closed")?;
        let is_known = known.client.is_some();
        match Message::decode(bytes)? {
            Message::Hello { version, .. } if version != VERSION => Err("this window is of another version; load it again".into()),
            Message::Hello { client, epoch, since, session, .. } => Ok(Reply { store: None, out: self.greet(connection, client, epoch, since, session)? }),
            _ if !is_known => Err("a message came before the greeting".into()),
            Message::Batch { n, body } => self.take(connection, n, &body),
            Message::Here { state } if state.len() <= MOST_STATE => {
                if let Some(known) = self.connections.get_mut(&connection) {
                    known.state = state;
                }
                Ok(Reply { store: None, out: self.introduce(connection) })
            }
            Message::Fetch => {
                let (state, bytes) = self.save(Contents::Everything)?;
                Ok(Reply { store: None, out: vec![Out { to: connection, bytes: Message::File { seq: state.seq, bytes }.encode().into() }] })
            }
            _ => Err("a message is not one a peer sends".into()),
        }
    }

    fn greet(&mut self, connection: u32, client: u64, epoch: u64, since: u64, session: u32) -> Result<Vec<Out>> {
        if client == HOST {
            return Err("a peer needs a number".into());
        }
        // A connection that broke may still be open on this side.
        let stale: Vec<u32> = self.connections.iter().filter(|(id, c)| **id != connection && c.client == Some(client)).map(|(id, _)| *id).collect();
        let mut out: Vec<Out> = stale.into_iter().flat_map(|id| self.leave(id)).collect();
        let first = self.log.front().map_or(self.state.seq + 1, |e| e.seq);
        let must_reload = epoch != self.state.epoch || since > self.state.seq || since + 1 < first;
        let session = if session != 0 && epoch == self.state.epoch { session } else { self.new_session() };
        let known = self.connections.get_mut(&connection).ok_or("the connection is closed")?;
        known.client = Some(client);
        let can_edit = known.member.can_edit;
        let last = self.state.clients.get(&client).copied().unwrap_or(0);
        let welcome = Message::Welcome { epoch: self.state.epoch, seq: self.state.seq, session, last, must_reload, can_edit, connection };
        out.push(Out { to: connection, bytes: welcome.encode().into() });
        if !must_reload {
            out.extend(self.log.iter().filter(|e| e.seq > since).map(|e| Out { to: connection, bytes: e.for_peer(client) }));
        }
        out.extend(self.connections.iter().filter(|(id, c)| **id != connection && c.client.is_some()).map(|(id, c)| Out { to: connection, bytes: c.person(*id) }));
        out.extend(self.introduce(connection));
        Ok(out)
    }

    fn new_session(&mut self) -> u32 {
        let session = self.state.next_session;
        // Sessions run out after four billion windows; then the first ones come again.
        self.state.next_session = if session + 1 >= Id::VIRTUAL { 1 } else { session + 1 };
        session
    }

    fn take(&mut self, connection: u32, n: u32, body: &[u8]) -> Result<Reply> {
        let Some(Connection { member, client: Some(client), .. }) = self.connections.get(&connection) else { return Err("the connection is closed".into()) };
        let client = *client;
        if !member.can_edit {
            let refused = Message::Refused { reason: "you may only view this document".into() };
            return Ok(Reply { store: None, out: vec![Out { to: connection, bytes: refused.encode().into() }] });
        }
        let last = self.state.clients.get(&client).copied().unwrap_or(0);
        if n <= last {
            // It came twice. The peer learns the outcome from the changes it asked for.
            return Ok(Reply::default());
        }
        if n != last + 1 {
            return Err(format!("the change {} is missing", last + 1));
        }
        self.apply(body)?;
        Ok(self.publish(client, n, body.to_vec()))
    }

    /// Nothing is changed when the body cannot be read.
    fn apply(&mut self, body: &[u8]) -> Result<()> {
        let mut blobs = std::mem::take(&mut self.doc.blobs);
        let edits = unpack(body, &mut blobs, &self.origin);
        if let Ok(edits) = &edits {
            merge(&mut self.doc, &mut blobs, &self.origin, edits);
        }
        self.doc.blobs = blobs;
        edits.map(|_| ())
    }

    fn publish(&mut self, client: u64, n: u32, body: Vec<u8>) -> Reply {
        let bytes: Arc<[u8]> = Message::Applied { seq: self.state.seq + 1, client, n, body }.encode().into();
        self.log(client, n, bytes.clone());
        let entry = self.log.back();
        let to = self.connections.iter().filter_map(|(id, c)| Some((*id, c.client?)));
        let out = to.filter_map(|(id, client)| Some(Out { to: id, bytes: entry?.for_peer(client) })).collect();
        Reply { store: Some(bytes), out }
    }

    fn log(&mut self, client: u64, n: u32, bytes: Arc<[u8]>) {
        self.state.seq += 1;
        if client != HOST {
            self.state.clients.insert(client, n);
        }
        self.log_bytes += bytes.len();
        self.log.push_back(Entry { seq: self.state.seq, client, n, bytes });
        while self.log.len() > LOG_LENGTH || self.log_bytes > LOG_BYTES && self.log.len() > 1 {
            let Some(old) = self.log.pop_front() else { break };
            self.log_bytes -= old.bytes.len();
        }
    }

    /// Make the document equal to another state of it, for example an older version.
    pub fn become_like(&mut self, other: &mut Opened) -> Result<Reply> {
        let mut blobs = std::mem::take(&mut self.doc.blobs);
        let mut old_blobs = std::mem::take(&mut other.document.blobs);
        let wanted: Vec<Arc<Node>> = other
            .document
            .nodes()
            .map(|node| Arc::new(other.origin.carry(node, &mut old_blobs, &self.origin, &mut blobs, &mut Same)))
            .collect();
        let stays: FxHashSet<Id> = wanted.iter().map(|n| n.id).collect();
        let gone: Vec<Arc<Node>> = self.doc.nodes().filter(|n| !stays.contains(&n.id)).cloned().collect();
        let pairs = wanted.iter().map(|n| (self.doc.get(n.id), Some(n))).chain(gone.iter().map(|n| (Some(n), None)));
        let edits = edits_for(pairs, &self.origin, &mut blobs);
        let pictures: Vec<Arc<[u8]>> = super::edit::pictures(&edits)
            .into_iter()
            .filter(|hash| self.origin.image(hash).is_none())
            .filter_map(|hash| other.origin.image(&hash))
            .collect();
        let body = pack(&edits, &pictures, &blobs, &self.origin);
        self.doc.blobs = blobs;
        let body = body?;
        if edits.is_empty() {
            return Ok(Reply::default());
        }
        self.apply(&body)?;
        Ok(self.publish(HOST, 0, body))
    }

    fn introduce(&self, connection: u32) -> Vec<Out> {
        let Some(known) = self.connections.get(&connection) else { return Vec::new() };
        let bytes = known.person(connection);
        self.connections.iter().filter(|(_, c)| c.client.is_some()).map(|(id, _)| Out { to: *id, bytes: bytes.clone() }).collect()
    }

    fn all_but(&self, connection: u32, message: &Message) -> Vec<Out> {
        let bytes: Arc<[u8]> = message.encode().into();
        self.connections.iter().filter(|(id, c)| **id != connection && c.client.is_some()).map(|(id, _)| Out { to: *id, bytes: bytes.clone() }).collect()
    }
}

impl Connection {
    fn person(&self, connection: u32) -> Arc<[u8]> {
        let Member { name, color, can_edit } = self.member.clone();
        Message::Person { connection, name, color, can_edit, state: self.state.clone() }.encode().into()
    }
}

impl Entry {
    /// The author has the change already.
    fn for_peer(&self, client: u64) -> Arc<[u8]> {
        if client == self.client { Message::Taken { seq: self.seq, n: self.n }.encode().into() } else { self.bytes.clone() }
    }
}
