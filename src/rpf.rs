use crate::{
    assets::Assets,
    bad,
    options::{self, Options},
    resource, u16at, u32at, CANCEL,
};
use flate2::{read::DeflateDecoder, write::DeflateEncoder, Compression};
use rayon::prelude::*;
use std::{
    io::{self, Read, Write},
    sync::atomic::Ordering,
};

struct Entry {
    row: usize,
    path: String,
    name: String,
    start: usize,
    len: usize,
    resource: bool,
}
struct Archive {
    table: Vec<u8>,
    names: Vec<u8>,
    entries: Vec<Entry>,
    mode: u32,
}
fn span(b: &[u8], at: usize, n: usize) -> io::Result<&[u8]> {
    b.get(at..at.checked_add(n).ok_or_else(|| bad("overflow"))?)
        .ok_or_else(|| bad("archive range"))
}
fn parse(raw: &[u8], name: &str, prefix: &str, assets: &Assets) -> io::Result<Archive> {
    if raw.len() > u32::MAX as usize || raw.get(..4) != Some(b"7FPR") {
        return Err(bad("not an RPF7 archive"));
    }
    let count = u32at(raw, 4)? as usize;
    let ns = u32at(raw, 8)? as usize;
    let mode = u32at(raw, 12)?;
    let mut table = span(raw, 16, count * 16)?.to_vec();
    let mut names = span(raw, 16 + count * 16, ns)?.to_vec();
    assets.crypt(mode, name, raw.len() as u32, &mut table, false)?;
    assets.crypt(mode, name, raw.len() as u32, &mut names, false)?;
    let mut todo = vec![(0usize, prefix.to_owned())];
    let mut seen = vec![false; count];
    let mut entries = vec![];
    while let Some((i, parent)) = todo.pop() {
        if i >= count || seen[i] {
            return Err(bad("invalid RPF directory graph"));
        }
        seen[i] = true;
        let r = &table[i * 16..i * 16 + 16];
        let typ = u32at(r, 4)?;
        let dir = typ == 0x7fffff00;
        if i == 0 && !dir {
            return Err(bad("missing RPF root directory"));
        }
        let ofs = if dir {
            u32at(r, 0)? as usize
        } else {
            u16at(r, 0)? as usize
        };
        let tail = names.get(ofs..).ok_or_else(|| bad("name offset"))?;
        let end = tail
            .iter()
            .position(|&v| v == 0)
            .ok_or_else(|| bad("unterminated name"))?;
        let basename = std::str::from_utf8(&tail[..end])
            .map_err(|_| bad("invalid filename"))?
            .to_owned();
        let path = if i == 0 {
            parent
        } else {
            format!("{}/{}", parent, basename.to_ascii_lowercase())
        };
        if dir {
            let start = u32at(r, 8)? as usize;
            let children = u32at(r, 12)? as usize;
            if start + children > count {
                return Err(bad("RPF child range"));
            }
            for child in (start..start + children).rev() {
                todo.push((child, path.clone()));
            }
        } else {
            let resource = typ >> 31 != 0;
            let start = (((typ >> 8) & 0x7fffff) as usize) * 512;
            let mut len = (u32at(r, 1)? >> 8) as usize;
            if resource && len == 0xffffff {
                let h = span(raw, start, 16)?;
                len = u32::from_le_bytes([h[7], h[14], h[5], h[2]]) as usize;
            }
            if !resource && len == 0 {
                len = u32at(r, 8)? as usize
            }
            if len != 0 && start < (16 + count * 16 + ns).next_multiple_of(512) {
                return Err(bad("data overlaps table"));
            }
            span(raw, start, len)?;
            entries.push(Entry {
                row: i,
                path,
                name: basename,
                start,
                len,
                resource,
            });
        }
    }
    if seen.iter().any(|v| !*v) {
        return Err(bad("unreachable RPF entry"));
    }
    Ok(Archive {
        table,
        names,
        entries,
        mode,
    })
}
fn compress(data: &[u8]) -> io::Result<Vec<u8>> {
    let mut enc = DeflateEncoder::new(Vec::new(), Compression::fast());
    enc.write_all(data)?;
    enc.finish()
}
fn resource_blob(data: &[u8], sf: u32, gf: u32) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    out.extend_from_slice(b"RSC7");
    out.extend_from_slice(&(((sf >> 28) << 4) | (gf >> 28)).to_le_bytes());
    out.extend_from_slice(&sf.to_le_bytes());
    out.extend_from_slice(&gf.to_le_bytes());
    out.extend_from_slice(&compress(data)?);
    if out.len() >= 0xffffff {
        let n = (out.len() as u32).to_le_bytes();
        out[7] = n[0];
        out[14] = n[1];
        out[5] = n[2];
        out[2] = n[3];
    }
    Ok(out)
}
struct Change {
    data: Vec<u8>,
    sf: u32,
    gf: u32,
    resource: bool,
}
impl Change {
    fn plain(data: Vec<u8>) -> Self {
        Self {
            sf: data.len() as u32,
            gf: 0,
            resource: false,
            data,
        }
    }
    fn rsc(plain: &[u8], sf: u32, gf: u32) -> io::Result<Self> {
        Ok(Self {
            data: resource_blob(plain, sf, gf)?,
            sf,
            gf,
            resource: true,
        })
    }
}
fn change(
    e: &Entry,
    raw: &[u8],
    row: &[u8],
    o: &Options,
    a: &Assets,
) -> io::Result<Option<Change>> {
    let p = e.path.as_str();
    if options::skip(p, o) {
        return Ok(None);
    }
    let ext = p.rsplit('.').next().unwrap_or("");
    if !e.resource {
        return Ok(match ext {
            "awc"
                if o.audio
                    && (!p.split('/').next().unwrap_or("").contains("script.rpf")
                        || p.contains("/audio/sfx/")) =>
            {
                Some(Change::plain(a.files["embedded_timer.awc"].clone()))
            }
            "bik" if o.video => Some(Change::plain(
                include_bytes!("../assets/black.bik").to_vec(),
            )),
            _ => None,
        });
    }
    if ext == "ypt" && o.effects && (p.contains("/effects/") || p.contains("/ptfx.rpf/")) {
        return Ok(Some(Change::rsc(
            &a.files["embedded_cut_iaaj.ypt"],
            0x40240800,
            0x40000000,
        )?));
    }
    let filename = e.name.to_ascii_lowercase();
    if o.map
        && ![
            "a_c_", "a_f_", "a_m_", "cs_", "ig_", "mp_f_", "mp_m_", "p_", "prop_", "veh_", "w_",
        ]
        .iter()
        .any(|n| filename.starts_with(n))
        && !filename.contains("weapon")
    {
        if ext == "ytd" {
            let blob = include_bytes!("../assets/empty.ytd");
            return Ok(Some(Change {
                data: blob.to_vec(),
                sf: u32at(blob, 8)?,
                gf: u32at(blob, 12)?,
                resource: true,
            }));
        }
        let donor = match ext {
            "ydr" => Some(("minimal_ydr.stub", 0xa0020000, 0x50000000)),
            "yft" => Some(("minimal_yft.stub", 0xa0040000, 0x20000000)),
            "ybn" => Some(("minimal_ybn.stub", 0x20020000, 0xb0000000)),
            _ => None,
        };
        if let Some((key, s, g)) = donor {
            return Ok(Some(Change::rsc(&a.files[key], s, g)?));
        }
    }
    let sf = u32at(row, 8)?;
    let gf = u32at(row, 12)?;
    let version = ((sf >> 28) << 4) | (gf >> 28);
    if !matches!(
        (ext, version),
        ("ytd", 13) | ("yft", 162) | ("ydd" | "ydr", 165)
    ) {
        return Ok(None);
    }
    let sys = resource::pages(sf);
    let total = sys + resource::pages(gf);
    if total > 512 * 1024 * 1024 || raw.len() < 16 {
        return Ok(None);
    }
    let mut decoded = Vec::new();
    DeflateDecoder::new(&raw[16..])
        .take(total as u64 + 1)
        .read_to_end(&mut decoded)?;
    if decoded.len() != total {
        return Err(bad("RSC7 inflated length differs from pages"));
    }
    if resource::edit(&mut decoded, sys, p, o)? == 0 {
        return Ok(None);
    }
    Ok(Some(Change::rsc(&decoded, sf, gf)?))
}
pub fn visit(
    raw: &[u8],
    name: &str,
    path: &str,
    o: &Options,
    a: &Assets,
    depth: usize,
    verify: bool,
) -> io::Result<Option<Vec<u8>>> {
    if depth > 24 {
        return Err(bad("RPF nesting limit"));
    }
    let mut ar = parse(raw, name, path, a)?;
    let mut changes = Vec::with_capacity(ar.entries.len());
    // Bounded groups limit temporary expanded resources independently of dictionary size.
    for batch in ar.entries.chunks(32) {
        if CANCEL.load(Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        let items = batch
            .par_iter()
            .map(|e| -> io::Result<Option<Change>> {
                let bytes = &raw[e.start..e.start + e.len];
                if !e.resource && e.path.ends_with(".rpf") {
                    if !verify && (options::skip_archive(&e.path) || options::skip(&e.path, o)) {
                        return Ok(None);
                    }
                    return Ok(
                        visit(bytes, &e.name, &e.path, o, a, depth + 1, verify)?.map(Change::plain)
                    );
                }
                if verify {
                    return Ok(None);
                }
                match change(e, bytes, &ar.table[e.row * 16..][..16], o, a) {
                    Ok(v) => Ok(v),
                    Err(err) => {
                        eprintln!("Preserved {}: {}", e.path, err);
                        Ok(None)
                    }
                }
            })
            .collect::<io::Result<Vec<_>>>()?;
        changes.extend(items);
    }
    if changes.iter().all(Option::is_none) {
        return Ok(None);
    }
    let header = 16 + ar.table.len() + ar.names.len();
    let mut out = vec![0; header.next_multiple_of(512)];
    for (e, changed) in ar.entries.iter().zip(changes) {
        let r = &mut ar.table[e.row * 16..][..16];
        let start = out.len() / 512;
        if start >= 0x800000 {
            return Err(bad("RPF sector limit"));
        }
        if let Some(v) = changed {
            if v.resource != e.resource {
                return Err(bad("replacement type"));
            }
            let stored = if v.resource {
                v.data.len().min(0xffffff)
            } else {
                0
            };
            r[2..5].copy_from_slice(&(stored as u32).to_le_bytes()[..3]);
            r[8..12].copy_from_slice(&v.sf.to_le_bytes());
            r[12..16].copy_from_slice(&v.gf.to_le_bytes());
            out.extend_from_slice(&v.data);
        } else {
            out.extend_from_slice(&raw[e.start..e.start + e.len]);
        }
        let offset = (start as u32 | if e.resource { 0x800000 } else { 0 }).to_le_bytes();
        r[5..8].copy_from_slice(&offset[..3]);
        out.resize(out.len().next_multiple_of(512), 0);
    }
    // A streaming client can request a whole 4 KiB block starting at the last
    // occupied 512-byte sector. The padded length also selects the NG table key.
    let size = stream_length(out.len())?;
    out.resize(size as usize, 0);
    a.crypt(ar.mode, name, size, &mut ar.table, true)?;
    a.crypt(ar.mode, name, size, &mut ar.names, true)?;
    out[..16].copy_from_slice(&raw[..16]);
    out[16..16 + ar.table.len()].copy_from_slice(&ar.table);
    out[16 + ar.table.len()..header].copy_from_slice(&ar.names);
    Ok(Some(out))
}

fn stream_length(end: usize) -> io::Result<u32> {
    end.checked_add(4096 - 512)
        .and_then(|v| v.checked_next_multiple_of(4096))
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| bad("RPF file size limit"))
}
#[cfg(test)]
mod stream_tests {
    use super::*;
    #[test]
    fn final_stream_request_fits_for_all_sector_alignments() {
        for n in 1..=16 {
            let end = n * 512;
            let size = stream_length(end).unwrap() as usize;
            assert_eq!(size % 4096, 0);
            assert!(size >= end - 512 + 4096);
        }
        assert!(stream_length(0xfffffe00).is_err());
    }
}
