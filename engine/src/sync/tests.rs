use super::*;
use crate::{
    api::Session,
    doc::{Change, Document},
    fig::{self, Contents, Opened},
    id::Id,
    node::*,
    text::Fonts,
};
use serde_json::{Value, json};
use std::{collections::VecDeque, sync::Arc};

fn fonts() -> Fonts {
    let mut fonts = Fonts::new(false);
    fonts.add(include_bytes!("../../assets/fonts/Inter.ttf").to_vec());
    fonts
}

fn call(s: &mut Session, name: &str, args: Value) -> Value {
    s.call(name, &args).unwrap_or_else(|e| panic!("{name} {args}: {e}"))
}

/// A page with an auto layout list, a component with an instance, and a plain frame.
fn start() -> Vec<u8> {
    let mut s = Session::blank(fonts());
    let row = |name: &str| json!({"type": "FRAME", "name": name, "width": 100, "height": 20, "fills": "#EEEEEE"});
    call(&mut s, "create_node", json!({"type": "FRAME", "name": "List", "layoutMode": "VERTICAL", "itemSpacing": 10, "children": [row("A"), row("B"), row("C")]}));
    let button = call(&mut s, "create_node", json!({"type": "COMPONENT", "name": "Button", "x": 300, "width": 100, "height": 40, "children": [
        {"type": "TEXT", "name": "Label", "characters": "Save"}, {"type": "TEXT", "name": "Hint", "characters": "Now", "y": 20}]}));
    call(&mut s, "create_instance", json!({"component": button["id"], "x": 300, "y": 100}));
    call(&mut s, "create_node", json!({"type": "FRAME", "name": "Board", "x": 500, "width": 200, "height": 200}));
    file(&mut s)
}

fn file(s: &mut Session) -> Vec<u8> {
    let origin = s.ed.origin.clone();
    origin.save(&mut s.ed.doc, None, Contents::Everything, std::io::Cursor::new(Vec::new())).unwrap().into_inner()
}

fn open(bytes: &[u8]) -> Opened {
    fig::open(Arc::new(bytes.to_vec())).unwrap()
}

struct Window {
    s: Session,
    peer: Peer,
    connection: Option<u32>,
    inbox: VecDeque<Arc<[u8]>>,
    outbox: VecDeque<Vec<u8>>,
    seen: Vec<Event>,
    client: u64,
}

struct Net {
    room: Room,
    windows: Vec<Window>,
    journal: Vec<Vec<u8>>,
    base: Vec<u8>,
}

impl Net {
    fn new(count: usize) -> Self {
        let base = start();
        let room = Room::new(open(&base), State { epoch: 7, ..State::default() }, []).unwrap();
        let mut net = Self { room, windows: Vec::new(), journal: Vec::new(), base };
        for client in 1..=count as u64 {
            let mut s = Session::new(open(&net.base), fonts());
            let peer = Peer::new(&mut s.ed, client, 7, 0);
            net.windows.push(Window { s, peer, connection: None, inbox: VecDeque::new(), outbox: VecDeque::new(), seen: Vec::new(), client });
            net.connect(client as usize - 1);
        }
        net.settle();
        net
    }

    fn connect(&mut self, at: usize) {
        let w = &mut self.windows[at];
        let name = format!("P{}", w.client);
        w.connection = Some(self.room.enter(Member { name, color: "#FF0000".into(), can_edit: true }));
        w.outbox.push_back(w.peer.hello());
    }

    /// Break the connection. Messages under way are lost.
    fn cut(&mut self, at: usize) {
        let w = &mut self.windows[at];
        w.inbox.clear();
        w.outbox.clear();
        if let Some(connection) = w.connection.take() {
            let out = self.room.leave(connection);
            self.deliver(out);
        }
    }

    fn deliver(&mut self, out: Vec<Out>) {
        for Out { to, bytes } in out {
            if let Some(w) = self.windows.iter_mut().find(|w| w.connection == Some(to)) {
                w.inbox.push_back(bytes);
            }
        }
    }

    /// Move one message of a window to the room.
    fn send(&mut self, at: usize) -> bool {
        let w = &mut self.windows[at];
        let (Some(connection), Some(bytes)) = (w.connection, w.outbox.pop_front()) else { return false };
        let reply = self.room.receive(connection, &bytes).unwrap();
        self.journal.extend(reply.store.map(|b| b.to_vec()));
        self.deliver(reply.out);
        true
    }

    /// Let a window handle one message.
    fn read(&mut self, at: usize) -> bool {
        let w = &mut self.windows[at];
        let Some(bytes) = w.inbox.pop_front() else { return false };
        let mut out = Vec::new();
        let events = w.peer.receive(&mut w.s.ed, &bytes, &mut out).unwrap();
        for event in &events {
            match event {
                Event::Reload => out.push(w.peer.fetch()),
                Event::File { seq, bytes } => w.peer.reload(&mut w.s.ed, open(bytes), *seq, &mut out).unwrap(),
                _ => {}
            }
        }
        w.s.settle();
        w.seen.extend(events);
        if w.connection.is_some() {
            w.outbox.extend(out);
        }
        true
    }

    fn collect(&mut self, at: usize) {
        let w = &mut self.windows[at];
        if w.connection.is_some()
            && let Some(bytes) = w.peer.collect(&mut w.s.ed).unwrap()
        {
            w.outbox.push_back(bytes);
        }
    }

