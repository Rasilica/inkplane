//! What casts a shadow, what hides it and where an inner one lies, as read from Figma.

use super::*;

const WHITE: [u8; 4] = [255; 4];
const SHADE: [u8; 4] = [0, 0, 255, 255];

fn cast(kind: EffectKind, [x, y]: [f32; 2], spread: f32) -> Arc<[Effect]> {
    [Effect { offset: [x, y], spread, color: BLUE, ..effect(kind, 0.0) }].into()
}

fn drop(offset: [f32; 2], spread: f32) -> Arc<[Effect]> {
    cast(EffectKind::DropShadow, offset, spread)
}

fn inner(offset: [f32; 2], spread: f32) -> Arc<[Effect]> {
    cast(EffectKind::InnerShadow, offset, spread)
}

fn faint(color: Rgba) -> Paints {
    [Paint { opacity: 0.4, ..Paint::solid(color) }].into()
}

fn ink(n: &mut Node, weight: f32, align: StrokeAlign) {
    n.strokes = fill(Rgba::BLACK);
    n.stroke = Arc::new(Stroke { weight, align, ..Stroke::default() });
}

/// One layer of 40 by 40 at 20, 20 with a child of 20 by 20 that is half outside on the right.
fn one(kind: Kind, child: bool, edit: impl FnOnce(&mut Node)) -> Pixmap {
    let mut b = Board::new();
    let id = b.at(b.page, kind, [20.0, 20.0, 40.0, 40.0], edit);
    if child {
        b.at(id, Kind::Rectangle, [30.0, 10.0, 20.0, 20.0], |n| n.fills = faint(RED));
    }
    b.draw(100, 100)
}

#[test]
fn only_shapes_that_keep_their_form_grow_their_shadow() {
    let above = |kind: Kind, clips: bool| {
        let p = one(kind, false, |n| (n.fills, n.clips, n.effects) = (fill(RED), clips, drop([0.0; 2], 8.0)));
        at(&p, 40, 15)
    };
    assert_eq!([above(Kind::Rectangle, false), above(Kind::Ellipse, false), above(Kind::Frame, true)], [SHADE; 3]);
    assert_eq!([above(Kind::Frame, false), above(Kind::Star, false), above(Kind::Polygon, false)], [WHITE; 3]);
}

#[test]
fn the_shadow_grows_from_the_outside_of_the_stroke() {
    for kind in [Kind::Rectangle, Kind::Ellipse] {
        let p = one(kind, false, |n| {
            (n.fills, n.effects) = (fill(RED), drop([0.0; 2], 6.0));
            ink(n, 4.0, StrokeAlign::Outside);
        });
        near(&p, 40, 18, [0, 0, 0, 255], 1);
        near(&p, 40, 11, SHADE, 1);
        near(&p, 40, 8, WHITE, 1);
    }
}

#[test]
fn part_of_an_ellipse_grows_around_the_middle_of_its_box() {
    let quarter = |n: &mut Node| {
        n.shape = Shape::Arc([0.0, std::f32::consts::FRAC_PI_2, 0.0]);
        (n.fills, n.effects) = (fill(RED), drop([0.0; 2], 8.0));
    };
    let p = one(Kind::Ellipse, false, quarter);
    near(&p, 57, 57, SHADE, 1);
    near(&p, 38, 45, WHITE, 1);
}

#[test]
fn everything_drawn_casts_a_whole_shadow() {
    // A faint fill, a faint child outside and the stroke, moved to where nothing is drawn.
    let p = one(Kind::Frame, true, |n| {
        (n.fills, n.effects) = (faint(RED), drop([0.0, 30.0], 0.0));
        ink(n, 4.0, StrokeAlign::Outside);
    });
    near(&p, 40, 80, SHADE, 1);
    near(&p, 68, 65, SHADE, 1);
    near(&p, 40, 92, SHADE, 1);
    near(&p, 75, 65, WHITE, 1);
}

#[test]
fn a_group_and_a_bare_frame_cast_what_they_hold() {
    for kind in [Kind::Group, Kind::Frame] {
        let p = one(kind, true, |n| n.effects = drop([0.0, 12.0], 0.0));
        near(&p, 60, 57, SHADE, 1);
        // Below the faint child there is no shadow.
        near(&p, 60, 45, [255, 153, 153, 255], 1);
        near(&p, 40, 65, WHITE, 1);
    }
}

#[test]
fn a_stroke_alone_casts_itself_and_hides_what_falls_inside() {
    let p = one(Kind::Rectangle, false, |n| {
        n.effects = drop([12.0, 12.0], 0.0);
        ink(n, 4.0, StrokeAlign::Inside);
    });
    near(&p, 50, 34, WHITE, 1);
    near(&p, 70, 50, SHADE, 1);
    near(&p, 66, 66, WHITE, 1);
}

