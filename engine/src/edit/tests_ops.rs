use super::tests::*;
use super::*;

fn boxes(d: &mut Desk, count: usize) -> Vec<Id> {
    (0..count).map(|i| d.add(d.page, Kind::Rectangle, [i as f32 * 30.0, i as f32 * 5.0, 10.0, 10.0], |n| n.name = format!("{i}").into())).collect()
}

fn page_at(d: &mut Desk, id: Id) -> [f64; 2] {
    let b = d.ed.scene.bounds(&d.ed.doc, id);
    [b.x0, b.y0]
}

#[test]
fn grouping_and_ungrouping_keep_layers_in_place_and_order() {
    let mut d = Desk::new();
    let ids = boxes(&mut d, 4);
    let was: Vec<_> = ids.iter().map(|id| page_at(&mut d, *id)).collect();
    let group = d.ed.edit("group", |tx| tx.group(&[ids[2], ids[0]])).unwrap();
    assert_eq!(d.kids(group), [ids[0], ids[2]]);
    assert_eq!(d.kids(d.page), [ids[1], group, ids[3]]);
    assert_eq!(d.at(group), [0.0, 0.0, 70.0, 20.0]);
    let nested = d.ed.edit("frame", |tx| tx.frame(&[group, ids[1]])).unwrap();
    let after: Vec<_> = ids.iter().map(|id| page_at(&mut d, *id)).collect();
    assert_eq!(was, after);
    let out = d.ed.edit("ungroup", |tx| tx.ungroup(&[nested])).unwrap();
    assert_eq!(out, [ids[1], group]);
    d.ed.edit("ungroup", |tx| tx.ungroup(&[group])).unwrap();
    assert!(d.ed.doc.get(group).is_none());
    assert_eq!(ids.iter().map(|id| page_at(&mut d, *id)).collect::<Vec<_>>(), was);
    d.ed.doc.verify().unwrap();
}

#[test]
fn grouping_inside_a_turned_parent_keeps_the_place_on_the_page() {
    let mut d = Desk::new();
    let frame = d.add(d.page, Kind::Frame, [100.0, 100.0, 100.0, 100.0], |n| {
        n.transform = Matrix::from_affine(Affine::translate((100.0, 100.0)) * Affine::rotate(0.5));
    });
    let a = d.add(frame, Kind::Rectangle, [10.0, 10.0, 20.0, 20.0], |_| {});
    let b = d.add(frame, Kind::Rectangle, [50.0, 40.0, 20.0, 20.0], |_| {});
    let was = d.ed.scene.world(&d.ed.doc, b);
    d.ed.edit("group", |tx| tx.group(&[a, b])).unwrap();
    let now = d.ed.scene.world(&d.ed.doc, b);
    for (x, y) in was.as_coeffs().iter().zip(now.as_coeffs()) {
        assert!((x - y).abs() < 1e-3);
    }
    let page = d.page;
    d.ed.edit("out", |tx| tx.reparent(b, page, 0)).unwrap();
    let now = d.ed.scene.world(&d.ed.doc, b);
    assert!((was.as_coeffs()[4] - now.as_coeffs()[4]).abs() < 1e-3);
}

#[test]
fn a_copy_is_independent_and_stands_above_the_original() {
    let (mut d, main, label, instance, _) = button();
    let page = d.page;
    let row = d.ed.doc.get(instance).unwrap().parent;
    let copy = d.ed.edit("copy", |tx| tx.duplicate(row, page, 1)).unwrap();
    assert_eq!(d.kids(copy).len(), 2);
    let inner = d.kids(copy)[0];
    assert_eq!(d.get(inner).instance().unwrap().main, main);
    // The copy of an instance still follows the component; the copy of a component is a new one.
    let other = d.ed.edit("copy", |tx| tx.duplicate(main, page, 0)).unwrap();
    d.say(label, "Changed label");
    assert_eq!(d.at(inner)[2], d.at(main)[2]);
    assert_ne!(d.at(other)[2], d.at(main)[2]);
    d.ed.doc.verify().unwrap();
}

