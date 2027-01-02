//! Pixso archives made here with the part of the real schema that they use. Real files were opened
//! to learn what the values mean, but they are not ours to keep here.

use base64::{Engine as _, prelude::BASE64_STANDARD};
use inkplane_engine::{
    api::Session,
    fig::{self, Contents},
    kiwi::{ByteWriter, Schema, Value as K, encode_message, intern},
    text::Fonts,
};
use ruzstd::encoding::{CompressionLevel, compress_to_vec};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::{
    io::{Cursor, Write},
    sync::Arc,
};

const HEADER: &[u8] = b"pixso-kw\0\x02\rcompress:zstd";
const ONE_PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
/// Enums count from 1 and have no name for 0. Fields of messages are numbered in their order.
const SCHEMA: &str = "
    enum NodeType NONE DOCUMENT CANVAS GROUP FRAME VECTOR ELLIPSE RECTANGLE TEXT SYMBOL INSTANCE DIRECTORY PROD_BUTTON
    enum NodePhase CREATED REMOVED MODIFY
    enum PaintType SOLID GRADIENT_LINEAR IMAGE GIF
    enum BlendMode PASS_THROUGH NORMAL
    enum NumberUnits RAW PIXELS PERCENT
    enum StrokeCap NONE ROUND HOLLOW_ROUND
    enum EffectType INNER_SHADOW DROP_SHADOW MOTION_BLUR
    enum StackMode NONE HORIZONTAL VERTICAL GRID
    enum TrackKind FLEX FIXED
    enum StackSize FIXED RESIZE_TO_FIT
    enum ListType PLAIN ORDERED_LIST UNORDERED_LIST
    enum ImageScaleMode STRETCH FIT FILL
    enum InteractionType ON_CLICK ON_DOUBLECLICK
    enum ConnectionType NONE INTERNAL_NODE
    enum NavigationType NAVIGATE
    enum TransitionType INSTANT_TRANSITION DISSOLVE
    struct GUID sessionID:uint localID:uint
    struct Vector x:float y:float
    struct Color r:float g:float b:float a:float
    struct Matrix m00:float m01:float m02:float m10:float m11:float m12:float
    message ParentIndex guid:GUID position:string
    message FontName family:string style:string
    message Number value:float units:NumberUnits
    message ColorStop color:Color position:float
    message Image hash:byte[] name:string dataBlob:int
    message Paint type:PaintType color:Color opacity:float visible:bool blendMode:BlendMode stops:ColorStop[] transform:Matrix image:Image imageScaleMode:ImageScaleMode
    message Effect type:EffectType color:Color offset:Vector radius:float visible:bool blendMode:BlendMode
    message ParagraphStyle listType:ListType indentationLevel:int
    message TextData characters:string characterStyleIDs:int[] styleOverrideTable:PixsoNode[] paragraphStyle:ParagraphStyle[]
    message GUIDPath guids:GUID[]
    message SymbolData symbolID:GUID symbolOverrides:PixsoNode[]
    message Hyperlink url:string guid:GUID
    message Track id:GUID type:TrackKind value:float
    message Event interactionType:InteractionType transitionTimeout:float
    message Action transitionNodeID:GUID connectionType:ConnectionType navigationType:NavigationType transitionType:TransitionType transitionDuration:float
    message Interaction id:GUID event:Event actions:Action[]
    message Start name:string position:string
    message PixsoNode guid:GUID guidPath:GUIDPath parentIndex:ParentIndex phase:NodePhase transform:Matrix type:NodeType name:string visible:bool size:Vector opacity:float fillPaints:Paint[] strokePaints:Paint[] strokeWeight:float strokeCap:StrokeCap cornerRadius:float rectangleTopLeftCornerRadius:float rectangleTopRightCornerRadius:float borderTopWeight:float borderBottomWeight:float effects:Effect[] stackMode:StackMode stackSpacing:float stackPaddingLeft:float stackPaddingTop:float stackPaddingRight:float stackPaddingBottom:float stackPrimarySizing:StackSize stackCounterSizing:StackSize stackChildPrimarySizing:StackSize stackChildCounterSizing:StackSize autoLayoutAbsolutePos:bool minSize:Vector fontName:FontName fontSize:float lineHeight:Number letterSpacing:Number textData:TextData styleID:int symbolData:SymbolData inheritFillStyleID:GUID prototypeInteractions:Interaction[] prototypeStartPt:Start internalOnly:bool showInSlice:bool gridRows:GUID[] gridColumns:GUID[] gridRowsSizing:Track[] gridColumnsSizing:Track[] gridRowAnchor:GUID gridColumnAnchor:GUID hyperlink:Hyperlink
    message Blob bytes:byte[]
    message PixsoMsg type:int pixsoNodes:PixsoNode[] blobs:Blob[]
