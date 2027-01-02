use super::*;
use crate::{node::*, text::Fonts};
use std::io::Cursor;

mod behind;
mod shadows;

struct Board {
    doc: Document,
    page: Id,
    images: Pictures,
    fonts: Vec<&'static [u8]>,
}

#[derive(Default)]
struct Pictures(Vec<(Text, Arc<[u8]>)>);

impl Images for Pictures {
    fn image(&self, hash: &str) -> Option<Arc<[u8]>> {
        self.0.iter().find(|(h, _)| &**h == hash).map(|(_, b)| b.clone())
    }
}

const RED: Rgba = Rgba([1.0, 0.0, 0.0, 1.0]);
const GREEN: Rgba = Rgba([0.0, 1.0, 0.0, 1.0]);
const BLUE: Rgba = Rgba([0.0, 0.0, 1.0, 1.0]);

fn fill(color: Rgba) -> Paints {
    [Paint::solid(color)].into()
}

fn effect(kind: EffectKind, radius: f32) -> Effect {
    Effect { kind, radius, ..Effect::default() }
}

impl Board {
    fn new() -> Self {
        let doc = Document::new();
        let page = doc.pages().next().unwrap().id;
        Self { doc, page, images: Pictures::default(), fonts: Vec::new() }
    }

    fn at(&mut self, parent: Id, kind: Kind, [x, y, w, h]: [f64; 4], edit: impl FnOnce(&mut Node)) -> Id {
        let transform = Matrix([1.0, 0.0, x as f32, 0.0, 1.0, y as f32]);
        let mut node = Node { parent, transform, size: [w as f32, h as f32], ..Node::new(kind, "") };
        edit(&mut node);
        self.doc.insert(node).unwrap()
    }

    fn rect(&mut self, place: [f64; 4], edit: impl FnOnce(&mut Node)) -> Id {
        self.at(self.page, Kind::Rectangle, place, edit)
    }

    fn text(&mut self, [x, y]: [f64; 2], size: f32, content: &str, edit: impl FnOnce(&mut Node)) -> Id {
        self.at(self.page, Kind::Text, [x, y, 200.0, 40.0], |n| {
            let style = Arc::new(Style { size, ..Style::default() });
            let block = TextBlock { characters: content.into(), style, ..TextBlock::default() };
            n.extra_mut().text = Some(Arc::new(block));
            n.fills = fill(Rgba::BLACK);
            edit(n);
        })
    }

    fn picture(&mut self, hash: &str, width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) {
        let image = image::RgbaImage::from_fn(width, height, |x, y| image::Rgba(pixel(x, y)));
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        self.images.0.push((hash.into(), bytes.into_inner().into()));
    }

    fn scene(&self) -> Scene {
        let mut fonts = Fonts::new(false);
        fonts.add(include_bytes!("../../assets/fonts/Inter.ttf").to_vec());
        fonts.add(include_bytes!("../../assets/fonts/NotoSansKR.ttf").to_vec());
        self.fonts.iter().for_each(|font| drop(fonts.add(font.to_vec())));
        Scene::new(&self.doc, fonts)
    }

    fn shoot(&self, view: Affine, width: u16, height: u16, background: Option<Rgba>) -> Pixmap {
        let shot = Shot { view, width, height, background };
        Renderer::default().render(&self.doc, &mut self.scene(), &self.images, &[self.page], shot)
    }

    fn draw(&self, width: u16, height: u16) -> Pixmap {
        self.shoot(Affine::IDENTITY, width, height, Some(Rgba::WHITE))
    }
}

fn at(pixels: &Pixmap, x: u16, y: u16) -> [u8; 4] {
    let p = pixels.sample(x, y);
    [p.r, p.g, p.b, p.a]
}

#[track_caller]
fn near(pixels: &Pixmap, x: u16, y: u16, want: [u8; 4], slack: u8) {
    let got = at(pixels, x, y);
    assert!(got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= slack), "at {x},{y}: {got:?}, wanted {want:?}");
}

/// Largest difference of one channel, and the share of pixels that differ by more than `slack`.
fn difference(a: &Pixmap, b: &Pixmap, slack: u8) -> (u8, f64) {
    let each = |a: &vello_cpu::color::PremulRgba8, b: &vello_cpu::color::PremulRgba8| {
        [a.r.abs_diff(b.r), a.g.abs_diff(b.g), a.b.abs_diff(b.b), a.a.abs_diff(b.a)].into_iter().max().unwrap()
    };
    let all: Vec<u8> = a.data().iter().zip(b.data()).map(|(a, b)| each(a, b)).collect();
    let over = all.iter().filter(|d| **d > slack).count();
    (all.iter().copied().max().unwrap_or(0), over as f64 / all.len().max(1) as f64)
}

#[test]
fn fills_stack_from_bottom_to_top_with_their_own_opacity() {
    let mut b = Board::new();
    b.rect([10.0, 10.0, 20.0, 20.0], |n| {
        n.fills = [Paint::solid(RED), Paint { opacity: 0.5, ..Paint::solid(BLUE) }].into();
    });
    let p = b.draw(40, 40);
    near(&p, 20, 20, [128, 0, 128, 255], 1);
    near(&p, 5, 5, [255; 4], 0);
}

