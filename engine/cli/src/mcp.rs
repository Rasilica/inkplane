//! Model Context Protocol over standard input and output: one JSON message on each line.
//!
//! Models get a short list of tools and can look up the rest. Files are limited to one folder.

use crate::{
    files::{self, Result},
    flags::Flags,
    http::Windows,
    live,
    seat::Seat,
};
use inkplane_engine::api::{
    Session,
    catalog::{ENTRIES, Role, TOOLS, entry_for},
};
use serde_json::{Map, Value, json};
use std::{
    io::{BufRead, Read, Write},
    path::{Component, Path, PathBuf},
};

const VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];
/// Longest message that is read.
const MOST_INPUT: u64 = 64 << 20;
/// Longest text result in bytes.
const MOST_OUTPUT: usize = 100_000;

const GUIDE: &str = "Inkplane edits design documents made of nested layers. Open or start a document, call get_document, \
then read only what the task needs with get_page, query_nodes and get_node. For changes call begin_transaction, give its id as \
`transaction` to every edit, look at the result with render_node (compare: true), and call validate_changes. Fix what it reports, then \
apply_transaction, or rollback_transaction to drop everything. Use auto layout, components, styles and variables of the document \
instead of loose copies. Pass `expect` to update_node when a value must not have changed since you read it. \
list_commands shows further commands for run_command. open_window lets a person watch and edit the same document in a browser; \
afterwards get_selection returns what they have selected, and their changes arrive between your calls.";

struct Server {
    session: Option<Session>,
    /// Version of the document that is on disk.
    saved: u64,
    /// The windows people have open, and the place beside them.
    windows: Option<Windows>,
    seat: Option<Seat>,
    window: Result<PathBuf>,
    port: u16,
    /// Where the open document came from or was saved to.
    path: Option<PathBuf>,
    folder: PathBuf,
    is_read_only: bool,
    offers_all: bool,
}

pub fn serve(file: Option<&str>, flags: &Flags) -> Result<()> {
    let folder = Path::new(flags.get("folder").unwrap_or("."));
    let folder = folder.canonicalize().map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut server = Server::new(folder, live::window(flags), live::port(flags)?);
    (server.is_read_only, server.offers_all) = (flags.has("read-only"), flags.has("all-tools"));
    if let Some(file) = file {
        let path = Path::new(file).canonicalize().map_err(|e| format!("{file}: {e}"))?;
        server.show(files::open(&path)?, Some(path))?;
        files::add_libraries(server.session.as_mut().ok_or(NOTHING)?, &flags.libraries)?;
    }
    let mut input = std::io::stdin().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        let length = input.by_ref().take(MOST_INPUT).read_until(b'\n', &mut line).map_err(|e| e.to_string())?;
        if length == 0 {
            return Ok(());
        }
        if length as u64 == MOST_INPUT {
            return Err("a message is too long".into());
        }
        if let Some(answer) = server.answer(&line) {
            let mut out = std::io::stdout().lock();
            writeln!(out, "{answer}").and_then(|()| out.flush()).map_err(|e| e.to_string())?;
        }
    }
}

impl Server {
    fn new(folder: PathBuf, window: Result<PathBuf>, port: u16) -> Self {
        Self { session: None, saved: 0, windows: None, seat: None, window, port, path: None, folder, is_read_only: false, offers_all: false }
    }

    /// Continue with another document. Windows show the one before no longer.
    fn show(&mut self, mut session: Session, path: Option<PathBuf>) -> Result<()> {
        self.seat = None;
        if let Some(old) = &mut self.session {
            session.ed.libraries = std::mem::take(&mut old.ed.libraries);
        }
        if let Some(windows) = &self.windows {
            windows.show(None)?;
        }
        (self.saved, self.session, self.path) = (session.ed.doc.version(), Some(session), path);
        Ok(())
    }

    fn open_window(&mut self) -> Result<Value> {
        let session = self.session.as_mut().ok_or(NOTHING)?;
        let windows = match &mut self.windows {
            Some(windows) => windows,
            none => none.insert(Windows::open(self.window.clone()?, self.port)?),
        };
        if self.seat.is_none() {
            let name = self.path.as_deref().map_or("Untitled".into(), files::stem);
            let seat = Seat::new(session, name)?;
            windows.show(Some(seat.hub()))?;
            self.seat = Some(seat);
        }
        Ok(said(&json!({"address": windows.address(), "note": "Give this address to the person. It works in a browser on this computer while this server runs. Changes reach the file with save_file."})))
    }