    fn settle(&mut self) {
        for at in 0..self.windows.len() {
            if self.windows[at].connection.is_none() {
                self.connect(at);
            }
        }
        for _ in 0..10_000 {
            let mut is_quiet = true;
            for at in 0..self.windows.len() {
                self.collect(at);
                while self.send(at) || self.read(at) {
                    is_quiet = false;
                }
            }
            if is_quiet {
                return;
            }
        }
        panic!("messages never end");
    }

    fn check(&self) {
        self.room.doc.verify().unwrap();
        for w in &self.windows {
            assert!(w.peer.is_settled());
            w.s.ed.doc.verify().unwrap();
            equal(&w.s.ed.doc, &self.room.doc, &format!("window {}", w.client));
            assert_eq!(w.peer.repairs, 0, "window {}", w.client);
        }
    }

    fn call(&mut self, at: usize, name: &str, args: Value) -> Value {
        call(&mut self.windows[at].s, name, args)
    }

    fn named(&self, at: usize, name: &str) -> Id {
        self.windows[at].s.ed.doc.nodes().find(|n| &*n.name == name).unwrap_or_else(|| panic!("no {name}")).id
    }
}

fn equal(a: &Document, b: &Document, what: &str) {
    let ids = |d: &Document| {
        let mut ids: Vec<Id> = d.nodes().map(|n| n.id).collect();
        ids.sort_unstable();
        ids
    };
    assert_eq!(ids(a), ids(b), "{what}");
    for node in a.nodes() {
        let other = b.get(node.id).unwrap();
        let fields = crate::fields::diff(node, other, None, &mut Default::default());
        assert!(fields.is_empty(), "{what}: {} {} differs in {fields:?}", node.id, node.name);
        assert_eq!(a.children(node.id), b.children(node.id), "{what}");
    }
}

#[test]
fn changes_of_different_fields_of_a_layer_both_stay() {
    let mut net = Net::new(2);
    let board = net.named(0, "Board").to_string();
    net.call(0, "update_node", json!({"id": board, "set": {"fills": "#FF0000"}}));
    net.call(1, "update_node", json!({"id": board, "set": {"opacity": 0.5, "name": "Mood"}}));
    net.settle();
    net.check();
    let node = net.room.doc.get(net.named(0, "Mood")).unwrap();
    assert_eq!((node.opacity, node.fills[0].color), (0.5, Rgba([1.0, 0.0, 0.0, 1.0])));
}

#[test]
fn the_later_write_to_a_field_wins_and_its_author_is_told() {
    let mut net = Net::new(2);
    let board = net.named(0, "Board").to_string();
    net.call(0, "update_node", json!({"id": board, "set": {"opacity": 0.1}}));
    net.call(1, "update_node", json!({"id": board, "set": {"opacity": 0.2}}));
    for at in [0, 1] {
        net.collect(at);
        net.send(at);
    }
    net.settle();
    net.check();
    assert_eq!(net.room.doc.get(board.parse().unwrap()).unwrap().opacity, 0.2);
    let told = |w: &Window| w.seen.iter().any(|e| matches!(e, Event::Overlap(_)));
    assert_eq!([told(&net.windows[0]), told(&net.windows[1])], [false, true]);
}

#[test]
fn an_undo_leaves_what_others_did_meanwhile() {
    let mut net = Net::new(2);
    let board = net.named(0, "Board").to_string();
    net.call(0, "update_node", json!({"id": board, "set": {"opacity": 0.1}}));
    net.settle();
    net.call(1, "update_node", json!({"id": board, "set": {"name": "Mood"}}));
    net.settle();
    net.windows[0].s.call("undo", &json!({})).unwrap();
    net.settle();
    net.check();
    let node = net.room.doc.get(board.parse().unwrap()).unwrap().clone();
    assert_eq!((node.opacity, &*node.name), (1.0, "Mood"));
    net.windows[0].s.call("redo", &json!({})).unwrap();
    net.settle();
    net.check();
    let node = net.room.doc.get(board.parse().unwrap()).unwrap();
    assert_eq!((node.opacity, &*node.name), (0.1, "Mood"));
}

#[test]
fn an_undo_after_a_conflict_returns_what_the_other_person_had_set() {
    for steps in [1, 2] {
        let mut net = Net::new(2);
        let id = net.named(0, "Board");
        let set = |net: &mut Net, at: usize, set: Value| net.call(at, "update_node", json!({"id": id.to_string(), "set": set}));
        set(&mut net, 1, json!({"x": 510}));
        net.settle();
        net.cut(1);
        if steps == 2 {
            set(&mut net, 1, json!({"x": 10, "fills": "#00FF00"}));
        }
        set(&mut net, 1, json!({"x": 25, "y": 70, "name": "Mine", "width": 125, "fills": "#0000FF"}));
        set(&mut net, 0, json!({"x": 40, "name": "Theirs", "width": 199, "fills": "#FF0000", "opacity": 0.5}));
        net.settle();
        net.check();
        let now = |net: &Net| {
            let n = net.room.doc.get(id).unwrap();
            (n.transform.x(), n.transform.y(), n.name.to_string(), n.size[0], n.fills[0].color, n.opacity)
        };
        let mine = (25.0, 70.0, "Mine".to_owned(), 125.0, Rgba([0.0, 0.0, 1.0, 1.0]), 0.5);
        let theirs = (40.0, 0.0, "Theirs".to_owned(), 199.0, Rgba([1.0, 0.0, 0.0, 1.0]), 0.5);
        assert_eq!(now(&net), mine);
        for _ in 0..2 {
            for (name, end) in [("undo", &theirs), ("redo", &mine)] {
                for _ in 0..steps {
                    net.call(1, name, json!({}));
                }
                net.settle();
                net.check();
                assert_eq!(&now(&net), end, "{name}, {steps} steps");
            }
        }
        // The older step must not overwrite the rebased position.
        for _ in 0..=steps {
            net.call(1, "undo", json!({}));
        }
        net.settle();
        net.check();
        assert_eq!(now(&net).0, 40.0);
    }
}

