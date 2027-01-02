use super::*;
use crate::node::*;
use crate::kiwi::{Fields, Value};

struct Setup {
    doc: Document,
    page: Id,
}

impl Setup {
    fn new() -> Self {
        let doc = Document::new();
        let page = doc.pages().next().unwrap().id;
        Self { doc, page }
    }

    fn add(&mut self, parent: Id, kind: Kind, edit: impl FnOnce(&mut Node)) -> Id {
        let mut node = Node { parent, size: [100.0, 40.0], ..Node::new(kind, "") };
        edit(&mut node);
        self.doc.insert(node).unwrap()
    }

    fn instance(&mut self, parent: Id, main: Id, edit: impl FnOnce(&mut Node, &mut Instance)) -> Id {
        let size = self.doc.get(main).unwrap().size;
        let mut instance = Instance { main, scale: 1.0, ..Instance::default() };
        let mut node = Node { parent, size, ..Node::new(Kind::Instance, "") };
        node.stack = self.doc.get(main).unwrap().stack.clone();
        edit(&mut node, &mut instance);
        node.extra_mut().instance = Some(Arc::new(instance));
        self.doc.insert(node).unwrap()
    }

    fn text(&mut self, parent: Id, content: &str) -> Id {
        self.add(parent, Kind::Text, |n| {
            let block = TextBlock { characters: content.into(), resize: TextResize::WidthAndHeight, ..TextBlock::default() };
            n.extra_mut().text = Some(Arc::new(block));
        })
    }

    fn scene(&self) -> Scene {
        let mut fonts = Fonts::new(false);
        fonts.add(include_bytes!("../../assets/fonts/Inter.ttf").to_vec());
        Scene::new(&self.doc, fonts)
    }

    /// Edit one node and tell the scene.
    fn edit(&mut self, scene: &mut Scene, id: Id, edit: impl FnOnce(&mut Node)) {
        self.doc.update(id, edit).unwrap();
        let step = self.doc.last_step().unwrap().clone();
        scene.update(&self.doc, &step.changes);
    }
}

fn change(path: &[Id], pairs: &[(&str, Value)]) -> Override {
    let mut fields = Fields::new();
    for (key, value) in pairs {
        fields.insert(key, value.clone());
    }
    Override { path: path.into(), fields: Arc::new(fields) }
}

fn red() -> Paints {
    Arc::from([Paint::solid(Rgba([1.0, 0.0, 0.0, 1.0]))])
}

#[test]
fn moving_a_shape_reuses_its_local_outline_but_updates_the_page() {
    let mut s = Setup::new();
    let id = s.add(s.page, Kind::Polygon, |n| {
        n.shape = Shape::Polygon(3);
        n.fills = red();
    });
    let mut scene = s.scene();
    let outline = scene.areas(&s.doc, id);
    let page = scene.extent(&s.doc, s.page).ink;
    let local = scene.extent(&s.doc, id);
    s.edit(&mut scene, id, |n| n.transform = n.transform.moved_to(300.0, 0.0));
    assert_eq!(scene.extents.get(&id), Some(&local));
    assert!(Arc::ptr_eq(&outline, &scene.areas(&s.doc, id)));
    assert_eq!(scene.extent(&s.doc, s.page).ink, page + kurbo::Vec2::new(300.0, 0.0));
    let Redraw::Boxes(changed) = scene.redraw(&s.doc) else { panic!("only two places changed") };
    for x in [20.0, 320.0] {
        assert!(changed.iter().any(|(p, b)| *p == s.page && b.contains((x, 10.0))));
    }
    s.edit(&mut scene, id, |n| {
        n.transform = n.transform.moved_to(150.0, 0.0);
        n.size[0] = 60.0;
    });
    assert!(!Arc::ptr_eq(&outline, &scene.areas(&s.doc, id)));
    assert_eq!(scene.extent(&s.doc, s.page).ink.width(), 60.0);
}

