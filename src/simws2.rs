//! The Weatherscan v2 personality (2005-2022 "L-bar" look), after the layout and timing of
//! MistWeatherMedia/weatherscan-v2 (GPL-3.0; its backgrounds, panels, icons, fonts and narration
//! are in the datapack's weatherscan2/ folder with that licence). Same NWS data; our own code.
//!
//! The frame is 1620 x 1080. Slides are laid out on their own 1620 x 1080 sheet, scaled by 0.72
//! and placed in the slide window at (536, 142), 973 x 516 (weatherscan.css #slides).

use crate::astro;
use crate::config::Profile;
use crate::nws::{CityWx, Obs, Period, Weather};
use crate::sim::{fmt_temp, Canvas, Zone};
use crate::simis::{pic, pic_size, try_pic, IsAssets};
use crate::simws::{es, es_day, es_wind, extra_city};
use crate::simxl;
use chrono::{Duration, Utc};
use egui::{Align2, Color32, Context, FontFamily, FontId};
use std::path::PathBuf;

const SX: f32 = 640.0 / 1620.0;
const SY: f32 = 480.0 / 1080.0;
/// Slide sheet -> frame: x' = SLIDE_X + 0.72 x, y' = SLIDE_Y + 0.72 y.
const SLIDE_SCALE: f32 = 0.72;
const SLIDE_X: f32 = 536.0 - 135.139;
const SLIDE_Y: f32 = 141.75 - 110.0;
/// The slide window in the frame.
pub const WINDOW: (f32, f32, f32, f32) = (536.0, 141.75, 973.0, 516.0);
/// The whole frame: Weatherscan v1 lays its slides over the full screen.
const FULL: (f32, f32, f32, f32) = (0.0, 0.0, 1620.0, 1080.0);

