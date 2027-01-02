use super::*;

pub struct Desk {
    pub ed: Editor,
    pub page: Id,
}

pub const RED: Rgba = Rgba([1.0, 0.0, 0.0, 1.0]);
pub const BLUE: Rgba = Rgba([0.0, 0.0, 1.0, 1.0]);

pub fn fill(color: Rgba) -> Paints {
    [Paint::solid(color)].into()
}

fn hug(axis: Axis, gap: f32, pad: f32) -> Option<Arc<Stack>> {
    Some(Arc::new(Stack { axis, gap, padding: [pad; 4], hug_primary: true, hug_counter: true, ..Stack::default() }))
}

impl Desk {
    pub fn new() -> Self {
        let mut fonts = Fonts::new(false);
        fonts.add(include_bytes!("../../assets/fonts/Inter.ttf").to_vec());
        let ed = Editor::blank(fonts);
        let page = ed.doc.pages().next().unwrap().id;
        Self { ed, page }
    }

    pub fn add(&mut self, parent: Id, kind: Kind, [x, y, w, h]: [f32; 4], edit: impl FnOnce(&mut Node)) -> Id {
        let transform = Matrix([1.0, 0.0, x, 0.0, 1.0, y]);
        let mut node = Node { parent, transform, size: [w, h], ..Node::new(kind, "") };
        edit(&mut node);
        self.ed.edit("add", |tx| tx.insert(node)).unwrap()
    }

    pub fn text(&mut self, parent: Id, content: &str) -> Id {
        self.add(parent, Kind::Text, [0.0, 0.0, 10.0, 10.0], |n| {
            n.name = "Label".into();
            let block = TextBlock { characters: content.into(), resize: TextResize::WidthAndHeight, ..TextBlock::default() };
            n.extra_mut().text = Some(Arc::new(block));
        })
    }

    pub fn instance(&mut self, parent: Id, main: Id) -> Id {
        let source = self.ed.doc.get(main).unwrap().clone();
        self.add(parent, Kind::Instance, [0.0; 4], |n| {
            crate::scene::adopt(n, None, &source);
            n.extra_mut().instance = Some(Arc::new(Instance { main, scale: 1.0, ..Instance::default() }));
        })
    }

    pub fn set(&mut self, id: Id, edit: impl FnOnce(&mut Node)) {
        self.ed.edit("set", |tx| tx.update(id, edit)).unwrap();
    }

    pub fn say(&mut self, id: Id, content: &str) {
        self.set(id, |n| crate::scene::set_characters(n.text_mut().unwrap(), &content.into()));
    }

    pub fn get(&mut self, id: Id) -> Arc<Node> {
        self.ed.scene.node(&self.ed.doc, id).unwrap()
    }

    pub fn kids(&mut self, id: Id) -> Vec<Id> {
        self.ed.scene.children(&self.ed.doc, id)
    }

    /// x, y, width and height.
    pub fn at(&mut self, id: Id) -> [f32; 4] {
        let n = self.get(id);
        [n.transform.x() as f32, n.transform.y() as f32, n.size[0], n.size[1]]
    }
}

#[test]
fn a_longer_text_grows_its_frame_and_pushes_what_follows() {
    let mut d = Desk::new();
    let row = d.add(d.page, Kind::Frame, [10.0, 10.0, 1.0, 1.0], |n| n.stack = hug(Axis::Horizontal, 8.0, 0.0));
    let button = d.add(row, Kind::Frame, [0.0, 0.0, 1.0, 1.0], |n| n.stack = hug(Axis::Horizontal, 0.0, 12.0));
    let label = d.text(button, "Go");
    let next = d.add(row, Kind::Rectangle, [0.0, 0.0, 20.0, 20.0], |_| {});
    let before = d.at(label)[2];
    assert_eq!(d.at(button)[2], before + 24.0);
    assert_eq!(d.at(next)[0], before + 24.0 + 8.0);
    d.say(label, "Go somewhere else");
    let after = d.at(label)[2];
    assert!(after > before + 60.0);
    assert_eq!(d.at(button)[2], after + 24.0);
    assert_eq!(d.at(next)[0], after + 24.0 + 8.0);
    assert_eq!(d.at(row)[2], after + 24.0 + 8.0 + 20.0);
    // The page position of the outer frame is the user's.
    assert_eq!(d.at(row)[..2], [10.0, 10.0]);
}

