use super::*;
use crate::node::{BooleanOp, Cap, Join, Network, Segment, Stroke, StrokeAlign, VectorStyle, Vertex};
use kurbo::{ParamCurve, PathSeg};
use std::sync::Arc as Shared;

fn node(kind: Kind, w: f32, h: f32) -> Node {
    Node { size: [w, h], ..Node::new(kind, "") }
}

fn square(x: f64, y: f64, size: f64) -> Vec<Area> {
    vec![Area::new(Rect::new(x, y, x + size, y + size).to_path(0.0))]
}

fn near(a: f64, b: f64, tolerance: f64) {
    assert!((a - b).abs() <= tolerance, "{a} is not {b}");
}

fn band_area(node: &Node) -> f64 {
    let areas = areas(node);
    let edges = edges(node, &areas);
    stroke::outline(&bands(node, &areas, &edges)).unwrap().area().abs()
}

#[test]
fn corner_radii_share_an_edge_that_is_too_short_as_in_figma() {
    let fit = |radii| corners::fit_radii(Size::new(100.0, 70.0), radii);
    assert_eq!(fit([60.0, 60.0, 60.0, 20.0]), [50.0, 35.0, 35.0, 17.5]);
    assert_eq!(fit([100.0, 25.0, 0.0, 0.0]), [70.0, 20.0, 0.0, 0.0]);
    let pill = Node { corners: [999.0; 4], ..node(Kind::Rectangle, 100.0, 40.0) };
    let area = areas(&pill)[0].path.area();
    near(area, 60.0 * 40.0 + std::f64::consts::PI * 400.0, 0.5);
    // A corner beside a square one may take more than half of the edge.
    let mixed = Node { corners: [0.0, 10.0, 20.0, 40.0], ..node(Kind::Rectangle, 100.0, 70.0) };
    near(areas(&mixed)[0].path.area(), 7000.0 - (1.0 - std::f64::consts::FRAC_PI_4) * 2100.0, 0.5);
}

#[test]
fn smooth_corners_stay_inside_the_box_and_meet_the_plain_radius_at_zero() {
    let size = Size::new(200.0, 120.0);
    let plain = corners::rounded_box(size, [40.0; 4], 0.0);
    let almost = corners::rounded_box(size, [40.0; 4], 1e-6);
    // One cubic per corner bulges by a ten-thousandth of the radius.
    near(plain.area(), almost.area(), 2.0);
    let smooth = corners::rounded_box(size, [40.0; 4], 0.6);
    // Smoothing takes slightly more of the corner and never leaves the box.
    assert!(smooth.area() < plain.area() && smooth.area() > plain.area() - 200.0);
    let b = smooth.bounding_box();
    near(b.x0, 0.0, 1e-6);
    near(b.x1, 200.0, 1e-6);
    near(b.y1, 120.0, 1e-6);
    let tight = corners::rounded_box(Size::new(80.0, 80.0), [40.0; 4], 1.0);
    near(tight.area(), std::f64::consts::PI * 1600.0, 2.0);
    // Two curves for a corner without an arc, or the ends of dashes there would stick out.
    let whole = corners::rounded_box(size, [20.0; 4], 1.0);
    assert_eq!(whole.elements().iter().filter(|e| matches!(e, kurbo::PathEl::CurveTo(..))).count(), 8);
}

#[test]
fn polygons_and_stars_are_inscribed_in_the_box() {
    let triangle = Node { shape: Shape::Polygon(3), ..node(Kind::Polygon, 100.0, 100.0) };
    let b = areas(&triangle)[0].path.bounding_box();
    near(b.y0, 0.0, 1e-9);
    near(b.y1, 75.0, 1e-9);
    let star = Node { shape: Shape::Star(5, 0.382), ..node(Kind::Star, 100.0, 100.0) };
    let rounded = Node { corners: [5.0; 4], ..star.clone() };
    let (sharp, round) = (areas(&star)[0].path.clone(), areas(&rounded)[0].path.clone());
    assert!(round.area() < sharp.area());
    assert!(round.area() > sharp.area() * 0.8);
    assert_eq!(sharp.segments().count(), 10);
}

