//! Time and memory of opening a file: `open_time FILE [times]`.
use std::{sync::Arc, time::Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("a file");
    let times = args.next().map_or(1, |n| n.parse().expect("a number"));
    let data = std::fs::read(path).expect("readable");
    for _ in 0..times {
        let start = Instant::now();
        let opened = inkplane_engine::fig::open(Arc::new(data.clone())).expect("valid");
        println!("{} nodes, {:.1} ms", opened.document.len(), start.elapsed().as_secs_f64() * 1e3);
    }
}
