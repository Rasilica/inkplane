use super::*;

fn add(doc: &mut Document, parent: Id, kind: Kind, name: &str) -> Id {
    doc.insert(Node { parent, ..Node::new(kind, name) }).unwrap()
}

fn page(doc: &Document) -> Id {
    doc.pages().next().unwrap().id
}

fn snapshot(doc: &Document) -> Vec<(Id, Id, Text, [f32; 2])> {
    doc.subtree(Id::ROOT)
        .into_iter()
        .map(|id| {
            let n = doc.get(id).unwrap();
            (id, n.parent, n.name.clone(), n.size)
        })
        .collect()
}

#[test]
fn nested_layers_move_in_front_and_undo_restores_everything() {
    let mut doc = Document::new();
    let p = page(&doc);
    let frame = add(&mut doc, p, Kind::Frame, "Frame");
    let inner = add(&mut doc, frame, Kind::Frame, "Inner");
    let a = add(&mut doc, inner, Kind::Rectangle, "A");
    let b = add(&mut doc, inner, Kind::Rectangle, "B");
    let before = snapshot(&doc);

    doc.place(b, inner, 0).unwrap();
    assert_eq!(doc.children(inner), [b, a]);
    doc.place(b, frame, 0).unwrap();
    assert_eq!(doc.children(frame), [b, inner]);
    doc.verify().unwrap();

    doc.undo();
    doc.undo();
    assert_eq!(snapshot(&doc), before);
    doc.redo();
    doc.redo();
    assert_eq!(doc.children(frame), [b, inner]);
    doc.verify().unwrap();
}

#[test]
fn a_failed_transaction_changes_nothing_and_leaves_no_history() {
    let mut doc = Document::new();
    let p = page(&doc);
    let frame = add(&mut doc, p, Kind::Frame, "Frame");
    let child = add(&mut doc, frame, Kind::Rectangle, "Child");
    let (before, depth, version) = (snapshot(&doc), doc.undo_depth(), doc.version());

    let result = doc.transact("Broken", |doc| {
        doc.update(child, |n| n.size = [5.0, 5.0])?;
        add(doc, frame, Kind::Text, "New");
        doc.remove(child)?;
        doc.place(frame, frame, 0)
    });

    assert!(result.is_err());
    assert_eq!(snapshot(&doc), before);
    assert_eq!((doc.undo_depth(), doc.version()), (depth, version));
    doc.verify().unwrap();
}

#[test]
fn deleting_a_frame_deletes_and_restores_its_subtree() {
    let mut doc = Document::new();
    let p = page(&doc);
    let frame = add(&mut doc, p, Kind::Frame, "Frame");
    let mut parent = frame;
    for depth in 0..30 {
        parent = add(&mut doc, parent, Kind::Group, &format!("Level {depth}"));
    }
    let before = snapshot(&doc);
    doc.remove(frame).unwrap();
    assert_eq!(doc.len(), 2);
    doc.undo();
    assert_eq!(snapshot(&doc), before);
    doc.verify().unwrap();
}

#[test]
fn cycles_leaf_parents_and_the_last_page_are_refused() {
    let mut doc = Document::new();
    let p = page(&doc);
    let outer = add(&mut doc, p, Kind::Frame, "Outer");
    let inner = add(&mut doc, outer, Kind::Frame, "Inner");
    let text = add(&mut doc, inner, Kind::Text, "Text");
    assert!(doc.place(outer, inner, 0).is_err());
    assert!(doc.place(inner, text, 0).is_err());
    assert!(doc.place(inner, Id::ROOT, 0).is_err());
    assert!(doc.remove(p).is_err());
    assert!(doc.remove(Id::ROOT).is_err());
    assert!(doc.insert(Node { parent: Id::new(9, 9), ..Node::default() }).is_err());
    doc.verify().unwrap();
}

