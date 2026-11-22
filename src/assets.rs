//! Pictures, fonts and sounds, read on demand: from the unencrypted resource
//! bundle (ws4000-assets.zip) when present, else from the person's own copy of
//! the original's encrypted Data.000.

use crate::datafile::Pack;
use crate::font::BitmapFont;
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// File name of the unencrypted resource bundle.
pub const BUNDLE_NAME: &str = "ws4000-assets.zip";

pub const BUNDLE_README: &str = "WeatherSTAR Plus resources (from WS4000 Simulator v4.2), unencrypted.\r\n\
Every file of the original's Data.000, decrypted and saved under its own name with the\r\n\
extension of its real format: PNG pictures, FLAC narration, WAV, font metrics (-bin),\r\n\
and the city, station, zone and time-zone databases (DB/). Font sheets are white glyphs;\r\n\
each fonts/<name>-bin holds 16-byte glyph records (char, advance, x, y, w, h, x offset, y offset).\r\n\
Map tiles: Radar/RadarMapBG_n and RadarMapOverlay_n form an 11 x 9 grid of 676 x 494 tiles;\r\n\
Regional/map<n> forms a 6 x 5 grid of 800 x 600 tiles (index = row * columns + column).\r\n\
\r\n\
Also in this datapack:\r\n\
  3000/fonts/  Star3000 fonts (TWCClassics, as published in netbymatt/ws3kp, MIT)\r\n\
  xl/v2/       WeatherSTAR XL backgrounds (animated PNG), xl/icons/ animated icons,\r\n\
  xl/moon/     moon pictures, xl/fonts/ the XL fonts\r\n\
               (all from MistWeatherMedia/weatherstar-xl, GPL-3.0)\r\n\
  licenses/    the licences and notes that came with them\r\n";

pub struct Strip {
    pub tex: TextureHandle,
    pub frames: usize,
    pub size: [usize; 2],
}

/// Anything a zip archive can be read from: a file on the desktop, downloaded bytes on the web.
pub trait ReadSeek: Read + std::io::Seek {}
impl<T: Read + std::io::Seek> ReadSeek for T {}
pub type Archive = zip::ZipArchive<Box<dyn ReadSeek>>;

/// Opens a datapack file for reading (on the web, one downloaded from the site).
pub fn open_reader(path: &Path) -> Option<Box<dyn ReadSeek>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::fs::File::open(path).ok().map(|f| Box::new(f) as Box<dyn ReadSeek>)
    }
    #[cfg(target_arch = "wasm32")]
    {
        crate::web::file(&web_path(path)).map(|b| Box::new(std::io::Cursor::new(b)) as Box<dyn ReadSeek>)
    }
}

/// A path as the web version's downloaded files are named (forward slashes).
#[cfg(target_arch = "wasm32")]
fn web_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn is_file(p: &Path) -> bool {
    #[cfg(target_arch = "wasm32")]
    return crate::web::file(&web_path(p)).is_some();
    #[cfg(not(target_arch = "wasm32"))]
    p.is_file()
}

fn is_dir(p: &Path) -> bool {
    #[cfg(target_arch = "wasm32")]
    return !crate::web::files_in(&web_path(p)).is_empty();
    #[cfg(not(target_arch = "wasm32"))]
    p.is_dir()
}

/// Where resources come from.
enum Source {
    /// The original's encrypted pack; index = entry number.
    Pack(Pack),
    /// The unencrypted bundle; index = zip entry number.
    Zip(Archive),
}

/// Folders in the datapack that hold the other personalities' files and licences, stored
/// under their own file names (everything else is a Data.000 resource).
const EXTRA_FOLDERS: [&str; 7] = ["3000/", "xl/", "intellistar/", "weatherscan/", "weatherscan1/", "weatherscan2/", "licenses/"];

fn is_extra(name: &str) -> bool {
    EXTRA_FOLDERS.iter().any(|f| name.starts_with(f))
}

pub struct Assets {
    /// Every open source (a datapacks folder opens one per zip), with its path.
    sources: Vec<(PathBuf, Source)>,
    /// The first source's path (or the datapacks folder), as shown and saved in settings.
    pub path: Option<PathBuf>,
    /// Resource name (no extension) -> (source, entry number); the first source to have it wins.
    index: HashMap<String, (usize, usize)>,
    order: Vec<String>,
    /// Resource name -> its full file name in the zip (e.g. "xl/icons/Sun" -> "xl/icons/Sun.apng").
    files: HashMap<String, String>,
    textures: HashMap<String, Option<TextureHandle>>,
    strips: HashMap<String, Option<Rc<Strip>>>,
    fonts: HashMap<String, Option<Rc<BitmapFont>>>,
    pub error: Option<String>,
}

