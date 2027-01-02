//! Blurred backgrounds, glass and grain. The colors are read from pictures Figma exported of the
//! same layers.

use super::*;

const SEA: Rgba = Rgba([0.0, 192.0 / 255.0, 96.0 / 255.0, 1.0]);
const BRICK: Rgba = Rgba([224.0 / 255.0, 32.0 / 255.0, 32.0 / 255.0, 1.0]);
const SKY: Rgba = Rgba([154.0 / 255.0, 180.0 / 255.0, 245.0 / 255.0, 1.0]);

fn barely() -> Paints {
    [Paint { opacity: 1.0 / 255.0, ..Paint::solid(Rgba::WHITE) }].into()
}

/// A red frame with something green in it and a pane of 60 units over its middle.
fn pane(green: impl FnOnce(&mut Node), kind: Kind, edit: impl FnOnce(&mut Node)) -> Pixmap {
    let mut b = Board::new();
    let frame = b.at(b.page, Kind::Frame, [0.0, 0.0, 120.0, 120.0], |n| (n.fills, n.clips) = (fill(BRICK), true));
    b.at(frame, Kind::Rectangle, [30.0, 30.0, 60.0, 60.0], |n| {
        n.fills = fill(SEA);
        green(n);
    });
    b.at(frame, kind, [30.0, 30.0, 60.0, 60.0], |n| {
        n.fills = barely();
        edit(n);
    });
    b.draw(120, 120)
}

fn blur(radius: f32) -> Arc<[Effect]> {
    [effect(EffectKind::BackgroundBlur, radius)].into()
}

#[track_caller]
fn all_near(drawn: &Pixmap, want: &[([u16; 2], [u8; 3])], slack: u8) {
    for ([x, y], [r, g, b]) in want {
        near(drawn, *x, *y, [*r, *g, *b, 255], slack);
    }
}

#[test]
fn a_background_blur_takes_no_color_from_beyond_the_layer() {
    let same = pane(|_| (), Kind::Rectangle, |n| n.effects = blur(40.0));
    all_near(&same, &[([32, 60], [2, 191, 97]), ([31, 31], [2, 191, 97]), ([28, 60], [224, 32, 32])], 2);
    let (sin, cos) = 30_f32.to_radians().sin_cos();
    let turned = pane(|_| (), Kind::Rectangle, |n| {
        n.transform = Matrix([cos, -sin, 30.0, sin, cos, 30.0]);
        n.effects = blur(40.0);
    });
    all_near(&turned, &[([20, 70], [137, 95, 57]), ([40, 60], [63, 148, 79]), ([50, 75], [57, 152, 81]), ([35, 85], [114, 112, 64])], 5);
    // The corners of the box around a circle count.
    let round = pane(|n| n.corners = [30.0; 4], Kind::Ellipse, |n| n.effects = blur(40.0));
    all_near(&round, &[([60, 60], [22, 177, 91]), ([35, 60], [38, 166, 87]), ([60, 86], [40, 163, 86]), ([45, 45], [31, 171, 89])], 4);
}

#[test]
fn a_background_blur_shows_only_under_what_is_painted() {
    let white = |opacity: f32| -> Paints { [Paint { opacity, ..Paint::solid(Rgba::WHITE) }].into() };
    let half = |n: &mut Node| n.size[0] = 30.0;
    let ring = pane(half, Kind::Rectangle, |n| {
        (n.fills, n.strokes, n.effects) = ([].into(), white(0.25), blur(20.0));
        n.stroke = Arc::new(Stroke { weight: 12.0, ..Stroke::default() });
    });
    all_near(&ring, &[([34, 60], [65, 207, 135]), ([48, 60], [0, 192, 96]), ([75, 60], [224, 32, 32]), ([60, 35], [153, 145, 111])], 5);
    // A border outside leaves room around the layer, so more is seen.
    let framed = pane(half, Kind::Rectangle, |n| {
        (n.fills, n.strokes, n.effects) = (white(0.25), fill(Rgba::WHITE), blur(20.0));
        n.stroke = Arc::new(Stroke { weight: 8.0, align: StrokeAlign::Outside, ..Stroke::default() });
    });
    all_near(&framed, &[([33, 60], [121, 167, 120]), ([50, 60], [88, 191, 129]), ([62, 60], [168, 133, 106]), ([80, 60], [231, 88, 88])], 6);
}