#[test]
fn the_shadow_of_a_stroke_alone_grows_to_both_sides() {
    for kind in [Kind::Rectangle, Kind::Ellipse] {
        let p = one(kind, false, |n| {
            n.effects = drop([0.0, 40.0], 3.0);
            ink(n, 4.0, StrokeAlign::Inside);
        });
        near(&p, 40, 98, SHADE, 1);
        near(&p, 40, 94, SHADE, 1);
        near(&p, 40, 91, WHITE, 1);
        near(&p, 40, 80, WHITE, 1);
        // An inner one covers a stroke with nothing left of it in the middle.
        let p = one(kind, false, |n| {
            n.effects = inner([0.0; 2], 3.0);
            ink(n, 4.0, StrokeAlign::Inside);
        });
        near(&p, 40, 22, SHADE, 1);
        near(&p, 40, 40, WHITE, 1);
    }
}

#[test]
fn the_stroke_of_an_open_frame_is_below_what_it_holds() {
    let draw = |clips: bool| {
        one(Kind::Frame, true, |n| {
            (n.clips, n.fills, n.effects) = (clips, fill(GREEN), inner([0.0, 14.0], 0.0));
            ink(n, 4.0, StrokeAlign::Inside);
        })
    };
    let (open, closed) = (draw(false), draw(true));
    near(&open, 58, 40, [102, 0, 0, 255], 1);
    near(&open, 40, 22, SHADE, 1);
    near(&closed, 58, 40, [0, 0, 0, 255], 1);
    near(&closed, 40, 22, [0, 0, 0, 255], 1);
}

#[test]
fn clear_parts_of_a_picture_cast_nothing() {
    let draw = |offset: [f32; 2]| {
        let mut b = Board::new();
        b.picture("half", 40, 40, |x, _| if x < 20 { [255, 0, 0, 90] } else { [0; 4] });
        b.rect([20.0, 20.0, 40.0, 40.0], |n| {
            n.fills = [Paint { kind: PaintKind::Image, image: Some("half".into()), ..Paint::default() }].into();
            n.effects = drop(offset, 0.0);
        });
        b.draw(100, 100)
    };
    let p = draw([0.0, 40.0]);
    near(&p, 30, 80, SHADE, 1);
    near(&p, 50, 80, WHITE, 1);
    // It shows through them too, but not through what is only faint.
    let p = draw([15.0, 0.0]);
    near(&p, 45, 40, SHADE, 1);
    near(&p, 38, 40, [255, 165, 165, 255], 2);
}

#[test]
fn an_inner_shadow_follows_the_outside_of_the_stroke() {
    let draw = |align: StrokeAlign| {
        one(Kind::Rectangle, false, |n| {
            (n.fills, n.effects) = (fill(RED), inner([0.0, 8.0], 0.0));
            ink(n, 4.0, align);
        })
    };
    let (outside, center) = (draw(StrokeAlign::Outside), draw(StrokeAlign::Center));
    near(&outside, 40, 23, SHADE, 1);
    near(&outside, 40, 25, [255, 0, 0, 255], 1);
    near(&center, 40, 25, SHADE, 1);
    near(&center, 40, 27, [255, 0, 0, 255], 1);
    near(&outside, 40, 18, [0, 0, 0, 255], 1);
}

#[test]
fn the_inner_shadow_of_a_frame_lies_on_what_it_holds() {
    let draw = |clips: bool, fills: Paints| one(Kind::Frame, true, |n| (n.clips, n.fills, n.effects) = (clips, fills, inner([0.0, 14.0], 0.0)));
    let filled = draw(true, fill(GREEN));
    near(&filled, 55, 32, SHADE, 1);
    near(&filled, 55, 40, [102, 153, 0, 255], 1);
    // What reaches out of an open frame is part of its form.
    let open = draw(false, fill(GREEN));
    near(&open, 65, 40, SHADE, 1);
    near(&open, 65, 47, [255, 153, 153, 255], 1);
    // Without a fill only what is inside counts.
    let bare = draw(true, Paints::default());
    near(&bare, 55, 40, SHADE, 1);
    near(&bare, 55, 47, [255, 153, 153, 255], 1);
    near(&bare, 30, 25, WHITE, 1);
}

#[test]
fn a_shadow_turns_with_its_layer_whatever_casts_it() {
    let draw = |fills: Paints| {
        let mut b = Board::new();
        let g = b.at(b.page, Kind::Group, [50.0, 20.0, 40.0, 40.0], |n| {
            n.transform = Matrix([0.0, -1.0, 60.0, 1.0, 0.0, 20.0]);
            n.effects = drop([12.0, 0.0], 0.0);
        });
        b.at(g, Kind::Rectangle, [0.0, 0.0, 40.0, 40.0], |n| n.fills = fills);
        b.draw(100, 100)
    };
    let p = draw(fill(RED));
    near(&p, 40, 66, SHADE, 1);
    near(&p, 66, 40, WHITE, 1);
}
