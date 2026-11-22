//! The WeatherSTAR XL personality ("Local On The 8s", 2001-2014), after the layout
//! and timing of MistWeatherMedia/weatherstar-xl (GPL-3.0; its v2 backgrounds, icons
//! and moon pictures ship in assets/xl with that licence). Same NWS data as the rest.

use crate::astro;
use crate::config::Profile;
use crate::nws::{Obs, Period, Weather};
use crate::sim::{fmt_temp, station_label, wrap, Canvas, Zone};
use chrono::{Duration, Utc};
use egui::{Align2, Color32, ColorImage, Context, FontFamily, FontId, Pos2, Rect, TextureHandle, TextureOptions};
use image::AnimationDecoder;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The XL panel is 720 x 480 (non-square pixels); the screen is 640 x 480.
const KX: f32 = 640.0 / 720.0;
const GOLD: Color32 = Color32::from_rgb(0xde, 0xbd, 0x69);
const GREY: Color32 = Color32::from_rgb(0xd4, 0xd4, 0xd4);
const WHITE: Color32 = Color32::WHITE;
const DATE: Color32 = Color32::from_rgb(0xe8, 0xe9, 0xe9);
const WEEKEND_TEXT: Color32 = Color32::from_rgb(0x00, 0x1c, 0xad);
const BAR: Color32 = Color32::from_rgb(0xcf, 0xd2, 0xdd);

/// Timing (weatherstar-xl js/config.js, slides.js, ldl.js).
pub const SLIDE_SECS: f64 = 10.0;
const LDL_SECS: f64 = 8.0;
const LDL_SECS_D: f64 = 7.15;
/// Crawl: 170 px/s on the 1440-wide frame = 75.6 px/s here.
const CRAWL_SPEED: f64 = 170.0 * 640.0 / 1440.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Screen {
    Current,
    Nearby(usize),
    Bulletin,
    Radar,
    Almanac,
    Daypart,
    Desc(usize),
    Week,
}

/// The flavors' page orders (weatherstar-xl js/settings.js setFlavor).
pub fn screens(wx: &Weather, flavor: &str) -> Vec<(Screen, f64)> {
    let nearby = nearby_cities(wx).len().div_ceil(4).clamp(1, 2);
    let mut v = vec![(Screen::Current, SLIDE_SECS)];
    let push_nearby = |v: &mut Vec<(Screen, f64)>| {
        for i in 0..nearby {
            v.push((Screen::Nearby(i), SLIDE_SECS));
        }
    };
    let bulletin = !wx.alerts.is_empty();
    let desc = |v: &mut Vec<(Screen, f64)>| {
        for i in 0..3 {
            v.push((Screen::Desc(i), SLIDE_SECS));
        }
    };
    match flavor {
        "D" => {
            if bulletin {
                v.push((Screen::Bulletin, SLIDE_SECS));
            }
            desc(&mut v);
            v.push((Screen::Week, SLIDE_SECS));
            v.push((Screen::Radar, SLIDE_SECS));
        }
        "K" => {
            push_nearby(&mut v);
            if bulletin {
                v.push((Screen::Bulletin, SLIDE_SECS));
            }
            v.push((Screen::Radar, SLIDE_SECS * 2.0));
            desc(&mut v);
            v.push((Screen::Week, SLIDE_SECS));
        }
        _ => {
            push_nearby(&mut v);
            if bulletin {
                v.push((Screen::Bulletin, SLIDE_SECS));
            }
            v.push((Screen::Radar, SLIDE_SECS * 2.0));
            v.push((Screen::Almanac, SLIDE_SECS));
            v.push((Screen::Daypart, SLIDE_SECS));
            desc(&mut v);
            v.push((Screen::Week, SLIDE_SECS));
        }
    }
    v
}

// ---------------------------------------------------------------- fonts

#[derive(Clone, Copy)]
pub enum Face {
    Bold,
    Medium,
    Cond,
}

const FACES: [(&str, &[&str], &[&str]); 3] = [
    ("xlbold", &["AkzidenzGroteskBE-Bold.ttf", "AG-BoldEx_degree_spaced.ttf"], &["arialbd.ttf"]),
    ("xlmed", &["AkzidenzGroteskBEMediumExtended.otf", "AkzidenzGroteskBE-Md.otf"], &["arial.ttf"]),
    ("xlcond", &["HelveticaNeueLT-BoldCond.otf", "AkzidenzGroteskBE-Cn.ttf"], &["arialnb.ttf", "arialbd.ttf"]),
];