#[test]
fn a_pane_in_a_faded_group_sees_what_is_behind_the_group() {
    let mut b = Board::new();
    b.rect([0.0, 0.0, 120.0, 120.0], |n| n.fills = fill(BRICK));
    b.rect([30.0, 30.0, 30.0, 60.0], |n| n.fills = fill(SEA));
    let group = b.at(b.page, Kind::Group, [30.0, 30.0, 60.0, 60.0], |n| n.opacity = 0.5);
    b.at(group, Kind::Rectangle, [0.0, 0.0, 60.0, 60.0], |n| {
        n.fills = [Paint { opacity: 0.25, ..Paint::solid(Rgba::WHITE) }].into();
        n.effects = blur(20.0);
    });
    let drawn = b.draw(120, 120);
    all_near(&drawn, &[([31, 60], [32, 200, 116]), ([45, 60], [35, 197, 116]), ([58, 60], [67, 175, 106]), ([70, 60], [217, 67, 63])], 6);
}

#[test]
fn a_frame_without_a_fill_blurs_only_behind_what_is_in_it() {
    let mut b = Board::new();
    b.rect([0.0, 0.0, 120.0, 120.0], |n| n.fills = fill(BRICK));
    b.rect([30.0, 30.0, 30.0, 60.0], |n| n.fills = fill(SEA));
    let frame = b.at(b.page, Kind::Frame, [30.0, 30.0, 60.0, 60.0], |n| n.effects = blur(20.0));
    b.at(frame, Kind::Rectangle, [20.0, 20.0, 40.0, 20.0], |n| n.fills = barely());
    let drawn = b.draw(120, 120);
    all_near(&drawn, &[([58, 40], [0, 192, 96]), ([62, 40], [224, 32, 32])], 0);
    assert!(at(&drawn, 58, 60)[0] > 60, "{:?}", at(&drawn, 58, 60));
}

#[test]
fn the_edge_of_a_blurred_background_stays_opaque() {
    let flat = Effect { glass: Some(Glass { splay: 0.0, ..Glass::default() }), ..effect(EffectKind::Glass, 10.0) };
    for effect in [effect(EffectKind::BackgroundBlur, 10.0), effect(EffectKind::Glass, 10.0), flat] {
        let drawn = pane(|_| (), Kind::Ellipse, |n| n.effects = [effect.clone()].into());
        assert!(drawn.data().iter().all(|p| p.a == 255), "{effect:?}");
    }
}

#[test]
fn glass_needs_no_fill() {
    let glass = Glass { refraction: 0.0, depth: 1.0, dispersion: 0.0, light: 0.0, splay: 0.0, ..Glass::default() };
    let drawn = pane(|n| n.size[0] = 30.0, Kind::Frame, |n| {
        n.fills = [].into();
        n.effects = [Effect { glass: Some(glass), ..effect(EffectKind::Glass, 20.0) }].into();
    });
    all_near(&drawn, &[([31, 60], [100, 120, 68]), ([45, 60], [15, 182, 92]), ([75, 60], [215, 40, 35]), ([95, 60], [224, 32, 32])], 12);
}

#[test]
fn glass_does_not_see_past_the_frame_it_is_in() {
    let glass = Glass { refraction: 0.0, depth: 1.0, dispersion: 0.0, light: 0.0, splay: 0.0, ..Glass::default() };
    let drawn = pane(|_| (), Kind::Frame, |n| n.effects = [Effect { glass: Some(glass), ..effect(EffectKind::Glass, 40.0) }].into());
    all_near(&drawn, &[([60, 60], [28, 172, 89]), ([35, 60], [92, 128, 71]), ([86, 60], [102, 121, 69])], 10);
    let blue_and_green = |x: u16| u16::from(at(&drawn, x, 60)[1]) + u16::from(at(&drawn, x, 60)[2]);
    assert!(blue_and_green(89) < 185, "white from outside of the frame, {}", blue_and_green(89));
}

