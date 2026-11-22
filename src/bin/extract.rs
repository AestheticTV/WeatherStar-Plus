//! Unpacks every resource of the original program's Data.000 into a folder.
//! Usage: extract <path to Data.000> <output folder>

#[path = "../datafile.rs"]
mod datafile;

use std::path::PathBuf;

fn sniff(data: &[u8]) -> &'static str {
    if data.starts_with(b"\x89PNG") {
        "png"
    } else if data.starts_with(&[0xff, 0xd8]) {
        "jpg"
    } else if data.starts_with(b"RIFF") {
        "wav"
    } else if data.starts_with(b"OggS") {
        "ogg"
    } else if data.starts_with(b"ID3") || data.starts_with(&[0xff, 0xfb]) {
        "mp3"
    } else if data.starts_with(b"fLaC") {
        "flac"
    } else if data.starts_with(b"DDS ") {
        "dds"
    } else if data.starts_with(b"SQLite") {
        "sqlite"
    } else if data.starts_with(&[0x1f, 0x8b]) {
        "gz"
    } else {
        "bin"
    }
}

/// Stitches numbered map tiles (prefix0..prefixN) into one downscaled preview picture.
/// Usage: extract --atlas <folder with tiles> <prefix> <count> <cols> <scale> <out.png>
fn atlas(args: &[String]) {
    let dir = PathBuf::from(&args[2]);
    let prefix = &args[3];
    let count: usize = args[4].parse().unwrap();
    let cols: usize = args[5].parse().unwrap();
    let scale: u32 = args[6].parse().unwrap();
    let first = image::open(dir.join(format!("{prefix}0.png"))).unwrap();
    let (tw, th) = (first.width() / scale, first.height() / scale);
    let rows = count.div_ceil(cols);
    let mut out = image::RgbaImage::new(tw * cols as u32, th * rows as u32);
    for i in 0..count {
        let img = image::open(dir.join(format!("{prefix}{i}.png"))).unwrap();
        let small = image::imageops::resize(&img, tw, th, image::imageops::FilterType::Triangle);
        image::imageops::overlay(&mut out, &small, ((i % cols) as u32 * tw) as i64, ((i / cols) as u32 * th) as i64);
    }
    out.save(&args[7]).unwrap();
}

/// Rebuilds a TrueType/OpenType font from a WOFF 1.0 file (zlib-compressed tables).
/// Usage: extract --woff2ttf <in.woff> <out.ttf>
fn woff_to_sfnt(w: &[u8]) -> Result<Vec<u8>, String> {
    let u32_at = |i: usize| u32::from_be_bytes(w[i..i + 4].try_into().unwrap());
    let u16_at = |i: usize| u16::from_be_bytes(w[i..i + 2].try_into().unwrap());
    if w.get(0..4) != Some(b"wOFF") {
        return Err("not a WOFF 1.0 file".into());
    }
    let flavor = u32_at(4);
    let n = u16_at(12) as usize;
    let mut tables = Vec::new();
    for t in 0..n {
        let e = 44 + t * 20;
        let (tag, off, comp, orig, sum) = (u32_at(e), u32_at(e + 4) as usize, u32_at(e + 8) as usize, u32_at(e + 12) as usize, u32_at(e + 16));
        let raw = &w[off..off + comp];
        let data = if comp < orig { miniz_oxide::inflate::decompress_to_vec_zlib(raw).map_err(|e| format!("{e:?}"))? } else { raw.to_vec() };
        tables.push((tag, sum, data));
    }
    tables.sort_by_key(|t| t.0);
    let mut pow = 1;
    let mut log = 0;
    while pow * 2 <= n {
        pow *= 2;
        log += 1;
    }
    let mut out = Vec::new();
    out.extend(flavor.to_be_bytes());
    out.extend((n as u16).to_be_bytes());
    out.extend(((pow * 16) as u16).to_be_bytes());
    out.extend((log as u16).to_be_bytes());
    out.extend(((n * 16 - pow * 16) as u16).to_be_bytes());
    let mut offset = 12 + n * 16;
    let mut body = Vec::new();
    for (tag, sum, data) in &tables {
        out.extend(tag.to_be_bytes());
        out.extend(sum.to_be_bytes());
        out.extend((offset as u32).to_be_bytes());
        out.extend((data.len() as u32).to_be_bytes());
        body.extend(data);
        while body.len() % 4 != 0 {
            body.push(0);
        }
        offset = 12 + n * 16 + body.len();
    }
    out.extend(body);
    Ok(out)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--atlas") {
        atlas(&args);
        return;
    }
    // `--make-icon <in.png> <out.ico> [out-256.png]`: a Windows icon at 16-256 px, enlarged with
    // whole-pixel steps (nearest neighbour) so small pixel art stays sharp.
    if args.get(1).map(String::as_str) == Some("--make-icon") {
        let src = image::open(&args[2]).expect("read icon picture").to_rgba8();
        let mut frames = Vec::new();
        for size in [16u32, 24, 32, 48, 64, 128, 256] {
            let img = image::imageops::resize(&src, size, size, image::imageops::FilterType::Nearest);
            frames.push(image::codecs::ico::IcoFrame::as_png(img.as_raw(), size, size, image::ExtendedColorType::Rgba8).expect("encode icon frame"));
            if size == 256 {
                if let Some(p) = args.get(4) {
                    img.save(p).expect("write png");
                }
            }
        }
        let out = std::fs::File::create(&args[3]).expect("create ico");
        image::codecs::ico::IcoEncoder::new(out).encode_images(&frames).expect("write ico");
        return;
    }
    if args.get(1).map(String::as_str) == Some("--woff2ttf") {
        let data = std::fs::read(&args[2]).expect("read woff");
        let ttf = woff_to_sfnt(&data).expect("convert woff");
        std::fs::write(&args[3], ttf).expect("write ttf");
        return;
    }
    let src = PathBuf::from(args.get(1).expect("path to Data.000"));
    let out = PathBuf::from(args.get(2).expect("output folder"));
    let mut pack = datafile::Pack::open(&src).expect("open Data.000");
    let mut ok = 0;
    for i in 0..pack.entries.len() {
        let name = pack.entries[i].name.clone();
        match pack.read(i) {
            Ok(data) => {
                let ext = sniff(&data);
                let path = out.join(format!("{name}.{ext}"));
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, &data).unwrap();
                println!("{name}\t{ext}\t{}\t{:02x?}", data.len(), &data[..data.len().min(8)]);
                ok += 1;
            }
            Err(e) => eprintln!("{name}: {e}"),
        }
    }
    eprintln!("extracted {ok} of {}", pack.entries.len());
}
