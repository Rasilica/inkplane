//! Layers written as JSX and made again are the same.

use super::tests::call;
use crate::api::{Session, session_for_tests as session};
use serde_json::{Value, json};

/// What `get_node` says of a layer, without what is different for every layer that is made.
fn plain(shown: &Value) -> Value {
    const ITS_OWN: [&str; 9] = ["id", "parent", "component", "mainComponent", "page", "origin", "overrideCount", "componentPropertyReferences", "index"];
    match shown {
        Value::Array(list) => list.iter().map(plain).collect(),
        Value::Object(map) => map.iter().filter(|(key, _)| !ITS_OWN.contains(&key.as_str())).map(|(key, v)| (key.clone(), plain(v))).collect(),
        // A component that is made again is another one.
        Value::String(text) if text.parse::<crate::id::Id>().is_ok() => "an id".into(),
        other => other.clone(),
    }
}

fn show(s: &mut Session, id: &Value) -> Value {
    plain(&call(s, "get_node", json!({"id": id, "depth": 20})))
}

/// The first place where two layers differ.
fn difference(a: &Value, b: &Value, at: &str) -> Option<String> {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let keys = x.keys().chain(y.keys().filter(|key| !x.contains_key(*key)));
            keys.into_iter().find_map(|key| difference(x.get(key).unwrap_or(&Value::Null), y.get(key).unwrap_or(&Value::Null), &format!("{at}.{key}")))
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => x.iter().zip(y).enumerate().find_map(|(i, (x, y))| difference(x, y, &format!("{at}[{i}]"))),
        (Value::Number(x), Value::Number(y)) if (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() < 0.02 => None,
        _ => (a != b).then(|| format!("{at}: {a} became {b}")),
    }
}

fn written(s: &mut Session, ids: &[Value]) -> (String, Value) {
    let out = call(s, "export_code", json!({"ids": ids, "format": "DESIGN_JSX"}));
    (out["code"].as_str().unwrap().to_owned(), out["notes"].clone())
}

/// Write layers, make them again and compare; gives the code.
fn same_again(s: &mut Session, ids: &[Value]) -> String {
    let (code, _) = written(s, ids);
    let again = call(s, "create_from_jsx", json!({"jsx": code}));
    for (old, new) in ids.iter().zip(again["ids"].as_array().unwrap()) {
        if let Some(what) = difference(&show(s, old), &show(s, new), "") {
            panic!("{what}\n{code}");
        }
    }
    code
}

