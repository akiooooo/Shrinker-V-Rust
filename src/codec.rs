//! BC1–BC5: little-endian endpoints and packed selectors.
pub type Pixel = [u8; 4];
pub type Block = [Pixel; 16];

fn unpack(c: u16) -> Pixel {
    let (r, g, b) = ((c >> 11) as u8, ((c >> 5) & 63) as u8, (c & 31) as u8);
    [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2, 255]
}
fn pack(c: Pixel) -> u16 {
    ((c[0] as u16 >> 3) << 11) | ((c[1] as u16 >> 2) << 5) | (c[2] as u16 >> 3)
}
fn mix(a: u8, b: u8, wa: u16, wb: u16) -> u8 {
    ((a as u16 * wa + b as u16 * wb) / (wa + wb)) as u8
}
fn colors(a: Pixel, b: Pixel, four: bool) -> [Pixel; 4] {
    let mut c = [a, b, [0, 0, 0, 255], [0; 4]];
    if four {
        c[3][3] = 255;
    }
    for k in 0..3 {
        c[2][k] = mix(a[k], b[k], if four { 2 } else { 1 }, 1);
        if four {
            c[3][k] = mix(a[k], b[k], 1, 2);
        }
    }
    c
}
fn ramp(a: u8, b: u8) -> [u8; 8] {
    let mut r = [a, b, 0, 0, 0, 0, 0, 255];
    let end = if a > b { 8 } else { 6 };
    for (i, value) in r.iter_mut().enumerate().take(end).skip(2) {
        *value = mix(a, b, (end - i) as u16, (i - 1) as u16);
    }
    r
}
fn decode_channel(bytes: &[u8], out: &mut Block, ch: usize) {
    let r = ramp(bytes[0], bytes[1]);
    let bits = u64::from_le_bytes(bytes[..8].try_into().unwrap()) >> 16;
    for (i, p) in out.iter_mut().enumerate() {
        p[ch] = r[((bits >> (3 * i)) & 7) as usize];
    }
}
pub fn decode(fmt: u32, data: &[u8]) -> Block {
    let mut out = [[0, 0, 128, 255]; 16];
    if fmt == 4 || fmt == 5 {
        decode_channel(data, &mut out, 0);
        if fmt == 5 {
            decode_channel(&data[8..], &mut out, 1);
        } else {
            for p in &mut out {
                p[1] = p[0];
                p[2] = p[0];
            }
        }
    } else {
        let b = if fmt == 1 { data } else { &data[8..] };
        let a = u16::from_le_bytes([b[0], b[1]]);
        let z = u16::from_le_bytes([b[2], b[3]]);
        let cs = colors(unpack(a), unpack(z), a > z);
        let bits = u32::from_le_bytes(b[4..8].try_into().unwrap());
        for (i, p) in out.iter_mut().enumerate() {
            *p = cs[((bits >> (2 * i)) & 3) as usize];
        }
        if fmt == 2 {
            for (i, p) in out.iter_mut().enumerate() {
                p[3] = ((data[i / 2] >> (4 * (i % 2))) & 15) * 17;
            }
        }
        if fmt == 3 {
            decode_channel(data, &mut out, 3);
        }
    }
    out
}
fn encode_colors(block: &Block, out: &mut [u8]) {
    let mut low = [255; 4];
    let mut high = [0; 4];
    for p in block {
        for k in 0..3 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    }
    out[..2].copy_from_slice(&pack(high).to_le_bytes());
    out[2..4].copy_from_slice(&pack(low).to_le_bytes());
    if high == low {
        out[4..8].fill(0);
        return;
    }
    let palette = colors(high, low, true);
    let mut bits = 0u32;
    for (i, p) in block.iter().enumerate() {
        let mut index = 0;
        let mut best = u32::MAX;
        for (k, c) in palette.iter().enumerate() {
            let d = (0..3)
                .map(|j| (p[j] as i32 - c[j] as i32).pow(2) as u32)
                .sum();
            if d < best {
                best = d;
                index = k;
            }
        }
        bits |= (index as u32) << (2 * i);
    }
    out[4..8].copy_from_slice(&bits.to_le_bytes());
}
fn encode_channel(block: &Block, ch: usize, out: &mut [u8]) {
    let mut low = 255;
    let mut high = 0;
    for p in block {
        low = low.min(p[ch]);
        high = high.max(p[ch]);
    }
    let palette = ramp(high, low);
    let mut bits = (high as u64) | ((low as u64) << 8);
    if high != low {
        for (i, p) in block.iter().enumerate() {
            let mut best = 256;
            let mut index = 0;
            for (k, &v) in palette.iter().enumerate() {
                let d = v.abs_diff(p[ch]) as usize;
                if d < best {
                    best = d;
                    index = k;
                }
            }
            bits |= (index as u64) << (16 + 3 * i);
        }
    }
    out.copy_from_slice(&bits.to_le_bytes());
}
pub fn encode(fmt: u32, block: &Block, out: &mut [u8]) {
    match fmt {
        1 => encode_colors(block, out),
        2 => {
            for i in 0..8 {
                out[i] = (block[2 * i][3] >> 4) | (block[2 * i + 1][3] & 240);
            }
            encode_colors(block, &mut out[8..]);
        }
        3 => {
            encode_channel(block, 3, &mut out[..8]);
            encode_colors(block, &mut out[8..]);
        }
        4 => encode_channel(block, 0, out),
        5 => {
            encode_channel(block, 0, &mut out[..8]);
            encode_channel(block, 1, &mut out[8..]);
        }
        _ => unreachable!(),
    }
}