#[test]
fn arcs_make_pies_and_rings() {
    use std::f32::consts::{PI, TAU};
    let shape = |arc| areas(&Node { shape: Shape::Arc(arc), ..node(Kind::Ellipse, 100.0, 100.0) })[0].path.area();
    let disc = std::f64::consts::PI * 2500.0;
    // Four curves are within a thirtieth of a percent of an ellipse.
    near(shape([0.0, TAU, 0.0]), disc, 2.5);
    near(shape([0.0, PI, 0.0]), disc / 2.0, 1.5);
    near(shape([0.0, TAU, 0.5]), disc * 0.75, 2.0);
    near(shape([0.0, PI, 0.5]), disc * 0.375, 1.0);
    // The curves of an arc, counted by the gaps of its dashes in Figma.
    let curves = |sweep| areas(&Node { shape: Shape::Arc([0.0, sweep, 0.0]), ..node(Kind::Ellipse, 120.0, 120.0) })[0].path.elements().iter().filter(|e| matches!(e, kurbo::PathEl::CurveTo(..))).count();
    assert_eq!([0.3, 0.7, 0.9, 1.2, PI / 2.0, 2.5, 3.0, PI, 4.0, 6.2, TAU].map(curves), [1, 1, 2, 2, 4, 4, 4, 8, 8, 8, 4]);
}

#[test]
fn stroke_alignment_moves_the_border() {
    let border = |align, join| {
        let stroke = Stroke { weight: 10.0, align, join, ..Stroke::default() };
        band_area(&Node { stroke: Shared::new(stroke), ..node(Kind::Rectangle, 100.0, 100.0) })
    };
    near(border(StrokeAlign::Inside, Join::Miter), 10000.0 - 6400.0, 1.0);
    near(border(StrokeAlign::Center, Join::Miter), 12100.0 - 8100.0, 1.0);
    near(border(StrokeAlign::Outside, Join::Miter), 14400.0 - 10000.0, 1.0);
    // A round join gives up the outer corners.
    let corner = 400.0 - std::f64::consts::PI * 100.0;
    near(border(StrokeAlign::Outside, Join::Round), 4400.0 - corner, 3.0);
}

#[test]
fn sides_may_differ_and_thick_borders_fill_the_box() {
    let sides = Stroke { sides: Some([4.0, 0.0, 0.0, 0.0]), ..Stroke::default() };
    near(band_area(&Node { stroke: Shared::new(sides), ..node(Kind::Frame, 100.0, 50.0) }), 400.0, 0.1);
    let thick = Stroke { weight: 80.0, ..Stroke::default() };
    near(band_area(&Node { stroke: Shared::new(thick), ..node(Kind::Frame, 100.0, 50.0) }), 5000.0, 0.1);
}

#[test]
fn ellipse_strokes_follow_their_alignment() {
    let border = |align| {
        let stroke = Stroke { weight: 10.0, align, ..Stroke::default() };
        band_area(&Node { stroke: Shared::new(stroke), ..node(Kind::Ellipse, 100.0, 100.0) })
    };
    let ring = |outer: f64, inner: f64| std::f64::consts::PI * (outer * outer - inner * inner);
    near(border(StrokeAlign::Inside), ring(50.0, 40.0), 3.0);
    near(border(StrokeAlign::Center), ring(55.0, 45.0), 3.0);
    near(border(StrokeAlign::Outside), ring(60.0, 50.0), 3.0);
}

#[test]
fn an_arc_without_width_is_a_line_with_ends_and_an_inside() {
    let arc = |align, cap| {
        let stroke = Stroke { weight: 10.0, align, cap, ..Stroke::default() };
        band_area(&Node { stroke: Shared::new(stroke), shape: Shape::Arc([0.0, std::f32::consts::PI, 1.0]), ..node(Kind::Ellipse, 100.0, 100.0) })
    };
    let ring = |outer: f64, inner: f64| std::f64::consts::PI * (outer * outer - inner * inner) / 2.0;
    near(arc(StrokeAlign::Inside, Cap::None), ring(50.0, 40.0), 3.0);
    near(arc(StrokeAlign::Center, Cap::None), ring(55.0, 45.0), 3.0);
    near(arc(StrokeAlign::Outside, Cap::None), ring(60.0, 50.0), 3.0);
    near(arc(StrokeAlign::Center, Cap::Round), ring(55.0, 45.0) + 25.0 * std::f64::consts::PI, 3.0);
}

