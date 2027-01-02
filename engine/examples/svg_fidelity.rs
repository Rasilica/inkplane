//! Read SVG files as layers, draw them and compare with another renderer.
//!
//! cargo run --release --example svg_fidelity -- FOLDER_FOR_PICTURES file.svg …

use inkplane_engine::{api::Session, export, id::Id, text::Fonts};
use serde_json::json;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let folder = args.next().ok_or("usage: svg_fidelity FOLDER FILE…")?;
    for file in args {
        let name = Path::new(&file).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let source = std::fs::read_to_string(&file)?;
        let mut session = Session::blank(Fonts::new(true));
        let made = match session.call("import_svg", &json!({"svg": source})) {
            Ok(made) => made,
            Err(error) => {
                println!("{name}: {error}");
                continue;
            }
        };
        let id: Id = made["id"].as_str().ok_or("no id")?.parse().map_err(|_| "no id")?;
        let options = export::Options { scale: export::Scale::Within(512.0), cropped: true, ..Default::default() };
        let (ours, _) = export::pixels(&mut session.ed, &mut session.renderer, &[id], &options)?;
        let tree = resvg::usvg::Tree::from_str(&source, &Default::default(), &Default::default())?;
        let (w, h) = (ours.width(), ours.height());
        let mut theirs = resvg::tiny_skia::Pixmap::new(w.into(), h.into()).ok_or("no size")?;
        let scale = resvg::tiny_skia::Transform::from_scale(f32::from(w) / tree.size().width(), f32::from(h) / tree.size().height());
        resvg::render(&tree, scale, &mut theirs.as_mut());
        let far = ours.data().iter().zip(theirs.pixels()).filter(|(a, b)| {
            [(a.r, b.red()), (a.g, b.green()), (a.b, b.blue()), (a.a, b.alpha())].iter().any(|(a, b)| a.abs_diff(*b) > 24)
        });
        println!("{name}: {w}×{h}, {} layers, {:.3}% differ, skipped {}", made["layers"], far.count() as f64 * 100.0 / ours.data().len() as f64, made["skipped"]);
        std::fs::write(format!("{folder}/{name}-ours.png"), export::raster::png(&ours, None, &export::raster::Space::default()).ok_or("no picture")?)?;
        theirs.save_png(format!("{folder}/{name}-theirs.png"))?;
    }
    Ok(())
}