#[test]
fn one_undo_takes_back_an_edit_with_everything_it_moved() {
    let mut d = Desk::new();
    let row = d.add(d.page, Kind::Frame, [0.0; 4], |n| n.stack = hug(Axis::Vertical, 8.0, 4.0));
    let label = d.text(row, "a");
    let next = d.add(row, Kind::Rectangle, [0.0, 0.0, 20.0, 20.0], |_| {});
    let before: Vec<_> = [row, label, next].map(|id| d.at(id)).into();
    d.say(label, "a\nb\nc");
    assert_ne!(d.at(next), before[2]);
    d.ed.undo().unwrap();
    assert_eq!([row, label, next].map(|id| d.at(id)).to_vec(), before);
    d.ed.redo().unwrap();
    assert_ne!(d.at(next), before[2]);
    d.ed.doc.verify().unwrap();
}

#[test]
fn hiding_removing_and_reordering_close_the_gap() {
    let mut d = Desk::new();
    let row = d.add(d.page, Kind::Frame, [0.0; 4], |n| n.stack = hug(Axis::Horizontal, 10.0, 0.0));
    let [a, b, c] = [10.0, 20.0, 30.0].map(|w| d.add(row, Kind::Rectangle, [0.0, 0.0, w, 10.0], |_| {}));
    assert_eq!([a, b, c].map(|id| d.at(id)[0]), [0.0, 20.0, 50.0]);
    d.set(b, |n| n.visible = false);
    assert_eq!((d.at(c)[0], d.at(row)[2]), (20.0, 50.0));
    d.set(b, |n| n.visible = true);
    d.ed.edit("order", |tx| tx.place(c, row, 0)).unwrap();
    assert_eq!([c, a, b].map(|id| d.at(id)[0]), [0.0, 40.0, 60.0]);
    d.ed.edit("remove", |tx| tx.remove(a)).unwrap();
    assert_eq!((d.at(b)[0], d.at(row)[2]), (40.0, 60.0));
}

#[test]
fn moving_a_layer_between_frames_updates_both() {
    let mut d = Desk::new();
    let one = d.add(d.page, Kind::Frame, [0.0; 4], |n| n.stack = hug(Axis::Horizontal, 0.0, 0.0));
    let two = d.add(d.page, Kind::Frame, [0.0, 100.0, 1.0, 1.0], |n| n.stack = hug(Axis::Horizontal, 0.0, 0.0));
    let a = d.add(one, Kind::Rectangle, [0.0, 0.0, 10.0, 10.0], |_| {});
    let b = d.add(one, Kind::Rectangle, [0.0, 0.0, 30.0, 10.0], |_| {});
    let c = d.add(two, Kind::Rectangle, [0.0, 0.0, 5.0, 10.0], |_| {});
    d.ed.edit("move", |tx| tx.place(a, two, 1)).unwrap();
    assert_eq!((d.at(one)[2], d.at(b)[0]), (30.0, 0.0));
    assert_eq!((d.at(two)[2], d.at(c)[0], d.at(a)[0]), (15.0, 0.0, 5.0));
}

#[test]
fn resizing_a_frame_applies_constraints_and_stops_hugging() {
    let mut d = Desk::new();
    let frame = d.add(d.page, Kind::Frame, [0.0, 0.0, 100.0, 100.0], |_| {});
    let right = d.add(frame, Kind::Rectangle, [80.0, 0.0, 10.0, 10.0], |n| n.constraints[0] = Constraint::Max);
    let wide = d.add(frame, Kind::Rectangle, [10.0, 50.0, 80.0, 10.0], |n| n.constraints[0] = Constraint::Stretch);
    d.ed.edit("size", |tx| tx.resize(frame, [200.0, 100.0])).unwrap();
    assert_eq!((d.at(right)[0], d.at(wide)[2]), (180.0, 180.0));
    let row = d.add(d.page, Kind::Frame, [0.0; 4], |n| n.stack = hug(Axis::Horizontal, 0.0, 0.0));
    d.add(row, Kind::Rectangle, [0.0, 0.0, 10.0, 10.0], |_| {});
    d.ed.edit("size", |tx| tx.resize(row, [90.0, 10.0])).unwrap();
    assert_eq!(d.at(row), [0.0, 0.0, 90.0, 10.0]);
    let stack = d.get(row).stack.clone().unwrap();
    assert!(!stack.hug_primary && stack.hug_counter);
}

