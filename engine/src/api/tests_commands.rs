//! Commands as a language model or a script calls them.

use super::{Session, paint::bound_field, session_for_tests as session};
use serde_json::{Value, json};

fn call(s: &mut Session, name: &str, args: Value) -> Value {
    s.call(name, &args).unwrap_or_else(|e| panic!("{name} {args}: {e}"))
}

fn rect(s: &mut Session, x: f64, y: f64, w: f64, h: f64) -> Value {
    call(s, "create_node", json!({"type": "RECTANGLE", "x": x, "y": y, "width": w, "height": h}))["id"].clone()
}

fn get(s: &mut Session, id: &Value, key: &str) -> Value {
    call(s, "get_node", json!({"id": id}))[key].clone()
}

fn order(s: &mut Session) -> Vec<Value> {
    call(s, "get_page", json!({"depth": 1}))["children"].as_array().unwrap().iter().map(|c| c["id"].clone()).collect()
}

#[test]
fn layers_change_their_order_and_place() {
    let mut s = session();
    let [a, b, c] = [0.0, 100.0, 250.0].map(|x| rect(&mut s, x, x / 10.0, 40.0, 20.0));
    for (to, expected) in [("FRONT", [&b, &c, &a]), ("BACKWARD", [&b, &a, &c]), ("BACK", [&a, &b, &c]), ("FORWARD", [&b, &a, &c])] {
        call(&mut s, "reorder", json!({"id": a, "to": to}));
        assert_eq!(order(&mut s).iter().collect::<Vec<_>>(), expected, "{to}");
    }
    let all = json!([a, b, c]);
    for (to, key, places) in [("LEFT", "x", [0.0, 0.0, 0.0]), ("BOTTOM", "y", [25.0, 25.0, 25.0])] {
        call(&mut s, "align", json!({"ids": all, "to": to}));
        assert_eq!([&a, &b, &c].map(|id| get(&mut s, id, key).as_f64().unwrap()), places);
    }
    call(&mut s, "distribute", json!({"ids": all, "axis": "HORIZONTAL", "gap": 10}));
    let mut xs = [&a, &b, &c].map(|id| get(&mut s, id, "x").as_f64().unwrap());
    xs.sort_unstable_by(f64::total_cmp);
    assert_eq!(xs, [0.0, 50.0, 100.0]);
    call(&mut s, "move_node", json!({"ids": all, "by": [5, -5]}));
    assert_eq!(get(&mut s, &a, "y"), 20);
    for (name, args) in [("reorder", json!({"id": a, "to": "UP"})), ("align", json!({"ids": all, "to": "UP"})), ("distribute", json!({"ids": all, "axis": "Z"})), ("move_node", json!({"id": a})), ("move_node", json!({"id": a, "by": 3}))] {
        assert!(s.call(name, &args).is_err(), "{name} {args}");
    }
}

#[test]
fn layers_are_framed_masked_and_freed() {
    let mut s = session();
    let [a, b] = [0.0, 60.0].map(|x| rect(&mut s, x, 0.0, 40.0, 20.0));
    let frame = call(&mut s, "frame_selection", json!({"ids": [a, b]}))["id"].clone();
    assert_eq!((get(&mut s, &frame, "type"), get(&mut s, &frame, "width")), (json!("FRAME"), json!(100)));
    let freed = call(&mut s, "ungroup", json!({"id": frame}));
    assert_eq!(freed["ids"], json!([a, b]));
    let mask = call(&mut s, "mask", json!({"ids": [a, b]}))["id"].clone();
    assert_eq!(get(&mut s, &mask, "type"), "GROUP");
    assert_eq!(get(&mut s, &a, "isMask"), true);
    call(&mut s, "undo", json!({}));
    assert_eq!(get(&mut s, &a, "isMask"), Value::Null);
}

