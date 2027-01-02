//! Time of drawing a part of the first page over and over: `draw_time FILE X Y WIDTH HEIGHT ZOOM [times]`.
use inkplane_engine::{
    fig,
    render::{Renderer, Shot},
    scene::Scene,
    text::Fonts,
};
use kurbo::Affine;
use std::{sync::Arc, time::Instant};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let n: Vec<f64> = args[1..].iter().map(|a| a.parse().expect("a number")).collect();
    let [x, y, width, height, zoom, rest @ ..] = &n[..] else { panic!("draw_time FILE X Y WIDTH HEIGHT ZOOM [times]") };
    let mut fonts = Fonts::new(false);
    for font in ["Inter", "NotoSansKR", "PretendardVariable"] {
        fonts.add(std::fs::read(format!("{}/assets/fonts/{font}.ttf", env!("CARGO_MANIFEST_DIR"))).expect("a font"));
    }
    let file = fig::open(Arc::new(std::fs::File::open(&args[0]).expect("a file"))).expect("valid");
    let doc = &file.document;
    let mut scene = Scene::new(doc, fonts);
    let page = doc.pages().next().expect("a page").id;
    let view = Affine::scale(*zoom) * Affine::translate((-x, -y));
    let shot = Shot { view, width: *width as u16, height: *height as u16, background: None };
    let mut renderer = Renderer::default();
    let mut took: Vec<f64> = (0..rest.first().map_or(21, |n| *n as usize))
        .map(|_| {
            let start = Instant::now();
            renderer.render(doc, &mut scene, &file.origin, &[page], shot);
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    let first = took[0];
    took.sort_unstable_by(f64::total_cmp);
    println!("first {first:.1} ms, median {:.1} ms", took[took.len() / 2]);
}
