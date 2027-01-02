//! A document several windows have open: this window's side of it, and the room for the others
//! when this window keeps it.

use super::Desk;
use crate::{
    doc::Result,
    fig::{self, Contents, Opened},
    sync::{Event, Member, Out, Peer, Room, State, Stored},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{io::Write, sync::Arc};

/// Layers named in one note at most.
const NAMED: usize = 50;

#[derive(Default)]
pub(super) struct Share {
    peer: Option<Peer>,
    room: Option<Room>,
}

/// What a step gives back: a note for the window, and messages to carry.
#[derive(Debug)]
pub struct Sent {
    pub note: Value,
    pub messages: Vec<Vec<u8>>,
}

impl Sent {
    /// The note and the messages, each after its length.
    pub fn pack(&self) -> Vec<u8> {
        let note = self.note.to_string().into_bytes();
        let mut out = Vec::new();
        for part in std::iter::once(&note).chain(&self.messages) {
            out.extend((part.len() as u32).to_le_bytes());
            out.extend(part);
        }
        out
    }

    fn unpack(data: &[u8]) -> Result<Self> {
        let mut parts = Vec::new();
        let mut rest = data;
        while !rest.is_empty() {
            let (len, tail) = rest.split_first_chunk::<4>().ok_or("the kept changes are damaged")?;
            let (part, tail) = tail.split_at_checked(u32::from_le_bytes(*len) as usize).ok_or("the kept changes are damaged")?;
            parts.push(part.to_vec());
            rest = tail;
        }
        let mut parts = parts.into_iter();
        let note = parts.next().ok_or("the kept changes are damaged")?;
        Ok(Self { note: read(&note)?, messages: parts.collect() })
    }
}

fn read<'a, T: Deserialize<'a>>(data: &'a [u8]) -> Result<T> {
    serde_json::from_slice(data).map_err(|e| e.to_string())
}

/// Numbers a page keeps in JSON, so they stay below 2^53.
#[derive(serde::Serialize, Deserialize)]
struct Numbers {
    client: u64,
    epoch: u64,
    seq: u64,
    session: u32,
    n: u32,
    waiting: Vec<u32>,
}

#[derive(Deserialize)]
struct Start {
    client: u64,
    #[serde(default)]
    epoch: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Guest {
    name: String,
    color: String,
    can_edit: bool,
}

impl Desk {
    /// One step of sharing the document. The messages in the answer go to the room, or, for
    /// steps of the room, to the connections the note lists in `to`.
    pub fn share_step(&mut self, step: &str, data: &[u8]) -> Result<Sent> {
        match step {
            "start" => {
                let Start { client, epoch } = read(data)?;
                self.share.peer = Some(Peer::new(&mut self.session.ed, client, epoch, 0));
                Ok(self.sent(Vec::new(), Vec::new()))
            }
            "resume" => {
                let kept = Sent::unpack(data)?;
                let Numbers { client, epoch, seq, session, n, waiting } = serde_json::from_value(kept.note).map_err(|e| e.to_string())?;
                if waiting.len() != kept.messages.len() {
                    return Err("the kept changes are damaged".into());
                }
                let stored = Stored { client, epoch, seq, session, n, waiting: waiting.into_iter().zip(kept.messages).collect() };
                self.share.peer = Some(Peer::resume(&mut self.session.ed, stored)?);
                Ok(self.sent(Vec::new(), Vec::new()))
            }
            "hello" => {
                let hello = self.peer()?.hello();
                Ok(self.sent(Vec::new(), vec![hello]))
            }
            "collect" => {
                let Self { share, session, .. } = self;
                let peer = share.peer.as_mut().ok_or(ALONE)?;
                let batch = peer.collect(&mut session.ed)?;
                Ok(self.sent(Vec::new(), batch.into_iter().collect()))
            }
            "receive" => self.receive(data),
            "here" => {
                let state = std::str::from_utf8(data).map_err(|e| e.to_string())?;
                let here = self.peer()?.here(state);
                Ok(self.sent(Vec::new(), here.into_iter().collect()))
            }
            "fetch" => {
                let fetch = self.peer()?.fetch();
                Ok(self.sent(Vec::new(), vec![fetch]))
            }
            "store" => self.store(),
            "stop" => {
                self.share = Share::default();
                self.session.ed.doc.freeze(false);
                Ok(Sent { note: Value::Null, messages: Vec::new() })
            }
            step => self.room_step(step, data),
        }
    }

    fn peer(&mut self) -> Result<&mut Peer> {
        self.share.peer.as_mut().ok_or_else(|| ALONE.into())
    }

    fn receive(&mut self, bytes: &[u8]) -> Result<Sent> {
        let Self { share, session, .. } = self;
        let peer = share.peer.as_mut().ok_or(ALONE)?;
        let mut out = Vec::new();
        let events = peer.receive(&mut session.ed, bytes, &mut out)?;
        let mut notes = Vec::new();
        for event in events {
            if let Event::File { seq, bytes } = event {
                self.share_reload(fig::open(Arc::new(bytes))?, seq, &mut out)?;
                notes.push(json!({"kind": "loaded"}));
            } else {
                notes.extend(self.note(event));
            }
        }
        self.session.settle();
        Ok(self.sent(notes, out))
    }

    fn note(&self, event: Event) -> Option<Value> {
        let ids = |ids: Vec<crate::id::Id>| ids.iter().take(NAMED).map(ToString::to_string).collect::<Vec<_>>();
        Some(match event {
            Event::Joined => json!({"kind": "joined"}),
            Event::Reload => json!({"kind": "reload"}),
            Event::Changed(_) => json!({"kind": "changed"}),
            Event::Overlap(list) => json!({"kind": "overlap", "ids": ids(list)}),
            Event::People => json!({"kind": "people"}),
            Event::Refused(reason) => json!({"kind": "refused", "reason": reason}),
            Event::File { .. } => return None,
        })
    }

    fn sent(&self, events: Vec<Value>, messages: Vec<Vec<u8>>) -> Sent {
        let mut note = json!({"events": events});
        if let Some(peer) = &self.share.peer {
            note["isJoined"] = peer.is_joined().into();
            note["isSettled"] = peer.is_settled().into();
            note["seq"] = peer.seq().into();
            note["canEdit"] = peer.can_edit().into();
            if events.iter().any(|e| matches!(e["kind"].as_str(), Some("people" | "joined"))) {
                note["people"] = peer.people().map(|(id, p)| json!({"id": id, "name": p.name, "color": p.color, "canEdit": p.can_edit, "state": p.state})).collect();
            }
        }
        Sent { note, messages }
    }

    /// Go on with the document loaded again as the room had it at `seq`. Messages to send are
    /// added to `out`.
    pub fn share_reload(&mut self, opened: Opened, seq: u64, out: &mut Vec<Vec<u8>>) -> Result<()> {
        let Self { share, session, .. } = self;
        let peer = share.peer.as_mut().ok_or(ALONE)?;
        peer.reload(&mut session.ed, opened, seq, out)?;
        self.session.forget_steps();
        self.session.settle();
        (self.drag, self.player) = (None, None);
        Ok(())
    }

    /// Like [`Desk::share_reload`], with the answer for the window.
    pub fn share_load(&mut self, opened: Opened, seq: u64) -> Result<Sent> {
        let mut out = Vec::new();
        self.share_reload(opened, seq, &mut out)?;
        Ok(self.sent(vec![json!({"kind": "loaded"})], out))
    }

    /// What has to be kept beside [`Desk::save_shared`] to go on after the window was closed.
    fn store(&mut self) -> Result<Sent> {
        let Self { share, session, .. } = self;
        let Stored { client, epoch, seq, session, n, waiting } = share.peer.as_mut().ok_or(ALONE)?.store(&mut session.ed)?;
        let (numbers, messages) = waiting.into_iter().unzip();
        let note = serde_json::to_value(Numbers { client, epoch, seq, session, n, waiting: numbers }).map_err(|e| e.to_string())?;
        Ok(Sent { note, messages })
    }

    /// Write the document as the room has it, without changes that are not confirmed.
    pub fn save_shared<W: Write>(&mut self, contents: Contents, out: W) -> Result<W> {
        let Self { share, session, .. } = self;
        share.peer.as_mut().ok_or(ALONE)?.save_shadow(&mut session.ed, contents, out)
    }

    // ── The room, when this window keeps it ───────────────────────────────

    fn room_step(&mut self, step: &str, data: &[u8]) -> Result<Sent> {
        if step == "room_open" {
            let Start { epoch, .. } = read(data)?;
            let ed = &self.session.ed;
            let state = State { epoch, ..State::default() };
            self.share.room = Some(Room::beside(&ed.doc, ed.origin.clone(), state));
            return Ok(Sent { note: Value::Null, messages: Vec::new() });
        }
        let room = self.share.room.as_mut().ok_or("this window keeps no room")?;
        match step {
            "room_enter" => {
                let Guest { name, color, can_edit } = read(data)?;
                let connection = room.enter(Member { name, color, can_edit });
                Ok(Sent { note: json!({"connection": connection}), messages: Vec::new() })
            }
            "room_leave" => Ok(carried(room.leave(read(data)?))),
            "room_receive" => {
                let (connection, message) = data.split_first_chunk::<4>().ok_or("the message has no sender")?;
                Ok(carried(room.receive(u32::from_le_bytes(*connection), message)?.out))
            }
            other => Err(format!("there is no step `{other}`")),
        }
    }
}

const ALONE: &str = "the document is not shared";

fn carried(out: Vec<Out>) -> Sent {
    let to: Vec<u32> = out.iter().map(|o| o.to).collect();
    Sent { note: json!({"to": to}), messages: out.into_iter().map(|o| o.bytes.to_vec()).collect() }
}