#[test]
fn the_stroke_of_a_line_is_above_it() {
    let line = Node { stroke: Shared::new(Stroke { weight: 4.0, ..Stroke::default() }), ..node(Kind::Line, 100.0, 0.0) };
    let drawn = |cap, align| {
        let mut line = line.clone();
        (line.stroke_mut().cap, line.stroke_mut().align) = (cap, align);
        let extent = stroke::extent(&line, &[]).unwrap();
        assert!(line.rect().inflate(stroke::reach(&line), stroke::reach(&line)).contains_rect(extent), "{cap:?} {extent:?}");
        extent
    };
    // Its ends are inside its length, and there is no side to choose.
    for align in [StrokeAlign::Inside, StrokeAlign::Center, StrokeAlign::Outside] {
        for cap in [Cap::None, Cap::Square] {
            assert_eq!(drawn(cap, align), Rect::new(0.0, -4.0, 100.0, 0.0));
        }
        for cap in [Cap::Round, Cap::LineArrow, Cap::TriangleArrow] {
            let ends = drawn(cap, align);
            assert!(ends.x0.abs() < 0.05 && (ends.x1 - 100.0).abs() < 0.05, "{cap:?} {ends:?}");
        }
        assert_eq!(drawn(Cap::Triangle, align).x0, 2.0);
    }
}

#[test]
fn dashes_caps_and_arrow_heads_cover_what_they_should() {
    let line = |stroke| band_area(&Node { stroke: Shared::new(stroke), ..node(Kind::Line, 100.0, 0.0) });
    let base = Stroke { weight: 2.0, align: StrokeAlign::Center, ..Stroke::default() };
    near(line(base.clone()), 200.0, 0.1);
    near(line(Stroke { cap: Cap::Square, ..base.clone() }), 200.0, 0.1);
    near(line(Stroke { dash: Shared::from([10.0, 10.0]), ..base.clone() }), 100.0, 0.1);
    // Two filled heads of depth 5 and base 10/√3 and a shaft half a weight inside them.
    let heads = 2.0 * 0.5 * 10.0 * 20.0 / 3f64.sqrt();
    let arrow = line(Stroke { cap: Cap::TriangleArrow, ..base.clone() });
    assert!(arrow > heads + 160.0 - 1.0 && arrow < heads + 164.0, "{arrow}");
    for cap in [Cap::LineArrow, Cap::Diamond, Cap::Triangle, Cap::Circle] {
        assert!(line(Stroke { cap, ..base.clone() }) > 200.0, "{cap:?}");
    }
    near(line(Stroke { cap: Cap::Round, ..base.clone() }), 196.0 + std::f64::consts::PI, 0.1);
}

/// Places are from an outline that Figma stored: 20 turns of 3.1 on a line of 62, with half a dash at the end.
#[test]
fn dashes_end_as_the_layer_says_and_stay_in_place_behind_a_head() {
    let at = |x, style| Vertex { at: Point::new(x, 0.0), style };
    let dashes = |cap| {
        let network = Network {
            vertices: vec![at(0.0, 0), at(62.0, 1)],
            segments: vec![Segment { end: 1, ..Segment::default() }],
            size: Size::new(62.0, 0.0),
            styles: vec![VectorStyle { id: 1, cap: Some(cap), ..VectorStyle::default() }],
            ..Network::default()
        };
        let stroke = Stroke { weight: 0.5, align: StrokeAlign::Center, cap: Cap::Round, dash: Shared::from([1.58, 1.58]), ..Stroke::default() };
        let line = Node { shape: Shape::Vector(Shared::new(network)), stroke: Shared::new(stroke), ..node(Kind::Vector, 62.0, 0.0) };
        bands(&line, &[], &edges(&line, &[])).remove(0).path
    };
    let covered = |path: &BezPath, x: f64| path.winding(Point::new(x, 0.01)) != 0;
    let [open, filled] = [Cap::LineArrow, Cap::TriangleArrow].map(dashes);
    for path in [&open, &filled] {
        assert!(covered(path, 59.6) && covered(path, 59.9) && !covered(path, 60.0), "a round end is half a weight longer");
    }
    assert!(!covered(&open, 60.9) && covered(&open, 61.0) && covered(&open, 62.0));
    assert!(!covered(&filled, 61.9), "nothing shows past the tip");
}