#[test]
fn a_page_comes_back_from_its_code() {
    let mut s = session();
    for jsx in [
        r##"<Frame name="Card" w={280} flex="col" gap={8} p={16} px={20} bg="white" rounded={12} shadow="0 4px 8px 1px #0002" overflow="hidden">
              <Text name="Title" size={16} weight="bold" color="#222">June &amp; {"{Lee}"}</Text>
              <Text w="fill" size={12} lineHeight={1.5} letterSpacing="2%" textAlign="center" truncate={2}>Give the date a little more room at the bottom.</Text>
              <Frame flex="row" justify="between" grow h={40} w="fill"><Rect w={20} h="fill" bg="linear-gradient(90deg, #f00, #00f)" /><Ellipse size={10} position="absolute" x={4} y={2} /></Frame>
            </Frame>"##,
        r##"<Frame w={600} h={400}>
              <Ellipse w={40} h={40} startAngle={10} endAngle={100} innerRadius={0.5} /><Star points={6} innerRadius={0.3} rotate={45} opacity={0.5} blendMode="multiply" />
              <Vector d="M0 0L10 0L10 10Z" bg="#f00" w={20} h={20} /><Vector x={8} d="M0 0C5 9 9 9 10 0" stroke="#0f0" strokeWidth={3} strokeCap="round" />
              <Line w={90} stroke="blue" strokeDash={[4, 2]} /><Arrow x={9} y={30} w={50} rotate={-30} />
              <Boolean op="subtract" bg="#123"><Rect w={20} h={20} /><Ellipse x={10} w={20} h={20} /></Boolean>
              <Group name="Two" x={50} y={70}><Rect w={10} h={10} /><Rect x={20} w={10} h={10} strokeWeights={{top: 1, left: 2}} stroke="red" /></Group>
              <Rect flipX rounded={8} roundedTL={0} backdropBlur={4} constraints={{horizontal: "stretch", vertical: "max"}} bg={["#fff", {type: "SOLID", color: "#000", opacity: 0.5}]} hidden locked />
              <Svg x={5} svg="<svg width='8' height='8'><rect width='8' height='8'/></svg>" /><Icon name="house" size={32} color="#00f" />
            </Frame>"##,
        r#"<Frame w={400} h={200} columns="100px repeat(2, 1fr) 2fr" rows="auto 40" gap={10} rowGap={4}><Rect colStart={2} rowStart={2} colSpan={2} w={30} h={20} /><Rect w="fill" h={10} /></Frame>"#,
        r##"<Frame flex="row" wrap w={200} gap={10} rowGap={4}><Text size={12} weight="medium">a 😀  is <Span weight="bold" color="#3B6CF6">out <Span italic>now</Span></Span>.<br /> Done</Text>
              <Text><Paragraph>Changes</Paragraph><Paragraph list="unordered">Faster <Span href="https://example.com/">export</Span></Paragraph><Paragraph list="ordered" level={2}>Fewer</Paragraph></Text></Frame>"##,
        r#"<Section name="Part" w={500} h={300}><Slice w={40} h={30} x={3} /><Frame x={40} y={40} w={100} h={80} minW={20} maxW={300} layoutGrids={[{pattern: "GRID", sectionSize: 8}]} /></Section>"#,
    ] {
        let id = call(&mut s, "create_from_jsx", json!({"jsx": jsx}))["ids"][0].clone();
        same_again(&mut s, &[id]);
    }
}

