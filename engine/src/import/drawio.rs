//! `.drawio` files: plain or compressed XML, also inside PNG and SVG pictures.

mod cells;
mod shapes;
mod unpack;

use super::drawing::{Drawing, LARGEST};

/// Whether a text is a diagram rather than another file that starts with a tag.
pub fn is_diagram(text: &str) -> bool {
    text.contains("<mxfile") || text.contains("<mxGraphModel") || text.contains("&lt;mxfile")
}

pub fn read(bytes: &[u8]) -> Result<Drawing, String> {
    if bytes.len() > LARGEST {
        return Err("the file is too large".into());
    }
    let source = unpack::xml(bytes)?;
    let mut drawing = Drawing::default();
    let mut made = 0;
    for (name, model) in unpack::pages(&source)? {
        let layers = cells::page(&model, &mut drawing, &mut made)?;
        drawing.pages.push((name, layers));
    }
    Ok(drawing)
}
