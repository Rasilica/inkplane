use super::Surface;

fn lens() -> Surface {
    Surface {
        width: 48,
        height: 32,
        pad: 4,
        blur: 0,
        refraction: 0,
        highlight: 0,
        light_angle: 225,
        dispersion: 0,
        saturation: 100,
        radius: 7.,
        ellipse: false,
    }
}
#[test]
fn saturation_changes_rgb_without_touching_alpha_or_transparent_pixels() {
    let samples = [
        [255, 0, 0, 255],
        [0, 255, 0, 127],
        [0, 0, 255, 1],
        [120, 100, 80, 172],
        [48, 48, 48, 99],
        [73, 8, 4, 0],
    ];
    for (saturation, expected) in [
        (
            0,
            [
                [54, 54, 54, 255],
                [182, 182, 182, 127],
                [18, 18, 18, 1],
                [103, 103, 103, 172],
                [48, 48, 48, 99],
                [73, 8, 4, 0],
            ],
        ),
        (100, samples),
        (
            200,
            [
                [255, 0, 0, 255],
                [0, 255, 0, 127],
                [0, 0, 255, 1],
                [137, 97, 57, 172],
                [48, 48, 48, 99],
                [73, 8, 4, 0],
            ],
        ),
    ] {
        let mut pixels = samples;
        let surface = Surface {
            saturation,
            width: samples.len(),
            height: 1,
            pad: 0,
            ..lens()
        };
        assert!(surface.filter(pixels.as_flattened_mut()));
        assert_eq!(pixels, expected);
    }
}

fn at(x: usize, y: usize) -> usize {
    (y * 48 + x) * 4
}
#[test]
fn rejects_bad_dimensions_and_unbounded_controls() {
    let mut p = [127; 48 * 32 * 4];
    for s in [
        Surface { width: 0, ..lens() },
        Surface {
            saturation: 201,
            ..lens()
        },
        Surface {
            light_angle: 360,
            ..lens()
        },
        Surface {
            dispersion: 101,
            ..lens()
        },
        Surface {
            height: 1025,
            ..lens()
        },
        Surface { pad: 16, ..lens() },
        Surface {
            blur: 1025,
            ..lens()
        },
        Surface {
            radius: f32::NAN,
            ..lens()
        },
        Surface {
            highlight: 101,
            ..lens()
        },
        Surface {
            refraction: 101,
            ..lens()
        },
    ] {
        assert!(!s.filter(&mut p));
    }
    assert!(!lens().filter(&mut p[1..]));
    assert_eq!(p, [127; 48 * 32 * 4]);
}
#[test]
fn zero_effect_preserves_bytes_and_blur_softens_an_edge() {
    let mut p = vec![255; 48 * 32 * 4];
    for y in 0..32 {
        for x in 0..24 {
            p[at(x, y)..at(x, y) + 3].fill(0);
        }
    }
    let before = p.clone();
    assert!(lens().filter(&mut p));
    assert_eq!(p, before);
    assert!(Surface { blur: 2, ..lens() }.filter(&mut p));
    assert!((1..128).contains(&p[at(23, 16)]));
    assert!((128..255).contains(&p[at(24, 16)]));
    assert_eq!(&p[at(12, 16)..at(12, 16) + 4], &[0, 0, 0, 255]);
}
#[test]
fn refraction_bends_color_only_near_the_rim_and_light_can_be_disabled() {
    for ellipse in [false, true] {
        let pixels: Vec<u8> = (0..48 * 32)
            .flat_map(|i| [(i % 48 * 5) as u8, 90, 120, 255])
            .collect();
        let mut p = pixels.clone();
        assert!(
            Surface {
                ellipse,
                refraction: 90,
                ..lens()
            }
            .filter(&mut p)
        );
        assert!((4..10).any(|x| p[at(x, 16)] != pixels[at(x, 16)]));
        assert_eq!(p[at(24, 16)], pixels[at(24, 16)]);
        assert!(
            p.as_chunks::<4>()
                .0
                .iter()
                .all(|c| c[1..] == [90, 120, 255])
        );
        let mut flat = [90u8, 90, 90, 255].repeat(48 * 32);
        assert!(
            Surface {
                ellipse,
                highlight: 100,
                ..lens()
            }
            .filter(&mut flat)
        );
        assert!((4..9).any(|y| flat[at(24, y)] > 90));
        assert_eq!(flat[at(24, 16)], 90);
        let mut clear = vec![0; 48 * 32 * 4];
        assert!(
            Surface {
                ellipse,
                blur: 2,
                refraction: 80,
                highlight: 0,
                ..lens()
            }
            .filter(&mut clear)
        );
        assert!(clear.iter().all(|&c| c == 0));
    }
}