/// Folders that may hold the per-personality datapacks (`--make-datapacks`), most specific first:
/// next to the program (target/debug/datapacks for a debug build), then app/assets/datapacks.
pub fn datapack_dirs() -> Vec<PathBuf> {
    // The web version downloads its datapacks from the site's datapacks/ folder.
    if cfg!(target_arch = "wasm32") {
        return vec![PathBuf::from("datapacks")];
    }
    let mut v = Vec::new();
    if let Ok(p) = std::env::var("WS4000_DATAPACKS") {
        v.push(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe() {
        for d in exe.ancestors().skip(1).take(4) {
            v.push(d.join("datapacks"));
            v.push(d.join("assets").join("datapacks"));
        }
    }
    v.push(PathBuf::from("assets/datapacks"));
    v
}

pub fn zips_in(dir: &Path) -> Vec<PathBuf> {
    #[cfg(target_arch = "wasm32")]
    let mut v: Vec<PathBuf> = crate::web::files_in(&dir.to_string_lossy()).into_iter().map(PathBuf::from).filter(|p| p.extension().map(|e| e == "zip").unwrap_or(false)).collect();
    #[cfg(not(target_arch = "wasm32"))]
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().map(|e| e.eq_ignore_ascii_case("zip")).unwrap_or(false)).collect())
        .unwrap_or_default();
    // The core pack first, so its names win over any copies in the others.
    v.sort_by_key(|p| (!p.file_name().map(|n| n.to_string_lossy().contains("core")).unwrap_or(false), p.clone()));
    v
}

/// Places resources are looked for when the profile doesn't name a file:
/// the bundle first, then the original's Data.000.
pub fn candidate_paths() -> Vec<PathBuf> {
    let mut v = Vec::new();
    for var in ["WS4000_ASSETS", "WS4000_DATA"] {
        if let Ok(p) = std::env::var(var) {
            v.push(PathBuf::from(p));
        }
    }
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        dirs.extend(exe.ancestors().skip(1).take(4).map(Path::to_path_buf));
    }
    dirs.push(PathBuf::from("."));
    for d in &dirs {
        v.push(d.join("assets").join(BUNDLE_NAME));
        v.push(d.join(BUNDLE_NAME));
    }
    for d in &dirs {
        v.push(d.join("Data.000"));
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        let home = PathBuf::from(home);
        for sub in ["Downloads/WS4000v4_win", "Downloads/WS4000v4", "Desktop/WS4000v4_win", "WS4000v4_win"] {
            v.push(home.join(sub).join("Data.000"));
        }
    }
    v
}

type Names = Vec<(String, usize, String)>;

fn open_source(path: &Path) -> Result<(Source, Names), String> {
    let is_zip = path.extension().map(|e| e.eq_ignore_ascii_case("zip")).unwrap_or(false);
    if is_zip {
        let f = open_reader(path).ok_or_else(|| format!("{} could not be opened", path.display()))?;
        let z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
        let names = (0..z.len())
            .filter_map(|i| z.name_for_index(i).map(|n| (n.to_string(), i)))
            .filter(|(n, _)| !n.ends_with('/') && n.as_str() != "README.txt")
            .map(|(n, i)| (n.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or(n.clone()), i, n))
            .collect();
        Ok((Source::Zip(z), names))
    } else {
        let p = Pack::open(path).map_err(|e| e.to_string())?;
        let names = p.entries.iter().enumerate().map(|(i, e)| (e.name.clone(), i, e.name.clone())).collect();
        Ok((Source::Pack(p), names))
    }
}

impl Assets {
    pub fn new(preferred: Option<&Path>) -> Assets {
        let mut a = Assets {
            sources: Vec::new(),
            path: None,
            index: HashMap::new(),
            order: Vec::new(),
            files: HashMap::new(),
            textures: HashMap::new(),
            strips: HashMap::new(),
            fonts: HashMap::new(),
            error: None,
        };
        let mut tries: Vec<PathBuf> = preferred.map(|p| vec![p.to_path_buf()]).unwrap_or_default();
        tries.extend(datapack_dirs().into_iter().filter(|d| !zips_in(d).is_empty()));
        tries.extend(candidate_paths());
        for p in tries {
            if (is_file(&p) || is_dir(&p)) && a.open(&p).is_ok() {
                return a;
            }
        }
        a.error = Some("No datapacks, ws4000-assets.zip or original Data.000 was found".into());
        a
    }

