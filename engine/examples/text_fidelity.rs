//! Compare this engine's line breaks and widths with the layout stored in a file.
//! Prints counts only, never names or text. With a second argument the fonts of this computer are
//! left out, so more texts are laid out with the letters that the file keeps.
use inkplane_engine::{api::Session, fields, fig, node::TextResize, text};
use std::{collections::BTreeMap, sync::Arc};

fn main() {
    let path = std::env::args().nth(1).expect("a .fig file");
    let opened = fig::open(Arc::new(std::fs::File::open(path).unwrap())).unwrap();
    let mut fonts = text::Fonts::new(std::env::args().nth(2).is_none());
    for file in ["Inter.ttf", "NotoSansKR.ttf", "PretendardVariable.ttf"] {
        fonts.add(std::fs::read(format!("assets/fonts/{file}")).unwrap());
    }
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    let (mut widths, mut tops, mut heights): (Vec<f32>, Vec<f32>, Vec<f32>) = Default::default();
    let mut auto: BTreeMap<String, usize> = BTreeMap::new();
    let mut ed = Session::new(opened, fonts).ed;
    let mut fonts = ed.scene.texts.fonts.fork();
    let ids: Vec<_> = ed.doc.nodes().map(|n| n.id).collect();
    for id in ids {
        let node = &ed.scene.node(&ed.doc, id).unwrap();
        let (Some(block), Some(raw)) = (node.text(), &node.raw) else { continue };
        let Some(stored) = ed.origin.raw_fields(raw).and_then(|f| fields::read_glyphs(f.get("derivedTextData")?)) else {
            continue;
        };
        if stored.lines.is_empty() {
            continue;
        }
        let limits = text::Limits {
            width: (block.resize != TextResize::WidthAndHeight).then_some(node.size[0]),
            height: (block.resize == TextResize::None).then_some(node.size[1]),
        };
        let out = text::layout(&mut fonts, block, limits);
        *count.entry(if out.substituted { "font missing" } else { "font known" }).or_default() += 1;
        *count.entry(if stored.lines.len() > 1 { "multi-line" } else { "one line" }).or_default() += 1;
        let same = out.lines.len() == stored.lines.len()
            && out.lines.iter().zip(&stored.lines).all(|(a, b)| a.start == b.start);
        if !same {
            *count.entry(if out.substituted { "different breaks, font missing" } else { "different breaks" }).or_default() += 1;
            if out.truncated || block.truncate { *count.entry("  of which truncated").or_default() += 1; }
            continue;
        }
        for (a, b) in out.lines.iter().zip(&stored.lines) {
            widths.push((a.width - b.width).abs() / b.width.max(1.0));
            tops.push((a.baseline - b.at[1]).abs());
            heights.push((a.height - b.height).abs());
            if block.style.line_height == inkplane_engine::node::Length::AUTO {
                *auto.entry(format!("{:.2} -> {:.2}", a.height, b.height)).or_default() += 1;
            }
        }
    }
    println!("{count:?}");
    for (name, mut v) in [("width error", widths), ("baseline px", tops), ("height px", heights)] {
        v.sort_by(f32::total_cmp);
        let at = |q: f32| v.get(((v.len() as f32 - 1.0) * q) as usize).copied().unwrap_or(0.0);
        println!("{name}: median {:.4} p95 {:.4} p99 {:.4} max {:.4}", at(0.5), at(0.95), at(0.99), at(1.0));
    }
    println!("{auto:?}");
}
