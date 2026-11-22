//! The IntelliSTAR personality (Local On The 8s, 2009 look), after the layout and
//! timing of MistWeatherMedia/intellistar-1 (GPL-3.0; its pictures, icons and fonts
//! ship in the datapack's intellistar/ folder with that licence). Same NWS data.

use crate::astro;
use crate::config::Profile;
use crate::maps;
use crate::nws::{Weather, MAP_VIEW};
use crate::sim::{fmt_temp, Canvas, Zone};
use crate::simxl;
use chrono::{Duration, Utc};
use egui::{Align2, Color32, ColorImage, Context, FontFamily, FontId, Pos2, Rect, TextureHandle, TextureOptions};
use image::AnimationDecoder;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

/// The IntelliSTAR frame is 1620 x 1080; the screen is 640 x 480.
const SX: f32 = 640.0 / 1620.0;
const SY: f32 = 480.0 / 1080.0;
const INK: Color32 = Color32::from_rgb(0x17, 0x17, 0x17);
const WHITE: Color32 = Color32::WHITE;
const WEEKEND: Color32 = Color32::from_rgb(253, 233, 119);
const MAP_TEMP: Color32 = Color32::from_rgb(0xd4, 0xd4, 0x00);
const NAVY: Color32 = Color32::from_rgb(0, 19, 58);
const TIME_TEXT: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xe6);
const TEMP_TAB_TEXT: Color32 = Color32::from_rgb(0x00, 0x13, 0x3a);
/// Lower display line: 3.667 s per reading, crawl at 185 px/s on the 1620 frame (intellistar-1 js/ldl.js).
const LDL_SECS: f64 = 3.667;
const CRAWL_SPEED: f64 = 185.0 * 640.0 / 1620.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Screen {
    Bulletin,
    Current,
    Nearby(usize),
    MapCurrent,
    RegionalRadar,
    LocalRadar,
    Almanac,
    Outdoor,
    Daypart,
    MapForecast(usize),
    LocalForecast(usize),
    Week,
}

use Screen::*;

/// The flavors (intellistar-1 js/extras.js slideFlavors, first of each kind), chosen by
/// length and by whether there are warnings (bulletin) and rain is likely (precip, > 15 %).
/// Air quality is left out: the NWS feeds have no air-quality forecast.
fn flavor(length: &str, bulletin: bool, precip: bool) -> Vec<(Screen, f64)> {
    let lf = |n: usize, s: f64| (0..n).map(move |i| (LocalForecast(i), s));
    let mf = |n: usize, s: f64| (0..n).map(move |i| (MapForecast(i), s));
    let nb = || [(Nearby(0), 6.0), (Nearby(1), 6.0)];
    let mut v: Vec<(Screen, f64)> = Vec::new();
    match (length, bulletin, precip) {
        ("60", false, false) => {
            v.extend([(Current, 7.5), (MapCurrent, 7.5), (RegionalRadar, 7.5), (Almanac, 7.5)]);
            v.extend(lf(3, 7.5));
            v.push((Week, 7.5));
        }
        ("60", true, false) => {
            v.extend([(Bulletin, 7.5), (Current, 7.5), (MapCurrent, 7.5), (RegionalRadar, 7.5)]);
            v.extend(lf(3, 7.5));
            v.push((Week, 7.5));
        }
        ("60", false, true) => {
            v.extend([(Current, 8.0), (RegionalRadar, 8.0), (LocalRadar, 12.0), (Daypart, 8.0)]);
            v.extend(mf(2, 8.0));
            v.push((Week, 8.0));
        }
        ("60", true, true) => {
            v.extend([(Bulletin, 7.0), (Current, 7.0), (RegionalRadar, 7.0), (LocalRadar, 11.0)]);
            v.extend(lf(3, 7.0));
            v.push((Week, 7.0));
        }
        ("90", false, false) => {
            v.extend([(Current, 8.0), (MapCurrent, 8.0), (RegionalRadar, 8.0), (Almanac, 8.0), (Daypart, 8.0)]);
            v.extend(mf(2, 8.0));
            v.extend(lf(4, 7.5));
            v.push((Week, 12.0));
        }
        ("90", true, false) => {
            v.extend([(Bulletin, 8.0), (Current, 8.0)]);
            v.extend(nb());
            v.extend([(RegionalRadar, 8.0), (Daypart, 8.0)]);
            v.extend(mf(1, 8.0));
            v.extend(lf(4, 7.5));
            v.push((Week, 8.0));
        }
        ("90", false, true) => {
            v.push((Current, 8.0));
            v.extend(nb());
            v.extend([(RegionalRadar, 8.0), (LocalRadar, 12.0), (Almanac, 8.0)]);
            v.extend(mf(1, 8.0));
            v.extend(lf(3, 8.666));
            v.push((Week, 8.0));
        }
        ("90", true, true) => {
            v.extend([(Bulletin, 8.0), (Current, 8.0), (MapCurrent, 8.0), (RegionalRadar, 8.0), (LocalRadar, 12.0), (Daypart, 8.0)]);
            v.extend(lf(4, 7.5));
            v.push((Week, 8.0));
        }
        (_, false, false) => {
            v.push((Current, 8.0));
            v.extend(nb());
            v.extend([(MapCurrent, 8.0), (RegionalRadar, 8.0), (Almanac, 8.0), (Outdoor, 8.0), (Daypart, 8.0)]);
            v.extend(mf(2, 7.0));
            v.extend(lf(4, 7.5));
            v.push((Week, 8.0));
        }
        (_, true, false) => {
            v.extend([(Bulletin, 8.0), (Current, 8.0)]);
            v.extend(nb());
            v.extend([(MapCurrent, 8.0), (RegionalRadar, 8.0), (Almanac, 8.0), (Daypart, 8.0)]);
            v.extend(mf(2, 7.0));
            v.extend(lf(4, 7.5));
            v.push((Week, 8.0));
        }
        (_, false, true) => {
            v.push((Current, 8.0));
            v.extend(nb());
            v.extend([(RegionalRadar, 8.0), (LocalRadar, 12.0), (Almanac, 8.0), (Daypart, 8.0)]);
            v.extend(mf(2, 8.0));
            v.extend(lf(4, 8.0));
            v.push((Week, 8.0));
        }
        (_, true, true) => {
            v.extend([(Bulletin, 8.0), (Current, 8.0)]);
            v.extend(nb());
            v.extend([(RegionalRadar, 8.0), (LocalRadar, 12.0), (Almanac, 8.0), (Daypart, 8.0)]);
            v.extend(mf(1, 8.0));
            v.extend(lf(4, 8.0));
            v.push((Week, 8.0));
        }
    }
    v
}