#[test]
fn a_child_placed_in_the_same_edit_is_not_moved_again() {
    let mut d = Desk::new();
    let frame = d.add(d.page, Kind::Frame, [0.0, 0.0, 100.0, 100.0], |_| {});
    let child = d.add(frame, Kind::Rectangle, [80.0, 0.0, 10.0, 10.0], |n| n.constraints[0] = Constraint::Max);
    d.ed.edit("both", |tx| {
        tx.resize(frame, [200.0, 100.0])?;
        tx.update(child, |n| n.transform = Matrix::at(5.0, 5.0))
    })
    .unwrap();
    assert_eq!(d.at(child)[..2], [5.0, 5.0]);
}

#[test]
fn a_group_keeps_around_its_children_and_goes_with_the_last() {
    let mut d = Desk::new();
    let group = d.add(d.page, Kind::Group, [10.0, 10.0, 10.0, 10.0], |_| {});
    let a = d.add(group, Kind::Rectangle, [0.0, 0.0, 10.0, 10.0], |_| {});
    let b = d.add(group, Kind::Rectangle, [40.0, 20.0, 10.0, 10.0], |_| {});
    assert_eq!(d.at(group), [10.0, 10.0, 50.0, 30.0]);
    d.set(a, |n| n.transform = Matrix::at(-5.0, 0.0));
    assert_eq!(d.at(group), [5.0, 10.0, 55.0, 30.0]);
    assert_eq!((d.at(a)[0], d.at(b)[0]), (0.0, 45.0));
    d.ed.edit("size", |tx| tx.resize(group, [110.0, 30.0])).unwrap();
    assert_eq!((d.at(a)[2], d.at(b)[0]), (20.0, 90.0));
    d.ed.edit("remove", |tx| tx.remove(a).and_then(|()| tx.remove(b))).unwrap();
    assert!(d.ed.doc.get(group).is_none());
    d.ed.undo();
    assert_eq!(d.at(group)[2], 110.0);
}

#[test]
fn a_resized_text_wraps_and_its_frame_follows() {
    let mut d = Desk::new();
    let col = d.add(d.page, Kind::Frame, [0.0; 4], |n| n.stack = hug(Axis::Vertical, 0.0, 0.0));
    let label = d.text(col, "several words that will wrap");
    let line = d.at(label)[3];
    d.ed.edit("size", |tx| tx.resize(label, [60.0, line])).unwrap();
    assert_eq!(d.get(label).text().unwrap().resize, TextResize::Height);
    assert!(d.at(label)[3] >= line * 3.0, "{:?}", d.at(label));
    assert_eq!(d.at(col)[2..], d.at(label)[2..]);
}

/// A component with a padded label, and an instance of it beside a rectangle in a row.
pub fn button() -> (Desk, Id, Id, Id, Id) {
    let mut d = Desk::new();
    let main = d.add(d.page, Kind::Component, [0.0, 200.0, 1.0, 1.0], |n| {
        n.stack = hug(Axis::Horizontal, 0.0, 10.0);
        n.fills = fill(RED);
        n.extra_mut().component = Some(Arc::default());
    });
    let label = d.text(main, "OK");
    let row = d.add(d.page, Kind::Frame, [0.0; 4], |n| n.stack = hug(Axis::Horizontal, 5.0, 0.0));
    let instance = d.instance(row, main);
    let after = d.add(row, Kind::Rectangle, [0.0, 0.0, 10.0, 10.0], |_| {});
    (d, main, label, instance, after)
}

#[test]
fn instances_follow_their_component() {
    let (mut d, main, label, instance, after) = button();
    assert_eq!(d.at(instance)[2..], d.at(main)[2..]);
    d.set(main, |n| n.fills = fill(BLUE));
    assert_eq!(d.get(instance).fills[0].color, BLUE);
    d.say(label, "A longer label");
    assert_eq!(d.at(instance)[2], d.at(main)[2]);
    assert_eq!(d.at(after)[0], d.at(main)[2] + 5.0);
    let inner = d.kids(instance)[0];
    assert_eq!(&*d.get(inner).text().unwrap().characters, "A longer label");
    d.ed.undo();
    assert_eq!(d.at(after)[0], d.at(main)[2] + 5.0);
}