#[test]
fn going_back_and_forth_keeps_a_later_value_of_somebody_else() {
    let mut net = Net::new(2);
    let id = net.named(0, "Board");
    for (at, opacity) in [(0, 0.1), (1, 0.7)] {
        net.call(at, "update_node", json!({"id": id.to_string(), "set": {"opacity": opacity}}));
        net.settle();
    }
    for (name, opacity) in [("undo", 0.7), ("redo", 0.7)] {
        net.call(0, name, json!({}));
        net.settle();
        net.check();
        assert_eq!(net.room.doc.get(id).unwrap().opacity, opacity, "{name}");
    }
}

#[test]
fn shared_history_only_reverts_fields_still_owned() {
    let mut net = Net::new(2);
    let id = net.named(0, "Board");
    for (at, set) in [(0, json!({"x":25,"opacity":0.4})), (1, json!({"x":99}))] {
        net.call(at, "update_node", json!({"id": id.to_string(), "set": set}));
        net.settle();
    }
    net.call(0, "undo", json!({}));
    net.settle();
    let node = net.room.doc.get(id).unwrap();
    assert_eq!((node.transform.x(), node.opacity), (99.0, 1.0));
    net.call(1, "update_node", json!({"id": id.to_string(), "set":{"opacity":0.9}}));
    net.settle();
    net.call(0, "redo", json!({}));
    net.settle();
    net.check();
    assert_eq!(net.room.doc.get(id).unwrap().opacity, 0.9);
}

#[test]
fn an_undo_in_a_list_somebody_else_changed_since_arranges_it_again() {
    let mut net = Net::new(2);
    let (list, a, b, c) = (net.named(0, "List"), net.named(0, "A"), net.named(0, "B"), net.named(0, "C"));
    for (at, id, height) in [(0, a, 40), (1, c, 50)] {
        net.call(at, "update_node", json!({"id": id.to_string(), "set": {"height": height}}));
        net.settle();
    }
    for (name, height) in [("undo", 20.0), ("redo", 40.0), ("undo", 20.0)] {
        net.call(0, name, json!({}));
        net.settle();
        net.check();
        let doc = &net.room.doc;
        let (size, top) = (|id: Id| doc.get(id).unwrap().size[1], |id: Id| doc.get(id).unwrap().transform.y() as f32);
        assert_eq!([size(a), top(b), top(c), size(list)], [height, height + 10.0, height + 40.0, height + 90.0], "{name}");
    }
}

#[test]
fn an_undone_deletion_returns_the_layers_as_others_left_them() {
    let mut net = Net::new(2);
    let (list, a, b) = (net.named(0, "List"), net.named(0, "A"), net.named(0, "B"));
    net.cut(1);
    net.call(1, "delete_node", json!({"ids": [list.to_string()]}));
    net.call(0, "update_node", json!({"id": a.to_string(), "set": {"name": "Renamed"}}));
    net.call(0, "delete_node", json!({"ids": [b.to_string()]}));
    let made = net.call(0, "create_node", json!({"type": "FRAME", "parent": list.to_string(), "width": 100, "height": 20, "children": [{"type": "RECTANGLE", "name": "Inside"}]}));
    net.settle();
    net.check();
    assert!(net.room.doc.get(list).is_none());
    net.call(1, "undo", json!({}));
    net.settle();
    net.check();
    let doc = &net.room.doc;
    let made: Id = made["id"].as_str().unwrap().parse().unwrap();
    assert_eq!((&*doc.get(a).unwrap().name, doc.get(b).is_none(), doc.children(made).len()), ("Renamed", true, 1));
}

#[test]
fn moves_into_each_other_do_not_end_in_a_circle() {
    let mut net = Net::new(2);
    let (list, board) = (net.named(0, "List").to_string(), net.named(0, "Board").to_string());
    net.call(0, "move_node", json!({"id": list, "parent": board}));
    net.call(1, "move_node", json!({"id": board, "parent": list}));
    net.settle();
    net.check();
    assert_eq!(net.room.doc.get(list.parse().unwrap()).unwrap().parent.to_string(), board);
}