#[test]
fn order_commands_move_the_whole_selection() {
    let mut d = Desk::new();
    let ids = boxes(&mut d, 5);
    let order = |d: &mut Desk| d.kids(d.page).iter().map(|id| d.get(*id).name.to_string()).collect::<String>();
    let mut run = |list: &[usize], shift| {
        let list: Vec<Id> = list.iter().map(|i| ids[*i]).collect();
        d.ed.edit("order", |tx| tx.reorder(&list, shift)).unwrap();
        order(&mut d)
    };
    assert_eq!(run(&[0, 1], Shift::Front), "23401");
    assert_eq!(run(&[1], Shift::Backward), "23410");
    assert_eq!(run(&[2, 4], Shift::Forward), "31240");
    assert_eq!(run(&[0, 4], Shift::Back), "40312");
    assert_eq!(run(&[2], Shift::Forward), "40312");
}

#[test]
fn aligning_and_distributing_use_page_positions() {
    let mut d = Desk::new();
    let ids = [[0.0, 0.0, 10.0, 10.0], [15.0, 40.0, 20.0, 10.0], [90.0, 7.0, 10.0, 30.0]]
        .map(|at| d.add(d.page, Kind::Rectangle, at, |_| {}));
    d.ed.edit("align", |tx| tx.align(&ids, Edge::Bottom)).unwrap();
    assert_eq!(ids.map(|id| d.at(id)[1]), [40.0, 40.0, 20.0]);
    d.ed.edit("spread", |tx| tx.distribute(&ids, 0, None)).unwrap();
    assert_eq!(ids.map(|id| d.at(id)[0]), [0.0, 40.0, 90.0]);
    d.ed.edit("spread", |tx| tx.distribute(&ids, 0, Some(4.0))).unwrap();
    assert_eq!(ids.map(|id| d.at(id)[0]), [0.0, 14.0, 38.0]);
    let frame = d.add(d.page, Kind::Frame, [200.0, 0.0, 100.0, 100.0], |_| {});
    let only = d.add(frame, Kind::Rectangle, [0.0, 0.0, 10.0, 10.0], |_| {});
    d.ed.edit("align", |tx| tx.align(&[only], Edge::CenterX)).unwrap();
    assert_eq!(d.at(only)[0], 45.0);
}

#[test]
fn flipping_and_turning_happen_around_the_middle() {
    let mut d = Desk::new();
    let [a, b] = [[0.0, 0.0, 10.0, 10.0], [30.0, 0.0, 10.0, 10.0]].map(|at| d.add(d.page, Kind::Rectangle, at, |_| {}));
    d.ed.edit("flip", |tx| tx.flip(&[a, b], 0)).unwrap();
    assert_eq!((page_at(&mut d, a)[0], page_at(&mut d, b)[0]), (30.0, 0.0));
    assert!(d.get(a).transform.is_flipped());
    d.ed.edit("turn", |tx| tx.rotate(&[a, b], 90.0)).unwrap();
    let [x, y] = page_at(&mut d, a);
    assert!((x - 15.0).abs() < 1e-3 && (y - 15.0).abs() < 1e-3, "{x} {y}");
}

#[test]
fn auto_layout_reads_the_arrangement_it_replaces() {
    let mut d = Desk::new();
    let frame = d.add(d.page, Kind::Frame, [0.0, 0.0, 100.0, 90.0], |_| {});
    let low = d.add(frame, Kind::Rectangle, [10.0, 60.0, 80.0, 20.0], |_| {});
    let high = d.add(frame, Kind::Rectangle, [10.0, 12.0, 80.0, 40.0], |_| {});
    d.ed.edit("stack", |tx| tx.stack(frame, None)).unwrap();
    let stack = d.get(frame).stack.clone().unwrap();
    assert_eq!((stack.axis, stack.gap, stack.padding), (Axis::Vertical, 8.0, [12.0, 10.0, 10.0, 10.0]));
    assert_eq!(d.kids(frame), [high, low]);
    assert_eq!([frame, high, low].map(|id| d.at(id)), [[0.0, 0.0, 100.0, 90.0], [10.0, 12.0, 80.0, 40.0], [10.0, 60.0, 80.0, 20.0]]);
    d.ed.edit("unstack", |tx| tx.unstack(frame)).unwrap();
    assert!(d.get(frame).stack.is_none());
    assert_eq!(d.at(low), [10.0, 60.0, 80.0, 20.0]);
}