#[test]
fn hidden_and_transparent_layers_are_not_drawn() {
    let mut b = Board::new();
    b.rect([0.0, 0.0, 20.0, 20.0], |n| (n.fills, n.visible) = (fill(RED), false));
    b.rect([0.0, 0.0, 20.0, 20.0], |n| (n.fills, n.opacity) = (fill(RED), 0.0));
    b.rect([0.0, 0.0, 20.0, 20.0], |n| n.fills = [Paint { visible: false, ..Paint::solid(RED) }].into());
    near(&b.draw(20, 20), 10, 10, [255; 4], 0);
}

#[test]
fn group_opacity_applies_to_the_group_as_a_whole() {
    let mut b = Board::new();
    let g = b.at(b.page, Kind::Group, [0.0, 0.0, 30.0, 20.0], |n| n.opacity = 0.5);
    b.at(g, Kind::Rectangle, [0.0, 0.0, 20.0, 20.0], |n| n.fills = fill(RED));
    b.at(g, Kind::Rectangle, [10.0, 0.0, 20.0, 20.0], |n| n.fills = fill(RED));
    let p = b.draw(30, 20);
    near(&p, 5, 10, [255, 128, 128, 255], 1);
    near(&p, 15, 10, [255, 128, 128, 255], 1);
}

#[test]
fn clipped_images_are_not_read_until_visible() {
    struct Source(std::cell::Cell<bool>);
    impl Images for Source {
        fn image(&self, _: &str) -> Option<Arc<[u8]>> {
            self.0.set(true);
            None
        }
    }
    for (x, visible) in [(20.0, false), (9.0, true)] {
        let mut b = Board::new();
        let frame = b.at(b.page, Kind::Frame, [0.0, 0.0, 10.0, 10.0], |n| (n.clips, n.fills) = (true, fill(RED)));
        let photo = Paint { kind: PaintKind::Image, image: Some("photo".into()), ..Paint::default() };
        b.at(frame, Kind::Rectangle, [x, 0.0, 10.0, 10.0], |n| n.fills = [photo].into());
        let source = Source(std::cell::Cell::default());
        let shot = Shot { view: Affine::IDENTITY, width: 40, height: 40, background: None };
        Renderer::default().render(&b.doc, &mut b.scene(), &source, &[b.page], shot);
        assert_eq!(source.0.get(), visible);
    }
}

#[test]
fn frames_clip_and_groups_do_not() {
    for (clips, want) in [(true, [255; 4]), (false, [255, 0, 0, 255])] {
        let mut b = Board::new();
        let f = b.at(b.page, Kind::Frame, [0.0, 0.0, 10.0, 10.0], |n| n.clips = clips);
        b.at(f, Kind::Rectangle, [0.0, 0.0, 30.0, 30.0], |n| n.fills = fill(RED));
        let p = b.draw(40, 40);
        near(&p, 5, 5, [255, 0, 0, 255], 0);
        near(&p, 20, 20, want, 0);
    }
}

#[test]
fn a_linear_gradient_runs_across_the_layer() {
    let mut b = Board::new();
    let stops: Arc<[Stop]> =
        [Stop { at: 0.0, color: RED, var: None }, Stop { at: 1.0, color: BLUE, var: None }].into();
    b.rect([0.0, 0.0, 100.0, 10.0], |n| {
        n.fills = [Paint { kind: PaintKind::Linear, stops: stops.clone(), ..Paint::default() }].into();
    });
    let p = b.draw(100, 10);
    near(&p, 1, 5, [251, 0, 4, 255], 4);
    near(&p, 50, 5, [127, 0, 128, 255], 4);
    near(&p, 98, 5, [4, 0, 251, 255], 4);
}

#[test]
fn radial_angular_and_diamond_gradients_have_their_shapes() {
    let stops: Arc<[Stop]> =
        [Stop { at: 0.0, color: RED, var: None }, Stop { at: 1.0, color: BLUE, var: None }].into();
    let draw = |kind| {
        let mut b = Board::new();
        b.rect([0.0, 0.0, 100.0, 100.0], |n| {
            n.fills = [Paint { kind, stops: stops.clone(), ..Paint::default() }].into();
        });
        b.draw(100, 100)
    };
    let radial = draw(PaintKind::Radial);
    near(&radial, 50, 50, [252, 0, 3, 255], 6);
    near(&radial, 2, 2, [0, 0, 255, 255], 2);
    let diamond = draw(PaintKind::Diamond);
    near(&diamond, 50, 50, [250, 0, 5, 255], 8);
    // Half way along a diagonal a diamond has already ended, a circle has not.
    near(&diamond, 24, 24, [0, 0, 255, 255], 10);
    assert!(at(&radial, 24, 24)[0] > 60);
    let angular = draw(PaintKind::Angular);
    let around: Vec<u8> = [(75, 52), (50, 75), (25, 50), (50, 25)].iter().map(|(x, y)| at(&angular, *x, *y)[2]).collect();
    assert!(around.is_sorted(), "{around:?}");
}

