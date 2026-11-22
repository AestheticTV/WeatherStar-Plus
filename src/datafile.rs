//! Reader for the original program's packed resource file (Data.000).
//!
//! Layout and cipher are described in MECHANICS.md ("Resource pack").

use aes::cipher::{BlockDecryptMut, KeyIvInit};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

type Aes256CbcDec = cbc::Decryptor<aes::Aes256>;

/// Resource names in index order (the program keeps them in its code, not in the file).
pub const NAMES: &str = include_str!("names.txt");

/// Where the index table starts.
const INDEX_OFFSET: u64 = 0x54e_fe2f;
/// Every chunk offset is relative to the end of a 32-byte header.
const HEADER_LEN: u64 = 0x20;
/// Seed used to derive the 256-bit key.
const KEY_SEED: u32 = 0x2962;
const KEY_SALT: u32 = 0x4e86;

#[derive(Clone, Debug)]
pub struct Chunk {
    pub offset: u64,
    pub len: u64,
    pub dest: u64,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub iv: [u8; 16],
    pub pad: u8,
    pub chunks: Vec<Chunk>,
}

fn mix(x: u32) -> u32 {
    let x = x ^ (x << 13);
    x.wrapping_mul(x)
        .wrapping_mul(0x3d73)
        .wrapping_add(0xc0ae5)
        .wrapping_mul(x)
        .wrapping_add(0xd208_dd0d)
        & 0x7fff_ffff
}

pub fn key() -> [u8; 32] {
    let mut k = [0u8; 32];
    for i in (0..32).step_by(4) {
        let v = mix(KEY_SEED.wrapping_add(KEY_SALT).wrapping_add(i as u32));
        k[i..i + 4].copy_from_slice(&v.to_le_bytes());
    }
    k
}

pub struct Pack {
    file: File,
    pub entries: Vec<Entry>,
}

fn read_u64(f: &mut File) -> std::io::Result<u64> {
    let mut b = [0u8; 8];
    f.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

impl Pack {
    pub fn open(path: &Path) -> std::io::Result<Pack> {
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(INDEX_OFFSET))?;
        let mut entries = Vec::new();
        for name in NAMES.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let count = read_u64(&mut file)?;
            let mut iv = [0u8; 16];
            file.read_exact(&mut iv)?;
            let mut pad = [0u8; 1];
            file.read_exact(&mut pad)?;
            let mut chunks = Vec::with_capacity(count as usize);
            for _ in 0..count {
                let offset = read_u64(&mut file)?;
                let len = read_u64(&mut file)?;
                let dest = read_u64(&mut file)?;
                chunks.push(Chunk { offset, len, dest });
            }
            entries.push(Entry { name: name.to_string(), iv, pad: pad[0], chunks });
        }
        Ok(Pack { file, entries })
    }

    pub fn read(&mut self, idx: usize) -> std::io::Result<Vec<u8>> {
        let e = self.entries[idx].clone();
        let total: u64 = e.chunks.iter().map(|c| c.len).sum();
        let mut buf = vec![0u8; total as usize];
        let mut dec = Aes256CbcDec::new(&key().into(), &e.iv.into());
        for c in &e.chunks {
            self.file.seek(SeekFrom::Start(c.offset + HEADER_LEN))?;
            let part = &mut buf[c.dest as usize..(c.dest + c.len) as usize];
            self.file.read_exact(part)?;
            for block in part.chunks_exact_mut(16) {
                dec.decrypt_block_mut(block.into());
            }
        }
        buf.truncate((total - e.pad as u64) as usize);
        Ok(buf)
    }
}