/// The curve of an arch is almost quadratic, which makes counting its crossings fragile.
#[test]
fn a_point_is_inside_a_symmetrical_arch_or_not() {
    let y = [1.6816516050100563, -0.5605504467785142];
    let mut arch = BezPath::new();
    arch.move_to((8.423782561032768, y[0]));
    arch.curve_to((6.084138984486981, y[1]), (2.3930808524900855, y[1]), (0.05343727594429898, y[0]));
    arch.close_path();
    let area = Area::new(arch);
    assert!(area.contains(Point::new(7.0, 1.2)) && !area.contains(Point::new(0.5, 0.4)) && !area.contains(Point::new(7.9, 0.4)));
}

#[test]
fn boolean_operations_keep_exact_areas_and_curves() {
    let shapes = [square(0.0, 0.0, 10.0), square(5.0, 5.0, 10.0)];
    let area = |op| combine(op, &shapes).unwrap().area().abs();
    near(area(BooleanOp::Union), 175.0, 1e-3);
    near(area(BooleanOp::Intersect), 25.0, 1e-3);
    near(area(BooleanOp::Subtract), 75.0, 1e-3);
    near(area(BooleanOp::Exclude), 150.0, 1e-3);
    let disc = vec![Area::new(kurbo::Circle::new((10.0, 5.0), 5.0).to_path(1e-4))];
    let bite = combine(BooleanOp::Subtract, &[square(0.0, 0.0, 10.0), disc]).unwrap();
    near(bite.area().abs(), 100.0 - std::f64::consts::PI * 12.5, 1e-2);
    assert!(bite.segments().any(|s| matches!(s, kurbo::PathSeg::Cubic(_) | kurbo::PathSeg::Quad(_))));
    assert!(bite.segments().count() < 16);
    let far = combine(BooleanOp::Intersect, &[square(0.0, 0.0, 1.0), square(9.0, 9.0, 1.0)]).unwrap();
    assert!(far.elements().is_empty());
}

fn triangle_with_tail() -> Network {
    let at = |x, y| Vertex { at: Point::new(x, y), style: 0 };
    let edge = |start, end| Segment { start, end, ..Segment::default() };
    Network {
        vertices: vec![at(0.0, 0.0), at(10.0, 0.0), at(0.0, 10.0), at(20.0, 0.0)],
        segments: vec![edge(0, 1), edge(1, 2), edge(2, 0), edge(1, 3)],
        size: Size::new(20.0, 10.0),
        ..Network::default()
    }
}

#[test]
fn networks_find_their_faces_and_open_runs() {
    let mut net = triangle_with_tail();
    network::rebuild_regions(&mut net);
    assert_eq!(net.regions.len(), 1);
    let areas = network::areas(&net, net.size, 0.0);
    near(areas[0].path.area().abs(), 50.0, 1e-9);
    // Drawn twice as wide.
    near(network::areas(&net, Size::new(40.0, 10.0), 0.0)[0].path.area().abs(), 100.0, 1e-9);
    let chains = network::chains(&net, net.size, 0.0);
    let length: f64 = chains.iter().map(|c| c.path.perimeter(1e-6)).sum();
    near(length, 20.0 + 200f64.sqrt() + 10.0, 1e-6);
    assert!(chains.iter().all(|c| !c.closed || c.ends == [1, 1]));
}

#[test]
fn a_shared_edge_separates_two_faces() {
    let mut net = triangle_with_tail();
    net.vertices[3].at = Point::new(10.0, 10.0);
    net.segments.push(Segment { start: 3, end: 2, ..Segment::default() });
    network::rebuild_regions(&mut net);
    assert_eq!(net.regions.len(), 2);
    let total: f64 = network::areas(&net, net.size, 0.0).iter().map(|a| a.path.area().abs()).sum();
    near(total, 100.0, 1e-9);
}