#[test]
fn nesting_is_limited() {
    let mut doc = Document::new();
    let mut parent = page(&doc);
    let mut made = 0;
    while let Ok(id) = doc.insert(Node { parent, ..Node::new(Kind::Frame, "F") }) {
        parent = id;
        made += 1;
        assert!(made < 1000);
    }
    assert!(made > 200);
    doc.verify().unwrap();
}

#[test]
fn a_stream_of_edits_becomes_one_undo_step() {
    let mut doc = Document::new();
    let p = page(&doc);
    let rect = add(&mut doc, p, Kind::Rectangle, "Rect");
    let depth = doc.undo_depth();
    for step in 1..=60 {
        doc.update(rect, |n| n.transform = n.transform.moved_to(step.into(), 0.0)).unwrap();
    }
    doc.squash(depth);
    assert_eq!(doc.undo_depth(), depth + 1);
    doc.undo();
    assert_eq!(doc.get(rect).unwrap().transform.x(), 0.0);
    doc.redo();
    assert_eq!(doc.get(rect).unwrap().transform.x(), 60.0);
}

/// A document whose history is full.
fn worn() -> (Document, Id) {
    let mut doc = Document::new();
    let p = page(&doc);
    let rect = add(&mut doc, p, Kind::Rectangle, "Rect");
    for step in 0..HISTORY + 20 {
        doc.update(rect, |n| n.size = [step as f32, 1.0]).unwrap();
    }
    (doc, rect)
}

#[test]
fn opening_a_gesture_keeps_redo_visible_until_a_change_is_made() {
    let (mut doc, _) = worn();
    doc.undo().unwrap();
    let before = doc.kept();
    doc.hold();
    assert_eq!(doc.kept(), before);
    doc.hold();
    doc.release();
    assert_eq!(doc.kept(), before);
    doc.hold();
    doc.forget();
    doc.release();
    assert_eq!(doc.kept(), (0, 0));
}

#[test]
fn cancelling_a_preview_keeps_the_oldest_undo_even_when_history_is_full() {
    let (mut doc, id) = worn();
    let before = doc.kept();
    let depth = doc.hold();
    doc.update(id, |n| n.opacity = 0.5).unwrap();
    doc.undo().unwrap();
    doc.release();
    assert_eq!(doc.undo_depth(), depth);
    assert_eq!(doc.kept(), before);
}

#[test]
fn a_stream_of_edits_becomes_one_step_when_the_history_is_full() {
    let (mut doc, rect) = worn();
    let was = doc.get(rect).unwrap().size;
    let depth = doc.hold();
    for step in 1..=HISTORY + 9 {
        doc.update(rect, |n| n.opacity = 1.0 / step as f32).unwrap();
    }
    doc.squash(depth);
    doc.release();
    doc.undo();
    assert_eq!((doc.get(rect).unwrap().size, doc.get(rect).unwrap().opacity), (was, 1.0));
    assert_eq!(doc.undo_depth(), depth);
}

#[test]
fn active_drafts_and_the_document_never_allocate_the_same_id() {
    let mut doc = Document::new();
    let mut first = doc.fork();
    let mut second = doc.fork();
    let reserved = [second.new_id(), doc.new_id()];
    for _ in 0..=65_536 {
        let id = first.new_id();
        assert!(!reserved.contains(&id), "two drafts issued {id}");
    }
}

#[test]
fn rejoining_the_same_session_does_not_reuse_a_draft_id() {
    let mut doc = Document::new();
    let mut draft = doc.fork();
    let in_draft = draft.new_id();
    doc.set_session(doc.session());
    assert_ne!(doc.new_id(), in_draft);
}

