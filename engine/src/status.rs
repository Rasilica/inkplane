//! Where designs stand on their way to being built: the statuses a document has, and the frames
//! that have one. Figma knows two of them, which are kept in its own field.

use crate::{
    api::{hex, show_color, type_name},
    doc::{Document, Result},
    edit::Tx,
    id::Id,
    node::{DevStatus, Kind, Node},
};
use serde_json::{Value, json};

/// Key of the statuses on the document, and of the status of a layer.
pub const LIST: &str = "statuses";
const STATUS: &str = "status";
/// The ids of the two that Figma shows too, whatever they are called here.
const READY: &str = "ready";
const DONE: &str = "done";

/// The statuses of a document that never chose any.
fn usual() -> Value {
    json!([{"id": READY, "name": "Ready for dev", "color": "#14AE5C"}, {"id": DONE, "name": "Completed", "color": "#8A8A8A"}])
}

pub fn list(doc: &Document) -> Vec<Value> {
    let own = doc.get(Id::ROOT).and_then(|n| n.own(LIST)).unwrap_or_else(usual);
    own.as_array().cloned().unwrap_or_default()
}

/// The id of a layer's status.
pub fn of(node: &Node) -> Option<String> {
    match node.extra.dev_status {
        DevStatus::Ready => Some(READY.into()),
        DevStatus::Completed => Some(DONE.into()),
        DevStatus::None => node.own(STATUS)?.as_str().map(str::to_owned),
    }
}

fn is_of_page(doc: &Document, node: &Node) -> bool {
    matches!(node.kind, Kind::Frame | Kind::Component | Kind::Instance | Kind::Section) && doc.get(node.parent).is_some_and(|p| matches!(p.kind, Kind::Page | Kind::Section))
}

/// The status a layer shows: one of the document, on a frame that is not inside of another.
pub fn shown(doc: &Document, node: &Node, all: &[Value]) -> Option<Value> {
    let id = of(node).filter(|_| is_of_page(doc, node))?;
    all.iter().find(|s| s["id"] == *id).cloned().or_else(|| usual().as_array()?.iter().find(|s| s["id"] == *id).cloned())
}

fn put(node: &mut Node, id: Option<&str>) -> Result<()> {
    let own = id.filter(|id| ![READY, DONE].contains(id));
    node.extra_mut().dev_status = match id {
        Some(READY) => DevStatus::Ready,
        Some(DONE) => DevStatus::Completed,
        _ => DevStatus::None,
    };
    node.set_own(STATUS, &own.map_or(Value::Null, Value::from))
}

/// Give a layer a status by its id or name, or take it away with null.
pub fn assign(tx: &mut Tx, layer: Id, value: &Value) -> Result<()> {
    if value.is_null() {
        let mut outcome = Ok(());
        tx.update(layer, |n| outcome = put(n, None))?;
        return outcome;
    }
    let wanted = value.as_str().ok_or("status has to be the id or the name of one, or null")?;
    let all = list(tx.doc);
    let named = |s: &&Value| s["name"].as_str().is_some_and(|name| name.to_lowercase() == wanted.to_lowercase());
    let found = all.iter().find(|s| s["id"] == wanted).or_else(|| all.iter().find(named));
    let found = found.ok_or_else(|| format!("the document has no status `{wanted}`; it has {}", all.iter().filter_map(|s| s["id"].as_str()).collect::<Vec<_>>().join(", ")))?;
    let node = tx.doc.need(layer).cloned().map_err(|_| "a layer inside an instance has no status")?;
    if !is_of_page(tx.doc, &node) {
        return Err(format!("only frames, components and sections on the page have a status, not this {}", type_name(&node)));
    }
    let mut outcome = Ok(());
    tx.update(layer, |n| outcome = put(n, found["id"].as_str()))?;
    outcome
}

fn holders(doc: &Document) -> Vec<Id> {
    doc.nodes().filter(|n| of(n).is_some()).map(|n| n.id).collect()
}

/// The statuses, and the layers that show one.
pub fn report(doc: &Document, page: Option<Id>) -> Value {
    let all = list(doc);
    let mut layers = Vec::new();
    for page in doc.nodes().filter(|n| n.kind == Kind::Page && n.extra.page.as_ref().is_none_or(|p| !p.internal) && page.is_none_or(|p| p == n.id)) {
        let mut queue = doc.children(page.id).to_vec();
        queue.reverse();
        while let Some(node) = queue.pop().and_then(|id| doc.get(id)) {
            if let Some(status) = shown(doc, node, &all) {
                layers.push(json!({"id": node.id.to_string(), "name": &*node.name, "page": page.id.to_string(), "status": status["id"]}));
            }
            if node.kind == Kind::Section {
                queue.extend(doc.children(node.id).iter().rev());
            }
        }
    }
    json!({"statuses": all, "layers": layers})
}

