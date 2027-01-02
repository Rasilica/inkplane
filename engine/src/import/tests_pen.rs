use super::{pen::read, tests_drawio::accepted};
use serde_json::{Value, json};

fn named<'a>(list: &'a [Value], name: &str) -> Option<&'a Value> {
    list.iter().find_map(|l| if l["name"] == name { Some(l) } else { named(l["children"].as_array()?, name) })
}

fn layers() -> Value {
    json!([
        {"type": "rectangle", "id": "r", "name": "Box", "x": 10, "width": "$size", "height": 20, "cornerRadius": [1, 2, 3, 4],
            "fill": ["$main", {"type": "gradient", "colors": [{"color": "#000", "position": 0}, {"color": "#fff", "position": 1}]},
                {"type": "image", "url": "data:image/png;base64,AQID", "mode": "fit"}, {"type": "image", "url": "a.png"}],
            "stroke": "#f00", "strokeWidth": {"top": 2}, "strokeAlignment": "inner",
            "effect": [{"type": "shadow", "blur": 4, "offset": {"x": 1, "y": 2}}, {"type": "background_blur", "radius": 3}]},
        {"type": "ellipse", "id": "e", "name": "Dot", "width": 10, "height": 10, "sweepAngle": 90},
        {"type": "polygon", "id": "p", "name": "Poly", "polygonCount": 5, "rotation": 45, "flipX": true},
        {"type": "line", "id": "l", "name": "Rule", "width": 30, "height": 0, "stroke": {"thickness": 2, "fill": "#000"}},
        {"type": "path", "id": "v", "name": "Path", "geometry": "M0 0L10 10", "width": 10, "height": 10},
        {"type": "icon_font", "id": "i", "iconFontName": "star"},
        {"type": "group", "id": "g", "name": "Group", "children": [{"type": "note", "id": "n", "content": "memo"}]},
        {"type": "ref", "id": "u", "ref": "b", "name": "Plain", "x": 5},
        {"type": "ref", "id": "w", "ref": "b", "name": "Changed", "descendants": {"t": {"content": "Bye"}}},
        {"type": "frame", "id": "b", "name": "Button", "reusable": true, "gap": 4, "padding": [2, 6], "justifyContent": "center",
            "children": [{"type": "text", "id": "t", "name": "Label", "content": "$word", "fontWeight": "700", "width": "fill_container"}]}
    ])
}

fn sample() -> Vec<u8> {
    let green = json!({"value": "#00ff00", "theme": {"mode": "light"}});
    let black = json!({"value": "#000000", "theme": {"mode": "dark"}});
    let screen = json!({"type": "frame", "id": "s", "name": "Screen", "layout": "vertical", "width": 400,
        "height": "fit_content", "children": layers()});
    json!({"version": "2.8", "themes": {"mode": ["light", "dark"]}, "variables": {
            "size": {"type": "number", "value": 40}, "word": {"type": "string", "value": "Hi"},
            "main": {"type": "color", "value": [green, black]}},
        "children": [screen]})
    .to_string()
    .into_bytes()
}

#[test]
fn every_kind_of_pen_layer_is_read() {
    let drawing = read(&sample()).unwrap();
    assert_eq!(drawing.pages.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["Components", "Page 1"]);
    let get = |name: &str| named(&drawing.pages[1].1, name).unwrap_or_else(|| panic!("{name}"));
    let rect = get("Box");
    assert_eq!((&rect["width"], &rect["fills"][0]["color"]), (&json!(40.0), &json!("#00FF00FF")));
    assert_eq!(rect["fills"].as_array().unwrap().len(), 3);
    assert_eq!((&rect["strokeAlign"], &rect["strokeWeights"][0]), (&json!("INSIDE"), &json!(2.0)));
    assert_eq!(rect["effects"].as_array().unwrap().len(), 2);
    assert!(get("Dot")["arcData"].is_object());
    assert_eq!((&get("Poly")["pointCount"], &get("Poly")["flipped"]), (&json!(5), &json!(true)));
    assert_eq!((&get("Rule")["type"], &get("Path")["type"]), (&json!("LINE"), &json!("VECTOR")));
    assert_eq!(get("star")["type"], "ICON");
    assert_eq!(get("Group")["children"][0]["characters"], "memo");
    assert_eq!(get("Plain")["mainComponent"], "$pen b");
    let changed = &get("Changed")["overrides"];
    assert_eq!(changed, &json!([{"layer": "pen b t", "set": {"characters": "Bye"}}]));
    let button = named(&drawing.pages[0].1, "Button").unwrap();
    assert_eq!((&button["type"], &button["padding"]), (&json!("COMPONENT"), &json!([2.0, 6.0, 2.0, 6.0])));
    assert_eq!((&button["layoutSizingHorizontal"], &button["primaryAxisAlignItems"]), (&json!("HUG"), &json!("CENTER")));
    assert_eq!(button["children"][0]["layoutSizingHorizontal"], "FILL");
    assert_eq!(drawing.pictures.len(), 1);
    accepted(drawing);
}

#[test]
fn a_component_that_uses_itself_ends() {
    let inner = json!({"type": "ref", "id": "x", "ref": "a", "descendants": {"q": {}}});
    let file = json!({"children": [{"type": "frame", "id": "a", "reusable": true, "children": [inner]}]});
    // The inner use cannot name a component that is not finished; the depth limit ends the copying.
    assert!(read(file.to_string().as_bytes()).is_err());
}

