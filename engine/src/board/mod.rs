//! Boards for thinking: notes, shapes that hold a text, lines that follow what they join, and
//! mind maps. All of them are ordinary frames, texts and vectors, so other programs show them too.

mod follow;
mod line;
pub mod native;
pub mod route;
pub mod shapes;
mod topics;

use crate::{doc::Result, id::Id, node::Node, own::Is};
use serde_json::json;

pub use follow::{can_join, ends_of};
pub use line::{Connector, Joint, KEY as CONNECTOR, SHAPE as CONNECTOR_SHAPE, Side, way};

/// What a frame is on a board, and the part of it that draws its outline.
pub const BOARD: &str = "board";
pub const BOARD_SHAPE: Is = Is::Object(&[("kind", Is::One(&["STICKY", "SHAPE", "OUTLINE"])), ("shape?", Is::One(shapes::NAMES))]);
/// A layer of a mind map, and the one it belongs to.
pub const TOPIC: &str = "topic";
pub const TOPIC_SHAPE: Is = Is::Object(&[("of?", Is::Text(40))]);

/// Point a copy at the copies of the layers it belongs with. What has none is let go.
pub fn relink(node: &mut Node, to: impl Fn(Id) -> Option<Id>) -> Result<()> {
    if node.extra.own.is_empty() {
        return Ok(());
    }
    if let Some(mut line) = Connector::of(node) {
        line.ends = line.ends.map(|end| end.and_then(|j| Some(Joint { node: to(j.node)?, ..j })));
        line.label = line.label.and_then(&to);
        node.set_own(CONNECTOR, &line.value())?;
    }
    if let Some(of) = topic_of(node).flatten() {
        let value = to(of).map_or(json!({}), |of| json!({"of": of.to_string()}));
        node.set_own(TOPIC, &value)?;
    }
    Ok(())
}

/// What a layer is on a board: STICKY, SHAPE, TOPIC or CONNECTOR.
pub fn kind_of(node: &Node) -> Option<&'static str> {
    if node.extra.own.is_empty() {
        return None;
    }
    match node.own(BOARD).as_ref().and_then(|v| v["kind"].as_str()) {
        Some("STICKY") => Some("STICKY"),
        Some("SHAPE") => Some("SHAPE"),
        _ if node.has_own(TOPIC) => Some("TOPIC"),
        _ => node.has_own(CONNECTOR).then_some("CONNECTOR"),
    }
}

/// Whether a frame is one thing with its text, and not a place to put layers in.
pub fn is_whole(node: &Node) -> bool {
    kind_of(node).is_some_and(|kind| kind != "CONNECTOR")
}

/// The topic a topic belongs to; the first one of a map belongs to none.
pub fn topic_of(node: &Node) -> Option<Option<Id>> {
    let value = if node.extra.own.is_empty() { None } else { node.own(TOPIC) }?;
    Some(value["of"].as_str().and_then(|id| id.parse().ok()))
}

/// The kind of outline of a shape that holds a text.
pub fn shape_of(node: &Node) -> Option<&'static str> {
    let value = if node.extra.own.is_empty() { None } else { node.own(BOARD) }?;
    let name = value["shape"].as_str().unwrap_or("SQUARE");
    (value["kind"] == "SHAPE").then(|| shapes::NAMES.iter().copied().find(|n| *n == name).unwrap_or("SQUARE"))
}