#[test]
fn repeated_moves_damage_just_the_first_and_last_locations() {
    let mut s = Setup::new();
    let id = s.add(s.page, Kind::Rectangle, |n| n.fills = red());
    let mut scene = s.scene();
    scene.extent(&s.doc, s.page);
    for x in [1000.0, 300.0] {
        s.edit(&mut scene, id, |n| n.transform = n.transform.moved_to(x, 0.0));
    }
    let Redraw::Boxes(changed) = scene.redraw(&s.doc) else { panic!("only two places changed") };
    assert_eq!(changed.len(), 2);
    for x in [20.0, 320.0] {
        assert!(changed.iter().any(|(p, b)| *p == s.page && b.contains((x, 10.0))));
    }
}

#[test]
fn moving_a_component_or_an_instance_keeps_what_instances_show() {
    let mut s = Setup::new();
    let main = s.add(s.page, Kind::Component, |_| {});
    let dot = s.add(main, Kind::Rectangle, |n| n.fills = red());
    let instance = s.instance(s.page, main, |_, _| {});
    let mut scene = s.scene();
    let inside = scene.children(&s.doc, instance)[0];
    let shown = scene.node(&s.doc, inside).unwrap();
    for id in [main, instance] {
        s.edit(&mut scene, id, |n| n.transform.0[2] += 30.0);
        assert!(scene.expanded.contains_key(&instance), "nothing in the instance is worked out again");
    }
    assert!(Arc::ptr_eq(&scene.node(&s.doc, inside).unwrap(), &shown));
    assert_eq!(scene.world(&s.doc, inside).translation().x, 30.0);
    // Where a layer inside the component is does show.
    s.edit(&mut scene, dot, |n| n.transform.0[2] += 5.0);
    assert_eq!(scene.world(&s.doc, inside).translation().x, 35.0);
}

#[test]
fn an_instance_shows_the_component_and_follows_its_edits() {
    let mut s = Setup::new();
    let main = s.add(s.page, Kind::Component, |_| {});
    let dot = s.add(main, Kind::Rectangle, |n| n.size = [10.0, 10.0]);
    let instance = s.instance(s.page, main, |_, _| {});
    let mut scene = s.scene();
    let inside = scene.children(&s.doc, instance);
    assert_eq!(inside.len(), 1);
    assert_eq!(scene.node(&s.doc, inside[0]).unwrap().size, [10.0, 10.0]);
    s.edit(&mut scene, dot, |n| n.fills = red());
    let again = scene.children(&s.doc, instance);
    assert_eq!(again, inside, "the same layer keeps its id");
    assert_eq!(scene.node(&s.doc, again[0]).unwrap().fills, red());
}

#[test]
fn overrides_stay_when_the_component_changes_and_outer_ones_win() {
    let mut s = Setup::new();
    let inner = s.add(s.page, Kind::Component, |_| {});
    let label = s.text(inner, "main");
    let outer = s.add(s.page, Kind::Component, |_| {});
    let nested = s.instance(outer, inner, |_, i| {
        i.overrides = Arc::from([change(&[label], &[("opacity", Value::Float(0.5)), ("name", Value::Str("inner".into()))])]);
    });
    let top = s.instance(s.page, outer, |_, i| {
        i.overrides = Arc::from([change(&[nested, label], &[("opacity", Value::Float(0.25))])]);
    });
    let mut scene = s.scene();
    let id = scene.at_path(&s.doc, top, &[nested, label]).unwrap();
    let shown = scene.node(&s.doc, id).unwrap();
    assert_eq!((shown.opacity, &*shown.name), (0.25, "inner"));
    let from = scene.provenance(id).unwrap();
    assert_eq!((from.instance, from.path, from.source), (top, vec![nested, label], label));
    s.edit(&mut scene, label, |n| (n.visible, n.opacity) = (false, 0.9));
    let shown = scene.node(&s.doc, id).unwrap();
    assert_eq!((shown.opacity, shown.visible), (0.25, false));
}

