//! The WeatherSTAR 3000+ personality: white text on deep purple, after the
//! layout of netbymatt's ws3kp (MIT). Same NWS data as the 4000 pages.

use crate::astro;
use crate::config::Profile;
use crate::font::BitmapFont;
use crate::nws::{Obs, Weather};
use crate::sim::{ef_days, fmt_temp, station_label, wrap, Canvas, Zone};
use chrono::{Duration, Utc};
use egui::{Align2, Color32, Context, FontFamily, FontId};
use std::rc::Rc;

pub const BACKGROUND: Color32 = Color32::from_rgb(0x33, 0x04, 0x7b);
pub const HAZARD: Color32 = Color32::from_rgb(112, 35, 35);
const WHITE: Color32 = Color32::WHITE;

/// Screen margins and rows (ws3kp _margins.scss / page styles).
const LEFT: f32 = 35.0;
const RIGHT: f32 = 605.0;
const ROW: f32 = 40.0;
const DIVIDER_Y: f32 = 401.0;
/// Text size: 24pt = 32 px.
const SIZE: f32 = 32.0;
/// Seconds per page and per local-forecast page (ws3kp weatherdisplay.mjs, localforecast.mjs).
pub const PAGE_SECS: f64 = 9.0;
pub const LF_PAGE_SECS: f64 = 5.0;
/// The radar page plays the 4000's six-frame loop twice (estimated; ws3kp has no radar).
pub const RADAR_SECS: f64 = 15.0;
/// Bottom line: 4 s per message, crawl at 75 px/s (currentweatherscroll.mjs).
const LINE_SECS: f64 = 4.0;
const SCROLL_SPEED: f64 = 75.0;
const LF_LINES: usize = 7;

#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    Normal,
    Small,
    Large,
}

const FAMILIES: [(&str, &str); 3] = [("star3000", "Star3000.ttf"), ("star3000small", "Star3000 Small.ttf"), ("star3000large", "Star3000 Large.ttf")];

/// The Star3000 fonts (TWCClassics, as published in ws3kp), built into the program.
const BUNDLED: [(&str, &[u8]); 3] = [
    ("star3000", include_bytes!("../assets/pack-src/3000/fonts/Star3000.ttf")),
    ("star3000small", include_bytes!("../assets/pack-src/3000/fonts/Star3000 Small.ttf")),
    ("star3000large", include_bytes!("../assets/pack-src/3000/fonts/Star3000 Large.ttf")),
];

