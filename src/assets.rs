use crate::{bad, u16at, u32at};
use aes::{
    cipher::{BlockDecrypt, BlockEncrypt, KeyInit},
    Aes256,
};
use flate2::read::DeflateDecoder;
use std::{
    collections::HashMap,
    io::{self, Read},
};
pub struct Assets {
    pub files: HashMap<String, Vec<u8>>,
    aes: Aes256,
    dec: Vec<u32>,
    enc: Vec<u32>,
}
impl Assets {
    pub fn load() -> io::Result<Self> {
        let zip = include_bytes!("../assets/runtime.zip");
        let mut files = HashMap::new();
        let mut pos = 0;
        while u32at(zip, pos)? == 0x04034b50 {
            let n = u32at(zip, pos + 18)? as usize;
            let plain = u32at(zip, pos + 22)? as usize;
            let names = u16at(zip, pos + 26)? as usize;
            let name = std::str::from_utf8(&zip[pos + 30..pos + 30 + names])
                .map_err(|_| bad("asset name"))?;
            let base = pos + 30 + names + u16at(zip, pos + 28)? as usize;
            let mut data = Vec::with_capacity(plain);
            DeflateDecoder::new(&zip[base..base + n]).read_to_end(&mut data)?;
            if data.len() != plain {
                return Err(bad("asset size"));
            }
            files.insert(name.to_owned(), data);
            pos = base + n;
        }
        let mut table = |name: &str| -> io::Result<Vec<u32>> {
            let raw = files.remove(name).ok_or_else(|| bad(name))?;
            if raw.len() != 17 * 4096 * 4 {
                return Err(bad(name));
            }
            Ok(raw
                .as_chunks::<4>()
                .0
                .iter()
                .map(|a| u32::from_le_bytes(*a))
                .collect())
        };
        let dec = table("gtav_ng_decrypt_tables.dat")?;
        let enc = table("gtav_ng_encrypt_tables.dat")?;
        for (name, n) in [
            ("gtav_ng_key.dat", 101 * 272),
            ("gtav_hash_lut.dat", 256),
            ("gtav_ng_encrypt_luts.dat", 17 * 16 * 3 * 65536),
        ] {
            if files.get(name).map(Vec::len) != Some(n) {
                return Err(bad(name));
            }
        }
        let aes = Aes256::new_from_slice(&files["gtav_aes_key.dat"]).map_err(|_| bad("AES key"))?;
        Ok(Self {
            files,
            aes,
            dec,
            enc,
        })
    }
    pub fn crypt(
        &self,
        mode: u32,
        name: &str,
        size: u32,
        data: &mut [u8],
        write: bool,
    ) -> io::Result<()> {
        match mode {
            0 | 1313165391 => (),
            268435449 => {
                for b in data.as_chunks_mut::<16>().0 {
                    if write {
                        self.aes.encrypt_block(b.into())
                    } else {
                        self.aes.decrypt_block(b.into())
                    }
                }
            }
            267386879 => {
                let lut = &self.files["gtav_hash_lut.dat"];
                let mut h = 0u32;
                for c in name.bytes() {
                    let x = h.wrapping_add(lut[c as usize] as u32).wrapping_mul(1025);
                    h = x ^ (x >> 6);
                }
                let x = h.wrapping_mul(9);
                let hash = (x ^ (x >> 11)).wrapping_mul(32769);
                let key = ((hash.wrapping_add(size).wrapping_add(61) % 101) * 272) as usize;
                let table = if write { &self.enc } else { &self.dec };
                crate::ng::transform(
                    data,
                    &self.files["gtav_ng_key.dat"][key..key + 272],
                    table,
                    &self.files["gtav_ng_encrypt_luts.dat"],
                    write,
                );
            }
            _ => return Err(bad("unknown RPF encryption")),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gta_tables_roundtrip_partial_blocks() {
        let a = Assets::load().unwrap();
        for n in [1, 16, 37, 8192] {
            for mode in [0, 1313165391, 268435449, 267386879] {
                let plain: Vec<u8> = (0..n).map(|i| (i * 31) as u8).collect();
                let mut b = plain.clone();
                a.crypt(mode, "dlc.rpf", 2048, &mut b, true).unwrap();
                assert_eq!(b[n / 16 * 16..], plain[n / 16 * 16..]);
                a.crypt(mode, "dlc.rpf", 2048, &mut b, false).unwrap();
                assert_eq!(b, plain);
            }
        }
    }
}