#[test]
fn images_fill_fit_crop_and_tile() {
    let draw = |mode, scale, transform| {
        let mut b = Board::new();
        b.picture("half", 40, 20, |x, _| if x < 20 { [255, 0, 0, 255] } else { [0, 0, 255, 255] });
        b.rect([0.0, 0.0, 40.0, 40.0], |n| {
            let image = Some("half".into());
            n.fills = [Paint { kind: PaintKind::Image, image, mode, scale, transform, ..Paint::default() }].into();
        });
        b.draw(40, 40)
    };
    let fill = draw(ScaleMode::Fill, 1.0, Matrix::IDENTITY);
    near(&fill, 5, 5, [255, 0, 0, 255], 1);
    near(&fill, 35, 35, [0, 0, 255, 255], 1);
    let fit = draw(ScaleMode::Fit, 1.0, Matrix::IDENTITY);
    near(&fit, 5, 5, [255; 4], 0);
    near(&fit, 5, 20, [255, 0, 0, 255], 1);
    let tile = draw(ScaleMode::Tile, 0.5, Matrix::IDENTITY);
    near(&tile, 5, 5, [255, 0, 0, 255], 2);
    near(&tile, 15, 5, [0, 0, 255, 255], 2);
    near(&tile, 25, 25, [255, 0, 0, 255], 2);
    // The left half of the picture over the whole layer.
    let crop = draw(ScaleMode::Stretch, 1.0, Matrix([0.5, 0.0, 0.0, 0.0, 1.0, 0.0]));
    near(&crop, 35, 35, [255, 0, 0, 255], 1);
}

#[test]
fn letters_of_a_face_without_italics_lean_to_the_right() {
    let mut board = Board::new();
    board.text([10.0, 0.0], 80.0, "ㅣ", |n| {
        let text = n.text_mut().unwrap();
        text.style = Arc::new(Style { font: Font { family: "Noto Sans KR".into(), style: "Italic".into() }, ..Style::clone(&text.style) });
    });
    let out = board.draw(120, 120);
    let ink = |y: u16| (0..120).find(|x| at(&out, *x, y)[0] < 128);
    let rows: Vec<u16> = (0..120).filter_map(ink).collect();
    assert!(rows.first().unwrap() > &(rows.last().unwrap() + 8), "{rows:?}");
}

#[test]
fn a_missing_image_does_not_hide_the_rest() {
    let mut b = Board::new();
    b.rect([0.0, 0.0, 20.0, 20.0], |n| {
        let missing = Paint { kind: PaintKind::Image, image: Some("gone".into()), ..Paint::default() };
        n.fills = [Paint::solid(GREEN), missing].into();
    });
    near(&b.draw(20, 20), 10, 10, [0, 255, 0, 255], 0);
}

#[test]
fn borders_sit_inside_centered_or_outside() {
    for (align, inside, outside) in [
        (StrokeAlign::Inside, true, false),
        (StrokeAlign::Center, true, true),
        (StrokeAlign::Outside, false, true),
    ] {
        let mut b = Board::new();
        b.rect([20.0, 20.0, 40.0, 40.0], |n| {
            n.strokes = fill(RED);
            n.stroke = Arc::new(Stroke { weight: 8.0, align, ..Stroke::default() });
        });
        let p = b.draw(80, 80);
        assert_eq!(at(&p, 22, 40)[1] == 0, inside, "{align:?}");
        assert_eq!(at(&p, 18, 40)[1] == 0, outside, "{align:?}");
        near(&p, 40, 40, [255; 4], 0);
    }
}

#[test]
fn a_side_without_a_border_shows_nothing_between_two_pixels() {
    let mut b = Board::new();
    b.rect([10.4, 10.0, 40.3, 30.0], |n| {
        n.fills = Paints::default();
        n.strokes = fill(RED);
        n.stroke = Arc::new(Stroke { sides: Some([0.0, 0.0, 4.0, 0.0]), align: StrokeAlign::Inside, ..Stroke::default() });
    });
    let p = b.draw(60, 60);
    for x in 8..54 {
        near(&p, x, 20, [255; 4], 0);
    }
    near(&p, 30, 37, [255, 0, 0, 255], 0);
}

#[test]
fn dashes_stay_on_the_sides_that_have_a_border() {
    let mut b = Board::new();
    b.rect([10.0, 10.0, 40.0, 30.0], |n| {
        n.fills = Paints::default();
        n.strokes = fill(RED);
        n.stroke = Arc::new(Stroke { sides: Some([0.0, 0.0, 4.0, 0.0]), dash: [4.0, 4.0].into(), align: StrokeAlign::Inside, ..Stroke::default() });
    });
    let p = b.draw(60, 60);
    let red = |x: u16, y: u16| at(&p, x, y)[1] < 128;
    assert!((10..50).any(|x| red(x, 38)) && (10..50).any(|x| !red(x, 38)));
    assert!((10..34).all(|y| (8..54).all(|x| !red(x, y))));
}

#[test]
fn a_mask_limits_the_layers_above_it_only() {
    for kind in [MaskKind::Alpha, MaskKind::Outline, MaskKind::Luminance] {
        let mut b = Board::new();
        b.rect([0.0, 0.0, 10.0, 40.0], |n| n.fills = fill(GREEN));
        b.at(b.page, Kind::Ellipse, [10.0, 10.0, 20.0, 20.0], |n| {
            n.fills = fill(Rgba::WHITE);
            n.mask = Some(kind);
        });
        b.rect([0.0, 0.0, 40.0, 40.0], |n| n.fills = fill(RED));
        let p = b.draw(40, 40);
        near(&p, 20, 20, [255, 0, 0, 255], 1);
        near(&p, 5, 20, [0, 255, 0, 255], 1);
        near(&p, 35, 35, [255; 4], 1);
    }
}

