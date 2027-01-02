//! Render a page or a layer of a file to a PNG and report how long it took.
//!
//! cargo run --release --example render -- file.fig out.png [page index or layer id] [longest side]
//!
//! A .json file is read as a document of the first Inkplane.

use inkplane_engine::{
    api::Session,
    fig,
    id::Id,
    render::{Renderer, Shot},
    scene::Scene,
    text::Fonts,
};
use kurbo::{Affine, Rect};
use std::{error::Error, sync::Arc, time::Instant};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, output, rest @ ..] = &args[..] else { return Err("usage: render FILE OUT.png [PAGE|ID] [SIDE]".into()) };
    let start = Instant::now();
    let mut fonts = Fonts::new(true);
    for font in ["Inter", "NotoSansKR", "PretendardVariable"] {
        fonts.add(std::fs::read(format!("{}/assets/fonts/{font}.ttf", env!("CARGO_MANIFEST_DIR")))?);
    }
    let (doc, origin) = if input.ends_with(".json") {
        let ed = Session::from_design(&std::fs::read_to_string(input)?, fonts.fork())?.ed;
        (ed.doc, ed.origin)
    } else {
        let file = fig::open(Arc::new(std::fs::File::open(input)?))?;
        (file.document, Arc::new(file.origin))
    };
    let doc = &doc;
    println!("open {:?}, {} layers", start.elapsed(), doc.len());
    let mut scene = Scene::new(doc, fonts);
    let what = rest.first().map_or("0", String::as_str);
    let id = match what.parse::<usize>() {
        Ok(index) => doc.pages().nth(index).ok_or("no such page")?.id,
        Err(_) => what.parse::<Id>().map_err(|_| "not a page index or layer id")?,
    };
    let side: f64 = rest.get(1).map_or(Ok(2000.0), |s| s.parse())?;
    let start = Instant::now();
    let node = doc.need(id)?.clone();
    let is_page = node.kind == inkplane_engine::node::Kind::Page;
    let bounds: Rect = if is_page { scene.extent(doc, id).ink } else { scene.bounds(doc, id) };
    println!("measure {:?}: {:.0}×{:.0}", start.elapsed(), bounds.width(), bounds.height());
    let scale = (side / bounds.width().max(bounds.height())).min(4.0);
    let view = Affine::scale(scale) * Affine::translate((-bounds.x0, -bounds.y0));
    let (width, height) = ((bounds.width() * scale).ceil() as u16, (bounds.height() * scale).ceil() as u16);
    let shot = Shot { view, width, height, background: Some(inkplane_engine::node::Rgba([0.96, 0.96, 0.96, 1.0])) };
    let mut renderer = Renderer::default();
    let mut picture = None;
    for turn in ["first", "again"] {
        let start = Instant::now();
        picture = Some(renderer.render(doc, &mut scene, &*origin, &[id], shot));
        println!("render {turn} {width}×{height}: {:?}", start.elapsed());
    }
    println!("decoded images {} KiB", renderer.image_bytes() / 1024);
    std::fs::write(output, picture.ok_or("nothing was drawn")?.into_png()?)?;
    Ok(())
}