/// Registers the Star3000 fonts: from `dir` when the person keeps their own copy there,
/// otherwise the bundled ones.
pub fn add_fonts(defs: &mut egui::FontDefinitions, dir: Option<&std::path::Path>, pack: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> bool {
    let mut found = Vec::new();
    for ((family, file), (_, bundled)) in FAMILIES.iter().zip(BUNDLED) {
        // The person's own folder, then the datapack, then the copy built into the program.
        let in_pack = format!("3000/fonts/{}", file.trim_end_matches(".ttf"));
        let bytes = dir
            .and_then(|d| std::fs::read(d.join(file)).ok())
            .or_else(|| pack(&in_pack))
            .unwrap_or_else(|| bundled.to_vec());
        defs.font_data.insert(family.to_string(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        found.push(*family);
    }
    if !found.contains(&"star3000") || !found.contains(&"star3000small") {
        return false;
    }
    for (family, _) in FAMILIES {
        let src = if found.contains(&family) { family } else { "star3000" };
        defs.families.insert(FontFamily::Name(family.into()), vec![src.into()]);
    }
    true
}

/// Registers every personality's fonts (egui keeps its own for the settings window).
pub fn load_fonts(ctx: &Context, dir: Option<&std::path::Path>, xl_dir: Option<&std::path::Path>, pack: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> bool {
    let mut defs = egui::FontDefinitions::default();
    let ok = add_fonts(&mut defs, dir, pack);
    crate::simxl::add_fonts(&mut defs, xl_dir, pack);
    crate::simis::add_fonts(&mut defs, pack);
    crate::simws::add_fonts(&mut defs, pack);
    crate::simws2::add_fonts(&mut defs, pack);
    ctx.set_fonts(defs);
    ok
}

/// Writes in the Star3000 fonts when they're installed, else in the 4000's own font.
pub struct Pen<'a> {
    pub c: &'a Canvas<'a>,
    pub ttf: bool,
    pub bitmap: Rc<BitmapFont>,
}

impl Pen<'_> {
    fn font(&self, style: Style) -> FontId {
        let name = match style {
            Style::Normal => "star3000",
            Style::Small => "star3000small",
            Style::Large => "star3000large",
        };
        FontId::new(SIZE * self.c.s, FontFamily::Name(name.into()))
    }

    pub fn width(&self, s: &str, style: Style) -> f32 {
        if self.ttf {
            let id = self.font(style);
            self.c.p.ctx().fonts(|f| f.layout_no_wrap(s.to_string(), id, WHITE).size().x) / self.c.s
        } else {
            self.bitmap.width(s)
        }
    }

    /// Text with its line top at (x, y), with the 3 px shadow and 1.5 px outline.
    pub fn text(&self, s: &str, x: f32, y: f32, style: Style) {
        if !self.ttf {
            self.c.text(&self.bitmap, s, x, y + 2.0, WHITE);
            return;
        }
        let id = self.font(style);
        let at = |dx: f32, dy: f32| self.c.pt(x + dx, y + dy);
        let black = Color32::BLACK;
        let o = 1.5;
        for (dx, dy) in [(3.0, 3.0), (-o, -o), (0.0, -o), (o, -o), (o, 0.0), (o, o), (0.0, o), (-o, o), (-o, 0.0)] {
            self.c.p.text(at(dx, dy), Align2::LEFT_TOP, s, id.clone(), black);
        }
        self.c.p.text(at(0.0, 0.0), Align2::LEFT_TOP, s, id, WHITE);
    }

    pub fn text_c(&self, s: &str, cx: f32, y: f32, style: Style) {
        self.text(s, cx - self.width(s, style) / 2.0, y, style);
    }

    pub fn text_r(&self, s: &str, rx: f32, y: f32, style: Style) {
        self.text(s, rx - self.width(s, style), y, style);
    }

    /// Word-wraps to a width in screen pixels.
    pub fn wrap(&self, text: &str, width: f32, style: Style) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        for word in text.split_whitespace() {
            let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if !line.is_empty() && self.width(&candidate, style) > width {
                lines.push(std::mem::replace(&mut line, word.to_string()));
            } else {
                line = candidate;
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        lines
    }
}

/// The 3000's screens, in ws3kp's order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Screen {
    Hazards,
    Current,
    Latest,
    Regional,
    Local(usize),
    Extended(usize),
    Almanac,
    /// Local radar: the 4000's map and echoes under a 3000-style title band.
    Radar,
}

pub fn screens(wx: &Weather, pen_chars_per_line: usize, radar: bool) -> Vec<(Screen, f64)> {
    let mut v = Vec::new();
    if !wx.alerts.is_empty() {
        v.push((Screen::Hazards, PAGE_SECS * 2.0));
    }
    v.push((Screen::Current, PAGE_SECS));
    v.push((Screen::Latest, PAGE_SECS));
    v.push((Screen::Regional, PAGE_SECS));
    if radar {
        v.push((Screen::Radar, RADAR_SECS));
    }
    let lines = local_lines(wx, pen_chars_per_line).len();
    for i in 0..lines.div_ceil(LF_LINES).clamp(1, 4) {
        v.push((Screen::Local(i), LF_PAGE_SECS));
    }
    v.push((Screen::Extended(0), PAGE_SECS));
    v.push((Screen::Extended(1), PAGE_SECS));
    v.push((Screen::Almanac, PAGE_SECS));
    v
}

fn local_lines(wx: &Weather, chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for p in wx.periods.iter().take(3) {
        lines.extend(wrap(&format!("{}...{}", p.name.to_uppercase(), p.detailed.to_uppercase()), chars));
    }
    lines
}

/// Shortened condition text (ws3kp string.mjs shortenCurrentConditions).
fn short_current(text: &str) -> String {
    if text.chars().count() <= 15 {
        return text.to_string();
    }
    let mut s = text.to_string();
    for (a, b) in [
        ("Light", "L"), ("Heavy", "H"), ("Partly", "P"), ("Mostly", "M"), ("Few", "F"), ("Thunderstorm", "T'storm"),
        (" in ", ""), ("Vicinity", ""), (" and ", " "), ("Freezing Rain", "Frz Rn"), ("Freezing", "Frz"),
        ("Unknown Precip", ""), ("L Snow Fog", "L Snw/Fog"), (" with ", "/"),
    ] {
        s = s.replacen(a, b, 1);
    }
    s
}

/// Two-word extended forecast text (ws3kp extendedforecast.mjs shortenExtendedForecastText).
fn short_extended(long: &str) -> (String, String) {
    let mut s = long.to_string();
    for (a, b) in [(" and ", " "), ("Slight ", ""), ("slight ", ""), ("Chance ", ""), ("chance ", ""), ("Very ", ""), ("very ", ""), ("Patchy ", ""), ("patchy ", ""), ("Areas ", ""), ("areas ", ""), ("Dense ", ""), ("dense ", ""), ("Thunderstorm", "T'Storm")] {
        s = s.replace(a, b);
    }
    if let Some((_, after)) = s.split_once(" then ") {
        s = after.to_string();
    }
    let words: Vec<&str> = s.split(' ').filter(|w| !w.is_empty()).collect();
    let first: String = words.first().map(|w| w.trim_end_matches('.').chars().take(10).collect()).unwrap_or_default();
    let second: String = words.get(1).map(|w| w.trim_end_matches('.').chars().take(10).collect()).unwrap_or_default();
    (first, second)
}

/// Location names as ws3kp tidies them: drop what comes before " / ", "/" or ", ".
fn location_cleanup(name: &str) -> String {
    let mut s = name;
    for sep in [" / ", "/", ", "] {
        if let Some((_, b)) = s.split_once(sep) {
            s = b;
        }
    }
    // "Pittsburgh - Allegheny County Airport" -> "Pittsburgh"
    s.split(" - ").next().unwrap_or(s).trim().to_string()
}

fn wind(o: &Obs) -> String {
    match (o.wind_mph, o.wind_deg) {
        (Some(s), _) if s < 1.0 => "Calm".into(),
        (Some(s), Some(d)) => {
            const D: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
            let dir = D[((d.rem_euclid(360.0) + 22.5) / 45.0) as usize % 8];
            format!("{dir:<3}{:>3}", s.round() as i64)
        }
        _ => "--".into(),
    }
}

fn current_lines(o: &Obs, profile: &Profile) -> Vec<String> {
    let place = if o.name.is_empty() { profile.ldl_name() } else { location_cleanup(&crate::sim::strip_station_code(&o.name)) };
    let mut v = vec![
        format!("Conditions at {}", place.chars().take(20).collect::<String>()),
        short_current(&o.text),
        format!("Temperature: {}°", fmt_temp(o.temp_f)),
        format!("Humidity: {}%   Dewpoint: {}°", o.rh.map(|h| (h.round() as i64).to_string()).unwrap_or("--".into()), fmt_temp(o.dew_f)),
        format!("Barometric Pressure: {} {}", o.pressure_in.map(|p| format!("{p:.2}")).unwrap_or("--".into()), o.trend),
        match o.gust_mph.filter(|g| *g >= 1.0) {
            Some(g) => format!("Wind: {}  Gusts to {}", wind(o), g.round() as i64),
            None => format!("Wind: {}", wind(o)),
        },
        format!(
            "Visib: {} mi.  Ceiling: {}",
            o.visibility_mi.map(|v| format!("{}", v.round().min(10.0) as i64)).unwrap_or("--".into()),
            o.ceiling_ft.map(|c| format!("{} ft.", ((c / 100.0).round() * 100.0) as i64)).unwrap_or("Unlimited".into())
        ),
    ];
    if let Some(hi) = o.heat_index_f.filter(|hi| o.temp_f.map(|t| (hi - t).abs() >= 1.0).unwrap_or(false)) {
        v.push(format!("Heat Index: {}°", hi.round() as i64));
    } else if let Some(wc) = o.wind_chill_f.filter(|wc| o.temp_f.map(|t| t - wc >= 1.0).unwrap_or(false)) {
        v.push(format!("Wind Chill: {}°", wc.round() as i64));
    }
    v
}

#[allow(clippy::too_many_arguments)]
pub fn draw(pen: &Pen, screen: Screen, t: f64, secs: f64, since_start: f64, wx: &Weather, profile: &Profile, tz: &Zone) {
    let c = pen.c;
    if screen == Screen::Radar {
        // The map is already drawn; frame it with the 3000's purple title band and bottom.
        c.fill(0.0, 0.0, 640.0, 34.0, BACKGROUND);
        c.fill(0.0, 34.0, 640.0, 2.0, WHITE);
        c.fill(0.0, DIVIDER_Y, 640.0, 480.0 - DIVIDER_Y, BACKGROUND);
        c.fill(0.0, DIVIDER_Y, 640.0, 2.0, WHITE);
        pen.text_c("Local Radar", 320.0, -2.0, Style::Normal);
        draw_bottom(pen, wx, profile, tz, since_start);
        return;
    }
    c.fill(0.0, 0.0, 640.0, 480.0, BACKGROUND);
    c.fill(0.0, DIVIDER_Y, 640.0, 2.0, WHITE);
    match screen {
        Screen::Hazards => draw_hazards(pen, wx, t, secs),
        Screen::Current => {
            match &wx.cc {
                Some(o) => {
                    for (i, l) in current_lines(o, profile).iter().enumerate() {
                        pen.text(l, LEFT, 40.0 + i as f32 * ROW, Style::Normal);
                    }
                }
                None => pen.text("Conditions not available", LEFT, 40.0, Style::Normal),
            }
        }
        Screen::Latest => {
            pen.text_c("Latest Hourly Observations", 320.0, 40.0, Style::Normal);
            let y0 = 80.0;
            pen.text("Location", LEFT, y0, Style::Small);
            pen.text("°F", LEFT + 280.0, y0, Style::Small);
            pen.text("Weather", LEFT + 330.0, y0, Style::Small);
            pen.text("Wind", LEFT + 480.0, y0, Style::Small);
            for (i, o) in wx.latest.iter().take(7).enumerate() {
                let y = y0 + 28.0 + i as f32 * ROW;
                let name = crate::sim::fit_to(&station_label(&o.name), 270.0, &|s| pen.width(s, Style::Normal));
                pen.text(&name, LEFT, y, Style::Normal);
                pen.text(&fmt_temp(o.temp_f), LEFT + 280.0, y, Style::Normal);
                pen.text(&short_current(&o.text).chars().take(8).collect::<String>(), LEFT + 330.0, y, Style::Normal);
                pen.text(&wind(o), LEFT + 480.0, y, Style::Normal);
            }
            if wx.latest.is_empty() {
                pen.text("No observations", LEFT, y0 + 32.0, Style::Normal);
            }
        }
        Screen::Regional => {
            pen.text_c("Forecast Across The Region", 320.0, 40.0, Style::Normal);
            let y0 = 80.0;
            pen.text("City", LEFT, y0, Style::Small);
            pen.text("Weather", LEFT + 280.0, y0, Style::Small);
            pen.text_r("Low", RIGHT - 70.0, y0, Style::Small);
            pen.text_r("Hi", RIGHT, y0, Style::Small);
            let mut row = 0;
            for city in &wx.regional {
                let Some(di) = city.periods.iter().position(|p| p.is_day) else { continue };
                let day = &city.periods[di];
                let low = city.periods.get(di + 1).and_then(|n| n.temp);
                let y = y0 + 28.0 + row as f32 * ROW;
                pen.text(&crate::sim::fit_to(&city.place.name, 270.0, &|s| pen.width(s, Style::Normal)), LEFT, y, Style::Normal);
                let (a, b) = short_extended(&day.short);
                pen.text(&format!("{a} {b}").trim().chars().take(10).collect::<String>(), LEFT + 280.0, y, Style::Normal);
                pen.text_r(&low.map(|t| t.to_string()).unwrap_or_default(), RIGHT - 70.0, y, Style::Normal);
                pen.text_r(&day.temp.map(|t| t.to_string()).unwrap_or_default(), RIGHT, y, Style::Normal);
                row += 1;
                if row == 7 {
                    break;
                }
            }
            if row == 0 {
                pen.text("Loading regional cities...", LEFT, y0 + 32.0, Style::Normal);
            }
        }
        Screen::Local(page) => {
            pen.text("Your NWS Forecast", LEFT, 50.0, Style::Small);
            let chars = chars_per_line(pen);
            let lines = local_lines(wx, chars);
            if lines.is_empty() {
                pen.text("FORECAST NOT AVAILABLE", LEFT + 10.0, 115.0, Style::Normal);
            }
            for (i, l) in lines.iter().skip(page * LF_LINES).take(LF_LINES).enumerate() {
                pen.text(l, LEFT + 10.0, 115.0 + i as f32 * ROW, Style::Normal);
            }
        }
        Screen::Extended(page) => {
            pen.text_c("Extended Forecast", 320.0, 40.0, Style::Normal);
            let days = ef_days(wx, tz);
            for (i, (_, day, night)) in days.iter().skip(page * 3).take(3).enumerate() {
                let x = LEFT + 27.0 + 20.0 + i as f32 * 185.0;
                let y = 118.0;
                let name = day.start.map(|s| tz.fmt(s, "%a").to_uppercase()).unwrap_or_default();
                pen.text(&name, x, y, Style::Normal);
                let (a, b) = short_extended(&day.short);
                pen.text(&a, x, y + 50.0, Style::Normal);
                pen.text(&b, x, y + 90.0, Style::Normal);
                pen.text("Lo:", x, y + 170.0, Style::Normal);
                pen.text_r(&night.and_then(|n| n.temp).map(|t| t.to_string()).unwrap_or("--".into()), x + 150.0, y + 170.0, Style::Normal);
                pen.text("Hi:", x, y + 210.0, Style::Normal);
                pen.text_r(&day.temp.map(|t| t.to_string()).unwrap_or("--".into()), x + 150.0, y + 210.0, Style::Normal);
            }
            if days.len() <= page * 3 {
                pen.text("FORECAST NOT AVAILABLE", LEFT, 120.0, Style::Normal);
            }
        }
        Screen::Almanac => draw_almanac(pen, profile, tz),
        Screen::Radar => {}
    }
    draw_bottom(pen, wx, profile, tz, since_start);
}

fn chars_per_line(pen: &Pen) -> usize {
    let w = pen.width("M", Style::Normal).max(1.0);
    ((RIGHT - LEFT - 20.0) / w).floor() as usize
}

/// Characters per local-forecast line, for laying out the pages before drawing.
pub fn chars_for(pen: &Pen) -> usize {
    chars_per_line(pen)
}

fn draw_almanac(pen: &Pen, profile: &Profile, tz: &Zone) {
    pen.text_c("The Weatherstar Almanac", 320.0, 40.0, Style::Normal);
    let Some(home) = &profile.home else { return };
    let today = tz.date(Utc::now());
    let x0 = LEFT + 50.0;
    let col = [x0 + 125.0 + 200.0, x0 + 125.0 + 400.0];
    for (i, d) in [today, today + Duration::days(1)].iter().enumerate() {
        pen.text_r(&d.format("%A").to_string(), col[i] - 10.0, 105.0, Style::Normal);
        let (rise, set) = match astro::sun_times(*d, home.lat, home.lon) {
            Some((r, s)) => (tz.fmt(r, "%l:%M %P").trim().to_string(), tz.fmt(s, "%l:%M %P").trim().to_string()),
            None => ("--".into(), "--".into()),
        };
        pen.text_r(&rise, col[i], 145.0, Style::Normal);
        pen.text_r(&set, col[i], 185.0, Style::Normal);
    }
    pen.text("Sunrise", x0, 145.0, Style::Normal);
    pen.text("Sunset", x0, 185.0, Style::Normal);
    pen.text_c("Moon Phases", 320.0, 235.0, Style::Normal);
    for (i, (phase, when)) in astro::next_phases(Utc::now()).iter().take(4).enumerate() {
        let x = if i % 2 == 0 { x0 } else { 340.0 };
        let y = 275.0 + (i / 2) as f32 * ROW;
        pen.text(phase.label(), x, y, Style::Normal);
        pen.text_r(&tz.fmt(*when, "%b %e").replace("  ", " "), x + 220.0, y, Style::Normal);
    }
}

fn draw_hazards(pen: &Pen, wx: &Weather, t: f64, secs: f64) {
    let c = pen.c;
    c.fill(0.0, 0.0, 640.0, DIVIDER_Y - 1.0, HAZARD);
    let mut lines = Vec::new();
    for a in &wx.alerts {
        lines.push(a.event.to_uppercase());
        lines.extend(pen.wrap(&a.description.replace('\n', " ").to_uppercase(), 480.0, Style::Normal));
        lines.push(String::new());
    }
    let visible = 7.0;
    let total = lines.len() as f64;
    let scroll = if total > visible { ((t / secs) * (total - visible + 1.0) * ROW as f64) as f32 } else { 0.0 };
    let clip = c.p.with_clip_rect(c.rect(0.0, 10.0, 640.0, DIVIDER_Y - 12.0));
    let cc = Canvas { p: &clip, o: c.o, s: c.s };
    let clipped = Pen { c: &cc, ttf: pen.ttf, bitmap: pen.bitmap.clone() };
    for (i, l) in lines.iter().enumerate() {
        let y = 120.0 + i as f32 * ROW - scroll;
        if y > -40.0 && y < DIVIDER_Y {
            clipped.text(l, 80.0, y, Style::Normal);
        }
    }
}

/// Below the divider: date and time, then the conditions line or crawl message.
fn draw_bottom(pen: &Pen, wx: &Weather, profile: &Profile, tz: &Zone, t: f64) {
    let now = Utc::now();
    pen.text(&tz.fmt(now, "%a %b %e").replace("  ", " "), LEFT, 403.0, Style::Small);
    pen.text_r(&tz.fmt(now, "%l:%M:%S %p").trim().to_string(), RIGHT, 403.0, Style::Small);

    let msgs: Vec<String> = wx.cc.as_ref().map(|o| current_lines(o, profile)).unwrap_or_else(|| {
        if wx.busy { vec!["Receiving weather data...".into()] } else { vec![wx.status.clone()] }
    });
    let crawl: Vec<&String> = if profile.crawl_enabled { profile.crawl.iter().filter(|m| !m.trim().is_empty()).collect() } else { Vec::new() };
    let crawl_msg = crawl.first().map(|m| m.to_string());
    let width = RIGHT - LEFT;
    let crawl_secs = crawl_msg.as_ref().map(|m| ((pen.width(m, Style::Normal) - width).max(0.0) as f64) / SCROLL_SPEED + 2.0).unwrap_or(0.0);
    let cycle = msgs.len() as f64 * LINE_SECS + crawl_secs;
    if cycle <= 0.0 {
        return;
    }
    let pos = t % cycle;
    let clip = pen.c.p.with_clip_rect(pen.c.rect(LEFT, 428.0, width, 52.0));
    let cc = Canvas { p: &clip, o: pen.c.o, s: pen.c.s };
    let line = Pen { c: &cc, ttf: pen.ttf, bitmap: pen.bitmap.clone() };
    let y = 437.0;
    if pos < msgs.len() as f64 * LINE_SECS {
        line.text(&msgs[(pos / LINE_SECS) as usize], LEFT, y, Style::Normal);
    } else if let Some(m) = crawl_msg {
        // Hold 1 s, slide left at 75 px/s, hold 1 s.
        let moving = (pos - msgs.len() as f64 * LINE_SECS - 1.0).max(0.0);
        let dist = (pen.width(&m, Style::Normal) - width).max(0.0) as f64;
        line.text(&m, LEFT - (moving * SCROLL_SPEED).min(dist) as f32, y, Style::Normal);
    }
}