";

fn schema() -> Vec<u8> {
    let plain = ["bool", "byte", "int", "uint", "float", "string"];
    let lines: Vec<Vec<&str>> = SCHEMA.lines().map(|l| l.split_whitespace().collect()).filter(|l: &Vec<_>| !l.is_empty()).collect();
    let mut w = ByteWriter::new();
    w.write_var_uint(lines.len() as u32);
    for line in &lines {
        w.write_string(line[1]);
        w.write_byte(["enum", "struct", "message"].iter().position(|kind| *kind == line[0]).unwrap() as u8);
        w.write_var_uint(line.len() as u32 - 2);
        for (number, field) in (1..).zip(&line[2..]) {
            let (name, of) = field.split_once(':').unwrap_or((field, "uint"));
            let kind = of.trim_end_matches("[]");
            let at = plain.iter().position(|p| *p == kind).map(|at| !(at as i32));
            w.write_string(name);
            w.write_var_int(at.unwrap_or_else(|| lines.iter().position(|l| l[1] == kind).unwrap() as i32));
            w.write_byte(of.ends_with("[]").into());
            w.write_var_uint(number);
        }
    }
    w.into_bytes()
}

/// Values as the schema wants them. Names of enums begin with a colon, and bytes in hex with an at sign.
fn kiwi(value: &Value) -> K {
    match value {
        Value::Bool(is) => K::Bool(*is),
        Value::Number(n) => K::Float(n.as_f64().unwrap() as f32),
        Value::String(text) => match text.split_at_checked(1) {
            Some((":", name)) => K::Enum(intern(name)),
            Some(("@", hex)) => K::Bytes((0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect()),
            _ => K::Str(text.clone()),
        },
        Value::Array(list) => K::Array(list.iter().map(kiwi).collect()),
        Value::Object(fields) => K::Object(
            fields
                .iter()
                .map(|(key, value)| {
                    let whole = |v: &Value| v.as_u64().unwrap();
                    let value = match key.as_str() {
                        "sessionID" | "localID" => K::Uint(whole(value) as u32),
                        "styleID" | "indentationLevel" | "dataBlob" => K::Int(whole(value) as i32),
                        "characterStyleIDs" => K::Array(value.as_array().unwrap().iter().map(|v| K::Int(whole(v) as i32)).collect()),
                        _ => kiwi(value),
                    };
                    (key, value)
                })
                .collect(),
        ),
        Value::Null => K::Null,
    }
}

fn id(n: u32) -> Value {
    json!({"sessionID": u32::from(n > 0), "localID": n})
}

/// A layer `n` in `parent`, where 0 is the document.
fn layer(n: u32, kind: &str, parent: u32, position: &str, more: Value) -> Value {
    let mut out = json!({
        "guid": id(n), "type": format!(":{kind}"), "phase": ":CREATED",
        "parentIndex": {"guid": id(parent), "position": position},
    });
    out.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    out
}

fn placed(x: f64, y: f64) -> Value {
    json!({"m00": 1, "m01": 0, "m02": x, "m10": 0, "m11": 1, "m12": y})
}

fn solid(r: f64, g: f64, b: f64, opacity: f64) -> Value {
    json!({"type": ":SOLID", "color": {"r": r, "g": g, "b": b, "a": 255.0 * opacity}, "opacity": opacity, "visible": true, "blendMode": ":NORMAL"})
}

fn packed(layers: &[Value]) -> Vec<u8> {
    let schema = Schema::read(&schema()).unwrap();
    encode_message("PixsoMsg", &kiwi(&json!({"pixsoNodes": layers, "blobs": []})), &schema).unwrap()
}

fn native(data: &[u8]) -> Vec<u8> {
    [HEADER, &compress_to_vec(data, CompressionLevel::Uncompressed)].concat()
}

fn pixel() -> (Vec<u8>, String) {
    let bytes = BASE64_STANDARD.decode(ONE_PIXEL).unwrap();
    let hash = Sha1::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    (bytes, hash)
}

fn archive(version: &str, schema: &[u8], data: &[u8], extra: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut put = |name: &str, data: &[u8]| {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(data).unwrap();
    };
    put("VERSION", json!({"app_version": version, "kiwi_version": "v9.97"}).to_string().as_bytes());
    put("pixso.binary", schema);
    put("Design.pix", data);
    let (bytes, hash) = pixel();
    put(&format!("{hash}.thumb.png"), b"small");
    put(&format!("{hash}.png"), &bytes);
    extra.iter().for_each(|(name, bytes)| put(name, bytes));
    z.finish().unwrap().into_inner()
}

fn file(layers: &[Value]) -> Vec<u8> {
    archive("v2.18.3.1", &schema(), &native(&packed(layers)), &[])
}

fn opened(layers: &[Value]) -> (Session, Value) {
    Session::from_file(&file(layers), "example", Fonts::new(false)).unwrap()
}

fn node(s: &mut Session, n: u32) -> Value {
    s.call("get_node", &json!({"id": format!("1:{n}"), "depth": 2})).unwrap()
}

/// The fields of a shown layer in `want`, compared one by one.
fn assert_fields(shown: &Value, want: Value) {
    for (key, value) in want.as_object().unwrap() {
        assert_eq!(&shown[key], value, "{key} of {shown:#}");
    }
}

fn card() -> Vec<Value> {
    let (_, hash) = pixel();
    let picture = json!({"type": ":IMAGE", "image": {"hash": format!("@{hash}"), "dataBlob": 3}, "imageScaleMode": ":FILL", "opacity": 1, "visible": true, "blendMode": ":NORMAL"});
    vec![
        layer(1, "CANVAS", 0, "!", json!({"name": "시작"})),
        layer(2, "FRAME", 1, "!", json!({
            "name": "Card", "transform": placed(10.0, 20.0), "size": {"x": 320, "y": 120},
            "fillPaints": [solid(51.0, 102.0, 255.0, 0.5), picture],
            "cornerRadius": 40, "rectangleTopLeftCornerRadius": 40, "rectangleTopRightCornerRadius": 40,
            "strokePaints": [solid(0.0, 0.0, 0.0, 1.0)], "borderTopWeight": 3,
            "stackMode": ":HORIZONTAL", "stackSpacing": 8, "stackPaddingLeft": 1, "stackPaddingTop": 2, "stackPaddingRight": 3, "stackPaddingBottom": 4,
            "stackPrimarySizing": ":FIXED", "stackCounterSizing": ":FIXED", "showInSlice": true,
        })),
        layer(3, "TEXT", 2, "!", json!({
            "size": {"x": 100, "y": 30}, "fontName": {"family": "Inter", "style": "Regular"},
            "lineHeight": {"value": 1.5, "units": ":PERCENT"}, "letterSpacing": {"value": 0.02, "units": ":PERCENT"}, "stackChildPrimarySizing": ":RESIZE_TO_FIT",
            "textData": {
                "characters": "One\nTwo", "characterStyleIDs": [0, 0, 0, 0, 7, 7, 7],
                "styleOverrideTable": [{"styleID": 7, "fontSize": 20, "fillPaints": [solid(255.0, 0.0, 0.0, 1.0)]}],
                "paragraphStyle": [{"listType": ":PLAIN", "indentationLevel": 1}, {"listType": ":UNORDERED_LIST", "indentationLevel": 1}],
            },
        })),
        layer(4, "GROUP", 2, "#", json!({"name": "Mark", "size": {"x": 30, "y": 30}, "autoLayoutAbsolutePos": true})),
        layer(5, "ELLIPSE", 4, "!", json!({"name": "Dot", "size": {"x": 30, "y": 30}, "visible": false, "stackChildCounterSizing": ":RESIZE_TO_FIT"})),
    ]
}

#[test]
fn a_design_keeps_its_look_and_can_be_edited_and_saved_as_fig() {
    let (mut s, skipped) = opened(&card());
    assert_eq!(skipped, json!({}));
    let pages = s.call("get_document", &json!({})).unwrap()["pages"].clone();
    assert_eq!((pages.as_array().unwrap().len(), &pages[0]["name"]), (1, &json!("시작")));
    let frame = node(&mut s, 2);
    assert_fields(&frame, json!({
        "x": 10, "y": 20, "width": 320, "height": 120, "cornerRadius": [40, 40, 0, 0], "strokeWeights": [3, 0, 0, 0], "strokeAlign": "INSIDE",
        "layoutMode": "HORIZONTAL", "padding": [2, 3, 4, 1], "itemSpacing": 8, "layoutSizingHorizontal": "FIXED",
    }));
    assert_fields(&frame["fills"][0], json!({"color": "#3366FF", "opacity": 0.5}));
    assert_fields(&frame["children"][0], json!({
        "name": "One Two", "fontSize": 14, "lineHeight": "150%", "letterSpacing": "2%", "textAutoResize": "NONE", "layoutSizingHorizontal": "FILL",
        "lists": [{"type": "NONE", "indent": 0}, {"type": "UNORDERED", "indent": 1}],
    }));
    assert_fields(&frame["children"][0]["styledRanges"][0], json!({"start": 4, "end": 7, "fontSize": 20}));
    assert_eq!(frame["children"][0]["styledRanges"][0]["fills"][0]["color"], "#FF0000");
    assert_fields(&frame["children"][1], json!({"type": "GROUP", "name": "Mark", "layoutPositioning": "ABSOLUTE"}));
    assert_eq!(frame["children"][1]["children"][0]["visible"], false);

    s.call("set_text", &json!({"id": "1:3", "text": "편집된 글"})).unwrap();
    let mut bytes = Vec::new();
    s.ed.origin.save(&mut s.ed.doc, None, Contents::Everything, &mut bytes).unwrap();
    let mut saved = Session::new(fig::open(Arc::new(bytes)).unwrap(), Fonts::new(false));
    assert_eq!(node(&mut saved, 3)["characters"], "편집된 글");
    let hash = node(&mut saved, 2)["fills"][1]["image"].as_str().unwrap().to_owned();
    assert_eq!(*saved.ed.origin.image(&hash).unwrap(), *pixel().0);
    saved.ed.doc.verify().unwrap();
}

#[test]
fn grids_limits_and_ends_of_lines_are_kept() {
    let track = |n: u32, kind: &str, value: f64| json!({"id": id(n), "type": format!(":{kind}"), "value": value});
    let gif = json!({"type": ":GIF", "imageScaleMode": ":FIT", "opacity": 255, "visible": true, "blendMode": ":NORMAL", "image": {"hash": format!("@{}", pixel().1)}});
    let (mut s, skipped) = opened(&[
        layer(1, "CANVAS", 0, "!", json!({"name": "Page"})),
        layer(2, "FRAME", 1, "!", json!({
            "size": {"x": 300, "y": 200}, "stackMode": ":GRID", "minSize": {"x": 120, "y": 0}, "fillPaints": [gif],
            "gridRows": [id(40)], "gridRowsSizing": [track(40, "FIXED", 50.0)],
            "gridColumns": [id(41), id(42)], "gridColumnsSizing": [track(41, "FLEX", 1.0), track(42, "FIXED", 80.0)],
        })),
        layer(3, "VECTOR", 2, "!", json!({"size": {"x": 20, "y": 0}, "strokeCap": ":HOLLOW_ROUND", "strokePaints": [solid(0.0, 0.0, 0.0, 1.0)], "gridRowAnchor": id(40), "gridColumnAnchor": id(42)})),
        layer(4, "TEXT", 1, "#", json!({"textData": {"characters": "Link"}, "hyperlink": {"url": "https://example.com", "guid": id(0)}})),
        layer(5, "TEXT", 1, "%", json!({"textData": {"characters": "None"}, "hyperlink": {"url": "", "guid": id(0)}})),
    ]);
    assert_eq!(skipped, json!({}));
    let grid = node(&mut s, 2);
    assert_fields(&grid, json!({"layoutMode": "GRID", "gridColumns": ["FLEX", 80], "gridRows": [50], "minWidth": 120, "minHeight": null}));
    assert_fields(&grid["fills"][0], json!({"type": "IMAGE", "scaleMode": "FIT", "opacity": null}));
    assert_fields(&grid["children"][0], json!({"strokeCap": "CIRCLE_FILLED", "gridColumn": 1, "gridRow": 0}));
    assert_eq!(node(&mut s, 4)["hyperlink"], "https://example.com");
    assert_eq!(node(&mut s, 5)["hyperlink"], Value::Null);
}

#[test]
fn heights_of_lines_follow_the_version_that_wrote_them() {
    let text = |n: u32, units: &str, value: f64| {
        let data = json!({"characters": "A"});
        layer(n, "TEXT", 1, "!", json!({"lineHeight": {"value": value, "units": format!(":{units}")}, "size": {"x": 9, "y": 9}, "fontSize": 10, "textData": data}))
    };
    let page = layer(1, "CANVAS", 0, "!", json!({"name": "Page"}));
    let layers = [page, text(2, "RAW", 1.0), text(3, "PERCENT", 1.4), text(4, "PIXELS", 18.0), text(5, "RAW", 1.3)];
    for (version, want) in [("v1.68.1", ["100%", "AUTO", "18", "130%"]), ("v2.4.4", ["AUTO", "140%", "18", "130%"])] {
        let bytes = archive(version, &schema(), &native(&packed(&layers)), &[]);
        let (mut s, _) = Session::from_file(&bytes, "lines", Fonts::new(false)).unwrap();
        for (n, want) in (2..).zip(want) {
            let shown = node(&mut s, n)["lineHeight"].clone();
            let shown = shown.as_str().map_or_else(|| if shown.is_null() { "AUTO".into() } else { shown.to_string() }, str::to_owned);
            assert_eq!(shown, want, "layer {n} of {version}");
        }
    }
}

#[test]
fn linear_gradients_run_at_a_right_angle_to_their_line() {
    // From the top center to the bottom at 7/9 of the width, with a matrix that is skewed by the
    // shape of the layer. This is a real one.
    let stop = |position: f64, r: f64| json!({"position": position, "color": {"r": r, "g": 0, "b": 0, "a": 127.5}});
    let skewed = json!({"m00": 0.257879, "m01": 0.928367, "m02": -0.12894, "m10": -1.954456, "m11": 0.542904, "m12": 1.477228});
    let gradient = json!({"type": ":GRADIENT_LINEAR", "stops": [stop(0.0, 255.0), stop(1.0, 0.0)], "transform": skewed, "opacity": 1, "visible": true, "blendMode": ":NORMAL"});
    let (mut s, _) = opened(&[
        layer(1, "CANVAS", 0, "!", json!({"name": "Page"})),
        layer(2, "RECTANGLE", 1, "!", json!({"size": {"x": 1440, "y": 342}, "fillPaints": [gradient]})),
    ]);
    let fill = node(&mut s, 2)["fills"][0].clone();
    assert_eq!(fill["stops"][0]["color"], "#FF000080");
    let got: Vec<f64> = fill["transform"].as_array().unwrap().iter().map(|n| n.as_f64().unwrap()).collect();
    for (got, want) in got.iter().zip([2.0797, 0.4223, -1.0399]) {
        assert!((got - want).abs() < 2e-3, "{got} is not {want}");
    }
}

#[test]
fn pages_leave_their_folders_and_layers_without_a_page_are_gone() {
    let (mut s, skipped) = opened(&[
        layer(3, "CANVAS", 9, "#", json!({"name": "Third"})),
        layer(1, "CANVAS", 0, "!", json!({"name": "First"})),
        layer(9, "DIRECTORY", 0, "5", json!({"name": "Folder"})),
        layer(4, "CANVAS", 0, "9", json!({"name": "Fourth"})),
        layer(2, "CANVAS", 9, "!", json!({"name": "Second"})),
        layer(5, "TEXT", 77, "!", json!({"textData": {"characters": "Lost"}})),
        layer(6, "TEXT", 5, "!", json!({"textData": {"characters": "Lost too"}})),
        layer(7, "PROD_BUTTON", 1, "!", json!({"name": "Widget", "size": {"x": 20, "y": 10}})),
        layer(8, "RECTANGLE", 1, "Z", json!({"name": "Removed", "phase": ":REMOVED"})),
    ]);
    let pages = s.call("get_document", &json!({})).unwrap()["pages"].clone();
    let names: Vec<&str> = pages.as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["First", "Second", "Third", "Fourth"]);
    assert_eq!(skipped, json!({"prototype widget": 1}));
    assert_eq!(node(&mut s, 7)["type"], "FRAME");
    for lost in [5, 6, 8] {
        assert!(s.call("get_node", &json!({"id": format!("1:{lost}")})).is_err(), "{lost}");
    }
}