#[test]
fn layers_turn_mirror_and_grow() {
    let mut s = session();
    let text = call(&mut s, "create_node", json!({"type": "TEXT", "characters": "글", "fontSize": 10}))["id"].clone();
    let a = rect(&mut s, 0.0, 0.0, 40.0, 20.0);
    call(&mut s, "update_node", json!({"id": a, "set": {"strokes": "#000000", "strokeWeight": 2, "cornerRadius": 4}}));
    call(&mut s, "rotate", json!({"id": a, "by": 90}));
    assert_eq!(get(&mut s, &a, "rotation"), 90);
    call(&mut s, "rotate", json!({"id": a, "by": -90}));
    call(&mut s, "flip", json!({"id": a, "axis": "HORIZONTAL"}));
    assert_eq!(get(&mut s, &a, "flipped"), true);
    call(&mut s, "scale", json!({"ids": [a, text], "by": 2}));
    assert_eq!([get(&mut s, &a, "width"), get(&mut s, &a, "strokeWeight"), get(&mut s, &a, "cornerRadius")], [json!(80), json!(4), json!(8)]);
    assert_eq!(get(&mut s, &text, "fontSize"), 20);
    assert!(s.call("scale", &json!({"id": a, "by": 0})).is_err());
}

#[test]
fn one_side_or_corner_leaves_the_others_as_they_are() {
    let mut s = session();
    let a = rect(&mut s, 0.0, 0.0, 40.0, 20.0);
    call(&mut s, "update_node", json!({"id": a, "set": {"strokes": "#000000", "strokeWeight": 2, "cornerRadius": [1, 2, 3, 4]}}));
    for (key, at) in [("Top", 0), ("Right", 1), ("Bottom", 2), ("Left", 3)] {
        call(&mut s, "update_node", json!({"id": a, "set": {(format!("stroke{key}Weight")): 5 + at}}));
        assert_eq!(get(&mut s, &a, "strokeWeights")[at], json!(5 + at));
    }
    assert_eq!(get(&mut s, &a, "strokeWeights"), json!([5, 6, 7, 8]));
    for (at, key) in ["topLeftRadius", "topRightRadius", "bottomRightRadius", "bottomLeftRadius"].into_iter().enumerate() {
        call(&mut s, "update_node", json!({"id": a, "set": {key: 0}}));
        assert_eq!(get(&mut s, &a, "cornerRadius").as_array().map_or(3, |c| c.iter().position(|r| *r != 0).unwrap() - 1), at);
    }
    assert!(s.call("update_node", &json!({"id": a, "set": {"topLeftRadius": -1}})).is_err());
}

#[test]
fn points_of_a_path_come_and_go() {
    let mut s = session();
    let a = rect(&mut s, 0.0, 0.0, 40.0, 20.0);
    assert!(s.call("split_segment", &json!({"id": a, "segment": 0})).unwrap_err().contains("flatten"));
    let path = call(&mut s, "flatten", json!({"id": a}))["id"].clone();
    assert_eq!(get(&mut s, &path, "vertexCount"), 4);
    let made = call(&mut s, "split_segment", json!({"id": path, "segment": 0, "at": 0.25}));
    assert_eq!(get(&mut s, &path, "vertexCount"), 5);
    call(&mut s, "remove_vertex", json!({"id": path, "vertices": [made["vertex"]]}));
    assert_eq!(get(&mut s, &path, "vertexCount"), 4);
    assert_eq!([get(&mut s, &path, "width"), get(&mut s, &path, "height")], [json!(40), json!(20)]);
    call(&mut s, "remove_vertex", json!({"id": path, "vertices": [0, 1, 2, 3, 99]}));
    assert!(s.call("get_node", &json!({"id": path})).is_err(), "a path without points is gone");

    let line = call(&mut s, "create_node", json!({"type": "LINE", "width": 100, "strokes": "#112233", "strokeWeight": 6}))["id"].clone();
    let outlined = call(&mut s, "outline_stroke", json!({"id": line}))["ids"][0].clone();
    assert_eq!([get(&mut s, &outlined, "width"), get(&mut s, &outlined, "height")], [json!(100), json!(6)]);
    assert_eq!(get(&mut s, &outlined, "fills")[0]["color"], "#112233");
}