/// Registers the XL faces: the person's XL fonts folder first, then the system's Arial,
/// then egui's own font so the families always exist.
pub fn add_fonts(defs: &mut egui::FontDefinitions, dir: Option<&Path>, pack: &mut dyn FnMut(&str) -> Option<Vec<u8>>) {
    let windows = std::env::var("WINDIR").map(|w| PathBuf::from(w).join("Fonts")).unwrap_or_else(|_| PathBuf::from("C:/Windows/Fonts"));
    for (family, own, system) in FACES {
        // The person's own folder, then the datapack's xl/fonts, then Windows' Arial.
        let found = own
            .iter()
            .find_map(|f| dir.and_then(|d| std::fs::read(d.join(f)).ok()))
            .or_else(|| own.iter().find_map(|f| pack(&format!("xl/fonts/{}", f.rsplit_once('.').map(|(a, _)| a).unwrap_or(f)))))
            .or_else(|| system.iter().find_map(|f| std::fs::read(windows.join(f)).ok()));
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
        Face::Bold => "xlbold",
        Face::Medium => "xlmed",
        Face::Cond => "xlcond",
    };
    FontId::new(size * s, FontFamily::Name(name.into()))
}

/// Draws text at XL panel coordinates (x in 720 units, y in pixels), with the 2 px drop shadow.
#[allow(clippy::too_many_arguments)]
fn text(c: &Canvas, s: &str, x: f32, y: f32, size: f32, face: Face, color: Color32, align: Align2) {
    let id = font(face, size, c.s);
    let at = c.pt(x * KX, y);
    c.p.text(at + egui::vec2(2.0, 2.0) * c.s, align, s, id.clone(), Color32::from_black_alpha(200));
    c.p.text(at, align, s, id, color);
}

