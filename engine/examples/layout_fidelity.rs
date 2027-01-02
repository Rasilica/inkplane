//! Lay out every auto layout frame of a file again and compare with the stored positions.
//! Prints counts only, never names or text.
use inkplane_engine::{doc::Document, fig, id::Id, layout::{Item, Tree}, node::*, scene::Scene, text::{Fonts, Texts}};
use std::{collections::BTreeMap, sync::Arc};

fn add(tree: &mut Tree, doc: &Document, scene: &mut Scene, id: Id) -> usize {
    let index = tree.push(Item::new(scene.node(doc, id).unwrap()));
    for child in doc.children(id) {
        let child = add(tree, doc, scene, *child);
        tree.items[index].children.push(child);
    }
    index
}

fn main() {
    let path = std::env::args().nth(1).expect("a .fig file");
    let opened = fig::open(Arc::new(std::fs::File::open(path).unwrap())).unwrap();
    let mut fonts = Fonts::new(true);
    for file in ["Inter.ttf", "NotoSansKR.ttf", "PretendardVariable.ttf"] {
        fonts.add(std::fs::read(format!("assets/fonts/{file}")).unwrap());
    }
    let mut ed = inkplane_engine::api::Session::new(opened, fonts).ed;
    let mut texts = Texts::new(ed.scene.texts.fonts.fork());
    let (mut count, mut wrong): (BTreeMap<String, usize>, BTreeMap<String, usize>) = Default::default();
    let mut shown = 0;
    for node in ed.doc.nodes() {
        let Some(stack) = &node.stack else { continue };
        if ed.doc.children(node.id).is_empty() || node.kind == Kind::Instance {
            continue;
        }
        let mut tree = Tree { items: Vec::new(), host: &mut texts };
        let root = add(&mut tree, &ed.doc, &mut ed.scene, node.id);
        tree.items[root].dirty = true;
        // The parent decides the size of a frame that fills it.
        let parent = ed.doc.get(node.parent).and_then(|p| p.stack.clone());
        let fills = parent.map_or([false; 2], |p| {
            let main = usize::from(p.axis == Axis::Vertical);
            let mut out = [false; 2];
            out[main] = node.item.grow > 0.0 && !node.item.absolute;
            out[1 - main] = node.item.align == SelfAlign::Stretch && !node.item.absolute;
            out
        });
        tree.arrange(root, [0, 1].map(|a| fills[a].then_some(node.size[a])));
        let off = |a: f32, b: f32| (a - b).abs() > 0.51;
        let size = (0..2).any(|a| off(tree.items[root].size[a], node.size[a]));
        let moved = tree.items[1..].iter().any(|item| {
            let old = &item.node;
            old.visible && ((0..2).any(|a| off(item.size[a], old.size[a]))
                || off(item.transform.0[2], old.transform.0[2]) || off(item.transform.0[5], old.transform.0[5]))
        });
        *count.entry("frames".into()).or_default() += 1;
        if size || moved {
            let borders = node.stroke.takes_space && !node.strokes.is_empty();
            let key = format!("size {size} moved {moved} {:?} {:?} {:?} wrap {} grid {} hug {}/{} borders {borders} lines {}", stack.axis, stack.justify, stack.align, stack.wrap, stack.grid.is_some(), stack.hug_primary, stack.hug_counter, stack.counter_gap.is_some());
            *wrong.entry(key).or_default() += 1;
            if std::env::args().nth(2).is_some() && shown < 12 {
                shown += 1;
                println!("--- {:?} pads {:?} gap {} {:?} hug {}/{} want {:?} got {:?} fills {fills:?} stroke {:?}", stack.axis, stack.padding, stack.gap, stack.justify, stack.hug_primary, stack.hug_counter, node.size, tree.items[root].size, (node.stroke.takes_space, node.strokes.len(), node.stroke.weight, node.extra.styles.is_some()));
                for child in tree.items[root].children.clone() {
                    let i = &tree.items[child];
                    println!("   {:?} vis {} grow {} {:?} at {:?} size {:?} got {:?} {:?} stack {:?} {:?}", i.node.kind, i.node.visible, i.node.item.grow, i.node.item.align, (i.node.transform.x(), i.node.transform.y()), i.node.size, (i.transform.x(), i.transform.y()), i.size, i.node.stack.as_ref().map(|s| (s.axis, s.hug_primary, s.hug_counter)), i.node.text().map(|t| t.resize));
                }
            }
        }
    }
    println!("{count:?}\n{wrong:#?}");
}