/// Replace the statuses of the document. Layers with one that is gone get the one `moves` names
/// for it, or none.
pub fn replace(tx: &mut Tx, given: &[Value], moves: Option<&serde_json::Map<String, Value>>) -> Result<Value> {
    // A new status is not one that layers have had before.
    let mut taken: Vec<String> = tx.doc.nodes().filter_map(|n| of(n)).collect();
    taken.extend(list(tx.doc).iter().chain(given).filter_map(|s| Some(s["id"].as_str()?.to_owned())));
    let mut all: Vec<Value> = Vec::new();
    for one in given {
        let name = one["name"].as_str().map(str::trim).filter(|n| !n.is_empty()).ok_or("a status needs a `name`")?;
        let color = one["color"].as_str().and_then(hex).ok_or_else(|| format!("the status {name} needs a color such as #14AE5C"))?;
        let free = |id: &String| all.iter().all(|s| s["id"] != **id);
        let id = match one["id"].as_str() {
            Some(id) => Some(id.to_owned()).filter(free).ok_or_else(|| format!("two statuses have the id {id}"))?,
            None => (1..).map(|n| format!("status-{n}")).find(|id| free(id) && !taken.contains(id)).expect("there is always another number"),
        };
        all.push(json!({"id": id, "name": name, "color": show_color(color)}));
    }
    if all.is_empty() {
        return Err("a document needs at least one status".into());
    }
    let has = |id: &str| all.iter().any(|s| s["id"] == id);
    if let Some(to) = moves.into_iter().flat_map(|m| m.values()).filter_map(Value::as_str).find(|to| !has(to)) {
        return Err(format!("no layer can get the status {to}, which is not in the list"));
    }
    let (mut moved, mut cleared) = (0, 0);
    for layer in holders(tx.doc) {
        let Some(old) = tx.doc.get(layer).and_then(|n| of(n)).filter(|old| !has(old)) else { continue };
        let to = moves.and_then(|m| m.get(&old)).and_then(Value::as_str);
        *if to.is_some() { &mut moved } else { &mut cleared } += 1;
        let mut outcome = Ok(());
        tx.update(layer, |n| outcome = put(n, to))?;
        outcome?;
    }
    let mut outcome = Ok(());
    let value = Value::from(all.clone());
    tx.update(Id::ROOT, |n| outcome = n.set_own(LIST, &value))?;
    outcome?;
    Ok(json!({"statuses": all, "moved": moved, "cleared": cleared}))
}

#[cfg(test)]
mod tests {
    use crate::api::{Session, tests_round::reopened, session_for_tests};
    use serde_json::{Value, json};

    fn call(s: &mut Session, name: &str, args: Value) -> Value {
        s.call(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    #[test]
    fn statuses_are_given_listed_moved_and_kept_in_the_file() {
        let mut s = session_for_tests();
        let mut make = |name: &str, status: &str| call(&mut s, "create_node", json!({"type": "FRAME", "name": name, "width": 100, "height": 80, "status": status, "children": [{"type": "FRAME", "name": "Inner"}]}))["id"].clone();
        let (a, b) = (make("A", "ready"), make("B", "Completed"));
        let layers = |s: &mut Session| call(s, "get_statuses", json!({}))["layers"].as_array().unwrap().iter().map(|l| format!("{} {}", l["name"].as_str().unwrap(), l["status"].as_str().unwrap())).collect::<Vec<_>>();
        assert_eq!(layers(&mut s), ["A ready", "B done"]);
        let inner = call(&mut s, "get_node", json!({"id": a, "depth": 1}))["children"][0]["id"].clone();
        for (id, status, says) in [(&inner, "ready", "only frames"), (&a, "shipped", "it has ready, done")] {
            let error = s.call("update_node", &json!({"ids": [id], "set": {"status": status}})).unwrap_err();
            assert!(error.contains(says), "{error}");
        }
        // Figma reads its own two from its own field.
        let own = json!([{"id": "ready", "name": "개발 준비", "color": "#00FF00"}, {"name": "검토 중", "color": "#9747FF"}]);
        let made = call(&mut s, "set_statuses", json!({"statuses": own, "moves": {"done": "status-1"}}));
        assert_eq!((&made["statuses"][1]["id"], &made["moved"], &made["cleared"]), (&json!("status-1"), &json!(1), &json!(0)));
        let mut again = reopened(&mut s);
        assert_eq!(layers(&mut again), ["A ready", "B status-1"]);
        assert_eq!(call(&mut again, "get_statuses", json!({}))["statuses"], made["statuses"]);
        call(&mut again, "update_node", json!({"ids": [a], "set": {"status": null}}));
        assert_eq!(call(&mut again, "set_statuses", json!({"statuses": [{"name": "Draft", "color": "#888888"}]}))["cleared"], 1);
        assert!(layers(&mut again).is_empty());
        call(&mut again, "undo", json!({}));
        assert_eq!(layers(&mut again), ["B status-1"]);
        for (bad, says) in [(json!([]), "at least one"), (json!([{"name": "x"}]), "needs a color"), (json!([{"id": "a", "name": "x", "color": "#000000"}, {"id": "a", "name": "y", "color": "#000000"}]), "two statuses")] {
            let error = again.call("set_statuses", &json!({"statuses": bad})).unwrap_err();
            assert!(error.contains(says), "{error}");
        }
        assert_eq!(b, call(&mut again, "get_node", json!({"id": b}))["id"]);
    }
}