/// The flavor as a letter: D (60 s), K (90 s) or M (120 s); older settings saved the seconds.
pub fn flavor_letter(saved: &str) -> &'static str {
    match saved {
        "D" | "60" => "D",
        "K" | "90" => "K",
        _ => "M",
    }
}

pub fn screens(wx: &Weather, flavor_saved: &str, radar: bool) -> Vec<(Screen, f64)> {
    let length = match flavor_letter(flavor_saved) {
        "D" => "60",
        "K" => "90",
        _ => "120",
    };
    let bulletin = !wx.alerts.is_empty();
    let precip = wx.periods.first().and_then(|p| p.pop).map(|p| p > 15).unwrap_or(false);
    let periods = wx.periods.len().max(1);
    let nearby_pages = simxl::nearby_cities(wx).len().div_ceil(4).max(1);
    flavor(length, bulletin, precip)
        .into_iter()
        .filter(|(s, _)| radar || !matches!(s, RegionalRadar | LocalRadar))
        .filter(|(s, _)| !matches!(s, LocalForecast(i) if *i >= periods))
        .filter(|(s, _)| !matches!(s, Nearby(i) if *i >= nearby_pages))
        .collect()
}

// ---------------------------------------------------------------- fonts

#[derive(Clone, Copy)]
pub enum Face {
    Black,
    BlackCn,
    Bold,
    BoldCn,
    Regular,
    Italic,
    Neue,
    HelvBlack,
    HelvCn,
}

const FACES: [(&str, &str, &str); 9] = [
    ("isblack", "Interstate-Black", "ariblk.ttf"),
    ("isblackcn", "Interstate-BlackCondensed", "arialbd.ttf"),
    ("isbold", "Interstate-Bold", "arialbd.ttf"),
    ("isboldcn", "Interstate-BoldCondensed", "arialnb.ttf"),
    ("isreg", "Interstate-Regular", "arial.ttf"),
    ("isital", "Interstate-BoldItalic", "arialbi.ttf"),
    ("isneue", "HelveticaNeue-Bold", "arialbd.ttf"),
    ("ishelvblack", "helveticablackoriginal_bold", "ariblk.ttf"),
    ("ishelvcn", "Helvetica-Condensed-Bold", "arialnb.ttf"),
];

