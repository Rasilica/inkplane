//! What can be typed after `inkplane`.

use crate::{
    files::{self, Result},
    flags::Flags,
    live, mcp,
};
use inkplane_engine::{
    api::{
        Session,
        catalog::{ENTRIES, Entry, Role, entry_for},
    },
    export::code::component_name,
    fields::{self, move_blobs},
    node::{Line, Node},
};
use serde_json::{Map, Value, json};
use std::{
    collections::BTreeSet,
    io::{Read, Write},
    path::Path,
    process::ExitCode,
    sync::Arc,
};

/// How often a watched file is looked at.
const WATCHING: std::time::Duration = std::time::Duration::from_millis(300);

const USAGE: &str = "\
Inkplane - design documents on the command line. Works without a network.

  inkplane new OUT.inkplane                 start an empty document
  inkplane info FILE                        pages, counts, fonts and missing fonts
  inkplane run FILE COMMAND [JSON|-]        run one command; see `inkplane commands`
  inkplane script FILE [JSON|-]             run a list of {\"name\", \"args\"} as one step
  inkplane export FILE [ID...] -o OUT.png   PNG, JPG, WEBP, SVG, PDF, PPTX, Lottie .json, .lottie, HTML, JSX (React),
                                            .vue, .stories.jsx (Storybook) or .design.jsx (the layers, to be read again)
  inkplane export FILE [ID...] -o DIR/      a file for each layer, or for each on the page, of the --format png, vue, stories.jsx…
  inkplane convert IN OUT                   between .fig, .inkplane, .svg and pictures; also from .inkplane.json,
                                            .jam (FigJam), .deck (Figma Slides), .sketch, .pen, .pix, .lottie, Lottie .json, .drawio, .html, .mhtml, .jsx (layers as JSX), .md and .mmd (Mermaid)
  inkplane check FILE [ID]                  design problems; exits with 1 when there are errors
  inkplane diff OLD NEW                     layers added, removed and changed
  inkplane commands [NAME] [--json]         commands with their arguments
  inkplane live FILE                        edit in a browser on this computer, also with several windows
  inkplane mcp [FILE]                       serve language models over standard input and output
  inkplane licenses                         licences of the works of others in this program

Commands that change a document need -o OUT or --in-place. Existing files are kept unless
--overwrite is given.

Options:  -o, --out FILE   --in-place   --overwrite   --page ID   --scale N   --width N
  --height N   --max-size N   --quality N   --background #RRGGBB   --limit N   --json
  export:  --animated (an SVG that moves)   --styles CSS|TAILWIND   --watch (again when FILE changes)
  stories:  --component JSON (an import with from, name and optional props)   --preview MODULE (CSF 4)
  --library [NAME=]FILE   open FILE to take components, styles and variables from; can be repeated
  live, mcp:  --window Inkplane.html (the editor, beside this program by default)   --port N
  mcp:  --folder DIR (files it may use, the current folder by default)   --read-only   --all-tools
";

pub fn run(args: &[String]) -> Result<ExitCode> {
    let flags = Flags::read(args)?;
    let words: Vec<&str> = flags.words.iter().map(String::as_str).collect();
    let is_help = flags.has("help") || matches!(words[..], [] | ["help"]);
    match words[..] {
        _ if is_help => print(USAGE)?,
        ["new", out] => files::save(&mut Session::blank(files::fonts()), Path::new(out), flags.has("overwrite"))?,
        ["info", file] => print_json(&info(&mut open(file, &flags)?)?)?,
        ["run", file, name] => return one(file, name, None, &flags),
        ["run", file, name, params] => return one(file, name, Some(params), &flags),
        ["script", file] => return script(file, "-", &flags),
        ["script", file, list] => return script(file, list, &flags),
        ["export", file, ref ids @ ..] => watched(file, &flags, |again| export(&mut open(file, &flags)?, ids, out(&flags)?, &flags, again))?,
        ["convert", from, to] => convert(from, to, &flags)?,
        ["check", file] => return check(file, None, &flags),
        ["check", file, id] => return check(file, Some(id), &flags),
        ["diff", old, new] => return diff(old, new),
        ["commands"] => print(&listing(flags.has("json")))?,
        ["commands", name] => print(&help(entry_for(name).ok_or_else(|| format!("there is no command `{name}`"))?, flags.has("json")))?,
        ["licenses"] => print(include_str!("../../THIRD-PARTY.txt"))?,
        ["live", file] => live::run(file, &flags)?,
        ["mcp"] => mcp::serve(None, &flags)?,
        ["mcp", file] => mcp::serve(Some(file), &flags)?,
        [name, ..] => return Err(format!("`{name}` does not fit; see `inkplane help`")),
        [] => unreachable!("handled as help"),
    }
    Ok(ExitCode::SUCCESS)
}

fn print(text: &str) -> Result<()> {
    // A reader such as `head` may close the pipe early.
    match writeln!(std::io::stdout().lock(), "{}", text.trim_end()) {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => Err(e.to_string()),
        _ => Ok(()),
    }
}

fn print_json(value: &Value) -> Result<()> {
    print(&serde_json::to_string_pretty(value).map_err(|e| e.to_string())?)
}

fn open(file: &str, flags: &Flags) -> Result<Session> {
    let mut session = files::open(Path::new(file))?;
    files::add_libraries(&mut session, &flags.libraries)?;
    if let Some(page) = flags.get("page") {
        session.call("set_page", &json!({"id": page}))?;
    }
    Ok(session)
}

fn out(flags: &Flags) -> Result<&str> {
    flags.get("out").ok_or_else(|| "say where to write with -o FILE".into())
}

fn info(session: &mut Session) -> Result<Value> {
    let mut all = session.call("get_document", &Value::Null)?;
    all["fonts"] = session.call("get_fonts", &Value::Null)?["used"].take();
    Ok(all)
}

/// The JSON given on the command line, or on standard input for `-`.
fn params(text: Option<&str>) -> Result<Value> {
    let read;
    let text = match text {
        None => return Ok(json!({})),
        Some("-") => {
            let mut all = String::new();
            std::io::stdin().read_to_string(&mut all).map_err(|e| e.to_string())?;
            read = all;
            &read
        }
        Some(text) => text,
    };
    serde_json::from_str(text).map_err(|e| format!("the arguments are not JSON: {e}"))
}

/// Where a changed document goes. Checked before the work is done.
fn target<'a>(file: &'a str, flags: &'a Flags) -> Result<(&'a Path, bool)> {
    match flags.get("out") {
        Some(out) if !flags.has("overwrite") && Path::new(out).exists() => Err(format!("{out} exists already; add --overwrite to replace it")),
        Some(out) => Ok((Path::new(out), flags.has("overwrite"))),
        None if flags.has("in-place") && files::is_document(Path::new(file)) => Ok((Path::new(file), true)),
        None => Err("this changes the document; add -o OUT.inkplane or --in-place".into()),
    }
}