#[test]
fn components_and_what_uses_them_come_back() {
    let mut s = session();
    let set = call(&mut s, "create_collection", json!({"name": "Theme"}))["id"].clone();
    for (name, kind, value) in [("Ink", "COLOR", json!("#102030")), ("Space", "FLOAT", json!(12))] {
        call(&mut s, "create_variable", json!({"collection": set, "name": name, "type": kind, "value": value}));
    }
    let out = call(&mut s, "create_from_jsx", json!({"jsx": r##"
        <>
          <Component name="Dot" w={8} h={8} bg={variable("Ink")} />
          <ComponentSet name="Button" x={100} y={50}>
            <Component name="State=Off" flex="row" p={variable("Space")} gap={4} bg="#eee"><Text text={property("Label", "Go")} /><Instance of={property("Mark", "Dot")} visible={property("Shows mark", true)} /></Component>
            <Component name="State=On" flex="row" p={8} bg="#0f0"><Text weight="bold" text={property("Label", "Go")} /></Component>
          </ComponentSet>
          <Frame name="Row" x={20} y={400} flex="row" gap={6}>
            <Instance of="Button" State="On" Label="Stop" />
            <Instance of="Button" name="Second" properties={{"Shows mark": false}} overrides={{"Go": {color: "#00f"}}} opacity={0.5} />
            <Instance of="Button" w={200} bg="#123456" />
          </Frame>
        </>"##}));
    let ids = out["ids"].as_array().unwrap().clone();
    let code = same_again(&mut s, &ids);
    for part in [r#"text={property("Label", "Go")}"#, r#"bg={variable("Ink")}"#, r#"State="On""#, r#"Label="Stop""#, r#""Shows mark": false"#, r##"overrides={{ Go: { color: "#0000FF" } }}"##] {
        assert!(code.contains(part), "{part}\n{code}");
    }

    // Alone, an instance names its component by id, for there are two of that name now.
    let row = call(&mut s, "get_node", json!({"id": ids[2], "depth": 1}));
    let (code, notes) = written(&mut s, &[row["children"][0]["id"].clone()]);
    assert!(code.contains(&format!("of=\"{}\"", ids[1].as_str().unwrap())), "{code}");
    assert_eq!(notes, json!([]));
}

#[test]
fn layers_whose_size_depends_on_others_come_back() {
    let mut s = session();
    let out = call(&mut s, "create_from_jsx", json!({"jsx": r##"
        <>
          <Frame name="Row" flex="row" gap={4} p={2}><Frame name="Empty" flex="row" w={30} h={12} /><Rect name="Gone" w={10} h={10} /><Rect w={10} h={20} /></Frame>
          <Group name="Cut"><Rect x={-3} w={5} h={5} /><Ellipse name="Mask" x={2} w={20} h={20} isMask /><Rect x={-50} w={400} h={9} /></Group>
          <Group name="Turned" x={24} y={26}><Rect w={60} h={40} /><Line x={50} y={0} w={40} rotate={160} stroke="#888" /></Group>
          <Frame name="Photo" w={56} h={56}><Ellipse y={5} w={12} h={12} lockAspectRatio constraints={{horizontal: "scale", vertical: "center"}} /></Frame>
        </>"##}));
    let mut ids = out["ids"].as_array().unwrap().clone();
    let row = call(&mut s, "get_node", json!({"id": ids[0], "depth": 1}))["children"].clone();
    // These have a size that what is around them does not give them now.
    call(&mut s, "update_node", json!({"id": row[0]["id"], "set": {"layoutSizingHorizontal": "HUG"}}));
    call(&mut s, "update_node", json!({"id": row[1]["id"], "set": {"layoutSizingVertical": "FILL", "visible": false}}));
    call(&mut s, "update_node", json!({"id": ids[3], "set": {"width": 112, "height": 112}}));
    same_again(&mut s, &ids);
    let photo = show(&mut s, &ids.pop().unwrap());
    assert_eq!((&photo["children"][0]["y"], &photo["children"][0]["height"]), (&json!(27), &json!(24)));
}

#[test]
fn a_rectangle_whose_points_were_moved_is_written_as_a_vector() {
    let mut s = session();
    let id = call(&mut s, "create_from_jsx", json!({"jsx": r##"<Rect name="Tab" w={20} h={10} bg="#f00" />"##}))["ids"][0].clone();
    let path = kurbo::BezPath::from_svg("M0 0L20 0L12 10Z").unwrap();
    let net = crate::geometry::network::from_path(&path, false);
    s.ed.edit("points", |tx| tx.update(id.as_str().unwrap().parse().unwrap(), |n| n.shape = crate::node::Shape::Vector(net.into()))).unwrap();
    let (code, _) = written(&mut s, std::slice::from_ref(&id));
    let again = call(&mut s, "create_from_jsx", json!({"jsx": code}))["ids"][0].clone();
    let again = show(&mut s, &again);
    assert_eq!((&again["type"], &again["name"], &again["width"], &again["vertexCount"]), (&json!("VECTOR"), &json!("Tab"), &json!(20), &json!(3)), "{code}");
}

#[test]
fn a_property_that_is_not_what_its_first_layer_shows_comes_back() {
    let mut s = session();
    let out = call(&mut s, "create_from_jsx", json!({"jsx": r##"
        <Component name="Tag" flex="row" componentPropertyDefinitions={[{name: "Label", type: "TEXT", defaultValue: "New"}]}>
          <Text text={property("Label", "Old")} /><Rect w={4} h={4} visible={property("Label", true)} />
        </Component>"##}));
    let code = same_again(&mut s, out["ids"].as_array().unwrap());
    assert!(code.contains(r#"defaultValue: "New""#) && code.contains(r#"visible={property("Label", true)}"#), "{code}");
}

#[test]
fn slots_come_back_with_what_is_in_them() {
    let mut s = session();
    let out = call(&mut s, "create_from_jsx", json!({"jsx": r##"
        <>
          <Component name="Panel" w={200} h={100}>
            <Frame name="Body" slot="Content" flex="col" w={180} h={80} gap={4}><Text>Usual</Text></Frame>
          </Component>
          <Instance of="Panel" x={300}>
            <Slot name="Content"><Rect name="Wide" w="fill" h={10} /><Text>Other</Text></Slot>
          </Instance>
          <Instance of="Panel" x={600} />
        </>"##}));
    let ids = out["ids"].as_array().unwrap().clone();
    let filled = show(&mut s, &ids[1]);
    let body = &filled["children"][0]["children"];
    assert_eq!((&body[0]["width"], &body[1]["y"], &body[1]["characters"]), (&json!(180), &json!(14), &json!("Other")), "{filled}");
    let code = same_again(&mut s, &ids);
    assert!(code.contains(r#"slot="Content""#) && code.contains(r#"<Slot name="Content">"#), "{code}");
    for (jsx, says) in [
        (r#"<Instance of="Panel"><Rect /></Instance>"#, "only <Slot"),
        (r#"<Frame slot="A" />"#, "need a <Component>"),
        (r#"<><Component name="P" /><Instance of="P"><Slot name="A" /></Instance></>"#, "the component has no slot “A”"),
    ] {
        let error = s.call("create_from_jsx", &json!({"jsx": jsx})).unwrap_err();
        assert!(error.contains(says), "{error}");
    }
}

#[test]
fn a_board_comes_back_from_its_code() {
    let mut s = session();
    let out = call(&mut s, "create_from_jsx", json!({"jsx": r##"
        <>
          <Sticky color="blue" x={0} y={0}>Ship it</Sticky>
          <Sticky x={0} y={400}>Ship it</Sticky>
          <Shape name="Ask" kind="diamond" color="#FFC943" x={400}>Valid?</Shape>
        </>"##}));
    let ids = out["ids"].as_array().unwrap().clone();
    call(&mut s, "create_connector", json!({"from": ids[0], "to": ids[1], "label": "Next", "toSide": "LEFT"}));
    let page = call(&mut s, "get_node", json!({"id": ids[0]}))["parent"].clone();
    let (code, notes) = written(&mut s, &[page]);
    assert!(code.contains(r#"from="layer-1" to="layer-2""#), "{code}");
    assert_eq!(notes, json!([]), "{code}");
}

#[test]
fn pictures_go_along_to_another_document() {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(2, 3, image::Rgba([255, 0, 0, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let (mut s, mut other) = (session(), session());
    let (name, _) = s.take_image(png.get_ref()).unwrap();
    let fill = json!({"type": "IMAGE", "image": name, "scaleMode": "FILL"});
    let ids = [0, 1].map(|_| call(&mut s, "create_node", json!({"type": "RECTANGLE", "width": 20, "height": 20, "fills": [fill]}))["id"].clone());
    let plain = same_again(&mut s, &ids);
    assert_eq!(plain.matches(&name).count(), 2);
    let out = call(&mut other, "create_from_jsx", json!({"jsx": plain}));
    assert_eq!(out["skipped"], json!({"picture that is missing": 1}));

    let whole = call(&mut s, "export_code", json!({"ids": ids, "format": "DESIGN_JSX", "embed": true}))["code"].clone();
    let whole = whole.as_str().unwrap();
    assert_eq!((whole.matches("data:image/png;base64,").count(), whole.matches(&name).count()), (1, 1), "{whole}");
    let out = call(&mut other, "create_from_jsx", json!({"jsx": whole}));
    assert!(out.get("skipped").is_none(), "{out}");
    assert_eq!(show(&mut other, &out["ids"][1])["fills"][0]["image"], json!(name));
    let broken = whole.replace("base64,", "base64,?");
    assert!(other.call("create_from_jsx", &json!({"jsx": broken})).unwrap_err().contains("not base64"));
}
