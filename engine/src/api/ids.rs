//! Ids as text. A layer inside an instance is written by the path that leads to it, as in
//! `I1:20;1:5`, so the text stays valid when the scene is built again.

use crate::{
    doc::{Document, Result},
    id::Id,
    scene::Scene,
};

pub fn show(scene: &Scene, id: Id) -> String {
    if !id.is_virtual() {
        return id.to_string();
    }
    let Some(from) = scene.provenance(id) else { return id.to_string() };
    let path: Vec<String> = from.path.iter().map(Id::to_string).collect();
    format!("I{};{}", from.instance, path.join(";"))
}

pub fn find(doc: &Document, scene: &mut Scene, text: &str) -> Result<Id> {
    let missing = || format!("layer {text} does not exist");
    let Some(rest) = text.strip_prefix('I') else {
        let id: Id = text.parse()?;
        return if doc.get(id).is_some() { Ok(id) } else { Err(missing()) };
    };
    let mut steps = rest.split(';').map(str::parse::<Id>);
    let instance = steps.next().ok_or_else(missing)??;
    let path = steps.collect::<Result<Vec<Id>>>()?;
    doc.need(instance)?;
    let found = scene.at_path(doc, instance, &path).ok_or_else(missing)?;
    // An id made for an earlier state may lead nowhere now.
    scene.node(doc, found).map(|_| found).ok_or_else(missing)
}