/// Registers the IntelliSTAR faces from the datapack's intellistar/fonts, else Windows' Arial.
pub fn add_fonts(defs: &mut egui::FontDefinitions, pack: &mut dyn FnMut(&str) -> Option<Vec<u8>>) {
    let windows = std::env::var("WINDIR").map(|w| PathBuf::from(w).join("Fonts")).unwrap_or_else(|_| PathBuf::from("C:/Windows/Fonts"));
    for (family, stem, system) in FACES {
        let found = pack(&format!("intellistar/fonts/{stem}"))
            .or_else(|| std::fs::read(windows.join(system)).ok())
            .or_else(|| std::fs::read(windows.join("arialbd.ttf")).ok());
        let name = match found {
            Some(bytes) => {
                let key = format!("{family}-data");
                defs.font_data.insert(key.clone(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
                key
            }
            None => "Ubuntu-Light".to_string(),
        };
        defs.families.insert(FontFamily::Name(family.into()), vec![name]);
    }
}

fn font(face: Face, size: f32, s: f32) -> FontId {
    let name = match face {
        Face::Black => "isblack",
        Face::BlackCn => "isblackcn",
        Face::Bold => "isbold",
        Face::BoldCn => "isboldcn",
        Face::Regular => "isreg",
        Face::Italic => "isital",
        Face::Neue => "isneue",
        Face::HelvBlack => "ishelvblack",
        Face::HelvCn => "ishelvcn",
    };
    FontId::new(size * SY * s, FontFamily::Name(name.into()))
}

/// Text at IntelliSTAR frame coordinates (1620 x 1080); `size` in frame pixels.
#[allow(clippy::too_many_arguments)]
fn text(c: &Canvas, s: &str, x: f32, y: f32, size: f32, face: Face, color: Color32, align: Align2, shadow: bool) {
    let id = font(face, size, c.s);
    let at = c.pt(x * SX, y * SY);
    if shadow {
        c.p.text(at + egui::vec2(1.5, 1.5) * c.s, align, s, id.clone(), Color32::from_black_alpha(190));
    }
    c.p.text(at, align, s, id, color);
}

fn width(c: &Canvas, s: &str, size: f32, face: Face) -> f32 {
    let id = font(face, size, c.s);
    c.p.ctx().fonts(|f| f.layout_no_wrap(s.to_string(), id, WHITE).size().x) / c.s / SX
}

fn wrap_px(c: &Canvas, s: &str, max: f32, size: f32, face: Face) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        let cand = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if !line.is_empty() && width(c, &cand, size, face) > max {
            lines.push(std::mem::replace(&mut line, word.to_string()));
        } else {
            line = cand;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

// ---------------------------------------------------------------- pictures

/// An animation laid out as a grid of frames in one texture.
pub struct Anim {
    tex: TextureHandle,
    frames: usize,
    cols: usize,
    rows: usize,
    frame_secs: f64,
}

/// All frames of a PNG/APNG or (animated) WebP, at most `max` of them, with each frame's delay.
fn decode(bytes: Vec<u8>, max: usize) -> Option<Vec<(image::RgbaImage, f64)>> {
    let to_secs = |d: image::Delay| {
        let (n, den) = d.numer_denom_ms();
        if den == 0 { 0.1 } else { n as f64 / den as f64 / 1000.0 }
    };
    let all: Vec<(image::RgbaImage, f64)> = if bytes.starts_with(b"RIFF") {
        let dec = image::codecs::webp::WebPDecoder::new(std::io::Cursor::new(bytes)).ok()?;
        if dec.has_animation() {
            dec.into_frames().collect_frames().ok()?.into_iter().map(|f| (f.buffer().clone(), to_secs(f.delay()))).collect()
        } else {
            vec![(image::DynamicImage::from_decoder(dec).ok()?.to_rgba8(), 0.1)]
        }
    } else {
        let dec = image::codecs::png::PngDecoder::new(std::io::Cursor::new(bytes)).ok()?;
        if dec.is_apng().ok()? {
            dec.apng().ok()?.into_frames().collect_frames().ok()?.into_iter().map(|f| (f.buffer().clone(), to_secs(f.delay()))).collect()
        } else {
            vec![(image::DynamicImage::from_decoder(dec).ok()?.to_rgba8(), 0.1)]
        }
    };
    if all.is_empty() {
        return None;
    }
    if all.len() <= max {
        return Some(all);
    }
    // Keep every k-th frame and stretch its delay to match.
    let k = all.len().div_ceil(max);
    Some(all.iter().step_by(k).map(|(f, s)| (f.clone(), s * k as f64)).collect())
}

#[derive(Default)]
pub struct IsAssets {
    pack: Vec<PathBuf>,
    zip: Vec<crate::assets::Archive>,
    dir: Option<PathBuf>,
    looked: bool,
    anims: HashMap<String, Option<Rc<Anim>>>,
    /// Graphics version: 2007 (blue text, black bar), 2008 (black bar), 2009 (blue bar),
    /// 2010 (blue bar, 2010 icons).
    version: u16,
}

/// Box text in 2007 (intellistar-1 settings.js versionsChanger).
const INK_2007: Color32 = Color32::from_rgb(0x30, 0x49, 0x76);

impl IsAssets {
    pub fn set_version(&mut self, v: &str) {
        self.version = v.parse().unwrap_or(2009);
    }

    pub(crate) fn version(&self) -> u16 {
        if self.version == 0 { 2009 } else { self.version }
    }

    pub fn ink(&self) -> Color32 {
        if self.version() == 2007 { INK_2007 } else { INK }
    }

    fn icon_set(&self) -> &'static str {
        if self.version() >= 2010 { "2010" } else { "2007" }
    }

    /// Uses the datapacks in use (every zip the app opened).
    pub fn set_pack(&mut self, paths: &[PathBuf]) {
        if self.pack.as_slice() != paths {
            self.pack = paths.to_vec();
            self.zip = paths.iter().filter_map(|p| crate::assets::open_reader(p)).filter_map(|f| zip::ZipArchive::new(f).ok()).collect();
            self.anims.clear();
        }
    }

    /// One file of the datapack (e.g. "intellistar/boxes/current_box.png"), else from its source folder.
    fn read(&mut self, rel: &str) -> Option<Vec<u8>> {
        for z in &mut self.zip {
            if let Ok(mut f) = z.by_name(rel) {
                let mut v = Vec::new();
                std::io::Read::read_to_end(&mut f, &mut v).ok()?;
                return Some(v);
            }
        }
        if !self.looked {
            self.looked = true;
            self.dir = crate::assets::pack_source_dir();
        }
        std::fs::read(self.dir.as_ref()?.join(rel)).ok()
    }

    fn anim(&mut self, ctx: &Context, rel: &str, max_frames: usize) -> Option<Rc<Anim>> {
        if !self.anims.contains_key(rel) {
            let a = self.read(rel).and_then(|b| decode(b, max_frames)).and_then(|list| {
                let (w, h) = list.first()?.0.dimensions();
                let n = list.len();
                let cols = (n as f64).sqrt().ceil() as usize;
                let rows = n.div_ceil(cols);
                let mut sheet = image::RgbaImage::new(w * cols as u32, h * rows as u32);
                for (i, (f, _)) in list.iter().enumerate() {
                    image::imageops::overlay(&mut sheet, f, ((i % cols) as u32 * w) as i64, ((i / cols) as u32 * h) as i64);
                }
                let secs = list.iter().map(|f| f.1).sum::<f64>() / n as f64;
                let img = ColorImage::from_rgba_unmultiplied([sheet.width() as usize, sheet.height() as usize], sheet.as_raw());
                Some(Rc::new(Anim { tex: ctx.load_texture(format!("is-{rel}"), img, TextureOptions::LINEAR), frames: n, cols, rows, frame_secs: secs.max(0.02) }))
            });
            self.anims.insert(rel.to_string(), a);
        }
        self.anims.get(rel).cloned().flatten()
    }
}

/// Draws a picture (animated or not) into a frame-coordinate box; `hold_last` stops on the final frame.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pic(c: &Canvas, a: &mut IsAssets, ctx: &Context, rel: &str, x: f32, y: f32, w: f32, h: f32, t: f64, max_frames: usize) {
    try_pic(c, a, ctx, rel, x, y, w, h, t, max_frames);
}

/// A picture's size in pixels (one frame), if it's in the datapack.
pub(crate) fn pic_size(a: &mut IsAssets, ctx: &Context, rel: &str) -> Option<(f32, f32)> {
    let an = a.anim(ctx, rel, 1)?;
    let s = an.tex.size();
    Some((s[0] as f32 / an.cols as f32, s[1] as f32 / an.rows as f32))
}

/// Like `pic`, but says whether the picture was there to draw.
#[allow(clippy::too_many_arguments)]
pub(crate) fn try_pic(c: &Canvas, a: &mut IsAssets, ctx: &Context, rel: &str, x: f32, y: f32, w: f32, h: f32, t: f64, max_frames: usize) -> bool {
    let Some(an) = a.anim(ctx, rel, max_frames) else { return false };
    let i = ((t / an.frame_secs) as usize) % an.frames;
    let (cx, cy) = ((i % an.cols) as f32, (i / an.cols) as f32);
    let uv = Rect::from_min_max(
        Pos2::new(cx / an.cols as f32, cy / an.rows as f32),
        Pos2::new((cx + 1.0) / an.cols as f32, (cy + 1.0) / an.rows as f32),
    );
    c.img_uv(&an.tex, x * SX, y * SY, w * SX, h * SY, uv);
    true
}

/// An IntelliSTAR weather icon (2007 set, animated), by NWS condition.
#[allow(clippy::too_many_arguments)]
fn wx_icon(c: &Canvas, a: &mut IsAssets, ctx: &Context, code: &str, desc: &str, day: bool, x: f32, y: f32, w: f32, h: f32, t: f64) {
    let mut name = simxl::icon_name(code, desc, day);
    // Names the 2007 set spells differently or lacks.
    name = match name {
        "SctTs" | "IsoTs" => "SctTs",
        "NIsoTs" => "NSctTs",
        "StrTs" => "Ts",
        "Blizz" => "BlowSn",
        "Hot" => "Sun",
        "Frigid" => "Sun",
        "Dust" if a.icon_set() == "2010" => "Dust",
        "Dust" | "NHaze" => "Haze",
        "SnSlt" | "Slt" => "Slt",
        "RaFrzRa" | "SnFrzRa" => "FrzRa",
        n => n,
    };
    let rel = format!("intellistar/icons/{}/large/{name}.webp", a.icon_set());
    pic(c, a, ctx, &rel, x, y, w, h, t, 40);
}

/// The local-forecast animation that matches a forecast.
fn lf_movie(code: &str, desc: &str, day: bool) -> &'static str {
    let d = desc.to_lowercase();
    let night = !day;
    match code {
        "skc" | "few" => "clear",
        "sct" => if night { "partly_cloudy_night" } else { "partly_cloudy" },
        "bkn" => if night { "mostly_cloudy_night" } else { "mostly_cloudy" },
        "ovc" => "cloudy",
        "fog" | "haze" | "smoke" | "dust" => "fog",
        "tsra" => "thunderstorms",
        "tsra_sct" | "tsra_hi" => if night { "isolated_thunderstorms_night" } else { "isolated_thunderstorms" },
        "snow" => if d.contains("heavy") { "heavy_snow" } else { "light_snow" },
        "blizzard" => "windy_snow",
        "rain_snow" => "rain_snow",
        "fzra" | "rain_fzra" | "snow_fzra" => "freezing_rain",
        "sleet" | "rain_sleet" | "snow_sleet" => "wintry_mix",
        "rain" | "rain_showers" | "rain_showers_hi" => if d.contains("heavy") { "heavy_rain" } else { "light_rain" },
        c if c.starts_with("wind") => "windy",
        _ if d.contains("sunny") || d.contains("clear") => "sunny",
        _ => "partly_cloudy",
    }
}

