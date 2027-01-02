//! The place of a language model at a document that people have open in windows.

use crate::{
    files::Result,
    hub::{Hub, small_random},
};
use inkplane_engine::{api::Session, sync::Peer};
use serde_json::{Value, json};
use std::sync::{Arc, mpsc::Receiver};

/// Layers shown to the others as being worked on.
const SHOWN: usize = 30;

pub struct Seat {
    hub: Arc<Hub>,
    peer: Peer,
    connection: u32,
    inbox: Receiver<Arc<[u8]>>,
    /// Version of the document up to which the others know what was worked on.
    told: u64,
}

impl Seat {
    pub fn new(session: &mut Session, name: String) -> Result<Self> {
        let hub = Hub::new(&session.ed.doc, session.ed.origin.clone(), name, false)?;
        let mut peer = Peer::new(&mut session.ed, small_random()?, hub.epoch(), 0);
        let (connection, inbox) = hub.enter("AI");
        hub.receive(connection, &peer.hello())?;
        let mut seat = Self { hub, peer, connection, inbox, told: session.ed.doc.version() };
        seat.sync(session)?;
        Ok(seat)
    }

    pub fn hub(&self) -> Arc<Hub> {
        self.hub.clone()
    }

    /// Send what changed here and take what changed elsewhere.
    pub fn sync(&mut self, session: &mut Session) -> Result<()> {
        let mine = session.ed.doc.changed_since(self.told);
        if let Some(batch) = self.peer.collect(&mut session.ed)? {
            let shown: Vec<String> = mine.iter().filter(|id| session.ed.doc.get(**id).is_some()).take(SHOWN).map(ToString::to_string).collect();
            self.hub.receive(self.connection, &batch)?;
            let state = json!({"page": session.page.to_string(), "selection": shown}).to_string();
            if let Some(here) = self.peer.here(&state) {
                self.hub.receive(self.connection, &here)?;
            }
        }
        while let Ok(bytes) = self.inbox.try_recv() {
            let mut out = Vec::new();
            self.peer.receive(&mut session.ed, &bytes, &mut out)?;
            for message in out {
                self.hub.receive(self.connection, &message)?;
            }
        }
        session.settle();
        self.told = session.ed.doc.version();
        Ok(())
    }

    /// Look at the page and layers a person has selected. Returns their name.
    pub fn follow(&self, session: &mut Session) -> Option<String> {
        let (_, person) = self.peer.people().last()?;
        let state: Value = serde_json::from_str(&person.state).ok()?;
        session.call("set_page", &json!({"id": state["page"]})).ok()?;
        let ids: Vec<&Value> = state["selection"].as_array()?.iter().filter(|id| session.call("get_node", &json!({"id": id, "depth": 0})).is_ok()).collect();
        session.call("set_selection", &json!({"ids": ids})).ok()?;
        Some(person.name.clone())
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.hub.leave(self.connection);
    }
}