#[test]
fn a_draft_does_not_reuse_override_keys_when_the_session_reaches_the_last_id() {
    let mut doc = Document::new();
    let page = page(&doc);
    for local in [1, u32::MAX] {
        let mut node = Node { id: Id::new(2, local), parent: page, ..Node::new(Kind::Rectangle, "template") };
        node.extra_mut().override_key = Some(Id::new(1, local));
        doc.insert(node).unwrap();
    }
    doc.set_session(1);
    let mut draft = doc.fork();
    for id in [doc.new_id(), draft.new_id()] {
        assert!(!doc.nodes().flat_map(|n| n.ids()).any(|used| used == id), "{id}");
    }
}

#[test]
fn reviewing_a_document_does_not_spend_layer_ids() {
    let mut doc = Document::new();
    let first = doc.new_id();
    for _ in 0..10 {
        drop(doc.fork());
    }
    assert_eq!(doc.new_id(), Id::new(first.session, first.local + 1));
}

#[test]
fn a_fork_forgets_nothing_it_did() {
    let (mut doc, _) = worn();
    let mut fork = doc.fork();
    let p = page(&fork);
    let made: Vec<Id> = (0..HISTORY + 9).map(|i| add(&mut fork, p, Kind::Rectangle, &i.to_string())).collect();
    fork.squash(0);
    assert_eq!(fork.last_step().unwrap().changes.len(), made.len());
}

#[test]
fn a_history_of_large_steps_is_shorter() {
    let mut doc = Document::new();
    let p = page(&doc);
    let ids: Vec<Id> = (0..1000).map(|i| add(&mut doc, p, Kind::Rectangle, &i.to_string())).collect();
    let paint = |doc: &mut Document, times: usize| {
        for step in 0..times {
            doc.transact("Paint", |doc| ids.iter().try_for_each(|id| doc.update(*id, |n| n.opacity = 1.0 / (step + 2) as f32))).unwrap();
        }
    };
    paint(&mut doc, 30);
    doc.trim(10_000);
    assert_eq!(doc.kept(), (10, 0));
    doc.trim(10);
    assert_eq!(doc.kept(), (1, 0), "the last step always stays");
    doc.undo().unwrap();
    assert_eq!((doc.kept(), doc.undo().is_none()), ((0, 1), true));
}

#[test]
fn undo_keeps_untouched_nodes_shared() {
    let mut doc = Document::new();
    let p = page(&doc);
    let ids: Vec<Id> = (0..1000).map(|i| add(&mut doc, p, Kind::Rectangle, &i.to_string())).collect();
    let untouched = doc.get(ids[5]).unwrap().clone();
    doc.update(ids[6], |n| n.opacity = 0.5).unwrap();
    assert_eq!(doc.last_step().unwrap().changes.len(), 1);
    assert!(Arc::ptr_eq(&untouched, doc.get(ids[5]).unwrap()));
}

#[test]
fn loading_keeps_orphans_and_cycles_reachable() {
    let node = |id: u32, parent: u32, kind| Node {
        id: Id::new(0, id),
        parent: if id == 0 { Id::NONE } else { Id::new(0, parent) },
        order: "!".into(),
        ..Node::new(kind, "n")
    };
    let nodes = vec![
        node(0, 0, Kind::Document),
        node(1, 0, Kind::Page),
        node(2, 99, Kind::Rectangle),
        node(3, 4, Kind::Frame),
        node(4, 3, Kind::Frame),
    ];
    let (doc, repaired) = Document::from_nodes(nodes.into_iter().map(Arc::new).collect(), Blobs::default()).unwrap();
    assert_eq!(repaired, [Id::new(0, 2), Id::new(0, 3)]);
    doc.verify().unwrap();
    assert_eq!(doc.len(), 5);
}

#[test]
fn new_ids_never_reuse_loaded_or_deleted_ids() {
    let mut doc = Document::new();
    let p = page(&doc);
    let a = add(&mut doc, p, Kind::Rectangle, "A");
    doc.remove(a).unwrap();
    let b = add(&mut doc, p, Kind::Rectangle, "B");
    assert_ne!(a, b);
    doc.undo();
    doc.undo();
    assert!(doc.get(a).is_some());
}