#[test]
fn detaching_keeps_the_look_and_makes_real_layers() {
    let (mut d, main, label, instance, _) = button();
    let inner = d.kids(instance)[0];
    d.say(inner, "Mine");
    let inner = d.kids(instance)[0];
    let was = (d.at(instance), d.at(inner));
    d.ed.edit("detach", |tx| tx.detach(instance)).unwrap();
    let inner = d.kids(instance)[0];
    assert!(!inner.is_virtual());
    assert_eq!((d.at(instance), d.at(inner)), was);
    assert_eq!(&*d.get(inner).text().unwrap().characters, "Mine");
    d.say(label, "Other");
    d.set(main, |n| n.fills = [].into());
    assert_eq!((d.at(instance), d.at(inner)), was);
    d.ed.doc.verify().unwrap();
}

#[test]
fn detaching_an_outer_instance_keeps_changes_inside_the_nested_one() {
    let (mut d, main, ..) = button();
    let card = d.add(d.page, Kind::Component, [0.0, 0.0, 200.0, 100.0], |n| n.extra_mut().component = Some(Arc::default()));
    d.instance(card, main);
    let user = d.instance(d.page, card);
    let nested = d.kids(user)[0];
    let text = d.kids(nested)[0];
    d.say(text, "Deep change");
    d.ed.edit("detach", |tx| tx.detach(user)).unwrap();
    let nested = d.kids(user)[0];
    assert_eq!(d.get(nested).kind, Kind::Instance);
    let text = d.kids(nested)[0];
    assert_eq!(&*d.get(text).text().unwrap().characters, "Deep change");
}

#[test]
fn resetting_returns_to_the_component() {
    let (mut d, main, _, instance, _) = button();
    let inner = d.kids(instance)[0];
    d.say(inner, "Mine and long");
    d.set(instance, |n| n.fills = fill(BLUE));
    d.ed.edit("reset one", |tx| tx.reset(inner)).unwrap();
    assert_eq!((d.at(instance)[2], d.get(instance).fills[0].color), (d.at(main)[2], BLUE));
    d.ed.edit("reset", |tx| tx.reset(instance)).unwrap();
    assert_eq!(d.get(instance).fills[0].color, RED);
    assert!(d.ed.doc.get(instance).unwrap().instance().unwrap().overrides.is_empty());
}

#[test]
fn swapping_a_variant_carries_changes_over_by_name() {
    let (mut d, main, _, instance, _) = button();
    let page = d.page;
    let other = d.ed.edit("copy", |tx| tx.duplicate(main, page, 0)).unwrap();
    d.set(other, |n| (n.fills, n.name) = (fill(BLUE), "Button/Blue".into()));
    d.set(main, |n| n.name = "Button/Red".into());
    let set = d.ed.edit("set", |tx| tx.combine_variants(&[main, other])).unwrap();
    assert_eq!(&*d.get(main).name, "Property 1=Red");
    assert_eq!(&*d.get(set).name, "Button");
    let inner = d.kids(instance)[0];
    d.say(inner, "Kept");
    d.ed.edit("swap", |tx| tx.swap(instance, other)).unwrap();
    assert_eq!(d.get(instance).fills[0].color, BLUE);
    let inner = d.kids(instance)[0];
    assert_eq!(&*d.get(inner).text().unwrap().characters, "Kept");
}

#[test]
fn names_that_spell_their_properties_are_kept_in_a_set() {
    let (mut d, main, ..) = button();
    let page = d.page;
    let other = d.ed.edit("copy", |tx| tx.duplicate(main, page, 0)).unwrap();
    d.set(main, |n| n.name = "Checked=False, State=Default".into());
    d.set(other, |n| n.name = "Checked=True, State=Default".into());
    let set = d.ed.edit("set", |tx| tx.combine_variants(&[main, other])).unwrap();
    let values = |id| crate::edit::variant_values(&d.ed.doc, id).into_iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>();
    assert_eq!([values(main), values(other)], [["Checked=False", "State=Default"], ["Checked=True", "State=Default"]]);
    let props = d.get(set).component().unwrap().props.iter().map(|p| p.name.to_string()).collect::<Vec<_>>();
    assert_eq!(props, ["Checked", "State"]);
}

