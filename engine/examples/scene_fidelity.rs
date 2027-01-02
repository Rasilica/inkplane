//! Expand every instance of a file twice, with the sizes Figma cached and with this engine's
//! layout, and count the layers that differ. Prints counts only, never names or text.
use inkplane_engine::{fig, node::Kind, scene::Scene, text::Fonts};
use std::{collections::BTreeMap, sync::Arc, time::Instant};

fn main() {
    let path = std::env::args().nth(1).expect("a .fig file");
    let opened = fig::open(Arc::new(std::fs::File::open(path).unwrap())).unwrap();
    let mut fonts = Fonts::new(true);
    for file in ["Inter.ttf", "NotoSansKR.ttf", "PretendardVariable.ttf"] {
        fonts.add(std::fs::read(format!("assets/fonts/{file}")).unwrap());
    }
    let ed = inkplane_engine::api::Session::new(opened, fonts).ed;
    let doc = &ed.doc;
    let instances: Vec<_> = doc.nodes().filter(|n| n.kind == Kind::Instance).map(|n| n.id).collect();
    let mut scene = ed.scene;
    let boxes = |scene: &mut Scene| {
        let start = Instant::now();
        let mut out = Vec::new();
        for top in &instances {
            let mut queue = scene.children(doc, *top);
            while let Some(id) = queue.pop() {
                let node = scene.node(doc, id).unwrap();
                queue.extend(scene.children(doc, id));
                out.push((id, *top, node));
            }
        }
        println!("{} instances, {} layers, {:?}", instances.len(), out.len(), start.elapsed());
        out
    };
    let stored = boxes(&mut scene);
    scene.recompute(doc);
    let made = boxes(&mut scene);
    assert!(stored.iter().map(|e| (e.0,e.1)).eq(made.iter().map(|e| (e.0,e.1))), "instance membership or order changed");
    let mut wrong: BTreeMap<String, usize> = BTreeMap::new();
    let mut shown = 0;
    for ((id, top, a), (_, _, b)) in stored.iter().zip(&made) {
        let off = |a: f32, b: f32| (a - b).abs() > 0.6;
        let size = (0..2).any(|i| off(a.size[i], b.size[i]));
        let moved = off(a.transform.0[2], b.transform.0[2]) || off(a.transform.0[5], b.transform.0[5]);
        if a.visible && (size || moved) {
            *wrong.entry(format!("{:?} size {size} moved {moved}", a.kind)).or_default() += 1;
            if std::env::args().nth(2).is_some() && shown < 25 {
                shown += 1;
                let cached = doc.get(*top).unwrap().instance().unwrap().derived.len();
                println!("{id} in {top} derived {cached} {:?} {:?}/{:?} at {:?}/{:?} text {:?}", a.kind, a.size, b.size, (a.transform.x(), a.transform.y()), (b.transform.x(), b.transform.y()), a.text().map(|t| (t.resize, t.style.size)));
            }
        }
    }
    println!("differ {wrong:#?}");
}
