//! One open document with its page, selection and pending transactions.

use super::{
    args::Args,
    catalog::{self, Role},
    commands, ids,
    query,
    read::{self, Detail},
    shared, tokens,
    value::*,
};
use crate::{
    clipboard,
    doc::Result,
    edit::{Editor, Tx},
    fig::Opened,
    id::Id,
    inspect::{self, Problem},
    node::*,
    render::Renderer,
    text::Fonts,
};
use kurbo::Point;
use rustc_hash::FxHashSet;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Transactions open at a time. Each keeps a copy of what it changed.
const DRAFTS: usize = 16;
/// Commands one transaction may list.
const COMMANDS: usize = 5000;

struct Draft {
    ed: Editor,
    label: String,
}

impl Draft {
    /// Extra commands must not change an open draft when only previewed or when rejected.
    fn trial(&mut self) -> Self {
        self.ed.doc.squash(0);
        let mut ed = self.ed.fork();
        if let Some(step) = self.ed.doc.last_step() {
            // The fork already contains these layers. Carry their original values into the undo step.
            ed.doc.turned(step.clone(), true);
        }
        Self { ed, label: self.label.clone() }
    }
}

pub struct Session {
    pub ed: Editor,
    pub renderer: Renderer,
    pub page: Id,
    pub selection: Vec<Id>,
    drafts: BTreeMap<String, Draft>,
    made: u32,
    /// Names the document for the clipboard. The host sets one that no other has.
    pub token: String,
    /// Undo depth at which the drag or typing under way began.
    gesture: Option<usize>,
}

impl Session {
    pub fn new(opened: Opened, fonts: Fonts) -> Self {
        Self::over(Editor::new(opened, fonts))
    }

    pub fn blank(fonts: Fonts) -> Self {
        Self::over(Editor::blank(fonts))
    }

    /// Open a document of the first Inkplane.
    pub fn from_design(document: &str, fonts: Fonts) -> Result<Self> {
        let mut session = Self::blank(fonts);
        session.call("import_design", &json!({"document": document}))?;
        session.ed.doc.forget();
        Ok(session)
    }

    fn over(ed: Editor) -> Self {
        let page = ed.doc.pages().find(|p| !super::create::internal(p)).map_or(Id::ROOT, |p| p.id);
        Self { ed, renderer: Renderer::default(), page, selection: Vec::new(), drafts: BTreeMap::new(), made: 0, token: String::new(), gesture: None }
    }

    /// Drafts with edits that saving the main document will not include.
    pub fn pending_transactions(&self) -> usize {
        self.drafts.values().filter(|draft| draft.ed.doc.last_step().is_some()).count()
    }

    /// Run a command by name.
    pub fn call(&mut self, name: &str, params: &Value) -> Result<Value> {
        let empty = Object::new();
        let given = if params.is_null() { &empty } else { object(params, "the arguments")? };
        let entry = catalog::entry_for(name).ok_or_else(|| format!("there is no command `{name}`"))?;
        entry.check(given)?;
        let args = Args(given);
        if entry.role == Role::Read
            && let Some(library) = args.maybe_text("library")?
        {
            let mut plain = given.clone();
            plain.remove("library");
            return self.ed.libraries.get(library)?.session.call(name, &Value::Object(plain));
        }
        match entry.role {
            Role::Control => self.control(name, args),
            // These need the renderer beside the document.
            Role::Read if name == "render_node" => self.render_node(args),
            Role::Read if name == "export_image" => self.export_image(args),
            Role::Read if name == "export_code" => self.export_code(args),
            Role::Read => {
                let page = self.page;
                let selection = self.selection.clone();
                let ed = self.target(args)?;
                look(ed, name, args, page, &selection)
            }
            Role::Edit => {
                let page = self.page;
                let is_draft = args.get("transaction").is_some();
                let mut plain = given.clone();
                plain.remove("transaction");
                if !is_draft {
                    self.replay_gesture();
                }
                let ed = self.target(args)?;
                let out = ed.edit(name, |tx| commands::run(tx, name, Args(&plain), page))?;
                if !is_draft {
                    self.settle();
                }
                Ok(out)
            }
        }
    }

    fn target(&mut self, args: Args) -> Result<&mut Editor> {
        let Some(id) = args.maybe_text("transaction")? else { return Ok(&mut self.ed) };
        let draft = self.drafts.get_mut(id).ok_or_else(|| format!("there is no open transaction `{id}`"))?;
        Ok(&mut draft.ed)
    }