#[test]
fn a_half_transparent_mask_fades() {
    let mut b = Board::new();
    b.rect([0.0, 0.0, 20.0, 20.0], |n| {
        n.fills = [Paint { opacity: 0.5, ..Paint::solid(BLUE) }].into();
        n.mask = Some(MaskKind::Alpha);
    });
    b.rect([0.0, 0.0, 20.0, 20.0], |n| n.fills = fill(RED));
    near(&b.draw(20, 20), 10, 10, [255, 128, 128, 255], 2);
}

#[test]
fn blend_modes_mix_with_what_is_below() {
    for (mode, want) in [
        (Blend::Multiply, [128, 0, 0, 255]),
        (Blend::Screen, [255, 128, 128, 255]),
        (Blend::Difference, [128, 127, 127, 255]),
        (Blend::LinearBurn, [128, 0, 0, 255]),
        (Blend::Darken, [128, 0, 0, 255]),
    ] {
        let mut b = Board::new();
        b.rect([0.0, 0.0, 20.0, 20.0], |n| n.fills = fill(Rgba([0.5, 0.5, 0.5, 1.0])));
        b.rect([0.0, 0.0, 20.0, 20.0], |n| (n.fills, n.blend) = (fill(RED), mode));
        let p = b.draw(20, 20);
        let want = if mode == Blend::Difference { [127, 128, 128, 255] } else { want };
        near(&p, 10, 10, want, 2);
    }
}

/// The numbers are what Figma exports for the same layers.
#[test]
fn soft_light_and_a_clear_linear_burn_mix_like_figma() {
    let color = |rgb: [f32; 3], a: f32| Rgba([rgb[0] / 255.0, rgb[1] / 255.0, rgb[2] / 255.0, a]);
    let (strong, clear) = (color([210.0, 105.0, 30.0], 1.0), color([70.0, 130.0, 180.0], 176.0 / 255.0));
    let (first, second) = (color([221.0, 255.0, 130.0], 1.0), color([130.0, 159.0, 255.0], 1.0));
    for (mode, below, top, want) in [
        (Blend::SoftLight, first, strong, [240, 255, 92, 255]),
        (Blend::SoftLight, second, clear, [115, 160, 255, 255]),
        (Blend::LinearBurn, first, strong, [177, 105, 0, 255]),
        (Blend::LinearBurn, second, clear, [4, 73, 203, 255]),
    ] {
        let mut b = Board::new();
        b.rect([0.0, 0.0, 20.0, 20.0], |n| n.fills = fill(below));
        b.rect([0.0, 0.0, 20.0, 20.0], |n| (n.fills, n.blend) = (fill(top), mode));
        near(&b.draw(20, 20), 10, 10, want, 2);
    }
}

#[test]
fn a_burning_paint_mixes_like_a_burning_layer() {
    let color = |r: f32, g: f32, b: f32| Paint::solid(Rgba([r / 255.0, g / 255.0, b / 255.0, 1.0]));
    let (below, top) = (color(221.0, 255.0, 130.0), Paint { blend: Blend::LinearBurn, ..color(210.0, 105.0, 30.0) });
    let mut b = Board::new();
    b.rect([0.0, 0.0, 20.0, 20.0], |n| n.fills = [below.clone(), top.clone()].into());
    b.rect([20.0, 0.0, 20.0, 20.0], |n| {
        (n.fills, n.strokes) = ([below.clone()].into(), [top.clone()].into());
        n.stroke = Arc::new(Stroke { weight: 5.0, ..Stroke::default() });
    });
    b.rect([40.0, 0.0, 20.0, 20.0], |n| (n.fills, n.opacity) = ([below.clone(), top.clone()].into(), 0.5));
    let drawn = b.draw(60, 20);
    near(&drawn, 10, 10, [177, 105, 0, 255], 2);
    near(&drawn, 22, 10, [177, 105, 0, 255], 2);
    near(&drawn, 30, 10, [221, 255, 130, 255], 2);
    near(&drawn, 50, 10, [216, 180, 128, 255], 2);
}

#[test]
fn a_frame_clips_layers_that_burn() {
    let mut b = Board::new();
    b.rect([0.0, 0.0, 40.0, 40.0], |n| n.fills = fill(Rgba::WHITE));
    let frame = b.at(b.page, Kind::Frame, [10.0, 10.0, 20.0, 20.0], |n| n.clips = true);
    b.at(frame, Kind::Rectangle, [-10.0, -10.0, 40.0, 40.0], |n| (n.fills, n.blend) = (fill(Rgba([0.5, 0.5, 0.5, 1.0])), Blend::LinearBurn));
    let drawn = b.draw(40, 40);
    near(&drawn, 20, 20, [128, 128, 128, 255], 2);
    near(&drawn, 5, 5, [255; 4], 0);
}

#[test]
fn a_drop_shadow_shows_outside_only() {
    let mut b = Board::new();
    b.rect([20.0, 20.0, 20.0, 20.0], |n| {
        n.fills = [Paint { opacity: 0.5, ..Paint::solid(Rgba::WHITE) }].into();
        let shadow = Effect { offset: [10.0, 0.0], color: Rgba::BLACK, ..effect(EffectKind::DropShadow, 0.0) };
        n.effects = [shadow].into();
    });
    let p = b.draw(60, 60);
    near(&p, 45, 30, [0, 0, 0, 255], 2);
    near(&p, 35, 30, [255; 4], 2);
}

