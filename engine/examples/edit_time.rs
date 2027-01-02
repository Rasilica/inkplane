//! Time of one command, over and over, on a file: `edit_time FILE COMMAND JSON [times]`.
use inkplane_engine::{api::Session, fig, text::Fonts};
use std::{sync::Arc, time::Instant};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, command, json, rest @ ..] = &args[..] else { panic!("edit_time FILE COMMAND JSON [times]") };
    let times: usize = rest.first().map_or(20, |n| n.parse().expect("a number"));
    let mut fonts = Fonts::new(false);
    for font in ["Inter", "NotoSansKR", "PretendardVariable"] {
        fonts.add(std::fs::read(format!("{}/assets/fonts/{font}.ttf", env!("CARGO_MANIFEST_DIR"))).expect("a font"));
    }
    let opened = fig::open(Arc::new(std::fs::read(path).expect("readable"))).expect("valid");
    let mut session = Session::new(opened, fonts);
    let args = serde_json::from_str(json).expect("JSON");
    let mut took: Vec<f64> = Vec::new();
    for _ in 0..times {
        let start = Instant::now();
        session.call(command, &args).expect("done");
        took.push(start.elapsed().as_secs_f64() * 1e3);
    }
    took.sort_unstable_by(f64::total_cmp);
    println!("{command}: median {:.2} ms, most {:.2} ms", took[took.len() / 2], took[took.len() - 1]);
}
