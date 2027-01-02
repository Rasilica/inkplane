//! `.pen` files: the JSON documents of the Pencil design tool.

mod instances;
mod look;
mod nodes;
mod shapes;
mod vars;

use super::drawing::{Drawing, LARGEST};
use serde_json::Value;

pub fn read(bytes: &[u8]) -> Result<Drawing, String> {
    if bytes.len() > LARGEST {
        return Err("the file is too large".into());
    }
    let document: Value = serde_json::from_slice(bytes).map_err(|e| format!("the file is not JSON: {e}"))?;
    let top = document["children"].as_array().ok_or("the file has no layers")?;
    let mut drawing = Drawing::default();
    let mut maker = nodes::Maker::new(&mut drawing, vars::Variables::new(&document), top);
    // Components have to exist before the instances that name them, so they get the first page.
    let components = maker.components()?;
    // Schema 2.26 keeps pages as the top layers; older files keep layers there.
    let paged = !top.is_empty() && top.iter().all(|n| n["type"] == "page");
    let mut pages = Vec::new();
    if paged {
        for page in top {
            let name = page["name"].as_str().unwrap_or("Page").to_owned();
            pages.push((name, maker.list(page["children"].as_array().map_or(&[][..], Vec::as_slice))?));
        }
    } else {
        pages.push(("Page 1".to_owned(), maker.list(top)?));
    }
    if !components.is_empty() {
        pages.insert(0, ("Components".to_owned(), components));
        drawing.has_parts = true;
    }
    drawing.pages = pages;
    Ok(drawing)
}