fn width(c: &Canvas, s: &str, size: f32, face: Face) -> f32 {
    let id = font(face, size, c.s);
    c.p.ctx().fonts(|f| f.layout_no_wrap(s.to_string(), id, WHITE).size().x) / c.s / KX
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

pub struct Icon {
    tex: TextureHandle,
    frames: usize,
    frame_secs: f64,
}

/// XL pictures and icons, read from the datapack's xl/ folder (or, when the app runs on
/// Data.000 alone, from the datapack's source folder).
#[derive(Default)]
pub struct XlAssets {
    pack: Vec<PathBuf>,
    zip: Vec<crate::assets::Archive>,
    dir: Option<PathBuf>,
    looked: bool,
    backgrounds: HashMap<String, Option<TextureHandle>>,
    icons: HashMap<String, Option<Rc<Icon>>>,
    /// Graphics package ("v1", "v2", "v3"); backgrounds come from its folder, else v2's.
    package: String,
}

fn xl_dir() -> Option<PathBuf> {
    let mut tries = Vec::new();
    if let Ok(p) = std::env::var("WS4000_XL") {
        tries.push(PathBuf::from(p));
    }
    tries.extend(crate::assets::pack_source_dir().map(|d| d.join("xl")));
    tries.into_iter().find(|d| d.join("v2").is_dir())
}

/// All frames of a PNG or APNG, composited, with each frame's delay in seconds.
fn frames(bytes: Vec<u8>) -> Option<Vec<(image::RgbaImage, f64)>> {
    let dec = image::codecs::png::PngDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    if dec.is_apng().ok()? {
        let list = dec.apng().ok()?.into_frames().collect_frames().ok()?;
        Some(
            list.into_iter()
                .map(|f| {
                    let (n, d) = f.delay().numer_denom_ms();
                    let secs = if d == 0 { 0.1 } else { n as f64 / d as f64 / 1000.0 };
                    (f.into_buffer(), secs)
                })
                .collect(),
        )
    } else {
        let img = image::DynamicImage::from_decoder(dec).ok()?.to_rgba8();
        Some(vec![(img, 0.1)])
    }
}

fn color_image(img: &image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

impl XlAssets {
    /// Uses the datapacks in use (every zip the app opened).
    pub fn set_pack(&mut self, paths: &[PathBuf]) {
        if self.pack.as_slice() != paths {
            self.pack = paths.to_vec();
            self.zip = paths.iter().filter_map(|p| crate::assets::open_reader(p)).filter_map(|f| zip::ZipArchive::new(f).ok()).collect();
            self.backgrounds.clear();
            self.icons.clear();
        }
    }

    /// Chooses the graphics package (v1 has only a few backgrounds of its own; the rest are v2's).
    pub fn set_package(&mut self, package: &str) {
        let package = if matches!(package, "v1" | "v2" | "v3") { package } else { "v2" };
        if self.package != package {
            self.package = package.to_string();
            self.backgrounds.clear();
        }
    }

    /// One file of the XL set, `rel` like "icons/Sun.apng".
    fn read(&mut self, rel: &str) -> Option<Vec<u8>> {
        for z in &mut self.zip {
            if let Ok(mut f) = z.by_name(&format!("xl/{rel}")) {
                let mut v = Vec::new();
                std::io::Read::read_to_end(&mut f, &mut v).ok()?;
                return Some(v);
            }
        }
        if !self.looked {
            self.looked = true;
            self.dir = xl_dir();
        }
        std::fs::read(self.dir.as_ref()?.join(rel)).ok()
    }

    /// A background, as it stands once its animation has finished (its last frame).
    fn background(&mut self, ctx: &Context, name: &str) -> Option<TextureHandle> {
        if !self.backgrounds.contains_key(name) {
            let package = if self.package.is_empty() { "v2".to_string() } else { self.package.clone() };
            let bytes = self.read(&format!("{package}/{name}.png")).or_else(|| self.read(&format!("v2/{name}.png")));
            let tex = bytes.and_then(frames).and_then(|f| {
                let (last, _) = f.last()?;
                Some(ctx.load_texture(format!("xl-{name}"), color_image(last), TextureOptions::LINEAR))
            });
            self.backgrounds.insert(name.to_string(), tex);
        }
        self.backgrounds.get(name).cloned().flatten()
    }

    /// An icon (or moon) as one strip of its animation frames.
    fn icon(&mut self, ctx: &Context, rel: &str) -> Option<Rc<Icon>> {
        if !self.icons.contains_key(rel) {
            let icon = self.read(rel).and_then(frames).and_then(|list| {
                let (w, h) = list.first()?.0.dimensions();
                let mut strip = image::RgbaImage::new(w * list.len() as u32, h);
                for (i, (f, _)) in list.iter().enumerate() {
                    image::imageops::overlay(&mut strip, f, (i as u32 * w) as i64, 0);
                }
                let secs = list.iter().map(|f| f.1).sum::<f64>() / list.len() as f64;
                Some(Rc::new(Icon {
                    tex: ctx.load_texture(format!("xl-{rel}"), color_image(&strip), TextureOptions::LINEAR),
                    frames: list.len(),
                    frame_secs: secs.max(0.02),
                }))
            });
            self.icons.insert(rel.to_string(), icon);
        }
        self.icons.get(rel).cloned().flatten()
    }
}

/// XL icon file for an NWS condition code (our own table; the XL project keys icons by
/// another service's codes).
pub(crate) fn icon_name(code: &str, text: &str, day: bool) -> &'static str {
    let dn = |d: &'static str, n: &'static str| if day { d } else { n };
    match code {
        "skc" => dn("Sun", "NClr"),
        "few" => dn("MSun", "NClr"),
        "sct" => dn("DPc", "NPc"),
        "bkn" => dn("DMc", "NMc"),
        "ovc" => "Cld",
        "wind_skc" => dn("SunWnd", "NClrWnd"),
        "wind_few" | "wind_sct" => dn("PcWnd", "NPcWnd"),
        "wind_bkn" => dn("McWnd", "NMcWnd"),
        "wind_ovc" => "CldWnd",
        "snow" => "Sn",
        "blizzard" => "Blizz",
        "rain_snow" => "RaSn",
        "rain_sleet" => "RaSlt",
        "snow_sleet" => "SnSlt",
        "fzra" => "FrzRa",
        "rain_fzra" => "RaFrzRa",
        "snow_fzra" => "SnFrzRa",
        "sleet" => "Slt",
        "rain" => "Ra",
        "rain_showers" => "Sh",
        "rain_showers_hi" => dn("SctSh", "NSctSh"),
        "tsra" => "Ts",
        "tsra_sct" => dn("SctTs", "NSctTs"),
        "tsra_hi" => dn("IsoTs", "NIsoTs"),
        "tornado" | "hurricane" | "tropical_storm" => "StrTs",
        "dust" => "Dust",
        "smoke" => "Smoke",
        "haze" => dn("Haze", "NHaze"),
        "hot" => "Hot",
        "cold" => "Frigid",
        "fog" => "Fog",
        _ => {
            let t = text.to_lowercase();
            if t.contains("thunder") {
                "Ts"
            } else if t.contains("snow") && t.contains("rain") {
                "RaSn"
            } else if t.contains("snow") {
                "Sn"
            } else if t.contains("freezing") {
                "FrzRa"
            } else if t.contains("drizzle") {
                "Drz"
            } else if t.contains("shower") {
                "Sh"
            } else if t.contains("rain") {
                "Ra"
            } else if t.contains("fog") || t.contains("mist") {
                "Fog"
            } else if t.contains("haze") || t.contains("smoke") {
                dn("Haze", "NHaze")
            } else if t.contains("mostly cloudy") {
                dn("DMc", "NMc")
            } else if t.contains("partly") || t.contains("mostly sunny") || t.contains("mostly clear") {
                dn("DPc", "NPc")
            } else if t.contains("cloudy") || t.contains("overcast") {
                "Cld"
            } else {
                dn("Sun", "NClr")
            }
        }
    }
}

/// Draws an animated icon into an XL-panel box (x, y, w, h).
#[allow(clippy::too_many_arguments)]
fn icon(c: &Canvas, xa: &mut XlAssets, ctx: &Context, rel: &str, x: f32, y: f32, w: f32, h: f32, now: f64) {
    let Some(ic) = xa.icon(ctx, rel) else { return };
    let i = ((now / ic.frame_secs) as usize) % ic.frames;
    let uv = Rect::from_min_max(Pos2::new(i as f32 / ic.frames as f32, 0.0), Pos2::new((i + 1) as f32 / ic.frames as f32, 1.0));
    c.img_uv(&ic.tex, x * KX, y, w * KX, h, uv);
}

fn wx_icon(c: &Canvas, xa: &mut XlAssets, ctx: &Context, code: &str, text_: &str, day: bool, x: f32, y: f32, w: f32, h: f32, now: f64) {
    let name = icon_name(code, text_, day);
    icon(c, xa, ctx, &format!("icons/{name}.apng"), x, y, w, h, now);
}

// ---------------------------------------------------------------- helpers

fn compass(deg: f64) -> &'static str {
    const D: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    D[((deg.rem_euclid(360.0) + 22.5) / 45.0) as usize % 8]
}