/// A component on a hidden page, and a copy of it that says something else and leads somewhere.
fn button() -> Vec<Value> {
    let action = json!({"transitionNodeID": id(2), "connectionType": ":INTERNAL_NODE", "navigationType": ":NAVIGATE", "transitionType": ":DISSOLVE", "transitionDuration": 300});
    let link = |event: &str| json!({"id": id(90), "event": {"interactionType": format!(":{event}"), "transitionTimeout": 800}, "actions": [action]});
    let label = json!({"guidPath": {"guids": [id(5)]}, "textData": {"characters": "Buy"}, "fillPaints": [solid(0.0, 255.0, 0.0, 1.0)]});
    vec![
        layer(1, "CANVAS", 0, "!", json!({"name": "Page"})),
        layer(3, "CANVAS", 0, "~", json!({"name": "Internal Only Canvas", "internalOnly": true})),
        layer(2, "FRAME", 1, "!", json!({"name": "Screen", "size": {"x": 200, "y": 100}, "prototypeStartPt": {"name": "Flow 1", "position": "!"}})),
        layer(4, "SYMBOL", 3, "!", json!({"name": "Button", "size": {"x": 80, "y": 30}})),
        layer(5, "TEXT", 4, "!", json!({"name": "Label", "size": {"x": 60, "y": 20}, "textData": {"characters": "Go"}})),
        layer(6, "INSTANCE", 2, "!", json!({
            "size": {"x": 80, "y": 30}, "symbolData": {"symbolID": id(4), "symbolOverrides": [label]},
            "prototypeInteractions": [link("ON_CLICK"), link("ON_DOUBLECLICK")],
            "effects": [{"type": ":MOTION_BLUR", "radius": 4, "visible": true}],
            "fillPaints": [{"type": ":IMAGE", "image": {"hash": "@00112233445566778899aabbccddeeff00112233"}, "imageScaleMode": ":FILL", "opacity": 1, "visible": true, "blendMode": ":NORMAL"}],
        })),
    ]
}