#[test]
fn a_shadow_below_an_opaque_box_is_the_same_where_it_shows() {
    let draw = |opaque: bool, scale: f64| {
        let mut b = Board::new();
        b.rect([20.0, 20.0, 60.0 * scale, 50.0], |n| {
            n.corners = [14.0; 4];
            // One step from opaque looks the same but has the whole shadow below it.
            n.fills = fill(Rgba([1.0, 0.0, 0.0, if opaque { 1.0 } else { 0.9999 }]));
            n.effects = [Effect { color: Rgba::BLACK, offset: [3.0, 9.0], behind: true, ..effect(EffectKind::DropShadow, 12.0) }].into();
        });
        b.draw(110, 110)
    };
    for scale in [1.0, 0.5] {
        let (ring, whole) = (draw(true, scale), draw(false, scale));
        for (x, y) in (0..110).flat_map(|y| (0..110).map(move |x| (x, y))) {
            near(&ring, x, y, at(&whole, x, y), 1);
        }
    }
}

#[test]
fn shadows_follow_ellipses_text_and_groups() {
    let mut b = Board::new();
    let shadow = |x| Effect { offset: [x, 0.0], color: BLUE, ..effect(EffectKind::DropShadow, 0.0) };
    b.at(b.page, Kind::Ellipse, [0.0, 0.0, 20.0, 20.0], |n| (n.fills, n.effects) = (fill(RED), [shadow(30.0)].into()));
    let g = b.at(b.page, Kind::Group, [0.0, 40.0, 20.0, 20.0], |n| n.effects = [shadow(30.0)].into());
    b.at(g, Kind::Rectangle, [0.0, 0.0, 20.0, 20.0], |n| n.fills = fill(RED));
    let p = b.draw(80, 80);
    near(&p, 40, 10, [0, 0, 255, 255], 2);
    near(&p, 31, 1, [255; 4], 2);
    near(&p, 40, 50, [0, 0, 255, 255], 2);
    near(&p, 10, 50, [255, 0, 0, 255], 0);
}

#[test]
fn an_inner_shadow_stays_inside() {
    for kind in [Kind::Rectangle, Kind::Ellipse] {
        let mut b = Board::new();
        b.at(b.page, kind, [10.0, 10.0, 60.0, 60.0], |n| {
            n.fills = fill(Rgba::WHITE);
            n.effects = [Effect { offset: [12.0, 0.0], color: Rgba::BLACK, ..effect(EffectKind::InnerShadow, 2.0) }].into();
        });
        let p = b.draw(80, 80);
        assert!(at(&p, 15, 40)[0] < 10, "{kind:?} {:?}", at(&p, 15, 40));
        near(&p, 40, 40, [255; 4], 2);
        near(&p, 5, 40, [255; 4], 1);
    }
}

#[test]
fn a_layer_blur_softens_edges() {
    let mut b = Board::new();
    b.rect([20.0, 20.0, 40.0, 40.0], |n| (n.fills, n.effects) = (fill(Rgba::BLACK), [effect(EffectKind::LayerBlur, 10.0)].into()));
    let p = b.draw(80, 80);
    near(&p, 20, 40, [116, 116, 116, 255], 4);
    assert!(at(&p, 14, 40)[0] > 200 && at(&p, 14, 40)[0] < 255);
    near(&p, 40, 40, [0, 0, 0, 255], 2);
}

/// Black and white bars with a layer over them.
fn over_bars(kind: Kind, effects: Vec<Effect>, opacity: f32) -> Pixmap {
    let mut b = Board::new();
    for i in 0..10 {
        b.rect([f64::from(i) * 10.0, 0.0, 5.0, 100.0], |n| n.fills = fill(Rgba::BLACK));
    }
    b.at(b.page, kind, [20.0, 20.0, 60.0, 60.0], |n| {
        n.fills = [Paint { opacity: 0.01, ..Paint::solid(Rgba::WHITE) }].into();
        n.corners = [16.0; 4];
        n.effects = effects.into();
        n.opacity = opacity;
    });
    b.draw(100, 100)
}

#[test]
fn a_background_blur_blurs_only_behind_the_layer() {
    let p = over_bars(Kind::Rectangle, vec![effect(EffectKind::BackgroundBlur, 20.0)], 1.0);
    near(&p, 42, 50, [128, 128, 128, 255], 8);
    near(&p, 47, 50, [128, 128, 128, 255], 8);
    near(&p, 2, 50, [0, 0, 0, 255], 0);
    near(&p, 7, 50, [255; 4], 0);
    // Outside the rounded corner nothing is blurred.
    near(&p, 22, 21, [0, 0, 0, 255], 0);
}

#[test]
fn a_background_blur_leaves_clear_backgrounds_as_clear_as_they_were() {
    for kind in [EffectKind::BackgroundBlur, EffectKind::Glass] {
        let mut b = Board::new();
        b.rect([0.0, 0.0, 100.0, 100.0], |n| n.fills = [Paint { opacity: 0.5, ..Paint::solid(RED) }].into());
        b.rect([20.0, 20.0, 60.0, 60.0], |n| n.effects = [effect(kind, 10.0)].into());
        let p = b.shoot(Affine::IDENTITY, 100, 100, None);
        near(&p, 50, 50, at(&p, 5, 50), 1);
    }
}