pub(crate) fn wind(o: &Obs) -> String {
    match (o.wind_mph, o.wind_deg) {
        (Some(s), _) if s < 1.0 => "Calm".into(),
        (Some(s), Some(d)) => format!("{} {}", compass(d), s.round() as i64),
        (Some(s), None) => format!("Var {}", s.round() as i64),
        _ => "N/A".into(),
    }
}

pub(crate) fn gusts(o: &Obs) -> String {
    o.gust_mph.filter(|g| *g >= 1.0).map(|g| format!("{} mph", g.round() as i64)).unwrap_or_else(|| "None".into())
}

pub(crate) fn feels_like(o: &Obs) -> Option<(&'static str, i64)> {
    let t = o.temp_f?;
    if let Some(h) = o.heat_index_f.filter(|h| (h - t).abs() >= 1.0) {
        return Some(("Heat Index", h.round() as i64));
    }
    o.wind_chill_f.filter(|w| t - w >= 1.0).map(|w| ("Wind Chill", w.round() as i64))
}

pub(crate) fn ceiling(o: &Obs) -> String {
    o.ceiling_ft.map(|c| format!("{} ft", ((c / 100.0).round() * 100.0) as i64)).unwrap_or_else(|| "Unlimited".into())
}

pub(crate) fn visibility(o: &Obs) -> String {
    o.visibility_mi.map(|v| format!("{} mi", v.round().min(10.0) as i64)).unwrap_or_else(|| "N/A".into())
}

fn city_name(profile: &Profile) -> String {
    profile.home.as_ref().map(|h| h.name.clone()).unwrap_or_default()
}

/// Up to eight nearby places with an observation: the regional cities, else nearby stations.
pub(crate) fn nearby_cities(wx: &Weather) -> Vec<(String, Obs)> {
    let mut v: Vec<(String, Obs)> = wx.regional.iter().skip(1).filter_map(|r| r.obs.clone().map(|o| (r.place.name.clone(), o))).collect();
    if v.len() < 4 {
        v = wx.latest.iter().skip(1).map(|o| (station_label(&o.name), o.clone())).collect();
    }
    v.truncate(8);
    v
}

// ---------------------------------------------------------------- pages

#[allow(clippy::too_many_arguments)]
pub fn draw(c: &Canvas, ctx: &Context, xa: &mut XlAssets, screen: Screen, t: f64, now: f64, since_start: f64, wx: &Weather, profile: &Profile, tz: &Zone) {
    let bg = match screen {
        Screen::Current => "xlcc",
        Screen::Nearby(_) => "xlcclo",
        Screen::Bulletin => "xlalert",
        Screen::Radar => "us_radar_top",
        Screen::Almanac => "xlalm",
        Screen::Daypart => "dpf_tomorrow",
        Screen::Desc(_) => "xl36h",
        Screen::Week => "xlext7",
    };
    if screen != Screen::Radar {
        c.fill(0.0, 0.0, 640.0, 480.0, Color32::from_rgb(0x1b, 0x3f, 0x9a));
        if let Some(b) = xa.background(ctx, bg) {
            c.img(&b, 0.0, 0.0, 640.0, 480.0);
        }
    } else if let Some(b) = xa.background(ctx, bg) {
        // Radar banner over the map the caller already drew.
        c.img(&b, 0.0, 0.0, 640.0, 486.0);
    }
    let city = city_name(profile);
    match screen {
        Screen::Current => draw_current(c, ctx, xa, wx, &city, now),
        Screen::Nearby(page) => draw_nearby(c, ctx, xa, wx, page, now),
        Screen::Bulletin => draw_bulletin(c, wx, t),
        Screen::Radar => {}
        Screen::Almanac => draw_almanac(c, ctx, xa, profile, tz),
        Screen::Daypart => draw_daypart(c, ctx, xa, wx, &city, tz, now),
        Screen::Desc(i) => draw_desc(c, wx, &city, i),
        Screen::Week => draw_week(c, ctx, xa, wx, &city, tz, now),
    }
    // Date and time (the 1440 x 1080 frame's right 445 px / 121 px, 169 px down).
    let n = Utc::now();
    // The header bar ends at x 582: the time sits inside it (right edge 575) and gets smaller
    // rather than run past the bar or into the date when it's long ("12:59:59 PM").
    for (s, x, room) in [(tz.fmt(n, "%a %b %e").replace("  ", " "), 442.0, 140.0), (tz.fmt(n, "%l:%M:%S %p").trim().to_string(), 575.0, 118.0)] {
        let mut size = 16.0;
        while size > 11.0 && c.p.ctx().fonts(|f| f.layout_no_wrap(s.clone(), font(Face::Medium, size, c.s), DATE).size().x) / c.s > room {
            size -= 0.5;
        }
        let id = font(Face::Medium, size, c.s);
        let y = 75.0 + (16.0 - size) * 0.5;
        c.p.text(c.pt(x + 1.0, y + 1.0), Align2::RIGHT_TOP, &s, id.clone(), Color32::BLACK);
        c.p.text(c.pt(x, y), Align2::RIGHT_TOP, &s, id.clone(), DATE);
    }
    // The lower display line is hidden during the radar unless a crawl is running.
    if screen != Screen::Radar {
        draw_ldl(c, wx, profile, since_start);
    }
}