#[test]
fn instances_keep_their_changes_and_links() {
    let (mut s, skipped) = opened(&button());
    assert_eq!(skipped, json!({"effect": 1, "interaction": 1, "missing image": 1}));
    let copy = node(&mut s, 6);
    assert_fields(&copy, json!({"type": "INSTANCE", "name": "Button"}));
    assert_eq!(copy["children"][0]["characters"], "Buy");
    assert_eq!(copy["children"][0]["fills"][0]["color"], "#00FF00");
    let links = &copy["reactions"];
    assert_eq!(links.as_array().unwrap().len(), 1, "{links:#}");
    assert_fields(&links[0], json!({"trigger": "ON_CLICK", "target": "1:2", "duration": 0.3}));
}

#[test]
fn a_design_is_imported_into_an_open_document_as_one_step() {
    let mut s = Session::blank(Fonts::new(false));
    let first = s.call("create_node", &json!({"type": "RECTANGLE", "name": "Remain"})).unwrap();
    let out = s.call("import_file", &json!({"data": BASE64_STANDARD.encode(file(&button())), "x": 50, "y": 60})).unwrap();
    assert_eq!(out["layers"], 4);
    let screen = s.call("get_node", &json!({"id": out["ids"][0], "depth": 2})).unwrap();
    assert_fields(&screen, json!({"name": "Screen", "x": 50, "y": 60, "parent": s.page.to_string()}));
    assert_eq!(screen["children"][0]["children"][0]["characters"], "Buy");
    assert_eq!(screen["children"][0]["reactions"][0]["target"], screen["id"], "links follow the new ids");
    s.call("undo", &json!({})).unwrap();
    assert!(s.call("get_node", &json!({"id": out["ids"][0]})).is_err());
    assert!(s.call("get_node", &json!({"id": first["id"]})).is_ok());

    let mut pages = button();
    pages.push(layer(7, "CANVAS", 0, "#", json!({"name": "More"})));
    pages.push(layer(8, "ELLIPSE", 7, "!", json!({"name": "Dot", "size": {"x": 5, "y": 5}})));
    let out = s.call("import_file", &json!({"data": BASE64_STANDARD.encode(file(&pages))})).unwrap();
    let shown: Vec<Value> = out["pages"].as_array().unwrap().iter().map(|id| s.call("get_node", &json!({"id": id, "depth": 1})).unwrap()).collect();
    assert_eq!((&shown[0]["name"], &shown[0]["children"][0]["name"]), (&json!("Page"), &json!("Screen")));
    assert_eq!((&shown[1]["name"], &shown[1]["children"][0]["name"]), (&json!("More"), &json!("Dot")));
    s.ed.doc.verify().unwrap();
}