#[test]
fn an_instance_keeps_its_own_changes_when_the_component_changes() {
    let (mut d, main, label, instance, after) = button();
    let inner = d.kids(instance)[0];
    d.say(inner, "Much longer than the main one");
    let wide = d.at(instance)[2];
    assert!(wide > d.at(main)[2] + 50.0);
    assert_eq!(d.at(after)[0], wide + 5.0);
    d.set(instance, |n| n.fills = fill(BLUE));
    d.set(main, |n| {
        n.fills = fill(Rgba::BLACK);
        n.corners = [6.0; 4];
    });
    d.set(label, |n| n.opacity = 0.5);
    d.say(label, "Changed");
    let shown = d.get(instance);
    assert_eq!((shown.fills[0].color, shown.corners), (BLUE, [6.0; 4]));
    let inner = d.kids(instance)[0];
    let shown = d.get(inner);
    assert_eq!((&*shown.text().unwrap().characters, shown.opacity), ("Much longer than the main one", 0.5));
    assert_eq!(d.at(instance)[2], wide);
    // Both changes are written as overrides, which is where other programs look.
    let stored = d.ed.doc.get(instance).unwrap().instance().unwrap().overrides.clone();
    assert!(stored.iter().any(|o| *o.path == [main] && o.fields.contains_key("fillPaints")));
    assert!(stored.iter().any(|o| *o.path == [label] && o.fields.contains_key("textData")));
}

#[test]
fn a_change_travels_through_nested_components() {
    let (mut d, main, label, ..) = button();
    let card = d.add(d.page, Kind::Component, [0.0, 400.0, 1.0, 1.0], |n| {
        n.stack = hug(Axis::Vertical, 0.0, 20.0);
        n.extra_mut().component = Some(Arc::default());
    });
    let nested = d.instance(card, main);
    let user = d.instance(d.page, card);
    assert_eq!(d.at(user)[2], d.at(main)[2] + 40.0);
    d.say(label, "Quite a bit wider now");
    let want = d.at(main)[2];
    assert_eq!(d.at(nested)[2], want);
    assert_eq!(d.at(card)[2], want + 40.0);
    assert_eq!(d.at(user)[2], want + 40.0);
    // Two levels down, only in the outer instance.
    let button = d.kids(user)[0];
    let text = d.kids(button)[0];
    d.say(text, "x");
    assert!(d.at(user)[2] < want);
    assert_eq!(d.at(card)[2], want + 40.0);
}

#[test]
fn layers_of_an_instance_cannot_be_moved_out() {
    let (mut d, _, _, instance, _) = button();
    let inner = d.kids(instance)[0];
    let page = d.page;
    let error = d.ed.edit("move", |tx| tx.place(inner, page, 0)).unwrap_err();
    assert!(error.contains("instance"), "{error}");
    d.ed.edit("remove", |tx| tx.remove(inner)).unwrap();
    let inner = d.kids(instance)[0];
    assert!(!d.get(inner).visible);
}

#[test]
fn a_shared_style_reaches_its_users_until_they_are_changed_by_hand() {
    let mut d = Desk::new();
    let style = d.add(d.page, Kind::Rectangle, [0.0; 4], |n| {
        n.fills = fill(RED);
        n.extra_mut().style_kind = StyleKind::Fill;
    });
    let refs = StyleRefs { fill: Some(VarRef::Id(style)), ..StyleRefs::default() };
    let [a, b] = [0, 1].map(|_| {
        d.add(d.page, Kind::Rectangle, [0.0, 0.0, 10.0, 10.0], |n| {
            n.fills = fill(RED);
            n.extra_mut().styles = Some(Arc::new(refs.clone()));
        })
    });
    d.set(b, |n| n.fills = fill(Rgba::BLACK));
    d.set(style, |n| n.fills = fill(BLUE));
    assert_eq!(d.get(a).fills[0].color, BLUE);
    assert_eq!(d.ed.doc.get(a).unwrap().fills[0].color, BLUE, "the file caches the value");
    assert_eq!(d.get(b).fills[0].color, Rgba::BLACK);
    d.ed.undo();
    assert_eq!(d.get(a).fills[0].color, RED);
}