    /// The document a render or export should show.
    pub fn view(&mut self, transaction: Option<&str>) -> Result<(&mut Editor, &mut Renderer)> {
        let ed = match transaction {
            Some(id) => &mut self.drafts.get_mut(id).ok_or_else(|| format!("there is no open transaction `{id}`"))?.ed,
            None => &mut self.ed,
        };
        Ok((ed, &mut self.renderer))
    }

    /// Drop what belongs to a document that was replaced by another state of it.
    pub fn forget_steps(&mut self) {
        self.gesture = None;
        self.drafts.clear();
    }

    /// Keep page and selection on layers that still exist.
    pub fn settle(&mut self) {
        let Self { ed, selection, page, .. } = self;
        selection.retain(|id| ed.scene.node(&ed.doc, *id).is_some());
        if ed.doc.get(*page).is_none() {
            *page = ed.doc.pages().find(|p| !super::create::internal(p)).map_or(Id::ROOT, |p| p.id);
        }
    }

    // ── Drags and typing ──────────────────────────────────────────────────

    /// Begin a change that arrives as a stream. Each edit replaces the one before it, and all
    /// of them become one step.
    pub fn begin_gesture(&mut self) {
        self.gesture = Some(self.ed.doc.hold());
    }

    pub fn is_in_gesture(&self) -> bool {
        self.gesture.is_some()
    }

    /// Go back to where the gesture began, before looking where things are.
    pub fn begin_again(&mut self) {
        self.replay_gesture();
    }

    /// Edit in place of what the gesture did so far.
    pub fn amend<T>(&mut self, label: &str, edit: impl FnOnce(&mut Tx) -> Result<T>) -> Result<T> {
        self.replay_gesture();
        self.extend(label, edit)
    }

    /// Edit on top of what the gesture did so far.
    pub fn extend<T>(&mut self, label: &str, edit: impl FnOnce(&mut Tx) -> Result<T>) -> Result<T> {
        let out = self.ed.edit(label, edit)?;
        self.settle();
        Ok(out)
    }

    fn replay_gesture(&mut self) {
        if let Some(depth) = self.gesture {
            while self.ed.doc.undo_depth() > depth {
                self.ed.undo();
            }
        }
    }

    pub fn end_gesture(&mut self, keep: bool) {
        if !keep {
            self.replay_gesture();
        }
        if let Some(depth) = self.gesture.take() {
            if keep {
                self.ed.doc.squash(depth);
            }
            self.ed.doc.release();
        }
        self.settle();
    }

    // ── History, selection, transactions ──────────────────────────────────