thread_local! {
    /// Where the slide sheet sits: (x, y, scale). v2 puts it in the slide window at 0.72; v1 full size.
    static SHEET: std::cell::Cell<(f32, f32, f32)> = const { std::cell::Cell::new((SLIDE_X, SLIDE_Y, SLIDE_SCALE)) };
    static V1: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn sheet_k() -> f32 {
    SHEET.with(|s| s.get().2)
}

fn v1() -> bool {
    V1.with(|v| v.get())
}
/// The mini radar in the L-bar.
pub const MINI_RADAR: (f32, f32, f32, f32) = (0.0, 680.0, 505.0, 223.0);
/// Slide panels sit at (162, 247) on the sheet, 1458 x 614.
const PX: f32 = 162.0;
const PY: f32 = 247.0;

const YELLOW: Color32 = Color32::from_rgb(0xff, 0xd4, 0x0e);
const LIGHT: Color32 = Color32::from_rgb(0xeb, 0xeb, 0xeb);
const INK: Color32 = Color32::from_rgb(20, 20, 20);
const GREY_TEXT: Color32 = Color32::from_rgb(179, 179, 179);
const WIND_BLUE: Color32 = Color32::from_rgb(0x1e, 0x44, 0x98);
const TICKER_BG: Color32 = Color32::from_rgb(53, 53, 53);
const CRAWL_BG: Color32 = Color32::from_rgb(0xe4, 0xe4, 0xe4);
/// Timings (weatherscan-v2 js/loops.js, js/crawl.js).
const OBS_SECS: f64 = 6.0;
const TICKER_SPEED: f64 = 202.5;
const CRAWL_SPEED: f64 = 189.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Who {
    Home,
    Extra,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lang {
    En,
    Es,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Screen {
    Intro,
    Current(Lang, Who),
    Nearby,
    Radar(Who),
    LocalForecast(Who, usize),
    Daypart(Lang),
    Extended(Lang, Who),
    Almanac,
    TravelIntro,
    Travel(usize),
    AirportIntro,
    /// One airport near home: its weather and FAA arrival and departure delays.
    AirportLocal(usize),
    /// A page of four national airports.
    AirportNational(usize),
}

use Screen::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Package {
    Intro,
    Forecast,
    MiniCore,
    ExtraLocal,
    Spanish,
    Travel,
    Airport,
    Radar,
}

impl Package {
    pub fn label(self) -> &'static str {
        match self {
            Package::Intro => "Weatherscan",
            Package::Forecast => "Local Forecast",
            Package::MiniCore => "Your Forecast",
            Package::ExtraLocal => "Extra Local",
            Package::Spanish => "En Español",
            Package::Travel => "Travel",
            Package::Airport => "Airports",
            Package::Radar => "Local Radar",
        }
    }
}

/// The lineup (weatherscan-v2 js/config.js packages and slide durations). Packages whose data the
/// free feeds don't carry (traffic, golf, health, garden, ski, beach, international) are left out.
pub fn screens(wx: &Weather, packages: &[Package], radar: bool) -> Vec<(Package, Screen, f64)> {
    let mut v = Vec::new();
    let extra = extra_city(wx).is_some();
    let travel_pages = wx.travel.len().div_ceil(6).clamp(1, 3);
    for p in packages {
        let mut add = |s: Screen, secs: f64| {
            if radar || !matches!(s, Radar(_)) {
                v.push((*p, s, secs));
            }
        };
        match p {
            Package::Intro => add(Intro, 10.0),
            Package::Forecast => {
                add(Current(Lang::En, Who::Home), 12.0);
                add(Nearby, 16.0);
                add(Radar(Who::Home), 16.0);
                for i in 0..3 {
                    add(LocalForecast(Who::Home, i), 14.0);
                }
                add(Extended(Lang::En, Who::Home), 14.0);
                add(Almanac, 10.0);
            }
            Package::MiniCore => {
                add(Current(Lang::En, Who::Home), 14.0);
                add(Radar(Who::Home), 16.0);
                add(Daypart(Lang::En), 14.0);
                add(Extended(Lang::En, Who::Home), 16.0);
            }
            Package::ExtraLocal if extra => {
                add(Current(Lang::En, Who::Extra), 14.0);
                add(Radar(Who::Extra), 16.0);
                add(LocalForecast(Who::Extra, 0), 14.0);
                add(Extended(Lang::En, Who::Extra), 16.0);
            }
            Package::ExtraLocal => {}
            Package::Spanish => {
                add(Current(Lang::Es, Who::Home), 10.0);
                add(Radar(Who::Home), 15.0);
                add(Daypart(Lang::Es), 10.0);
                add(Extended(Lang::Es, Who::Home), 10.0);
            }
            Package::Travel => {
                add(TravelIntro, 5.0);
                for i in 0..travel_pages {
                    add(Travel(i), 10.0);
                }
            }
            Package::Airport => {
                // slides.js manageDurations: intro 4 s, local airports 20 s between them, national 36 s.
                add(AirportIntro, 4.0);
                let n = wx.airports.len();
                for i in 0..n {
                    add(AirportLocal(i), 20.0 / n as f64);
                }
                let pages = (6usize.saturating_sub(n)).min(4).min(wx.national_airports.len().div_ceil(4)).max(1);
                for i in 0..pages {
                    add(AirportNational(i), 36.0 / pages as f64);
                }
            }
            Package::Radar => add(Radar(Who::Home), 60.0),
        }
    }
    v
}

/// The narration clip for a slide (weatherscan-v2 narrations).
pub fn narration(s: Screen) -> Option<&'static str> {
    match s {
        Current(Lang::En, Who::Home) => Some("weatherscan2/narrations/Local_CurrentConditions_Default1"),
        Nearby => Some("weatherscan2/narrations/Local_RegionalForecastConditions_Default1"),
        Radar(Who::Home) => Some("weatherscan2/narrations/Local_LocalDoppler_Default1"),
        LocalForecast(Who::Home, 0) => Some("weatherscan2/narrations/Local_TextForecast_Default1"),
        Daypart(Lang::En) => Some("weatherscan2/narrations/Local_DaypartForecast_Default1"),
        AirportLocal(0) => Some("weatherscan2/narrations/Local_LocalAirportConditions_Default1"),
        _ => None,
    }
}

// ---------------------------------------------------------------- fonts

#[derive(Clone, Copy)]
enum Face {
    Roman,
    BoldCn,
    Black,
    Interstate,
    InterstateBlack,
    InterstateBoldCn,
    Bold,
}

const FACES: [(&str, &str, &str); 7] = [
    ("w2roman", "Frutiger_Roman", "arial.ttf"),
    ("w2boldcn", "Frutiger_Bold_Cond", "arialnb.ttf"),
    ("w2black", "Frutiger_Black", "ariblk.ttf"),
    ("w2inter", "Interstate-Regular", "arial.ttf"),
    ("w2interblack", "Interstate-Black", "ariblk.ttf"),
    ("w2interboldcn", "Interstate-BoldCondensed", "arialnb.ttf"),
    ("w2bold", "Frutiger_Bold", "arialbd.ttf"),
];

/// Registers the Weatherscan v2 faces from the datapack's weatherscan2/fonts, else Windows' Arial.
pub fn add_fonts(defs: &mut egui::FontDefinitions, pack: &mut dyn FnMut(&str) -> Option<Vec<u8>>) {
    let windows = std::env::var("WINDIR").map(|w| PathBuf::from(w).join("Fonts")).unwrap_or_else(|_| PathBuf::from("C:/Windows/Fonts"));
    for (family, stem, system) in FACES {
        let found = pack(&format!("weatherscan2/fonts/{stem}"))
            .or_else(|| std::fs::read(windows.join(system)).ok())
            .or_else(|| std::fs::read(windows.join("arial.ttf")).ok());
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
        Face::Roman => "w2roman",
        Face::BoldCn => "w2boldcn",
        Face::Black => "w2black",
        Face::Interstate => "w2inter",
        Face::InterstateBlack => "w2interblack",
        Face::InterstateBoldCn => "w2interboldcn",
        Face::Bold => "w2bold",
    };
    FontId::new(size * SY * s, FontFamily::Name(name.into()))
}

/// Text at frame coordinates; light text gets a soft shadow.
#[allow(clippy::too_many_arguments)]
fn ftext(c: &Canvas, s: &str, x: f32, y: f32, size: f32, face: Face, color: Color32, align: Align2) {
    let id = font(face, size, c.s);
    let at = c.pt(x * SX, y * SY);
    if color.r() > 120 {
        c.p.text(at + egui::vec2(1.2, 1.2) * c.s, align, s, id.clone(), Color32::from_black_alpha(170));
    }
    c.p.text(at, align, s, id, color);
}

fn sx(x: f32) -> f32 {
    SHEET.with(|s| s.get().0) + sheet_k() * x
}
fn sy(y: f32) -> f32 {
    SHEET.with(|s| s.get().1) + sheet_k() * y
}

/// Text on a slide panel (panel coordinates: 0..1458 x 0..614 from the panel's corner).
#[allow(clippy::too_many_arguments)]
fn ptext(c: &Canvas, s: &str, x: f32, y: f32, size: f32, face: Face, color: Color32, align: Align2) {
    ftext(c, s, sx(PX + x), sy(PY + y), size * sheet_k(), face, color, align);
}

fn width(c: &Canvas, s: &str, size: f32, face: Face) -> f32 {
    let id = font(face, size, c.s);
    c.p.ctx().fonts(|f| f.layout_no_wrap(s.to_string(), id, Color32::WHITE).size().x) / c.s / SX
}

/// Word-wraps for panel text (`max` in panel units).
fn wrap_panel(c: &Canvas, s: &str, max: f32, size: f32, face: Face) -> Vec<String> {
    let (size, max) = (size * sheet_k(), max * sheet_k());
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

/// A panel picture (middle_blue, middle_darkblue...) stretched over a panel-coordinate box.
#[allow(clippy::too_many_arguments)]
fn panel(c: &Canvas, a: &mut IsAssets, ctx: &Context, name: &str, x: f32, y: f32, w: f32, h: f32) {
    pic(c, a, ctx, &format!("weatherscan2/assets/{name}.png"), sx(PX + x), sy(PY + y), w * sheet_k(), h * sheet_k(), 0.0, 1);
}

/// The look's era (weatherscan-v2 config.js iconSet / backgroundImage): 2005, 2007 or 2010.
fn era(a: &IsAssets) -> u16 {
    match a.version() {
        v if v < 2007 => 2005,
        2007 | 2008 => 2007,
        _ => 2010,
    }
}

/// The background of the look: the first L-bar (2005), the one with the TWC logo (2007, green on
/// Earth Day as weatherscan-v2 extras.js does) or the newer one without it (2010).
fn background(a: &IsAssets, tz: &Zone) -> &'static str {
    match era(a) {
        2005 => "wxscan_old_bg",
        2007 if tz.fmt(Utc::now(), "%m-%d") == "04-22" => "wxscan_green_bg",
        2007 => "wxscan_default_bg",
        _ => "wxscan_default_bg_new",
    }
}

/// Icon file names to try, best first: the 2005 set has most of the XL names; the 2007 and 2010
/// sets have fewer and spell some differently.
fn icon_names(code: &str, desc: &str, day: bool) -> [&'static str; 3] {
    let raw = simxl::icon_name(code, desc, day);
    let near = match raw {
        "SctTs" | "IsoTs" => "SctTs",
        "NIsoTs" => "NSctTs",
        "StrTs" => "Ts",
        "Blizz" => "BlowSn",
        "Hot" | "Frigid" => "Sun",
        "NHaze" => "Haze",
        "SnSlt" => "Slt",
        "RaFrzRa" | "SnFrzRa" => "FrzRa",
        n => n,
    };
    let last = match near {
        "NMClr" | "NClrWnd" => "NClr",
        "Dust" | "Smoke" => "Haze",
        "TsSlt" | "TsSn" => "Ts",
        n if n.starts_with('N') => "NPc",
        _ => "DPc",
    };
    [raw, near, last]
}

/// A weather icon of the look's set (animated) in a frame-coordinate box; `size` is large or small.
#[allow(clippy::too_many_arguments)]
fn era_icon(c: &Canvas, a: &mut IsAssets, ctx: &Context, size: &str, code: &str, desc: &str, day: bool, x: f32, y: f32, w: f32, h: f32, t: f64, frames: usize) {
    let set = era(a);
    for name in icon_names(code, desc, day) {
        if try_pic(c, a, ctx, &format!("weatherscan2/icons{set}/{size}/{name}.webp"), x, y, w, h, t, frames) {
            return;
        }
    }
}

/// A weather icon in a panel-coordinate box.
#[allow(clippy::too_many_arguments)]
fn icon(c: &Canvas, a: &mut IsAssets, ctx: &Context, code: &str, desc: &str, day: bool, x: f32, y: f32, w: f32, h: f32, t: f64) {
    era_icon(c, a, ctx, "large", code, desc, day, sx(PX + x), sy(PY + y), w * sheet_k(), h * sheet_k(), t, 40);
}

fn city_for<'a>(wx: &'a Weather, who: Who) -> Option<&'a CityWx> {
    match who {
        Who::Home => None,
        Who::Extra => extra_city(wx),
    }
}

// ---------------------------------------------------------------- frame

