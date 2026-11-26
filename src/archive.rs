//! Pack existing RPF7 entries without deleting/recreating directory records.
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::mem::ManuallyDrop;
use std::os::windows::io::{FromRawHandle, RawHandle};

#[repr(C)]
pub struct Part {
    start: u64,
    bytes: u64,
    row: u32,
    patched: u32,
}
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "RPF7 entry out of range")
}
fn pack(
    original: &mut File,
    patches: &mut File,
    dest: &mut File,
    table: &mut [u8],
    names: u32,
    parts: &[Part],
) -> io::Result<u64> {
    let header_bytes = 16 + table.len() as u64 + u64::from(names);
    let mut next = header_bytes.div_ceil(512) * 512;
    let old_len = original.metadata()?.len();
    let patch_len = patches.metadata()?.len();
    let mut buffer = vec![0; 256 * 1024];
    for part in parts {
        let (input, limit) = if part.patched != 0 {
            (&mut *patches, patch_len)
        } else {
            (&mut *original, old_len)
        };
        if part
            .start
            .checked_add(part.bytes)
            .filter(|&n| n <= limit)
            .is_none()
            || next / 512 >= 0x800000
        {
            return Err(invalid());
        }
        let i = part.row as usize * 16;
        let entry = table.get_mut(i..i + 16).ok_or_else(invalid)?;
        let sector = (next / 512) as u32;
        entry[5] = sector as u8;
        entry[6] = (sector >> 8) as u8;
        entry[7] = (entry[7] & 0x80) | ((sector >> 16) as u8);
        dest.seek(SeekFrom::Start(next))?;
        input.seek(SeekFrom::Start(part.start))?;
        let mut remaining = part.bytes;
        while remaining > 0 {
            let n = remaining.min(buffer.len() as u64) as usize;
            input.read_exact(&mut buffer[..n])?;
            dest.write_all(&buffer[..n])?;
            remaining -= n as u64;
        }
        next = next
            .checked_add(part.bytes.div_ceil(512) * 512)
            .ok_or_else(invalid)?;
    }
    if next > u32::MAX.into() {
        return Err(invalid());
    }
    dest.set_len(next)?;
    Ok(next)
}

/// Borrow three independent seekable file handles for this call only.
/// # Safety
/// Handles and slices must remain valid for the call; dest must be a fresh file.
#[no_mangle]
pub unsafe extern "C" fn repack_rpf(
    src: RawHandle,
    spool: RawHandle,
    out: RawHandle,
    toc: *mut u8,
    table_len: u32,
    names: u32,
    parts: *const Part,
    count: u32,
) -> i64 {
    if toc.is_null() || parts.is_null() || !table_len.is_multiple_of(16) {
        return -1;
    }
    let mut src = ManuallyDrop::new(File::from_raw_handle(src));
    let mut spool = ManuallyDrop::new(File::from_raw_handle(spool));
    let mut out = ManuallyDrop::new(File::from_raw_handle(out));
    let table = std::slice::from_raw_parts_mut(toc, table_len as usize);
    let entries = std::slice::from_raw_parts(parts, count as usize);
    match pack(&mut src, &mut spool, &mut out, table, names, entries) {
        Ok(size) => size as i64,
        Err(e) => -i64::from(e.raw_os_error().unwrap_or(1).max(1)),
    }
}