    fn control(&mut self, name: &str, args: Args) -> Result<Value> {
        match name {
            "set_page" => {
                let id = query::find(&mut self.ed, args, "id")?;
                if self.ed.doc.need(id)?.kind != Kind::Page {
                    return Err(format!("{id} is not a page"));
                }
                self.page = id;
                self.selection.clear();
                Ok(json!({"page": id.to_string()}))
            }
            "set_selection" => {
                let given = list(args.need("ids"), "ids")?;
                let ed = &mut self.ed;
                let found = given.iter().map(|v| ids::find(&ed.doc, &mut ed.scene, text(v, "an id")?)).collect::<Result<Vec<_>>>()?;
                if let Some(page) = found.first().and_then(|id| query::page_of(&ed.doc, &mut ed.scene, *id)) {
                    self.page = page;
                }
                self.selection = found;
                Ok(json!({"count": self.selection.len()}))
            }
            "undo" | "redo" => {
                self.end_gesture(true);
                let step = if name == "undo" { self.ed.undo() } else { self.ed.redo() };
                self.settle();
                let step = step.ok_or_else(|| format!("there is nothing to {name}"))?;
                Ok(json!({"label": &*step.label, "layers": step.changes.len()}))
            }
            "begin_transaction" => {
                if self.drafts.len() >= DRAFTS {
                    return Err("too many transactions are open; apply or roll back one first".into());
                }
                let label = args.maybe_text("label")?.unwrap_or("Transaction").to_owned();
                self.made += 1;
                let id = format!("t{}", self.made);
                self.drafts.insert(id.clone(), Draft { ed: self.ed.fork(), label });
                Ok(json!({"transaction": id, "version": self.ed.doc.version()}))
            }
            "rollback_transaction" => {
                let id = args.text("transaction")?;
                self.drafts.remove(id).ok_or_else(|| format!("there is no open transaction `{id}`"))?;
                Ok(json!({"rolledBack": id}))
            }
            "validate_changes" => {
                let id = args.text("transaction")?;
                let draft = self.drafts.get_mut(id).ok_or_else(|| format!("there is no open transaction `{id}`"))?;
                self.ed.check_draft(&mut draft.ed)?;
                Ok(report(&mut self.ed, &mut draft.ed, &mut self.renderer).1)
            }
            "apply_transaction" => self.apply(args),
            "add_image" => self.add_image(args),
            "make_picture" => self.make_picture(args),
            "vectorize" => self.vectorize(args),
            "copy_nodes" => {
                let ids = query::layers(&mut self.ed, args)?.unwrap_or_else(|| self.selection.clone());
                Ok(json!({"html": clipboard::copy(&mut self.ed, &ids, &self.token)?}))
            }
            "paste_nodes" => {
                let parent = if args.get("parent").is_some() { query::find(&mut self.ed, args, "parent")? } else { self.page };
                let at = args.get("at").map(|v| commands::pair(v, "at")).transpose()?;
                let place = clipboard::Place { parent, index: args.count("index")?, center: at.map(|[x, y]| Point::new(x.into(), y.into())) };
                let made = clipboard::paste(&mut self.ed, args.text("html")?, &self.token, place)?;
                Ok(json!({"ids": made.iter().map(|id| ids::show(&self.ed.scene, *id)).collect::<Vec<_>>()}))
            }
            other => Err(format!("there is no command `{other}`")),
        }
    }

    fn apply(&mut self, args: Args) -> Result<Value> {
        let id = args.maybe_text("transaction")?;
        let commands = args.0.get("commands").map(|v| list(v, "commands")).transpose()?;
        let dry_run = args.0.get("dryRun").map_or(Ok(false), |v| flag(v, "dryRun"))?;
        let allow_problems = args.0.get("allowProblems").map_or(Ok(false), |v| flag(v, "allowProblems"))?;
        let base = args.0.get("baseVersion").map(|v| {
            v.as_u64().filter(|n| *n <= self.ed.doc.version()).ok_or("baseVersion must be a whole number from 0 to the current version")
        }).transpose()?;
        self.end_gesture(true);
        let mut results = Vec::new();
        let mut trial;
        let draft = match id {
            Some(id) => {
                let open = self.drafts.get_mut(id).ok_or_else(|| format!("there is no open transaction `{id}`"))?;
                if commands.is_some() {
                    trial = open.trial();
                    &mut trial
                } else {
                    open
                }
            }
            None => {
                trial = Draft { ed: self.ed.fork(), label: "Transaction".into() };
                &mut trial
            }
        };
        let label = args.maybe_text("label")?.unwrap_or(&draft.label);
        if let Some(commands) = commands {
            let page = self.page;
            results = draft.ed.edit(label, |tx| run_all(tx, commands, page))?;
        }
        if let Some(base) = base {
            draft.ed.doc.squash(0);
            let touched = draft.ed.doc.last_step().map_or(&[][..], |s| &s.changes);
            if let Some(late) = touched.iter().find(|c| self.ed.doc.touched_at(c.id) > base) {
                return Err(format!("layer {} was changed after version {base}; read it again", late.id));
            }
        }
        let (blocked, mut out) = report(&mut self.ed, &mut draft.ed, &mut self.renderer);
        if !results.is_empty() {
            out["results"] = results.into();
        }
        let keep_back = dry_run || (blocked && !allow_problems);
        out["applied"] = (!keep_back).into();
        if keep_back {
            self.ed.check_draft(&mut draft.ed)?;
            return Ok(out);
        }
        self.ed.adopt_from(label, &mut draft.ed)?;
        if let Some(id) = id {
            self.drafts.remove(id);
        }
        self.settle();
        out["version"] = self.ed.doc.version().into();
        Ok(out)
    }
}