#[test]
fn damaged_pen_files_never_panic() {
    let good = sample();
    let mut seed = 0x2545_F491_4F6C_DD1D_u64;
    let mut random = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    for round in 0..2000 {
        let mut bytes = good.clone();
        if round % 4 == 0 {
            bytes.truncate(1 + random(good.len() - 1));
        }
        for _ in 0..1 + random(6) {
            let at = random(bytes.len());
            bytes[at] = b"0129\"{}[]$,:-ex"[random(15)];
        }
        let _ = read(&bytes);
    }
}

#[test]
fn themes_variants_blur_and_icons_are_read() {
    let file = json!({
        "themes": {"mode": ["light", "dark"]},
        "variables": {"c": {"type": "color", "value": [{"value": "#111111", "theme": {"mode": "light"}}, {"value": "#222222", "theme": {"mode": "dark"}}]}},
        "children": [
            {"type": "variants", "id": "s", "reusable": {"size": ["md", "lg"]}, "children": [
                {"type": "frame", "id": "m", "reusable": {"size": "md"}},
                {"type": "frame", "id": "l", "reusable": {"size": "lg"}}]},
            {"type": "frame", "id": "f", "name": "F", "theme": {"mode": "dark"}, "justifyContent": "space_around", "children": [
                {"type": "rectangle", "name": "R", "fill": "$c", "effect": {"type": "blur", "radius": 4}},
                {"type": "icon", "name": "I", "icon": "heart", "library": "lucide"}]},
            {"type": "ref", "id": "u", "ref": "s", "name": "U", "variant": {"size": "lg"}}
        ]
    });
    let drawing = read(file.to_string().as_bytes()).unwrap();
    let page = &drawing.pages[1].1;
    let frame = &page[1];
    assert_eq!(drawing.pages[0].1[1]["name"], "size=lg");
    assert_eq!(page[2]["mainComponent"], "$pen l");
    assert_eq!(frame["primaryAxisAlignItems"], "SPACE_AROUND");
    assert_eq!(frame["children"][0]["fills"][0]["color"], "#222222FF");
    assert_eq!(frame["children"][0]["effects"][0]["type"], "LAYER_BLUR");
    assert_eq!(frame["children"][1]["type"], "ICON");
}

#[test]
fn a_variant_is_the_first_that_fits_and_keeps_changes_by_name() {
    let one = |id: &str, has: Value| json!({"type": "frame", "id": id, "name": id, "reusable": has,
        "children": [{"type": "text", "id": format!("{id}-label"), "name": "Label", "content": id}]});
    let wrapped = json!({"type": "frame", "id": "wrap", "children": [one("exact", json!({"size": "lg", "tone": "b"}))]});
    let set = json!({"type": "variants", "id": "set", "reusable": {"size": ["md", "lg"], "tone": ["a", "b"]},
        "children": [one("small", json!({"size": "md"})), one("large", json!({"size": "lg"})), wrapped]});
    let used = |id: &str, variant: Value, inside: Value| json!({"type": "ref", "id": id, "name": id, "ref": "set", "variant": variant, "descendants": inside});
    let file = json!({"children": [set, used("plain", json!({}), json!({})), used("both", json!({"size": "lg", "tone": "b"}), json!({})),
        used("moved", json!({"size": "lg"}), json!({"small-label": {"content": "Buy"}}))]});
    let drawing = read(file.to_string().as_bytes()).unwrap();
    let get = |name: &str| drawing.pages.iter().find_map(|p| named(&p.1, name)).unwrap();
    assert_eq!((&get("plain")["mainComponent"], &get("both")["mainComponent"]), (&json!("$pen small"), &json!("$pen large")));
    assert_eq!(get("moved")["overrides"], json!([{"layer": "pen large large-label", "set": {"characters": "Buy"}}]));
    accepted(drawing);
}

#[test]
fn view_boxes_meshes_and_turned_gradients_are_read() {
    let path = json!({"type": "path", "id": "p", "name": "Mark", "geometry": "M2 2h4v4h-4z", "viewBox": [0, 0, 10, 10], "fillRule": "evenodd",
        "width": 20, "height": 20, "fill": "#000"});
    let angular = json!({"type": "gradient", "gradientType": "angular", "rotation": 0,
        "colors": [{"color": "#000", "position": 0}, {"color": "#fff", "position": 1}]});
    let points = json!([[0, 0], [1, 0], [0, 1], [1, 1]]);
    let mesh = json!({"type": "mesh_gradient", "columns": 2, "rows": 2, "colors": ["#f00", "#0f0", "#00f", "#ff0"], "points": points});
    let filled = |name: &str, fill: Value| json!({"type": "rectangle", "id": name, "name": name, "width": 8, "height": 8, "fill": fill});
    let file = json!({"children": [path, filled("Turned", angular), filled("Mesh", mesh)]});
    let drawing = read(file.to_string().as_bytes()).unwrap();
    let get = |name: &str| named(&drawing.pages[0].1, name).unwrap();
    let mark = get("Mark");
    let inner = &mark["children"][0];
    assert_eq!((&mark["width"], &inner["x"], &inner["width"], &inner["fillRule"]), (&json!(20.0), &json!(4.0), &json!(8.0), &json!("EVENODD")));
    assert_eq!(get("Turned")["fills"][0]["type"], "GRADIENT_ANGULAR");
    assert_eq!((&get("Mesh")["fills"][0]["type"], drawing.pictures.len()), (&json!("IMAGE"), 1));
    assert!(drawing.skipped.is_empty(), "{:?}", drawing.skipped);
    accepted(drawing);
}
