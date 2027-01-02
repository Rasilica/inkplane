use super::*;
use base64::{Engine as _, prelude::BASE64_STANDARD};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("inkplane-mcp-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn server(folder: &Folder) -> Server {
    Server::new(folder.0.clone(), Err("no window".into()), 0)
}

fn ask(server: &mut Server, method: &str, params: Value) -> Value {
    server.answer(json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string().as_bytes()).unwrap()
}

/// The text of a tool's answer as JSON.
fn tool(server: &mut Server, name: &str, args: Value) -> Value {
    let result = ask(server, "tools/call", json!({"name": name, "arguments": args}))["result"].clone();
    assert_eq!(result.get("isError"), None, "{name}: {result}");
    serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap()
}

fn refused(server: &mut Server, name: &str, args: Value) -> String {
    let result = ask(server, "tools/call", json!({"name": name, "arguments": args}))["result"].clone();
    assert_eq!(result["isError"], true, "{name}: {result}");
    result["content"][0]["text"].as_str().unwrap().to_owned()
}

#[test]
fn the_handshake_follows_the_protocol() {
    let folder = Folder::new("handshake");
    let mut s = server(&folder);
    assert_eq!(ask(&mut s, "initialize", json!({"protocolVersion": "2025-03-26"}))["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(ask(&mut s, "initialize", json!({"protocolVersion": "1999-01-01"}))["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(s.answer(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#), None);
    assert_eq!(s.answer(b"{oops").unwrap()["error"]["code"], -32700);
    assert_eq!(ask(&mut s, "resources/list", json!({}))["error"]["code"], -32601);
}

#[test]
fn every_tool_has_a_schema_and_the_list_stays_short() {
    let folder = Folder::new("tools");
    let mut s = server(&folder);
    let tools = ask(&mut s, "tools/list", json!({}))["result"]["tools"].clone();
    for tool in tools.as_array().unwrap() {
        assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");
    }
    assert!(TOOLS.iter().all(|name| entry_for(name).is_some()));
    let size = tools.to_string().len();
    assert!(size < 26_000, "{size}");
}

#[test]
fn a_design_is_made_checked_and_saved() {
    let folder = Folder::new("design");
    let mut s = server(&folder);
    assert!(refused(&mut s, "get_page", json!({})).contains("open_file"));
    tool(&mut s, "new_file", json!({}));
    let draft = tool(&mut s, "begin_transaction", json!({"label": "Card"}))["transaction"].clone();
    let made = tool(&mut s, "create_node", json!({"transaction": draft, "type": "FRAME", "name": "Card", "layoutMode": "VERTICAL", "padding": 16, "fills": "#FFFFFF", "children": [
        {"type": "TEXT", "characters": "안녕하세요", "fontSize": 20, "fills": "#111111", "ref": "title"}]}));
    let shown = ask(&mut s, "tools/call", json!({"name": "render_node", "arguments": {"id": made["id"], "transaction": draft}}))["result"]["content"].clone();
    let picture = shown.as_array().unwrap().iter().find(|c| c["type"] == "image").unwrap();
    assert!(BASE64_STANDARD.decode(picture["data"].as_str().unwrap()).unwrap().starts_with(b"\x89PNG"));
    assert!(!shown[0]["text"].as_str().unwrap().contains("data"));
    assert_eq!(tool(&mut s, "apply_transaction", json!({"transaction": draft}))["applied"], true);

    assert!(refused(&mut s, "new_file", json!({})).contains("unsaved"));
    tool(&mut s, "save_file", json!({"path": "card.inkplane"}));
    assert!(refused(&mut s, "save_file", json!({"path": "card.inkplane"})).contains("exists already"));
    tool(&mut s, "export_file", json!({"path": "card.svg", "ids": [made["id"]]}));
    assert!(std::fs::read_to_string(folder.0.join("card.svg")).unwrap().starts_with("<svg"));

    assert_eq!(tool(&mut s, "list_files", json!({}))["files"], json!(["card.inkplane"]));
    tool(&mut s, "open_file", json!({"path": "card.inkplane"}));
    let found = tool(&mut s, "query_nodes", json!({"text": "안녕"}));
    assert_eq!(found["total"], 1);
}

#[test]
fn an_unsaved_transaction_survives_saving_and_switching_files() {
    let folder = Folder::new("pending");
    let mut s = server(&folder);
    tool(&mut s, "new_file", json!({}));
    let tx = tool(&mut s, "begin_transaction", json!({}))["transaction"].clone();
    let rect = tool(&mut s, "create_node", json!({"type": "RECTANGLE", "transaction": tx}));
    let saved = tool(&mut s, "save_file", json!({"path": "plan.fig"}));
    assert!(refused(&mut s, "new_file", json!({})).contains("transaction"));
    assert!(refused(&mut s, "open_file", json!({"path": "plan.fig"})).contains("transaction"));
    assert_eq!(saved["pendingTransactions"], 1);
    let found = tool(&mut s, "get_node", json!({"transaction": tx, "id": rect["id"]}));
    assert_eq!(found["type"], "RECTANGLE");
    tool(&mut s, "rollback_transaction", json!({"transaction": tx}));
    let reopened = tool(&mut s, "open_file", json!({"path": "plan.fig"}));
    assert_eq!(reopened["pages"][0]["layerCount"], 0);
    let other = tool(&mut s, "begin_transaction", json!({}))["transaction"].clone();
    tool(&mut s, "create_node", json!({"type": "FRAME", "transaction": other}));
    tool(&mut s, "new_file", json!({"discard": true}));
}

#[test]
fn a_large_edit_receipt_does_not_report_failure_after_committing() {
    let folder = Folder::new("receipt");
    let mut s = server(&folder);
    tool(&mut s, "new_file", json!({}));
    let args = json!({"type": "RECTANGLE", "ref": "가".repeat(MOST_OUTPUT / 3 + 1)});
    let commands = json!([{"name": "create_node", "args": args}]);
    for preview in [true, false] {
        let reply = tool(&mut s, "apply_transaction", json!({"commands": commands, "dryRun": preview}));
        assert_eq!(reply["applied"], !preview);
        assert_eq!(reply["truncated"], true);
        assert_eq!(reply["counts"]["created"], 1);
        assert_eq!(reply["counts"]["results"], 1);
        assert!(reply.to_string().len() < 1000);
        let doc = tool(&mut s, "get_document", json!({}));
        assert_eq!(doc["pages"][0]["layerCount"], u32::from(!preview));
        assert_eq!(reply["version"], doc["version"]);
    }
    let put = tool(&mut s, "create_node", args);
    assert_eq!(put["truncated"], true);
    assert!(put["id"].is_string());
    tool(&mut s, "undo", json!({}));
    assert_eq!(tool(&mut s, "get_document", json!({}))["pages"][0]["layerCount"], 1);
}

#[test]
fn malformed_arguments_do_not_trigger_a_command_with_defaults() {
    let folder = Folder::new("arguments");
    let mut s = server(&folder);
    tool(&mut s, "new_file", json!({}));
    tool(&mut s, "create_node", json!({"type": "FRAME"}));
    for bad in [json!([]), json!(null), json!("draft")] {
        let bad_call = ask(&mut s, "tools/call", json!({"name": "undo", "arguments": bad}));
        assert_eq!(bad_call["error"]["code"], -32602);
        assert!(refused(&mut s, "run_command", json!({"name": "undo", "arguments": bad})).contains("arguments"));
    }
    assert_eq!(tool(&mut s, "get_document", json!({}))["pages"][0]["layerCount"], 1);
    let valid = ask(&mut s, "tools/call", json!({"name": "undo"}));
    assert!(valid["result"]["content"].is_array() && valid["result"].get("isError").is_none());
    assert_eq!(tool(&mut s, "get_document", json!({}))["pages"][0]["layerCount"], 0);
}

#[test]
fn an_oversized_document_summary_does_not_hide_a_successful_open() {
    let folder = Folder::new("open-receipt");
    let mut s = server(&folder);
    let page = tool(&mut s, "new_file", json!({}))["currentPage"].clone();
    let name = "가".repeat(500);
    for _ in 0..70 {
        tool(&mut s, "run_command", json!({"name": "create_page", "arguments": {"name": name}}));
        tool(&mut s, "create_node", json!({"type": "RECTANGLE", "parent": page, "name": name}));
    }
    tool(&mut s, "save_file", json!({"path": "plan.fig"}));
    tool(&mut s, "new_file", json!({}));
    let reopened = tool(&mut s, "open_file", json!({"path": "plan.fig"}));
    assert_eq!(reopened["truncated"], true);
    assert_eq!(reopened["currentPage"], page);
    assert_eq!(reopened["counts"]["pages"], 71);
    assert!(refused(&mut s, "get_page", json!({"id": page, "depth": 1})).contains("too much"));
}

#[test]
fn an_export_includes_the_last_edit_from_a_window() {
    let folder = Folder::new("live-export");
    let mut s = server(&folder);
    tool(&mut s, "new_file", json!({}));
    let seat = Seat::new(s.session.as_mut().unwrap(), "Card".into()).unwrap();
    let hub = seat.hub();
    s.seat = Some(seat);

    let mut window = Session::blank(files::fonts());
    let mut peer = inkplane_engine::sync::Peer::new(&mut window.ed, 77, hub.epoch(), 0);
    let (connection, inbox) = hub.enter("Designer");
    hub.receive(connection, &peer.hello()).unwrap();
    for bytes in inbox.try_iter() {
        peer.receive(&mut window.ed, &bytes, &mut Vec::new()).unwrap();
    }
    assert!(peer.is_joined());
    let rect = window.call("create_node", &json!({"type": "RECTANGLE", "width": 73, "height": 41, "fills": "#008844"})).unwrap();
    hub.receive(connection, &peer.collect(&mut window.ed).unwrap().unwrap()).unwrap();

    let image = tool(&mut s, "export_file", json!({"path": "direct.png", "ids": [rect["id"]]}));
    assert_eq!((&image["width"], &image["height"]), (&json!(73), &json!(41)));
    assert!(refused(&mut s, "new_file", json!({})).contains("unsaved"));
    tool(&mut s, "update_node", json!({"id": rect["id"], "set": {"name": "새 이름"}}));
    tool(&mut s, "save_file", json!({"path": "together.fig"}));
    tool(&mut s, "open_file", json!({"path": "together.fig"}));
    let layer = tool(&mut s, "get_node", json!({"id": rect["id"]}));
    assert_eq!((layer["name"].as_str(), layer["width"].as_f64()), (Some("새 이름"), Some(73.0)));
}

#[test]
fn a_library_is_opened_beside_the_document() {
    let folder = Folder::new("library");
    let mut s = server(&folder);
    tool(&mut s, "new_file", json!({}));
    let button = tool(&mut s, "create_node", json!({"type": "COMPONENT", "name": "Button", "width": 80, "height": 30, "fills": "#3355EE"}));
    tool(&mut s, "save_file", json!({"path": "kit.inkplane"}));
    tool(&mut s, "new_file", json!({}));
    assert_eq!(tool(&mut s, "open_library", json!({"path": "kit.inkplane"}))["libraries"][0]["name"], "kit");
    assert_eq!(tool(&mut s, "get_components", json!({"library": "kit"}))["components"][0]["id"], button["id"]);
    let copy = tool(&mut s, "create_instance", json!({"library": "kit", "component": button["id"]}));
    assert_eq!(tool(&mut s, "get_node", json!({"id": copy["id"]}))["type"], "INSTANCE");
    // It stays open for the next document.
    tool(&mut s, "new_file", json!({"discard": true}));
    assert_eq!(tool(&mut s, "run_command", json!({"name": "get_libraries"}))["libraries"][0]["open"], true);
    assert!(refused(&mut s, "open_library", json!({"path": "../kit.inkplane"})).contains("outside"));
}

#[test]
fn files_outside_the_folder_are_out_of_reach() {
    let folder = Folder::new("inside");
    let other = Folder::new("outside");
    std::fs::write(other.0.join("a.svg"), "<svg/>").unwrap();
    std::os::unix::fs::symlink(&other.0, folder.0.join("link")).unwrap();
    std::os::unix::fs::symlink(other.0.join("a.svg"), folder.0.join("b.svg")).unwrap();
    let mut s = server(&folder);
    let away = other.0.join("a.svg").to_string_lossy().into_owned();
    for path in ["../a.svg", "link/a.svg", "b.svg", &away] {
        assert!(refused(&mut s, "open_file", json!({"path": path})).contains("outside"), "{path}");
    }
}

#[test]
fn saving_a_story_keeps_the_binding_and_does_not_load_the_module() {
    let folder = Folder::new("save-story");
    let mut s = server(&folder);
    tool(&mut s, "new_file", json!({}));
    let id = tool(&mut s, "create_node", json!({"type":"COMPONENT","name":"Badge"}))["id"].take();
    let component = json!({"from":"./components/Badge","name":"Badge"});
    let expected = tool(&mut s, "export_code", json!({"format":"STORYBOOK","component":component,"id":id}));
    tool(&mut s, "export_file", json!({"path":"a.stories.jsx","component":component,"ids":[id]}));
    assert_eq!(std::fs::read_to_string(folder.0.join("a.stories.jsx")).unwrap(), expected["code"]);
    refused(&mut s, "export_file", json!({"path":"x.svg","component":component,"ids":[id]}));
    assert!(!folder.0.join("x.svg").exists());
}

#[test]
fn the_component_map_is_available_to_read_only_clients() {
    let folder = Folder::new("component-map");
    let mut s = server(&folder);
    tool(&mut s, "new_file", json!({}));
    let id = tool(&mut s, "create_node", json!({"type":"COMPONENT","name":"배지"}))["id"].take();
    s.is_read_only = true;
    let tools = ask(&mut s, "tools/list", json!({}))["result"]["tools"].take();
    let entry = tools.as_array().unwrap().iter().find(|v| v["name"] == "export_component_map").expect("component map in tools/list");
    assert_eq!(entry["annotations"]["readOnlyHint"], true);
    assert_eq!(tool(&mut s, "export_component_map", json!({}))["components"][0]["id"], id);
    assert!(refused(&mut s, "export_component_map", json!({"page":"missing"})).contains("page"));
}

#[test]
fn a_reading_server_changes_nothing() {
    let folder = Folder::new("reading");
    let mut s = Server { is_read_only: true, ..server(&folder) };
    tool(&mut s, "new_file", json!({}));
    for (name, args) in [
        ("create_node", json!({"type": "FRAME"})),
        ("run_command", json!({"name": "group", "arguments": {"ids": []}})),
        ("apply_transaction", json!({"commands": []})),
        ("save_file", json!({"path": "a.inkplane"})),
    ] {
        assert!(refused(&mut s, name, args).contains("only reads"), "{name}");
    }
    let names = ask(&mut s, "tools/list", json!({}))["result"]["tools"].to_string();
    assert!(!names.contains("create_node") && !names.contains("save_file"));
}