fn grain(density: f32, blend: Blend) -> Effect {
    let grain = Grain { density, size: [2.0; 2], ..Grain::default() };
    Effect { grain, blend, color: Rgba::BLACK, ..effect(EffectKind::Noise, 0.0) }
}

/// The darkest color of a square and the share of it that is less than half as bright as the
/// brightest.
fn dark([x, y, side]: [u16; 3], drawn: &Pixmap) -> ([u8; 4], f64) {
    let all: Vec<[u8; 4]> = (0..side * side).map(|i| at(drawn, x + i % side, y + i / side)).collect();
    let bright = |p: &[u8; 4]| p[0].max(p[1]).max(p[2]);
    let most = all.iter().map(bright).max().unwrap();
    let count = all.iter().filter(|p| bright(p) < most / 2).count();
    (all.iter().copied().min_by_key(bright).unwrap(), count as f64 / all.len() as f64)
}

#[test]
fn grain_covers_everything_a_layer_shows_and_nothing_else() {
    let mut b = Board::new();
    let shadow = Effect { offset: [30.0, 0.0], color: SKY, ..effect(EffectKind::DropShadow, 0.0) };
    let frame = b.at(b.page, Kind::Frame, [0.0, 0.0, 60.0, 60.0], |n| {
        (n.fills, n.strokes) = (fill(SKY), fill(SEA));
        n.stroke = Arc::new(Stroke { weight: 20.0, align: StrokeAlign::Outside, ..Stroke::default() });
        n.effects = [shadow, grain(1.0, Blend::Normal)].into();
    });
    b.at(frame, Kind::Rectangle, [20.0, 20.0, 40.0, 40.0], |n| n.fills = fill(BRICK));
    let group = b.at(b.page, Kind::Group, [120.0, 0.0, 60.0, 60.0], |n| n.effects = [grain(1.0, Blend::Normal)].into());
    b.at(group, Kind::Rectangle, [0.0, 0.0, 30.0, 60.0], |n| n.fills = fill(SKY));
    let drawn = b.draw(180, 80);
    for (what, place) in [("fill", [2, 2, 16]), ("child", [25, 25, 30]), ("border", [62, 2, 16]), ("group", [122, 2, 26])] {
        let (_, share) = dark(place, &drawn);
        assert!((0.3..0.6).contains(&share), "{what}: {share}");
    }
    assert_eq!(dark([82, 2, 26], &drawn).1, 0.0, "the shadow has none");
    assert_eq!(dark([152, 2, 26], &drawn).1, 0.0, "nor does the empty part of a group");
}

#[test]
fn grain_is_as_clear_as_its_layer() {
    let mut b = Board::new();
    b.rect([0.0, 0.0, 60.0, 60.0], |n| {
        n.fills = [Paint { opacity: 0.3, ..Paint::solid(SKY) }].into();
        n.effects = [grain(1.0, Blend::Normal)].into();
    });
    b.rect([60.0, 0.0, 60.0, 60.0], |n| {
        let color = Rgba([70.0 / 255.0, 180.0 / 255.0, 130.0 / 255.0, 1.0]);
        (n.fills, n.effects) = (fill(SKY), [Effect { color, ..grain(1.0, Blend::LinearBurn) }].into());
    });
    let drawn = b.draw(120, 60);
    for (place, want) in [([5, 5, 50], [156, 162, 176, 255]), ([65, 5, 50], [0, 105, 120, 255])] {
        let (found, _) = dark(place, &drawn);
        assert!(found.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 2), "{found:?} instead of {want:?}");
    }
}

#[test]
fn shadows_can_burn() {
    let mut b = Board::new();
    b.rect([0.0, 0.0, 60.0, 60.0], |n| {
        let color = Rgba([70.0 / 255.0, 180.0 / 255.0, 130.0 / 255.0, 1.0]);
        n.fills = fill(SKY);
        n.effects = [Effect { offset: [10.0, 10.0], color, blend: Blend::LinearBurn, ..effect(EffectKind::InnerShadow, 0.0) }].into();
    });
    let drawn = b.draw(60, 60);
    all_near(&drawn, &[([5, 30], [0, 105, 120]), ([40, 40], [154, 180, 245])], 2);
}