#[test]
fn a_shared_text_style_changes_the_layout_of_its_users() {
    let mut d = Desk::new();
    let style = d.text(d.page, "Heading");
    d.set(style, |n| n.extra_mut().style_kind = StyleKind::Text);
    let frame = d.add(d.page, Kind::Frame, [0.0; 4], |n| n.stack = hug(Axis::Horizontal, 0.0, 0.0));
    let label = d.text(frame, "Sized by a style");
    d.set(label, |n| n.extra_mut().styles = Some(Arc::new(StyleRefs { text: Some(VarRef::Id(style)), ..StyleRefs::default() })));
    let before = d.at(frame)[2];
    d.set(style, |n| Arc::make_mut(&mut n.text_mut().unwrap().style).size *= 2.0);
    assert!((d.at(frame)[2] - before * 2.0).abs() < before * 0.1, "{before} {}", d.at(frame)[2]);
}

#[test]
fn a_boolean_group_takes_the_box_of_its_result() {
    let mut d = Desk::new();
    let shape = Shape::Boolean(BooleanOp::Subtract);
    let group = d.add(d.page, Kind::Boolean, [10.0, 10.0, 100.0, 50.0], |n| n.shape = shape);
    d.add(group, Kind::Rectangle, [0.0, 0.0, 100.0, 50.0], |_| {});
    let cut = d.add(group, Kind::Rectangle, [60.0, -10.0, 100.0, 100.0], |_| {});
    assert_eq!(d.at(group), [10.0, 10.0, 60.0, 50.0]);
    d.set(cut, |n| n.transform = Matrix::at(-60.0, -10.0));
    assert_eq!(d.at(group), [50.0, 10.0, 60.0, 50.0]);
}

#[test]
fn a_boolean_group_counts_the_side_of_an_outline_that_is_drawn() {
    let mut d = Desk::new();
    let shape = Shape::Boolean(BooleanOp::Union);
    let group = d.add(d.page, Kind::Boolean, [0.0, 0.0, 40.0, 20.0], |n| n.shape = shape);
    let ring = d.add(group, Kind::Ellipse, [0.0, 0.0, 40.0, 20.0], |n| {
        n.strokes = fill(RED);
        (n.stroke_mut().weight, n.stroke_mut().align) = (4.0, StrokeAlign::Inside);
    });
    assert_eq!(d.at(group), [0.0, 0.0, 40.0, 20.0]);
    d.set(ring, |n| n.stroke_mut().align = StrokeAlign::Outside);
    assert_eq!(d.at(group), [-4.0, -4.0, 48.0, 28.0]);
}

#[test]
fn a_failed_edit_leaves_document_and_picture_as_they_were() {
    let (mut d, _, label, instance, _) = button();
    let before = (d.at(instance), d.ed.doc.version());
    let result: Result<()> = d.ed.edit("fails", |tx| {
        tx.update(label, |n| crate::scene::set_characters(n.text_mut().unwrap(), &"something else entirely".into()))?;
        Err("no".into())
    });
    assert_eq!(result.unwrap_err(), "no");
    assert_eq!((d.at(instance), d.ed.doc.version()), before);
    let inner = d.kids(instance)[0];
    assert_eq!(&*d.get(inner).text().unwrap().characters, "OK");
}

#[test]
fn a_component_cannot_contain_itself() {
    let (mut d, main, _, instance, _) = button();
    let error = d.ed.edit("move", |tx| tx.place(instance, main, 0)).unwrap_err();
    assert!(error.contains("cannot contain itself"), "{error}");
    let outer = d.add(d.page, Kind::Component, [0.0, 0.0, 50.0, 50.0], |n| n.extra_mut().component = Some(Arc::default()));
    d.instance(outer, main);
    let round = d.instance(d.page, outer);
    d.ed.edit("move", |tx| tx.place(round, main, 0)).unwrap_err();
    d.ed.doc.verify().unwrap();
}