// ---------------------------------------------------------------- frame

/// The sky background, a slide's header text and its box.
fn frame(c: &Canvas, a: &mut IsAssets, ctx: &Context, header: &str, boxname: Option<&str>) {
    pic(c, a, ctx, "intellistar/domestic.png", 0.0, 0.0, 1620.0, 1080.0, 0.0, 1);
    if let Some(b) = boxname {
        pic(c, a, ctx, &format!("intellistar/boxes/{b}.png"), 113.4, 172.8, 1397.25, 681.75, 0.0, 1);
    }
    text(c, header, 144.0, 78.0, 72.0, Face::Bold, WHITE, Align2::LEFT_TOP, true);
}

#[allow(clippy::too_many_arguments)]
pub fn draw(c: &Canvas, ctx: &Context, a: &mut IsAssets, screen: Screen, t: f64, since_start: f64, wx: &Weather, profile: &Profile, tz: &Zone, map_origin: Option<(f64, f64)>) {
    let city = profile.home.as_ref().map(|h| h.name.clone()).unwrap_or_default();
    match screen {
        Bulletin => draw_bulletin(c, a, ctx, wx),
        Current => draw_current(c, a, ctx, wx, &city, t),
        Nearby(p) => draw_nearby(c, a, ctx, wx, p, t),
        MapCurrent | MapForecast(_) => draw_map(c, a, ctx, wx, tz, screen, map_origin, t),
        RegionalRadar | LocalRadar => draw_radar_banner(c, a, ctx, screen == LocalRadar),
        Almanac => draw_almanac(c, a, ctx, profile, tz),
        Outdoor => draw_outdoor(c, a, ctx, wx, tz, t),
        Daypart => draw_daypart(c, a, ctx, wx, &city, tz, t),
        LocalForecast(i) => draw_lf(c, a, ctx, wx, &city, i, t),
        Week => draw_week(c, a, ctx, wx, &city, tz, t),
    }
    draw_ldl(c, a, ctx, wx, profile, tz, since_start);
}

fn draw_current(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, city: &str, t: f64) {
    frame(c, a, ctx, "Now", Some("current_box"));
    text(c, city, 140.0, 184.0, 52.0, Face::Bold, WHITE, Align2::LEFT_TOP, true);
    let Some(o) = &wx.cc else {
        text(c, "No Report Available", 810.0, 500.0, 60.0, Face::Bold, a.ink(), Align2::CENTER_TOP, false);
        return;
    };
    wx_icon(c, a, ctx, &o.icon, &o.text, o.is_day, 222.0, 270.0, 285.0, 256.0, t);
    for (j, l) in wrap_px(c, &o.text, 320.0, 54.0, Face::Bold).iter().take(2).enumerate() {
        text(c, l, 358.0, 525.0 + j as f32 * 70.0, 54.0, Face::Bold, a.ink(), Align2::CENTER_TOP, false);
    }
    text(c, &format!("{}°", fmt_temp(o.temp_f)), 360.0, 700.0, 141.0, Face::BlackCn, a.ink(), Align2::CENTER_TOP, false);
    let mut rows = vec![
        ("Humidity", o.rh.map(|h| format!("{}%", h.round() as i64)).unwrap_or("N/A".into())),
        ("Dew Point", format!("{}°", fmt_temp(o.dew_f))),
        ("Pressure", o.pressure_in.map(|p| format!("{p:.2} {}", o.trend)).unwrap_or("N/A".into())),
        ("Visibility", simxl::visibility(o)),
        ("Wind", simxl::wind(o)),
        ("Gusts", simxl::gusts(o)),
    ];
    if let Some((label, v)) = simxl::feels_like(o) {
        rows.push((label, format!("{v}°")));
    }
    for (i, (label, value)) in rows.iter().enumerate() {
        let y = 250.0 + i as f32 * 90.5;
        text(c, label, 953.0, y + 12.0, 46.0, Face::Regular, a.ink(), Align2::RIGHT_TOP, false);
        text(c, value, 1018.0, y, 60.0, Face::Black, a.ink(), Align2::LEFT_TOP, false);
    }
}