#[test]
fn splitting_and_removing_a_vertex_keeps_the_shape() {
    let mut net = triangle_with_tail();
    network::rebuild_regions(&mut net);
    let before = network::areas(&net, net.size, 0.0)[0].path.area();
    let added = network::split(&mut net, 1, 0.5).unwrap();
    assert_eq!(net.vertices[added as usize].at, Point::new(5.0, 5.0));
    near(network::areas(&net, net.size, 0.0)[0].path.area(), before, 1e-9);
    network::remove_vertex(&mut net, added);
    assert_eq!((net.vertices.len(), net.segments.len(), net.regions.len()), (4, 4, 1));
    near(network::areas(&net, net.size, 0.0)[0].path.area().abs(), 50.0, 1e-9);
}

#[test]
fn paths_and_networks_convert_both_ways() {
    let ring = corners::rounded_box(Size::new(50.0, 30.0), [8.0; 4], 0.0);
    let mut net = network::from_path(&ring, false);
    network::normalize(&mut net);
    let back = network::areas(&net, net.size, 0.0);
    near(back[0].path.area(), ring.area(), 1e-6);
    let blob = crate::network::encode(&net);
    let read = crate::network::decode(&blob).unwrap();
    assert_eq!(read.segments.len(), net.segments.len());
    let open = network::from_path(&BezPath::from_svg("M0 0 L10 0 L10 10").unwrap(), false);
    assert_eq!((open.vertices.len(), open.segments.len(), open.regions.len()), (3, 2, 0));
}

#[test]
fn vertices_may_have_their_own_radius() {
    let mut net = network::from_path(&Rect::new(0.0, 0.0, 10.0, 10.0).to_path(0.0), false);
    net.size = Size::new(10.0, 10.0);
    net.vertices[0].style = 7;
    net.styles.push(crate::node::VectorStyle { id: 7, radius: Some(4.0), ..Default::default() });
    let area = network::areas(&net, net.size, 0.0)[0].path.area().abs();
    near(area, 100.0 - (16.0 - std::f64::consts::PI * 4.0), 1e-2);
}

/// The sweep must survive shapes that touch, coincide or cross many times.
#[test]
fn boolean_operations_survive_degenerate_input() {
    let mut seed = 7u64;
    let mut random = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) % 21) as f64
    };
    for _ in 0..400 {
        let mut shape = |curved: bool| {
            let mut path = BezPath::new();
            path.move_to((random(), random()));
            for _ in 0..5 {
                let mut p = || Point::new(random(), random());
                if curved { path.curve_to(p(), p(), p()) } else { path.line_to(p()) }
            }
            path.close_path();
            vec![Area { path, even_odd: random() > 10.0, style: 0 }]
        };
        let shapes = [shape(false), shape(true)];
        for op in BooleanOp::ALL {
            combine(*op, &shapes).unwrap();
        }
    }
}

#[test]
fn corners_share_a_short_side_by_what_they_want_of_it() {
    // Cuts at the five points of a star of 80 by 60 with a radius of 6, from a file Figma wrote.
    let star = |inner: f32| Node { size: [80.0, 60.0], corners: [6.0; 4], shape: Shape::Star(5, inner), ..Node::new(Kind::Star, "") };
    let path = &areas(&star(0.382))[0].path;
    let starts: Vec<Point> = path.segments().filter(|s| matches!(s, PathSeg::Cubic(_))).map(|s| s.start()).collect();
    let near = |corner: (f64, f64), cut: f64| starts.iter().any(|p| (p.distance(corner.into()) - cut).abs() < 0.01);
    assert!(near((40.0, 0.0), 13.85), "{starts:?}");
    assert!(near((78.042, 20.729), 21.72), "{starts:?}");
    // The points at the sides of a thin star are too sharp to round.
    let thin = &areas(&star(0.1))[0].path;
    assert_eq!(thin.segments().filter(|s| matches!(s, PathSeg::Cubic(_))).count(), 6);
}

#[test]
fn a_radius_without_end_leaves_no_straight_side_and_no_gap() {
    let hexagon = Node { size: [80.0, 80.0], corners: [900.0; 4], shape: Shape::Polygon(6), ..Node::new(Kind::Polygon, "") };
    let path = &areas(&hexagon)[0].path;
    assert_eq!(path.segments().filter(|s| matches!(s, PathSeg::Cubic(_))).count(), 6);
    // It is all but the circle inside.
    let inside = std::f64::consts::PI * 40.0 * 40.0 * 0.75;
    assert!((path.area().abs() - inside).abs() < 10.0, "{} {inside}", path.area());
}