/// Everything for one moment: the L-bar frame, the slide in its window, the ticker and crawl.
/// `radar` draws the radar map and echoes into a frame-coordinate box.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    c: &Canvas,
    ctx: &Context,
    a: &mut IsAssets,
    lineup: &[(Package, Screen)],
    current: usize,
    t: f64,
    since_start: f64,
    wx: &Weather,
    profile: &Profile,
    tz: &Zone,
    radar: &mut dyn FnMut(&Canvas, (f32, f32, f32, f32)),
) {
    let Some(&(pkg, screen)) = lineup.get(current) else { return };
    if profile.is_weatherscan1() {
        // v1 shows the 2005 icons; its slides fill the screen.
        a.set_version("2005");
        SHEET.with(|s| s.set((0.0, 0.0, 1.0)));
        V1.with(|v| v.set(true));
        draw_v1(c, ctx, a, lineup, current, t, since_start, wx, profile, tz, radar);
        return;
    }
    SHEET.with(|s| s.set((SLIDE_X, SLIDE_Y, SLIDE_SCALE)));
    V1.with(|v| v.set(false));
    a.set_version(&profile.ws2_version);
    if screen == Intro {
        draw_intro(c, a, ctx, profile, since_start);
        return;
    }
    pic(c, a, ctx, &format!("weatherscan2/backgrounds/{}.png", background(a, tz)), 0.0, 0.0, 1620.0, 1080.0, 0.0, 1);

    // The slide window.
    let (wx0, wy0, ww, wh) = WINDOW;
    let clip = c.p.with_clip_rect(c.rect(wx0 * SX, wy0 * SY, ww * SX, wh * SY));
    let sc = Canvas { p: &clip, o: c.o, s: c.s };
    let bg = slide_bg(screen);
    pic(&sc, a, ctx, &format!("weatherscan2/backgrounds/{bg}.png"), sx(0.0), sy(0.0), 1620.0 * sheet_k(), 1080.0 * sheet_k(), 0.0, 1);
    draw_slide(&sc, a, ctx, screen, t, wx, profile, tz, radar);
    draw_scroller(c, a, ctx, lineup, current, pkg);

    draw_lbar(c, a, ctx, wx, profile, since_start, radar);
    draw_lower(c, a, ctx, wx, profile, since_start);
    // Bottom-left corner under the mini radar: bottom 79, right 1116, 69 high at 1.4x.
    provider_logo(c, a, ctx, &profile.ws2_provider_logo, 504.0, 1001.0, 96.6, 480.0);
    let now = Utc::now();
    ftext(c, tz.fmt(now, "%l:%M %p").trim(), 511.0, 100.0, 33.0, Face::BoldCn, Color32::BLACK, Align2::RIGHT_TOP);
    ftext(c, &tz.fmt(now, "%a %b %e").replace("  ", " "), 511.0, 145.0, 33.0, Face::BoldCn, Color32::BLACK, Align2::RIGHT_TOP);
}

/// The "up next" strip above the slide window: this package's name in white, the next ones grey.
fn draw_scroller(c: &Canvas, a: &mut IsAssets, ctx: &Context, lineup: &[(Package, Screen)], current: usize, pkg: Package) {
    pic(c, a, ctx, "weatherscan2/assets/middle_darkerpurple.png", 536.0, 99.0, 1082.0, 43.0, 0.0, 1);
    let mut names = vec![pkg];
    for (p, _) in lineup.iter().skip(current + 1).chain(lineup.iter().take(current)) {
        if !names.contains(p) && *p != Package::Intro {
            names.push(*p);
        }
    }
    let mut x = 542.0;
    for (i, p) in names.iter().take(4).enumerate() {
        if i > 0 {
            ftext(c, ">", x, 103.0, 33.0, Face::Interstate, GREY_TEXT, Align2::LEFT_TOP);
            x += 41.0;
        }
        let col = if i == 0 { Color32::WHITE } else { GREY_TEXT };
        ftext(c, p.label(), x, 103.0, 33.0, Face::Interstate, col, Align2::LEFT_TOP);
        x += width(c, p.label(), 33.0, Face::Interstate) + 16.0;
        if x > 1560.0 {
            break;
        }
    }
}

/// A slide's title with the yellow arrow before it, and the place on the right.
fn title(c: &Canvas, s: &str, header: &str) {
    // .titlearrow: 47 x 46 at (132, 168), shadow 6 px down-right.
    for (d, col) in [(6.0, Color32::from_rgba_unmultiplied(20, 20, 20, 190)), (0.0, YELLOW)] {
        let pts = [(132.0 + d, 168.0 + d), (179.0 + d, 191.0 + d), (132.0 + d, 214.0 + d)].map(|(x, y)| c.pt(sx(x) * SX, sy(y) * SY));
        c.p.add(egui::Shape::convex_polygon(pts.to_vec(), col, egui::Stroke::NONE));
    }
    ftext(c, s, sx(199.0), sy(159.0), 61.0 * sheet_k(), Face::BoldCn, Color32::WHITE, Align2::LEFT_TOP);
    let face = if v1() { Face::Bold } else { Face::Black };
    ftext(c, header, sx(1395.0), sy(166.0), 45.0 * sheet_k(), face, Color32::WHITE, Align2::RIGHT_TOP);
}

#[allow(clippy::too_many_arguments)]
fn draw_slide(c: &Canvas, a: &mut IsAssets, ctx: &Context, screen: Screen, t: f64, wx: &Weather, profile: &Profile, tz: &Zone, radar: &mut dyn FnMut(&Canvas, (f32, f32, f32, f32))) {
    let home = profile.home.as_ref().map(|h| h.name.clone()).unwrap_or_default();
    match screen {
        Intro => {}
        Current(lang, who) => {
            let (name, obs) = match city_for(wx, who) {
                Some(x) => (x.place.name.clone(), x.obs.as_ref()),
                None => (home, wx.cc.as_ref()),
            };
            title(c, if lang == Lang::Es { "Actualmente" } else { "Currently" }, &name);
            draw_current(c, a, ctx, obs, lang, t);
        }
        Nearby => {
            title(c, "Nearby Cities", &home);
            draw_nearby(c, a, ctx, wx, t);
        }
        Radar(who) => {
            let name = city_for(wx, who).map(|x| x.place.name.clone()).unwrap_or(home);
            if v1() {
                // The map fills the screen under the banner frame; legend top right (.radar-legend-bar).
                radar(c, FULL);
                pic(c, a, ctx, "weatherscan2/backgrounds/map_banner_bg.png", 0.0, 0.0, 1620.0, 1080.0, 0.0, 1);
                title(c, "Local Doppler Radar", "");
                c.fill(1106.0 * SX, 205.0 * SY, 225.0 * SX, 24.0 * SY, Color32::from_rgb(20, 20, 20));
                pic(c, a, ctx, "weatherscan2/assets/radarlegend.png", 1103.0, 202.0, 225.0, 24.0, 0.0, 1);
                ftext(c, "Light", 1092.0, 194.0, 36.0, Face::Bold, LIGHT, Align2::RIGHT_TOP);
                ftext(c, "Heavy", 1456.0, 194.0, 36.0, Face::Bold, LIGHT, Align2::RIGHT_TOP);
            } else {
                radar(c, WINDOW);
                title(c, "Local Doppler Radar", &name);
                pic(c, a, ctx, "weatherscan2/assets/radarlegend.png", 560.0, 610.0, 300.0, 36.0, 0.0, 1);
            }
        }
        LocalForecast(who, i) => {
            let (name, periods) = match city_for(wx, who) {
                Some(x) => (x.place.name.clone(), &x.periods),
                None => (home, &wx.periods),
            };
            title(c, "Local Forecast", &name);
            draw_text_forecast(c, a, ctx, periods.get(i));
        }
        Daypart(lang) => {
            title(c, if lang == Lang::Es { "Pronóstico por Horas" } else { "Daypart Forecast" }, &home);
            draw_daypart(c, a, ctx, wx, tz, lang, t);
        }
        Extended(lang, who) => {
            let (name, periods) = match city_for(wx, who) {
                Some(x) => (x.place.name.clone(), &x.periods),
                None => (home, &wx.periods),
            };
            title(c, if lang == Lang::Es { "Pronóstico Extendido" } else { "Extended Forecast" }, &name);
            draw_extended(c, a, ctx, periods, tz, lang, t);
        }
        Almanac => {
            title(c, "Almanac", &home);
            draw_almanac(c, a, ctx, wx, profile, tz);
        }
        TravelIntro => {
            pic(c, a, ctx, "weatherscan2/backgrounds/travel_intro_bg.png", sx(0.0), sy(0.0), 1620.0 * sheet_k(), 1080.0 * sheet_k(), 0.0, 1);
            ptext(c, "Travel Weather", 120.0, 230.0, 110.0, Face::Black, Color32::WHITE, Align2::LEFT_TOP);
        }
        Travel(page) => {
            let day = wx.travel.iter().find_map(|x| x.periods.iter().find(|p| p.is_day)).and_then(|p| p.start).map(|s| tz.fmt(s, "%A")).unwrap_or_default();
            title(c, "Travel Forecast", &day);
            draw_travel(c, a, ctx, wx, page, t);
        }
        AirportIntro => {
            pic(c, a, ctx, "weatherscan2/backgrounds/airport_intro_bg.png", sx(0.0), sy(0.0), 1620.0 * sheet_k(), 1080.0 * sheet_k(), 0.0, 1);
            ptext(c, "Airport Conditions", 120.0, 230.0, 110.0, Face::Black, Color32::WHITE, Align2::LEFT_TOP);
        }
        AirportLocal(i) => {
            title(c, "Current Airport Conditions", "");
            draw_airport_local(c, a, ctx, wx, i, t);
        }
        AirportNational(page) => {
            title(c, "Current Airport Conditions", "");
            draw_airport_national(c, a, ctx, wx, page, t);
        }
    }
}