#[test]
fn component_properties_reach_nested_text_visibility_and_swap() {
    let mut s = Setup::new();
    let star = s.add(s.page, Kind::Component, |n| n.name = "star".into());
    s.add(star, Kind::Star, |_| {});
    let moon = s.add(s.page, Kind::Component, |n| (n.size, n.fills) = ([24.0, 24.0], red()));
    s.add(moon, Kind::Ellipse, |_| {});
    let (text_def, show_def, icon_def, set_def) = (Id::new(9, 1), Id::new(9, 2), Id::new(9, 3), Id::new(9, 4));
    let main = s.add(s.page, Kind::Component, |n| {
        let def = |id, kind, parent| PropDef { id, name: "".into(), kind, value: None, order: "".into(), parent };
        n.extra_mut().component = Some(Arc::new(Component {
            props: Arc::from([def(text_def, PropKind::Text, Some(set_def))]),
            ..Component::default()
        }));
    });
    let label = s.text(main, "one");
    s.doc.update(label, |n| {
        n.extra_mut().prop_refs = Arc::from([
            PropRef { def: text_def, field: PropField::Text },
            PropRef { def: show_def, field: PropField::Visible },
        ]);
    }).unwrap();
    let icon = s.instance(main, star, |n, _| {
        n.extra_mut().prop_refs = Arc::from([PropRef { def: icon_def, field: PropField::Swap }]);
    });
    let top = s.instance(s.page, main, |_, i| {
        i.assignments = Arc::from([
            // Assigned through the set's definition, referred to through the variant's.
            Assignment { def: set_def, value: PropValue::Text("two".into()) },
            Assignment { def: show_def, value: PropValue::Bool(false) },
            Assignment { def: icon_def, value: PropValue::Swap(moon) },
        ]);
    });
    let mut scene = s.scene();
    let ids = scene.children(&s.doc, top);
    let shown = scene.node(&s.doc, ids[0]).unwrap();
    assert_eq!((&*shown.text().unwrap().characters, shown.visible), ("two", false));
    let swapped = scene.node(&s.doc, ids[1]).unwrap();
    assert_eq!((swapped.size, &swapped.fills), ([24.0, 24.0], &red()));
    let inside = scene.children(&s.doc, ids[1]);
    assert_eq!(scene.node(&s.doc, inside[0]).unwrap().kind, Kind::Ellipse);
    assert!(scene.provenance(inside[0]).unwrap().path.starts_with(&[icon]));
}

#[test]
fn an_instance_shows_its_own_layers_in_a_slot() {
    let mut s = Setup::new();
    let slot_def = Id::new(9, 1);
    let card = s.add(s.page, Kind::Component, |_| {});
    let slot = s.add(card, Kind::Frame, |n| n.extra_mut().prop_refs = Arc::from([PropRef { def: slot_def, field: PropField::Slot }]));
    s.add(slot, Kind::Star, |_| {});
    let frame = s.add(s.page, Kind::Frame, |_| {});
    let dot = s.add(frame, Kind::Ellipse, |_| {});
    let given = |frame| move |_: &mut Node, i: &mut Instance| i.assignments = Arc::from([Assignment { def: slot_def, value: PropValue::slot(frame) }]);
    // A card in the slot of a card, and one that would hold itself without end.
    s.instance(frame, card, |_, _| {});
    s.instance(frame, card, given(frame));
    let (filled, own) = (s.instance(s.page, card, given(frame)), s.instance(s.page, card, given(Id::NONE)));
    let mut scene = s.scene();
    let kinds = |s: &Setup, scene: &mut Scene, id: Id| -> Vec<Kind> {
        let slot = scene.children(&s.doc, id)[0];
        scene.children(&s.doc, slot).into_iter().map(|id| scene.node(&s.doc, id).unwrap().kind).collect()
    };
    assert_eq!(kinds(&s, &mut scene, own), [Kind::Star]);
    assert_eq!(kinds(&s, &mut scene, filled), [Kind::Ellipse, Kind::Instance, Kind::Instance]);
    let slot = scene.children(&s.doc, filled)[0];
    let cards = scene.children(&s.doc, slot);
    assert_eq!((kinds(&s, &mut scene, cards[1]), kinds(&s, &mut scene, cards[2])), (vec![Kind::Star], vec![]));
    s.edit(&mut scene, dot, |n| n.fills = red());
    let shown = scene.children(&s.doc, slot)[0];
    assert_eq!(scene.node(&s.doc, shown).unwrap().fills, red());
}