    /// Exchange changes with the windows.
    fn sync(&mut self) -> Result<()> {
        match (&mut self.seat, &mut self.session) {
            (Some(seat), Some(session)) => seat.sync(session),
            _ => Ok(()),
        }
    }

    fn answer(&mut self, line: &[u8]) -> Option<Value> {
        if line.trim_ascii().is_empty() {
            return None;
        }
        let failure = |id: Value, code: i32, message: &str| Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}));
        let Ok(message) = serde_json::from_slice::<Value>(line) else {
            return failure(Value::Null, -32700, "the message is not JSON");
        };
        let id = message.get("id").cloned();
        let Some(method) = message["method"].as_str() else {
            return failure(id.unwrap_or(Value::Null), -32600, "the message has no method");
        };
        // Notifications get no answer.
        let id = id?;
        let params = &message["params"];
        let result = match method {
            "initialize" => {
                let wanted = params["protocolVersion"].as_str().unwrap_or_default();
                let version = VERSIONS.iter().find(|v| **v == wanted).unwrap_or(&VERSIONS[0]);
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "inkplane", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": GUIDE,
                })
            }
            "ping" => json!({}),
            "tools/list" => json!({"tools": self.tools()}),
            "tools/call" => {
                let Some(name) = params["name"].as_str() else { return failure(id, -32602, "say which tool to call") };
                let empty = Map::new();
                let Some(args) = params.get("arguments").map_or(Some(&empty), Value::as_object) else {
                    return failure(id, -32602, "arguments must be an object");
                };
                self.call(name, args).unwrap_or_else(|error| json!({"content": [{"type": "text", "text": error}], "isError": true}))
            }
            _ => return failure(id, -32601, "there is no such method"),
        };
        Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }

    fn allows(&self, role: Role) -> bool {
        role != Role::Edit || !self.is_read_only
    }

    fn tools(&self) -> Vec<Value> {
        let text = |about: &str| json!({"type": "string", "description": about});
        let tool = |name: &str, about: &str, properties: Value, required: &[&str], reads: bool| {
            json!({"name": name, "description": about, "annotations": {"readOnlyHint": reads},
                "inputSchema": {"type": "object", "properties": properties, "required": required, "additionalProperties": false}})
        };
        let mut out = vec![
            tool("open_file", "Open a .fig, .jam, .deck, .inkplane, .inkplane.json, .svg, .sketch, .pen, .pix, .lottie, Lottie .json, .drawio, .html, .jsx (layers as JSX), .md or .mmd (Mermaid) file. The open document is closed.", json!({"path": text("file in the folder of this server"), "discard": {"type": "boolean", "description": "drop unsaved changes and open transactions"}}), &["path"], false),
            tool("new_file", "Start an empty document.", json!({"discard": {"type": "boolean", "description": "drop unsaved changes and open transactions"}}), &[], false),
            tool("list_files", "Design documents in the folder of this server.", json!({}), &[], true),
            tool("open_library", "Open another document as a library, beside the open one. Its components, styles and variables are read with `library` in get_components, get_styles and get_variables, and used with create_instance or import_from_library. get_libraries tells what changed in it since.", json!({"path": text("file in the folder of this server"), "name": text("name of the library, by default that of the file")}), &["path"], true),
        ];
        if !self.is_read_only {
            out.push(tool("open_window", "Get an address where a person can see and edit the open document together with you.", json!({}), &[], true));
            out.push(tool("save_file", "Save the document as .inkplane or .fig. Open transactions are not included.", json!({"path": text("file in the folder of this server"), "overwrite": {"type": "boolean", "description": "replace an existing file"}}), &["path"], false));
            out.push(tool(
                "export_file",
                "Write PNG, JPG, WEBP, SVG, PDF, PPTX, Lottie (.json or .lottie), HTML, JSX (React), .vue, .stories.jsx (Storybook) or .design.jsx (the layers, as create_from_jsx reads them), by the ending of the path. A PPTX gets a slide for each layer, or for each frame of the page.",
                json!({"path": text("file in the folder of this server"), "ids": {"type": "array", "description": "layers, or the current page"}, "scale": {"type": "number", "description": "pixels for each unit"},
                    "animated": {"type": "boolean", "description": "an SVG that moves as its layers do"},
                    "styles": {"type":"string","enum":["CSS","TAILWIND"]}, "component": {"type":"object","description":"for .stories.jsx, as in export_code"},
                    "overwrite": {"type": "boolean", "description": "replace an existing file"}}),
                &["path"],
                false,
            ));
        }
        let shown = ENTRIES.iter().filter(|e| self.allows(e.role) && (self.offers_all || TOOLS.contains(&e.name)));
        out.extend(shown.map(|e| json!({"name": e.name, "description": e.about, "annotations": {"readOnlyHint": e.role == Role::Read}, "inputSchema": e.schema()})));
        if !self.offers_all {
            out.push(tool("list_commands", "Further commands, or the arguments of one.", json!({"name": text("command to describe")}), &[], true));
            out.push(tool("run_command", "Run a command from list_commands.", json!({"name": text("command"), "arguments": {"type": "object", "description": "its arguments"}}), &["name"], false));
        }
        out
    }

    fn call(&mut self, name: &str, args: &Map<String, Value>) -> Result<Value> {
        let given = |key: &str| args.get(key).and_then(Value::as_str);
        let flag = |key: &str| args.get(key).and_then(Value::as_bool).unwrap_or(false);
        let path = |server: &Self| server.within(given("path").ok_or("`path` is needed")?);
        if self.is_read_only && matches!(name, "save_file" | "export_file" | "open_window") {
            return Err("this server only reads".into());
        }
        match name {
            "open_file" => {
                self.may_close(flag("discard"))?;
                let path = path(self)?;
                self.show(files::open(&path)?, Some(path))?;
                self.document("get_document", &Map::new())
            }
            "new_file" => {
                self.may_close(flag("discard"))?;
                self.show(Session::blank(files::fonts()), None)?;
                self.document("get_document", &Map::new())
            }
            "open_library" => {
                let path = path(self)?;
                let name = given("name").map_or_else(|| files::stem(&path), str::to_owned);
                self.session.as_mut().ok_or(NOTHING)?.ed.libraries.add(&name, files::open(&path)?)?;
                self.document("get_libraries", &Map::new())
            }
            "open_window" => self.open_window(),
            "list_files" => Ok(said(&json!({"folder": self.folder, "open": self.path, "files": self.files()?}))),
            "save_file" => {
                let path = path(self)?;
                self.sync()?;
                let session = self.session.as_mut().ok_or(NOTHING)?;
                files::save(session, &path, flag("overwrite"))?;
                self.saved = session.ed.doc.version();
                self.path = Some(path.clone());
                let mut receipt = json!({"saved": path});
                let pending = session.pending_transactions();
                if pending > 0 {
                    receipt["pendingTransactions"] = pending.into();
                    receipt["note"] = "These transactions are still open and were not saved.".into();
                }
                Ok(said(&receipt))
            }
            "export_file" => {
                let path = path(self)?;
                self.sync()?;
                let wanted = args.iter().filter(|(k, _)| matches!(k.as_str(), "ids" | "scale" | "animated" | "component" | "styles")).map(|(k, v)| (k.clone(), v.clone())).collect();
                Ok(said(&files::export(self.session.as_mut().ok_or(NOTHING)?, wanted, &path, flag("overwrite"))?))
            }
            "list_commands" => {
                let about = match given("name") {
                    Some(name) => crate::commands::help(entry_for(name).ok_or_else(|| format!("there is no command `{name}`"))?, true),
                    None => {
                        let rest = ENTRIES.iter().filter(|e| !TOOLS.contains(&e.name) && self.allows(e.role));
                        rest.map(|e| format!("{}: {}", e.name, e.about)).collect::<Vec<_>>().join("\n")
                    }
                };
                Ok(json!({"content": [{"type": "text", "text": about}]}))
            }
            "run_command" => {
                let empty = Map::new();
                let inner = args.get("arguments").map_or(Some(&empty), Value::as_object).ok_or("arguments must be an object")?;
                self.document(given("name").ok_or("`name` is needed")?, inner)
            }
            name => self.document(name, args),
        }
    }

    /// Run a command of the engine and show pictures as pictures.
    fn document(&mut self, name: &str, args: &Map<String, Value>) -> Result<Value> {
        let entry = entry_for(name).ok_or_else(|| format!("there is no tool `{name}`"))?;
        if !self.allows(entry.role) || self.is_read_only && matches!(name, "apply_transaction" | "paste_nodes" | "add_image" | "make_picture" | "vectorize") {
            return Err("this server only reads".into());
        }
        self.sync()?;
        let session = self.session.as_mut().ok_or(NOTHING)?;
        let person = self.seat.as_ref().filter(|_| name == "get_selection").and_then(|seat| seat.follow(session));
        let mut value = session.call(name, &Value::Object(args.clone()))?;
        if let Some(person) = person {
            value["selectedBy"] = person.into();
        }
        self.sync()?;
        let mime = value.get("mime").and_then(Value::as_str).filter(|m| m.starts_with("image/") && !m.contains("svg")).map(str::to_owned);
        let mut pictures = Vec::new();
        if let (Some(mime), Some(object)) = (mime, value.as_object_mut()) {
            for (key, title) in [("before", "before"), ("data", "now")] {
                if let Some(data) = object.shift_remove(key) {
                    pictures.push(json!({"type": "text", "text": title}));
                    pictures.push(json!({"type": "image", "data": data, "mimeType": mime}));
                }
            }
        }
        let text = value.to_string();
        if text.len() > MOST_OUTPUT {
            // A tool that already changed the document must not invite a destructive retry.
            if (entry.role == Role::Read && !matches!(name, "get_document" | "get_libraries")) || name == "copy_nodes" {
                return Err(format!("the answer has {} bytes, which is too much; ask for fewer levels, fewer layers or use limit and offset", text.len()));
            }
            let version = self.session.as_ref().ok_or(NOTHING)?.ed.doc.version();
            let mut receipt = json!({"truncated": true, "bytes": text.len(), "version": version});
            for key in ["id", "currentPage", "ok", "applied", "version"] {
                if let Some(field) = value.get(key) {
                    receipt[key] = field.clone();
                }
            }
            for key in ["ids", "pages", "libraries", "created", "updated", "deleted", "results", "newProblems"] {
                if let Some(list) = value.get(key).and_then(Value::as_array) {
                    receipt["counts"][key] = list.len().into();
                }
            }
            return Ok(said(&receipt));
        }
        let mut content = vec![json!({"type": "text", "text": text})];
        content.append(&mut pictures);
        Ok(json!({"content": content}))
    }

    fn may_close(&mut self, discard: bool) -> Result<()> {
        self.sync()?;
        match &self.session {
            Some(s) if !discard && s.pending_transactions() > 0 => {
                Err("the open document has unsaved transactions; apply or roll them back first, or pass discard: true".into())
            }
            Some(s) if !discard && s.ed.doc.version() != self.saved => Err("the open document has unsaved changes; save it or pass discard: true".into()),
            _ => Ok(()),
        }
    }

    /// A path inside the folder of this server. Links that lead outside are refused.
    fn within(&self, given: &str) -> Result<PathBuf> {
        let refused = || format!("{given} is outside of {}", self.folder.display());
        let path = self.folder.join(given);
        if path.components().any(|c| c == Component::ParentDir) {
            return Err(refused());
        }
        let parent = path.parent().ok_or_else(refused)?;
        let parent = parent.canonicalize().map_err(|e| format!("{}: {e}", parent.display()))?;
        let whole = parent.join(path.file_name().ok_or_else(refused)?);
        let real = if whole.exists() { whole.canonicalize().map_err(|e| format!("{given}: {e}"))? } else { whole };
        if real.starts_with(&self.folder) { Ok(real) } else { Err(refused()) }
    }

    fn files(&self) -> Result<Vec<String>> {
        const MOST: usize = 500;
        const DEEPEST: usize = 6;
        let mut out = Vec::new();
        let mut open = vec![(self.folder.clone(), 0)];
        while let Some((folder, depth)) = open.pop() {
            // Folders that cannot be read are left out.
            for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
                let Ok(kind) = entry.file_type() else { continue };
                if name.starts_with('.') || name == "node_modules" || name == "target" {
                    continue;
                }
                if kind.is_dir() && depth < DEEPEST {
                    open.push((path, depth + 1));
                } else if kind.is_file() && (files::is_document(&path) || name.ends_with(".inkplane.json")) {
                    out.push(path.strip_prefix(&self.folder).unwrap_or(&path).to_string_lossy().into_owned());
                }
            }
            if out.len() >= MOST {
                break;
            }
        }
        out.sort();
        out.truncate(MOST);
        Ok(out)
    }
}

const NOTHING: &str = "no document is open; call open_file or new_file first";

fn said(value: &Value) -> Value {
    json!({"content": [{"type": "text", "text": value.to_string()}]})
}

#[cfg(test)]
#[path = "tests_mcp.rs"]
mod tests;