fn draw_current(c: &Canvas, a: &mut IsAssets, ctx: &Context, o: Option<&Obs>, lang: Lang, t: f64) {
    panel(c, a, ctx, "middle_blue", 0.0, 0.0, 775.0, 614.0);
    panel(c, a, ctx, "middle_darkblue", 787.0, 0.0, 671.0, 614.0);
    let Some(o) = o else {
        ptext(c, "No Report", 380.0, 260.0, 66.0, Face::BoldCn, LIGHT, Align2::CENTER_TOP);
        return;
    };
    let es_ = lang == Lang::Es;
    let mut labels = if es_ { vec!["Humedad", "Punto de rocío", "Presión", "Viento", "Ráfagas"] } else { vec!["Humidity", "Dew Point", "Pressure", "Wind", "Gusts"] };
    let wind = simxl::wind(o);
    let gusts = simxl::gusts(o).replace(" mph", "");
    let mut values = vec![
        o.rh.map(|h| format!("{}%", h.round() as i64)).unwrap_or("N/A".into()),
        format!("{}°", fmt_temp(o.dew_f)),
        o.pressure_in.map(|p| format!("{p:.2} {}", o.trend)).unwrap_or("N/A".into()),
        if es_ { es_wind(&wind) } else { wind },
        if es_ { gusts.replace("None", "Ninguna") } else { gusts },
    ];
    if let Some((l, v)) = simxl::feels_like(o) {
        labels.push(if es_ { "Sensación" } else { l });
        values.push(format!("{v}°"));
    }
    for (i, (l, v)) in labels.iter().zip(values.iter()).enumerate() {
        let y = 2.0 + i as f32 * 59.0 * 1.77 * (5.0 / labels.len().max(5) as f32);
        ptext(c, l, 127.0, y, 59.0, Face::BoldCn, YELLOW, Align2::LEFT_TOP);
        ptext(c, v, 703.0, y, 59.0, Face::BoldCn, LIGHT, Align2::RIGHT_TOP);
    }
    icon(c, a, ctx, &o.icon, &o.text, o.is_day, 921.0, -10.0, 311.0, 280.0, t);
    let cond = if es_ { es(&o.text) } else { o.text.clone() };
    for (j, l) in wrap_panel(c, &cond, 400.0, 52.0, Face::Roman).iter().take(2).enumerate() {
        ptext(c, l, 1067.0, 310.0 + j as f32 * 57.0, 52.0, Face::Roman, LIGHT, Align2::CENTER_TOP);
    }
    ptext(c, &format!("{}°", fmt_temp(o.temp_f)), 1070.0, 446.0, 110.0, Face::Black, Color32::WHITE, Align2::CENTER_TOP);
}

fn draw_nearby(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, t: f64) {
    let rows: [(f32, f32, f32); 4] = [(0.0, 146.0, 110.0), (156.0, 146.0, 41.0), (312.0, 143.0, 44.0), (464.0, 146.0, 88.0)];
    for (i, (top, h, _)) in rows.iter().enumerate() {
        panel(c, a, ctx, if i % 2 == 0 { "middle_blue" } else { "middle_darkblue" }, 0.0, *top, 1458.0, *h);
    }
    let cities = simxl::nearby_cities(wx);
    if cities.is_empty() {
        ptext(c, "No Report", 848.0, 51.0, 56.0, Face::BoldCn, LIGHT, Align2::LEFT_TOP);
    }
    for (i, (name, o)) in cities.iter().take(4).enumerate() {
        let (top, _, left) = rows[i];
        // The name ends before the temperature, right-aligned at 741 (panel units).
        let pw = |t: &str, s: f32| width(c, t, s * sheet_k(), Face::BoldCn) / sheet_k();
        let size = { let w = pw(name, 52.0); if w > 480.0 { (52.0 * 480.0 / w).max(42.0) } else { 52.0 } };
        let name = crate::sim::fit_to(name, 480.0, &|t| pw(t, size));
        ptext(c, &name, left.max(110.0), top + 45.0 + (52.0 - size) * 0.4, size, Face::BoldCn, Color32::WHITE, Align2::LEFT_TOP);
        ptext(c, &format!("{}°", fmt_temp(o.temp_f)), 741.0, top + 36.0, 78.0, Face::BoldCn, Color32::WHITE, Align2::RIGHT_TOP);
        icon(c, a, ctx, &o.icon, &o.text, o.is_day, 756.0, top - 2.0, 168.0, 151.0, t);
        ptext(c, &simxl::wind(o), 1235.0, top + 53.0, 57.0, Face::BoldCn, LIGHT, Align2::RIGHT_TOP);
    }
}

/// The text forecast, shrunk until it fits (as weatherscan-v2 shrinkForecastText does).
fn draw_text_forecast(c: &Canvas, a: &mut IsAssets, ctx: &Context, p: Option<&Period>) {
    panel(c, a, ctx, "middle_blue", 0.0, 0.0, 1458.0, 614.0);
    let Some(p) = p else { return };
    ptext(c, &p.name, 117.0, 5.0, 66.0, Face::BoldCn, YELLOW, Align2::LEFT_TOP);
    let mut size = 82.3;
    let mut lines = wrap_panel(c, &p.detailed, 1175.0, size, Face::BoldCn);
    while lines.len() as f32 * size * 1.14 > 530.0 && size > 44.0 {
        size -= 6.0;
        lines = wrap_panel(c, &p.detailed, 1175.0, size, Face::BoldCn);
    }
    for (j, l) in lines.iter().enumerate() {
        ptext(c, l, 120.0, 72.0 + j as f32 * size * 1.14, size, Face::BoldCn, Color32::WHITE, Align2::LEFT_TOP);
    }
}

