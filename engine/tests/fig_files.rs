//! Opens, saves and reopens files. Private samples are read only when `INKPLANE_FIG_SAMPLES`
//! names them, separated by `:`; only counts are printed.

use inkplane_engine::{
    doc::Document,
    fig::{self, Contents, Opened, Origin},
    id::Id,
    kiwi,
    node::{Kind, Lens, Node, Paint, Rgba},
};
use std::{path::PathBuf, sync::Arc};

fn samples() -> Vec<PathBuf> {
    let mut list = vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/card.fig")];
    if let Ok(more) = std::env::var("INKPLANE_FIG_SAMPLES") {
        list.extend(more.split(':').filter(|p| !p.is_empty()).map(PathBuf::from));
    }
    list
}

fn open(path: &PathBuf) -> Opened {
    fig::open(Arc::new(std::fs::File::open(path).unwrap())).unwrap()
}

fn save(opened: &mut Opened) -> Vec<u8> {
    opened.origin.save(&mut opened.document, None, Contents::Everything, Vec::new()).unwrap()
}

fn records(opened: &mut Opened) -> Vec<(Id, kiwi::Fields)> {
    let ids = opened.document.subtree(Id::ROOT);
    let mut blobs = opened.document.blobs.clone();
    ids.into_iter()
        .map(|id| (id, opened.origin.record(opened.document.get(id).unwrap(), &mut blobs)))
        .collect()
}

#[test]
fn an_unedited_document_saves_every_record_unchanged() {
    for path in samples() {
        let mut first = open(&path);
        first.document.verify().unwrap();
        for node in first.document.nodes() {
            let raw = first.origin.raw_fields(node.raw.as_ref().unwrap()).unwrap();
            let mut blobs = first.document.blobs.clone();
            let again = first.origin.record(node, &mut blobs);
            assert_eq!(raw, again, "{}", node.id);
        }
        let bytes = save(&mut first);
        let mut second = fig::open(Arc::new(bytes)).unwrap();
        assert_eq!(first.document.len(), second.document.len());
        assert_eq!(first.document.blobs.len(), second.document.blobs.len());
        assert!(records(&mut first) == records(&mut second));
        assert_eq!(first.origin.image_names().len(), second.origin.image_names().len());
        println!("{} nodes, {} blobs", second.document.len(), second.document.blobs.len());
    }
}

#[test]
fn a_light_copy_opens_over_the_file_it_was_made_from() {
    let mut first = fig::Opened { document: Document::new(), origin: Origin::blank(), repaired: Vec::new() };
    let old = first.origin.add_image(b"an old picture");
    let base = Arc::new(save(&mut first));
    let mut edited = fig::open(base.clone()).unwrap();
    let new = edited.origin.add_image(b"a new picture");
    let light = |opened: &mut Opened| Arc::new(opened.origin.save(&mut opened.document, None, Contents::Changes, Vec::new()).unwrap());
    let copy = light(&mut edited);
    let alone = fig::open(copy.clone()).unwrap();
    assert!(alone.origin.image(&old).is_none() && alone.origin.image(&new).is_some());
    let mut both = fig::open_over(copy, base.clone()).unwrap();
    // A copy of the copy still has the new picture, and a full save has everything once.
    let again = fig::open_over(light(&mut both), base).unwrap();
    assert_eq!(again.origin.image(&new).as_deref(), Some(&b"a new picture"[..]));
    let whole = fig::open(Arc::new(save(&mut both))).unwrap();
    assert_eq!(whole.origin.image_names().len(), 2);
    assert_eq!(whole.origin.image(&old).as_deref(), Some(&b"an old picture"[..]));
}

#[test]
fn an_edit_changes_only_its_fields() {
    for path in samples() {
        let mut opened = open(&path);
        let target = opened
            .document
            .nodes()
            .filter(|n| matches!(n.kind, Kind::Frame | Kind::Rectangle))
            .map(|n| n.id)
            .min()
            .unwrap();
        let before = records(&mut opened);
        let red = Rgba([1.0, 0.0, 0.0, 1.0]);
        opened
            .document
            .update(target, |n| {
                n.fills = Arc::from([Paint::solid(red)]);
                n.opacity = 0.5;
            })
            .unwrap();
        let bytes = save(&mut opened);
        let mut again = fig::open(Arc::new(bytes)).unwrap();
        let after = records(&mut again);
        for ((id, a), (_, b)) in before.iter().zip(&after) {
            if *id != target {
                assert!(a == b, "{id} changed");
                continue;
            }
            for (key, value) in a.iter().filter(|(k, _)| !matches!(*k, "fillPaints" | "opacity")) {
                assert_eq!(b.get(key), Some(value), "{key}");
            }
        }
        let node = again.document.get(target).unwrap();
        assert_eq!((node.opacity, node.fills.len(), node.fills[0].color), (0.5, 1, red));
        opened.document.undo();
        assert!(records(&mut opened) == before);
    }
}

