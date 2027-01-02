//! Every property is set, read back, written to a file and read again.

use super::{Session, session_for_tests as session};
use crate::{
    fig::{self, Contents},
    text::Fonts,
};
use serde_json::{Value, json};
use std::sync::Arc;

fn call(s: &mut Session, name: &str, args: Value) -> Value {
    s.call(name, &args).unwrap_or_else(|e| panic!("{name} {args}: {e}"))
}

pub(crate) fn reopened(s: &mut Session) -> Session {
    let mut out = Vec::new();
    let origin = s.ed.origin.clone();
    origin.save(&mut s.ed.doc, None, Contents::Everything, &mut out).unwrap();
    Session::new(fig::open(Arc::new(out)).unwrap(), Fonts::new(false))
}

/// What was given has to be in what is shown, which may say more.
fn holds(shown: &Value, given: &Value) -> bool {
    match (shown, given) {
        (Value::Object(shown), Value::Object(given)) => given.iter().all(|(k, v)| shown.get(k).is_some_and(|s| holds(s, v))),
        (Value::Array(shown), Value::Array(given)) => shown.len() == given.len() && shown.iter().zip(given).all(|(s, g)| holds(s, g)),
        (Value::Number(a), Value::Number(b)) => (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 0.011,
        _ => shown == given,
    }
}

/// Set each group of properties on a new layer like `base` and follow them into a file.
fn follow(base: Value, sets: Vec<Value>) {
    let mut s = session();
    let mut made = Vec::new();
    for set in sets {
        let id = call(&mut s, "create_node", base.clone())["id"].clone();
        call(&mut s, "update_node", json!({"id": id, "set": set}));
        let shown = call(&mut s, "get_node", json!({"id": id}));
        assert!(holds(&shown, &set), "{set} is shown as {shown}");
        made.push((id, set, shown));
    }
    s.ed.doc.verify().unwrap();
    let mut again = reopened(&mut s);
    for (id, set, shown) in &made {
        let after = call(&mut again, "get_node", json!({"id": id}));
        assert!(holds(&after, set), "{set} is read from the file as {after}");
        assert_eq!(without_origins(&after), without_origins(shown), "{set}");
    }
    // A second file says the same as the first.
    let mut third = reopened(&mut again);
    for (id, _, _) in &made {
        assert_eq!(call(&mut third, "get_node", json!({"id": id})), call(&mut again, "get_node", json!({"id": id})));
    }
}

/// `origin` tells where in the file a paint or an effect is, which a new one cannot know.
fn without_origins(value: &Value) -> Value {
    match value {
        Value::Object(map) => map.iter().filter(|(k, _)| *k != "origin").map(|(k, v)| (k.clone(), without_origins(v))).collect(),
        Value::Array(list) => list.iter().map(without_origins).collect(),
        other => other.clone(),
    }
}

fn each(key: &str, values: &[&str]) -> Vec<Value> {
    values.iter().map(|v| json!({key: v})).collect()
}

#[test]
fn looks_survive() {
    let blends = [
        "NORMAL", "DARKEN", "MULTIPLY", "LINEAR_BURN", "COLOR_BURN", "LIGHTEN", "SCREEN", "LINEAR_DODGE", "COLOR_DODGE", "OVERLAY",
        "SOFT_LIGHT", "HARD_LIGHT", "DIFFERENCE", "EXCLUSION", "HUE", "SATURATION", "COLOR", "LUMINOSITY",
    ];
    let mut sets = each("blendMode", &blends);
    sets.extend(blends.iter().map(|b| json!({"fills": [{"type": "SOLID", "color": "#112233", "blendMode": b}]})).skip(1));
    sets.extend([
        json!({"name": "이름 Name", "visible": false, "locked": true, "opacity": 0.4}),
        json!({"x": 10.5, "y": -20, "width": 130, "height": 71}),
        json!({"rotation": 30}),
        json!({"flipped": true}),
        json!({"isMask": true, "maskType": "LUMINANCE"}),
        json!({"isMask": true, "maskType": "ALPHA"}),
        json!({"cornerRadius": 9, "cornerSmoothing": 0.6}),
        json!({"cornerRadius": [1, 2, 3, 4]}),
        json!({"backdrop": {"magnification": 1.4, "saturation": 1.6}}),
        json!({"lockAspectRatio": true}),
        json!({"minWidth": 10, "minHeight": 20, "maxWidth": 300, "maxHeight": 400}),
        json!({"exportSettings": [{"format": "PNG", "suffix": "@2x", "scale": 2}, {"format": "JPG", "suffix": "", "scale": 1}, {"format": "SVG", "suffix": "v", "scale": 1}, {"format": "PDF", "suffix": "", "scale": 1}]}),
    ]);
    follow(json!({"type": "RECTANGLE", "width": 100, "height": 50, "fills": "#445566"}), sets);
}

#[test]
fn paints_and_strokes_survive() {
    let stops = json!([{"position": 0, "color": "#FF0000"}, {"position": 0.4, "color": "#00FF0080"}, {"position": 1, "color": "#0000FF"}]);
    let mut sets: Vec<Value> = ["LINEAR", "RADIAL", "ANGULAR", "DIAMOND"].iter().map(|kind| json!({"fills": [{"type": format!("GRADIENT_{kind}"), "stops": stops}]})).collect();
    sets.push(json!({"fills": [{"type": "SOLID", "color": "#FF0000", "opacity": 0.5}, {"type": "SOLID", "color": "#00FF00", "visible": false}]}));
    sets.push(json!({"fills": [{"type": "GRADIENT_LINEAR", "stops": stops, "transform": [0, 1, 0, -1, 0, 1]}]}));
    for mode in ["FILL", "FIT", "CROP", "TILE"] {
        sets.push(json!({"fills": [{"type": "IMAGE", "image": "ab".repeat(20), "scaleMode": mode, "filters": {"tint": 0.1, "shadows": -0.2, "highlights": 0.3, "exposure": 0.5, "saturation": -0.6, "temperature": 0.7, "contrast": 0.5}}]}));
    }
    sets.push(json!({"fills": [{"type": "IMAGE", "image": "cd".repeat(20), "scaleMode": "TILE", "scale": 0.5, "rotation": 90}]}));
    let strokes = json!([{"type": "SOLID", "color": "#123456"}]);
    for (key, values) in [
        ("strokeAlign", &["INSIDE", "OUTSIDE", "CENTER"][..]),
        ("strokeCap", &["ROUND", "SQUARE", "ARROW_LINES", "ARROW_EQUILATERAL", "DIAMOND_FILLED", "TRIANGLE_FILLED", "CIRCLE_FILLED"]),
        ("strokeJoin", &["BEVEL", "ROUND"]),
    ] {
        sets.extend(values.iter().map(|v| json!({"strokes": strokes, "strokeWeight": 3, key: v})));
    }
    sets.push(json!({"strokes": strokes, "strokeWeights": [1, 2, 3, 4], "dashPattern": [4, 2]}));
    sets.push(json!({"strokes": strokes, "strokeMiterLimit": 8, "strokesIncludedInLayout": true}));
    follow(json!({"type": "RECTANGLE", "width": 100, "height": 50}), sets);
}

#[test]
fn effects_survive() {
    let (offset, color) = (json!({"x": 2, "y": 4}), "#00000040");
    follow(json!({"type": "FRAME", "width": 100, "height": 50, "fills": "#FFFFFF80"}), vec![
        json!({"effects": [
            {"type": "DROP_SHADOW", "offset": offset, "radius": 8, "spread": 3, "color": color, "showShadowBehindNode": true},
            {"type": "DROP_SHADOW", "offset": offset, "radius": 24, "spread": 0, "color": color, "blendMode": "MULTIPLY"},
            {"type": "INNER_SHADOW", "offset": offset, "radius": 2, "spread": 1, "color": color, "visible": false},
        ]}),
        json!({"effects": [{"type": "LAYER_BLUR", "radius": 6}]}),
        json!({"effects": [{"type": "BACKGROUND_BLUR", "radius": 20, "blurType": "PROGRESSIVE", "startRadius": 3, "startOffset": {"x": 0, "y": 0.5}, "endOffset": {"x": 1, "y": 0.5}}]}),
        json!({"effects": [{"type": "GLASS", "radius": 5, "refraction": 0.7, "depth": 14, "dispersion": 0.3, "lightIntensity": 0.8, "lightAngle": 45, "splay": 0.2}]}),
        json!({"effects": [{"type": "NOISE", "color": "#102030", "noiseType": "DUOTONE", "noiseSize": 1.5, "density": 0.5, "secondaryColor": "#FFEEDD", "opacity": 0.4}]}),
        json!({"effects": [{"type": "TEXTURE", "radius": 4, "noiseSize": 2, "clipToShape": false}]}),
    ]);
}

#[test]
fn text_survives() {
    let mut sets = each("textAlignHorizontal", &["CENTER", "RIGHT", "JUSTIFIED"]);
    sets.extend(each("textAlignVertical", &["CENTER", "BOTTOM"]));
    sets.extend(each("textAutoResize", &["NONE", "HEIGHT", "WIDTH_AND_HEIGHT"]));
    sets.extend(each("textCase", &["UPPER", "LOWER", "TITLE", "SMALL_CAPS", "SMALL_CAPS_FORCED"]));
    sets.extend(each("textDecoration", &["UNDERLINE", "STRIKETHROUGH"]));
    sets.extend(each("leadingTrim", &["CAP_HEIGHT"]));
    sets.extend([json!(24), json!("150%")].map(|v| json!({"lineHeight": v})));
    sets.extend([json!(1.5), json!("-2%")].map(|v| json!({"letterSpacing": v})));
    sets.extend([
        json!({"fontFamily": "Inter", "fontStyle": "Bold Italic", "fontSize": 31}),
        json!({"fontVariations": {"wght": 530}}),
        json!({"paragraphSpacing": 7, "paragraphIndent": 11}),
        json!({"textTruncation": "ENDING", "maxLines": 1}),
        json!({"hyperlink": "https://example.com/"}),
        json!({"fills": [{"type": "SOLID", "color": "#ABCDEF"}]}),
        json!({"lists": [{"type": "ORDERED", "indent": 1}, {"type": "UNORDERED", "indent": 2}]}),
        json!({"lists": [{"type": "NONE", "indent": 2}]}),
        json!({"styledRanges": [
            {"start": 0, "end": 2, "fontStyle": "Bold", "fills": [{"type": "SOLID", "color": "#FF0000"}]},
            {"start": 4, "end": 7, "fontSize": 30, "textDecoration": "UNDERLINE", "hyperlink": "https://example.com/a"},
        ]}),
        json!({"characters": "이모지 👩‍👩‍👧 e\u{301} 漢字 かな\n둘째 줄"}),
    ]);
    follow(json!({"type": "TEXT", "characters": "안녕 Hello\n둘째", "fontSize": 16, "width": 200, "height": 80, "textAutoResize": "NONE"}), sets);
}

#[test]
fn frames_and_their_layout_survive() {
    let mut sets = each("primaryAxisAlignItems", &["CENTER", "MAX", "SPACE_BETWEEN"]);
    sets.extend(each("counterAxisAlignItems", &["CENTER", "MAX", "BASELINE"]));
    sets.extend(each("overflowDirection", &["HORIZONTAL", "VERTICAL", "BOTH"]));
    sets.extend(each("overlayPositionType", &["TOP_LEFT", "TOP_CENTER", "TOP_RIGHT", "BOTTOM_LEFT", "BOTTOM_CENTER", "BOTTOM_RIGHT", "MANUAL"]));
    sets.extend([
        json!({"layoutMode": "VERTICAL", "padding": [1, 2, 3, 4], "itemSpacing": -6}),
        json!({"layoutWrap": "WRAP", "counterAxisSpacing": 5, "itemReverseZIndex": true}),
        json!({"layoutSizingHorizontal": "FIXED", "layoutSizingVertical": "FIXED", "width": 333, "height": 222}),
        json!({"layoutMode": "GRID", "gridColumns": [100, "FLEX", "HUG", "2.5fr"], "gridRows": ["HUG", 40], "gridColumnGap": 7, "gridRowGap": 9}),
        json!({"clipsContent": true}),
        json!({"isStartingPoint": true, "fixedWhenScrolling": true, "overlayCloseOutside": true, "overlayBackground": "#00000080"}),
        json!({"reactions": [{"trigger": "ON_HOVER", "url": "https://example.com/"}, {"trigger": "AFTER_TIMEOUT", "action": "BACK", "delay": 1.5}]}),
        json!({"slide": {"notes": "말할 내용 \"1\"", "skipped": true, "transition": "PUSH_FROM_LEFT", "duration": 0.5, "easing": "LINEAR", "delay": 3}, "appears": {"style": "FADE"}, "backdrop": {"magnification": 2, "saturation": 0.5}}),
        json!({"behaviour": {"kind": "SELECT", "property": "열림", "yes": "예", "no": "아니요", "parts": {"content": "목록", "text": "값"}, "placeholder": "고르세요", "disabled": true, "duration": 0.2, "easing": "LINEAR"}}),
        json!({"behaviour": {"kind": "SLIDER", "value": -2.5, "min": -10, "max": 10, "step": 0.5}}),
    ]);
    follow(json!({"type": "FRAME", "layoutMode": "HORIZONTAL", "children": [{"type": "RECTANGLE", "width": 40, "height": 20}]}), sets);
}

#[test]
fn shapes_survive() {
    let size = |kind: &str| json!({"type": kind, "width": 80, "height": 60});
    follow(size("ELLIPSE"), vec![json!({"arcData": {"startingAngle": 0.5, "endingAngle": 3, "innerRadius": 0.4}})]);
    follow(size("STAR"), vec![json!({"pointCount": 7, "innerRadius": 0.6})]);
    follow(size("POLYGON"), vec![json!({"pointCount": 8})]);
}

#[test]
fn children_of_a_layout_survive() {
    let mut s = session();
    let parent = |mode: &str| json!({"type": "FRAME", "layoutMode": mode, "layoutSizingHorizontal": "FIXED", "layoutSizingVertical": "FIXED", "width": 400, "height": 300});
    let sets = [
        ("HORIZONTAL", json!({"layoutSizingHorizontal": "FILL"})),
        ("HORIZONTAL", json!({"layoutSizingVertical": "FILL", "maxHeight": 90})),
        ("VERTICAL", json!({"layoutPositioning": "ABSOLUTE", "constraints": {"horizontal": "STRETCH", "vertical": "CENTER"}})),
        ("VERTICAL", json!({"layoutPositioning": "ABSOLUTE", "constraints": {"horizontal": "MAX", "vertical": "SCALE"}})),
        ("GRID", json!({"gridColumn": 1, "gridRow": 1, "gridColumnSpan": 2, "gridChildHorizontalAlign": "CENTER", "gridChildVerticalAlign": "MAX"})),
    ];
    let mut made = Vec::new();
    for (mode, set) in sets {
        let frame = call(&mut s, "create_node", parent(mode))["id"].clone();
        if mode == "GRID" {
            call(&mut s, "update_node", json!({"id": frame, "set": {"gridColumns": 3, "gridRows": 2}}));
        }
        let child = call(&mut s, "create_node", json!({"type": "RECTANGLE", "parent": frame, "width": 50, "height": 20}))["id"].clone();
        call(&mut s, "update_node", json!({"id": child, "set": set}));
        let shown = call(&mut s, "get_node", json!({"id": child}));
        assert!(holds(&shown, &set), "{set} is shown as {shown}");
        made.push((child, shown));
    }
    let mut again = reopened(&mut s);
    for (id, shown) in made {
        assert_eq!(without_origins(&call(&mut again, "get_node", json!({"id": id}))), without_origins(&shown));
    }
}

#[test]
fn styles_variables_and_pages_survive() {
    let mut s = session();
    let set = call(&mut s, "create_collection", json!({"name": "Tokens", "modes": ["Light", "Dark"]}));
    let collection = set["id"].clone();
    let mut variable = |name: &str, kind: &str, light: Value, dark: Value| {
        call(&mut s, "create_variable", json!({"collection": collection, "name": name, "type": kind, "values": {"Light": light, "Dark": dark}}))["id"].clone()
    };
    let radius = variable("radius", "FLOAT", json!(4), json!(12));
    let shown = variable("shown", "BOOLEAN", json!(true), json!(false));
    let title = variable("title", "STRING", json!("낮"), json!("밤"));
    let brand = variable("brand", "COLOR", json!("#3355EE"), json!("#99AAFF"));
    let alias = variable("accent", "COLOR", json!({"alias": brand}), json!({"alias": brand}));
    let dark = call(&mut s, "get_variables", json!({}))["collections"][0]["modes"][1]["id"].clone();
    let rect = call(&mut s, "create_node", json!({"type": "RECTANGLE", "width": 90, "height": 40}))["id"].clone();
    call(&mut s, "update_node", json!({"id": rect, "set": {
        "fills": [{"type": "SOLID", "color": "#000000", "variable": alias}],
        "boundVariables": {"topLeftRadius": radius, "visible": shown},
        "effects": [{"type": "DROP_SHADOW", "offset": {"x": 0, "y": 1}, "radius": 2, "color": "#000000", "variable": brand}],
        "variableModes": {collection.as_str().unwrap(): dark},
    }}));
    let text = call(&mut s, "create_node", json!({"type": "TEXT", "characters": "글"}))["id"].clone();
    call(&mut s, "update_node", json!({"id": text, "set": {"boundVariables": {"characters": title}}}));
    let page = call(&mut s, "create_page", json!({"name": "둘째"}))["id"].clone();
    call(&mut s, "update_node", json!({"id": page, "set": {"background": "#223344", "guides": [{"axis": "X", "offset": 12}, {"axis": "Y", "offset": -5.5}]}}));

    let ids = [rect, text, page];
    let before: Vec<Value> = ids.iter().map(|id| without_origins(&call(&mut s, "get_node", json!({"id": id})))).collect();
    assert_eq!(before[0]["fills"][0]["color"], "#99AAFF", "{}", before[0]);
    assert_eq!(before[1]["characters"], "낮");
    assert_eq!(before[2]["guides"][1]["offset"], -5.5);
    let variables = call(&mut s, "get_variables", json!({}));
    let mut again = reopened(&mut s);
    let after: Vec<Value> = ids.iter().map(|id| without_origins(&call(&mut again, "get_node", json!({"id": id})))).collect();
    assert_eq!(after, before);
    assert_eq!(call(&mut again, "get_variables", json!({})), variables);
}

#[test]
fn wrong_values_say_what_would_be_right() {
    let mut s = session();
    let rect = call(&mut s, "create_node", json!({"type": "RECTANGLE"}))["id"].clone();
    let before = call(&mut s, "get_node", json!({"id": rect}));
    for (set, says) in [
        (json!({"blendMode": "BRIGHT"}), "MULTIPLY"),
        (json!({"cornerRadius": [1, 2]}), "four"),
        (json!({"padding": 4}), "layoutMode"),
        (json!({"overflowDirection": "UP"}), "VERTICAL"),
        (json!({"layoutSizingHorizontal": "FILL"}), "auto layout"),
        (json!({"layoutSizingHorizontal": "HUG"}), "auto layout"),
        (json!({"gridColumns": 2}), "GRID"),
        (json!({"gridColumn": 2}), "grid"),
        (json!({"fills": [{"type": "GRADIENT_LINEAR"}]}), "two stops"),
        (json!({"fills": [{"type": "IMAGE"}]}), "image"),
        (json!({"fills": [{"type": "SOLID", "colour": "#000"}]}), "colour"),
        (json!({"effects": [{"type": "GLOW"}]}), "DROP_SHADOW"),
        (json!({"reactions": [{"url": "javascript:alert(1)"}]}), "https://"),
        (json!({"boundVariables": {"name": "1:2"}}), "topLeftRadius"),
        (json!({"componentPropertyReferences": {"opacity": "1:2"}}), "mainComponent"),
        (json!({"nonsense": 1}), "nonsense"),
        (json!({"opacity": "half"}), "opacity"),
        (json!({"width": 1e40}), "width"),
    ] {
        let error = s.call("update_node", &json!({"id": rect, "set": set})).unwrap_err();
        assert!(error.contains(says), "{set}: {error}");
        assert_eq!(call(&mut s, "get_node", json!({"id": rect})), before);
    }
}

#[test]
fn what_is_added_after_opening_a_file_again_never_takes_an_id_in_use() {
    let mut s = session();
    let card = call(&mut s, "create_node", json!({"type": "COMPONENT", "children": [{"type": "TEXT", "characters": "A"}, {"type": "RECTANGLE"}]}))["id"].clone();
    let inside = call(&mut s, "get_node", json!({"id": card, "depth": 1}))["children"].clone();
    let set = call(&mut s, "create_collection", json!({"name": "Theme", "modes": ["Light"]}))["id"].clone();
    // Each file is written by a program that made nothing but one property or one mode.
    let mut s = reopened(&mut s);
    call(&mut s, "expose_property", json!({"id": inside[0]["id"], "property": "characters", "name": "Label"}));
    let mut s = reopened(&mut s);
    call(&mut s, "expose_property", json!({"id": inside[1]["id"], "property": "visible", "name": "Icon"}));
    let mut s = reopened(&mut s);
    call(&mut s, "edit_mode", json!({"collection": set, "name": "Dark"}));
    let mut s = reopened(&mut s);
    call(&mut s, "edit_mode", json!({"collection": set, "name": "Print"}));
    let mut s = reopened(&mut s);
    let copy = call(&mut s, "create_instance", json!({"component": card, "x": 0, "y": 300}))["id"].clone();
    call(&mut s, "update_node", json!({"id": copy, "set": {"componentProperties": {"Label": "B", "Icon": false}}}));

    let mut given: Vec<_> = s.ed.doc.nodes().flat_map(|n| {
        let props = n.component().into_iter().flat_map(|c| c.props.iter().map(|p| p.id));
        let modes = n.extra.variable_set.iter().flat_map(|v| v.modes.iter().map(|m| m.0));
        [n.id].into_iter().chain(props).chain(modes).collect::<Vec<_>>()
    }).collect();
    given.sort();
    let all = given.len();
    given.dedup();
    assert_eq!(given.len(), all);
}

#[test]
fn one_weight_replaces_those_of_each_side() {
    let mut s = session();
    let id = call(&mut s, "create_node", json!({"type": "RECTANGLE", "strokes": "#000", "strokeWeights": [0, 0, 4, 0]}))["id"].clone();
    let weight = call(&mut s, "get_node", json!({"id": id}))["strokeWeight"].clone();
    call(&mut s, "update_node", json!({"id": id, "set": {"strokeWeight": weight}}));
    assert_eq!(call(&mut s, "get_node", json!({"id": id})).get("strokeWeights"), None);
}

#[test]
fn what_is_changed_about_an_instance_outlives_another_variant() {
    let mut s = session();
    let set = call(&mut s, "create_node", json!({"type": "COMPONENT_SET", "name": "Box", "ref": "set", "children": [
        {"type": "COMPONENT", "name": "Size=S", "width": 20, "height": 20, "strokes": "#000", "strokeWeight": 1},
        {"type": "COMPONENT", "name": "Size=L", "width": 40, "height": 40, "strokes": "#000", "strokeWeight": 3},
    ]}))["id"].clone();
    let id = call(&mut s, "create_node", json!({"type": "INSTANCE", "mainComponent": set, "strokeWeight": 1, "width": 20, "componentProperties": {"Size": "L"}}))["id"].clone();
    let shown = call(&mut s, "get_node", json!({"id": id}));
    assert_eq!([&shown["strokeWeight"], &shown["width"], &shown["height"]], [&json!(1), &json!(20), &json!(40)]);
}

#[test]
fn a_turned_layer_stays_at_the_place_that_is_asked_for() {
    let mut s = session();
    let made = call(&mut s, "create_node", json!({"type": "RECTANGLE", "x": 0, "y": 0, "width": 200, "height": 20, "rotation": 30}));
    let id = made["id"].clone();
    let place = |s: &mut Session| {
        let node = call(s, "get_node", json!({"id": id}));
        (node["x"].clone(), node["y"].clone(), node["rotation"].clone())
    };
    assert_eq!(place(&mut s), (0.into(), 0.into(), 30.into()));
    call(&mut s, "update_node", json!({"id": id, "set": {"x": 0, "y": 0, "rotation": 60}}));
    assert_eq!(place(&mut s), (0.into(), 0.into(), 60.into()));
    // Otherwise it turns around its middle.
    call(&mut s, "update_node", json!({"id": id, "set": {"rotation": 0}}));
    assert_ne!(place(&mut s).1, json!(0));
}
