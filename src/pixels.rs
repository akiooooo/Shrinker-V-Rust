use crate::codec;
use codec::{Block, Pixel};

pub fn layout(f: u32, w: usize, h: usize) -> Option<usize> {
    if w == 0 || h == 0 || w > 65535 || h > 65535 {
        return None;
    }
    match f {
        1 | 4 => Some(w.div_ceil(4) * h.div_ceil(4) * 8),
        2 | 3 | 5 => Some(w.div_ceil(4) * h.div_ceil(4) * 16),
        7 => Some(w * h * 4),
        _ => None,
    }
}
fn axis(x: usize, src: usize, dst: usize) -> (usize, usize, f64) {
    let pos = ((x as f64 + 0.5) * (src as f64 / dst as f64) - 0.5).max(0.0);
    let first = pos as usize;
    (first, (first + 1).min(src - 1), pos - first as f64)
}
fn resize_with(
    w: usize,
    h: usize,
    new_w: usize,
    new_h: usize,
    mut sample: impl FnMut(usize, usize) -> Pixel,
) -> Vec<Pixel> {
    let xs: Vec<_> = (0..new_w).map(|x| axis(x, w, new_w)).collect();
    let mut img = Vec::with_capacity(new_w * new_h);
    for y in 0..new_h {
        let (y0, y1, fy) = axis(y, h, new_h);
        for &(x0, x1, fx) in &xs {
            let (a, b, c, d) = (
                sample(x0, y0),
                sample(x1, y0),
                sample(x0, y1),
                sample(x1, y1),
            );
            img.push(std::array::from_fn(|i| {
                let top = a[i] as f64 * (1.0 - fx) + b[i] as f64 * fx;
                let bot = c[i] as f64 * (1.0 - fx) + d[i] as f64 * fx;
                (top * (1.0 - fy) + bot * fy + 0.5) as u8
            }));
        }
    }
    img
}
fn grayscale(mut p: Pixel) -> Pixel {
    let y = (p[0] as f64 * 0.2126 + p[1] as f64 * 0.7152 + p[2] as f64 * 0.0722) as u8;
    p[..3].fill(y);
    p
}
pub fn transform(
    f: u32,
    (sw, sh): (usize, usize),
    (mut w, mut h): (usize, usize),
    gray: bool,
    src: &[u8],
    out: &mut [u8],
) -> Option<u32> {
    if layout(f, sw, sh)? > src.len() || w > sw || h > sh || w * h > 268435456 {
        return None;
    }
    let mut required = 0;
    let (mut a, mut b) = (w, h);
    loop {
        required += layout(f, a, b)?;
        if a <= 4 || b <= 4 {
            break;
        }
        (a, b) = ((a / 2).max(4), (b / 2).max(4));
    }
    if out.len() != required {
        return None;
    }
    let pitch = sw.div_ceil(4);
    let step = if f == 1 || f == 4 { 8 } else { 16 };
    let block_at = |index: usize| codec::decode(f, &src[index * step..][..step]);
    let mut cache = (usize::MAX, [[0; 4]; 16]);
    let read = |x: usize, y: usize| {
        let p = if f == 7 {
            let i = 4 * (y * sw + x);
            src[i..i + 4].try_into().unwrap()
        } else {
            let index = (y / 4) * pitch + x / 4;
            if cache.0 != index {
                cache = (index, block_at(index));
            }
            cache.1[(y % 4) * 4 + x % 4]
        };
        if gray {
            grayscale(p)
        } else {
            p
        }
    };
    let mut img = if sw == w && sh == h {
        if f == 7 {
            src[..4 * w * h]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|v| {
                    let p = *v;
                    if gray {
                        grayscale(p)
                    } else {
                        p
                    }
                })
                .collect()
        } else {
            let mut img = vec![[0; 4]; w * h];
            for by in 0..h.div_ceil(4) {
                for bx in 0..pitch {
                    let block = block_at(by * pitch + bx);
                    for dy in 0..4.min(h - by * 4) {
                        for dx in 0..4.min(w - bx * 4) {
                            let p = block[4 * dy + dx];
                            img[(by * 4 + dy) * w + bx * 4 + dx] =
                                if gray { grayscale(p) } else { p };
                        }
                    }
                }
            }
            img
        }
    } else {
        resize_with(sw, sh, w, h, read)
    };
    let mut offset = 0;
    let mut levels = 0;
    loop {
        if f == 7 {
            for p in &img {
                out[offset..offset + 4].copy_from_slice(p);
                offset += 4;
            }
        } else {
            for by in 0..h.div_ceil(4) {
                for bx in 0..w.div_ceil(4) {
                    let mut block: Block = [[0; 4]; 16];
                    for dy in 0..4 {
                        let i = (by * 4 + dy).min(h - 1) * w + bx * 4;
                        let count = (w - bx * 4).min(4);
                        block[dy * 4..dy * 4 + count].copy_from_slice(&img[i..i + count]);
                        block[dy * 4 + count..dy * 4 + 4].fill(img[i + count - 1]);
                    }
                    codec::encode(f, &block, &mut out[offset..offset + step]);
                    offset += step;
                }
            }
        }
        levels += 1;
        if w <= 4 || h <= 4 {
            break;
        }
        let (nw, nh) = ((w / 2).max(4), (h / 2).max(4));
        img = if w == 2 * nw && h == 2 * nh {
            let mut next = Vec::with_capacity(nw * nh);
            for y in 0..nh {
                for x in 0..nw {
                    let i = (y * 2) * w + x * 2;
                    next.push(std::array::from_fn(|k| {
                        ((img[i][k] as u16
                            + img[i + 1][k] as u16
                            + img[i + w][k] as u16
                            + img[i + w + 1][k] as u16
                            + 2)
                            / 4) as u8
                    }));
                }
            }
            next
        } else {
            resize_with(w, h, nw, nh, |x, y| img[y * w + x])
        };
        (w, h) = (nw, nh);
    }
    Some(levels)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_buffers_are_rejected() {
        assert_eq!(
            transform(3, (4, 4), (4, 4), false, &[0; 15], &mut [0; 16]),
            None
        );
        assert_eq!(
            transform(3, (4, 4), (4, 4), false, &[0; 16], &mut [0; 15]),
            None
        );
        assert_eq!(
            transform(6, (4, 4), (4, 4), false, &[0; 16], &mut [0; 16]),
            None
        );
    }
    #[test]
    fn gray_preserves_alpha_in_single_pixel_rgba() {
        let mut out = [0; 4];
        assert_eq!(
            transform(7, (1, 1), (1, 1), true, &[255, 0, 0, 73], &mut out),
            Some(1)
        );
        assert_eq!(out, [54, 54, 54, 73]);
    }
}

