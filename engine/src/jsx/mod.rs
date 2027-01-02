//! Designs written as JSX: a tree of `<Frame>`, `<Text>` and other layers with short names for
//! their properties. It is data and not a program, so reading it runs nothing.

mod parse;
mod pictures;
mod props;
mod read;
mod shown;
mod write;

pub use pictures::embed;
pub use write::{Written, write};

use crate::{
    api::{Args, Made, Object, create_tree, move_layers, object, show},
    doc::Result,
    edit::Tx,
    id::Id,
};
use serde_json::{Value, json};
use std::collections::HashSet;

/// Whether a text begins with one of the elements that make layers.
pub fn is_jsx(text: &str) -> bool {
    let mut rest = text.trim_start_matches('\u{feff}').trim_start();
    while let Some(after) = rest.strip_prefix("<>") {
        rest = after.trim_start();
    }
    let Some(tag) = rest.strip_prefix('<') else { return false };
    let end = tag.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(tag.len());
    // Tags of web pages and pictures begin with a small letter.
    read::kind_of(&tag[..end]).is_some()
}

/// Add the layers of a JSX text, as `create_from_jsx` does.
pub fn create(tx: &mut Tx, text: &str, args: Args, page: Id) -> Result<Value> {
    let parent = args.maybe_layer(tx, "parent")?.unwrap_or(page);
    let in_flow = tx.node(parent)?.stack.is_some();
    let mut layers: Vec<Value> = read::layers(tx.doc, &parse::parse(text)?, in_flow)?.into_iter().map(Value::Object).collect();
    let mut missing = HashSet::new();
    layers.iter_mut().try_for_each(|layer| pictures::keep(tx.origin, layer, &mut missing))?;
    let mut made = Made::default();
    let index = args.count("index")?;
    let mut ids = Vec::with_capacity(layers.len());
    for (at, layer) in layers.iter().enumerate() {
        ids.push(create_tree(tx, object(layer, "a layer")?, parent, index.map(|i| i + at), &mut made)?);
    }
    made.finish(tx)?;
    if args.get("x").or(args.get("y")).is_some() {
        tx.settle()?;
        let at = |key: &str| args.maybe_number(key).map(|v| f64::from(v.unwrap_or(0.0)));
        move_layers(tx, &ids, [at("x")?, at("y")?])?;
    }
    let mut out = json!({"ids": ids.iter().map(|id| show(tx.scene, *id)).collect::<Vec<_>>(), "layers": made.count});
    let skipped = [("instance override", made.lost), ("picture that is missing", missing.len())];
    let skipped: Object = skipped.into_iter().filter(|(_, count)| *count > 0).map(|(what, count)| (what.into(), count.into())).collect();
    if !skipped.is_empty() {
        out["skipped"] = skipped.into();
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_round;