#[test]
fn an_edit_can_demand_what_it_read() {
    let mut s = session();
    let a = rect(&mut s, 0.0, 0.0, 40.0, 20.0);
    let error = s.call("update_node", &json!({"id": a, "expect": {"width": 41}, "set": {"width": 50}})).unwrap_err();
    assert!(error.contains("40") && error.contains("read the layer again"), "{error}");
    call(&mut s, "update_node", json!({"id": a, "expect": {"width": 40}, "set": {"width": 50}}));
    assert_eq!(get(&mut s, &a, "width"), 50);
}

#[test]
fn a_variable_sets_every_property_it_may() {
    let mut s = session();
    let set = call(&mut s, "create_collection", json!({"name": "T"}))["id"].clone();
    let mut variable = |kind: &str, value: Value| call(&mut s, "create_variable", json!({"collection": set, "name": kind, "type": kind, "value": value}))["id"].clone();
    let (number, family, style) = (variable("FLOAT", json!(12)), variable("STRING", json!("Noto Sans KR")), variable("STRING", json!("Bold")));
    let base = |kind: &str| match kind {
        "text" => json!({"type": "TEXT", "characters": "글자", "fontSize": 20}),
        "grid" => json!({"type": "FRAME", "layoutMode": "GRID"}),
        "wrap" => json!({"type": "FRAME", "layoutMode": "HORIZONTAL", "layoutWrap": "WRAP"}),
        _ => json!({"type": "RECTANGLE", "width": 100, "height": 100, "strokes": "#000000"}),
    };
    let sides = |at: usize, rest: f64| { let mut all = [rest; 4]; all[at] = 12.0; json!(all.map(|v| v as i64)) };
    let cases = [
        ("box", "width", "width", json!(12)), ("box", "height", "height", json!(12)),
        ("box", "minWidth", "minWidth", json!(12)), ("box", "minHeight", "minHeight", json!(12)),
        ("box", "maxWidth", "maxWidth", json!(12)), ("box", "maxHeight", "maxHeight", json!(12)),
        ("box", "opacity", "opacity", json!(0.12)), ("box", "cornerRadius", "cornerRadius", json!(12)),
        ("box", "topLeftRadius", "cornerRadius", sides(0, 0.0)), ("box", "topRightRadius", "cornerRadius", sides(1, 0.0)),
        ("box", "bottomRightRadius", "cornerRadius", sides(2, 0.0)), ("box", "bottomLeftRadius", "cornerRadius", sides(3, 0.0)),
        ("box", "strokeWeight", "strokeWeight", json!(12)),
        ("box", "strokeTopWeight", "strokeWeights", sides(0, 1.0)), ("box", "strokeRightWeight", "strokeWeights", sides(1, 1.0)),
        ("box", "strokeBottomWeight", "strokeWeights", sides(2, 1.0)), ("box", "strokeLeftWeight", "strokeWeights", sides(3, 1.0)),
        ("wrap", "itemSpacing", "itemSpacing", json!(12)), ("wrap", "counterAxisSpacing", "counterAxisSpacing", json!(12)),
        ("wrap", "paddingTop", "padding", sides(0, 0.0)), ("wrap", "paddingRight", "padding", sides(1, 0.0)),
        ("wrap", "paddingBottom", "padding", sides(2, 0.0)), ("wrap", "paddingLeft", "padding", sides(3, 0.0)),
        ("grid", "gridRowGap", "gridRowGap", json!(12)), ("grid", "gridColumnGap", "gridColumnGap", json!(12)),
        ("text", "fontSize", "fontSize", json!(12)), ("text", "lineHeight", "lineHeight", json!(12)),
        ("text", "letterSpacing", "letterSpacing", json!(12)), ("text", "paragraphSpacing", "paragraphSpacing", json!(12)),
        ("text", "paragraphIndent", "paragraphIndent", json!(12)),
        ("text", "fontFamily", "fontFamily", json!("Noto Sans KR")), ("text", "fontStyle", "fontStyle", json!("Bold")),
    ];
    for (kind, field, key, value) in cases {
        let id = call(&mut s, "create_node", base(kind))["id"].clone();
        let variable = match field { "fontFamily" => &family, "fontStyle" => &style, _ => &number };
        call(&mut s, "update_node", json!({"id": id, "set": {"boundVariables": {field: variable}}}));
        assert_eq!(get(&mut s, &id, key), value, "{field}");
        assert_eq!(get(&mut s, &id, "boundVariables"), json!({field: variable}));
        call(&mut s, "update_node", json!({"id": id, "set": {"boundVariables": {field: null}}}));
        assert_eq!(get(&mut s, &id, "boundVariables"), Value::Null);
    }
    assert!(bound_field("name").is_err());
}