#[test]
fn components_put_into_each_other_do_not_end_in_a_circle() {
    let mut net = Net::new(2);
    let button = net.named(0, "Button").to_string();
    let card = net.call(0, "create_node", json!({"type": "COMPONENT", "name": "Card", "width": 200, "height": 200}))["id"].clone();
    net.settle();
    net.call(0, "create_instance", json!({"component": card, "parent": button, "set": {"name": "Inner card"}}));
    net.call(1, "create_instance", json!({"component": button, "parent": card, "set": {"name": "Inner button"}}));
    net.settle();
    net.check();
    let doc = &net.room.doc;
    assert!(doc.nodes().all(|n| doc.shown_in_itself(n.id).is_none()));
    let kinds = ["Inner card", "Inner button"].map(|name| doc.get(doc.get(net.named(0, name)).unwrap().parent).unwrap().kind);
    assert_eq!(kinds, [Kind::Component, Kind::Page], "the later one goes to the page");
    net.call(1, "update_node", json!({"id": card, "set": {"opacity": 0.5}}));
}

#[test]
fn a_layer_made_in_a_deleted_frame_goes_with_it() {
    let mut net = Net::new(3);
    let board = net.named(0, "Board").to_string();
    net.call(0, "delete_node", json!({"ids": [board]}));
    net.collect(0);
    net.send(0);
    let made = net.call(1, "create_node", json!({"type": "RECTANGLE", "parent": board}))["id"].clone();
    net.call(2, "update_node", json!({"id": board, "set": {"opacity": 0.3}}));
    net.settle();
    net.check();
    assert!(net.room.doc.get(made.as_str().unwrap().parse().unwrap()).is_none());
    net.windows[0].s.call("undo", &json!({})).unwrap();
    net.settle();
    net.check();
    assert!(net.room.doc.get(board.parse().unwrap()).is_some());
}

#[test]
fn a_list_two_people_change_at_once_is_arranged_for_both() {
    let mut net = Net::new(2);
    for (at, name) in [(0, "A"), (1, "B")] {
        let id = net.named(at, name).to_string();
        net.call(at, "update_node", json!({"id": id, "set": {"height": 50}}));
        net.collect(at);
    }
    net.settle();
    net.check();
    let top = |name: &str| net.room.doc.get(net.named(0, name)).unwrap().transform.affine().translation().y;
    assert_eq!([top("A"), top("B"), top("C")], [0.0, 60.0, 120.0]);
}

#[test]
fn two_people_fill_in_the_same_instance() {
    let mut net = Net::new(2);
    let instance = net.windows[0].s.ed.doc.nodes().find(|n| n.kind == Kind::Instance).unwrap().id;
    for (at, name, text) in [(0, "Label", "저장"), (1, "Hint", "지금")] {
        let inner = net.call(at, "query_nodes", json!({"name": name, "in": instance.to_string(), "insideInstances": true}))["nodes"][0]["id"].clone();
        net.call(at, "set_text", json!({"id": inner, "text": text}));
        net.collect(at);
    }
    net.settle();
    net.check();
    let found = net.call(0, "query_nodes", json!({"type": "TEXT", "in": instance.to_string(), "insideInstances": true}));
    let texts: Vec<_> = found["nodes"].as_array().unwrap().iter().map(|n| n["characters"].as_str().unwrap().to_owned()).collect();
    assert_eq!(texts, ["저장", "지금"]);
}

#[test]
fn work_without_a_connection_arrives_later() {
    let mut net = Net::new(2);
    let board = net.named(0, "Board").to_string();
    net.cut(0);
    for i in 0..5 {
        net.call(0, "create_node", json!({"type": "RECTANGLE", "name": format!("Offline {i}"), "parent": board}));
    }
    net.call(1, "update_node", json!({"id": board, "set": {"name": "Mood"}}));
    net.settle();
    net.check();
    assert_eq!(net.room.doc.children(board.parse().unwrap()).len(), 5);
    assert_eq!(&*net.windows[0].s.ed.doc.get(board.parse().unwrap()).unwrap().name, "Mood");
}

#[test]
fn a_batch_whose_confirmation_was_lost_is_not_applied_twice() {
    let mut net = Net::new(2);
    let board = net.named(0, "Board").to_string();
    net.call(0, "update_node", json!({"id": board, "set": {"opacity": 0.1}}));
    net.collect(0);
    net.send(0);
    net.cut(0);
    net.call(1, "update_node", json!({"id": board, "set": {"opacity": 0.9}}));
    net.settle();
    net.check();
    assert_eq!(net.room.doc.get(board.parse().unwrap()).unwrap().opacity, 0.9);
}

#[test]
fn a_room_goes_on_from_its_journal_and_an_older_version_returns() {
    let mut net = Net::new(2);
    let board = net.named(0, "Board").to_string();
    net.call(0, "update_node", json!({"id": board, "set": {"opacity": 0.1}}));
    net.call(1, "create_node", json!({"type": "TEXT", "characters": "Hi", "parent": board}));
    net.settle();
    let again = Room::new(open(&net.base), State { epoch: 7, ..State::default() }, net.journal.clone()).unwrap();
    equal(&again.doc, &net.room.doc, "journal");
    assert_eq!(again.state().clients, net.room.state().clients);

    let reply = net.room.become_like(&mut open(&net.base)).unwrap();
    net.deliver(reply.out);
    net.settle();
    net.check();
    equal(&net.room.doc, &open(&net.base).document, "older version");
}