fn draw_daypart(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, tz: &Zone, lang: Lang, t: f64) {
    panel(c, a, ctx, "middle_darkerpurple", 0.0, 0.0, 1458.0, 49.0);
    panel(c, a, ctx, "middle_blue", 0.0, 49.0, 1458.0, 565.0);
    let parts = simxl::dayparts(wx, tz);
    let temps: Vec<i64> = parts.iter().filter_map(|(_, p)| p.temp).collect();
    let (lo, hi) = (*temps.iter().min().unwrap_or(&0), *temps.iter().max().unwrap_or(&1));
    for (i, (name, p)) in parts.iter().enumerate() {
        let x = [120.0, 426.0, 728.0, 1032.0][i];
        let cx = x + 107.0;
        let name = if lang == Lang::Es {
            match *name { "Morning" => "Mañana", "Afternoon" => "Tarde", "Evening" => "Noche", _ => "Madrugada" }
        } else {
            name
        };
        ptext(c, name, cx, -5.0, 46.0, Face::Roman, Color32::WHITE, Align2::CENTER_TOP);
        icon(c, a, ctx, &p.icon, &p.short, p.is_day, x + 18.0, 99.0, 177.0, 159.0, t);
        let cond = if lang == Lang::Es { es(&p.short) } else { p.short.clone() };
        for (j, l) in wrap_panel(c, &cond, 246.0, 41.0, Face::BoldCn).iter().take(2).enumerate() {
            ptext(c, l, cx, 264.0 + j as f32 * 44.0, 41.0, Face::BoldCn, Color32::WHITE, Align2::CENTER_TOP);
        }
        // Bars from 160 (coldest) to 228 (warmest) tall, yellow to red (weatherscan.css).
        let k = if hi > lo { (p.temp.unwrap_or(lo) - lo) as f32 / (hi - lo) as f32 } else { 0.5 };
        let h = 160.0 + 68.0 * k;
        let top = 614.0 - 27.0 - h;
        let steps = 12;
        for s in 0..steps {
            let f = s as f32 / steps as f32;
            let col = Color32::from_rgb(
                (0xcd as f32 + (0xf7 - 0xcd) as f32 * f) as u8,
                (0x43 as f32 + (0xf6 - 0x43) as f32 * f) as u8,
                (0x1a as f32 + (0x2d - 0x1a) as f32 * f) as u8,
            );
            let y0 = top + h * f;
            c.fill(sx(PX + x) * SX, sy(PY + y0) * SY, 214.0 * sheet_k() * SX, h / steps as f32 * sheet_k() * SY + 0.5, col);
        }
        ptext(c, &format!("{}°", p.temp.map(|v| v.to_string()).unwrap_or("--".into())), cx, top + 4.0, 88.0, Face::Roman, Color32::WHITE, Align2::CENTER_TOP);
        ptext(c, &if lang == Lang::Es { es_wind(&p.wind) } else { p.wind.clone() }, cx, 614.0 - 26.0 - 50.0, 48.0, Face::Roman, WIND_BLUE, Align2::CENTER_TOP);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_extended(c: &Canvas, a: &mut IsAssets, ctx: &Context, periods: &[Period], tz: &Zone, lang: Lang, t: f64) {
    panel(c, a, ctx, "middle_darkerpurple", 0.0, 0.0, 1458.0, 614.0);
    let w = Weather { periods: periods.to_vec(), ..Default::default() };
    let days: Vec<_> = simxl::week(&w, tz).into_iter().filter(|(_, p, _)| p.is_day).take(5).collect();
    let cols = [(0.0, 277.0), (286.0, 250.0), (546.0, 250.0), (806.0, 246.0), (1064.0, 394.0)];
    for (i, (x, w)) in cols.iter().enumerate() {
        panel(c, a, ctx, "middle_blue", *x, 49.0, *w, 331.0);
        panel(c, a, ctx, "middle_lightblue", *x, 380.0, *w, 106.0);
        panel(c, a, ctx, "middle_darkblue", *x, 486.0, *w, 128.0);
        let Some((name, p, low)) = days.get(i) else { continue };
        let cx = x + 125.0;
        let name = if lang == Lang::Es { es_day(name) } else { name.clone() };
        ptext(c, &name.to_uppercase(), cx, 0.0, 45.0, Face::BoldCn, Color32::WHITE, Align2::CENTER_TOP);
        icon(c, a, ctx, &p.icon, &p.short, true, x + 36.0, 65.0, 177.0, 159.0, t);
        let cond = simxl::week_text(&p.short);
        let cond = if lang == Lang::Es { es(&cond) } else { cond };
        for (j, l) in wrap_panel(c, &cond, 240.0, 42.0, Face::BoldCn).iter().take(2).enumerate() {
            ptext(c, l, cx, 250.0 + j as f32 * 52.0, 42.0, Face::BoldCn, Color32::WHITE, Align2::CENTER_TOP);
        }
        ptext(c, &p.temp.map(|v| v.to_string()).unwrap_or_default(), cx, 385.0, 88.0, Face::Roman, Color32::WHITE, Align2::CENTER_TOP);
        ptext(c, &low.map(|v| v.to_string()).unwrap_or_default(), cx, 500.0, 88.0, Face::Roman, LIGHT, Align2::CENTER_TOP);
    }
}

/// Almanac: today's and tomorrow's forecast highs and lows where the original shows averages and
/// records (the NWS feeds carry neither), then sunrise, sunset and the next four moon phases.
fn draw_almanac(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, profile: &Profile, tz: &Zone) {
    panel(c, a, ctx, "middle_darkerpurple", 0.0, 0.0, 1458.0, 49.0);
    panel(c, a, ctx, "middle_blue", 0.0, 49.0, 1458.0, 285.0);
    panel(c, a, ctx, "middle_purple", 0.0, 334.0, 1458.0, 280.0);
    let days: Vec<_> = simxl::week(wx, tz).into_iter().take(2).collect();
    for (i, (x, tx, label)) in [(405.0, 227.0, "Today"), (869.0, 723.0, "Tomorrow")].iter().enumerate() {
        ptext(c, label, if i == 0 { 106.0 } else { 637.0 }, 75.0, 52.0, Face::Roman, YELLOW, Align2::LEFT_TOP);
        ptext(c, "High", *tx, 161.0, 47.0, Face::Roman, Color32::WHITE, Align2::LEFT_TOP);
        ptext(c, "Low", *tx, 247.0, 47.0, Face::Roman, Color32::WHITE, Align2::LEFT_TOP);
        if let Some((_, p, low)) = days.get(i) {
            let high = if p.is_day { p.temp } else { None };
            ptext(c, &high.map(|v| format!("{v}°")).unwrap_or("--".into()), x + 70.0, 138.0, 79.0, Face::Roman, Color32::WHITE, Align2::CENTER_TOP);
            ptext(c, &low.map(|v| format!("{v}°")).unwrap_or("--".into()), x + 70.0, 226.0, 79.0, Face::Roman, Color32::WHITE, Align2::CENTER_TOP);
        }
    }
    let Some(home) = &profile.home else { return };
    let today = tz.date(Utc::now());
    if let Some((r, s)) = astro::sun_times(today, home.lat, home.lon) {
        ptext(c, "Sunrise", 55.0, 399.0 - 334.0 + 334.0, 52.0, Face::Roman, YELLOW, Align2::LEFT_TOP);
        ptext(c, "Sunset", 55.0, 497.0, 52.0, Face::Roman, YELLOW, Align2::LEFT_TOP);
        ptext(c, tz.fmt(r, "%l:%M %P").trim(), 278.0, 396.0, 57.0, Face::Roman, Color32::WHITE, Align2::LEFT_TOP);
        ptext(c, tz.fmt(s, "%l:%M %P").trim(), 280.0, 492.0, 57.0, Face::Roman, Color32::WHITE, Align2::LEFT_TOP);
    }
    let _ = Duration::days(1);
    for (i, (phase, when)) in astro::next_phases(Utc::now()).iter().enumerate() {
        let x = [559.0, 754.0, 948.0, 1142.0][i];
        ptext(c, phase.label(), x + 95.0, 334.0 + 20.0, 34.0, Face::Roman, YELLOW, Align2::CENTER_TOP);
        pic(c, a, ctx, &format!("weatherscan2/moonphases/{}.png", phase.label()), sx(PX + x + 21.0), sy(PY + 334.0 + 62.0), 147.0 * sheet_k(), 139.0 * sheet_k(), 0.0, 1);
        ptext(c, &tz.fmt(*when, "%b %e").replace("  ", " "), x + 95.0, 334.0 + 280.0 - 15.0 - 45.0, 39.0, Face::Roman, Color32::WHITE, Align2::CENTER_TOP);
    }
}

fn draw_travel(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, page: usize, t: f64) {
    panel(c, a, ctx, "middle_darkerpurple", 0.0, 0.0, 1458.0, 49.0);
    ptext(c, "Low", 1080.0, 0.0, 40.0, Face::BoldCn, LIGHT, Align2::CENTER_TOP);
    ptext(c, "High", 1250.0, 0.0, 40.0, Face::BoldCn, YELLOW, Align2::CENTER_TOP);
    for (i, city) in wx.travel.iter().skip(page * 6).take(6).enumerate() {
        let y = 49.0 + i as f32 * 94.0;
        panel(c, a, ctx, if i % 2 == 0 { "middle_blue" } else { "middle_darkblue" }, 0.0, y, 1458.0, 94.0);
        ptext(c, &city.place.name, 110.0, y + 18.0, 56.0, Face::BoldCn, Color32::WHITE, Align2::LEFT_TOP);
        let Some(di) = city.periods.iter().position(|p| p.is_day) else { continue };
        let p = &city.periods[di];
        icon(c, a, ctx, &p.icon, &p.short, true, 760.0, y - 4.0, 110.0, 100.0, t);
        let low = city.periods.get(di + 1).and_then(|n| n.temp);
        ptext(c, &low.map(|v| v.to_string()).unwrap_or_default(), 1080.0, y + 10.0, 66.0, Face::Roman, LIGHT, Align2::CENTER_TOP);
        ptext(c, &p.temp.map(|v| v.to_string()).unwrap_or_default(), 1250.0, y + 10.0, 66.0, Face::Roman, YELLOW, Align2::CENTER_TOP);
    }
}

/// The intro: the city's picture (a generic city when there's none), its name and the provider line.
fn draw_intro(c: &Canvas, a: &mut IsAssets, ctx: &Context, profile: &Profile, t: f64) {
    pic(c, a, ctx, "weatherscan2/backgrounds/city_bg.png", 0.0, 0.0, 1620.0, 1080.0, 0.0, 1);
    let name = profile.home.as_ref().map(|h| h.name.clone()).unwrap_or_default();
    let file = name.to_lowercase().replace(['.', '\''], "").replace(' ', "_");
    pic(c, a, ctx, &format!("weatherscan2/backgrounds/{file}_bg.png"), 0.0, 0.0, 1620.0, 1080.0, 0.0, 1);
    // Dark band across the top, fading out to the right (one pixel column at a time).
    let cols = (640.0 * c.s) as i32;
    for i in 0..cols {
        let f = i as f32 / cols as f32;
        let k = if f < 0.22 { 1.0 } else { 1.0 - (f - 0.22) / 0.78 };
        c.p.rect_filled(egui::Rect::from_min_size(c.o + egui::vec2(i as f32, 0.0), egui::vec2(1.0, 299.0 * SY * c.s)), 0.0, Color32::from_rgba_unmultiplied(16, 16, 16, (k * 255.0) as u8));
    }
    pic(c, a, ctx, "weatherscan2/assets/arc_sidewhite.png", 0.0, 0.0, 463.0, 1080.0, 0.0, 1);
    let provider = if profile.ws2_provider.trim().is_empty() { "your local cable provider".to_string() } else { profile.ws2_provider.clone() };
    let year = Utc::now().format("%Y").to_string();
    ftext(c, &crate::config::brand(&profile.ws2_tagline, &provider, &year), 200.0, 182.0, 45.2, Face::Roman, Color32::WHITE, Align2::LEFT_TOP);
    pic(c, a, ctx, "weatherscan2/assets/wxScanLogo_large.png", 405.0, 620.0, 766.0, 90.0, 0.0, 1);
    ftext(c, &name, 405.0, 745.0, 83.0, Face::Roman, Color32::WHITE, Align2::LEFT_TOP);
    // The grey "weatherscan" strip drifting left along the bottom.
    let tile = 240.0;
    let off = ((t * 60.0) as f32) % tile;
    let mut x = -off;
    while x < 1620.0 {
        pic(c, a, ctx, "weatherscan2/assets/wxscan_crawlgrey.png", x, 808.0, tile, 44.0, 0.0, 1);
        x += tile;
    }
}

/// The L-bar: location, "now", temperature and icon, one reading at a time, and the mini radar.
#[allow(clippy::too_many_arguments)]
fn draw_lbar(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, profile: &Profile, t: f64, radar: &mut dyn FnMut(&Canvas, (f32, f32, f32, f32))) {
    let name = profile.ldl_name();
    ftext(c, &name, 164.0, 310.0, 39.0, Face::Interstate, INK, Align2::LEFT_TOP);
    if let Some(o) = &wx.cc {
        ftext(c, "now", 169.0, 382.0, 52.0, Face::InterstateBlack, INK, Align2::LEFT_TOP);
        ftext(c, &format!("{}°", fmt_temp(o.temp_f)), 202.0, 454.0, 76.0, Face::Interstate, INK, Align2::LEFT_TOP);
        era_icon(c, a, ctx, "small", &o.icon, &o.text, o.is_day, 330.7, 395.75, 168.0, 151.0, t, 30);
        let items = [
            o.text.clone(),
            format!("wind {}", simxl::wind(o)),
            format!("gusts {}", simxl::gusts(o)),
            format!("humidity {}", o.rh.map(|h| format!("{}%", h.round() as i64)).unwrap_or("N/A".into())),
            format!("dew point {}°", fmt_temp(o.dew_f)),
            format!("pressure {} {}", o.pressure_in.map(|p| format!("{p:.2}")).unwrap_or("N/A".into()), o.trend),
            format!("visibility {}", simxl::visibility(o)),
        ];
        let line = &items[(t / OBS_SECS) as usize % items.len()];
        ftext(c, line, 169.9, 551.0, 34.0, Face::Interstate, INK, Align2::LEFT_TOP);
    } else {
        ftext(c, "no report", 166.0, 467.0, 53.0, Face::Interstate, INK, Align2::LEFT_TOP);
    }
    // Mini radar.
    let (x, y, w, h) = MINI_RADAR;
    let clip = c.p.with_clip_rect(c.rect(x * SX, y * SY, w * SX, h * SY));
    let mc = Canvas { p: &clip, o: c.o, s: c.s };
    radar(&mc, MINI_RADAR);
    pic(c, a, ctx, "weatherscan2/assets/middle_darkerpurple.png", 0.0, 637.0, 505.0, 43.0, 0.0, 1);
    pic(c, a, ctx, "weatherscan2/assets/precip-legend-mini.png", 119.0, 652.0, 126.0, 20.0, 0.0, 1);
    ftext(c, "PAST 3 HOURS", 258.0, 645.0, 25.5, Face::Interstate, Color32::WHITE, Align2::LEFT_TOP);
}

/// The ticker (nearby cities scrolling at 202.5 px/s) and the ad crawl (189 px/s).
fn draw_lower(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, profile: &Profile, t: f64) {
    c.fill(504.0 * SX, 900.0 * SY, 1116.0 * SX, 43.0 * SY, TICKER_BG);
    let mut items: Vec<String> = simxl::nearby_cities(wx).iter().map(|(n, o)| format!("{n} {}° {}", fmt_temp(o.temp_f), o.text)).collect();
    if items.is_empty() {
        items.push(profile.ldl_name());
    }
    let text = items.join("     ");
    let tw = width(c, &text, 40.0, Face::Interstate) + 160.0;
    let x = 1620.0 - ((t * TICKER_SPEED) as f32 % (tw + 1116.0));
    let clip = c.p.with_clip_rect(c.rect(650.0 * SX, 900.0 * SY, 970.0 * SX, 43.0 * SY));
    let tc = Canvas { p: &clip, o: c.o, s: c.s };
    ftext(&tc, &text, x, 900.0, 40.0, Face::Interstate, Color32::WHITE, Align2::LEFT_TOP);
    pic(c, a, ctx, "weatherscan2/assets/tickerArrow.png", 504.0, 900.0, 150.0, 42.0, 0.0, 1);
    ftext(c, "Currently", 510.0, 903.0, 34.0, Face::InterstateBoldCn, INK, Align2::LEFT_TOP);

    c.fill(504.0 * SX, 942.0 * SY, 1116.0 * SX, 57.0 * SY, CRAWL_BG);
    let msgs: Vec<&String> = if profile.crawl_enabled { profile.crawl.iter().filter(|m| !m.trim().is_empty()).collect() } else { Vec::new() };
    if msgs.is_empty() {
        return;
    }
    let msg = msgs.iter().map(|m| m.as_str()).collect::<Vec<_>>().join("          ");
    let mw = width(c, &msg, 45.3, Face::Roman);
    let x = 1620.0 - ((t * CRAWL_SPEED) as f32 % (mw + 1116.0));
    let clip = c.p.with_clip_rect(c.rect(504.0 * SX, 942.0 * SY, 1116.0 * SX, 57.0 * SY));
    let cc = Canvas { p: &clip, o: c.o, s: c.s };
    ftext(&cc, &msg, x, 946.0, 45.3, Face::Roman, INK, Align2::LEFT_TOP);
}

// ---------------------------------------------------------------- Weatherscan v1 (2003-2005)

/// Weatherscan v1 (MistWeatherMedia/weatherscan-v1): the slides fill the screen over `core_bg`;
/// the upper display line runs along the top, "Up Next" or the ad crawl, the clock and the
/// logos along the bottom (weatherscan.css .udl, .upnext-ticker, #crawl-main, #date-time).
#[allow(clippy::too_many_arguments)]
fn draw_v1(
    c: &Canvas,
    ctx: &Context,
    a: &mut IsAssets,
    lineup: &[(Package, Screen)],
    current: usize,
    t: f64,
    since_start: f64,
    wx: &Weather,
    profile: &Profile,
    tz: &Zone,
    radar: &mut dyn FnMut(&Canvas, (f32, f32, f32, f32)),
) {
    let Some(&(pkg, screen)) = lineup.get(current) else { return };
    if screen == Intro {
        draw_intro_v1(c, a, ctx, profile, tz, t);
        return;
    }
    let bg = slide_bg(screen);
    pic(c, a, ctx, &format!("weatherscan2/backgrounds/{bg}.png"), 0.0, 0.0, 1620.0, 1080.0, 0.0, 1);
    draw_slide(c, a, ctx, screen, t, wx, profile, tz, radar);

    draw_udl(c, wx, profile, since_start);
    // The ad crawl runs through most of each minute; "Up Next" shows around it (crawl.js adCrawl,
    // extras.js: an 8 s up-next slot, then about 52 s of crawl).
    let msgs: Vec<&str> = if profile.crawl_enabled { profile.crawl.iter().map(|m| m.trim()).filter(|m| !m.is_empty()).collect() } else { Vec::new() };
    let phase = since_start % 60.0;
    if msgs.is_empty() || phase < 8.0 {
        let next = up_next(lineup, current, pkg, wx, profile);
        ftext(c, &format!("Up Next...{next}"), 189.0, 937.0, 47.0, Face::Bold, YELLOW, Align2::LEFT_TOP);
    } else {
        let msg = msgs.join("          ");
        let mw = width(c, &msg, 52.0, Face::Bold);
        let x = 178.0 + 698.0 - (((phase - 8.0) * CRAWL_SPEED) as f32 % (mw + 696.0));
        let clip = c.p.with_clip_rect(c.rect(180.0 * SX, 933.0 * SY, 696.0 * SX, 70.0 * SY));
        let cc = Canvas { p: &clip, o: c.o, s: c.s };
        ftext(&cc, &msg, x, 935.0, 52.0, Face::Bold, LIGHT, Align2::LEFT_TOP);
    }
    // "Nov 19 3:32:07am", right-aligned above the logos.
    let now = Utc::now();
    let clock = format!("{} {}", tz.fmt(now, "%b %-d"), tz.fmt(now, "%-I:%M:%S%P"));
    ftext(c, &clock, 1273.0, 927.0, 43.0, Face::Bold, LIGHT, Align2::RIGHT_BOTTOM);
    pic(c, a, ctx, "weatherscan2/assets/wxScanLogo.png", 904.0, 939.0, 369.0, 41.0, 0.0, 1);
    pic(c, a, ctx, "weatherscan2/assets/twcLogo.png", 1333.5, 892.0, 120.5, 87.0, 0.0, 1);
    // Top right, in the black band: bottom 934, right 157, about 54 high at 1.4x.
    provider_logo(c, a, ctx, &profile.ws2_provider_logo, 1463.0, 146.0, 75.6, 520.0);
}

/// What "Up Next..." names: the next package's place or subject (slides.js upNextTickTtls).
fn up_next(lineup: &[(Package, Screen)], current: usize, pkg: Package, wx: &Weather, profile: &Profile) -> String {
    let next = lineup.iter().skip(current + 1).chain(lineup.iter().take(current)).map(|(p, _)| *p).find(|p| *p != pkg && *p != Package::Intro).unwrap_or(pkg);
    let home = profile.home.as_ref().map(|h| h.name.clone()).unwrap_or_default();
    match next {
        Package::Intro => "Welcome".into(),
        Package::Forecast | Package::MiniCore => home,
        Package::ExtraLocal => extra_city(wx).map(|x| x.place.name.clone()).unwrap_or(home),
        Package::Spanish => "Espanol".into(),
        Package::Travel => "Travel Forecast".into(),
        Package::Airport => "Airport Conditions".into(),
        Package::Radar => "Radar".into(),
    }
}

/// The upper display line: one reading every 4 s, the label plain and the value bold (loops.js).
fn draw_udl(c: &Canvas, wx: &Weather, profile: &Profile, t: f64) {
    let mut items: Vec<(String, String)> = Vec::new();
    match &wx.cc {
        Some(o) => {
            items.push(("Currently at".into(), profile.ldl_name()));
            items.push(("Currently".into(), o.text.clone()));
            items.push(("Currently".into(), format!("{}°", fmt_temp(o.temp_f))));
            let feels = if o.temp_f.unwrap_or(0.0) > 65.0 { ("Heat Index", o.heat_index_f) } else { ("Wind Chill", o.wind_chill_f) };
            if let Some(v) = feels.1 {
                if (v - o.temp_f.unwrap_or(v)).abs() >= 1.0 {
                    items.push((format!("Current {}", feels.0), format!("{}°", fmt_temp(Some(v)))));
                }
            }
        }
        None => items.push(("Currently".into(), "No Report".into())),
    }
    if let Some(p) = wx.periods.first() {
        items.push(("Forecast for".into(), profile.ldl_name()));
        items.push((p.name.clone(), p.short.clone()));
        if let Some(temp) = p.temp {
            items.push((format!("{}'s {}", p.name, if p.is_day { "High" } else { "Low" }), format!("{temp}°")));
        }
    }
    let (label, value) = &items[(t / 4.0) as usize % items.len()];
    let label = format!("{label}  ");
    ftext(c, &label, 201.0, 96.0, 45.5, Face::Roman, YELLOW, Align2::LEFT_TOP);
    let x = 201.0 + width(c, &label, 45.5, Face::Roman);
    // Leave room for the provider logo at the top right.
    let room = if profile.ws2_provider_logo.is_empty() { 1460.0 } else { 1180.0 } - x;
    let mut size = 45.5;
    while size > 30.0 && width(c, value, size, Face::Bold) > room {
        size -= 1.5;
    }
    ftext(c, value, x, 96.0 + (45.5 - size) * 0.8, size, Face::Bold, YELLOW, Align2::LEFT_TOP);
}

/// The v1 city intro (slides.js cityIntro): the city's picture, the yellow arc, the black band
/// along the bottom, the wordmark sliding in for 2 s, then the TWC logo and the city's name.
fn draw_intro_v1(c: &Canvas, a: &mut IsAssets, ctx: &Context, profile: &Profile, tz: &Zone, t: f64) {
    pic(c, a, ctx, "weatherscan2/backgrounds/city_bg.png", 0.0, 0.0, 1620.0, 1080.0, 0.0, 1);
    let name = profile.home.as_ref().map(|h| h.name.clone()).unwrap_or_default();
    let file = name.to_lowercase().replace(['.', '\''], "").replace(' ', "_");
    pic(c, a, ctx, &format!("weatherscan2/backgrounds/{file}_bg.png"), 0.0, 0.0, 1620.0, 1080.0, 0.0, 1);
    let fade = |from: f64| ((t - from) / 0.5).clamp(0.0, 1.0) as f32;
    let dark = |alpha: f32| Color32::from_rgba_unmultiplied(16, 16, 16, (alpha * 255.0) as u8);
    // Top gradient (206 high, solid to 22% then clear to the right) and the bottom band's gradient
    // (solid from the right to 53%, clear by 93%).
    let cols = (640.0 * c.s) as i32;
    for i in 0..cols {
        let f = i as f32 / cols as f32;
        let top = if f < 0.22 { 1.0 } else { 1.0 - (f - 0.22) / 0.78 };
        let low = ((f - 0.07) / 0.40).clamp(0.0, 1.0);
        let colx = c.o.x + i as f32;
        c.p.rect_filled(egui::Rect::from_min_size(egui::pos2(colx, c.o.y), egui::vec2(1.0, 206.0 * SY * c.s)), 0.0, dark(top * fade(0.0)));
        c.p.rect_filled(egui::Rect::from_min_size(egui::pos2(colx, c.o.y + 757.0 * SY * c.s), egui::vec2(1.0, 111.0 * SY * c.s)), 0.0, dark(low * fade(0.0)));
    }
    c.fill(0.0, 868.0 * SY, 640.0, 212.0 * SY, dark(fade(0.0)));
    // Grey "weatherscan" strip drifting right at 40% (.scrollingtext).
    let off = (t * 100.0) as f32 % 270.0;
    let mut x = -270.0 + off;
    while x < 1620.0 {
        pic(c, a, ctx, "weatherscan2/assets/wxscan_crawlgrey.png", x, 717.0, 270.0, 48.0, 0.0, 1);
        x += 270.0;
    }
    pic(c, a, ctx, "weatherscan2/assets/arc_sideyellow.png", 0.0, 0.0, 444.0, 1080.0, 0.0, 1);
    // The wordmark slides from right: 288 to right: 510 over 2 s.
    let slide = (t / 2.0).clamp(0.0, 1.0) as f32;
    let right = 288.0 + (510.0 - 288.0) * slide;
    pic(c, a, ctx, "weatherscan2/assets/wxScanLogo_large.png", 1620.0 - right - 697.0, 758.0, 697.0, 75.0, 0.0, 1);
    if t >= 2.0 {
        pic(c, a, ctx, "weatherscan2/assets/twcLogo_Website.png", 0.0, 0.0, 1620.0, 1080.0, 0.0, 1);
        ftext(c, &name, 405.0, 637.0, 83.0, Face::Bold, Color32::WHITE, Align2::LEFT_TOP);
    }
    if t < 6.5 {
        let provider = if profile.ws2_provider.trim().is_empty() { "your local cable provider".to_string() } else { profile.ws2_provider.clone() };
        ftext(c, &crate::config::brand(&profile.ws2_tagline, &provider, &tz.fmt(Utc::now(), "%Y")), 175.0, 89.0, 45.2, Face::Bold, Color32::WHITE, Align2::LEFT_TOP);
    } else if t >= 7.0 {
        let provider = if profile.ws2_provider.trim().is_empty() { "your local cable provider".to_string() } else { profile.ws2_provider.clone() };
        ftext(c, &crate::config::brand(&profile.ws2_copyright, &provider, &tz.fmt(Utc::now(), "%Y")), 174.0, 117.0, 20.5, Face::Bold, Color32::WHITE, Align2::LEFT_TOP);
    }
}

/// The picture behind a slide (slides.js groupBackgrounds).
fn slide_bg(screen: Screen) -> &'static str {
    match screen {
        Travel(_) => "travel_bg",
        AirportLocal(_) | AirportNational(_) => "airport_bg",
        _ => "core_bg",
    }
}

/// A weather icon of the look's set (medium or small) in a panel-coordinate box.
#[allow(clippy::too_many_arguments)]
fn sized_icon(c: &Canvas, a: &mut IsAssets, ctx: &Context, size: &str, o: &Obs, x: f32, y: f32, w: f32, h: f32, t: f64) {
    era_icon(c, a, ctx, size, &o.icon, &o.text, o.is_day, sx(PX + x), sy(PY + y), w * sheet_k(), h * sheet_k(), t, 30);
}

/// "Current Airport Conditions" for one airport near home (weatherscan.css .airport-conditions):
/// arrivals and departures with their delay and reason from the FAA, and the airport's weather.
fn draw_airport_local(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, i: usize, t: f64) {
    let Some(ap) = wx.airports.get(i) else {
        ptext(c, "Data Not Available", 729.0, 256.0, 75.0, Face::BoldCn, LIGHT, Align2::CENTER_TOP);
        return;
    };
    panel(c, a, ctx, "middle_darkerpurple", 0.0, 0.0, 1458.0, 49.0);
    ptext(c, &ap.name, 135.0, 1.0, 43.0, Face::Bold, Color32::WHITE, Align2::LEFT_TOP);
    panel(c, a, ctx, "middle_darkblue", 0.0, 49.0, 850.0, 260.0);
    panel(c, a, ctx, "middle_darkblue", 0.0, 318.0, 850.0, 296.0);
    panel(c, a, ctx, "middle_darkblue", 860.0, 49.0, 598.0, 565.0);
    let d = &ap.delays;
    for (head, hx, top, delay, reason) in [("Arrivals", 97.0, 77.0, &d.arrival, &d.arrival_reason), ("Departures", 66.0, 348.0, &d.departure, &d.departure_reason)] {
        ptext(c, head, hx, top, 55.0, Face::Bold, YELLOW, Align2::LEFT_TOP);
        let (dy, ry) = if top < 100.0 { (177.0, 261.0) } else { (433.0, 505.0) };
        ptext(c, "DELAY", 129.0, dy, 39.0, Face::Bold, LIGHT, Align2::LEFT_TOP);
        ptext(c, delay, 410.0, dy - 9.0, 48.0, Face::Bold, LIGHT, Align2::LEFT_TOP);
        ptext(c, "REASON", 129.0, ry, 39.0, Face::Bold, LIGHT, Align2::LEFT_TOP);
        let reason = if reason.is_empty() { "--" } else { reason.as_str() };
        let mut size = 48.0;
        while size > 28.0 && width(c, reason, size * sheet_k(), Face::Bold) / sheet_k() > 420.0 {
            size -= 2.0;
        }
        ptext(c, reason, 410.0, ry - 9.0, size, Face::Bold, LIGHT, Align2::LEFT_TOP);
    }
    ptext(c, "Source: FAA", 80.0, 572.0, 34.0, Face::Bold, YELLOW, Align2::LEFT_TOP);
    match &ap.obs {
        Some(o) => {
            sized_icon(c, a, ctx, "medium", o, 977.0, 35.0, 242.0, 218.0, t);
            for (k, line) in wrap_panel(c, &o.text, 400.0, 45.0, Face::Bold).iter().take(2).enumerate() {
                ptext(c, line, 1105.0, 322.0 + k as f32 * 58.0, 45.0, Face::Bold, LIGHT, Align2::CENTER_TOP);
            }
            ptext(c, &format!("{}°", fmt_temp(o.temp_f)), 1106.0, 471.0, 123.0, Face::Bold, LIGHT, Align2::CENTER_TOP);
        }
        None => ptext(c, "No Report", 1105.0, 300.0, 56.0, Face::BoldCn, LIGHT, Align2::CENTER_TOP),
    }
}

/// A page of four national airports: name, temperature, icon and departure delay (.national-airports).
fn draw_airport_national(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, page: usize, t: f64) {
    panel(c, a, ctx, "middle_darkerpurple", 0.0, 0.0, 1458.0, 49.0);
    ptext(c, "TEMP", 817.0, 5.0, 39.0, Face::Bold, YELLOW, Align2::RIGHT_TOP);
    ptext(c, "DELAY", 1278.0, 5.0, 39.0, Face::Bold, YELLOW, Align2::RIGHT_TOP);
    panel(c, a, ctx, "middle_darkblue", 0.0, 49.0, 1458.0, 565.0);
    ptext(c, "Source: FAA", 1278.0, 52.0, 34.0, Face::Bold, YELLOW, Align2::RIGHT_TOP);
    const NAME_X: [f32; 4] = [85.0, 41.0, 41.0, 68.0];
    const ROW_Y: [f32; 4] = [99.0, 236.0, 374.0, 511.0];
    for (r, ap) in wx.national_airports.iter().skip(page * 4).take(4).enumerate() {
        let y = ROW_Y[r];
        let mut size = 51.7;
        while size > 36.0 && width(c, &ap.name, size * sheet_k(), Face::BoldCn) / sheet_k() > 640.0 - NAME_X[r] {
            size -= 1.5;
        }
        ptext(c, &ap.name, NAME_X[r], y, size, Face::BoldCn, Color32::WHITE, Align2::LEFT_TOP);
        if let Some(o) = &ap.obs {
            ptext(c, &fmt_temp(o.temp_f), 764.0, y - 3.0, 62.0, Face::Bold, LIGHT, Align2::CENTER_TOP);
            sized_icon(c, a, ctx, "small", o, 813.0, y - 44.0, 167.0, 151.0, t);
        }
        ptext(c, &ap.delays.departure, 1278.0, y + 8.0, 47.6, Face::Bold, LIGHT, Align2::RIGHT_TOP);
    }
}

/// The provider's logo, scaled to `h` high (at most `max_w` wide), its bottom-right corner at
/// (`right`, `bottom`) in frame coordinates (weatherscan.css .provider: scale 1.4 from the bottom right).
#[allow(clippy::too_many_arguments)]
fn provider_logo(c: &Canvas, a: &mut IsAssets, ctx: &Context, logo: &str, right: f32, bottom: f32, h: f32, max_w: f32) {
    if logo.is_empty() {
        return;
    }
    let rel = format!("weatherscan2/tvproviders/{logo}.png");
    let Some((pw, ph)) = pic_size(a, ctx, &rel) else { return };
    let (mut w, mut hh) = (h * pw / ph.max(1.0), h);
    if w > max_w {
        hh *= max_w / w;
        w = max_w;
    }
    pic(c, a, ctx, &rel, right - w, bottom - hh, w, hh, 0.0, 1);
}
