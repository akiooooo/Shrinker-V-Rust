use crate::{
    bad,
    options::{self, Options},
    pixels, u16at, u32at, u64at,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};
pub fn pages(f: u32) -> usize {
    let units = ((f >> 27) & 1)
        + (((f >> 26) & 1) << 1)
        + (((f >> 25) & 1) << 2)
        + (((f >> 24) & 1) << 3)
        + (((f >> 17) & 127) << 4)
        + (((f >> 11) & 63) << 5)
        + (((f >> 7) & 15) << 6)
        + (((f >> 5) & 3) << 7)
        + (((f >> 4) & 1) << 8);
    (512usize << (f & 15)) * units as usize
}
fn pointer(p: u64, base: u64, limit: usize) -> io::Result<usize> {
    p.checked_sub(base)
        .and_then(|v| usize::try_from(v).ok())
        .filter(|&v| v < limit)
        .ok_or_else(|| bad("resource pointer outside page"))
}
fn sys(data: &[u8], at: usize) -> io::Result<usize> {
    pointer(u64at(data, at)?, 0x50000000, data.len())
}
fn list(data: &[u8], at: usize) -> io::Result<Vec<usize>> {
    let count = u16at(data, at + 8)? as usize;
    if count == 0 {
        return Ok(Vec::new());
    }
    if count > u16at(data, at + 10)? as usize {
        return Err(bad("pointer list count"));
    }
    let p = sys(data, at)?;
    (0..count).map(|i| sys(data, p + i * 8)).collect()
}
fn dictionaries(s: &[u8], ext: &str) -> io::Result<Vec<usize>> {
    let mut dictionaries = Vec::new();
    let draws = match ext {
        "ytd" => return Ok(vec![0]),
        "ydr" => vec![0],
        "ydd" => list(s, 48)?,
        "yft" => {
            if u64at(s, 48)? == 0 {
                return Ok(vec![]);
            }
            vec![sys(s, 48)?]
        }
        _ => return Ok(vec![]),
    };
    for obj in draws {
        if u64at(s, obj + 16)? == 0 {
            continue;
        }
        let grp = sys(s, obj + 16)?;
        if u64at(s, grp + 8)? != 0 {
            dictionaries.push(sys(s, grp + 8)?);
        }
    }
    Ok(dictionaries)
}
fn format(f: u32) -> u32 {
    match f {
        827611204 => 1,
        861165636 => 2,
        894720068 => 3,
        826889281 => 4,
        843666497 => 5,
        21 | 22 | 32 => 7,
        _ => 0,
    }
}
fn palette(s: &str) -> bool {
    let name = s
        .rsplit('/')
        .next()
        .unwrap_or(s)
        .split('.')
        .next()
        .unwrap_or(s);
    name == "palette"
        || name.ends_with("_pal")
        || name.contains("_pal_")
        || name.ends_with("_palette")
}
struct Edit {
    descriptor: usize,
    offset: usize,
    old: usize,
    w: u16,
    h: u16,
    stride: u16,
    levels: u8,
    bytes: Vec<u8>,
}
/// Work against the original page image. Geometry, shader tables and unrelated resource fields
/// remain at their original addresses. Validate every edit before mutating the input.
pub fn edit(data: &mut [u8], system: usize, path: &str, o: &Options) -> io::Result<usize> {
    if system > data.len() {
        return Err(bad("resource system page size"));
    }
    if options::skip(path, o) {
        return Ok(0);
    }
    let (s, g) = data.split_at_mut(system);
    let ext = path.rsplit('.').next().unwrap_or("");
    let mut desc = BTreeSet::new();
    for d in dictionaries(s, ext)? {
        desc.extend(list(s, d + 48)?);
    }
    if desc.is_empty() {
        return Ok(0);
    }
    let container = options::owner(path);
    let mut refs = BTreeMap::new();
    // Reject shared pointers and interior aliases, including geometry references.
    for word in s.as_chunks::<8>().0 {
        let p = u64::from_le_bytes(*word);
        if let Ok(v) = pointer(p, 0x60000000, g.len()) {
            *refs.entry(v).or_insert(0usize) += 1;
        }
    }
    let mut edits = Vec::new();
    for d in desc {
        let w = u16at(s, d + 80)? as usize;
        let h = u16at(s, d + 82)? as usize;
        let depth = u16at(s, d + 84)?;
        let stride = u16at(s, d + 86)? as usize;
        let code = u32at(s, d + 88)?;
        let f = format(code);
        let levels = *s.get(d + 93).ok_or_else(|| bad("texture descriptor"))? as usize;
        if f == 0 || depth != 1 || w == 0 || h == 0 || levels == 0 || levels > 16 {
            continue;
        }
        let n = sys(s, d + 40)?;
        let names = &s[n..];
        let end = names
            .iter()
            .take(1024)
            .position(|&v| v == 0)
            .ok_or_else(|| bad("texture name"))?;
        let name = String::from_utf8_lossy(&names[..end]).to_ascii_lowercase();
        let named = options::owner(&name);
        let category = if container == 1 { 1 } else { named };
        if options::water(&name)
            || options::hair(&name)
            || category == 2
            || (category == 1 && o.keep_npcs)
        {
            continue;
        }
        let normal = name.ends_with("_n")
            || name.ends_with("_s")
            || [
                "_n_", "normal", "_nrm", "_bump", "_s_", "spec", "_gloss", "_rough",
            ]
            .iter()
            .any(|p| name.contains(p));
        let pal = palette(path) || palette(&name);
        let gray = o.gray && category == 0 && !normal;
        if !gray && (pal || w < o.min * 2 || h < o.min * 2) {
            continue;
        }
        let min = if pal {
            1
        } else if normal {
            32
        } else {
            o.min
        };
        let factor = if pal { 1 } else { o.factors[category] };
        let (tw, th) = ((w / factor).max(min).min(w), (h / factor).max(min).min(h));
        if !gray && (tw, th) == (w, h) {
            continue;
        }
        let Some((ns, nl, nb)) = pixels::legacy_layout(f, tw, th) else {
            continue;
        };
        let start = pointer(u64at(s, d + 112)?, 0x60000000, g.len())?;
        if pixels::layout(f, w, h) != Some(stride * h) {
            continue;
        }
        let mut old = 0;
        let mut bytes = stride * h;
        for _ in 0..levels {
            old += bytes;
            bytes /= 4;
        }
        if old == 0
            || old > g.len() - start
            || nb > old
            || refs.get(&start) != Some(&1)
            || refs.range((start + 1)..(start + old)).next().is_some()
        {
            continue;
        }
        let src = &g[start..start + old];
        let (mut sw, mut sh, mut at, mut level) = (w, h, 0, 0);
        while level + 1 < levels && sw > 4 && sh > 4 {
            let (nw, nh) = ((sw / 2).max(1), (sh / 2).max(1));
            if nw < tw || nh < th {
                break;
            }
            let Some(size) = pixels::layout(f, sw, sh) else {
                break;
            };
            if at + size + pixels::layout(f, nw, nh).unwrap() > src.len() {
                break;
            }
            sw = nw;
            sh = nh;
            at += size;
            level += 1;
        }
        let mut out = vec![0; nb];
        if !gray && (sw, sh) == (tw, th) && levels - level >= nl && nb <= src.len() - at {
            out.copy_from_slice(&src[at..at + nb]);
        } else {
            let input = &src[at..];
            let mut rgba;
            let converted = if gray && matches!(code, 21 | 22) {
                rgba = input[..sw * sh * 4].to_vec();
                for p in rgba.as_chunks_mut::<4>().0 {
                    p.swap(0, 2);
                }
                &rgba[..]
            } else {
                input
            };
            if pixels::transform(f, (sw, sh), (tw, th), gray, converted, &mut out)
                != Some(nl as u32)
            {
                continue;
            }
        }
        edits.push(Edit {
            descriptor: d,
            offset: start,
            old,
            w: tw as u16,
            h: th as u16,
            stride: ns as u16,
            levels: nl as u8,
            bytes: out,
        });
    }
    edits.sort_by_key(|v| v.offset);
    if edits
        .windows(2)
        .any(|pair| pair[0].offset + pair[0].old > pair[1].offset)
    {
        return Err(bad("overlapping texture spans"));
    }
    let count = edits.len();
    for e in edits {
        let d = e.descriptor;
        s[d + 80..d + 82].copy_from_slice(&e.w.to_le_bytes());
        s[d + 82..d + 84].copy_from_slice(&e.h.to_le_bytes());
        s[d + 86..d + 88].copy_from_slice(&e.stride.to_le_bytes());
        s[d + 93] = e.levels;
        let gpu = &mut g[e.offset..e.offset + e.old];
        gpu[..e.bytes.len()].copy_from_slice(&e.bytes);
        gpu[e.bytes.len()..].fill(0);
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0; 1024 + 64];
        for (offset, value) in [
            (48, 0x50000080u64),
            (128, 0x50000100),
            (256 + 40, 0x50000200),
            (256 + 112, 0x60000000),
        ] {
            bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
        }
        bytes[56..60].copy_from_slice(&[1, 0, 1, 0]);
        bytes[512..512 + name.len()].copy_from_slice(name);
        for (offset, value) in [(80, 8u16), (82, 8), (84, 1), (86, 8)] {
            bytes[256 + offset..258 + offset].copy_from_slice(&value.to_le_bytes());
        }
        bytes[344..348].copy_from_slice(&894720068u32.to_le_bytes());
        bytes[349] = 1;
        bytes[1024..].fill(31);
        bytes
    }
    fn profile() -> Options {
        Options::parse(&[
            "input".into(),
            "output".into(),
            "--factor".into(),
            "256".into(),
            "--npc-factor".into(),
            "256".into(),
        ])
        .unwrap()
    }
    #[test]
    fn updates_only_texture_fields_and_pixel_span() {
        let mut b = sample(b"brick");
        let source = b.clone();
        assert_eq!(edit(&mut b, 1024, "/world.ytd", &profile()).unwrap(), 1);
        assert_eq!(u16at(&b, 336).unwrap(), 4);
        assert_eq!(u16at(&b, 338).unwrap(), 4);
        assert_eq!(u16at(&b, 342).unwrap(), 4);
        for i in 0..1024 {
            if !(336..340).contains(&i) && !(342..344).contains(&i) {
                assert_eq!(source[i], b[i]);
            }
        }
        assert!(b[1040..].iter().all(|&v| v == 0));
    }
    #[test]
    fn protects_player_components_and_shared_gpu_ranges() {
        let mut b = sample(b"hair_diff_000");
        let orig = b.clone();
        assert_eq!(edit(&mut b, 1024, "/shared.ytd", &profile()).unwrap(), 0);
        assert_eq!(b, orig);
        assert_eq!(
            edit(&mut b, 1024, "/s_m_m_officer.ytd", &profile()).unwrap(),
            0
        );
        let mut b = sample(b"wall");
        b[768..776].copy_from_slice(&0x60000004u64.to_le_bytes());
        let orig = b.clone();
        assert_eq!(edit(&mut b, 1024, "/world.ytd", &profile()).unwrap(), 0);
        assert_eq!(orig, b);
    }
    #[test]
    fn truncated_dictionary_fails_before_writing() {
        let mut b = sample(b"x");
        b[128..136].copy_from_slice(&u64::MAX.to_le_bytes());
        let orig = b.clone();
        assert!(edit(&mut b, 1024, "/world.ytd", &profile()).is_err());
        assert_eq!(orig, b);
    }
}