fn draw_current(c: &Canvas, ctx: &Context, xa: &mut XlAssets, wx: &Weather, city: &str, now: f64) {
    text(c, city, 81.0, 105.0, 24.0, Face::Bold, GOLD, Align2::LEFT_TOP);
    let Some(o) = &wx.cc else {
        text(c, "No Report Available", 189.0, 350.0, 27.0, Face::Bold, WHITE, Align2::LEFT_TOP);
        return;
    };
    let mut labels = vec!["Humidity", "Pressure", "Wind", "Gusts", "Dew Point", "Ceiling", "Visibility"];
    let mut values = vec![
        o.rh.map(|h| format!("{}%", h.round() as i64)).unwrap_or("N/A".into()),
        o.pressure_in.map(|p| format!("{p:.2} in")).unwrap_or("N/A".into()),
        wind(o),
        gusts(o),
        format!("{}°", fmt_temp(o.dew_f)),
        ceiling(o),
        visibility(o),
    ];
    if let Some((label, v)) = feels_like(o) {
        labels.push(label);
        values.push(format!("{v}°"));
    }
    for (i, l) in labels.iter().enumerate() {
        text(c, l, 81.0, 149.0 + i as f32 * 28.4, if i >= 5 { 22.0 } else { 25.0 }, Face::Medium, WHITE, Align2::LEFT_TOP);
    }
    for (i, v) in values.iter().enumerate() {
        text(c, v, 289.0, 146.0 + i as f32 * 28.4, 26.0, Face::Bold, GREY, Align2::LEFT_TOP);
    }
    let cx = 479.0 + 88.75;
    wx_icon(c, xa, ctx, &o.icon, &o.text, o.is_day, 496.0, 140.0, 140.0, 132.0, now);
    let cond = o.text.replace("/Wind", ", Windy");
    for (i, l) in wrap_px(c, &cond, 177.0, 24.0, Face::Bold).iter().take(2).enumerate() {
        text(c, l, cx, 274.0 + i as f32 * 24.0, 24.0, Face::Bold, GREY, Align2::CENTER_TOP);
    }
    text(c, &format!("{}°", fmt_temp(o.temp_f)), cx, 322.0, 48.0, Face::Bold, WHITE, Align2::CENTER_TOP);
}

fn draw_nearby(c: &Canvas, ctx: &Context, xa: &mut XlAssets, wx: &Weather, page: usize, now: f64) {
    text(c, "temp", 343.0, 111.0, 17.0, Face::Bold, GOLD, Align2::LEFT_TOP);
    text(c, "wind", 583.0, 111.0, 17.0, Face::Bold, GOLD, Align2::LEFT_TOP);
    let cities = nearby_cities(wx);
    if cities.is_empty() {
        text(c, "No Report Available", 265.0, 230.0, 21.0, Face::Bold, WHITE, Align2::LEFT_TOP);
    }
    for (i, (name, o)) in cities.iter().skip(page * 4).take(4).enumerate() {
        let y = 161.0 + i as f32 * 60.0;
        // The name ends before the temperature column at 346.
        fit_text(c, &name, 79.0, y - 4.0, 28.0, Face::Medium, GOLD, 255.0);
        text(c, &format!("{}°", fmt_temp(o.temp_f)), 346.0, y, 26.0, Face::Bold, WHITE, Align2::LEFT_TOP);
        wx_icon(c, xa, ctx, &o.icon, &o.text, o.is_day, 437.0, y - 16.0, 76.0, 60.0, now);
        text(c, &wind(o), 590.0, y + 1.0, 25.0, Face::Bold, WHITE, Align2::RIGHT_TOP);
    }
}