fn draw_nearby(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, page: usize, t: f64) {
    frame(c, a, ctx, "Now", Some("local_obs_box"));
    text(c, "Temp", 870.0, 191.0, 36.0, Face::Bold, a.ink(), Align2::CENTER_TOP, false);
    text(c, "Wind", 1360.0, 191.0, 36.0, Face::Bold, a.ink(), Align2::CENTER_TOP, false);
    let cities = simxl::nearby_cities(wx);
    if cities.is_empty() {
        text(c, "No Report Available", 810.0, 500.0, 60.0, Face::Bold, a.ink(), Align2::CENTER_TOP, false);
    }
    for (i, (name, o)) in cities.iter().skip(page * 4).take(4).enumerate() {
        let y = 245.0 + i as f32 * 157.0;
        // The name ends before the temperature, right-aligned at 870.
        let size = { let w = width(c, &name, 64.0, Face::Bold); if w > 580.0 { (64.0 * 580.0 / w).max(52.0) } else { 64.0 } };
        let name = crate::sim::fit_to(&name, 580.0, &|t| width(c, t, size, Face::Bold));
        text(c, &name, 137.0, y + 34.0 + (64.0 - size) * 0.4, size, Face::Bold, a.ink(), Align2::LEFT_TOP, false);
        text(c, &format!("{}°", fmt_temp(o.temp_f)), 870.0, y + 20.0, 80.0, Face::BlackCn, a.ink(), Align2::RIGHT_TOP, false);
        wx_icon(c, a, ctx, &o.icon, &o.text, o.is_day, 925.0, y + 13.0, 142.0, 128.0, t);
        text(c, &simxl::wind(o), 1360.0, y + 34.0, 64.0, Face::BlackCn, a.ink(), Align2::CENTER_TOP, false);
    }
}

fn draw_bulletin(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather) {
    frame(c, a, ctx, "Weather Bulletin", Some("nws_headlines_box"));
    pic(c, a, ctx, "intellistar/noaaLogo.png", 133.0, 186.0, 128.0, 128.0, 0.0, 1);
    text(c, "National Weather Service", 280.0, 200.0, 36.0, Face::Bold, a.ink(), Align2::LEFT_TOP, false);
    let mut y = 330.0;
    for al in &wx.alerts {
        for l in wrap_px(c, &al.event.to_uppercase(), 1300.0, 66.0, Face::Black).iter().chain(wrap_px(c, &al.headline, 1300.0, 50.0, Face::Regular).iter()) {
            if y > 800.0 {
                return;
            }
            let big = l.chars().all(|ch| !ch.is_lowercase());
            text(c, l, 139.0, y, if big { 66.0 } else { 50.0 }, if big { Face::Black } else { Face::Regular }, a.ink(), Align2::LEFT_TOP, false);
            y += if big { 75.0 } else { 60.0 };
        }
        y += 20.0;
    }
}

/// Regional map (the 4000's map tiles, drawn by the caller) with IntelliSTAR city labels.
#[allow(clippy::too_many_arguments)]
fn draw_map(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, tz: &Zone, screen: Screen, origin: Option<(f64, f64)>, t: f64) {
    let (header, day) = match screen {
        MapForecast(i) => {
            let p = wx.regional.iter().find_map(|r| r.periods.iter().filter(|p| p.is_day).nth(i));
            (p.and_then(|p| p.start).map(|s| format!("{}'s Forecast", tz.fmt(s, "%a"))).unwrap_or("Forecast".into()), Some(i))
        }
        _ => ("Now".to_string(), None),
    };
    pic(c, a, ctx, "intellistar/boxes/map_banner.png", 117.5, 62.0, 1505.25, 105.0, 0.0, 1);
    text(c, &header, 138.0, 72.0, 80.5, Face::Bold, WHITE, Align2::LEFT_TOP, true);
    let Some((ox, oy)) = origin else { return };
    let atlas = maps::REGIONAL;
    let (vw, vh) = MAP_VIEW;
    for r in &wx.regional {
        let (x, y) = atlas.to_px(r.place.lat, r.place.lon);
        if x < ox || y < oy || x > ox + vw || y > oy + vh {
            continue;
        }
        let (fx, fy) = (((x - ox) / vw * 1620.0) as f32, ((y - oy) / vh * 1080.0) as f32);
        let (icon, desc, isday, temp) = match day {
            Some(i) => match r.periods.iter().filter(|p| p.is_day).nth(i) {
                Some(p) => (p.icon.clone(), p.short.clone(), true, p.temp.map(|v| v as f64)),
                None => continue,
            },
            None => match &r.obs {
                Some(o) => (o.icon.clone(), o.text.clone(), o.is_day, o.temp_f),
                None => continue,
            },
        };
        text(c, &r.place.name, fx, fy - 100.0, 44.0, Face::Bold, WHITE, Align2::CENTER_TOP, true);
        wx_icon(c, a, ctx, &icon, &desc, isday, fx - 125.0, fy - 50.0, 130.0, 116.0, t);
        text(c, &fmt_temp(temp), fx + 20.0, fy - 40.0, 86.0, Face::BlackCn, MAP_TEMP, Align2::LEFT_TOP, true);
    }
}