    /// Opens a datapack, the original's Data.000, or a folder of datapacks (all its zips at once).
    pub fn open(&mut self, path: &Path) -> Result<(), String> {
        let files = if is_dir(path) { zips_in(path) } else { vec![path.to_path_buf()] };
        if files.is_empty() {
            return Err(format!("{} holds no datapacks", path.display()));
        }
        let mut sources = Vec::new();
        let mut index = HashMap::new();
        let mut order = Vec::new();
        let mut full_names = HashMap::new();
        for f in &files {
            match open_source(f) {
                Ok((src, names)) => {
                    let si = sources.len();
                    for (n, i, full) in names {
                        if !index.contains_key(&n) {
                            index.insert(n.clone(), (si, i));
                            full_names.insert(n.clone(), full);
                            order.push(n);
                        }
                    }
                    sources.push((f.clone(), src));
                }
                Err(e) => {
                    let msg = format!("Could not read {}: {e}", f.display());
                    self.error = Some(msg.clone());
                    return Err(msg);
                }
            }
        }
        if order.is_empty() {
            return Err(format!("{} holds no resources", path.display()));
        }
        self.sources = sources;
        self.index = index;
        self.order = order;
        self.files = full_names;
        self.path = Some(path.to_path_buf());
        self.textures.clear();
        self.strips.clear();
        self.fonts.clear();
        self.error = None;
        Ok(())
    }

    /// The zip files in use, for the personalities that read files by their full names.
    pub fn zip_paths(&self) -> Vec<PathBuf> {
        self.sources.iter().filter(|(_, s)| matches!(s, Source::Zip(_))).map(|(p, _)| p.clone()).collect()
    }

    pub fn loaded(&self) -> bool {
        !self.sources.is_empty()
    }

    pub fn has(&self, name: &str) -> bool {
        self.index.contains_key(name)
    }

    pub fn names(&self) -> Vec<String> {
        self.order.clone()
    }

    pub fn bytes(&mut self, name: &str) -> Option<Vec<u8>> {
        let (si, i) = *self.index.get(name)?;
        match &mut self.sources.get_mut(si)?.1 {
            Source::Pack(p) => p.read(i).ok(),
            Source::Zip(z) => {
                let mut f = z.by_index(i).ok()?;
                let mut v = Vec::with_capacity(f.size() as usize);
                f.read_to_end(&mut v).ok()?;
                Some(v)
            }
        }
    }

    /// The full file name of a packed file ("xl/icons/Sun" -> "xl/icons/Sun.apng").
    pub fn file_name(&self, name: &str) -> Option<&str> {
        self.files.get(name).map(String::as_str)
    }

    /// Writes the single combined datapack (every resource of every personality).
    pub fn save_zip(&mut self, out: &Path, extra_dir: Option<&Path>) -> Result<usize, String> {
        self.write_pack(out, &|_| true, BUNDLE_README, extra_dir)
    }

    /// Writes one datapack holding the resources `keep` accepts (asked about resource names without
    /// extension and about the source folder's file paths with one): Data.000 resources under their
    /// own names plus the extension of their real format, other files under their own names, and a
    /// README. Pictures, sounds and animated icons are stored as they are; the rest is deflated.
    pub fn write_pack(&mut self, out: &Path, keep: &dyn Fn(&str) -> bool, readme: &str, extra_dir: Option<&Path>) -> Result<usize, String> {
        if self.sources.iter().any(|(p, _)| same_file(p, out)) {
            return Err("That is a datapack in use; choose another file name.".into());
        }
        let file = std::fs::File::create(out).map_err(|e| e.to_string())?;
        let mut zw = zip::ZipWriter::new(file);
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let opts_for = |file: &str| {
            let ext = file.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
            if matches!(ext.as_str(), "png" | "flac" | "apng" | "webp" | "wav") { stored } else { deflated }
        };
        zw.start_file("README.txt", deflated).map_err(|e| e.to_string())?;
        zw.write_all(readme.as_bytes()).map_err(|e| e.to_string())?;
        let mut written = std::collections::HashSet::new();
        for name in self.names() {
            if !keep(&name) {
                continue;
            }
            let Some(data) = self.bytes(&name) else { continue };
            let file = match self.file_name(&name) {
                Some(f) if is_extra(&name) => f.to_string(),
                _ => format!("{name}.{}", sniff(&data)),
            };
            zw.start_file(file.as_str(), opts_for(&file)).map_err(|e| e.to_string())?;
            zw.write_all(&data).map_err(|e| e.to_string())?;
            written.insert(file);
        }
        if let Some(dir) = extra_dir {
            let mut stack = vec![dir.to_path_buf()];
            while let Some(d) = stack.pop() {
                let mut entries: Vec<PathBuf> = std::fs::read_dir(&d).map_err(|e| e.to_string())?.filter_map(|e| e.ok().map(|e| e.path())).collect();
                entries.sort();
                for p in entries {
                    if p.is_dir() {
                        stack.push(p);
                        continue;
                    }
                    let rel = p.strip_prefix(dir).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
                    if !is_extra(&rel) || !keep(&rel) || written.contains(&rel) {
                        continue;
                    }
                    let data = std::fs::read(&p).map_err(|e| e.to_string())?;
                    zw.start_file(rel.as_str(), opts_for(&rel)).map_err(|e| e.to_string())?;
                    zw.write_all(&data).map_err(|e| e.to_string())?;
                    written.insert(rel);
                }
            }
        }
        zw.finish().map_err(|e| e.to_string())?;
        Ok(written.len())
    }