fn draw_bulletin(c: &Canvas, wx: &Weather, t: f64) {
    let mut lines = Vec::new();
    for a in &wx.alerts {
        lines.push((a.event.to_uppercase(), true));
        for l in wrap_px(c, &a.description.replace('\n', " "), 570.0, 26.0, Face::Cond) {
            lines.push((l, false));
        }
        lines.push((String::new(), false));
    }
    let visible = 8.0;
    let total = lines.len() as f64;
    let scroll = if total > visible { ((t / SLIDE_SECS) * (total - visible) * 30.0) as f32 } else { 0.0 };
    let clip = c.p.with_clip_rect(c.rect(60.0, 135.0, 530.0, 255.0));
    let cc = Canvas { p: &clip, o: c.o, s: c.s };
    for (i, (l, head)) in lines.iter().enumerate() {
        let y = 140.0 + i as f32 * 30.0 - scroll;
        let (size, face) = if *head { (30.0, Face::Bold) } else { (26.0, Face::Cond) };
        text(&cc, l, 75.0, y, size, face, if *head { GOLD } else { WHITE }, Align2::LEFT_TOP);
    }
}

fn draw_almanac(c: &Canvas, ctx: &Context, xa: &mut XlAssets, profile: &Profile, tz: &Zone) {
    let Some(home) = &profile.home else { return };
    let today = tz.date(Utc::now());
    text(c, "Sunrise", 209.0, 144.0, 22.5, Face::Medium, WHITE, Align2::LEFT_TOP);
    text(c, "Sunset", 209.0, 179.0, 22.5, Face::Medium, WHITE, Align2::LEFT_TOP);
    for (i, d) in [today, today + Duration::days(1)].iter().enumerate() {
        let x = 330.0 + i as f32 * 156.0;
        text(c, &d.format("%A").to_string(), x + 80.0, 110.0, 20.0, Face::Bold, GOLD, Align2::CENTER_TOP);
        if let Some((r, s)) = astro::sun_times(*d, home.lat, home.lon) {
            text(c, tz.fmt(r, "%l:%M %P").trim(), x + 97.0, 144.0, 21.0, Face::Bold, WHITE, Align2::CENTER_TOP);
            text(c, tz.fmt(s, "%l:%M %P").trim(), x + 97.0, 180.0, 21.0, Face::Bold, WHITE, Align2::CENTER_TOP);
        }
    }
    text(c, "Moon Phases", 79.0, 218.0, 23.5, Face::Medium, WHITE, Align2::LEFT_TOP);
    for (i, (phase, when)) in astro::next_phases(Utc::now()).iter().enumerate() {
        let dx = [0.0, 146.0, 290.0, 435.0][i];
        icon(c, xa, ctx, &format!("moon/{}.png", phase.label()), 107.0 + dx, 255.0, 71.0, 73.0, 0.0);
        text(c, &phase.label().to_lowercase(), 142.0 + dx, 332.0, 20.0, Face::Medium, WHITE, Align2::CENTER_TOP);
        text(c, &tz.fmt(*when, "%b %e").replace("  ", " "), 141.0 + dx, 352.0, 24.0, Face::Bold, GOLD, Align2::CENTER_TOP);
    }
}

/// Tomorrow's morning, afternoon, evening and overnight from the hourly forecast.
pub(crate) fn dayparts<'a>(wx: &'a Weather, tz: &Zone) -> Vec<(&'static str, &'a Period)> {
    let tomorrow = tz.date(Utc::now()) + Duration::days(1);
    let mut out = Vec::new();
    for (name, day, hour) in [("Morning", 0, 7), ("Afternoon", 0, 13), ("Evening", 0, 18), ("Overnight", 1, 0)] {
        let want = tomorrow + Duration::days(day);
        if let Some(p) = wx.hourly.iter().find(|p| p.start.map(|s| tz.date(s) == want && tz.hour(s) == hour).unwrap_or(false)) {
            out.push((name, p));
        }
    }
    out
}

fn draw_daypart(c: &Canvas, ctx: &Context, xa: &mut XlAssets, wx: &Weather, city: &str, tz: &Zone, now: f64) {
    text(c, &format!("{city}  Tomorrow"), 64.5, 106.0, 23.0, Face::Bold, GOLD, Align2::LEFT_TOP);
    let parts = dayparts(wx, tz);
    if parts.is_empty() {
        text(c, "No Report Available", 204.0, 357.0, 26.0, Face::Bold, WHITE, Align2::LEFT_TOP);
        return;
    }
    let temps: Vec<i64> = parts.iter().filter_map(|(_, p)| p.temp).collect();
    let (lo, hi) = (*temps.iter().min().unwrap_or(&0), *temps.iter().max().unwrap_or(&1));
    for (i, (name, p)) in parts.iter().enumerate() {
        let x = [57.0, 211.0, 365.0, 519.0][i];
        let cx = x + 74.0;
        text(c, name, cx, 144.0, 22.0, Face::Bold, WHITE, Align2::CENTER_TOP);
        wx_icon(c, xa, ctx, &p.icon, &p.short, p.is_day, x + 36.0, 172.0, 75.0, 68.0, now);
        for (j, l) in wrap_px(c, &p.short, 140.0, 17.0, Face::Medium).iter().take(2).enumerate() {
            text(c, l, cx, 244.0 + j as f32 * 18.0, 17.0, Face::Medium, WHITE, Align2::CENTER_TOP);
        }
        // Temperature bars rise with the temperature (the coldest part shortest).
        let k = if hi > lo { (p.temp.unwrap_or(lo) - lo) as f32 / (hi - lo) as f32 } else { 0.5 };
        let bar_h = 8.0 + 34.0 * k;
        let bar_top = 360.0 - bar_h;
        c.fill((x + 21.0) * KX, bar_top, 100.0 * KX, bar_h, BAR);
        text(c, &format!("{}°", p.temp.map(|t| t.to_string()).unwrap_or("--".into())), cx, bar_top - 34.0, 30.0, Face::Bold, WHITE, Align2::CENTER_TOP);
        text(c, &p.wind, cx, 364.0, 17.0, Face::Medium, WHITE, Align2::CENTER_TOP);
    }
}