#[test]
fn a_new_grid_has_cells() {
    let mut s = session();
    let three = json!([{"type": "RECTANGLE"}, {"type": "RECTANGLE"}, {"type": "RECTANGLE"}]);
    let made = call(&mut s, "create_node", json!({"type": "FRAME", "layoutMode": "GRID", "width": 200, "height": 100, "children": three}))["id"].clone();
    let free = call(&mut s, "create_node", json!({"type": "FRAME", "width": 200, "height": 100, "children": three}))["id"].clone();
    call(&mut s, "set_auto_layout", json!({"id": free, "layoutMode": "GRID", "padding": 0, "gridColumnGap": 0, "gridRowGap": 0}));
    for id in [made, free] {
        let frame = call(&mut s, "get_node", json!({"id": id, "depth": 1}));
        assert_eq!((&frame["gridColumns"], &frame["gridRows"]), (&json!(["FLEX", "FLEX"]), &json!(["FLEX", "FLEX"])));
        let places: Vec<_> = frame["children"].as_array().unwrap().iter().map(|c| (c["x"].as_i64().unwrap(), c["y"].as_i64().unwrap())).collect();
        assert_eq!(places, [(0, 0), (100, 0), (0, 50)], "{frame}");
    }
}

#[test]
fn what_fills_a_grid_cell_fills_it_both_ways() {
    let mut s = session();
    let both = json!({"type": "RECTANGLE", "width": 20, "height": 20, "layoutSizingHorizontal": "FILL", "layoutSizingVertical": "FILL"});
    let grid = json!({"type": "FRAME", "layoutMode": "GRID", "width": 200, "height": 100, "gridColumns": [80, "FLEX"], "gridRows": 1, "children": [both, both]});
    let grid = call(&mut s, "create_node", grid)["id"].clone();
    let cells = call(&mut s, "get_node", json!({"id": grid, "depth": 1}))["children"].clone();
    let sizes = |s: &mut Session, id: &Value| ["width", "height", "layoutSizingHorizontal", "layoutSizingVertical"].map(|key| get(s, id, key));
    assert_eq!(sizes(&mut s, &cells[0]["id"]), [json!(80), json!(100), json!("FILL"), json!("FILL")]);
    assert_eq!(sizes(&mut s, &cells[1]["id"]), [json!(120), json!(100), json!("FILL"), json!("FILL")]);
    call(&mut s, "update_node", json!({"id": cells[1]["id"], "set": {"layoutSizingHorizontal": "FIXED", "width": 50}}));
    assert_eq!(sizes(&mut s, &cells[1]["id"]), [json!(50), json!(100), json!("FIXED"), json!("FILL")]);
}