    fn image(&mut self, name: &str) -> Option<ColorImage> {
        let data = self.bytes(name)?;
        let img = image::load_from_memory(&data).ok()?.to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        Some(ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
    }

    pub fn tex(&mut self, ctx: &Context, name: &str) -> Option<TextureHandle> {
        if let Some(t) = self.textures.get(name) {
            return t.clone();
        }
        let t = self.image(name).map(|img| ctx.load_texture(name, img, TextureOptions::NEAREST));
        self.textures.insert(name.to_string(), t.clone());
        t
    }

    /// An icon strip: several animation frames side by side.
    pub fn strip(&mut self, ctx: &Context, name: &str) -> Option<Rc<Strip>> {
        if !self.strips.contains_key(name) {
            let s = self.image(name).map(|img| {
                let frames = frame_count(&img);
                let size = img.size;
                Rc::new(Strip { tex: ctx.load_texture(name, img, TextureOptions::NEAREST), frames, size })
            });
            self.strips.insert(name.to_string(), s);
        }
        self.strips.get(name).cloned().flatten()
    }

    pub fn font(&mut self, ctx: &Context, name: &str) -> Option<Rc<BitmapFont>> {
        if !self.fonts.contains_key(name) {
            let f = (|| {
                let tex = self.tex(ctx, &format!("fonts/{name}"))?;
                let bin = self.bytes(&format!("fonts/{name}-bin"))?;
                Some(Rc::new(BitmapFont::parse(tex, &bin)))
            })();
            self.fonts.insert(name.to_string(), f);
        }
        self.fonts.get(name).cloned().flatten()
    }

    /// Writes every resource out as an ordinary file (PNG, FLAC, WAV or raw data).
    pub fn extract_all(&mut self, out: &Path) -> Result<usize, String> {
        let names = self.names();
        let mut n = 0;
        for name in names {
            let Some(data) = self.bytes(&name) else { continue };
            let ext = sniff(&data);
            let path = out.join(format!("{name}.{ext}"));
            std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            std::fs::write(&path, &data).map_err(|e| e.to_string())?;
            n += 1;
        }
        Ok(n)
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// The datapack's source folder for the extra files (3000/, xl/, licenses/), next to the bundle.
pub fn pack_source_dir() -> Option<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        dirs.extend(exe.ancestors().skip(1).take(4).map(|d| d.join("assets").join("pack-src")));
    }
    dirs.push(PathBuf::from("assets/pack-src"));
    dirs.into_iter().find(|d| d.is_dir())
}

pub fn sniff(data: &[u8]) -> &'static str {
    if data.starts_with(b"\x89PNG") {
        "png"
    } else if data.starts_with(b"RIFF") {
        "wav"
    } else if data.starts_with(b"fLaC") {
        "flac"
    } else if data.starts_with(b"OggS") {
        "ogg"
    } else if data.starts_with(b"<?xml") {
        "xml"
    } else if data.starts_with(b"#") {
        "txt"
    } else {
        "bin"
    }
}

/// Counts animation frames: the smallest even split whose frames are no wider
/// than 1.6x their height and whose seams are transparent.
fn frame_count(img: &ColorImage) -> usize {
    let [w, h] = img.size;
    let clear_col = |x: usize| (0..h).all(|y| img.pixels[y * w + x].a() < 16);
    let fits: Vec<usize> = (1..=16).filter(|n| w % n == 0 && (w / n) as f32 <= h as f32 * 1.6).collect();
    fits.iter()
        .copied()
        .find(|&n| n == 1 || (1..n).all(|k| clear_col(k * (w / n) - 1) || clear_col(k * (w / n))))
        .or_else(|| fits.first().copied())
        .unwrap_or(1)
}
