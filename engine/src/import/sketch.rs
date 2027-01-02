//! `.sketch` files: a ZIP of JSON documents and pictures.

mod layers;
mod look;
mod path;
mod text;

use super::drawing::{Drawing, LARGEST, Zip, archive, bytes_of};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub fn read(bytes: &[u8]) -> Result<Drawing, String> {
    from_archive(archive(bytes)?)
}

pub(crate) fn from_archive(mut zip: Zip<'_>) -> Result<Drawing, String> {
    let mut left = LARGEST;
    let document = json(&mut zip, "document.json", &mut left)?;
    let mut pages = Vec::new();
    for page in document["pages"].as_array().ok_or("the file lists no pages")? {
        let name = page["_ref"].as_str().ok_or("a page has no file")?;
        pages.push(json(&mut zip, &format!("{name}.json"), &mut left)?);
    }
    // The page of symbols has to come first: instances only name what exists already.
    pages.sort_by_key(|p| p["name"] != "Symbols");
    let mut drawing = Drawing::default();
    shared_names(&document, &mut drawing);
    let mut maker = layers::Maker::new(&mut drawing, masters(&pages));
    let mut symbols = maker.symbols(&pages)?;
    let home = pages.first().is_some_and(|p| p["name"] == "Symbols");
    if !home && !symbols.is_empty() {
        maker.drawing.pages.push(("Symbols".to_owned(), std::mem::take(&mut symbols)));
    }
    for (i, page) in pages.iter().enumerate() {
        let mut layers = std::mem::take(&mut symbols);
        layers.extend(maker.page(page, home && i == 0)?);
        maker.drawing.pages.push((page["name"].as_str().unwrap_or("Page").to_owned(), layers));
    }
    let wanted = std::mem::take(&mut maker.pictures);
    pictures(&mut zip, wanted, &mut drawing, &mut left);
    Ok(drawing)
}

fn json(zip: &mut Zip, name: &str, left: &mut usize) -> Result<Value, String> {
    let bytes = bytes_of(zip, name, left)?;
    serde_json::from_slice(&bytes).map_err(|e| format!("“{name}” is not JSON: {e}"))
}

fn pictures(zip: &mut Zip, wanted: HashSet<String>, drawing: &mut Drawing, left: &mut usize) {
    let mut wanted: Vec<_> = wanted.into_iter().collect();
    wanted.sort();
    for name in wanted {
        // Sketch sometimes leaves the extension out of the reference.
        match bytes_of(zip, &name, left).or_else(|_| bytes_of(zip, &format!("{name}.png"), left)) {
            Ok(bytes) => drawing.pictures.push((name, bytes)),
            Err(_) => drawing.skip("picture that is missing"),
        }
    }
}

fn shared_names(document: &Value, drawing: &mut Drawing) {
    for (key, what) in [("layerStyles", "name of a shared style"), ("layerTextStyles", "name of a shared style"), ("sharedSwatches", "name of a color swatch")] {
        let count = document[key]["objects"].as_array().map_or(0, Vec::len);
        (0..count).for_each(|_| drawing.skip(what));
    }
}

/// Every symbol of the file by its symbol id.
fn masters(pages: &[Value]) -> HashMap<String, Value> {
    let mut found = HashMap::new();
    let mut open: Vec<&Value> = pages.iter().collect();
    while let Some(layer) = open.pop() {
        if let ("symbolMaster", Some(id)) = (layer["_class"].as_str().unwrap_or(""), layer["symbolID"].as_str()) {
            found.insert(id.to_owned(), layer.clone());
        }
        open.extend(layer["layers"].as_array().into_iter().flatten());
    }
    found
}
