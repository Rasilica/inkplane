use super::{Desk, Sent};
use crate::{api::Session, doc::Result, fig, text::Fonts};
use serde_json::{Value, json};
use std::{collections::VecDeque, sync::Arc};

/// Windows around a room kept by the first of them.
struct Party {
    desks: Vec<Desk>,
    connections: Vec<u32>,
    mail: VecDeque<(usize, Vec<u8>)>,
    notes: Vec<Vec<Value>>,
}

fn step(desk: &mut Desk, name: &str, args: Value) -> Sent {
    desk.share_step(name, args.to_string().as_bytes()).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn blank() -> Desk {
    let mut fonts = Fonts::new(false);
    fonts.add(include_bytes!("../../assets/fonts/Inter.ttf").to_vec());
    Desk::new(Session::blank(fonts))
}

impl Party {
    fn new() -> Self {
        let mut host = blank();
        host.ask("create_node", &json!({"type": "RECTANGLE", "name": "Box", "width": 100, "height": 50})).unwrap();
        step(&mut host, "room_open", json!({"client": 1, "epoch": 9}));
        step(&mut host, "start", json!({"client": 1, "epoch": 9}));
        let mut party = Self { desks: vec![host], connections: Vec::new(), mail: VecDeque::new(), notes: vec![Vec::new()] };
        party.greet(0, true);
        party
    }

    fn join(&mut self, can_edit: bool) -> usize {
        let at = self.desks.len();
        let mut desk = blank();
        step(&mut desk, "start", json!({"client": at + 1}));
        self.desks.push(desk);
        self.notes.push(Vec::new());
        self.greet(at, can_edit);
        at
    }

    fn greet(&mut self, at: usize, can_edit: bool) {
        let guest = json!({"name": format!("P{at}"), "color": "#FF0000", "canEdit": can_edit});
        let entered = step(&mut self.desks[0], "room_enter", guest);
        self.connections.push(entered.note["connection"].as_u64().unwrap() as u32);
        self.step(at, "hello", &[]).unwrap();
        self.rest();
    }

    /// Run a step and carry its messages to the room.
    fn step(&mut self, at: usize, name: &str, data: &[u8]) -> Result<()> {
        let sent = self.desks[at].share_step(name, data)?;
        for event in sent.note["events"].as_array().unwrap() {
            if event["kind"] == "reload" {
                let fetch = step(&mut self.desks[at], "fetch", Value::Null);
                self.post(at, fetch.messages);
            }
        }
        self.notes[at].push(sent.note);
        self.post(at, sent.messages);
        Ok(())
    }

    fn post(&mut self, at: usize, messages: Vec<Vec<u8>>) {
        for message in messages {
            let data = [&self.connections[at].to_le_bytes()[..], &message].concat();
            let reply = self.desks[0].share_step("room_receive", &data).unwrap();
            for (to, bytes) in reply.note["to"].as_array().unwrap().iter().zip(reply.messages) {
                let to = self.connections.iter().position(|c| to == *c).unwrap();
                self.mail.push_back((to, bytes));
            }
        }
    }

    fn rest(&mut self) {
        for at in 0..self.desks.len() {
            self.step(at, "collect", &[]).unwrap();
        }
        while let Some((to, bytes)) = self.mail.pop_front() {
            self.step(to, "receive", &bytes).unwrap();
        }
    }

    fn find(&mut self, at: usize, name: &str) -> Value {
        self.desks[at].ask("query_nodes", &json!({"name": name, "full": true})).unwrap()["nodes"][0].clone()
    }
}

#[test]
fn a_window_loads_the_document_and_edits_it_with_the_others() {
    let mut party = Party::new();
    let guest = party.join(true);
    let id = party.find(guest, "Box")["id"].clone();

    // A drag by the guest is followed by the host while it lasts.
    party.desks[guest].ask("set_selection", &json!({"ids": [id]})).unwrap();
    party.desks[guest].ask("gesture", &Value::Null).unwrap();
    party.desks[guest].ask("update_node", &json!({"id": id, "set": {"x": 40}})).unwrap();
    party.rest();
    assert_eq!(party.find(0, "Box")["x"], 40);
    party.desks[0].ask("update_node", &json!({"id": id, "set": {"opacity": 0.5}})).unwrap();
    party.rest();
    party.desks[guest].ask("update_node", &json!({"id": id, "set": {"x": 70}})).unwrap();
    party.desks[guest].ask("gesture_end", &json!({"keep": true})).unwrap();
    party.rest();
    for at in [0, guest] {
        let shown = party.find(at, "Box");
        assert_eq!((&shown["x"], &shown["opacity"]), (&json!(70), &json!(0.5)));
    }

    // Undo takes back the own change only.
    party.desks[guest].ask("undo", &Value::Null).unwrap();
    party.rest();
    let shown = party.find(0, "Box");
    assert_eq!((shown.get("x").unwrap_or(&json!(0)), &shown["opacity"]), (&json!(0), &json!(0.5)));
    assert_eq!(party.notes[guest].last().unwrap()["isSettled"], true);
}

#[test]
fn a_viewer_sees_changes_but_cannot_make_any() {
    let mut party = Party::new();
    let viewer = party.join(false);
    let id = party.find(viewer, "Box")["id"].clone();
    let refused = party.desks[viewer].ask("update_node", &json!({"id": id, "set": {"x": 5}}));
    assert!(refused.unwrap_err().contains("only view"));
    party.desks[viewer].ask("set_selection", &json!({"ids": [id]})).unwrap();
    party.desks[0].ask("update_node", &json!({"id": id, "set": {"x": 12}})).unwrap();
    party.rest();
    assert_eq!(party.find(viewer, "Box")["x"], 12);
}

#[test]
fn a_closed_window_goes_on_with_what_it_had_not_sent() {
    let mut party = Party::new();
    let guest = party.join(true);
    let id = party.find(guest, "Box")["id"].clone();
    party.desks[guest].ask("update_node", &json!({"id": id, "set": {"name": "Mine"}})).unwrap();
    let kept = step(&mut party.desks[guest], "store", Value::Null).pack();
    let file = party.desks[guest].save_shared(fig::Contents::Everything, std::io::Cursor::new(Vec::new())).unwrap().into_inner();
    party.desks[0].ask("update_node", &json!({"id": id, "set": {"x": 33}})).unwrap();
    party.rest();

    let opened = fig::open(Arc::new(file)).unwrap();
    assert!(opened.document.nodes().any(|n| &*n.name == "Box"), "the file holds the state of the room");
    let fonts = party.desks[guest].fonts();
    party.desks[guest] = Desk::new(Session::new(opened, fonts));
    party.desks[guest].share_step("resume", &kept).unwrap();
    party.desks[0].share_step("room_leave", party.connections[guest].to_string().as_bytes()).unwrap();
    let entered = step(&mut party.desks[0], "room_enter", json!({"name": "P1", "color": "#FF0000", "canEdit": true}));
    party.connections[guest] = entered.note["connection"].as_u64().unwrap() as u32;
    party.step(guest, "hello", &[]).unwrap();
    party.rest();
    for at in [0, guest] {
        assert_eq!(party.find(at, "Mine")["x"], 33);
    }
}

#[test]
fn edits_after_loading_the_document_again_are_sent() {
    let mut party = Party::new();
    let guest = party.join(true);
    let id = party.find(guest, "Box")["id"].clone();
    for x in 1..20 {
        party.desks[guest].ask("update_node", &json!({"id": id, "set": {"x": x}})).unwrap();
        party.rest();
    }
    let fetch = step(&mut party.desks[guest], "fetch", Value::Null);
    party.post(guest, fetch.messages);
    party.rest();
    party.desks[guest].ask("update_node", &json!({"id": id, "set": {"x": 99}})).unwrap();
    party.rest();
    assert_eq!(party.find(0, "Box")["x"], 99);
}

fn two_kept_changes() -> Sent {
    let mut desk = blank();
    step(&mut desk, "start", json!({"client": 42}));
    for name in ["첫 번째", "두 번째"] {
        desk.ask("create_node", &json!({"type": "RECTANGLE", "name": name})).unwrap();
        step(&mut desk, "collect", Value::Null);
    }
    let kept = step(&mut desk, "store", Value::Null);
    assert_eq!(kept.note["waiting"], json!([1, 2]));
    kept
}

#[test]
fn recovery_requires_one_body_for_every_number() {
    let mut kept = two_kept_changes();
    let last = kept.messages.pop().unwrap();
    assert!(blank().share_step("resume", &kept.pack()).is_err(), "a whole batch was removed");
    kept.messages.extend([last.clone(), last]);
    assert!(blank().share_step("resume", &kept.pack()).is_err(), "an extra batch was appended");
}

#[test]
fn recovery_rejects_duplicate_or_out_of_order_batches() {
    let mut kept = two_kept_changes();
    for numbers in [[1, 1], [2, 1], [0, 1], [1, 3]] {
        kept.note["waiting"] = json!(numbers);
        assert!(blank().share_step("resume", &kept.pack()).is_err(), "{numbers:?}");
    }
}

#[test]
fn damaged_input_is_an_error() {
    let mut desk = blank();
    for (name, data) in [("collect", &b""[..]), ("receive", b"x"), ("resume", b"\x05\0\0\0ab"), ("start", b"{}"), ("room_receive", b"1"), ("nothing", b"")] {
        assert!(desk.share_step(name, data).is_err(), "{name}");
    }
}