/// Run commands one after another. `$name` in later ones stands for an id made earlier.
fn run_all(tx: &mut Tx, commands: &[Value], page: Id) -> Result<Vec<Value>> {
    if commands.len() > COMMANDS {
        return Err(format!("a transaction can list at most {COMMANDS} commands"));
    }
    let mut names = Object::new();
    let mut out = Vec::with_capacity(commands.len());
    for (index, command) in commands.iter().enumerate() {
        let name = command.get("name").and_then(Value::as_str).unwrap_or("");
        let failed = |error: String| format!("command {} ({name}): {error}", index + 1);
        if let Some(other) = command.as_object().and_then(|c| c.keys().find(|k| !matches!(k.as_str(), "name" | "args"))) {
            return Err(failed(format!("it has `{other}`, but only name and args are known")));
        }
        let given = command.get("args").map_or(Ok(Object::new()), |a| object(a, "args").cloned()).map_err(failed)?;
        if given.contains_key("transaction") {
            return Err(failed("set transaction on apply_transaction itself".into()));
        }
        let given = given.into_iter().map(|(k, v)| (k, fill(v, &names))).collect::<Object>();
        let entry = catalog::entry_for(name).filter(|e| e.role == Role::Edit);
        let entry = entry.ok_or_else(|| failed("it is not an editing command".into()))?;
        let mut plain = given.clone();
        let label = plain.remove("ref").filter(|_| name != "create_node");
        entry.check(&plain).map_err(failed)?;
        if name == "create_node" {
            plain = given;
        }
        let result = commands::run(tx, name, Args(&plain), page).map_err(failed)?;
        if let Some(refs) = result.get("refs").and_then(Value::as_object) {
            names.extend(refs.clone());
        }
        let made = result.get("id").or_else(|| result.get("ids").and_then(|l| l.get(0)));
        if let (Some(Value::String(label)), Some(id)) = (label, made) {
            names.insert(label, id.clone());
        }
        out.push(result);
    }
    Ok(out)
}

fn fill(value: Value, names: &Object) -> Value {
    match value {
        Value::String(text) => match text.strip_prefix('$').and_then(|name| names.get(name)) {
            Some(id) => id.clone(),
            None => Value::String(text),
        },
        Value::Array(list) => list.into_iter().map(|v| fill(v, names)).collect(),
        Value::Object(map) => Value::Object(map.into_iter().map(|(k, v)| (k, fill(v, names))).collect()),
        other => other,
    }
}

/// What a draft changed, and whether it adds errors.
fn report(before: &mut Editor, draft: &mut Editor, renderer: &mut Renderer) -> (bool, Value) {
    draft.doc.squash(0);
    let changes = draft.doc.last_step().map(|s| s.changes.clone()).unwrap_or_default();
    let ids = |keep: fn(&crate::doc::Change) -> bool| -> Vec<String> { changes.iter().filter(|c| keep(c)).map(|c| c.id.to_string()).collect() };
    // Problems are looked for around the changes, where a neighbour may now overlap.
    let mut around: Vec<Id> = Vec::new();
    let mut seen: FxHashSet<Id> = FxHashSet::default();
    for change in &changes {
        for doc in [&before.doc, &draft.doc].into_iter().filter(|doc| doc.get(change.id).is_some_and(|n| n.kind != Kind::Page)) {
            let top = doc.ancestors(change.id).take_while(|n| n.kind != Kind::Page).last().map_or(change.id, |n| n.id);
            if seen.insert(top) {
                around.push(top);
            }
        }
    }
    let known: Vec<_> = inspect::check(before, renderer, &around, &[]).iter().map(Problem::identity).collect();
    let new: Vec<Problem> =
        inspect::check(draft, renderer, &around, &[]).into_iter().filter(|p| !known.contains(&p.identity())).collect();
    let blocked = new.iter().any(Problem::is_error);
    let out = json!({
        "created": ids(|c| c.before.is_none()),
        "updated": ids(|c| c.before.is_some() && c.after.is_some()),
        "deleted": ids(|c| c.after.is_none()),
        "newProblems": new.iter().take(100).map(Problem::show).collect::<Vec<_>>(),
        "ok": !blocked,
    });
    (blocked, out)
}

fn names(args: Args, key: &str) -> Result<Vec<String>> {
    let given = args.get(key).map_or(Ok(&[][..]), |v| list(v, key))?;
    given.iter().map(|v| text(v, key).map(str::to_owned)).collect()
}

