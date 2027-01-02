//! The program as people and scripts start it: files in, files out, exit codes.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

struct Desk(PathBuf);

impl Desk {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("inkplane-program-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn start(&self, args: &[&str], input: &str) -> Output {
        let mut program = Command::new(env!("CARGO_BIN_EXE_inkplane"));
        let mut child = program.args(args).current_dir(&self.0).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        child.wait_with_output().unwrap()
    }

    fn text(&self, args: &[&str]) -> String {
        let out = self.start(args, "");
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.text(args)).unwrap()
    }

    /// What is said when it does not work.
    fn refusal(&self, args: &[&str]) -> String {
        let out = self.start(args, "");
        assert!(!out.status.success(), "{args:?} worked");
        String::from_utf8(out.stderr).unwrap()
    }

    /// A card with Korean text, turned into a component with one instance. Returns the ids of the
    /// text and of the instance.
    fn card(&self, file: &str) -> (String, String) {
        self.text(&["new", file]);
        let steps = json!([
            {"name": "create_node", "args": {"type": "FRAME", "name": "카드", "width": 240, "height": 80, "ref": "card", "children": [{"type": "TEXT", "ref": "title", "characters": "첫 문구", "fontSize": 20}]}},
            {"name": "set_auto_layout", "args": {"id": "$card", "layoutMode": "VERTICAL", "padding": 16}},
            {"name": "create_component", "args": {"id": "$card"}},
        ]);
        let made = self.start(&["script", file, "-", "--in-place"], &steps.to_string());
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        let found = self.json(&["run", file, "query_nodes", r#"{"type":["COMPONENT","TEXT"]}"#]);
        let id = |kind: &str| found["nodes"].as_array().unwrap().iter().find(|n| n["type"] == kind).unwrap()["id"].as_str().unwrap().to_owned();
        let placed = json!({"component": id("COMPONENT"), "x": 300, "y": 0}).to_string();
        let instance = self.json(&["run", file, "create_instance", &placed, "--in-place"])["id"].as_str().unwrap().to_owned();
        (id("TEXT"), instance)
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_component_stays_one_through_a_fig_file_and_reaches_its_instance() {
    let desk = Desk::new("fig");
    let (title, instance) = desk.card("a.inkplane");
    desk.text(&["convert", "a.inkplane", "b.fig"]);
    desk.text(&["convert", "b.fig", "c.inkplane"]);

    let change = json!({"id": title, "set": {"characters": "고친 문구"}}).to_string();
    desk.text(&["run", "c.inkplane", "update_node", &change, "--in-place"]);

    let inside = json!({"in": instance, "type": "TEXT", "insideInstances": true, "full": true}).to_string();
    assert_eq!(desk.json(&["run", "c.inkplane", "query_nodes", &inside])["nodes"][0]["characters"], "고친 문구");
    let info = desk.json(&["info", "c.inkplane"]);
    assert_eq!((&info["components"], &info["instances"]), (&json!(1), &json!(1)));
}

/// A blue plate that goes 40 px to the right within a second, and a camera nobody can draw.
fn film() -> Value {
    json!({"v": "5.12.0", "nm": "이동", "fr": 30, "ip": 0, "op": 30, "w": 100, "h": 40, "layers": [
        {"ind": 1, "ty": 1, "nm": "판", "sw": 20, "sh": 20, "sc": "#0000ff", "ip": 0, "op": 30, "ks": {"p": {"a": 1, "k": [
            {"t": 0, "s": [0, 10, 0], "o": {"x": 0, "y": 0}, "i": {"x": 1, "y": 1}}, {"t": 30, "s": [40, 10, 0]}]}}},
        {"ind": 2, "ty": 13, "nm": "눈", "ip": 0, "op": 30, "ks": {}},
    ]})
}

#[test]
fn a_lottie_animation_becomes_a_moving_document_and_says_what_it_lost() {
    let desk = Desk::new("lottie");
    std::fs::write(desk.0.join("a.json"), film().to_string()).unwrap();

    let out = desk.start(&["convert", "a.json", "a.inkplane"], "");

    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stderr).contains("camera"));
    let plate = &desk.json(&["run", "a.inkplane", "query_nodes", r#"{"name": "판"}"#])["nodes"][0]["id"];
    let x = |time: f64| desk.json(&["run", "a.inkplane", "get_motion", &json!({"id": plate, "time": time}).to_string()])["layers"][0]["values"]["x"].as_f64().unwrap();
    assert!((x(1.) - x(0.) - 40.).abs() < 0.02);
    // A document of the first Inkplane is JSON too, and still read as one.
    std::fs::write(desk.0.join("b.json"), include_str!("../../../docs/orbit.inkplane.json")).unwrap();
    assert!(desk.json(&["info", "b.json"])["pages"][0]["layerCount"].as_u64().unwrap() > 100);
    std::fs::write(desk.0.join("c.json"), r#"{"name": "package", "version": "1.0.0"}"#).unwrap();
    desk.refusal(&["convert", "c.json", "c.inkplane"]);
}

#[test]
fn what_moves_is_exported_as_an_animation() {
    let desk = Desk::new("films");
    desk.text(&["new", "a.inkplane"]);
    let square = json!({"type": "RECTANGLE", "width": 10, "height": 10, "fills": "#FF0000", "motion": {"x": [{"time": 0, "value": 0}, {"time": 1, "value": 50}]}});
    let frame = json!({"type": "FRAME", "name": "Scene", "width": 100, "height": 50, "children": [square]}).to_string();
    let id = desk.json(&["run", "a.inkplane", "create_node", &frame, "--in-place"])["id"].as_str().unwrap().to_owned();
    let saved = |more: &[&str]| {
        desk.text(&[&["export", "a.inkplane", &id, "-o"], more].concat());
        std::fs::read(desk.0.join(more[0])).unwrap()
    };

    let film: Value = serde_json::from_slice(&saved(&["film.json"])).unwrap();
    assert_eq!((&film["w"], &film["h"], &film["op"], &film["nm"]), (&json!(100), &json!(50), &json!(120), &json!("Scene")));
    assert!(saved(&["film.lottie"]).starts_with(b"PK"));
    let text = |more: &[&str]| String::from_utf8(saved(more)).unwrap();
    assert!(text(&["moving.svg", "--animated"]).contains("<animateTransform") && !text(&["still.svg"]).contains("<animate"));
}

#[test]
fn files_are_not_replaced_unless_asked() {
    let desk = Desk::new("keep");
    let (title, _) = desk.card("a.inkplane");
    let before = std::fs::read(desk.0.join("a.inkplane")).unwrap();
    let change = json!({"id": title, "set": {"characters": "x"}}).to_string();

    assert!(desk.refusal(&["new", "a.inkplane"]).contains("exists already"));
    assert!(desk.refusal(&["convert", "a.inkplane", "a.inkplane"]).contains("exists already"));
    assert!(desk.refusal(&["run", "a.inkplane", "update_node", &change]).contains("--in-place"));
    assert!(desk.refusal(&["run", "a.inkplane", "update_node", &change, "-o", "a.inkplane"]).contains("--overwrite"));
    assert_eq!(std::fs::read(desk.0.join("a.inkplane")).unwrap(), before);
}

#[test]
fn storybook_exports_one_self_contained_module_and_keeps_existing_files() {
    let desk = Desk::new("stories");
    let (_, id) = desk.card("a.inkplane");
    let args = ["export", "a.inkplane", &id, "-o", "Card.stories.jsx"];
    desk.text(&args);
    let file = desk.0.join("Card.stories.jsx");
    let read = || std::fs::read_to_string(&file).unwrap();
    let text = read();
    assert!(text.contains("export default {") && text.contains("export const ") && text.contains("첫 문구"), "{text}");
    std::fs::write(&file, "hand edited").unwrap();
    desk.refusal(&args);
    assert_eq!(read(), "hand edited");
    let mapped = r#"{"from":"@team/ui","name":"Card"}"#;
    desk.text(&["export", "a.inkplane", &id, "--component", mapped, "-o", "mapped.stories.jsx"]);
    assert!(std::fs::read_to_string(desk.0.join("mapped.stories.jsx")).unwrap().contains("import { Card as Component }"));
    desk.text(&["export", "a.inkplane", &id, "--styles", "TAILWIND", "-o", "tw.stories.jsx"]);
    assert!(!std::fs::read_to_string(desk.0.join("tw.stories.jsx")).unwrap().contains("<style"));
    desk.refusal(&["export", "a.inkplane", &id, "--component", mapped, "-o", "bad.png"]);
    assert!(!desk.0.join("bad.png").exists());
    desk.text(&["export", "a.inkplane", &id, "-o", "Card.jsx"]);
    assert!(std::fs::read_to_string(desk.0.join("Card.jsx")).unwrap().contains("export function "));
}

#[test]
fn layers_go_through_jsx_to_another_document() {
    let desk = Desk::new("jsx");
    desk.card("a.inkplane");
    desk.text(&["export", "a.inkplane", "-o", "page.design.jsx"]);
    let code = std::fs::read_to_string(desk.0.join("page.design.jsx")).unwrap();
    assert!(code.contains("<Component name=\"카드\" flex=\"col\"") && code.contains("첫 문구"), "{code}");
    desk.text(&["convert", "page.design.jsx", "b.inkplane"]);
    let made = desk.json(&["run", "b.inkplane", "query_nodes", r#"{"type": "INSTANCE"}"#]);
    assert_eq!(made["total"], 1, "{made}");
    desk.text(&["export", "b.inkplane", "-o", "again.design.jsx"]);
    assert_eq!(std::fs::read_to_string(desk.0.join("again.design.jsx")).unwrap(), code);
    std::fs::write(desk.0.join("bad.jsx"), "<Frame>\n  <Box />\n</Frame>").unwrap();
    assert!(desk.refusal(&["convert", "bad.jsx", "c.inkplane"]).contains("line 2: there is no element <Box>"));
}

#[test]
fn pictures_and_code_are_written_by_the_ending_of_the_name() {
    let desk = Desk::new("export");
    desk.card("a.inkplane");
    for (name, start) in [("a.png", &b"\x89PNG"[..]), ("a.jpg", b"\xff\xd8"), ("a.webp", b"RIFF"), ("a.svg", b"<svg"), ("a.pdf", b"%PDF"), ("a.html", b"<!"), ("a.jsx", b"")] {
        assert!(desk.text(&["export", "a.inkplane", "-o", name, "--scale", "2"]).contains("bytes"), "{name}");
        assert!(std::fs::read(desk.0.join(name)).unwrap().starts_with(start), "{name}");
    }
    assert!(desk.text(&["convert", "a.inkplane", "all.pdf"]).contains("bytes"));
    assert!(desk.refusal(&["export", "a.inkplane"]).contains("-o FILE"));
}

#[test]
fn every_layer_goes_to_a_file_of_its_own_and_again_when_the_document_changes() {
    let desk = Desk::new("each");
    desk.text(&["new", "a.inkplane"]);
    for name in ["Price card", "price  Card", "a/b: c", ".."] {
        let node = json!({"type": "FRAME", "name": name, "width": 20, "height": 10, "fills": "#FF0000"}).to_string();
        desk.text(&["run", "a.inkplane", "create_node", &node, "--in-place"]);
    }
    let names = |folder: &str| {
        let mut all: Vec<String> = std::fs::read_dir(desk.0.join(folder)).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        all
    };
    desk.text(&["export", "a.inkplane", "-o", "pictures/"]);
    assert_eq!(names("pictures"), ["Layer.png", "Price card.png", "a-b- c.png", "price  Card.png"]);
    desk.text(&["export", "a.inkplane", "-o", "ui/vue/", "--format", "vue", "--styles", "TAILWIND"]);
    assert_eq!(names("ui/vue"), ["ABC.vue", "Layer.vue", "PriceCard-2.vue", "PriceCard.vue"]);
    assert!(desk.refusal(&["export", "a.inkplane", "-o", "ui/vue", "--format", "vue"]).contains("exists already"));
    desk.text(&["new", "empty.inkplane"]);
    assert!(desk.refusal(&["export", "empty.inkplane", "-o", "none/"]).contains("no layers"));
    assert!(!desk.0.join("none").exists());

    let mut watching = Command::new(env!("CARGO_BIN_EXE_inkplane")).args(["export", "a.inkplane", "-o", "live/", "--format", "html", "--watch"])
        .current_dir(&desk.0).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let appears = |name: &str| (0..100).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        desk.0.join("live").join(name).exists()
    });
    let first = appears("Price card.html");
    desk.text(&["run", "a.inkplane", "create_node", r#"{"type": "FRAME", "name": "Later", "width": 20, "height": 10}"#, "--in-place"]);
    let later = appears("Later.html");
    watching.kill().unwrap();
    watching.wait().unwrap();
    assert!(first && later, "{first} {later}");
}

#[test]
fn differences_and_problems_are_told_by_the_exit_code() {
    let desk = Desk::new("diff");
    let (title, instance) = desk.card("a.inkplane");
    assert_eq!(desk.json(&["diff", "a.inkplane", "a.inkplane"])["changed"], json!([]));
    assert_eq!(desk.text(&["check", "a.inkplane"]).trim(), "0 problems");

    // A step that makes text unreadable is not applied, and nothing is written.
    let faint = json!([{"name": "update_node", "args": {"id": title, "set": {"fills": ["#FAFAFA"]}}}]).to_string();
    let out = desk.start(&["script", "a.inkplane", &faint, "-o", "b.inkplane"], "");
    assert_eq!((out.status.code(), desk.0.join("b.inkplane").exists()), (Some(1), false), "{}", String::from_utf8_lossy(&out.stdout));

    let steps = json!([
        {"name": "update_node", "args": {"id": title, "set": {"characters": "새 글"}}},
        {"name": "delete_node", "args": {"id": instance}},
        {"name": "create_node", "args": {"type": "RECTANGLE", "name": "새 상자"}},
    ]);
    desk.text(&["script", "a.inkplane", &steps.to_string(), "-o", "b.inkplane"]);

    let out = desk.start(&["diff", "a.inkplane", "b.inkplane"], "");
    assert_eq!(out.status.code(), Some(1));
    let found: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(found["added"][0]["name"], "새 상자");
    assert_eq!(found["removed"][0]["id"], instance.as_str());
    let text = found["changed"].as_array().unwrap().iter().find(|n| n["id"] == title.as_str()).unwrap();
    assert_eq!(text["properties"]["characters"], json!(["첫 문구", "새 글"]));
}

#[test]
fn a_script_that_fails_halfway_changes_nothing() {
    let desk = Desk::new("script");
    let (title, _) = desk.card("a.inkplane");
    let steps = json!([{"name": "delete_node", "args": {"id": title}}, {"name": "delete_node", "args": {"id": "9:999"}}]).to_string();
    let before = std::fs::read(desk.0.join("a.inkplane")).unwrap();
    let out = desk.start(&["script", "a.inkplane", &steps, "--in-place"], "");
    assert!(!out.status.success());
    assert_eq!(std::fs::read(desk.0.join("a.inkplane")).unwrap(), before);
}

#[test]
fn a_model_works_over_standard_input() {
    let desk = Desk::new("mcp");
    let (title, _) = desk.card("a.inkplane");
    let ask = |id: u32, name: &str, args: Value| json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}}).to_string();
    let lines = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}}).to_string(),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string(),
        "not json".into(),
        ask(2, "update_node", json!({"id": title, "set": {"characters": "모델이 고친 문구"}})),
        ask(3, "render_node", json!({"id": title})),
        ask(4, "save_file", json!({"path": "../outside.inkplane"})),
        ask(5, "save_file", json!({"path": "b.inkplane"})),
    ];
    let out = desk.start(&["mcp", "a.inkplane", "--folder", "."], &(lines.join("\n") + "\n"));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let answers: Vec<Value> = String::from_utf8(out.stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let answer = |id: u32| answers.iter().find(|a| a["id"] == id).unwrap();
    assert_eq!(answer(1)["result"]["serverInfo"]["name"], "inkplane");
    assert!(answer(3)["result"]["content"].as_array().unwrap().iter().any(|c| c["type"] == "image"));
    assert_eq!(answer(4)["result"]["isError"], true);
    assert_ne!(answer(5)["result"]["isError"], true, "{}", answer(5));
    assert!(desk.text(&["run", "b.inkplane", "get_node", &json!({"id": title}).to_string()]).contains("모델이 고친 문구"));
}

#[test]
fn help_and_commands_are_listed() {
    let desk = Desk::new("help");
    assert!(desk.text(&["help"]).contains("inkplane export"));
    assert!(desk.text(&["commands"]).contains("update_node"));
    assert!(desk.text(&["commands", "query_nodes"]).contains("insideInstances "));
    assert!(desk.json(&["commands", "--json"]).as_array().unwrap().len() > 28);
    assert!(desk.text(&["licenses"]).contains("MIT"));
    assert!(desk.refusal(&["commands", "nothing"]).contains("there is no command"));
    assert!(desk.refusal(&["paint"]).contains("inkplane help"));
    assert!(desk.refusal(&["info", "missing.fig"]).contains("missing.fig"));
}
