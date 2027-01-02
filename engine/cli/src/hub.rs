//! A document several windows have open at once. The copy that decides lives in this process.

use crate::files::Result;
use inkplane_engine::{
    doc::Document,
    fig::{Contents, Origin},
    sync::{Member, Out, Room, State},
};
use std::{
    collections::BTreeMap,
    io::Write,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        mpsc::{Receiver, Sender, channel},
    },
};

const COLORS: &[&str] = &["#8e4ec6", "#0091ff", "#30a46c", "#f76808", "#e93d82", "#12a594"];

pub struct Hub {
    room: Mutex<Room>,
    doors: Mutex<BTreeMap<u32, Sender<Arc<[u8]>>>>,
    changed: Condvar,
    pub name: String,
    /// Whether changes reach the file without being asked to.
    pub saves: bool,
    /// Last sequence written to disk, or None after a failed save.
    pub disk: Mutex<Option<u64>>,
}

/// Sixteen random digits, or a number a page can keep in JSON.
pub fn random() -> Result<u64> {
    getrandom::u64().map_err(|e| format!("there are no random numbers: {e}"))
}

pub fn small_random() -> Result<u64> {
    Ok(random()? >> 16 | 1)
}

impl Hub {
    pub fn new(doc: &Document, origin: Arc<Origin>, name: String, saves: bool) -> Result<Arc<Self>> {
        let state = State { epoch: small_random()?, ..State::default() };
        let room = Mutex::new(Room::beside(doc, origin, state));
        Ok(Arc::new(Self { room, doors: Mutex::default(), changed: Condvar::new(), name, saves, disk: Mutex::new(Some(0)) }))
    }

    /// The room. After a panic in another thread it still holds a whole document.
    fn room(&self) -> MutexGuard<'_, Room> {
        self.room.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn doors(&self) -> MutexGuard<'_, BTreeMap<u32, Sender<Arc<[u8]>>>> {
        self.doors.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn epoch(&self) -> u64 {
        self.room().state().epoch
    }

    /// Let somebody in. Messages for them arrive at the receiver.
    pub fn enter(&self, name: &str) -> (u32, Receiver<Arc<[u8]>>) {
        let mut room = self.room();
        let count = self.doors().len();
        let color = COLORS[count % COLORS.len()].to_owned();
        let connection = room.enter(Member { name: name.to_owned(), color, can_edit: true });
        let (send, receive) = channel();
        self.doors().insert(connection, send);
        (connection, receive)
    }

    pub fn leave(&self, connection: u32) {
        let mut room = self.room();
        self.doors().remove(&connection);
        let out = room.leave(connection);
        self.deliver(out);
    }

    pub fn receive(&self, connection: u32, bytes: &[u8]) -> Result<()> {
        let mut room = self.room();
        let reply = room.receive(connection, bytes)?;
        // The room stays locked, so everybody gets the changes in one order.
        self.deliver(reply.out);
        if reply.store.is_some() {
            self.changed.notify_all();
        }
        Ok(())
    }

    fn deliver(&self, out: Vec<Out>) {
        let doors = self.doors();
        for Out { to, bytes } in out {
            if let Some(door) = doors.get(&to) {
                // Whoever is gone gets removed by its own connection.
                let _ = door.send(bytes);
            }
        }
    }

    /// Wait until there are changes after `seq`.
    pub fn wait_for_changes(&self, seq: u64) {
        let room = self.room();
        drop(self.changed.wait_while(room, |room| room.seq() == seq));
    }

    pub fn seq(&self) -> u64 {
        self.room().seq()
    }

    /// The document as it is now, to be written while others go on.
    pub fn copy(&self) -> Snapshot {
        let (state, doc, origin) = self.room().snapshot();
        Snapshot { seq: state.seq, doc, origin }
    }
}

pub struct Snapshot {
    /// The last change it holds.
    pub seq: u64,
    pub doc: Document,
    pub origin: Arc<Origin>,
}

impl Snapshot {
    pub fn save<W: Write>(mut self, thumbnail: Option<Vec<u8>>, out: W) -> Result<W> {
        self.origin.save(&mut self.doc, thumbnail, Contents::Everything, out)
    }
}
