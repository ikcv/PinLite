// BGRA rows are top-to-bottom. Reject ambiguous or low-information joins.
fn offset(a: &[u8], b: &[u8], w: usize, h: usize) -> i32 {
    if a == b {
        return 0;
    }
    let stride = w * 4;
    let fixed = |y: usize| {
        let band = y * stride + w / 16 * 4..(y + 1) * stride - w / 16 * 4;
        a[band.clone()] == b[band]
    };
    // Bound the trim: identical white margins can also be part of the document.
    let top = (0..h / 4).take_while(|&y| fixed(y)).count();
    let bottom = (0..h / 4).take_while(|&y| fixed(h - 1 - y)).count();
    let body = top * stride..(h - bottom) * stride;
    let (a, b, h) = (&a[body.clone()], &b[body], h - top - bottom);
    let step = (w / 64).max(1);
    let mut scores = Vec::new();
    for d in 0..=h * 3 / 4 {
        let mut error = 0u64;
        let mut n = 0;
        let range = h - d;
        for y in (range / 16..range - range / 16).step_by((range / 56).max(1)) {
            for x in (w / 20..w - w / 20).step_by(step) {
                let i = (y * w + x) * 4;
                for ch in 0..3 {
                    error += a[i + d * w * 4 + ch].abs_diff(b[i + ch]) as u64;
                }
                n += 3;
            }
        }
        scores.push(error as f64 / n as f64);
    }
    if scores[0] == 0. && a == b {
        return 0;
    }
    let low = scores.iter().copied().fold(f64::INFINITY, f64::min);
    let mut checked = 0;
    for (d, v) in scores.iter_mut().enumerate() {
        if *v > low * 1.4 + 0.5 {
            continue;
        }
        checked += 1;
        if checked > 24 {
            return -1;
        }
        let mut error = 0u64;
        let mut n = 0;
        for y in 0..h - d {
            for x in (w / 24..w - w / 24).step_by((w / 96).max(1)) {
                let i = (y * w + x) * 4;
                for ch in 0..3 {
                    error += a[i + d * w * 4 + ch].abs_diff(b[i + ch]) as u64;
                }
                n += 3;
            }
        }
        *v = error as f64 / n as f64;
    }
    let (d, &best) = scores
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(b.1))
        .unwrap();
    if scores[0] < 0.12 || (d == 0 && best < 1.) {
        return 0;
    }
    if best > 4.
        || scores
            .iter()
            .enumerate()
            .any(|(i, &v)| i.abs_diff(d) > 2 && v < best * 1.4 + 0.35)
    {
        return -1;
    }
    d as i32
}
#[no_mangle]
unsafe extern "C" fn scroll_offset(a: *const u8, b: *const u8, w: usize, h: usize) -> i32 {
    if a.is_null() || b.is_null() || !(32..=16384).contains(&w) || !(32..=16384).contains(&h) {
        return -1;
    }
    offset(
        std::slice::from_raw_parts(a, w * h * 4),
        std::slice::from_raw_parts(b, w * h * 4),
        w,
        h,
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlap() {
        let page: Vec<u8> = (0u32..400 * 128 * 4)
            .map(|x| {
                ((x.wrapping_mul(1664525) ^ x.wrapping_mul(11939).rotate_left(11)) >> 19) as u8
            })
            .collect();
        let frame = |y: usize| &page[y * 512..(y + 160) * 512];
        for d in [0, 1, 35, 89, 120] {
            assert_eq!(offset(frame(0), frame(d), 128, 160), d as i32);
        }
        assert_eq!(offset(frame(0), frame(181), 128, 160), -1);
    }
}

#[test]
fn sticky_header_and_footer() {
    let frame = |scroll: usize| {
        let mut bytes = Vec::new();
        for y in 0..240 {
            let line = if y < 34 || y >= 215 {
                y + 1000
            } else {
                y + scroll
            };
            for x in 0..128 {
                let v = ((line * 31337 + x * 109) ^ (line * x * 73)) as u8;
                bytes.extend([v, v, v, 255]);
            }
        }
        bytes
    };
    assert_eq!(offset(&frame(0), &frame(63), 128, 240), 63);
    assert_eq!(offset(&frame(63), &frame(0), 128, 240), -1);
    assert_eq!(offset(&frame(63), &frame(63), 128, 240), 0);
}