#[test]
fn a_new_document_round_trips() {
    let mut document = Document::new();
    let page = document.pages().next().unwrap().id;
    let mut frame = Node::new(Kind::Frame, "화면");
    frame.parent = page;
    frame.size = [390.0, 844.0];
    frame.corners = [8.0, 8.0, 0.0, 0.0];
    let frame = document.insert(frame).unwrap();
    let mut group = Node::new(Kind::Group, "묶음");
    group.parent = frame;
    let group = document.insert(group).unwrap();
    document.update(group, |n| n.extra_mut().lens = Lens { magnification: 1.5, saturation: 1.2 }).unwrap();
    let image = {
        let mut text = Node::new(Kind::Text, "제목");
        text.parent = group;
        text.extra_mut().text = Some(Arc::new(inkplane_engine::node::TextBlock {
            characters: "안녕하세요 😀".into(),
            ..Default::default()
        }));
        document.insert(text).unwrap()
    };
    let origin = Origin::blank();
    let hash = origin.add_image(b"not a real image");
    let mut opened = Opened { document, origin, repaired: vec![] };
    let bytes = save(&mut opened);
    let again = fig::open(Arc::new(bytes)).unwrap();
    assert_eq!(again.origin.image(&hash).unwrap().as_ref(), b"not a real image");
    for id in [frame, group, image, page] {
        let (a, b) = (opened.document.get(id).unwrap(), again.document.get(id).unwrap());
        let mut b = Node::clone(b);
        b.raw = None;
        assert_eq!(**a, b);
    }
}

#[test]
fn damaged_files_return_errors() {
    let good = std::fs::read(&samples()[0]).unwrap();
    assert!(fig::open(Arc::new(Vec::new())).is_err());
    assert!(fig::open(Arc::new(b"PK\x03\x04 nonsense".to_vec())).is_err());
    for cut in (0..good.len()).step_by(good.len() / 60 + 1) {
        assert!(fig::open(Arc::new(good[..cut].to_vec())).is_err());
    }
    // Flipped bytes may still open, but must never panic or hang.
    for at in (0..good.len()).step_by(good.len() / 400 + 1) {
        let mut bad = good.clone();
        bad[at] ^= 0x5a;
        let _ = fig::open(Arc::new(bad));
    }
}

#[test]
fn shapes_that_were_replaced_are_not_saved() {
    use inkplane_engine::{api::Session, text::Fonts};
    use serde_json::json;
    let mut session = Session::blank(Fonts::new(false));
    let point = |x: u32, y: u32| json!({"x": x, "y": y});
    let shape = |x| json!({"vertices": [point(0, 0), point(x, 10), point(5, 40)], "segments": [{"start": 0, "end": 1}, {"start": 1, "end": 2}]});
    let made = session.call("create_node", &json!({"type": "VECTOR", "vectorNetwork": shape(20)})).unwrap();
    for x in 0..300 {
        session.call("update_node", &json!({"id": made["id"], "set": {"vectorNetwork": shape(30 + x)}})).unwrap();
    }
    let origin = session.ed.origin.clone();
    let bytes = origin.save(&mut session.ed.doc, None, Contents::Everything, Vec::new()).unwrap();
    let mut again = Session::new(fig::open(Arc::new(bytes)).unwrap(), Fonts::new(false));
    let full = again.ed.doc.blobs.iter().filter(|b| !b.is_empty()).count();
    assert!(full < 10, "{full} shapes");
    let network = again.call("get_vector", &json!({"id": made["id"]})).unwrap();
    assert!(network.to_string().contains("329"), "{network}");
}

#[test]
fn a_room_that_becomes_what_it_is_changes_nothing() {
    use inkplane_engine::sync::{Room, State};
    for path in samples() {
        let mut room = Room::new(open(&path), State { epoch: 1, ..State::default() }, []).unwrap();
        let reply = room.become_like(&mut open(&path)).unwrap();
        assert_eq!(reply.store.map_or(0, |change| change.len()), 0);
    }
}
