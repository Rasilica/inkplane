use super::*;
use kurbo::{PathEl, Point, Shape as _};

const W: [u8; 4] = [255, 255, 255, 255];
const R: [u8; 4] = [220, 30, 30, 255];
const B: [u8; 4] = [20, 40, 200, 255];
const NONE: [u8; 4] = [0; 4];

fn image(w: usize, h: usize, color: impl Fn(usize, usize) -> [u8; 4]) -> Vec<u8> {
    (0..w * h).flat_map(|i| color(i % w, i / w)).collect()
}

/// Color painted at a point, nonzero winding, front shape wins.
fn at(shapes: &[Shape], p: Point) -> Option<[u8; 4]> {
    shapes.iter().rev().find(|s| s.path.winding(p) != 0).map(|s| s.color)
}

fn run(rgba: &[u8], w: usize, h: usize, options: Options) -> Vec<Shape> {
    trace(rgba, w, h, &options).unwrap()
}

#[test]
fn rectangle_has_exactly_its_corners() {
    let rgba = image(40, 30, |x, y| if (5..25).contains(&x) && (7..20).contains(&y) { R } else { NONE });
    let shapes = run(&rgba, 40, 30, Options::default());
    assert_eq!(shapes.len(), 1);
    let mut corners = Vec::new();
    for el in shapes[0].path.elements() {
        match *el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => corners.push((p.x, p.y)),
            PathEl::ClosePath => {}
            other => panic!("curve in a rectangle: {other:?}"),
        }
    }
    corners.sort_by(|a, b| a.partial_cmp(b).unwrap());
    corners.dedup();
    // Points in the middle of a side would show up here as extras.
    assert_eq!(corners, [(5.0, 7.0), (5.0, 20.0), (25.0, 7.0), (25.0, 20.0)]);
}

fn disc(x: usize, y: usize, r: f64) -> f64 {
    let inside = (0..16).filter(|i| {
        let p = Point::new(x as f64 + (i % 4) as f64 / 4.0 + 0.125, y as f64 + (i / 4) as f64 / 4.0 + 0.125);
        p.distance(Point::new(50.0, 50.0)) <= r
    });
    inside.count() as f64 / 16.0
}

#[test]
fn antialiased_circle_is_round_with_two_colors() {
    let rgba = image(100, 100, |x, y| {
        let t = disc(x, y, 30.0);
        std::array::from_fn(|c| (W[c] as f64 + (B[c] as f64 - W[c] as f64) * t).round() as u8)
    });
    let shapes = run(&rgba, 100, 100, Options::default());
    assert_eq!(shapes.iter().map(|s| s.color).collect::<Vec<_>>(), [W, B]);
    let circle = &shapes[1].path;
    let curves = circle.segments().count();
    assert!(curves <= 16, "{curves} segments");
    for seg in circle.segments() {
        for i in 0..=10 {
            let r = kurbo::ParamCurve::eval(&seg, i as f64 / 10.0).distance(Point::new(50.0, 50.0));
            assert!((r - 30.0).abs() <= 0.25, "radius {r}");
        }
    }
}

#[test]
fn three_regions_leave_no_gaps() {
    let color = |x: usize, y: usize| if y > 40 + x / 4 { B } else if x + y / 3 < 45 { R } else { W };
    let shapes = run(&image(80, 80, color), 80, 80, Options::default());
    assert_eq!(shapes.len(), 3);
    let mut wrong = 0;
    for y in 0..80 {
        for x in 0..80 {
            let got = at(&shapes, Point::new(x as f64 + 0.5, y as f64 + 0.5));
            assert!(got.is_some(), "gap at {x},{y}");
            wrong += usize::from(got != Some(color(x, y)));
        }
    }
    assert!(wrong <= 80, "{wrong} pixels differ");
    // Every shape but the front one goes on below its neighbours.
    let (back, below) = (&shapes[0], Point::new(60.5, 54.0));
    assert!(back.path.winding(below) != 0 && at(&shapes, below) != Some(back.color));
    let all = shapes.iter().map(|s| s.path.bounding_box()).reduce(|a, b| a.union(b)).unwrap();
    assert_eq!((all.x0, all.y0, all.x1, all.y1), (0.0, 0.0, 80.0, 80.0));
}