#[test]
fn a_size_set_by_hand_ends_filling_the_parent() {
    let mut s = session();
    for mode in ["HORIZONTAL", "VERTICAL", "GRID"] {
        let child = json!({"type": "RECTANGLE", "layoutSizingHorizontal": "FILL", "layoutSizingVertical": "FILL"});
        let frame = json!({"type": "FRAME", "layoutMode": mode, "width": 200, "height": 100, "children": [child]});
        let frame = call(&mut s, "create_node", frame)["id"].clone();
        let id = call(&mut s, "get_node", json!({"id": frame, "depth": 1}))["children"][0]["id"].clone();
        let mut set = |set: Value| {
            call(&mut s, "update_node", json!({"id": id, "set": set}));
            ["width", "height", "layoutSizingHorizontal", "layoutSizingVertical"].map(|key| get(&mut s, &id, key))
        };
        assert_eq!(set(json!({"width": 50}))[..3], [json!(50), json!(100), json!("FIXED")], "{mode}");
        assert_eq!(set(json!({"height": 40})), [json!(50), json!(40), json!("FIXED"), json!("FIXED")], "{mode}");
        set(json!({"layoutSizingVertical": "FILL"}));
        assert_eq!(set(json!({"height": 40, "layoutSizingVertical": "FILL"}))[1], json!(100), "{mode}");
        assert_eq!(set(json!({"height": 40, "layoutSizingVertical": "FIXED"}))[1], json!(40), "{mode}");
    }
}

#[test]
fn a_line_stays_flat() {
    let mut s = session();
    let frame = call(&mut s, "create_node", json!({"type": "FRAME", "width": 200, "height": 100, "layoutMode": "VERTICAL", "layoutSizingHorizontal": "FIXED", "layoutSizingVertical": "FIXED"}))["id"].clone();
    let line = call(&mut s, "create_node", json!({"type": "LINE", "parent": frame, "width": 20}))["id"].clone();
    call(&mut s, "update_node", json!({"id": line, "set": {"layoutSizingHorizontal": "FILL", "layoutSizingVertical": "FILL"}}));
    call(&mut s, "update_node", json!({"id": frame, "set": {"width": 300}}));
    assert_eq!([get(&mut s, &line, "width"), get(&mut s, &line, "height")], [json!(300), json!(0)]);
}

