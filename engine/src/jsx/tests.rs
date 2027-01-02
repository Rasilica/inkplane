//! What elements and their short names come to.

use crate::api::{Session, session_for_tests as session};
use serde_json::{Value, json};

pub fn call(s: &mut Session, name: &str, args: Value) -> Value {
    s.call(name, &args).unwrap_or_else(|e| panic!("{name} {args}: {e}"))
}

/// Make layers and give the first with what is inside it.
pub fn made(s: &mut Session, jsx: &str) -> Value {
    let out = call(s, "create_from_jsx", json!({"jsx": jsx}));
    call(s, "get_node", json!({"id": out["ids"][0], "depth": 9}))
}

fn refused(jsx: &str) -> String {
    session().call("create_from_jsx", &json!({"jsx": jsx})).unwrap_err()
}

/// The parts of `shown` that `wanted` names.
fn holds(shown: &Value, wanted: &Value) {
    for (key, value) in wanted.as_object().unwrap() {
        assert_eq!(&shown[key], value, "{key} of {shown}");
    }
}

#[test]
fn a_card_is_made_from_short_names() {
    let mut s = session();
    let card = made(&mut s, r##"
        <Frame name="Card" w={280} flex="col" gap={8} p={16} px={20} bg="white" rounded={12} shadow="0 4px 8px 1px #0002, inset 0 1px #fff" overflow="hidden">
          <Text name="Title" size={16} weight="bold" color="rgb(34, 34, 34)">June &amp; Lee</Text>
          <Text w="fill" size={12} lineHeight={1.5} letterSpacing="2%" textAlign="center" truncate={2}>Give the date a little more room at the bottom.</Text>
          <Frame flex="row" justify="between" items="stretch" grow h={40}>
            <Rect w={20} bg="linear-gradient(90deg, #f00, #00f)" />
            <Ellipse size={10} position="absolute" top={2} right={4} />
          </Frame>
        </Frame>"##);
    holds(&card, &json!({
        "type": "FRAME", "name": "Card", "width": 280, "layoutMode": "VERTICAL", "itemSpacing": 8, "padding": [16, 20, 16, 20], "cornerRadius": 12, "clipsContent": true,
        "fills": [{"type": "SOLID", "color": "#FFFFFF"}], "layoutSizingHorizontal": "FIXED", "layoutSizingVertical": "HUG",
    }));
    assert_eq!(card["effects"][0], json!({"type": "DROP_SHADOW", "offset": {"x": 0, "y": 4}, "spread": 1, "color": "#00000022", "radius": 8}));
    assert_eq!(card["effects"][1]["type"], "INNER_SHADOW");
    let inside = &card["children"];
    holds(&inside[0], &json!({"characters": "June & Lee", "fontStyle": "Bold", "fontSize": 16, "fills": [{"type": "SOLID", "color": "#222222"}], "textAutoResize": "WIDTH_AND_HEIGHT"}));
    holds(&inside[1], &json!({"width": 240, "lineHeight": "150%", "letterSpacing": "2%", "textAlignHorizontal": "CENTER", "maxLines": 2, "textTruncation": "ENDING", "layoutSizingHorizontal": "FILL"}));
    holds(&inside[2], &json!({"height": 40, "primaryAxisAlignItems": "SPACE_BETWEEN"}));
    // An item without a height of its own fills the row, and a distance to the sides takes one out of it.
    holds(&inside[2]["children"][0], &json!({"height": 40, "layoutSizingVertical": "FILL"}));
    holds(&inside[2]["children"][1], &json!({"y": 2, "width": 10, "height": 10, "layoutPositioning": "ABSOLUTE"}));
    assert_eq!(inside[2]["children"][0]["fills"][0]["type"], "GRADIENT_LINEAR");
}

#[test]
fn what_the_web_calls_flex_is_a_share_of_the_space_left() {
    let row = made(&mut session(), r#"<Frame flex="row" w={100}><Rect w={10} h={10} /><Rect flex={1} h={10} /><Frame flex="grow" h="100%" /></Frame>"#);
    let widths: Vec<_> = row["children"].as_array().unwrap().iter().map(|c| c["width"].as_f64().unwrap()).collect();
    assert_eq!(widths, [10.0, 45.0, 45.0]);
}

#[test]
fn shapes_have_their_own_names() {
    let mut s = session();
    let all = made(&mut s, r##"
        <Frame w={400} h={300}>
          <Ellipse w={40} h={40} startAngle={0} endAngle={90} innerRadius={0.5} />
          <Star points={6} innerRadius={0.3} rotate={45} opacity={0.5} blendMode="multiply" />
          <Polygon points={8} hidden />
          <Vector d="M0 0L10 0L10 10Z" bg="#f00" w={20} h={20} />
          <Vector d="M0 0L10 0L10 10" stroke="#0f0" strokeWidth={3} strokeCap="round" />
          <Line w={90} stroke="blue" strokeDash={4} />
          <Boolean op="subtract" bg="#123"><Rect w={20} h={20} /><Ellipse x={10} w={20} h={20} /></Boolean>
          <Group name="Two"><Rect w={10} h={10} /><Rect x={20} w={10} h={10} strokeWeights={{top: 1, left: 2}} stroke="red" /></Group>
          <Icon name="lucide:house" size={32} color="#00f" strokeWidth={1.5} />
          <Svg svg="<svg width='8' height='8'><rect width='8' height='8'/></svg>" />
          <Text weight={500} italic textCase="uppercase" textDecoration="line-through" blur={2}>{"a\nb"}</Text>
          <Rect flipX rounded="full" roundedTL={0} backdropBlur={4} constraints={{horizontal: "stretch", vertical: "max"}} bg={["#fff", {type: "SOLID", color: "#000", opacity: 0.5}]} />
        </Frame>"##);
    let at = |i: usize| &all["children"][i];
    holds(at(0), &json!({"arcData": {"startingAngle": 0, "endingAngle": 1.571, "innerRadius": 0.5}}));
    holds(at(1), &json!({"pointCount": 6, "innerRadius": 0.3, "rotation": 45, "opacity": 0.5, "blendMode": "MULTIPLY"}));
    holds(at(2), &json!({"pointCount": 8, "visible": false}));
    holds(at(3), &json!({"width": 20, "height": 20, "strokes": null, "vertexCount": 3}));
    holds(at(4), &json!({"strokeWeight": 3, "strokeCap": "ROUND", "fills": null}));
    holds(at(5), &json!({"width": 90, "dashPattern": [4, 4]}));
    holds(at(6), &json!({"booleanOperation": "SUBTRACT", "width": 20}));
    holds(at(7), &json!({"width": 30, "height": 10}));
    assert_eq!(at(7)["children"][1]["strokeWeights"], json!([1, 0, 0, 2]));
    holds(at(8), &json!({"width": 32, "height": 32, "name": "house"}));
    holds(at(9), &json!({"width": 8}));
    holds(at(10), &json!({"fontStyle": "Medium Italic", "textCase": "UPPER", "textDecoration": "STRIKETHROUGH", "characters": "a\nb", "effects": [{"type": "LAYER_BLUR", "radius": 2}]}));
    holds(at(11), &json!({"flipped": true, "rotation": 180, "constraints": {"horizontal": "STRETCH", "vertical": "MAX"}, "cornerRadius": [0, 9999, 9999, 9999]}));
    assert_eq!(at(11)["fills"].as_array().unwrap().len(), 2);
}

#[test]
fn a_grid_places_its_children() {
    let mut s = session();
    let grid = made(&mut s, r#"
        <Frame w={400} h={200} columns="100px repeat(2, 1fr) 2fr" rows="auto 40" gap={10} rowGap={4}>
          <Rect colStart={2} rowStart={2} colSpan={2} /><Rect />
        </Frame>"#);
    holds(&grid, &json!({"layoutMode": "GRID", "gridColumns": [100, "FLEX", "FLEX", "2fr"], "gridRows": ["HUG", 40], "gridColumnGap": 10, "gridRowGap": 4}));
    holds(&grid["children"][0], &json!({"gridColumn": 1, "gridRow": 1, "gridColumnSpan": 2}));
}

#[test]
fn parts_of_a_text_have_their_own_looks() {
    let mut s = session();
    let text = made(&mut s, r##"
        <Text size={12} weight="medium">
          Version 😀 is <Span weight="bold" color="#3B6CF6">out <Span italic>now</Span></Span>.<br />Done
        </Text>"##);
    assert_eq!(text["characters"], "Version 😀 is out now.\nDone");
    let blue = json!([{"type": "SOLID", "color": "#3B6CF6"}]);
    assert_eq!(text["styledRanges"], json!([
        {"start": 14, "end": 18, "fontStyle": "Bold", "fills": blue},
        {"start": 18, "end": 21, "fontStyle": "Bold Italic", "fills": blue},
    ]));

    let lists = made(&mut s, r#"
        <Text>
          <Paragraph>Changes</Paragraph>
          <Paragraph list="unordered">Faster <Span href="https://example.com/">export</Span></Paragraph>
          <Paragraph list="unordered" level={2}>PDF</Paragraph>
          <Paragraph list="ordered">Fewer clicks</Paragraph>
        </Text>"#);
    assert_eq!(lists["characters"], "Changes\nFaster export\nPDF\nFewer clicks");
    assert_eq!(lists["lists"], json!([{"type": "NONE", "indent": 0}, {"type": "UNORDERED", "indent": 1}, {"type": "UNORDERED", "indent": 2}, {"type": "ORDERED", "indent": 1}]));
    assert_eq!(lists["styledRanges"][0]["hyperlink"], "https://example.com/");
}

#[test]
fn variables_set_colors_and_numbers() {
    let mut s = session();
    let set = call(&mut s, "create_collection", json!({"name": "Theme"}))["id"].clone();
    for (name, kind, value) in [("Ink", "COLOR", json!("#102030")), ("Space", "FLOAT", json!(12)), ("Words", "STRING", json!("Hi"))] {
        call(&mut s, "create_variable", json!({"collection": set, "name": name, "type": kind, "value": value}));
    }
    let frame = made(&mut s, r##"
        <Frame flex="row" gap={variable("Space")} p={variable("Theme/Space")} w={variable("Space")} bg={variable("Ink")} stroke={[{type: "SOLID", variable: variable("Ink")}]}>
          <Text text={variable("Words")} size={variable("Space")} />
        </Frame>"##);
    let bound = frame["boundVariables"].as_object().unwrap();
    let names: Vec<_> = bound.keys().map(String::as_str).collect();
    assert_eq!(names, ["itemSpacing", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "width"]);
    holds(&frame, &json!({"itemSpacing": 12, "padding": 12, "width": 12}));
    assert_eq!(frame["fills"][0]["color"], "#102030");
    assert_eq!(frame["fills"][0]["variable"], frame["strokes"][0]["variable"]);
    assert!(refused(r#"<Frame bg={variable("None")} />"#).contains("there is no variable “None”"));
    for (jsx, says) in [(r#"<Rect bg={variable("Space")} />"#, "“Space” cannot set bg"), (r#"<Rect opacity={variable("Ink")} />"#, "“Ink” cannot set opacity")] {
        let error = s.call("create_from_jsx", &json!({"jsx": jsx})).unwrap_err();
        assert!(error.contains(says), "{error}");
    }
}

#[test]
fn components_offer_properties_and_instances_set_them() {
    let mut s = session();
    let out = call(&mut s, "create_from_jsx", json!({"jsx": r##"
        <>
          <Component name="Dot" w={8} h={8} bg="#f00" />
          <ComponentSet name="Button" x={100} y={50}>
            <Component name="State=Off" flex="row" p={8} bg="#eee"><Text text={property("Label", "Go")} /><Instance of={property("Mark", "Dot")} visible={property("Shows mark", false)} /></Component>
            <Component name="State=On" flex="row" p={8} bg="#0f0"><Text weight="bold" text={property("Label", "Go")} /></Component>
          </ComponentSet>
          <Instance of="Button" State="On" Label="Stop" x={300} />
          <Instance of="Button" properties={{"Shows mark": true}} overrides={{"Go": {color: "#00f"}}} />
        </>"##}));
    let ids: Vec<Value> = out["ids"].as_array().unwrap().clone();
    let mut get = |id: &Value| call(&mut s, "get_node", json!({"id": id, "depth": 3}));
    let set = get(&ids[1]);
    holds(&set, &json!({"type": "COMPONENT_SET", "name": "Button", "x": 100, "y": 50}));
    let names: Vec<_> = set["componentPropertyDefinitions"].as_array().unwrap().iter().map(|d| d["name"].as_str().unwrap().to_owned()).collect();
    assert_eq!(names, ["State", "Label", "Mark", "Shows mark"]);
    let on = get(&ids[2]);
    holds(&on, &json!({"x": 300, "mainComponentName": "State=On", "name": "Button"}));
    assert_eq!(on["children"][0]["characters"], "Stop");
    let off = get(&ids[3]);
    assert_eq!((&off["children"][0]["characters"], &off["children"][0]["fills"][0]["color"]), (&json!("Go"), &json!("#0000FF")));
    assert_eq!((&off["children"][1]["visible"], &off["children"][1]["mainComponentName"]), (&Value::Null, &json!("Dot")));

    // A component of the document is found by its name.
    let again = made(&mut s, r#"<Instance of="Button" State="On" />"#);
    assert_eq!(again["mainComponentName"], "State=On");
    let error = s.call("create_from_jsx", &json!({"jsx": r#"<Instance of="Button" Size="L" />"#})).unwrap_err();
    assert!(error.contains("no property `Size`"), "{error}");
}

#[test]
fn a_board_joins_what_it_names() {
    let mut s = session();
    let out = call(&mut s, "create_from_jsx", json!({"jsx": r##"
        <>
          <Sticky name="Start" color="blue" x={0} y={0}>Ship it</Sticky>
          <Shape id="ask" kind="diamond" color="#FFC943" x={400}>Valid?</Shape>
          <Connector from="Start" to="ask" toSide="left" line="straight" color="#f00">Next</Connector>
        </>"##}));
    let get = |s: &mut Session, at: usize| call(s, "get_node", json!({"id": out["ids"][at], "depth": 1}));
    let note = get(&mut s, 0);
    holds(&note, &json!({"name": "Start", "board": {"kind": "STICKY"}}));
    assert_eq!(note["children"][0]["characters"], "Ship it");
    assert_eq!(get(&mut s, 1)["board"]["shape"], "DIAMOND");
    let line = get(&mut s, 2);
    holds(&line["connector"]["start"], &json!({"node": out["ids"][0]}));
    holds(&line["connector"]["end"], &json!({"node": out["ids"][1], "side": "LEFT"}));
    assert_eq!((line["x"].as_f64(), line["connector"]["line"].as_str()), (Some(240.0), Some("STRAIGHT")));
}

#[test]
fn layers_go_where_they_are_asked_for() {
    let mut s = session();
    let list = call(&mut s, "create_node", json!({"type": "FRAME", "layoutMode": "VERTICAL", "children": [{"type": "TEXT", "characters": "a"}, {"type": "TEXT", "characters": "d"}]}))["id"].clone();
    let out = call(&mut s, "create_from_jsx", json!({"jsx": "<><Text>b</Text><Text w=\"fill\">c</Text></>", "parent": list, "index": 1}));
    assert_eq!((out["layers"].as_u64(), out.get("skipped")), (Some(2), None));
    let shown = call(&mut s, "get_node", json!({"id": list, "depth": 1}));
    let words: Vec<_> = shown["children"].as_array().unwrap().iter().map(|c| c["characters"].as_str().unwrap()).collect();
    assert_eq!(words, ["a", "b", "c", "d"]);

    // Several layers move together.
    let out = call(&mut s, "create_from_jsx", json!({"jsx": "<><Rect x={5} y={5} /><Rect x={205} y={5} /></>", "x": 1000, "y": 500}));
    let place = |s: &mut Session, at: usize| { let n = call(s, "get_node", json!({"id": out["ids"][at]})); (n["x"].as_f64().unwrap(), n["y"].as_f64().unwrap()) };
    assert_eq!((place(&mut s, 0), place(&mut s, 1)), ((1000.0, 500.0), (1200.0, 500.0)));
    // It is one step, and can be part of a transaction.
    call(&mut s, "undo", json!({}));
    assert!(s.call("get_node", &json!({"id": out["ids"][0]})).is_err());
    call(&mut s, "apply_transaction", json!({"commands": [{"name": "create_from_jsx", "args": {"jsx": "<Rect />"}}], "label": "x"}));
    // A file with JSX is read the same way.
    let out = call(&mut s, "import_file", json!({"text": "\u{feff}\n<Frame name=\"Two\"><Rect /></Frame>"}));
    assert_eq!(out["layers"], 2);
}

#[test]
fn jsx_is_told_from_a_web_page() {
    for text in ["<Frame />", " <><Text>a</Text></>"] {
        assert!(super::is_jsx(text), "{text}");
    }
    for text in ["<svg width=\"1\"/>", "<div>", "<!doctype html>", "<Button />", "Frame", "", "<html><Frame/>", "<FRAME>"] {
        assert!(!super::is_jsx(text), "{text}");
    }
}

#[test]
fn mistakes_are_told_with_their_line() {
    for (jsx, says) in [
        ("<Frame>\n  <div />\n</Frame>", "line 2: there is no element <div>; use Frame"),
        ("<Frame>words</Frame>", "line 1: text has to be inside <Text>, not <Frame>"),
        ("<Text>\n<Frame /></Text>", "line 2: a text holds <Span>"),
        ("<Frame gap={8} />", "line 1: “gap” needs flex or grid"),
        ("<Frame flex=\"down\" />", "flex is \"row\" or \"col\""),
        ("<Rect w=\"50%\" />", "“w” is a number, \"fill\" or \"hug\""),
        ("<Rect bg=\"blueish\" />", "bg cannot be “blueish”"),
        ("<Rect shadow=\"big\" />", "shadow cannot be “big”"),
        ("<Text weight=\"fat\">a</Text>", "weight is a number"),
        ("<Frame columns=\"1fr x\" />", "columns cannot be “1fr x”"),
        ("<Frame columns=\"repeat(0, 1fr)\" />", "columns cannot be"),
        ("<Rect position=\"fixed\" />", "position is"),
        ("<Rect overflow={2} />", "overflow is"),
        ("<Frame flex=\"row\"><Rect colStart=\"a\" /></Frame>", "colStart counts from 1"),
        ("<Icon />", "<Icon> needs a name"),
        ("<Ellipse startAngle=\"a\" />", "an angle has to be a number"),
        ("<Text text={property(\"A\", \"b\")} />", "property() and slot need a <Component> around the layer"),
        ("<Component><Rect opacity={property(\"A\", 1)} /></Component>", "`opacity` cannot be a property"),
        ("<Instance of=\"None\" />", "there is no component “None”"),
        ("<><Component name=\"A\" /><Component name=\"A\" /><Instance of=\"A\" /></>", "several components here are called “A”"),
        ("<><Rect name=\"A\" /><Rect name=\"A\" /><Connector from=\"A\" to=\"A\" /></>", "several layers here are called “A”"),
        ("<ComponentSet><Rect /></ComponentSet>", "a COMPONENT_SET holds components"),
        ("<Rect effects=\"none\" />", "effects has to be a list"),
        ("<Rect colour=\"red\" />", "a RECTANGLE has no property `colour`"),
        ("<Frame><Rect w=\"fill\" /></Frame>", "only a layer inside auto layout can fill it"),
    ] {
        let error = refused(jsx);
        assert!(error.contains(says), "{jsx}: {error}");
    }
}
