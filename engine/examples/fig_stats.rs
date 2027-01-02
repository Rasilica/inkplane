//! Open a file, report counts and memory, save a copy. Never prints names or text.
use inkplane_engine::fig;
use std::{collections::BTreeMap, sync::Arc, time::Instant};

fn rss() -> String {
    let pid = std::process::id().to_string();
    let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &pid]).output().unwrap();
    format!("{} MB", String::from_utf8(out.stdout).unwrap().trim().parse::<u64>().unwrap_or(0) / 1024)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let start = Instant::now();
    let mut opened = fig::open(Arc::new(std::fs::File::open(&args[0]).unwrap())).unwrap();
    println!("open {:?}, rss {}, nodes {}", start.elapsed(), rss(), opened.document.len());
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for node in opened.document.nodes() {
        *kinds.entry(format!("{:?}", node.kind)).or_default() += 1;
    }
    println!("{kinds:?} pages {} repaired {}", opened.document.pages().count(), opened.repaired.len());
    if let Some(path) = args.get(1) {
        let start = Instant::now();
        let out = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
        opened.origin.save(&mut opened.document, None, inkplane_engine::fig::Contents::Everything, out).unwrap();
        println!("save {:?}, {} bytes, rss {}", start.elapsed(), std::fs::metadata(path).unwrap().len(), rss());
    }
}