#[test]
fn a_property_set_by_hand_leaves_its_variable_also_inside_an_instance() {
    let mut s = session();
    let set = call(&mut s, "create_collection", json!({"name": "T"}))["id"].clone();
    let number = call(&mut s, "create_variable", json!({"collection": set, "name": "n", "type": "FLOAT", "value": 12}))["id"].clone();
    let row = json!({"type": "FRAME", "layoutMode": "HORIZONTAL", "layoutWrap": "WRAP", "strokes": "#000000"});
    let grid = json!({"type": "FRAME", "layoutMode": "GRID"});
    let text = json!({"type": "TEXT", "characters": "글자"});
    let mut wrong = Vec::new();
    for (layer, field, key, by_hand) in [
        (&row, "opacity", "opacity", json!(0.5)), (&row, "minWidth", "minWidth", json!(3)), (&row, "maxHeight", "maxHeight", json!(300)),
        (&row, "maxWidth", "maxWidth", Value::Null), (&row, "topLeftRadius", "cornerRadius", json!(3)),
        (&row, "strokeWeight", "strokeWeight", json!(3)), (&row, "strokeTopWeight", "strokeWeights", json!([3, 1, 1, 1])),
        (&row, "itemSpacing", "itemSpacing", json!(3)), (&row, "counterAxisSpacing", "counterAxisSpacing", json!(3)),
        (&row, "paddingLeft", "padding", json!(3)), (&grid, "gridRowGap", "gridRowGap", json!(3)),
        (&text, "fontSize", "fontSize", json!(30)), (&text, "lineHeight", "lineHeight", json!(30)), (&text, "letterSpacing", "letterSpacing", json!(3)),
        (&text, "paragraphSpacing", "paragraphSpacing", json!(3)),
    ] {
        let card = call(&mut s, "create_node", json!({"type": "COMPONENT", "layoutMode": "HORIZONTAL"}))["id"].clone();
        let mut layer = layer.clone();
        layer["parent"] = card.clone();
        let layer = call(&mut s, "create_node", layer)["id"].clone();
        call(&mut s, "update_node", json!({"id": layer, "set": {"boundVariables": {field: number, "visible": null}}}));
        let copy = call(&mut s, "create_instance", json!({"component": card, "x": 500, "y": 0}))["id"].clone();
        let inside = json!(format!("I{};{}", copy.as_str().unwrap(), layer.as_str().unwrap()));
        assert_eq!(get(&mut s, &inside, "boundVariables"), json!({field: number}), "{field}");
        for id in [inside, layer] {
            call(&mut s, "update_node", json!({"id": id, "set": {key: by_hand}}));
            let (value, bound) = (get(&mut s, &id, key), get(&mut s, &id, "boundVariables"));
            if value != by_hand || bound != Value::Null {
                wrong.push(format!("{id} {field}: {value}, bound {bound}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_look_set_by_hand_leaves_its_shared_style_also_inside_an_instance() {
    let mut s = session();
    let shadow = json!([{"type": "DROP_SHADOW", "radius": 4}]);
    let fill = call(&mut s, "create_style", json!({"type": "FILL", "name": "f", "fills": "#FF0000"}))["id"].clone();
    let text = call(&mut s, "create_style", json!({"type": "TEXT", "name": "t", "fontSize": 32}))["id"].clone();
    let effect = call(&mut s, "create_style", json!({"type": "EFFECT", "name": "e", "effects": shadow}))["id"].clone();
    for (style, name, key, by_hand) in [
        (fill.clone(), "fillStyle", "fills", json!("#00FF00")), (fill, "strokeStyle", "strokes", json!("#00FF00")),
        (text, "textStyle", "fontSize", json!(20)), (effect, "effectStyle", "effects", json!([])),
    ] {
        let card = call(&mut s, "create_node", json!({"type": "COMPONENT", "layoutMode": "HORIZONTAL"}))["id"].clone();
        let layer = call(&mut s, "create_node", json!({"type": "TEXT", "characters": "글자", "parent": card, name: style}))["id"].clone();
        let copy = call(&mut s, "create_instance", json!({"component": card, "x": 500, "y": 0}))["id"].clone();
        let inside = json!(format!("I{};{}", copy.as_str().unwrap(), layer.as_str().unwrap()));
        assert_eq!(get(&mut s, &inside, name), style, "{name}");
        for id in [inside, layer] {
            let styled = get(&mut s, &id, key);
            call(&mut s, "update_node", json!({"id": id, "set": {key: by_hand}}));
            assert_ne!(get(&mut s, &id, key), styled, "{id} {name}");
            assert_eq!(get(&mut s, &id, name), Value::Null, "{id} {name}");
        }
    }
}

#[test]
fn a_number_shows_as_text_and_any_kind_can_hide_a_layer() {
    use crate::{node::VarRef, scene::Modes};
    let mut s = session();
    let set = call(&mut s, "create_collection", json!({"name": "T"}))["id"].clone();
    let text = call(&mut s, "create_node", json!({"type": "TEXT", "characters": "글자"}))["id"].clone();
    for (kind, value, shown, characters) in [
        ("FLOAT", json!(0), false, "0"), ("FLOAT", json!(12), true, "12"), ("FLOAT", json!(2.5), true, "2.50"),
        ("BOOLEAN", json!(false), false, "false"), ("STRING", json!(" No "), false, " No "), ("STRING", json!("네"), true, "네"),
    ] {
        let id = call(&mut s, "create_variable", json!({"collection": set, "name": format!("{value}"), "type": kind, "value": value}))["id"].clone();
        let id: crate::id::Id = id.as_str().unwrap().parse().unwrap();
        let node: crate::id::Id = text.as_str().unwrap().parse().unwrap();
        let doc = &s.ed.doc;
        let mut bound = crate::node::Node::clone(doc.get(node).unwrap());
        bound.extra_mut().bindings = ["VISIBLE", "TEXT_DATA"].map(|f| (f.into(), VarRef::Id(id))).into();
        let out = crate::scene::Library::new(doc).resolve(doc, &std::sync::Arc::new(bound), Modes::new);
        assert_eq!((out.visible, &*out.text().unwrap().characters), (shown, characters), "{value}");
    }
}

#[test]
fn a_variable_is_worked_out_from_others() {
    let mut s = session();
    let set = call(&mut s, "create_collection", json!({"name": "Sizes", "modes": ["Wide", "Narrow"]}))["id"].clone();
    let make = |s: &mut Session, name: &str, kind: &str, value: Value| call(s, "create_variable", json!({"collection": set, "name": name, "type": kind, "value": value}))["id"].clone();
    let space = make(&mut s, "space", "FLOAT", json!(16));
    call(&mut s, "set_variable", json!({"id": space, "values": {"Narrow": 8}}));
    let gap = make(&mut s, "gap/large", "FLOAT", json!({"formula": "{space} * 2 + 1"}));
    make(&mut s, "label", "STRING", json!({"formula": "if({gap/large} > 20, \"넓게 \", \"좁게 \") + {space}"}));
    let shown = |s: &mut Session| call(s, "get_variables", json!({}))["collections"][0]["variables"].as_array().unwrap().iter().map(|v| v["values"].clone()).collect::<Vec<_>>();
    let want = vec![
        json!({"Wide": 16, "Narrow": 8}),
        json!({"Wide": {"formula": "{space} * 2 + 1", "value": 33}, "Narrow": {"formula": "{space} * 2 + 1", "value": 17}}),
        json!({
            "Wide": {"formula": "if({gap/large} > 20, \"넓게 \", \"좁게 \") + {space}", "value": "넓게 16"},
            "Narrow": {"formula": "if({gap/large} > 20, \"넓게 \", \"좁게 \") + {space}", "value": "좁게 8"},
        }),
    ];
    assert_eq!(shown(&mut s), want);

    // Layers follow it in the mode they are in, also after saving.
    let narrow = call(&mut s, "get_variables", json!({}))["collections"][0]["modes"][1]["id"].clone();
    let frame = call(&mut s, "create_node", json!({"type": "FRAME", "layoutMode": "HORIZONTAL", "variableModes": {set.as_str().unwrap(): narrow}}))["id"].clone();
    call(&mut s, "update_node", json!({"id": frame, "set": {"boundVariables": {"itemSpacing": gap}}}));
    assert_eq!(get(&mut s, &frame, "itemSpacing"), json!(17));
    call(&mut s, "set_variable", json!({"id": space, "values": {"Narrow": 5}}));
    assert_eq!(get(&mut s, &frame, "itemSpacing"), json!(11));
    let mut again = super::tests_round::reopened(&mut s);
    assert_eq!(get(&mut again, &frame, "itemSpacing"), json!(11));
    assert_eq!(shown(&mut again)[2]["Narrow"]["value"], "좁게 5");
    assert_eq!(call(&mut s, "export_tokens", json!({}))["Sizes"]["Wide"]["gap"]["large"]["$value"], 33);
    assert!(call(&mut s, "export_tokens", json!({"format": "CSS"}))["css"].as_str().unwrap().contains("--gap-large: 33;"));

    for (id, value, error) in [
        (&space, "{gap/large} / 2", "from itself"), (&gap, "{label}", "gives a STRING value"), (&gap, "1 / ({space} - 16)", "divided by zero"),
        (&gap, "{spaces}", "no variable “spaces”"), (&gap, "2 *", "ends too early"),
    ] {
        let said = s.call("set_variable", &json!({"id": id, "value": {"formula": value}})).unwrap_err();
        assert!(said.contains(error), "{value}: {said}");
    }
    assert_eq!(shown(&mut s)[1]["Wide"]["value"], 33, "nothing has changed");

    // Its parts come along to another document.
    let html = call(&mut s, "copy_nodes", json!({"id": frame}))["html"].clone();
    let mut other = session();
    for _ in 0..9 {
        call(&mut other, "create_node", json!({"type": "RECTANGLE"}));
    }
    call(&mut other, "paste_nodes", json!({"html": html}));
    assert_eq!(shown(&mut other)[1], json!({"Wide": {"formula": "{space} * 2 + 1", "value": 33}, "Narrow": {"formula": "{space} * 2 + 1", "value": 11}}));
}