#[test]
fn a_window_closed_without_connection_keeps_its_work() {
    let mut net = Net::new(2);
    let board = net.named(0, "Board").to_string();
    net.cut(0);
    net.call(0, "update_node", json!({"id": board, "set": {"opacity": 0.1}}));
    net.call(0, "delete_node", json!({"ids": [net.named(0, "List").to_string()]}));
    let w = &mut net.windows[0];
    let stored = w.peer.store(&mut w.s.ed).unwrap();
    w.s = Session::new(open(&net.base), fonts());
    w.peer = Peer::resume(&mut w.s.ed, stored).unwrap();
    assert_eq!(w.s.ed.doc.get(board.parse().unwrap()).unwrap().opacity, 0.1);
    net.settle();
    net.check();
    assert_eq!(net.room.doc.get(board.parse().unwrap()).unwrap().opacity, 0.1);
}

#[test]
fn recovery_with_a_broken_body_preserves_the_open_document() {
    let mut s = Session::new(open(&start()), fonts());
    let at = s.ed.doc.blobs.put(b"existing vector data");
    let session = s.ed.doc.session();
    let invalid = Stored { client: 9, session: 81, n: 1, waiting: vec![(1, vec![255])], ..Stored::default() };
    assert!(Peer::resume(&mut s.ed, invalid).is_err());
    assert_eq!(s.ed.doc.blobs.get(at).map(|b| b.as_ref()), Some(&b"existing vector data"[..]));
    assert_eq!(s.ed.doc.session(), session);
    assert!(!s.ed.doc.is_shared());
}

#[test]
fn recovery_only_installs_images_after_the_last_batch_decodes() {
    let mut net = Net::new(1);
    let hash = add_picture(&mut net);
    let w = &mut net.windows[0];
    let mut stored = w.peer.store(&mut w.s.ed).unwrap();
    stored.n += 1;
    stored.waiting.push((stored.n, vec![255]));
    let mut other = Session::new(open(&net.base), fonts());
    assert!(Peer::resume(&mut other.ed, stored).is_err());
    assert!(other.ed.origin.image(&hash).is_none());
}

#[test]
fn recovery_replays_the_unconfirmed_suffix_with_its_image() {
    let mut net = Net::new(2);
    let id = net.named(0, "Board").to_string();
    net.call(0, "update_node", json!({"id": id, "set": {"x": 75}}));
    net.settle();
    let (_, base) = net.room.save(Contents::Everything).unwrap();
    net.cut(0);
    let hash = add_picture(&mut net);
    let w = &mut net.windows[0];
    w.peer.collect(&mut w.s.ed).unwrap();
    call(&mut w.s, "update_node", json!({"id": id, "set": {"name": "다시 연결"}}));
    let stored = w.peer.store(&mut w.s.ed).unwrap();
    assert_eq!((stored.n, stored.waiting.len()), (3, 2));
    w.s = Session::new(open(&base), fonts());
    w.peer = Peer::resume(&mut w.s.ed, stored).unwrap();
    assert!(w.s.ed.origin.image(&hash).is_some());
    net.settle();
    net.check();
    assert_eq!(net.room.seq(), 3);
    assert_eq!(net.named(1, "다시 연결").to_string(), id);
    assert!(net.windows[1].s.ed.origin.image(&hash).is_some());
}

#[test]
fn a_failed_reload_keeps_local_changes_for_the_next_attempt() {
    let mut net = Net::new(2);
    let id = net.named(0, "Board");
    net.call(0, "update_node", json!({"id": id.to_string(), "set": {"name": "미전송"}}));
    let w = &mut net.windows[0];
    w.peer.fetch();
    let mut incompatible = open(&net.base);
    incompatible.origin.schema = crate::kiwi::Schema::read(&[0]).unwrap();
    let mut out = Vec::new();
    assert!(w.peer.reload(&mut w.s.ed, incompatible, 0, &mut out).is_err());
    assert!(out.is_empty());
    assert_eq!(&*w.s.ed.doc.get(id).unwrap().name, "미전송");
    w.peer.reload(&mut w.s.ed, open(&net.base), 0, &mut out).unwrap();
    assert_eq!(out.len(), 1);
    w.outbox.extend(out);
    net.settle();
    net.check();
    assert_eq!(net.named(1, "미전송"), id);
    assert_eq!(net.room.seq(), 1);
}

#[test]
fn a_viewer_changes_nothing() {
    let mut net = Net::new(2);
    let board = net.named(0, "Board").to_string();
    let connection = net.windows[0].connection.unwrap();
    let out = net.room.allow(connection, false);
    net.deliver(out);
    net.call(0, "update_node", json!({"id": board, "set": {"opacity": 0.1}}));
    net.settle();
    net.check();
    assert_eq!(net.room.doc.get(board.parse().unwrap()).unwrap().opacity, 1.0);
    assert!(net.windows[0].seen.iter().any(|e| matches!(e, Event::Refused(_))));
}