fn draw_radar_banner(c: &Canvas, a: &mut IsAssets, ctx: &Context, local: bool) {
    pic(c, a, ctx, "intellistar/boxes/radar_banner.png", 108.0, 68.0, 1512.0, 160.0, 0.0, 1);
    text(c, if local { "Local Doppler" } else { "Regional Doppler" }, 164.0, 78.0, 72.0, Face::Bold, WHITE, Align2::LEFT_TOP, true);
    text(c, "3 Hour Loop", 878.0, 107.0, 44.0, Face::Italic, a.ink(), Align2::LEFT_TOP, false);
    pic(c, a, ctx, "intellistar/radarLegend.png", 146.0, 178.0, 169.0 * 2.0, 27.0 * 2.0, 0.0, 1);
}

fn draw_almanac(c: &Canvas, a: &mut IsAssets, ctx: &Context, profile: &Profile, tz: &Zone) {
    frame(c, a, ctx, "Almanac", Some("alm_moons_box"));
    let Some(home) = &profile.home else { return };
    let today = tz.date(Utc::now());
    text(c, "Sunrise", 335.0, 264.0, 48.0, Face::Regular, a.ink(), Align2::LEFT_TOP, false);
    text(c, "Sunset", 335.0, 355.0, 48.0, Face::Regular, a.ink(), Align2::LEFT_TOP, false);
    for (i, d) in [today, today + Duration::days(1)].iter().enumerate() {
        let x = [860.0, 1236.0][i];
        text(c, &d.format("%A").to_string(), x, 192.0, 45.0, Face::Bold, a.ink(), Align2::CENTER_TOP, false);
        if let Some((r, s)) = astro::sun_times(*d, home.lat, home.lon) {
            text(c, tz.fmt(r, "%l:%M %P").trim(), x, 258.0, 60.0, Face::Black, a.ink(), Align2::CENTER_TOP, false);
            text(c, tz.fmt(s, "%l:%M %P").trim(), x, 349.0, 60.0, Face::Black, a.ink(), Align2::CENTER_TOP, false);
        }
    }
    text(c, "Moon Phases", 138.0, 470.0, 52.0, Face::Bold, a.ink(), Align2::LEFT_TOP, false);
    for (i, (phase, when)) in astro::next_phases(Utc::now()).iter().enumerate() {
        let cx = 330.0 + i as f32 * 320.0;
        text(c, phase.label(), cx, 540.0, 46.0, Face::Bold, a.ink(), Align2::CENTER_TOP, false);
        pic(c, a, ctx, &format!("xl/moon/{}.png", phase.label()), cx - 70.0, 600.0, 140.0, 140.0, 0.0, 1);
        text(c, &tz.fmt(*when, "%b %e").replace("  ", " "), cx, 755.0, 48.0, Face::Black, a.ink(), Align2::CENTER_TOP, false);
    }
}

/// Outdoor activity: the next afternoon hour's weather, from the NWS hourly forecast.
fn draw_outdoor(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, tz: &Zone, t: f64) {
    pic(c, a, ctx, "intellistar/domestic.png", 0.0, 0.0, 1620.0, 1080.0, 0.0, 1);
    pic(c, a, ctx, "intellistar/boxes/outdoor_activity_box.png", 108.5, 183.6, 1028.25, 677.25, 0.0, 1);
    pic(c, a, ctx, "intellistar/outdoorActivity1.png", 1050.0, -21.6, 620.0, 970.0, 0.0, 1);
    text(c, "Outdoor Activity", 288.0, 78.0, 72.0, Face::Bold, WHITE, Align2::LEFT_TOP, true);
    let p = wx.hourly.iter().find(|p| p.start.map(|s| tz.hour(s) == 15 && s > Utc::now()).unwrap_or(false));
    let Some(p) = p else {
        text(c, "No Report Available", 615.0, 500.0, 60.0, Face::Bold, a.ink(), Align2::CENTER_TOP, false);
        return;
    };
    let when = p.start.map(|s| tz.fmt(s, "%A %l %p").replace("  ", " ")).unwrap_or_default();
    text(c, &when, 616.0, 194.0, 74.0, Face::Bold, a.ink(), Align2::CENTER_TOP, false);
    text(c, &format!("{}°", p.temp.map(|t| t.to_string()).unwrap_or("--".into())), 546.0, 351.0, 160.0, Face::Black, a.ink(), Align2::RIGHT_TOP, false);
    wx_icon(c, a, ctx, &p.icon, &p.short, p.is_day, 584.0, 280.0, 306.0, 268.0, t);
    text(c, &p.short, 616.0, 547.0, 54.0, Face::Bold, a.ink(), Align2::CENTER_TOP, false);
    text(c, &format!("Wind: {}", p.wind), 616.0, 700.0, 58.0, Face::Regular, a.ink(), Align2::CENTER_TOP, false);
}

