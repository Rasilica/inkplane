// Sliding sums keep the work per pixel independent of the blur radius.
pub fn filter(data: &mut [u8], w: usize, h: usize, r: usize) -> bool {
    if !(1..=1024).contains(&w)
        || !(1..=1024).contains(&h)
        || !(1..=1024).contains(&r)
        || data.len() != 4 * w * h
    {
        return false;
    }
    let mut line = vec![[0u32; 4]; w.max(h)];
    for _ in 0..2 {
        for (rows, len, step, start) in [(h, w, 4, w * 4), (w, h, w * 4, 4)] {
            for i in 0..rows {
                let at = |j: usize| i * start + j * step;
                for (j, p) in line[..len].iter_mut().enumerate() {
                    let k = at(j);
                    let a = data[k + 3] as u32;
                    *p = [
                        data[k] as u32 * a,
                        data[k + 1] as u32 * a,
                        data[k + 2] as u32 * a,
                        a,
                    ];
                }
                let mut sum = [0u32; 4];
                for j in 0..len + r {
                    if j < len {
                        for (v, c) in sum.iter_mut().zip(line[j]) {
                            *v += c
                        }
                    }
                    if j > 2 * r {
                        for (v, c) in sum.iter_mut().zip(line[j - 2 * r - 1]) {
                            *v -= c
                        }
                    }
                    if j < r {
                        continue;
                    }
                    let k = at(j - r);
                    for c in 0..3 {
                        data[k + c] = (sum[c] / sum[3].max(1)) as u8
                    }
                    data[k + 3] = ((sum[3] + r as u32) / (2 * r + 1) as u32) as u8;
                }
            }
        }
    }
    true
}

#[test]
fn spreads_alpha_without_darkening() {
    let mut pixels = [0; 100];
    pixels[48..52].copy_from_slice(&[255, 0, 0, 255]);
    assert!(!filter(&mut pixels, 5, 6, 1));
    assert!(filter(&mut pixels, 5, 5, 1));
    assert_eq!(pixels[44], 255);
    assert!(pixels[47] > 0 && pixels[47] < pixels[51]);
    assert_eq!(pixels[47], pixels[55]);
}
