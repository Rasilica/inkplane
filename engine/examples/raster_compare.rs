//! The same shapes drawn by the rasterizer the engine uses and by tiny-skia. Prints milliseconds.
use kurbo::{Affine, BezPath, Circle, Point, RoundedRect, Shape as _, Stroke};
use std::time::Instant;
use vello_cpu::{
    Pixmap, RenderContext, Resources,
    color::{AlphaColor, Srgb, palette::css},
    peniko::{ColorStop, Gradient},
};

const SIZE: (u16, u16) = (1440, 900);
const COUNT: usize = 4000;
const TIMES: usize = 31;

fn place(i: usize) -> (f64, f64) {
    ((i % 100) as f64 * 14.0, ((i / 100) * 22) as f64 + 0.3)
}

fn box_at(i: usize) -> BezPath {
    let (x, y) = place(i);
    RoundedRect::new(x, y, x + 36.0, y + 24.0, 6.0).to_path(0.1)
}

fn ring_at(i: usize) -> BezPath {
    let (x, y) = place(i);
    Circle::new((x + 10.0, y + 10.0), 9.5).to_path(0.1)
}

fn skia(path: &BezPath) -> tiny_skia::Path {
    let mut out = tiny_skia::PathBuilder::new();
    let p = |p: Point| (p.x as f32, p.y as f32);
    for part in path.elements() {
        match *part {
            kurbo::PathEl::MoveTo(a) => out.move_to(p(a).0, p(a).1),
            kurbo::PathEl::LineTo(a) => out.line_to(p(a).0, p(a).1),
            kurbo::PathEl::QuadTo(a, b) => out.quad_to(p(a).0, p(a).1, p(b).0, p(b).1),
            kurbo::PathEl::CurveTo(a, b, c) => out.cubic_to(p(a).0, p(a).1, p(b).0, p(b).1, p(c).0, p(c).1),
            kurbo::PathEl::ClosePath => out.close(),
        }
    }
    out.finish().expect("a path")
}

fn median(mut draw: impl FnMut()) -> f64 {
    let mut took: Vec<f64> = (0..TIMES)
        .map(|_| {
            let start = Instant::now();
            draw();
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    took.sort_unstable_by(f64::total_cmp);
    took[TIMES / 2]
}

fn vello(draw: impl Fn(&mut RenderContext)) -> f64 {
    let (mut context, mut out, mut resources) = (RenderContext::new(SIZE.0, SIZE.1), Pixmap::new(SIZE.0, SIZE.1), Resources::new());
    median(|| {
        context.reset();
        draw(&mut context);
        context.flush();
        context.render(&mut out, &mut resources);
    })
}

fn other(draw: impl Fn(&mut tiny_skia::Pixmap)) -> f64 {
    let mut out = tiny_skia::Pixmap::new(SIZE.0.into(), SIZE.1.into()).expect("a size");
    median(|| {
        out.fill(tiny_skia::Color::TRANSPARENT);
        draw(&mut out);
    })
}

fn main() {
    let boxes: Vec<BezPath> = (0..COUNT).map(box_at).collect();
    let rings: Vec<BezPath> = (0..COUNT).map(ring_at).collect();
    let boxes_there: Vec<_> = boxes.iter().map(skia).collect();
    let rings_there: Vec<_> = rings.iter().map(skia).collect();
    let paint = |shader| tiny_skia::Paint { shader, anti_alias: true, ..tiny_skia::Paint::default() };
    let blue = || tiny_skia::Shader::SolidColor(tiny_skia::Color::from_rgba8(68, 102, 255, 204));
    let still = tiny_skia::Transform::identity();
    let color: AlphaColor<Srgb> = AlphaColor::from_rgba8(68, 102, 255, 204);

    let here = vello(|c| {
        c.set_paint(color);
        boxes.iter().for_each(|b| c.fill_path(b));
    });
    let there = other(|out| boxes_there.iter().for_each(|b| out.fill_path(b, &paint(blue()), tiny_skia::FillRule::Winding, still, None)));
    println!("{COUNT} rounded boxes:      vello_cpu {here:.1}, tiny-skia {there:.1}");

    let here = vello(|c| {
        for (i, b) in boxes.iter().enumerate() {
            let (x, y) = place(i);
            let stops = [ColorStop::from((0.0, css::BLUE)), ColorStop::from((1.0, css::PURPLE))];
            c.set_paint(Gradient::new_linear((x, y), (x + 36.0, y)).with_stops(stops));
            c.fill_path(b);
        }
    });
    let there = other(|out| {
        for (i, b) in boxes_there.iter().enumerate() {
            let (x, y) = (place(i).0 as f32, place(i).1 as f32);
            let stop = |at, r, g, b| tiny_skia::GradientStop::new(at, tiny_skia::Color::from_rgba8(r, g, b, 255));
            let shader = tiny_skia::LinearGradient::new(
                (x, y).into(),
                (x + 36.0, y).into(),
                vec![stop(0.0, 0, 0, 255), stop(1.0, 128, 0, 128)],
                tiny_skia::SpreadMode::Pad,
                still,
            );
            out.fill_path(b, &paint(shader.expect("a gradient")), tiny_skia::FillRule::Winding, still, None);
        }
    });
    println!("{COUNT} boxes with gradient: vello_cpu {here:.1}, tiny-skia {there:.1}");

    let here = vello(|c| {
        c.set_paint(color);
        c.set_stroke(Stroke::new(2.0));
        rings.iter().for_each(|r| c.stroke_path(r));
    });
    let stroke = tiny_skia::Stroke { width: 2.0, ..tiny_skia::Stroke::default() };
    let there = other(|out| rings_there.iter().for_each(|r| out.stroke_path(r, &paint(blue()), &stroke, still, None)));
    println!("{COUNT} rings:              vello_cpu {here:.1}, tiny-skia {there:.1}");

    let big = Affine::scale(30.0) * box_at(0);
    let big_there = skia(&big);
    let here = vello(|c| {
        c.set_paint(color);
        (0..20).for_each(|_| c.fill_path(&big));
    });
    let there = other(|out| (0..20).for_each(|_| out.fill_path(&big_there, &paint(blue()), tiny_skia::FillRule::Winding, still, None)));
    println!("20 large boxes over one another: vello_cpu {here:.1}, tiny-skia {there:.1}");
}