fn draw_desc(c: &Canvas, wx: &Weather, city: &str, i: usize) {
    text(c, city, 80.0, 106.0, 24.0, Face::Bold, GOLD, Align2::LEFT_TOP);
    let Some(p) = wx.periods.get(i) else {
        text(c, "No Report Available", 162.0, 217.0, 26.0, Face::Bold, WHITE, Align2::LEFT_TOP);
        return;
    };
    text(c, &p.name, 80.0, 140.0, 30.0, Face::Cond, GOLD, Align2::LEFT_TOP);
    for (j, l) in wrap_px(c, &p.detailed, 560.0, 27.0, Face::Cond).iter().take(7).enumerate() {
        text(c, l, 80.0, 176.0 + j as f32 * 30.0, 27.0, Face::Cond, WHITE, Align2::LEFT_TOP);
    }
}

/// Seven days: each day's high and the following night's low.
pub(crate) fn week<'a>(wx: &'a Weather, tz: &Zone) -> Vec<(String, &'a Period, Option<i64>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < wx.periods.len() && out.len() < 7 {
        let p = &wx.periods[i];
        if p.is_day {
            let low = wx.periods.get(i + 1).filter(|n| !n.is_day).and_then(|n| n.temp);
            let name = p.start.map(|s| tz.fmt(s, "%a")).unwrap_or_default();
            out.push((name, p, low));
        } else if out.is_empty() {
            // Tonight first: show it with its low as the high slot left blank.
            let name = p.start.map(|s| tz.fmt(s, "%a")).unwrap_or_default();
            out.push((name, p, p.temp));
        }
        i += 1;
    }
    out
}

/// Short week-ahead wording: the first part of "X then Y", without chance words.
pub(crate) fn week_text(s: &str) -> String {
    let first = s.split(" then ").next().unwrap_or(s);
    let mut t = first.to_string();
    for (a, b) in [("Slight Chance ", ""), ("Chance ", ""), ("Likely", ""), ("Mostly ", "M "), ("Partly ", "P "), ("Thunderstorms", "T-Storms"), ("Showers", "Shwrs"), ("Light ", "Lt ")] {
        t = t.replace(a, b);
    }
    crate::sim::short_condition(t.trim(), 18)
}

fn draw_week(c: &Canvas, ctx: &Context, xa: &mut XlAssets, wx: &Weather, city: &str, tz: &Zone, now: f64) {
    text(c, city, 80.0, 106.0, 23.0, Face::Bold, GOLD, Align2::LEFT_TOP);
    let days = week(wx, tz);
    if days.is_empty() {
        text(c, "No Report Available", 205.0, 357.0, 26.0, Face::Bold, WHITE, Align2::LEFT_TOP);
        return;
    }
    // Column left edges (weatherstar-xl: day i..iv at 136, 224, 311.5, 399.5 minus 80, then every 88).
    for (i, (name, p, low)) in days.iter().enumerate() {
        let x = 56.0 + i as f32 * 87.8;
        let cx = x + 40.0;
        let weekend = name == "Sat" || name == "Sun";
        if weekend {
            c.fill(x * KX, 139.5, 81.0 * KX, 26.5, WHITE);
        }
        let label = name.to_uppercase();
        if weekend {
            c.p.text(c.pt(cx * KX, 140.0), Align2::CENTER_TOP, &label, font(Face::Bold, 24.0, c.s), WEEKEND_TEXT);
        } else {
            text(c, &label, cx, 140.0, 24.0, Face::Bold, WHITE, Align2::CENTER_TOP);
        }
        wx_icon(c, xa, ctx, &p.icon, &p.short, p.is_day, x + 3.0, 176.0, 74.0, 70.0, now);
        for (j, l) in wrap(&week_text(&p.short), 9).iter().take(2).enumerate() {
            text(c, l, cx, 250.0 + j as f32 * 17.0, 15.0, Face::Medium, WHITE, Align2::CENTER_TOP);
        }
        let high = if p.is_day { p.temp.map(|t| format!("{t}°")).unwrap_or_default() } else { String::new() };
        text(c, &high, cx, 307.0, 26.0, Face::Bold, WHITE, Align2::CENTER_TOP);
        text(c, &low.map(|t| format!("{t}°")).unwrap_or_default(), cx, 345.0, 26.0, Face::Bold, GREY, Align2::CENTER_TOP);
    }
}

