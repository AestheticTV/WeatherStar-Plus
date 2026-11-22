//! The Weatherscan Local personality, after the layout and timing of
//! MistWeatherMedia/weatherscan-local (GPL-3.0; its slide backdrops, icons, moon pictures,
//! fonts and narration clips are in the datapack's weatherscan/ folder with that licence).
//! Same NWS data as the other personalities; the code here is our own.

use crate::astro;
use crate::config::Profile;
use crate::nws::{Obs, Period, Weather};
use crate::sim::{fmt_temp, station_label, Canvas, Zone};
use crate::simis::{pic, IsAssets};
use crate::simxl;
use chrono::{Duration, Utc};
use egui::{Align2, Color32, Context, FontFamily, FontId};
use std::path::PathBuf;

/// The Weatherscan frame is 1620 x 1080; the screen is 640 x 480.
const SX: f32 = 640.0 / 1620.0;
const SY: f32 = 480.0 / 1080.0;
const GOLD: Color32 = Color32::from_rgb(0xdd, 0xc8, 0x79);
const LIGHT: Color32 = Color32::from_rgb(0xe8, 0xe8, 0xe8);
const AD_BOX: Color32 = Color32::from_rgb(0x06, 0x15, 0x2a);
/// Timing (weatherscan-local js/slides.js slideLength, js/crawl.js, js/config.js crawlInterval).
const SLIDE: f64 = 10.0;
const AD_SPEED: f64 = 120.0;
const AD_INTERVAL: f64 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Screen {
    Intro,
    Provider,
    UpNext(Package),
    Bulletin,
    Doppler,
    RegionalRadar,
    RegionalSat(usize),
    Current(Lang),
    Nearby(Lang, usize),
    DayDesc(usize),
    Extended(Lang),
    Almanac(Lang),
    ExtraCurrent,
    ExtraDayDesc(usize),
    ExtraExtended,
    /// One airport near home: FAA delay and the airport's weather.
    AirportLocal(usize),
    /// A page of four national airports.
    AirportNational(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lang {
    En,
    Es,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Package {
    Forecast,
    ExtraLocal,
    MiniCore,
    Spanish,
    Airport,
}

use Screen::*;

impl Package {
    fn skeleton(self) -> &'static str {
        match self {
            Package::Forecast => "upnext-slide-skeleton-forecast",
            Package::ExtraLocal => "upnext-slide-skeleton-extralocal",
            Package::MiniCore => "upnext-slide-skeleton-minicore",
            Package::Spanish => "upnext-slide-skeleton-spanish",
            Package::Airport => "upnext-slide-skeleton-airport",
        }
    }

    /// The package's slides after its up-next slide (weatherscan-local js/config.js).
    fn slides(self, bulletin: bool, nearby_pages: usize, sat_loops: usize, airports: usize) -> Vec<(Screen, f64)> {
        let mut v = Vec::new();
        match self {
            Package::Forecast => {
                if bulletin {
                    v.push((Bulletin, SLIDE));
                }
                v.push((Doppler, SLIDE * 2.0));
                v.push((Current(Lang::En), SLIDE));
                for i in 0..nearby_pages {
                    v.push((Nearby(Lang::En, i), SLIDE));
                }
                v.push((Doppler, SLIDE * 2.0));
                for i in 0..3 {
                    v.push((DayDesc(i), SLIDE));
                }
                v.push((Extended(Lang::En), SLIDE));
                v.push((Almanac(Lang::En), SLIDE));
                for i in 0..sat_loops {
                    v.push((RegionalSat(i), SLIDE * 2.0));
                }
                v.push((RegionalRadar, SLIDE * 2.0));
                v.push((Doppler, SLIDE * 2.0));
            }
            Package::ExtraLocal => {
                v.push((ExtraCurrent, SLIDE));
                for i in 0..3 {
                    v.push((ExtraDayDesc(i), SLIDE));
                }
                v.push((ExtraExtended, SLIDE));
            }
            Package::MiniCore => {
                v.push((Doppler, SLIDE * 2.0));
                v.push((Current(Lang::En), SLIDE));
                for i in 0..3 {
                    v.push((DayDesc(i), SLIDE));
                }
                v.push((Extended(Lang::En), SLIDE));
                v.push((Doppler, SLIDE * 2.0));
            }
            Package::Spanish => {
                v.push((Current(Lang::Es), SLIDE));
                for i in 0..nearby_pages {
                    v.push((Nearby(Lang::Es, i), SLIDE));
                }
                v.push((Extended(Lang::Es), SLIDE));
                v.push((Almanac(Lang::Es), SLIDE));
            }
            Package::Airport => {
                // slides.js airportConditions and nationalAirports: one slide length per airport, two national pages.
                for i in 0..airports {
                    v.push((AirportLocal(i), SLIDE));
                }
                for i in 0..2 {
                    v.push((AirportNational(i), SLIDE));
                }
            }
        }
        v
    }
}

fn title(s: Screen) -> &'static str {
    match s {
        Bulletin => "Weather Bulletin",
        Doppler => "Local Doppler",
        RegionalRadar => "Regional Radar",
        RegionalSat(_) => "Regional Satellite",
        Current(Lang::En) | ExtraCurrent => "Current Conditions",
        Nearby(Lang::En, _) => "Nearby Cities",
        DayDesc(_) | ExtraDayDesc(_) => "Local Forecast",
        Extended(Lang::En) | ExtraExtended => "Extended Forecast",
        Almanac(Lang::En) => "Almanac",
        Current(Lang::Es) => "Condiciones Actuales",
        Nearby(Lang::Es, _) => "Ciudades Cercanas",
        Extended(Lang::Es) => "Pronóstico Extendido",
        Almanac(Lang::Es) => "Almanaque",
        AirportLocal(_) => "Local Airport Conditions",
        AirportNational(_) => "Airport Delays",
        _ => "",
    }
}

/// The whole lineup: the intro once, then each chosen package after its up-next slide.
pub fn screens(wx: &Weather, packages: &[Package], with_intro: bool, radar: bool, sat_loops: usize) -> Vec<(Screen, f64)> {
    let mut v = Vec::new();
    if with_intro {
        v.push((Intro, SLIDE));
        v.push((Provider, SLIDE));
    }
    let nearby_pages = simxl::nearby_cities(wx).len().div_ceil(4).clamp(1, 2);
    for p in packages {
        if *p == Package::ExtraLocal && extra_city(wx).is_none() {
            continue;
        }
        v.push((UpNext(*p), SLIDE));
        v.extend(p.slides(!wx.alerts.is_empty(), nearby_pages, sat_loops, wx.airports.len()).into_iter().filter(|(s, _)| radar || !matches!(s, Doppler | RegionalRadar)));
    }
    v
}

/// The second ("extra local") city: the first regional city that isn't home.
pub(crate) fn extra_city(wx: &Weather) -> Option<&crate::nws::CityWx> {
    wx.regional.iter().skip(1).find(|c| c.obs.is_some() && !c.periods.is_empty())
}

// ---------------------------------------------------------------- fonts

#[derive(Clone, Copy)]
enum Face {
    Regular,
    Bold,
    MedCn,
    Ext,
    HelvCn,
}

const FACES: [(&str, &str, &str); 5] = [
    ("wsreg", "Berthold Akzidenz Grotesk BE Regular", "arial.ttf"),
    ("wsbold", "Berthold Akzidenz Grotesk BE Bold", "arialbd.ttf"),
    ("wsmedcn", "Berthold Akzidenz Grotesk BE Medium Condensed", "arialnb.ttf"),
    ("wsext", "Berthold Akzidenz Grotesk BE Extended", "arial.ttf"),
    ("wshelvcn", "HelveticaNeueLT-BoldCond", "arialnb.ttf"),
];

/// Registers the Weatherscan faces from the datapack's weatherscan/fonts, else Windows' Arial.
pub fn add_fonts(defs: &mut egui::FontDefinitions, pack: &mut dyn FnMut(&str) -> Option<Vec<u8>>) {
    let windows = std::env::var("WINDIR").map(|w| PathBuf::from(w).join("Fonts")).unwrap_or_else(|_| PathBuf::from("C:/Windows/Fonts"));
    for (family, stem, system) in FACES {
        let found = pack(&format!("weatherscan/fonts/{stem}"))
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
        Face::Regular => "wsreg",
        Face::Bold => "wsbold",
        Face::MedCn => "wsmedcn",
        Face::Ext => "wsext",
        Face::HelvCn => "wshelvcn",
    };
    FontId::new(size * SY * s, FontFamily::Name(name.into()))
}

/// Text at Weatherscan frame coordinates (1620 x 1080) with a soft drop shadow.
#[allow(clippy::too_many_arguments)]
fn text(c: &Canvas, s: &str, x: f32, y: f32, size: f32, face: Face, color: Color32, align: Align2) {
    let id = font(face, size, c.s);
    let at = c.pt(x * SX, y * SY);
    c.p.text(at + egui::vec2(1.5, 1.5) * c.s, align, s, id.clone(), Color32::from_black_alpha(180));
    c.p.text(at, align, s, id, color);
}

fn width(c: &Canvas, s: &str, size: f32, face: Face) -> f32 {
    let id = font(face, size, c.s);
    c.p.ctx().fonts(|f| f.layout_no_wrap(s.to_string(), id, Color32::WHITE).size().x) / c.s / SX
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

// ---------------------------------------------------------------- icons and words

/// The Weatherscan icon number (weather.com's 0-47 condition codes) for an NWS condition.
fn icon_code(code: &str, desc: &str, day: bool) -> u32 {
    let dn = |d: u32, n: u32| if day { d } else { n };
    match code {
        "skc" => dn(32, 31),
        "few" => dn(34, 33),
        "sct" => dn(30, 29),
        "bkn" => dn(28, 27),
        "ovc" => 26,
        "wind_skc" | "wind_few" | "wind_sct" | "wind_bkn" | "wind_ovc" => 24,
        "snow" => if desc.to_lowercase().contains("heavy") { 42 } else { 16 },
        "blizzard" => 43,
        "rain_snow" => 5,
        "rain_sleet" => 6,
        "snow_sleet" => 7,
        "fzra" | "rain_fzra" | "snow_fzra" => 10,
        "sleet" => 18,
        "rain" => if desc.to_lowercase().contains("heavy") { 40 } else { 12 },
        "rain_showers" => 11,
        "rain_showers_hi" => dn(39, 45),
        "tsra" => 4,
        "tsra_sct" => dn(38, 47),
        "tsra_hi" => 37,
        "tornado" => 0,
        "tropical_storm" => 1,
        "hurricane" => 2,
        "dust" => 19,
        "fog" => 20,
        "haze" => 21,
        "smoke" => 22,
        "cold" => 25,
        "hot" => 36,
        _ => {
            let d = desc.to_lowercase();
            if d.contains("thunder") { 4 } else if d.contains("snow") { 16 } else if d.contains("drizzle") { 9 } else if d.contains("shower") { 11 } else if d.contains("rain") { 12 } else if d.contains("fog") { 20 } else if d.contains("mostly cloudy") { dn(28, 27) } else if d.contains("partly") { dn(30, 29) } else if d.contains("cloud") { 26 } else { dn(32, 31) }
        }
    }
}

/// Icons with words on them have Spanish copies.
#[allow(clippy::too_many_arguments)]
fn icon(c: &Canvas, a: &mut IsAssets, ctx: &Context, code: &str, desc: &str, day: bool, lang: Lang, x: f32, y: f32, w: f32, h: f32) {
    let n = icon_code(code, desc, day);
    let spanish = [8, 10, 19, 20, 21, 22, 23, 24, 25, 36, 44];
    let rel = if lang == Lang::Es && spanish.contains(&n) { format!("weatherscan/icons/{n}spanish.png") } else { format!("weatherscan/icons/{n}.png") };
    pic(c, a, ctx, &rel, x, y, w, h, 0.0, 1);
}

/// Spanish words for the common NWS condition phrases (best effort, word by word).
pub(crate) fn es(s: &str) -> String {
    let mut out = s.to_string();
    for (en, sp) in [
        ("Mostly Sunny", "Mayormente Soleado"), ("Partly Sunny", "Parcialmente Soleado"), ("Mostly Clear", "Mayormente Despejado"),
        ("Partly Cloudy", "Parcialmente Nublado"), ("Mostly Cloudy", "Mayormente Nublado"), ("Chance", "Probabilidad de"),
        ("Slight", "Ligera"), ("Showers", "Chubascos"), ("Thunderstorms", "Tormentas"), ("Light", "Ligera"), ("Heavy", "Fuerte"),
        ("Sunny", "Soleado"), ("Clear", "Despejado"), ("Cloudy", "Nublado"), ("Overcast", "Cubierto"), ("Fog", "Niebla"),
        ("Haze", "Bruma"), ("Rain", "Lluvia"), ("Snow", "Nieve"), ("Drizzle", "Llovizna"), ("Sleet", "Aguanieve"),
        ("Freezing", "Helada"), ("Windy", "Ventoso"), ("Breezy", "Ventoso"), ("And", "y"), ("and", "y"), ("then", "luego"),
        ("Likely", "Probable"), ("Mist", "Neblina"), ("Smoke", "Humo"), ("Fair", "Despejado"),
    ] {
        out = out.replace(en, sp);
    }
    out
}

pub(crate) fn es_day(en: &str) -> String {
    match en {
        "Mon" => "Lun", "Tue" => "Mar", "Wed" => "Mié", "Thu" => "Jue", "Fri" => "Vie", "Sat" => "Sáb", "Sun" => "Dom",
        "Monday" => "Lunes", "Tuesday" => "Martes", "Wednesday" => "Miércoles", "Thursday" => "Jueves", "Friday" => "Viernes",
        "Saturday" => "Sábado", "Sunday" => "Domingo",
        other => other,
    }
    .to_string()
}

pub(crate) fn es_wind(w: &str) -> String {
    w.replace("Calm", "Calma").replace("NE", "NE").replace("SE", "SE").replace("NW", "NO").replace("SW", "SO").replace('W', "O")
}

// ---------------------------------------------------------------- pages

fn skeleton(c: &Canvas, a: &mut IsAssets, ctx: &Context, name: &str) {
    pic(c, a, ctx, &format!("weatherscan/skeletons/{name}.png"), 0.0, 0.0, 1620.0, 1080.0, 0.0, 1);
}

#[allow(clippy::too_many_arguments)]
pub fn draw(c: &Canvas, ctx: &Context, a: &mut IsAssets, screen: Screen, next: &[Screen], t: f64, since_start: f64, wx: &Weather, profile: &Profile, tz: &Zone) {
    let home = profile.home.as_ref().map(|h| h.name.clone()).unwrap_or_default();
    match screen {
        Intro => skeleton(c, a, ctx, "intro-slide-skeleton"),
        Provider => {
            skeleton(c, a, ctx, "provider-slide-skeleton");
            let provider = if profile.ws_provider.trim().is_empty() { "Your Local Cable Provider".to_string() } else { profile.ws_provider.clone() };
            text(c, &provider, 183.0, 273.0, 48.0, Face::Regular, LIGHT, Align2::LEFT_TOP);
            let year = Utc::now().format("%Y").to_string();
            text(c, &crate::config::brand(&profile.ws_tagline, &provider, &year), 183.0, 342.0, 48.0, Face::Regular, LIGHT, Align2::LEFT_TOP);
            provider_overlay(c, a, ctx, profile);
        }
        UpNext(p) => {
            skeleton(c, a, ctx, &format!("{}", p.skeleton()));
            pic(c, a, ctx, "weatherscan/skeletons/upnext-arrow.png", 205.0, 253.0, 44.0, 44.0, 0.0, 1);
            let mut seen = Vec::new();
            for s in next.iter().map(|s| title(*s)).filter(|s| !s.is_empty()) {
                if !seen.contains(&s) {
                    seen.push(s);
                }
            }
            for (i, s) in seen.iter().take(7).enumerate() {
                text(c, s, 278.0, 229.0 + i as f32 * 85.0, 53.0, Face::Regular, if i == 0 { LIGHT } else { GOLD }, Align2::LEFT_TOP);
            }
        }
        Bulletin => {
            skeleton(c, a, ctx, "forecast/bulletin-slide-skeleton");
            text(c, &home, 305.0, 248.0, 44.0, Face::Regular, LIGHT, Align2::LEFT_TOP);
            text(c, "National Weather Service", 277.0, 338.0, 48.0, Face::Regular, GOLD, Align2::LEFT_TOP);
            let mut y = 404.0;
            for al in &wx.alerts {
                for l in wrap_px(c, &al.headline, 1296.0, 62.0, Face::Bold) {
                    if y > 820.0 {
                        break;
                    }
                    text(c, &l, 274.0, y, 62.0, Face::Bold, LIGHT, Align2::LEFT_TOP);
                    y += 86.0;
                }
            }
        }
        Doppler => skeleton(c, a, ctx, "forecast/radar-doppler"),
        RegionalRadar => skeleton(c, a, ctx, "forecast/regional-radar"),
        RegionalSat(i) => {
            skeleton(c, a, ctx, "forecast/regional-sat");
            if let Some(l) = wx.satellites.get(i) {
                let f = &l.frames[crate::nws::sat_frame_index(l.frames.len(), t)];
                let hours = l.frames.last().zip(l.frames.first()).map(|(n, o)| (n.time - o.time).num_hours()).unwrap_or(0);
                text(c, &format!("{}  -  past {hours} hours", l.product.label()), 180.0, 840.0, 44.0, Face::Regular, GOLD, Align2::LEFT_TOP);
                text(c, tz.fmt(f.time, "%l:%M %p").trim(), 1440.0, 840.0, 44.0, Face::Regular, LIGHT, Align2::RIGHT_TOP);
            }
        }
        Current(lang) => {
            let sk = if lang == Lang::Es { "spanish/current-conditions-skeleton" } else { "forecast/current-conditions-skeleton" };
            skeleton(c, a, ctx, sk);
            draw_current(c, a, ctx, wx.cc.as_ref(), &home, lang);
        }
        ExtraCurrent => {
            skeleton(c, a, ctx, "extra/current-conditions-skeleton");
            if let Some(x) = extra_city(wx) {
                draw_current(c, a, ctx, x.obs.as_ref(), &x.place.name, Lang::En);
            }
        }
        Nearby(lang, page) => {
            let sk = if lang == Lang::Es { "spanish/nearby-cities-skeleton" } else { "forecast/nearby-cities-skeleton" };
            skeleton(c, a, ctx, sk);
            draw_nearby(c, a, ctx, wx, page, lang);
        }
        DayDesc(i) => {
            skeleton(c, a, ctx, "forecast/daydesc-forecast-skeleton");
            draw_daydesc(c, &home, wx.periods.get(i));
        }
        ExtraDayDesc(i) => {
            skeleton(c, a, ctx, "extra/daydesc-forecast-skeleton");
            if let Some(x) = extra_city(wx) {
                draw_daydesc(c, &x.place.name, x.periods.get(i));
            }
        }
        Extended(lang) => {
            let sk = if lang == Lang::Es { "spanish/extended-forecast-skeleton" } else { "forecast/extended-forecast-skeleton" };
            skeleton(c, a, ctx, sk);
            draw_extended(c, a, ctx, &home, &wx.periods, tz, lang);
        }
        ExtraExtended => {
            skeleton(c, a, ctx, "extra/extended-forecast-skeleton");
            if let Some(x) = extra_city(wx) {
                draw_extended(c, a, ctx, &x.place.name, &x.periods, tz, Lang::En);
            }
        }
        Almanac(lang) => {
            let sk = if lang == Lang::Es { "spanish/almanac-slide-skeleton" } else { "forecast/almanac-slide-skeleton" };
            skeleton(c, a, ctx, sk);
            draw_almanac(c, a, ctx, profile, tz, lang);
        }
        AirportLocal(i) => {
            skeleton(c, a, ctx, "airport/airport-conditions-skeleton");
            draw_airport_local(c, a, ctx, wx, i);
        }
        AirportNational(page) => {
            skeleton(c, a, ctx, "airport/national-airports-skeleton");
            draw_airport_national(c, a, ctx, wx, page);
        }
    }
    let _ = t;
    draw_bottom(c, a, ctx, wx, profile, tz, since_start, screen);
}

fn draw_current(c: &Canvas, a: &mut IsAssets, ctx: &Context, o: Option<&Obs>, city: &str, lang: Lang) {
    text(c, city, 199.0, 197.0, 44.0, Face::Regular, LIGHT, Align2::LEFT_TOP);
    let Some(o) = o else {
        pic(c, a, ctx, "weatherscan/skeletons/tempunavailable.png", 0.0, 0.0, 1620.0, 1080.0, 0.0, 1);
        return;
    };
    let wind = simxl::wind(o);
    let gusts = simxl::gusts(o).replace(" mph", "");
    let values = [
        o.rh.map(|h| format!("{}%", h.round() as i64)).unwrap_or("N/A".into()),
        o.pressure_in.map(|p| format!("{p:.2} {}", o.trend)).unwrap_or("N/A".into()),
        if lang == Lang::Es { es_wind(&wind) } else { wind },
        if lang == Lang::Es { gusts.replace("None", "Ninguna") } else { gusts },
    ];
    for (i, v) in values.iter().enumerate() {
        let y = [376.0, 494.0, 613.0, 732.0][i];
        text(c, v, 905.0, y, 53.0, Face::Regular, LIGHT, Align2::RIGHT_TOP);
    }
    icon(c, a, ctx, &o.icon, &o.text, o.is_day, lang, 1063.0, 211.0, 321.0, 321.0);
    let cond = if lang == Lang::Es { es(&o.text) } else { o.text.clone() };
    for (j, l) in wrap_px(c, &cond, 486.0, 50.0, Face::Regular).iter().take(2).enumerate() {
        text(c, l, 1231.0, 525.0 + j as f32 * 56.0, 50.0, Face::Regular, LIGHT, Align2::CENTER_TOP);
    }
    text(c, &format!("{}°", fmt_temp(o.temp_f)), 1231.0, 660.0, 182.0, Face::Regular, LIGHT, Align2::CENTER_TOP);
}

fn draw_nearby(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, page: usize, lang: Lang) {
    let cities = simxl::nearby_cities(wx);
    for (i, (name, o)) in cities.iter().skip(page * 4).take(4).enumerate() {
        let top = 216.0 + [0.0, 171.0, 341.0, 509.0][i];
        let x = 162.0;
        let name = if name.is_empty() { station_label(&o.name) } else { name.clone() };
        for (j, l) in wrap_px(c, &name, 580.0, 55.0, Face::Regular).iter().take(2).enumerate() {
            text(c, l, x, top + 12.0 + j as f32 * 70.0, 55.0, Face::Regular, LIGHT, Align2::LEFT_TOP);
        }
        text(c, &fmt_temp(o.temp_f), x + 609.0, top + 30.0, 98.0, Face::MedCn, GOLD, Align2::LEFT_TOP);
        icon(c, a, ctx, &o.icon, &o.text, o.is_day, lang, x + 776.0, top - 20.0, 182.0, 182.0);
        let w = simxl::wind(o);
        text(c, &if lang == Lang::Es { es_wind(&w) } else { w }, x + 1153.0, top + 30.0, 98.0, Face::MedCn, LIGHT, Align2::RIGHT_TOP);
    }
}

fn draw_daydesc(c: &Canvas, city: &str, p: Option<&Period>) {
    text(c, city, 186.0, 197.0, 42.0, Face::Regular, LIGHT, Align2::LEFT_TOP);
    let Some(p) = p else { return };
    text(c, &p.name, 182.0, 279.0, 47.0, Face::Regular, GOLD, Align2::LEFT_TOP);
    for (j, l) in wrap_px(c, &p.detailed, 1264.0, 64.0, Face::Regular).iter().take(6).enumerate() {
        text(c, l, 180.0, 342.0 + j as f32 * 85.0, 64.0, Face::Regular, LIGHT, Align2::LEFT_TOP);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_extended(c: &Canvas, a: &mut IsAssets, ctx: &Context, city: &str, periods: &[Period], tz: &Zone, lang: Lang) {
    text(c, city, 192.0, 199.0, 45.0, Face::Regular, LIGHT, Align2::LEFT_TOP);
    let w = Weather { periods: periods.to_vec(), timezone: String::new(), ..Default::default() };
    let days: Vec<_> = simxl::week(&w, tz).into_iter().filter(|(_, p, _)| p.is_day).take(5).collect();
    for (i, (name, p, low)) in days.iter().enumerate() {
        let x = 146.0 + i as f32 * 264.2;
        let cx = x + 129.5;
        let name = if lang == Lang::Es { es_day(name) } else { name.clone() };
        text(c, &name, cx, 321.0, 49.0, Face::Regular, LIGHT, Align2::CENTER_TOP);
        icon(c, a, ctx, &p.icon, &p.short, true, lang, x + 15.0, 384.0, 240.0, 238.0);
        let cond = simxl::week_text(&p.short);
        let cond = if lang == Lang::Es { es(&cond) } else { cond };
        for (j, l) in wrap_px(c, &cond, 244.0, 38.0, Face::Regular).iter().take(2).enumerate() {
            text(c, l, cx, 620.0 + j as f32 * 42.0, 38.0, Face::Regular, LIGHT, Align2::CENTER_TOP);
        }
        text(c, &p.temp.map(|v| v.to_string()).unwrap_or_default(), x + 112.0, 749.0, 99.0, Face::MedCn, GOLD, Align2::RIGHT_TOP);
        text(c, "/", cx, 751.0, 98.0, Face::MedCn, LIGHT, Align2::CENTER_TOP);
        text(c, &low.map(|v| v.to_string()).unwrap_or_default(), x + 146.0, 749.0, 99.0, Face::MedCn, LIGHT, Align2::LEFT_TOP);
    }
}

fn draw_almanac(c: &Canvas, a: &mut IsAssets, ctx: &Context, profile: &Profile, tz: &Zone, lang: Lang) {
    let Some(home) = &profile.home else { return };
    let today = tz.date(Utc::now());
    for (i, d) in [today, today + Duration::days(1)].iter().enumerate() {
        let cx = [738.0, 1205.0][i];
        let name = d.format("%A").to_string();
        let name = if lang == Lang::Es { es_day(&name) } else { name };
        text(c, &name, cx, 214.0, 40.0, Face::Regular, GOLD, Align2::CENTER_TOP);
        if let Some((r, s)) = astro::sun_times(*d, home.lat, home.lon) {
            text(c, tz.fmt(r, "%l:%M %P").trim(), cx + 4.0, 290.0, 50.0, Face::Regular, LIGHT, Align2::CENTER_TOP);
            text(c, tz.fmt(s, "%l:%M %P").trim(), cx + 4.0, 379.0, 50.0, Face::Regular, LIGHT, Align2::CENTER_TOP);
        }
    }
    for (i, (phase, when)) in astro::next_phases(Utc::now()).iter().enumerate() {
        let x = [243.0, 551.0, 859.0, 1165.0][i];
        let (file, label) = match (lang, phase.label()) {
            (Lang::Es, "New") => ("Nueva", "Nueva"),
            (Lang::Es, "First") => ("Creciente", "Creciente"),
            (Lang::Es, "Full") => ("Llena", "Llena"),
            (Lang::Es, "Last") => ("Menguante", "Menguante"),
            (_, l) => (l, l),
        };
        pic(c, a, ctx, &format!("weatherscan/moonphases/{file}.png"), x + 32.0, 589.0, 156.0, 150.0, 0.0, 1);
        text(c, label, x + 110.0, 765.0, 42.0, Face::Regular, LIGHT, Align2::CENTER_TOP);
        text(c, &tz.fmt(*when, "%b %e").replace("  ", " "), x + 110.0, 809.0, 49.0, Face::Regular, GOLD, Align2::CENTER_TOP);
    }
}

/// The bottom: the current temperature in the left box (estimated), time and date at the right,
/// and every 48 s the ad crawl across the right part at 120 px/s.
#[allow(clippy::too_many_arguments)]
fn draw_bottom(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, profile: &Profile, tz: &Zone, t: f64, screen: Screen) {
    if matches!(screen, Intro | Provider) {
        return;
    }
    // The provider logo takes the corner box for 6 s of every 30 (estimated; the source moves it per slide).
    if !profile.ws_provider_logo.is_empty() && t % 30.0 >= 24.0 {
        provider_overlay(c, a, ctx, profile);
    } else if let Some(o) = &wx.cc {
        icon(c, a, ctx, &o.icon, &o.text, o.is_day, Lang::En, 170.0, 915.0, 150.0, 150.0);
        text(c, &format!("{}°", fmt_temp(o.temp_f)), 470.0, 930.0, 110.0, Face::MedCn, Color32::from_rgb(0x20, 0x20, 0x20), Align2::CENTER_TOP);
    }
    let now = Utc::now();
    let crawl = if profile.crawl_enabled { profile.crawl.iter().find(|m| !m.trim().is_empty()).cloned() } else { None };
    if let Some(m) = crawl {
        let w = width(c, &m, 48.0, Face::MedCn) as f64;
        let dur = 1.0 + (w + 1053.0) / AD_SPEED;
        // Time and date first; the crawl closes each 48 s cycle.
        let cycle = AD_INTERVAL.max(dur + 2.0);
        let pos = t % cycle - (cycle - dur);
        if pos >= 0.0 {
            c.fill(574.0 * SX, 892.0 * SY, 1053.0 * SX, 200.0 * SY, AD_BOX);
            let x = 574.0 + 1053.0 - ((pos - 1.0).max(0.0) * AD_SPEED) as f32;
            let clip = c.p.with_clip_rect(c.rect(574.0 * SX, 892.0 * SY, 1053.0 * SX, 188.0 * SY));
            let cc = Canvas { p: &clip, o: c.o, s: c.s };
            text(&cc, &m, x, 942.0, 48.0, Face::MedCn, LIGHT, Align2::LEFT_TOP);
            return;
        }
    }
    text(c, tz.fmt(now, "%l:%M:%S %p").trim(), 1497.0, 905.0, 40.0, Face::Regular, LIGHT, Align2::RIGHT_TOP);
    text(c, &tz.fmt(now, "%a %b %e").replace("  ", " "), 1497.0, 955.0, 40.0, Face::Regular, LIGHT, Align2::RIGHT_TOP);
}

/// The narration clip for a slide (weatherscan-local js/audio.js).
pub fn narration(screen: Screen) -> Option<&'static str> {
    match screen {
        Current(Lang::En) => Some("weatherscan/narrations/Your_current_conditions"),
        DayDesc(0) => Some("weatherscan/narrations/Your_local_forecast"),
        _ => None,
    }
}

#[allow(dead_code)]
fn _ext(_: Face) -> Face {
    Face::Ext
}

#[allow(dead_code)]
fn _helv() -> Face {
    Face::HelvCn
}

/// "Local Airport Conditions" (weatherscan.css .airport-conditions): the airport's name, the FAA
/// delay, humidity, pressure, wind and gusts down the left, its icon, condition and temperature.
fn draw_airport_local(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, i: usize) {
    let Some(ap) = wx.airports.get(i) else {
        text(c, "No Report", 905.0, 302.0, 53.0, Face::Regular, LIGHT, Align2::RIGHT_TOP);
        return;
    };
    text(c, &ap.name, 199.0, 197.0, 44.0, Face::Regular, LIGHT, Align2::LEFT_TOP);
    // Delay first: departures, or arrivals when only they are late.
    let d = &ap.delays;
    let delay = if d.departure == "No Delay" && d.arrival != "No Delay" { &d.arrival } else { &d.departure };
    let mut values = vec![delay.clone()];
    match &ap.obs {
        Some(o) => {
            values.push(o.rh.map(|h| format!("{}%", h.round() as i64)).unwrap_or("N/A".into()));
            values.push(o.pressure_in.map(|p| format!("{p:.2}")).unwrap_or("N/A".into()));
            values.push(simxl::wind(o));
            values.push(simxl::gusts(o).replace(" mph", ""));
            icon(c, a, ctx, &o.icon, &o.text, o.is_day, Lang::En, 1079.0, 227.0, 300.0, 300.0);
            for (j, l) in wrap_px(c, &o.text, 486.0, 50.0, Face::Regular).iter().take(2).enumerate() {
                text(c, l, 1231.0, 525.0 + j as f32 * 56.0, 50.0, Face::Regular, LIGHT, Align2::CENTER_TOP);
            }
            text(c, &format!("{}°", fmt_temp(o.temp_f)), 1236.0, 677.0, 182.0, Face::Regular, LIGHT, Align2::CENTER_TOP);
        }
        None => text(c, "No Report", 1231.0, 525.0, 50.0, Face::Regular, LIGHT, Align2::CENTER_TOP),
    }
    // Rows at 27.5, 39, 50, 61.2 and 72.9% of the frame's height.
    for (v, pct) in values.iter().zip([0.275, 0.39, 0.50, 0.612, 0.729]) {
        text(c, v, 905.0, 1080.0 * pct + 5.0, 53.0, Face::Regular, LIGHT, Align2::RIGHT_TOP);
    }
}

/// "Airport Delays": four national airports a page with temperature, icon and delay (.national-airports).
fn draw_airport_national(c: &Canvas, a: &mut IsAssets, ctx: &Context, wx: &Weather, page: usize) {
    for (i, ap) in wx.national_airports.iter().skip(page * 4).take(4).enumerate() {
        let top = 216.0 + [0.0, 171.0, 341.0, 509.0][i];
        let x = 162.0;
        for (j, l) in wrap_px(c, &ap.name, 580.0, 55.0, Face::Regular).iter().take(2).enumerate() {
            text(c, l, x, top + 12.0 + j as f32 * 70.0, 55.0, Face::Regular, LIGHT, Align2::LEFT_TOP);
        }
        if let Some(o) = &ap.obs {
            text(c, &fmt_temp(o.temp_f), x + 609.0, top + 30.0, 98.0, Face::MedCn, GOLD, Align2::LEFT_TOP);
            icon(c, a, ctx, &o.icon, &o.text, o.is_day, Lang::En, x + 776.0, top - 20.0, 182.0, 182.0);
        }
        let delay = &ap.delays.departure;
        let mut size = 98.0;
        while size > 50.0 && width(c, delay, size, Face::MedCn) > 360.0 {
            size -= 4.0;
        }
        text(c, delay, x + 1166.0, top + 30.0 + (98.0 - size) * 0.5, size, Face::MedCn, LIGHT, Align2::RIGHT_TOP);
    }
}

/// The provider's logo: Weatherscan Local's logos are whole-frame overlays with the logo in the
/// lower-left box (index.html #provider).
fn provider_overlay(c: &Canvas, a: &mut IsAssets, ctx: &Context, profile: &Profile) {
    if !profile.ws_provider_logo.is_empty() {
        pic(c, a, ctx, &format!("weatherscan/tvproviders/{}.png", profile.ws_provider_logo), 0.0, 0.0, 1620.0, 1080.0, 0.0, 1);
    }
}