/// Legacy GTA textures describe bytes per image row; DDS block-row pitch is four times larger.
pub fn legacy_layout(f: u32, width: usize, height: usize) -> Option<(usize, usize, usize)> {
    let mut bytes = layout(f, width, height)?;
    if !bytes.is_multiple_of(height) {
        return None;
    }
    let stride = bytes / height;
    if stride == 0 || stride > u16::MAX as usize {
        return None;
    }
    let (mut w, mut h) = (width, height);
    let mut total = 0;
    let mut levels = 0;
    loop {
        if layout(f, w, h)? != bytes {
            return None;
        }
        total += bytes;
        levels += 1;
        if w <= 4 || h <= 4 {
            break;
        }
        (w, h) = ((w / 2).max(4), (h / 2).max(4));
        bytes /= 4;
    }
    Some((stride, levels, total))
}

#[cfg(test)]
mod legacy_tests {
    use super::*;
    #[test]
    fn gta_stride_describes_encoded_bytes() {
        assert_eq!(legacy_layout(3, 4, 4), Some((4, 1, 16)));
        assert_eq!(legacy_layout(1, 4, 4), Some((2, 1, 8)));
        assert_eq!(legacy_layout(3, 16, 16), Some((16, 3, 336)));
        assert_eq!(legacy_layout(7, 16, 16), Some((64, 3, 1344)));
        assert_eq!(legacy_layout(3, 13, 11), None);
    }
}