#[test]
fn longer_text_in_an_instance_pushes_its_neighbour() {
    let mut s = Setup::new();
    let stack = Stack { gap: 10.0, hug_primary: true, hug_counter: true, ..Stack::default() };
    let main = s.add(s.page, Kind::Component, |n| n.stack = Some(Arc::new(stack)));
    let label = s.text(main, "a");
    let dot = s.add(main, Kind::Rectangle, |n| (n.size, n.transform) = ([10.0, 10.0], Matrix::at(110.0, 0.0)));
    let long = Value::Object([("characters", Value::Str("a much longer label".into()))].into_iter().fold(
        Fields::new(),
        |mut all, (key, value)| {
            all.insert(key, value);
            all
        },
    ));
    let top = s.instance(s.page, main, |n, i| {
        n.size = [300.0, 40.0];
        i.overrides = Arc::from([change(&[label], &[("textData", long)])]);
    });
    let mut scene = s.scene();
    let text = scene.at_path(&s.doc, top, &[label]).unwrap();
    let dot = scene.at_path(&s.doc, top, &[dot]).unwrap();
    let width = scene.node(&s.doc, text).unwrap().size[0];
    assert!((100.0..125.0).contains(&width), "{width}");
    assert_eq!(scene.node(&s.doc, dot).unwrap().transform.x() as f32, width + 10.0);
}

#[test]
fn components_that_contain_each_other_do_not_loop() {
    let mut s = Setup::new();
    let a = s.add(s.page, Kind::Component, |_| {});
    let b = s.add(s.page, Kind::Component, |_| {});
    s.instance(a, b, |_, _| {});
    s.instance(b, a, |_, _| {});
    let top = s.instance(s.page, a, |_, _| {});
    let mut scene = s.scene();
    let mut depth = 0;
    let mut ids = scene.children(&s.doc, top);
    while let Some(id) = ids.first().copied() {
        ids = scene.children(&s.doc, id);
        depth += 1;
    }
    assert_eq!(depth, 2);
}

#[test]
fn variables_follow_aliases_and_the_nearest_mode() {
    let mut s = Setup::new();
    let (light, dark) = (Id::new(9, 1), Id::new(9, 2));
    let set = s.add(s.page, Kind::VariableSet, |n| {
        let modes = vec![(light, "Light".into(), "a".into()), (dark, "Dark".into(), "b".into())];
        n.extra_mut().variable_set = Some(Arc::new(VariableSet { modes, key: "set-key".into() }));
    });
    let color = |s: &mut Setup, values: Vec<(Id, VarValue)>| {
        s.add(s.page, Kind::Variable, |n| {
            n.extra_mut().variable = Some(Arc::new(Variable { kind: VarKind::Color, set: VarRef::Id(set), values, ..Variable::default() }));
        })
    };
    let (white, black) = (Rgba::WHITE, Rgba::BLACK);
    let base = color(&mut s, vec![(light, VarValue::Color(white)), (dark, VarValue::Color(black))]);
    let alias = color(&mut s, vec![(light, VarValue::Alias(VarRef::Id(base)))]);
    let bound = Paint { var: Some(VarRef::Id(alias)), ..Paint::solid(Rgba([1.0, 0.0, 0.0, 1.0])) };
    let frame = s.add(s.page, Kind::Frame, |_| {});
    let layer = s.add(frame, Kind::Rectangle, |n| n.fills = Arc::from([bound]));
    let mut scene = s.scene();
    let shown = |scene: &mut Scene, s: &Setup| scene.node(&s.doc, layer).unwrap().fills[0].color;
    assert_eq!(shown(&mut scene, &s), white);
    // The collection is named by its library key here, as files from a library do.
    s.edit(&mut scene, frame, |n| n.extra_mut().modes = Arc::from([(VarRef::Key("set-key".into()), dark)]));
    assert_eq!(shown(&mut scene, &s), black);
    s.edit(&mut scene, base, |n| {
        let variable = n.extra_mut().variable.as_mut().unwrap();
        Arc::make_mut(variable).values[1].1 = VarValue::Color(Rgba([0.0, 0.0, 1.0, 1.0]));
    });
    assert_eq!(shown(&mut scene, &s), Rgba([0.0, 0.0, 1.0, 1.0]));
}