fn look(ed: &mut Editor, name: &str, args: Args, page: Id, selection: &[Id]) -> Result<Value> {
    let depth = |other: usize| args.count("depth").map(|d| d.unwrap_or(other));
    Ok(match name {
        "get_document" => query::document(ed, page),
        "get_page" => {
            let id = if args.get("id").is_some() { query::find(ed, args, "id")? } else { page };
            query::tree(ed, id, depth(1)?, Detail::Outline)?
        }
        "get_selection" => {
            let nodes = selection.iter().map(|id| query::tree(ed, *id, depth(0)?, Detail::Full)).collect::<Result<Vec<_>>>()?;
            json!({"page": page.to_string(), "nodes": nodes})
        }
        "get_node" => {
            let id = query::find(ed, args, "id")?;
            let detail = if args.flag("outline")? { Detail::Outline } else { Detail::Full };
            query::tree(ed, id, depth(0)?, detail)?
        }
        "get_slides" => {
            let id = if args.get("page").is_some() { query::find(ed, args, "page")? } else { page };
            super::slides::all(ed, id)
        }
        "get_statuses" => {
            let page = if args.get("page").is_some() { Some(query::find(ed, args, "page")?) } else { None };
            crate::status::report(&ed.doc, page)
        }
        "get_control" => super::control::get(ed, args)?,
        "get_motion" => super::motion::get(ed, args)?,
        "query_nodes" => query::query(ed, args, page)?,
        "find_text" => super::find::find(ed, args, page)?,
        "find_web_files" => crate::import::html::web::missing(args)?,
        "find_icons" => {
            let (found, limit) = (crate::icons::search(args.text("query")?), args.count("limit")?.unwrap_or(20).min(500));
            let one = |icon: &&crate::icons::Icon| if args.flag("svg").unwrap_or(false) { json!({"name": icon.name(), "svg": icon.svg("currentColor", 2.0)}) } else { icon.name().into() };
            json!({"count": found.len(), "icons": found.iter().take(limit).map(one).collect::<Vec<_>>()})
        }
        "get_recipe" => super::pictures::recipe(ed, args)?,
        "analyze_design" => {
            let within = match args.maybe_text("id")? {
                Some("document") => Id::ROOT,
                Some(id) => ids::find(&ed.doc, &mut ed.scene, id)?,
                None => page,
            };
            inspect::usage(ed, within, &names(args, "parts")?, args.count("limit")?.unwrap_or(30))?
        }
        "get_layout" => {
            let id = query::find(ed, args, "id")?;
            query::layout(ed, id, depth(1)?)
        }
        "get_styles" => query::styles(ed),
        "get_variables" => json!({"collections": shared::list_variables(&ed.doc)}),
        "get_components" => query::components(ed),
        "export_component_map" => super::component_map::export(&ed.doc, page, args)?,
        "get_libraries" => shared::libraries(ed)?,
        "get_fonts" => query::fonts(ed),
        "get_vector" => {
            let id = query::find(ed, args, "id")?;
            read::vector(&ed.doc, &mut ed.scene, id).ok_or("the layer has no points; flatten it first")?
        }
        "export_tokens" => match args.maybe_text("format")?.unwrap_or("JSON") {
            "CSS" => json!({"css": tokens::css(&ed.doc)}),
            "DESIGN_MD" => crate::spec::design_file(&ed.doc, &mut ed.scene, args.maybe_text("name")?.unwrap_or("Design")),
            _ => tokens::export(&ed.doc),
        },
        "get_markdown" => {
            let ids = match args.get("ids") {
                Some(given) => list(given, "ids")?.iter().map(|v| ids::find(&ed.doc, &mut ed.scene, text(v, "an id")?)).collect::<Result<Vec<_>>>()?,
                None if args.get("id").is_some() => vec![query::find(ed, args, "id")?],
                None => vec![page],
            };
            crate::spec::markdown(ed, &ids, args.flag("pictures")?)?
        }
        "inspect_design" => {
            let id = if args.get("id").is_some() { query::find(ed, args, "id")? } else { page };
            let found = inspect::check(ed, &mut Renderer::default(), &[id], &names(args, "checks")?);
            let limit = args.count("limit")?.unwrap_or(200);
            json!({"total": found.len(), "problems": found.iter().take(limit).map(Problem::show).collect::<Vec<_>>()})
        }
        other => return Err(format!("there is no command `{other}`")),
    })
}
