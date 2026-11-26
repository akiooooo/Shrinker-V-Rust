const GROUPS: [[usize; 4]; 4] = [[0, 7, 10, 13], [1, 4, 11, 14], [2, 5, 8, 15], [3, 6, 9, 12]];
const LUT_SIZE: usize = 3 * 65536;
fn lookup(table: &[u8], word: &[u8]) -> u8 {
    let high = u16::from_le_bytes([word[2], word[3]]) as usize;
    let index = table[131072 + high] as usize;
    let row = table[65536 + index * 256 + word[1] as usize] as usize;
    table[row * 256 + word[0] as usize]
}
/// Transform complete 16-byte NG blocks. Trailing bytes are stored verbatim.
/// # Safety
/// data must be writable for len bytes. key, tables and (for encryption) luts
/// must point to validated 272-byte, 69632-word and 53477376-byte tables.
#[no_mangle]
pub unsafe extern "C" fn ng_blocks(
    data: *mut u8,
    len: usize,
    key: *const u8,
    tables: *const u32,
    luts: *const u8,
    encrypt: bool,
) {
    let keys = std::slice::from_raw_parts(key, 272);
    let tables = std::slice::from_raw_parts(tables, 17 * 4096);
    let lut = if encrypt {
        std::slice::from_raw_parts(luts, 17 * 16 * LUT_SIZE)
    } else {
        &[]
    };
    for block in std::slice::from_raw_parts_mut(data, len)
        .as_chunks_mut::<16>()
        .0
    {
        let mut state: [u8; 16] = *block;
        for step in 0..17 {
            let r = if encrypt { 16 - step } else { step };
            let key = &keys[r * 16..r * 16 + 16];
            let middle = (2..16).contains(&r);
            if encrypt {
                for (v, k) in state.iter_mut().zip(key) {
                    *v ^= *k;
                }
            }
            let prev = state;
            if encrypt && middle {
                for (i, out) in state.iter_mut().enumerate() {
                    let word = 4 * ((i / 4 + i % 4) % 4);
                    let start = (r * 16 + i) * LUT_SIZE;
                    *out = lookup(&lut[start..start + LUT_SIZE], &prev[word..word + 4]);
                }
            } else {
                for (g, out) in state.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let mut acc = if encrypt {
                        0
                    } else {
                        u32::from_le_bytes(key[g * 4..g * 4 + 4].try_into().unwrap())
                    };
                    for (j, &permuted) in GROUPS[g].iter().enumerate() {
                        let i = if middle { permuted } else { g * 4 + j };
                        acc ^= tables[(r * 16 + i) * 256 + prev[i] as usize];
                    }
                    out.copy_from_slice(&acc.to_le_bytes());
                }
            }
        }
        block.copy_from_slice(&state);
    }
}