#[test]
fn damaged_files_are_rejected_without_changing_the_document() {
    let mut s = Session::blank(Fonts::new(false));
    let first = s.call("create_node", &json!({"type": "RECTANGLE", "name": "Remain"})).unwrap();
    let (schema, data) = (schema(), packed(&card()));
    let payload = native(&data);
    let page = || layer(1, "CANVAS", 0, "!", json!({}));
    let version = "v2.18.3.1";
    for (why, bytes) in [
        ("header", archive(version, &schema, &data, &[])),
        ("two documents", archive(version, &schema, &payload, &[("more.pix", &payload)])),
        ("schema", archive(version, &[schema.as_slice(), &[0]].concat(), &payload, &[])),
        ("trailing message", archive(version, &schema, &native(&[data.as_slice(), &[0]].concat()), &[])),
        ("trailing frame", archive(version, &schema, &[payload.as_slice(), &[1]].concat(), &[])),
        ("truncation", archive(version, &schema, &payload[..payload.len() - 4], &[])),
        ("no pages", file(&[layer(2, "FRAME", 3, "!", json!({})), layer(3, "FRAME", 2, "!", json!({}))])),
        ("one id twice", file(&[page(), layer(2, "FRAME", 1, "!", json!({})), layer(2, "FRAME", 1, "#", json!({}))])),
        ("empty", file(&[page()])),
    ] {
        let error = s.import(&bytes, &json!({})).unwrap_err();
        assert!(error.contains(if why == "empty" { "nothing to show" } else { "Pixso" }), "{why}: {error}");
        assert_eq!(s.call("get_node", &json!({"id": first["id"]})).unwrap()["name"], "Remain");
        assert_eq!(s.ed.doc.pages().count(), 1, "{why}");
    }
    // A loop beside a page has no place either.
    let (s, _) = opened(&[page(), layer(2, "FRAME", 3, "!", json!({})), layer(3, "FRAME", 2, "!", json!({}))]);
    assert_eq!(s.ed.doc.nodes().count(), 2);
}