#[test]
fn glass_bends_near_its_edge_and_not_in_the_middle() {
    let glass = Glass { refraction: 1.0, depth: 14.0, dispersion: 0.0, light: 0.0, splay: 0.0, ..Glass::default() };
    let flat = over_bars(Kind::Rectangle, vec![], 1.0);
    let p = over_bars(Kind::Rectangle, vec![Effect { glass: Some(glass), ..effect(EffectKind::Glass, 0.0) }], 1.0);
    let row = |p: &Pixmap, y, from: u16, to: u16| (from..to).map(|x| at(p, x, y)[0]).collect::<Vec<_>>();
    assert_eq!(row(&p, 50, 0, 19), row(&flat, 50, 0, 19));
    assert_ne!(row(&p, 50, 21, 32), row(&flat, 50, 21, 32), "the edge refracts");
    let middle: u32 = row(&p, 50, 45, 55).iter().zip(row(&flat, 50, 45, 55)).map(|(a, b)| u32::from(a.abs_diff(b))).sum();
    assert!(middle < 60, "the flat middle does not: {middle}");
}

#[test]
fn glass_has_a_bright_rim_and_splits_colors() {
    let glass = Glass { refraction: 1.0, depth: 14.0, dispersion: 1.0, light: 1.0, ..Glass::default() };
    let p = over_bars(Kind::Rectangle, vec![Effect { glass: Some(glass), ..effect(EffectKind::Glass, 0.0) }], 1.0);
    let colorful = p.data().iter().filter(|c| c.r.abs_diff(c.b) > 24).count();
    assert!(colorful > 50, "{colorful}");
}

/// Coverage at distances from the edge, read from Figma for a blur and a shadow of 40.
#[test]
fn blurs_are_as_wide_as_in_figma() {
    let edge = |kind: EffectKind, corners: [f32; 4]| {
        let mut b = Board::new();
        b.rect([0.0, 0.0, 300.0, 300.0], |n| n.fills = fill(Rgba([0.0, 0.0, 0.0, 1.0])));
        b.rect([80.0, 80.0, 140.0, 140.0], |n| {
            n.fills = fill(Rgba([1.0; 4]));
            n.corners = corners;
            n.effects = [Effect { color: Rgba([1.0; 4]), offset: [0.0; 2], ..effect(kind, 40.0) }].into();
        });
        let p = b.draw(300, 300);
        [5, 10, 20, 30].map(|d| i32::from(at(&p, 219 + d, 150)[0]))
    };
    // A corner that is not round takes another path through the renderer.
    for (kind, corners) in [(EffectKind::LayerBlur, [0.0; 4]), (EffectKind::DropShadow, [0.0; 4]), (EffectKind::DropShadow, [0.0, 9.0, 0.0, 0.0])] {
        let seen = edge(kind, corners);
        assert!(seen.iter().zip([99, 73, 32, 9]).all(|(a, b)| (a - b).abs() <= 5), "{kind:?} {corners:?}: {seen:?}");
    }
}

#[test]
fn a_lens_magnifies_and_drains_what_is_behind() {
    let seen = |lens: Lens| {
        let mut b = Board::new();
        b.rect([0.0, 0.0, 100.0, 100.0], |n| n.fills = fill(BLUE));
        b.rect([45.0, 0.0, 10.0, 100.0], |n| n.fills = fill(RED));
        b.rect([20.0, 20.0, 60.0, 60.0], |n| {
            n.fills = [].into();
            n.effects = [effect(EffectKind::BackgroundBlur, 0.0)].into();
            n.extra_mut().lens = lens;
        });
        b.draw(100, 100)
    };
    let red = |p: &Pixmap, y: usize| (0..100).filter(|x| p.data()[y * 100 + x].r > 200).count();
    let p = seen(Lens { magnification: 2.0, saturation: 1.0 });
    assert_eq!((red(&p, 50), red(&p, 5)), (20, 10));
    let p = seen(Lens { magnification: 1.0, saturation: 0.0 });
    let c = p.data()[50 * 100 + 50];
    assert!(c.r == c.g && c.g == c.b, "{c:?}");
    assert_eq!(red(&p, 5), 10);
}

#[test]
fn text_is_drawn_in_every_script() {
    for content in ["Inkplane", "잉크플레인", "漢字かな"] {
        let mut b = Board::new();
        b.text([0.0, 0.0], 24.0, content, |_| {});
        let p = b.draw(200, 40);
        let dark = p.data().iter().filter(|c| c.r < 100).count();
        assert!(dark > 200, "{content}: {dark}");
    }
}

#[test]
fn emoji_keep_their_colors_and_simplified_letters_take_the_fill() {
    let mut b = Board::new();
    for font in [&include_bytes!("../../assets/fonts/NotoSansSC-spare.ttf")[..], include_bytes!("../../assets/fonts/NotoColorEmoji.ttf")] {
        b.fonts.push(font);
    }
    b.text([0.0, 0.0], 30.0, "🙂", |n| n.fills = fill(BLUE));
    b.text([0.0, 50.0], 30.0, "这们", |n| n.fills = fill(BLUE));
    let p = b.draw(80, 100);
    let count = |rows: std::ops::Range<usize>, f: fn(&vello_cpu::color::PremulRgba8) -> bool| {
        p.data()[rows.start * 80..rows.end * 80].iter().filter(|c| f(c)).count()
    };
    assert!(count(0..50, |c| c.r > 200 && c.g > 150 && c.b < 120) > 200, "a yellow face");
    assert_eq!(count(0..50, |c| c.b > 200 && c.r < 60), 0);
    assert!(count(50..100, |c| c.b > 200 && c.r < 60) > 150, "blue letters");
}

