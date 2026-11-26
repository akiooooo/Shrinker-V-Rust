use flate2::{Compress, Compression, FlushCompress, Status};

/// Encode a raw DEFLATE stream into a caller-owned buffer.
/// # Safety
/// The two buffers must be valid, disjoint and live for this call.
#[no_mangle]
pub unsafe extern "C" fn deflate_payload(
    input: *const u8,
    length: usize,
    output: *mut u8,
    capacity: usize,
) -> i32 {
    if input.is_null() || output.is_null() || capacity > i32::MAX as usize {
        return -1;
    }
    std::panic::catch_unwind(|| {
        let src = std::slice::from_raw_parts(input, length);
        let dst = std::slice::from_raw_parts_mut(output, capacity);
        let mut encoder = Compress::new(Compression::fast(), false);
        let status = encoder.compress(src, dst, FlushCompress::Finish).ok()?;
        let chunks = length.div_ceil(65535).max(1);
        let stored = length.checked_add(5 * chunks)?;
        if status == Status::StreamEnd
            && encoder.total_in() == length as u64
            && encoder.total_out() <= stored as u64
        {
            return Some(encoder.total_out() as i32);
        }
        // Raw DEFLATE stored blocks give incompressible textures a strict size bound.
        if stored > capacity || length == 0 {
            return None;
        }
        let mut offset = 0;
        for (i, part) in src.chunks(65535).enumerate() {
            let count = part.len() as u16;
            dst[offset] = u8::from(i + 1 == chunks);
            dst[offset + 1..offset + 3].copy_from_slice(&count.to_le_bytes());
            dst[offset + 3..offset + 5].copy_from_slice(&(!count).to_le_bytes());
            dst[offset + 5..offset + 5 + part.len()].copy_from_slice(part);
            offset += 5 + part.len();
        }
        Some(offset as i32)
    })
    .ok()
    .flatten()
    .unwrap_or(-1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    #[test]
    fn incompressible_stream_reopens_and_short_output_fails() {
        let mut seed = 123u32;
        let src: Vec<_> = (0..131077)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed as u8
            })
            .collect();
        let mut dst = vec![0; src.len() + 2048];
        let written =
            unsafe { deflate_payload(src.as_ptr(), src.len(), dst.as_mut_ptr(), dst.len()) };
        assert!(written > 0);
        let mut decoded = Vec::new();
        flate2::read::DeflateDecoder::new(&dst[..written as usize])
            .read_to_end(&mut decoded)
            .unwrap();
        assert_eq!(src, decoded);
        assert_eq!(
            unsafe { deflate_payload(src.as_ptr(), src.len(), dst.as_mut_ptr(), 4) },
            -1
        );
    }
}