fn draw_daypart(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, city: &str, tz: &Zone, t: f64) {
    frame(c, a, ctx, "Daypart Forecast", Some("daypart_box"));
    text(c, city, 140.0, 184.0, 52.0, Face::Bold, WHITE, Align2::LEFT_TOP, true);
    let parts = simxl::dayparts(wx, tz);
    if let Some((_, p)) = parts.first() {
        if let Some(s) = p.start {
            text(c, &tz.fmt(s, "%A"), 1480.0, 190.0, 36.0, Face::Bold, WHITE, Align2::RIGHT_TOP, true);
        }
    }
    let temps: Vec<i64> = parts.iter().filter_map(|(_, p)| p.temp).collect();
    let (lo, hi) = (*temps.iter().min().unwrap_or(&0), *temps.iter().max().unwrap_or(&1));
    for (i, (name, p)) in parts.iter().enumerate() {
        let x = 117.0 + [0.0, 346.0, 695.0, 1040.0][i];
        let cx = x + 172.5;
        text(c, name, cx, 253.0, 60.0, Face::Bold, a.ink(), Align2::CENTER_TOP, false);
        wx_icon(c, a, ctx, &p.icon, &p.short, p.is_day, x + 84.0, 316.0, 172.0, 144.0, t);
        for (j, l) in wrap_px(c, &p.short, 320.0, 44.0, Face::BoldCn).iter().take(2).enumerate() {
            text(c, l, cx, 462.0 + j as f32 * 46.0, 44.0, Face::BoldCn, a.ink(), Align2::CENTER_TOP, false);
        }
        let k = if hi > lo { (p.temp.unwrap_or(lo) - lo) as f32 / (hi - lo) as f32 } else { 0.5 };
        let bar_h = 60.0 + 110.0 * k;
        c.fill((x + 56.0) * SX, (762.0 - bar_h) * SY, 230.0 * SX, bar_h * SY, Color32::from_rgba_unmultiplied(0x29, 0x5b, 0xa8, 220));
        text(c, &format!("{}°", p.temp.map(|t| t.to_string()).unwrap_or("--".into())), cx, 762.0 - bar_h - 2.0, 88.0, Face::BlackCn, WHITE, Align2::CENTER_TOP, true);
        text(c, &p.wind, cx, 768.0, 50.0, Face::BoldCn, a.ink(), Align2::CENTER_TOP, false);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_lf(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, city: &str, i: usize, t: f64) {
    frame(c, a, ctx, "Local Forecast", Some("text_forecast_box"));
    text(c, city, 137.0, 182.0, 54.0, Face::Bold, WHITE, Align2::LEFT_TOP, true);
    let Some(p) = wx.periods.get(i) else { return };
    let movie = lf_movie(&p.icon, &p.short, p.is_day);
    pic(c, a, ctx, &format!("intellistar/localforecast/{movie}.png"), 1060.0, 278.0, 512.0, 512.0, t, 48);
    let lines = wrap_px(c, &format!("{}...{}", p.name.to_uppercase(), p.detailed), 900.0, 65.0, Face::BoldCn);
    for (j, l) in lines.iter().take(7).enumerate() {
        text(c, l, 137.0, 313.0 + j as f32 * 75.0, 65.0, Face::BoldCn, a.ink(), Align2::LEFT_TOP, false);
    }
}

fn draw_week(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, city: &str, tz: &Zone, t: f64) {
    frame(c, a, ctx, "The Week Ahead", Some("7_day_box"));
    text(c, city, 137.0, 182.0, 54.0, Face::Bold, WHITE, Align2::LEFT_TOP, true);
    for (i, (name, p, low)) in simxl::week(wx, tz).iter().enumerate() {
        let x = 125.0 + i as f32 * 196.0;
        let cx = x + 95.0;
        let weekend = name == "Sat" || name == "Sun";
        if weekend {
            pic(c, a, ctx, "intellistar/weekend_rectangle.png", x, 255.0, 190.0, 50.0, 0.0, 1);
        }
        text(c, &name.to_uppercase(), cx, 256.0, 52.0, Face::Regular, if weekend { WEEKEND } else { a.ink() }, Align2::CENTER_TOP, false);
        wx_icon(c, a, ctx, &p.icon, &p.short, p.is_day, x + 14.0, 318.0, 162.0, 154.0, t);
        for (j, l) in crate::sim::wrap(&simxl::week_text(&p.short), 9).iter().take(2).enumerate() {
            text(c, l, cx, 485.0 + j as f32 * 44.0, 42.0, Face::BoldCn, a.ink(), Align2::CENTER_TOP, false);
        }
        if p.is_day {
            text(c, &p.temp.map(|v| format!("{v}°")).unwrap_or_default(), cx, 600.0, 72.0, Face::BlackCn, a.ink(), Align2::CENTER_TOP, false);
        }
        text(c, &low.map(|v| format!("{v}°")).unwrap_or_default(), cx, 690.0, 60.0, Face::BoldCn, Color32::from_rgb(0x3a, 0x4a, 0x6a), Align2::CENTER_TOP, false);
    }
}

/// Black lower display line (2007-2008, intellistar-1 ldl.js blackLDL and 2008 css): "Currently:"
/// over the city name, then one reading at a time for 6 s, the corner tab switching between
/// time and temperature every 8 s, and the crawl.
#[allow(clippy::too_many_arguments)]
fn draw_ldl_black(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, profile: &Profile, tz: &Zone, t: f64) {
    const ITEM_SECS: f64 = 6.0;
    const TAB_SECS: f64 = 8.0;
    pic(c, a, ctx, "intellistar/LDL.png", 0.0, 802.0, 1620.0, 278.0, 0.0, 1);
    pic(c, a, ctx, "intellistar/twcDomesticLogo.png", 1335.0, 810.0, 213.0, 144.0, 0.0, 1);
    let tab = if (t / TAB_SECS) as u64 % 2 == 0 {
        tz.fmt(Utc::now(), "%l:%M").trim().to_string()
    } else {
        wx.cc.as_ref().map(|o| format!("{}°", fmt_temp(o.temp_f))).unwrap_or_default()
    };
    text(c, &tab, 1134.0, 910.0, 44.0, Face::Bold, INK, Align2::LEFT_TOP, false);
    let mut items: Vec<(String, String)> = Vec::new();
    if let Some(o) = &wx.cc {
        items.push(("TEMP:".into(), format!("{}°", fmt_temp(o.temp_f))));
        items.push(("HUMIDITY:".into(), o.rh.map(|h| format!("{}%", h.round() as i64)).unwrap_or("N/A".into())));
        items.push(("DEWPOINT:".into(), format!("{}°", fmt_temp(o.dew_f))));
        items.push(("PRESSURE:".into(), o.pressure_in.map(|p| format!("{p:.2}")).unwrap_or("N/A".into())));
        items.push(("VISIBILITY:".into(), simxl::visibility(o).replace(" mi", " MI")));
        items.push(("WIND:".into(), simxl::wind(o).to_uppercase()));
    }
    let crawl = if profile.crawl_enabled { profile.crawl.iter().find(|m| !m.trim().is_empty()).cloned() } else { None };
    let crawl_w = crawl.as_ref().map(|m| width(c, m, 56.0, Face::Neue) * SX).unwrap_or(0.0) as f64;
    let crawl_secs = if crawl.is_some() { (crawl_w + 640.0) / CRAWL_SPEED } else { 0.0 };
    let obs_secs = items.len() as f64 * ITEM_SECS;
    let cycle = obs_secs + crawl_secs;
    if cycle <= 0.0 {
        return;
    }
    let pos = t % cycle;
    if pos < obs_secs {
        text(c, "Currently:", 122.0, 917.0, 36.0, Face::Bold, Color32::from_rgb(0x79, 0xba, 0xf2), Align2::LEFT_TOP, false);
        text(c, &profile.ldl_name(), 118.0, 954.0, 56.0, Face::Neue, WHITE, Align2::LEFT_TOP, true);
        let (head, value) = &items[(pos / ITEM_SECS) as usize];
        if let Some(o) = &wx.cc {
            wx_icon(c, a, ctx, &o.icon, &o.text, o.is_day, 722.0, 910.0, 113.0, 108.0, t);
        }
        text(c, head, 837.0, 968.0, 36.0, Face::Bold, WHITE, Align2::RIGHT_TOP, true);
        text(c, value, 855.0, 955.0, 54.0, Face::BoldCn, WHITE, Align2::LEFT_TOP, true);
    } else if let Some(m) = crawl {
        let moved = ((pos - obs_secs) * CRAWL_SPEED) as f32;
        let clip = c.p.with_clip_rect(c.rect(0.0, 940.0 * SY, 640.0, 140.0 * SY));
        let cc = Canvas { p: &clip, o: c.o, s: c.s };
        text(&cc, &m, 1620.0 - moved / SX, 958.0, 56.0, Face::Neue, WHITE, Align2::LEFT_TOP, true);
    }
}

/// The blue lower display line (2009 look): top bar with time and temperature tabs, then
/// one observation at a time (3.667 s each) and the crawl at 185 px/s.
#[allow(clippy::too_many_arguments)]
fn draw_ldl(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, profile: &Profile, tz: &Zone, t: f64) {
    if a.version() < 2009 {
        draw_ldl_black(c, a, ctx, wx, profile, tz, t);
        return;
    }
    pic(c, a, ctx, "intellistar/blueldl/blueldl.png", 0.0, 945.0, 1620.0, 135.0, 0.0, 1);
    c.fill(-5.0 * SX, 908.0 * SY, 1285.0 * SX, 41.0 * SY, NAVY);
    pic(c, a, ctx, "intellistar/blueldl/Top.png", -5.0, 908.0, 1285.0, 41.0, 0.0, 1);
    pic(c, a, ctx, "intellistar/blueldl/Time.png", 1030.0, 909.0, 130.0, 40.0, 0.0, 1);
    pic(c, a, ctx, "intellistar/blueldl/Temp.png", 1182.0, 908.0, 135.0, 41.0, 0.0, 1);
    // Network logo to the right of the temperature tab (placement estimated).
    pic(c, a, ctx, "intellistar/twcDomesticLogo.png", 1335.0, 810.0, 213.0, 144.0, 0.0, 1);
    let now = Utc::now();
    text(c, tz.fmt(now, "%l:%M").trim(), 1095.0, 909.0, 40.0, Face::HelvBlack, TIME_TEXT, Align2::CENTER_TOP, false);
    if let Some(o) = &wx.cc {
        text(c, &format!("{}°", fmt_temp(o.temp_f)), 1250.0, 905.0, 40.0, Face::HelvBlack, TEMP_TAB_TEXT, Align2::CENTER_TOP, false);
    }
    let name = profile.ldl_name();
    let mut items: Vec<String> = Vec::new();
    if let Some(o) = &wx.cc {
        items.push(format!("{}°  {}", fmt_temp(o.temp_f), o.text));
        items.push(format!("Humidity  {}", o.rh.map(|h| format!("{}%", h.round() as i64)).unwrap_or("N/A".into())));
        items.push(format!("Dew Point  {}°", fmt_temp(o.dew_f)));
        items.push(format!("Pressure  {}", o.pressure_in.map(|p| format!("{p:.2} in")).unwrap_or("N/A".into())));
        items.push(format!("Visibility  {}", simxl::visibility(o)));
        items.push(format!("Wind  {}", simxl::wind(o)));
        items.push(format!("Gusts  {}", simxl::gusts(o)));
        if let Some((l, v)) = simxl::feels_like(o) {
            items.push(format!("{l}  {v}°"));
        }
    }
    let crawl = if profile.crawl_enabled { profile.crawl.iter().find(|m| !m.trim().is_empty()).cloned() } else { None };
    let crawl_w = crawl.as_ref().map(|m| width(c, m, 50.0, Face::Neue) * SX).unwrap_or(0.0) as f64;
    let crawl_secs = if crawl.is_some() { 0.5 + (crawl_w + 640.0) / CRAWL_SPEED } else { 0.0 };
    let obs_secs = items.len() as f64 * LDL_SECS;
    let cycle = obs_secs + crawl_secs;
    if cycle <= 0.0 {
        return;
    }
    let pos = t % cycle;
    if pos < obs_secs {
        text(c, &name, 154.0, 985.0, 50.0, Face::Neue, WHITE, Align2::LEFT_TOP, true);
        let nx = 154.0 + width(c, &name, 50.0, Face::Neue) + 50.0;
        text(c, &items[(pos / LDL_SECS) as usize], nx, 983.0, 54.0, Face::HelvBlack, WHITE, Align2::LEFT_TOP, true);
    } else if let Some(m) = crawl {
        let moved = ((pos - obs_secs - 0.5).max(0.0) * CRAWL_SPEED) as f32;
        let x = (125.0 + 1500.0) - moved / SX;
        let clip = c.p.with_clip_rect(c.rect(125.0 * SX, 945.0 * SY, 1495.0 * SX, 135.0 * SY));
        let cc = Canvas { p: &clip, o: c.o, s: c.s };
        text(&cc, &m, x, 985.0, 50.0, Face::Neue, WHITE, Align2::LEFT_TOP, true);
    }
}