/// The lower display line (weatherstar-xl js/ldl.js): "CURRENTLY AT <city>" over one
/// pair of readings at a time, 8 s each (7.15 s in flavor D), then the crawl at 170 px/s.
fn draw_ldl(c: &Canvas, wx: &Weather, profile: &Profile, t: f64) {
    let secs = if profile.xl_flavor == "D" { LDL_SECS_D } else { LDL_SECS };
    let mut slides: Vec<(String, Option<(String, String)>, Option<(String, String)>)> = Vec::new();
    if let Some(o) = &wx.cc {
        slides.push((o.text.clone(), None, None));
        let feels = feels_like(o).map(|(l, v)| (l.to_string(), format!("{v}°")));
        slides.push((String::new(), Some(("Temp".into(), format!("{}°", fmt_temp(o.temp_f)))), feels));
        slides.push((String::new(), Some(("Wind".into(), wind(o))), Some(("Gusts".into(), gusts(o)))));
        slides.push((
            String::new(),
            Some(("Humidity".into(), o.rh.map(|h| format!("{}%", h.round() as i64)).unwrap_or("N/A".into()))),
            Some(("Dew Point".into(), format!("{}°", fmt_temp(o.dew_f)))),
        ));
        slides.push((String::new(), Some(("Pressure".into(), o.pressure_in.map(|p| format!("{p:.2} in")).unwrap_or("N/A".into()))), None));
        slides.push((String::new(), Some(("Visibility".into(), visibility(o))), Some(("Ceiling".into(), ceiling(o)))));
    }
    let crawl: Option<String> = if profile.crawl_enabled { profile.crawl.iter().find(|m| !m.trim().is_empty()).cloned() } else { None };
    let crawl_w = crawl.as_ref().map(|m| c.p.ctx().fonts(|f| f.layout_no_wrap(m.clone(), font(Face::Cond, 26.0, 1.0), WHITE).size().x)).unwrap_or(0.0);
    let crawl_secs = if crawl.is_some() { (crawl_w as f64 + 640.0) / CRAWL_SPEED } else { 0.0 };
    let cycle = slides.len() as f64 * secs + crawl_secs;
    if cycle <= 0.0 {
        return;
    }
    let pos = t % cycle;
    let id = |face, size| font(face, size, c.s);
    let shadow = |s: &str, x: f32, y: f32, f: FontId, col: Color32| {
        c.p.text(c.pt(x + 1.5, y + 1.5), Align2::LEFT_TOP, s, f.clone(), Color32::BLACK);
        c.p.text(c.pt(x, y), Align2::LEFT_TOP, s, f, col);
    };
    if pos < slides.len() as f64 * secs {
        let (cond, left, right) = &slides[(pos / secs) as usize];
        let place = profile.ldl_name().to_uppercase();
        shadow(&format!("CURRENTLY AT  {place}"), 57.0, 404.0, id(Face::Medium, 19.5), WHITE);
        if !cond.is_empty() {
            shadow(cond, 56.0, 426.0, id(Face::Bold, 22.0), WHITE);
        }
        for (pair, x) in [(left, 56.0), (right, 330.0)] {
            if let Some((label, value)) = pair {
                shadow(label, x, 424.0, id(Face::Medium, 24.0), WHITE);
                let lw = c.p.ctx().fonts(|f| f.layout_no_wrap(label.clone(), id(Face::Medium, 24.0), WHITE).size().x) / c.s;
                shadow(value, x + lw + 21.0, 423.0, id(Face::Bold, 24.0), WHITE);
            }
        }
    } else if let Some(m) = crawl {
        let x = 640.0 - ((pos - slides.len() as f64 * secs) * CRAWL_SPEED) as f32;
        let clip = c.p.with_clip_rect(c.rect(0.0, 400.0, 640.0, 80.0));
        clip.text(c.pt(x + 1.5, 421.5), Align2::LEFT_TOP, &m, id(Face::Cond, 26.0), Color32::BLACK);
        clip.text(c.pt(x, 420.0), Align2::LEFT_TOP, &m, id(Face::Cond, 26.0), WHITE);
    }
}

/// Left-aligned text kept within `max` (720-unit) width: the size shrinks to four fifths first,
/// then whole words (then letters) are dropped from the end.
#[allow(clippy::too_many_arguments)]
fn fit_text(c: &Canvas, s: &str, x: f32, y: f32, size: f32, face: Face, color: Color32, max: f32) {
    let base = size;
    let w = width(c, s, size, face);
    let size = if w > max { (size * max / w).max(size * 0.8) } else { size };
    let s = crate::sim::fit_to(s, max, &|t| width(c, t, size, face));
    text(c, &s, x, y + (base - size) * 0.4, size, face, color, Align2::LEFT_TOP);
}