#[test]
fn strong_refraction_keeps_original_rows_across_ring_wraps() {
    let mut pixels: Vec<_> = (0..135u8)
        .flat_map(|y| (0..128u8).flat_map(move |x| [x, y, x ^ y, 255]))
        .collect();
    assert!(
        Surface {
            width: 128,
            height: 135,
            pad: 0,
            radius: 22.,
            refraction: 100,
            ..lens()
        }
        .filter(&mut pixels)
    );
    // Reference from the full-image sampler, including a backwards read across row 128.
    for (x, y, expected) in [
        (64, 0, [64, 12, 76, 255]),
        (0, 32, [12, 32, 44, 255]),
        (6, 124, [14, 118, 121, 255]),
        (21, 128, [21, 122, 110, 255]),
        (64, 134, [64, 122, 58, 255]),
    ] {
        assert_eq!(pixels[(y * 128 + x) * 4..][..4], expected);
    }
}

#[test]
fn light_direction_is_local_and_clockwise() {
    for ellipse in [false, true] {
        for (i, angle) in [0, 90, 180, 270].into_iter().enumerate() {
            let mut pixels = [0, 0, 0, 255].repeat(48 * 32);
            assert!(
                Surface {
                    ellipse,
                    highlight: 100,
                    light_angle: angle,
                    ..lens()
                }
                .filter(&mut pixels)
            );
            let rim = [at(43, 16), at(24, 27), at(4, 16), at(24, 4)].map(|p| pixels[p]);
            assert!(rim[i] > rim[(i + 2) % 4] + 70, "{angle} {rim:?}");
            assert_eq!(pixels[at(24, 16)], 0);
        }
    }
}

#[test]
fn dispersion_splits_grays_and_preserves_alpha_without_invisible_pigment() {
    let mut gray: Vec<_> = (0..48 * 32)
        .flat_map(|i| [(i % 48 * 5) as u8; 3].into_iter().chain([255]))
        .collect();
    let lens = Surface {
        dispersion: 100,
        refraction: 100,
        ..lens()
    };
    assert!(lens.filter(&mut gray));
    let i = at(4, 16);
    assert!(gray[i] < gray[i + 1] && gray[i + 1] < gray[i + 2]);
    assert_eq!(&gray[at(24, 16)..at(24, 16) + 4], &[120, 120, 120, 255]);
    let pixel = |i: usize| {
        if i.is_multiple_of(3) {
            [250, 0, 0, 0]
        } else {
            [0, 160, 0, (i % 251) as u8]
        }
    };
    let mut a: Vec<_> = (0..48 * 32).flat_map(pixel).collect();
    let mut b = a.clone();
    assert!(lens.filter(&mut a));
    assert!(
        Surface {
            dispersion: 0,
            ..lens
        }
        .filter(&mut b)
    );
    for (before, after) in b.as_chunks::<4>().0.iter().zip(a.as_chunks::<4>().0) {
        assert_eq!(after[3], before[3]);
        if after[3] != 0 {
            assert_eq!(&after[..3], &[0, 160, 0]);
        }
    }
}

#[test]
fn transparent_subpixel_has_no_hidden_color() {
    let row = [255, 32, 16, 1, 0, 0, 0, 0];
    assert_eq!(super::sample(&row, 2, 1, 0.75, 0.), [0; 4]);
    assert_eq!(super::sample(&row, 2, 1, 0.25, 0.), [255, 32, 16, 1]);
}