#[test]
fn crossing_strokes_of_a_letter_stay_filled_after_a_border() {
    let letters = |bordered: bool| {
        let mut b = Board::new();
        b.rect([150.0, 10.0, 40.0, 40.0], |n| n.strokes = if bordered { fill(RED) } else { Paints::default() });
        b.text([10.0, 10.0], 40.0, "After", |_| {});
        crop_at(&b.draw(200, 80), 0, 0, 140, 80)
    };
    assert_eq!(difference(&letters(false), &letters(true), 0), (0, 0.0));
}

#[test]
fn a_part_of_a_text_can_have_its_own_color() {
    let mut b = Board::new();
    b.text([0.0, 0.0], 30.0, "IIII", |n| {
        let mut block = TextBlock::clone(n.text().unwrap());
        let style = Arc::new(Style { fills: Some(fill(RED)), ..Style::clone(&block.style) });
        block.runs = [Run { start: 2, style }].into();
        n.extra_mut().text = Some(Arc::new(block));
    });
    let p = b.draw(60, 40);
    let red = p.data().iter().filter(|c| c.r > 200 && c.g < 60).count();
    let black = p.data().iter().filter(|c| c.r < 60).count();
    assert!(red > 50 && black > 50, "{red} {black}");
}

#[test]
fn stroked_and_shadowed_text_draws() {
    let mut b = Board::new();
    b.text([10.0, 0.0], 40.0, "O", |n| {
        n.fills = [].into();
        n.strokes = fill(RED);
        n.stroke = Arc::new(Stroke { weight: 2.0, ..Stroke::default() });
        n.effects = [Effect { offset: [60.0, 0.0], color: BLUE, ..effect(EffectKind::DropShadow, 0.0) }].into();
    });
    let p = b.draw(140, 60);
    assert!(p.data().iter().filter(|c| c.r > 200 && c.g < 80).count() > 40);
}

/// A page with most of what the renderer can do.
fn sampler() -> Board {
    let mut b = Board::new();
    b.picture("photo", 64, 64, |x, y| [(x * 4) as u8, (y * 4) as u8, ((x ^ y) * 4) as u8, 255]);
    let photo = Paint { kind: PaintKind::Image, image: Some("photo".into()), ..Paint::default() };
    let stops: Arc<[Stop]> = [
        Stop { at: 0.0, color: Rgba([1.0, 0.45, 0.2, 1.0]), var: None },
        Stop { at: 1.0, color: Rgba([0.35, 0.2, 0.95, 1.0]), var: None },
    ]
    .into();
    let gradient = |kind| Paint { kind, stops: stops.clone(), ..Paint::default() };
    let card = b.at(b.page, Kind::Frame, [16.0, 16.0, 368.0, 268.0], |n| {
        n.fills = [gradient(PaintKind::Linear)].into();
        n.corners = [28.0; 4];
        n.smoothing = 0.6;
        n.clips = true;
        n.effects = [Effect { offset: [0.0, 6.0], color: Rgba([0.0, 0.0, 0.0, 0.35]), ..effect(EffectKind::DropShadow, 14.0) }].into();
    });
    b.at(card, Kind::Ellipse, [-40.0, 120.0, 220.0, 220.0], |n| n.fills = [gradient(PaintKind::Radial)].into());
    b.at(card, Kind::Rectangle, [210.0, 20.0, 130.0, 100.0], |n| {
        n.fills = [photo.clone()].into();
        n.corners = [4.0, 30.0, 4.0, 30.0];
        n.strokes = fill(Rgba::WHITE);
        n.stroke = Arc::new(Stroke { weight: 3.0, align: StrokeAlign::Outside, dash: [8.0, 4.0].into(), ..Stroke::default() });
    });
    b.at(card, Kind::Star, [30.0, 30.0, 80.0, 80.0], |n| {
        n.shape = Shape::Star(5, 0.45);
        n.fills = [gradient(PaintKind::Angular)].into();
        n.effects = [Effect { offset: [2.0, 3.0], color: Rgba([0.0, 0.0, 0.0, 0.6]), ..effect(EffectKind::InnerShadow, 5.0) }].into();
    });
    b.at(card, Kind::Rectangle, [70.0, 80.0, 220.0, 110.0], |n| {
        n.fills = [Paint { opacity: 0.12, ..Paint::solid(Rgba::WHITE) }].into();
        n.corners = [30.0; 4];
        n.effects = [Effect { glass: Some(Glass::default()), ..effect(EffectKind::Glass, 6.0) }].into();
    });
    let title = b.text([100.0, 120.0], 26.0, "잉크플레인 Glass", |n| n.fills = fill(Rgba::WHITE));
    b.doc.update(title, |n| n.size = [240.0, 40.0]).unwrap();
    b.at(card, Kind::Rectangle, [200.0, 200.0, 150.0, 50.0], |n| {
        n.fills = fill(Rgba([0.1, 0.8, 0.6, 1.0]));
        n.blend = Blend::Multiply;
        n.corners = [25.0; 4];
    });
    b
}

/// Set `INKPLANE_UPDATE_GOLDEN=1` to accept a new look after checking it by eye.
#[test]
fn the_sampler_matches_its_approved_picture() {
    let got = sampler().draw(400, 300);
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/sampler.png");
    if std::env::var_os("INKPLANE_UPDATE_GOLDEN").is_some() {
        std::fs::write(path, got.clone().into_png().unwrap()).unwrap();
    }
    let want = Pixmap::from_png(Cursor::new(std::fs::read(path).unwrap())).unwrap();
    let (worst, share) = difference(&got, &want, 3);
    assert!(share < 0.002, "{:.3}% of pixels changed, by up to {worst}", share * 100.0);
}