#[test]
fn holes_stay_open_only_over_empty_space() {
    let ring = |x: usize, y: usize, core: [u8; 4]| {
        let d = Point::new(x as f64, y as f64).distance(Point::new(30.0, 30.0));
        if d < 10.0 { core } else if d < 22.0 { R } else { NONE }
    };
    let open = run(&image(60, 60, |x, y| ring(x, y, NONE)), 60, 60, Options::default());
    assert_eq!(open.len(), 1);
    assert_eq!(at(&open, Point::new(30.0, 30.0)), None);
    assert_eq!(at(&open, Point::new(30.0, 14.0)), Some(R));
    assert_eq!(at(&open, Point::new(1.0, 1.0)), None);

    let filled = run(&image(60, 60, |x, y| ring(x, y, B)), 60, 60, Options::default());
    assert_eq!(filled.len(), 2);
    assert_ne!(filled[0].path.winding(Point::new(30.0, 30.0)), 0, "back shape is filled under the core");
    assert_eq!(at(&filled, Point::new(30.0, 30.0)), Some(B));
}

#[test]
fn specks_merge_and_background_drops() {
    let rgba = image(100, 100, |x, y| {
        if (x, y) == (10, 10) { B } else if (30..70).contains(&x) && (30..70).contains(&y) { R } else { W }
    });
    let kept = run(&rgba, 100, 100, Options { simplify: 0.0, ..Options::default() });
    assert_eq!(kept.len(), 3);
    let merged = run(&rgba, 100, 100, Options { simplify: 0.3, ..Options::default() });
    assert_eq!(merged.len(), 2);
    let bare = run(&rgba, 100, 100, Options { drop_background: true, simplify: 0.3, ..Options::default() });
    assert_eq!(bare.iter().map(|s| s.color).collect::<Vec<_>>(), [R]);
}

#[test]
fn large_images_keep_their_coordinates_and_repeat_exactly() {
    let rgba = image(2048, 512, |x, _| if x < 1024 { R } else { B });
    let first = run(&rgba, 2048, 512, Options::default());
    let bounds = first.iter().map(|s| s.path.bounding_box()).reduce(|a, b| a.union(b)).unwrap();
    assert_eq!((bounds.x0, bounds.y0, bounds.x1, bounds.y1), (0.0, 0.0, 2048.0, 512.0));
    assert_eq!(first, run(&rgba, 2048, 512, Options::default()));
}

#[test]
fn many_colors_and_noise_do_not_panic() {
    let rgba = image(64, 64, |x, y| {
        let n = (x * 7919 + y * 104_729 + x * y * 31) % 251;
        [(x * 4) as u8, (y * 4) as u8, n as u8, if n < 40 { n as u8 * 6 } else { 255 }]
    });
    for simplify in [0.0, 0.3, 1.0] {
        for smooth in [0.0, 1.0] {
            let shapes = run(&rgba, 64, 64, Options { colors: 8, simplify, smooth, drop_background: false });
            assert!(shapes.iter().all(|s| s.path.is_finite()), "non-finite point at {simplify} {smooth}");
        }
    }
    run(&image(1, 1, |_, _| R), 1, 1, Options::default());
}

#[test]
fn bad_input_is_an_error_and_clear_images_are_empty() {
    let options = Options::default();
    assert!(trace(&[], 0, 0, &options).is_err());
    assert!(trace(&[0; 7], 2, 1, &options).is_err());
    assert!(trace(&[0; 4], usize::MAX, 2, &options).is_err());
    assert!(trace(&[0; 4], 1, 1, &Options { colors: 1, ..options.clone() }).is_err());
    assert!(trace(&[0; 4], 1, 1, &Options { smooth: f64::NAN, ..options.clone() }).is_err());
    assert!(run(&[0; 64], 4, 4, options).is_empty());
}

#[test]
fn smoothed_edges_add_no_colors_of_their_own() {
    // A disc over nothing, with what a sharpening filter leaves around it.
    let rgba = image(100, 100, |x, y| {
        let t = disc(x, y, 30.0);
        let ring = Point::new(x as f64 + 0.5, y as f64 + 0.5).distance(Point::new(50.0, 50.0));
        let faint = if t == 0.0 && ring < 31.5 { 18 } else { 0 };
        let shade = if t == 1.0 && ring > 28.5 { 12 } else { 0 };
        [B[0] + shade / 3, B[1], B[2] - shade / 3, ((t * 255.0) as u8).max(faint)]
    });
    let shapes = run(&rgba, 100, 100, Options::default());
    assert_eq!(shapes.len(), 1, "{:?}", shapes.iter().map(|s| s.color).collect::<Vec<_>>());
    let area = kurbo::Shape::area(&shapes[0].path).abs();
    assert!((area / (std::f64::consts::PI * 900.0) - 1.0).abs() < 0.01, "{area}");
}