fn add_picture(net: &mut Net) -> String {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(4, 4, image::Rgb([9, 9, 9])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let hash = net.windows[0].s.ed.origin.add_image(png.get_ref()).to_string();
    net.call(0, "create_node", json!({"type": "RECTANGLE", "fills": [{"type": "IMAGE", "image": hash}]}));
    hash
}

#[test]
fn a_failed_encoding_can_be_retried_with_its_picture() {
    let mut net = Net::new(2);
    let hash = add_picture(&mut net);
    let w = &mut net.windows[0];
    let bytes = w.s.ed.origin.image(&hash).unwrap();
    let missing = crate::kiwi::Schema::read(&[0]).unwrap();
    let schema = std::mem::replace(&mut Arc::get_mut(&mut w.s.ed.origin).unwrap().schema, missing);
    assert!(w.peer.collect(&mut w.s.ed).unwrap_err().contains("NodeChange"));
    assert!(w.peer.store(&mut w.s.ed).is_err(), "unencodable changes cannot be marked as stored");
    Arc::get_mut(&mut w.s.ed.origin).unwrap().schema = schema;
    net.settle();
    net.check();
    assert_eq!(net.room.seq(), 1);
    assert_eq!(net.windows[1].s.ed.origin.image(&hash).as_deref(), Some(bytes.as_ref()));
    net.settle();
    assert_eq!(net.room.seq(), 1);
}

#[test]
fn a_picture_reaches_the_others() {
    let mut net = Net::new(2);
    let hash = add_picture(&mut net);
    net.settle();
    net.check();
    assert!(net.windows[1].s.ed.origin.image(&hash).is_some());
}

/// Numbers that are the same on every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % sides
    }

    fn pick(&mut self, from: &[Id]) -> Option<String> {
        (!from.is_empty()).then(|| from[self.roll(from.len())].to_string())
    }
}

fn anything(s: &mut Session, dice: &mut Dice) {
    let doc = &s.ed.doc;
    let page = doc.pages().find(|p| !p.extra.page.as_ref().is_some_and(|i| i.internal)).unwrap().id;
    let all: Vec<Id> = doc.subtree(page).into_iter().skip(1).collect();
    let into: Vec<Id> = all.iter().copied().filter(|id| doc.get(*id).is_some_and(|n| n.is_container())).chain([page]).collect();
    let (id, parent) = (dice.pick(&all), dice.pick(&into).unwrap());
    let number = dice.roll(100);
    let mode = ["NONE", "HORIZONTAL", "VERTICAL"][number % 3];
    let (name, args) = match (dice.roll(14), id) {
        (0, _) => ("create_node", json!({"type": "RECTANGLE", "name": format!("R{number}"), "parent": parent, "x": number, "fills": "#3366FF"})),
        (1, _) => ("create_node", json!({"type": "FRAME", "name": format!("F{number}"), "parent": parent, "layoutMode": mode, "children": [{"type": "TEXT", "characters": format!("글자 {number}")}]})),
        (2, Some(id)) => ("move_node", json!({"id": id, "parent": parent, "index": number % 4})),
        (3, Some(id)) => ("update_node", json!({"id": id, "set": {"x": number, "y": number}})),
        (4, Some(id)) => ("update_node", json!({"id": id, "set": {"opacity": number as f32 / 100.0, "name": format!("N{number}")}})),
        (5, Some(id)) => ("update_node", json!({"id": id, "set": {"fills": format!("#0000{number:02}")}})),
        (6, Some(id)) => ("update_node", json!({"id": id, "set": {"width": number + 1, "height": number + 1}})),
        (7, Some(id)) if number < 50 => ("delete_node", json!({"ids": [id]})),
        (8, Some(id)) => ("duplicate_node", json!({"id": id})),
        (9, Some(id)) => ("group", json!({"ids": [id]})),
        (10, _) => ("undo", json!({})),
        (11, _) => ("redo", json!({})),
        (12, Some(id)) => ("create_component", json!({"id": id})),
        (13, Some(id)) => ("set_auto_layout", json!({"id": id, "layoutMode": "HORIZONTAL", "itemSpacing": number % 9})),
        _ => return,
    };
    // Many of these do not fit the layer they hit.
    let _ = s.call(name, &args);
}