#[test]
fn a_shared_text_style_wins_over_the_stored_values() {
    let mut s = Setup::new();
    let style = s.text(s.page, "");
    s.doc.update(style, |n| {
        n.extra_mut().style_kind = StyleKind::Text;
        Arc::make_mut(&mut n.text_mut().unwrap().style).size = 32.0;
    }).unwrap();
    let label = s.text(s.page, "label");
    s.doc.update(label, |n| {
        n.extra_mut().styles = Some(Arc::new(StyleRefs { text: Some(VarRef::Id(style)), ..StyleRefs::default() }));
    }).unwrap();
    let mut scene = s.scene();
    assert_eq!(scene.node(&s.doc, label).unwrap().text().unwrap().style.size, 32.0);
    s.edit(&mut scene, style, |n| Arc::make_mut(&mut n.text_mut().unwrap().style).size = 40.0);
    assert_eq!(scene.node(&s.doc, label).unwrap().text().unwrap().style.size, 40.0);
}

#[test]
fn reflow_uses_imported_line_advance_until_the_text_changes() {
    use crate::fields::{apply, object, vector, write_id};
    let mut s = Setup::new();
    let main = s.add(s.page, Kind::Component, |n| n.stack = Some(Arc::new(Stack::default())));
    let label = s.text(main, "aa");
    let style = s.text(s.page, "");
    s.doc.update(style, |n| n.extra_mut().style_kind = StyleKind::Text).unwrap();
    s.doc.update(label, |n| {
        n.extra_mut().styles = Some(Arc::new(StyleRefs { text: Some(VarRef::Id(style)), ..StyleRefs::default() }));
    }).unwrap();
    let text = object([("characters", Value::Str("aa".into()))]);
    let top = s.instance(s.page, main, |_, i| {
        i.overrides = Arc::from([change(&[label], &[("textData", text)])]);
    });
    let line = object([("width", Value::Float(35.4))]);
    let entry = object([
        ("guidPath", object([("guids", Value::Array(vec![write_id(label)]))])),
        ("size", vector(87.0, 16.0)),
        ("derivedTextData", object([("baselines", Value::Array(vec![line]))])),
    ]);
    let mut fields = Fields::new();
    fields.insert("derivedSymbolData", Value::Array(vec![entry]));
    s.doc.update(top, |n| apply(n, &fields, &crate::blobs::Blobs::default())).unwrap();
    let mut scene = s.scene();
    scene.recompute(&s.doc);
    let id = scene.at_path(&s.doc, top, &[label]).unwrap();
    assert_eq!(scene.node(&s.doc, id).unwrap().size[0], 36.0);
    // The stored advance belongs to the style the text had.
    s.edit(&mut scene, style, |n| Arc::make_mut(&mut n.text_mut().unwrap().style).size = 90.0);
    assert!(scene.node(&s.doc, id).unwrap().size[0] > 90.0);
    s.edit(&mut scene, top, |n| {
        let instance = Arc::make_mut(n.extra_mut().instance.as_mut().unwrap());
        instance.derived = Arc::from([]);
        let text = object([("characters", Value::Str("a much longer label".into()))]);
        instance.overrides = Arc::from([change(&[label], &[("textData", text)])]);
    });
    assert!(scene.node(&s.doc, id).unwrap().size[0] > 90.0);
}