fn one(file: &str, name: &str, given: Option<&str>, flags: &Flags) -> Result<ExitCode> {
    let entry = entry_for(name).ok_or_else(|| format!("there is no command `{name}`; see `inkplane commands`"))?;
    let changes = entry.role == Role::Edit || matches!(name, "apply_transaction" | "paste_nodes" | "add_image" | "make_picture" | "vectorize");
    let place = if changes { Some(target(file, flags)?) } else { None };
    let mut session = open(file, flags)?;
    let result = session.call(name, &params(given)?)?;
    let applied = result.get("applied") != Some(&Value::Bool(false));
    if let Some((path, overwrite)) = place.filter(|_| applied) {
        files::save(&mut session, path, overwrite)?;
    }
    print_json(&result)?;
    Ok(if applied { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

fn script(file: &str, list: &str, flags: &Flags) -> Result<ExitCode> {
    let commands = params(Some(list))?;
    one(file, "apply_transaction", Some(&json!({"commands": commands}).to_string()), flags)
}

/// Do something with a file, and with `--watch` whenever it has changed.
fn watched(file: &str, flags: &Flags, work: impl Fn(bool) -> Result<()>) -> Result<()> {
    let stamp = || std::fs::metadata(file).and_then(|m| Ok((m.modified()?, m.len()))).ok();
    let mut seen = stamp();
    work(false)?;
    while flags.has("watch") {
        std::thread::sleep(WATCHING);
        let now = stamp();
        if now.is_none() || now == seen {
            continue;
        }
        seen = now;
        // A document that is half written or broken for now is read again after the next change.
        if let Err(error) = work(true) {
            eprintln!("inkplane: {error}");
        }
    }
    Ok(())
}

fn export(session: &mut Session, ids: &[&str], to: &str, flags: &Flags, again: bool) -> Result<()> {
    let args = options(flags)?;
    let overwrite = flags.has("overwrite") || again;
    if to.ends_with(['/', '\\']) || Path::new(to).is_dir() {
        return export_each(session, ids, Path::new(to), flags, overwrite);
    }
    export_one(session, ids, Path::new(to), args, overwrite)
}

/// A file for each layer, with its name.
fn export_each(session: &mut Session, ids: &[&str], folder: &Path, flags: &Flags, overwrite: bool) -> Result<()> {
    let format = flags.get("format").unwrap_or("png").trim_start_matches('.');
    let page = session.call("get_page", &Value::Null)?;
    let all: Vec<&str> = page["children"].as_array().into_iter().flatten().filter_map(|n| n["id"].as_str()).collect();
    let ids = if ids.is_empty() { &all[..] } else { ids };
    if ids.is_empty() {
        return Err("the page has no layers".into());
    }
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut taken = BTreeSet::new();
    for id in ids {
        let layer = session.call("get_node", &json!({"id": id}))?;
        let name = file_name(layer["name"].as_str().unwrap_or_default(), matches!(format, "jsx" | "tsx" | "vue" | "stories.jsx"));
        // Names that differ only in case are one file on most computers.
        let free = (1..).map(|n| if n == 1 { name.clone() } else { format!("{name}-{n}") }).find(|name| taken.insert(name.to_lowercase())).unwrap_or(name);
        export_one(session, &[id], &folder.join(format!("{free}.{format}")), options(flags)?, overwrite)?;
    }
    Ok(())
}

/// The name of a layer as one of a file. Components are called what their code calls them.
fn file_name(name: &str, is_component: bool) -> String {
    if is_component {
        return component_name(name);
    }
    let plain: String = name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '-' } else { c }).take(100).collect();
    let plain = plain.trim_matches(['.', ' ']);
    if plain.is_empty() { "Layer".into() } else { plain.into() }
}

/// What is asked of an export, apart from its layers and its place.
fn options(flags: &Flags) -> Result<Map<String, Value>> {
    let mut args = Map::new();
    for (flag, key) in [("scale", "scale"), ("width", "width"), ("height", "height"), ("max-size", "maxSize"), ("quality", "quality")] {
        if let Some(value) = flags.number(flag)? {
            let value = if flag == "quality" { json!(value as u8) } else { json!(value) };
            args.insert(key.into(), value);
        }
    }
    if flags.has("animated") {
        args.insert("animated".into(), true.into());
    }
    if let Some(color) = flags.get("background") {
        args.insert("background".into(), color.into());
    }
    if let Some(component) = flags.get("component") {
        args.insert("component".into(), params(Some(component))?);
    }
    if let Some(preview) = flags.get("preview") {
        args.insert("preview".into(), preview.into());
    }
    if let Some(styles) = flags.get("styles") {
        args.insert("styles".into(), styles.to_ascii_uppercase().into());
    }
    Ok(args)
}

fn export_one(session: &mut Session, ids: &[&str], to: &Path, mut args: Map<String, Value>, overwrite: bool) -> Result<()> {
    if !ids.is_empty() {
        args.insert("ids".into(), json!(ids));
    }
    let made = files::export(session, args, to, overwrite)?;
    let size = made.get("width").map_or(String::new(), |w| format!("{w}×{}, ", made["height"]));
    let notes = made["notes"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let notes: String = notes.map(|note| format!("\n  {note}")).collect();
    print(&format!("{}: {size}{} bytes{notes}", to.display(), made["bytes"]))
}

fn convert(from: &str, to: &str, flags: &Flags) -> Result<()> {
    let mut session = open(from, flags)?;
    if files::is_document(Path::new(to)) {
        return files::save(&mut session, Path::new(to), flags.has("overwrite"));
    }
    if !matches!(files::extension(Path::new(to)).as_str(), "pdf" | "pptx") || flags.get("page").is_some() {
        return export(&mut session, &[], to, flags, false);
    }
    // A PDF or a presentation gets every frame of every page.
    let document = session.call("get_document", &Value::Null)?;
    let mut frames = Vec::new();
    for page in document["pages"].as_array().into_iter().flatten() {
        let page = session.call("get_page", &json!({"id": page["id"]}))?;
        frames.extend(page["children"].as_array().into_iter().flatten().filter_map(|n| n["id"].as_str().map(str::to_owned)));
    }
    export(&mut session, &frames.iter().map(String::as_str).collect::<Vec<_>>(), to, flags, false)
}

fn check(file: &str, id: Option<&str>, flags: &Flags) -> Result<ExitCode> {
    let mut session = open(file, flags)?;
    let mut args = Map::new();
    if let Some(id) = id {
        args.insert("id".into(), id.into());
    }
    if let Some(limit) = flags.number("limit")? {
        args.insert("limit".into(), json!(limit as u64));
    }
    let found = session.call("inspect_design", &args.into())?;
    let problems = found["problems"].as_array().map_or(&[][..], Vec::as_slice);
    if flags.has("json") {
        print_json(&found)?;
    } else {
        let line = |p: &Value| {
            let word = |key: &str| p[key].as_str().unwrap_or_default().to_owned();
            format!("{:<8}{:<16}{}  {}: {}", word("severity"), word("check"), word("id"), word("layer"), word("message"))
        };
        let lines: String = problems.iter().map(|p| line(p) + "\n").collect();
        print(&format!("{lines}{} problems", found["total"]))?;
    }
    let is_broken = problems.iter().any(|p| p["severity"].as_str().is_some_and(|s| s.eq_ignore_ascii_case("error")));
    Ok(if is_broken { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

/// Compare documents by the ids of their layers.
fn diff(old: &str, new: &str) -> Result<ExitCode> {
    let [mut old, mut new] = [files::open(Path::new(old))?, files::open(Path::new(new))?];
    let found = compare(&mut old, &mut new)?;
    let is_same = ["added", "removed", "changed"].iter().all(|key| found[key].as_array().is_none_or(Vec::is_empty));
    print_json(&found)?;
    Ok(if is_same { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

fn compare(old: &mut Session, new: &mut Session) -> Result<Value> {
    let ids = |s: &Session| s.ed.doc.nodes().map(|n| n.id).collect::<BTreeSet<_>>();
    let (before, after) = (ids(old), ids(new));
    let name = |s: &Session, id| s.ed.doc.get(id).map_or_else(String::new, |n| n.name.to_string());
    let (mut changed, mut blobs) = (Vec::new(), old.ed.doc.blobs.clone());
    for id in before.intersection(&after) {
        let mut node = new.ed.doc.need(*id)?.clone();
        move_blobs(&mut node, &new.ed.doc.blobs, &mut blobs);
        let fields = fields::diff(&uncached(old.ed.doc.need(*id)?), &uncached(&node), None, &mut blobs);
        if fields.is_empty() {
            continue;
        }
        let args = json!({"id": id.to_string()});
        let [a, b] = [&mut *old, &mut *new].map(|s| s.call("get_node", &args).ok().and_then(|v| without_places(v).as_object().cloned()).unwrap_or_default());
        let keys: BTreeSet<_> = a.keys().chain(b.keys()).filter(|k| a.get(*k) != b.get(*k) && *k != "childCount").collect();
        let set: Map<String, Value> = keys.into_iter().map(|k| (k.clone(), json!([a.get(k), b.get(k)]))).collect();
        let mut one = json!({"id": id.to_string(), "name": name(new, *id), "properties": set});
        // Styles, variables and the like have no properties of their own to show.
        if set_is_empty(&one) {
            one["fields"] = fields.iter().map(|(key, _)| Value::from(key)).collect();
        }
        changed.push(one);
    }
    let list = |s: &Session, ids: Vec<_>| ids.into_iter().map(|id| json!({"id": format!("{id}"), "name": name(s, id)})).collect::<Vec<_>>();
    Ok(json!({
        "added": list(new, after.difference(&before).copied().collect()),
        "removed": list(old, before.difference(&after).copied().collect()),
        "changed": changed,
    }))
}

/// Without what a program works out again and only stores to save time.
fn uncached(node: &Node) -> Node {
    let mut node = node.clone();
    let extra = Arc::make_mut(&mut node.extra);
    (extra.fill_outline, extra.stroke_outline) = (None, None);
    if let Some(instance) = &mut extra.instance {
        Arc::make_mut(instance).derived = Arc::default();
    }
    if let Some(text) = extra.text.as_mut().filter(|t| t.lines.iter().all(|line| *line == Line::default())) {
        Arc::make_mut(text).lines = Arc::default();
    }
    node
}

/// Leave out where paints and effects stood in the file.
fn without_places(value: Value) -> Value {
    match value {
        Value::Array(list) => list.into_iter().map(without_places).collect(),
        Value::Object(fields) => fields.into_iter().filter(|(key, _)| key != "origin").map(|(key, value)| (key, without_places(value))).collect(),
        other => other,
    }
}

fn set_is_empty(change: &Value) -> bool {
    change["properties"].as_object().is_none_or(Map::is_empty)
}

pub fn listing(is_json: bool) -> String {
    if is_json {
        let all: Vec<_> = ENTRIES.iter().map(described).collect();
        return serde_json::to_string_pretty(&all).unwrap_or_default();
    }
    let group = |role: Role, title: &str| {
        let lines: Vec<_> = ENTRIES.iter().filter(|e| e.role == role).map(|e| format!("  {:<22}{}", e.name, e.about)).collect();
        format!("{title}\n{}", lines.join("\n"))
    };
    [group(Role::Read, "Read"), group(Role::Edit, "Change"), group(Role::Control, "Transactions, history and selection")].join("\n\n")
}

fn described(entry: &Entry) -> Value {
    json!({"name": entry.name, "description": entry.about, "arguments": entry.schema()})
}

pub fn help(entry: &Entry, is_json: bool) -> String {
    if is_json {
        return serde_json::to_string_pretty(&described(entry)).unwrap_or_default();
    }
    let lines: Vec<_> = entry.params().map(|p| format!("  {:<23} {:<9} {}{}", p.name, p.kind, p.about, if p.required { " (needed)" } else { "" })).collect();
    let more = if entry.is_open() { "\n  ...           any property that `get_node` shows" } else { "" };
    format!("{}: {}\n{}{more}", entry.name, entry.about, lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(session: &mut Session) -> Session {
        let path = std::env::temp_dir().join(format!("inkplane-diff-{}.inkplane", std::process::id()));
        files::save(session, &path, true).unwrap();
        let again = files::open(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        again
    }

    #[test]
    fn a_saved_document_equals_itself_and_an_edit_is_named() {
        let mut old = Session::blank(files::fonts());
        let id = old.call("create_node", &json!({"type": "RECTANGLE", "fills": "#FF0000"})).unwrap()["id"].clone();
        let component = old.call("create_node", &json!({"type": "COMPONENT", "children": [{"type": "TEXT", "characters": "a"}]})).unwrap();
        old.call("create_instance", &json!({"component": component["id"]})).unwrap();
        let mut new = stored(&mut old);
        assert_eq!(compare(&mut old, &mut new).unwrap(), json!({"added": [], "removed": [], "changed": []}));

        // Another program stores lines without a list too.
        let text = new.ed.doc.nodes().find(|n| n.text().is_some()).unwrap().clone();
        let mut lined = Node::clone(&text);
        Arc::make_mut(Arc::make_mut(&mut lined.extra).text.as_mut().unwrap()).lines = vec![Line::default()].into();
        assert_eq!(uncached(&lined), uncached(&text));

        new.call("update_node", &json!({"id": id, "set": {"opacity": 0.5}})).unwrap();
        let made = new.call("create_node", &json!({"type": "FRAME", "name": "More"})).unwrap()["id"].clone();
        let found = compare(&mut old, &mut new).unwrap();
        assert_eq!(found["added"], json!([{"id": made, "name": "More"}]));
        assert_eq!(found["changed"][0]["properties"], json!({"opacity": [null, 0.5]}));
    }
}
