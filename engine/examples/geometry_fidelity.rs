//! Compare the fills and borders this engine draws with the outlines stored in a file.
//! Prints counts only, never names or text.
use inkplane_engine::{fig, geometry::{self, Area, Band}, node::*, scene::Scene, text::Fonts};
use kurbo::{Point, Rect, Shape as _, Vec2};
use std::{collections::BTreeMap, sync::Arc};

const GRID: u32 = 48;
/// Distance in which an edge may lie elsewhere.
const SLACK: f64 = 0.1;
/// Share of the samples inside the shape that may differ.
const LIMIT: f64 = 0.02;

fn in_bands(bands: &[Band], p: Point) -> bool {
    let inside = |path: &kurbo::BezPath, even_odd| {
        let winding = geometry::flat(path).winding(p);
        if even_odd { winding % 2 != 0 } else { winding != 0 }
    };
    bands.iter().any(|b| inside(&b.path, b.even_odd) && b.clip.as_ref().is_none_or(|c| inside(&c.path, c.even_odd)))
}

/// Share of samples that differ, in a grid over `bounds`.
fn differing(bounds: Rect, want: impl Fn(Point) -> bool, got: impl Fn(Point) -> bool) -> f64 {
    let (mut inside, mut wrong) = (0, 0);
    let at = |i: u32| (f64::from(i) + 0.5) / f64::from(GRID);
    for p in (0..GRID * GRID).map(|i| bounds.origin() + Vec2::new(at(i % GRID) * bounds.width(), at(i / GRID) * bounds.height())) {
        let (expected, drawn) = (want(p), got(p));
        inside += u32::from(expected || drawn);
        let near = [(0.0, SLACK), (SLACK, 0.0), (0.0, -SLACK), (-SLACK, 0.0)];
        wrong += u32::from(expected != drawn && near.iter().all(|d| got(p + Vec2::from(*d)) == drawn && want(p + Vec2::from(*d)) == expected));
    }
    f64::from(wrong) / f64::from(inside.max(1))
}

fn main() {
    let path = std::env::args().nth(1).expect("a .fig file");
    let show = std::env::args().nth(2).is_some();
    let mut opened = fig::open(Arc::new(std::fs::File::open(path).unwrap())).unwrap();
    let (mut count, mut wrong) = (BTreeMap::<String, u32>::new(), BTreeMap::<String, u32>::new());
    // Boolean groups show what is stored until they change, so without it they are made again.
    let nodes: Vec<Arc<Node>> = opened.document.nodes().cloned().collect();
    for node in nodes.iter().filter(|n| matches!(n.shape, Shape::Boolean(_)) && n.extra.fill_outline.is_some()) {
        opened.document.update(node.id, |n| n.extra_mut().fill_outline = None).unwrap();
    }
    let mut fonts = Fonts::new(true);
    for file in ["Inter.ttf", "NotoSansKR.ttf", "PretendardVariable.ttf"] {
        fonts.add(std::fs::read(format!("assets/fonts/{file}")).unwrap());
    }
    let mut scene = Scene::new(&opened.document, fonts);
    for node in nodes.iter().filter(|n| n.kind != Kind::Text) {
        let is_group = matches!(node.shape, Shape::Boolean(_));
        let (size, mine) = (geometry::size(node), if is_group { scene.areas(&opened.document, node.id).to_vec() } else { geometry::areas(node) });
        let fill = geometry::stored(node.extra.fill_outline.as_deref(), size);
        let line = geometry::stored(node.extra.stroke_outline.as_deref(), size);
        let inside = |areas: &[Area], p| areas.iter().any(|a| a.contains(p));
        let mut check = |what: &str, bounds: Rect, share: f64| {
            *count.entry(what.into()).or_default() += 1;
            if share > LIMIT {
                let s = &node.stroke;
                let shape = match &node.shape { Shape::Vector(n) => format!("Vector styles {}", !n.styles.is_empty()), other => format!("{other:?}") };
                *wrong.entry(format!("{what} {:?} {shape} {:?} {:?} {:?} dash {} sides {}", node.kind, s.align, s.cap, s.join, !s.dash.is_empty(), s.sides.is_some())).or_default() += 1;
                if show {
                    println!("{} {what} {:.0}% of {:.1}x{:.1} corners {:?} weight {}", node.id, share * 100.0, bounds.width(), bounds.height(), node.corners, s.weight);
                }
            }
        };
        if let Some(bounds) = geometry::bounds(&fill) {
            check("fill", bounds, differing(bounds, |p| inside(&fill, p), |p| inside(&mine, p)));
        }
        if let Some(bounds) = geometry::bounds(&line) {
            let bands = geometry::bands(node, &mine, &geometry::edges(node, &mine));
            // Outlines of borders inside or outside a shape are twice as wide and cut when drawn.
            let side = |p| fill.is_empty() || match node.stroke.align {
                StrokeAlign::Center => true,
                StrokeAlign::Inside => inside(&fill, p),
                StrokeAlign::Outside => !inside(&fill, p),
            };
            check("border", bounds, differing(bounds, |p| inside(&line, p) && side(p), |p| in_bands(&bands, p)));
        }
    }
    println!("{count:?}\n{wrong:#?}");
}