/// The editor draws in tiles, so each has to match the same part of a whole picture.
#[test]
fn tiles_match_the_whole_picture() {
    let b = sampler();
    let whole = b.draw(400, 300);
    let (mut worst, mut over) = (0, 0.0);
    for (x, y) in [(0, 0), (200, 0), (0, 150), (200, 150)] {
        let part = b.shoot(Affine::translate((-f64::from(x), -f64::from(y))), 200, 150, Some(Rgba::WHITE));
        let same = crop_at(&whole, x, y, 200, 150);
        let (most, share) = difference(&part, &same, 4);
        worst = worst.max(most);
        over = f64::max(over, share);
    }
    assert!(over < 0.002, "{:.3}% of a tile differs, by up to {worst}", over * 100.0);
}

#[test]
fn only_pictures_near_glass_reach_beyond_their_edge() {
    let mut b = Board::new();
    b.rect([0.0, 0.0, 50.0, 50.0], |n| n.effects = [effect(EffectKind::BackgroundBlur, 20.0)].into());
    b.rect([500.0, 0.0, 50.0, 50.0], |n| n.fills = fill(RED));
    let reach = |x: f64| {
        let shot = Shot { view: Affine::scale(2.0) * Affine::translate((-x, 0.0)), width: 100, height: 100, background: None };
        margin(&b.doc, &mut b.scene(), &[b.page], shot)
    };
    assert_eq!((reach(0.0), reach(49.0), reach(500.0)), (60.0, 60.0, 0.0));
}

fn crop_at(from: &Pixmap, x: u16, y: u16, width: u16, height: u16) -> Pixmap {
    let mut out = Pixmap::new(width, height);
    for row in 0..height {
        for column in 0..width {
            out.set_pixel(column, row, from.sample(x + column, y + row));
        }
    }
    out
}

#[test]
fn a_transparent_picture_keeps_its_alpha() {
    let mut b = Board::new();
    b.rect([0.0, 0.0, 10.0, 10.0], |n| n.fills = fill(RED));
    let p = b.shoot(Affine::IDENTITY, 20, 20, None);
    near(&p, 5, 5, [255, 0, 0, 255], 0);
    near(&p, 15, 15, [0; 4], 0);
}

#[test]
fn a_clip_cuts_the_finished_shadow_and_not_what_casts_it() {
    let shadow = Effect { color: Rgba::BLACK, offset: [0.0, 0.0], ..effect(EffectKind::DropShadow, 12.0) };
    let draw = |clips: bool, kind: Kind| {
        let mut b = Board::new();
        let f = b.at(b.page, Kind::Frame, [20.0, 20.0, 40.0, 40.0], |n| n.clips = clips);
        b.at(f, kind, [30.0, 5.0, 30.0, 30.0], |n| {
            n.fills = fill(RED);
            n.effects = [shadow.clone()].into();
        });
        b.at(f, kind, [-10.0, 5.0, 15.0, 30.0], |n| {
            n.fills = fill(BLUE);
            n.effects = [effect(EffectKind::LayerBlur, 8.0)].into();
        });
        b.draw(100, 80)
    };
    for kind in [Kind::Rectangle, Kind::Ellipse] {
        let (cut, whole) = (draw(true, kind), draw(false, kind));
        for y in 0..80 {
            for x in 0..100 {
                let inside = (20..60).contains(&x) && (20..60).contains(&y);
                near(&cut, x, y, if inside { at(&whole, x, y) } else { [255; 4] }, 2);
            }
        }
    }
}

#[test]
fn the_shadow_of_a_transparent_fill_is_left_out_below_it() {
    let shadow = Effect { color: Rgba::BLACK, offset: [0.0, 6.0], ..effect(EffectKind::DropShadow, 8.0) };
    let mut b = Board::new();
    b.at(b.page, Kind::Ellipse, [20.0, 20.0, 40.0, 40.0], |n| {
        n.fills = fill(Rgba([1.0, 0.0, 0.0, 0.5]));
        n.effects = [shadow].into();
    });
    let p = b.draw(80, 80);
    near(&p, 40, 40, [255, 128, 128, 255], 1);
    near(&p, 40, 56, [255, 128, 128, 255], 1);
    assert!(at(&p, 40, 61)[0] < 120, "{:?}", at(&p, 40, 61));
}

#[test]
fn what_comes_after_the_shadow_of_a_transparent_fill_is_drawn() {
    let mut b = Board::new();
    b.rect([10.0, 10.0, 40.0, 40.0], |n| {
        n.fills = fill(Rgba([1.0, 1.0, 1.0, 0.4]));
        n.corners = [8.0; 4];
        n.effects = [Effect { color: Rgba::BLACK, offset: [2.0, 4.0], ..effect(EffectKind::DropShadow, 8.0) }].into();
    });
    b.rect([20.0, 20.0, 20.0, 20.0], |n| n.fills = fill(RED));
    b.rect([150.0, 150.0, 40.0, 40.0], |n| n.fills = fill(BLUE));
    let out = b.draw(200, 200);
    assert_eq!((at(&out, 30, 30), at(&out, 170, 170)), ([255, 0, 0, 255], [0, 0, 255, 255]));
}