#[test]
fn copies_end_up_equal_whatever_happens() {
    let rounds = std::env::var("ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(12);
    for seed in 0..rounds {
        let mut dice = Dice(seed * 7919 + 1);
        let mut net = Net::new(3);
        for _ in 0..150 {
            let at = dice.roll(3);
            match dice.roll(12) {
                0..5 => anything(&mut net.windows[at].s, &mut dice),
                5..7 => net.collect(at),
                7..9 => drop(net.send(at)),
                9..11 => drop(net.read(at)),
                _ if net.windows[at].connection.is_none() => net.connect(at),
                _ => match dice.roll(8) {
                    0..2 => net.cut(at),
                    2 if net.windows[at].peer.is_joined() => {
                        let w = &mut net.windows[at];
                        w.outbox.push_back(w.peer.fetch());
                    }
                    _ => {}
                },
            }
        }
        net.settle();
        net.check();
        let again = Room::new(open(&net.base), State { epoch: 7, ..State::default() }, net.journal.clone()).unwrap();
        equal(&again.doc, &net.room.doc, &format!("journal of round {seed}"));
    }
}

#[test]
fn a_room_that_began_anew_takes_unsent_changes() {
    let mut net = Net::new(2);
    let board = net.named(0, "Board").to_string();
    for n in 1..5 {
        net.call(0, "update_node", json!({"id": board, "set": {"x": n * 100}}));
        net.settle();
    }
    [0, 1].into_iter().for_each(|at| net.cut(at));
    net.call(0, "update_node", json!({"id": board, "set": {"name": "Unsent"}}));
    let w = &mut net.windows[0];
    w.peer.collect(&mut w.s.ed).unwrap();
    net.call(0, "update_node", json!({"id": board, "set": {"opacity": 0.5}}));
    // Only the file is left of the old room.
    let (_, file) = net.room.save(Contents::Everything).unwrap();
    net.room = Room::new(open(&file), State { epoch: 8, ..State::default() }, []).unwrap();
    net.settle();
    net.check();
    let node = net.room.doc.get(board.parse().unwrap()).unwrap();
    assert_eq!((&*node.name, node.opacity), ("Unsent", 0.5));
}

#[test]
fn a_wrong_receipt_does_not_drop_the_first_waiting_edit() {
    let mut net = Net::new(2);
    let board = net.named(0, "Board").to_string();
    net.call(0, "update_node", json!({"id": board, "set": {"name": "Still waiting"}}));
    net.collect(0);
    let w = &mut net.windows[0];
    let wrong = wire::Message::Taken { seq: 1, n: 2 }.encode();
    assert!(w.peer.receive(&mut w.s.ed, &wrong, &mut Vec::new()).is_err());
    assert!(!w.peer.is_settled());
    net.cut(0);
    net.settle();
    net.check();
    assert_eq!(net.room.seq(), 1);
    assert_eq!(net.named(1, "Still waiting").to_string(), board);
}

#[test]
fn damaged_messages_are_errors() {
    let mut net = Net::new(1);
    let board = net.named(0, "Board").to_string();
    net.call(0, "update_node", json!({"id": board, "set": {"opacity": 0.1, "fills": "#FF0000"}}));
    let w = &mut net.windows[0];
    let good = w.peer.collect(&mut w.s.ed).unwrap().unwrap();
    let connection = w.connection.unwrap();
    let mut dice = Dice(5);
    for _ in 0..500 {
        let mut bad = good.clone();
        let at = dice.roll(bad.len());
        bad[at] = dice.roll(256) as u8;
        bad.truncate(bad.len() - dice.roll(3));
        let _ = net.room.receive(connection, &bad);
        net.room.doc.verify().unwrap();
    }
}

#[test]
fn merging_a_change_of_everything_gives_the_same_layers() {
    let mut s = Session::new(open(&start()), fonts());
    let before: Vec<Arc<Node>> = s.ed.doc.nodes().cloned().collect();
    let board = s.ed.doc.nodes().find(|n| &*n.name == "Board").unwrap().id.to_string();
    let set = json!({"fills": [{"type": "GRADIENT_LINEAR", "stops": [{"position": 0, "color": "#FF0000"}, {"position": 1, "color": "#0000FF"}]}],
        "strokes": "#00FF00", "strokeWeight": 3, "cornerRadius": 8, "effects": [{"type": "GLASS", "radius": 4}], "layoutMode": "VERTICAL", "padding": 5,
        "clipsContent": false, "maxWidth": 300, "blendMode": "MULTIPLY", "rotation": 30});
    call(&mut s, "update_node", json!({"id": board, "set": set}));
    call(&mut s, "create_component", json!({"id": board}));
    let mut blobs = std::mem::take(&mut s.ed.doc.blobs);
    let pairs = before.iter().map(|n| (Some(n), s.ed.doc.get(n.id)));
    let edits = edits_for(pairs, &s.ed.origin, &mut blobs);
    let body = wire::pack(&edits, &[], &blobs, &s.ed.origin).unwrap();
    let Opened { mut document, origin, .. } = open(&start());
    let mut own = std::mem::take(&mut document.blobs);
    let read = wire::unpack(&body, &mut own, &origin).unwrap();
    let changes: Vec<Change> = merge(&mut document, &mut own, &origin, &read);
    assert!(!changes.is_empty());
    let id: Id = board.parse().unwrap();
    let (a, b) = (s.ed.doc.get(id).unwrap(), document.get(id).unwrap());
    let fields = crate::fields::diff(a, b, None, &mut Default::default());
    assert!(fields.is_empty(), "{fields:?}");
}

#[test]
fn what_a_script_did_beside_a_shared_document_reaches_everybody() {
    let mut net = Net::new(3);
    let bytes = file(&mut net.windows[0].s);
    let lent = net.windows[0].s.ed.doc.lend_ids();
    let mut copy = Session::new(open(&bytes), fonts());
    let apart = Apart::new(&mut copy.ed, lent);
    let list = net.named(0, "List").to_string();
    call(&mut copy, "create_node", json!({"type": "FRAME", "name": "Scripted", "parent": list, "width": 100, "height": 20}));
    call(&mut copy, "update_node", json!({"id": list, "set": {"itemSpacing": 30}}));

    net.call(1, "update_node", json!({"id": list, "set": {"name": "Named by another"}}));
    net.call(2, "create_node", json!({"type": "RECTANGLE", "name": "Beside"}));
    net.settle();
    let body = apart.changes(&mut copy.ed).unwrap();
    assert!(bring_in(&mut net.windows[0].s.ed, "Script", &body).unwrap() > 1);
    net.settle();
    net.check();
    let seen = net.call(2, "get_node", json!({"id": list, "depth": 1}));
    assert_eq!([&seen["name"], &seen["itemSpacing"]], [&json!("Named by another"), &json!(30)]);
    assert_eq!(seen["children"].as_array().unwrap().len(), 4);

    net.call(0, "undo", Value::Null);
    net.settle();
    net.check();
    let seen = net.call(1, "get_node", json!({"id": list, "depth": 1}));
    assert_eq!((&seen["name"], seen["children"].as_array().unwrap().len()), (&json!("Named by another"), 3));
}

#[test]
fn undo_creation_preserves_a_collaborators_work() {
    for action in ["alone", "add", "rename"] {
        let mut net = Net::new(2);
        net.call(0, "create_node", json!({"type":"FRAME","name":"Shared","children":[{"type":"RECTANGLE","name":"Original"}]}));
        net.settle();
        let frame = net.named(1, "Shared");
        let child = net.named(1, "Original");
        if action == "add" {
            net.call(1, "create_node", json!({"type":"RECTANGLE","name":"Added","parent":frame.to_string()}));
        } else if action == "rename" {
            net.call(1, "update_node", json!({"id":child.to_string(),"set":{"name":"Edited"}}));
        }
        net.settle();
        for command in ["undo", "redo"] {
            net.call(0, command, json!({}));
            net.settle();
            net.check();
            let doc = &net.room.doc;
            assert_eq!(doc.get(frame).is_some(), action != "alone" || command == "redo", "{action} {command}");
            if action == "add" {
                assert_eq!(doc.get(net.named(1, "Added")).unwrap().parent, frame);
            } else if action == "rename" {
                assert_eq!(&*doc.get(child).unwrap().name, "Edited");
            }
        }
    }
}

#[test]
fn an_undone_creation_goes_although_the_list_around_it_was_arranged_since() {
    for kind in ["RECTANGLE", "ELLIPSE", "STAR", "LINE", "TEXT", "FRAME", "INSTANCE"] {
        let mut net = Net::new(2);
        let (list, a, main) = (net.named(0, "List"), net.named(0, "A"), net.named(0, "Button"));
        let (name, mut args) = match kind {
            "INSTANCE" => ("create_instance", json!({"component": main.to_string(), "set": {"layoutSizingHorizontal": "FILL"}})),
            "TEXT" => ("create_node", json!({"type": kind, "characters": "a text that wraps in a narrow list"})),
            "FRAME" => ("create_node", json!({"type": kind, "height": 30, "children": [{"type": "RECTANGLE", "width": 9, "height": 9, "constraints": {"horizontal": "SCALE", "vertical": "MIN"}}]})),
            _ => ("create_node", json!({"type": kind, "width": 20, "height": if kind == "LINE" { 0 } else { 20 }})),
        };
        args["parent"] = json!(list.to_string());
        if kind != "INSTANCE" {
            args["layoutSizingHorizontal"] = json!("FILL");
        }
        let made: Id = net.call(0, name, args)["id"].as_str().unwrap().parse().unwrap();
        net.settle();
        let was = net.room.doc.get(made).unwrap().clone();
        net.call(1, "update_node", json!({"id": a.to_string(), "set": {"width": 300, "height": 40}}));
        net.settle();
        let now = net.room.doc.get(made).unwrap();
        assert!(now.transform != was.transform && now.size != was.size, "{kind}");
        net.call(0, "undo", json!({}));
        net.settle();
        net.check();
        assert!(net.room.doc.get(made).is_none(), "{kind}");
        assert_eq!(net.room.doc.get(list).unwrap().size[1], 100.0, "{kind}");
    }
}

#[test]
fn a_creation_undone_without_connection_returns_with_the_work_of_others() {
    let mut net = Net::new(2);
    net.call(0, "create_node", json!({"type": "FRAME", "name": "Shared", "children": [{"type": "RECTANGLE", "name": "Original", "fills": "#FF0000"}]}));
    net.settle();
    let (frame, child) = (net.named(1, "Shared"), net.named(1, "Original"));
    net.cut(0);
    net.call(0, "undo", json!({}));
    net.call(1, "create_node", json!({"type": "FRAME", "name": "Added", "parent": frame.to_string(), "children": [{"type": "RECTANGLE"}]}));
    net.call(1, "update_node", json!({"id": child.to_string(), "set": {"name": "Edited"}}));
    let added = net.named(1, "Added");
    net.collect(1);
    while net.send(1) || net.read(1) {}
    net.settle();
    net.check();
    assert!(net.room.doc.get(frame).is_none() && net.room.doc.get(added).is_none());
    net.call(0, "redo", json!({}));
    net.settle();
    net.check();
    let doc = &net.room.doc;
    assert_eq!((doc.children(frame), doc.children(added).len(), &*doc.get(child).unwrap().name), (&[child, added][..], 1, "Edited"));
}

#[test]
fn undo_group_moves_the_original_child_out_before_removal() {
    let mut net = Net::new(2);
    let board = net.named(0, "Board");
    let parent = net.room.doc.get(board).unwrap().parent;
    net.call(0, "group", json!({"ids":[board.to_string()]}));
    net.settle();
    let group = net.room.doc.get(board).unwrap().parent;
    assert_ne!(group, parent);
    net.call(0, "undo", json!({}));
    net.settle();
    net.check();
    assert_eq!(net.room.doc.get(board).unwrap().parent, parent);
    assert!(net.room.doc.get(group).is_none());
}