#[test]
fn a_component_property_changes_text_and_visibility() {
    let (mut d, main, label, instance, _) = button();
    let [say, show] = [1, 2].map(|i| Id::new(77, i));
    d.set(main, |n| {
        let def = |id, name: &str, kind| PropDef { id, name: name.into(), kind, value: None, order: "!".into(), parent: None };
        let props = [def(say, "Label", PropKind::Text), def(show, "Visible", PropKind::Bool)].into();
        n.extra_mut().component = Some(Arc::new(Component { props, ..Component::default() }));
    });
    d.set(label, |n| {
        n.extra_mut().prop_refs = [PropRef { def: say, field: PropField::Text }, PropRef { def: show, field: PropField::Visible }].into();
    });
    d.ed.edit("prop", |tx| tx.assign(instance, say, PropValue::Text("From a property".into()))).unwrap();
    let inner = d.kids(instance)[0];
    assert_eq!(&*d.get(inner).text().unwrap().characters, "From a property");
    assert_eq!(d.at(instance)[2], d.at(inner)[2] + 20.0);
    d.ed.edit("prop", |tx| tx.assign(instance, show, PropValue::Bool(false))).unwrap();
    let inner = d.kids(instance)[0];
    assert!(!d.get(inner).visible);
}

#[test]
fn flattening_keeps_the_outline_and_stays_editable() {
    let mut d = Desk::new();
    let a = d.add(d.page, Kind::Ellipse, [10.0, 10.0, 40.0, 40.0], |n| n.fills = fill(RED));
    let b = d.add(d.page, Kind::Rectangle, [30.0, 10.0, 40.0, 40.0], |n| n.fills = fill(BLUE));
    let cut = d.ed.edit("subtract", |tx| tx.combine(&[a, b], BooleanOp::Subtract)).unwrap();
    assert_eq!(d.get(cut).fills[0].color, RED);
    assert_eq!(d.at(cut).map(f32::round), [10.0, 10.0, 20.0, 40.0]);
    let flat = d.ed.edit("flatten", |tx| tx.flatten(&[cut])).unwrap();
    assert_eq!(d.at(flat).map(f32::round), [10.0, 10.0, 20.0, 40.0]);
    let node = d.get(flat);
    let Shape::Vector(net) = &node.shape else { panic!("not a vector") };
    assert!(net.vertices.len() >= 3 && net.regions.len() == 1);
    let mut net = Network::clone(net);
    net.vertices[0].at.x -= 30.0;
    d.ed.edit("points", |tx| tx.set_network(flat, net)).unwrap();
    assert!(d.at(flat)[2] > 20.0);
}

#[test]
fn an_outlined_border_replaces_the_stroke() {
    let mut d = Desk::new();
    let a = d.add(d.page, Kind::Rectangle, [10.0, 10.0, 40.0, 40.0], |n| {
        n.strokes = fill(RED);
        n.stroke = Arc::new(Stroke { weight: 4.0, align: StrokeAlign::Outside, ..Stroke::default() });
    });
    let made = d.ed.edit("outline", |tx| tx.outline_stroke(a)).unwrap();
    assert!(d.ed.doc.get(a).is_none());
    assert_eq!((d.at(made), d.get(made).fills[0].color), ([6.0, 6.0, 48.0, 48.0], RED));
}

#[test]
fn scaling_includes_type_and_borders() {
    let (mut d, main, label, ..) = button();
    let before = d.at(main);
    d.ed.edit("scale", |tx| tx.scale(main, 2.0)).unwrap();
    let after = d.at(main);
    assert!((after[2] - before[2] * 2.0).abs() < 1.0, "{before:?} {after:?}");
    assert_eq!(d.get(label).text().unwrap().style.size, 24.0);
}
