//! The simulation: a 640x480 WeatherSTAR-style local forecast drawn from the
//! original's pictures and fonts, filled with live NWS data.

use crate::assets::Assets;
use crate::audio::Audio;
use crate::config::Profile;
use crate::flavors::{Flavor, Seg};
use crate::font::{BitmapFont, Edge};
use crate::maps::{self, Atlas};
use crate::nws::{self, Obs, Period, Weather, MAP_VIEW};
use crate::astro;
use crate::sim3k;
use crate::simxl;
use crate::simis;
use crate::simws;
use crate::simws2;
use chrono::{DateTime, Duration, Timelike, Utc};
use egui::{Color32, Context, Painter, Pos2, Rect, TextureHandle, Vec2};
use std::rc::Rc;

pub const W: f32 = 640.0;
pub const H: f32 = 480.0;

pub const YELLOW: Color32 = Color32::from_rgb(0xff, 0xff, 0x00);
pub const WHITE: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
pub const CYAN: Color32 = Color32::from_rgb(0x8c, 0xd6, 0xff);

/// Seconds an icon animation frame stays up (estimated).
const ICON_FRAME_SECS: f64 = 0.18;
/// Seconds per lower-display-line message (ws4kp currentweatherscroll.mjs DEFAULT_UPDATE).
const LDL_SECS: f64 = 4.0;
/// Crawl speed in screen pixels per second and its start delay (ws4kp SCROLL_SPEED, startDelayTime).
const CRAWL_SPEED: f64 = 100.0;
const CRAWL_START_DELAY: f64 = 1.0;
/// Radar loop step (ws4kp filmstrip-weather-display.mjs baseDelay 350 ms).
const RADAR_STEP_SECS: f64 = 0.35;
/// Local forecast pages stay up 1.5 s per text line, at least 5 s (ws4kp localforecast.mjs).
const LF_SECS_PER_LINE: f64 = 1.5;
const LF_MIN_SECS: f64 = 5.0;
/// Travel list: scrolls at 50 px/s after a 3 s pause and holds 3 s at the end; 5 s when
/// everything fits (ws4kp utils/scroll-timing.mjs, travelforecast.mjs staticDisplay).
const TRAVEL_SCROLL_SPEED: f64 = 50.0;
const TRAVEL_PAUSE: f64 = 3.0;
const TRAVEL_STATIC: f64 = 5.0;
const TRAVEL_ROW: f32 = 40.0;
const TRAVEL_VISIBLE: f32 = 240.0;

/// The radar loop as (frame, steps): opens on the newest frame, plays three times with
/// holds of 4 steps on the newest and 12 at the very end (ws4kp buildDelay, startOnLastFrame).
fn radar_schedule(n: usize) -> Vec<(usize, u32)> {
    if n == 0 {
        return Vec::new();
    }
    let last = n - 1;
    let pass = || (0..last).map(|i| (i, 1)).collect::<Vec<_>>();
    let mut v = vec![(last, 4)];
    v.extend(pass());
    v.push((last, 4));
    v.extend(pass());
    v.push((last, 4));
    v.extend(pass());
    v.push((last, 12));
    v
}

fn radar_secs(n: usize) -> f64 {
    radar_schedule(n.max(1)).iter().map(|(_, s)| *s as f64).sum::<f64>() * RADAR_STEP_SECS
}

fn travel_scroll(wx: &Weather) -> f32 {
    (wx.travel.len() as f32 * TRAVEL_ROW - TRAVEL_VISIBLE).max(0.0)
}

fn travel_secs(wx: &Weather) -> f64 {
    let d = travel_scroll(wx) as f64;
    if d <= 0.0 { TRAVEL_STATIC } else { TRAVEL_PAUSE + d / TRAVEL_SCROLL_SPEED + TRAVEL_PAUSE }
}
/// Lines and characters per local forecast page (estimated from the box size).
const LF_LINES: usize = 7;
const LF_CHARS: usize = 32;

pub struct Canvas<'a> {
    pub p: &'a Painter,
    pub o: Pos2,
    pub s: f32,
}

impl Canvas<'_> {
    pub fn pt(&self, x: f32, y: f32) -> Pos2 {
        self.o + Vec2::new(x, y) * self.s
    }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.pt(x, y), Vec2::new(w, h) * self.s)
    }
    pub fn fill(&self, x: f32, y: f32, w: f32, h: f32, c: Color32) {
        self.p.rect_filled(self.rect(x, y, w, h), 0.0, c);
    }
    pub fn img(&self, t: &TextureHandle, x: f32, y: f32, w: f32, h: f32) {
        self.img_uv(t, x, y, w, h, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
    }
    pub fn img_uv(&self, t: &TextureHandle, x: f32, y: f32, w: f32, h: f32, uv: Rect) {
        self.p.image(t.id(), self.rect(x, y, w, h), uv, Color32::WHITE);
    }
    pub fn text(&self, f: &BitmapFont, s: &str, x: f32, y: f32, c: Color32) {
        let (o, sc) = (self.o, self.s);
        f.draw(self.p, &|p: Pos2| o + p.to_vec2() * sc, sc, s, Pos2::new(x, y), c, Edge::Shadow);
    }
    pub fn text_c(&self, f: &BitmapFont, s: &str, cx: f32, y: f32, c: Color32) {
        self.text(f, s, cx - f.width(s) / 2.0, y, c);
    }
    pub fn text_r(&self, f: &BitmapFont, s: &str, rx: f32, y: f32, c: Color32) {
        self.text(f, s, rx - f.width(s), y, c);
    }
}

#[derive(Clone, Debug)]
struct Page {
    seg: Seg,
    sub: usize,
    count: usize,
    clip: Option<String>,
    secs: f64,
}

struct Fonts {
    p: Rc<BitmapFont>,
    small: Rc<BitmapFont>,
    a: Rc<BitmapFont>,
    large: Rc<BitmapFont>,
    ext: Rc<BitmapFont>,
    num: Rc<BitmapFont>,
}

pub struct Sim {
    pub flavor: Flavor,
    pages: Vec<Page>,
    current: usize,
    page_start: f64,
    started: f64,
    narrated: bool,
    pub finished: bool,
    logo: Option<(String, Option<TextureHandle>)>,
    radar_tex: Vec<TextureHandle>,
    radar_gen: u64,
    /// Page to open on (for checking one page from the command line).
    pub start_page: usize,
    /// Test option: stay on the start page.
    pub hold: bool,
    built_with_data: bool,
    /// WeatherSTAR 3000+ personality instead of the 4000's flavor pages.
    pub three_k: bool,
    /// The Star3000 fonts are installed (else the 4000's font stands in).
    pub ttf: bool,
    screens3k: Vec<sim3k::Screen>,
    /// WeatherSTAR XL personality.
    pub xl: bool,
    screensxl: Vec<simxl::Screen>,
    xl_assets: simxl::XlAssets,
    /// IntelliSTAR personality.
    pub istar: bool,
    screensis: Vec<simis::Screen>,
    is_assets: simis::IsAssets,
    /// Weatherscan Local personality; its intro plays only on the first round.
    pub weatherscan: bool,
    screensws: Vec<simws::Screen>,
    ws_assets: simis::IsAssets,
    ws_intro_done: bool,
    sat_tex: Vec<Vec<TextureHandle>>,
    sat_gen: u64,
    /// Weatherscan v2 personality: its lineup of (package, slide).
    pub ws2: bool,
    lineup2: Vec<(simws2::Package, simws2::Screen)>,
    ws2_assets: simis::IsAssets,
    chars3k: usize,
}

impl Sim {
    pub fn new(flavor: Flavor, now: f64) -> Sim {
        Sim {
            flavor,
            pages: Vec::new(),
            current: 0,
            page_start: now,
            started: now,
            narrated: false,
            finished: false,
            logo: None,
            radar_tex: Vec::new(),
            radar_gen: u64::MAX,
            start_page: 0,
            hold: false,
            built_with_data: false,
            three_k: false,
            ttf: false,
            screens3k: Vec::new(),
            chars3k: 30,
            xl: false,
            screensxl: Vec::new(),
            xl_assets: simxl::XlAssets::default(),
            istar: false,
            screensis: Vec::new(),
            is_assets: simis::IsAssets::default(),
            weatherscan: false,
            screensws: Vec::new(),
            ws_assets: simis::IsAssets::default(),
            ws_intro_done: false,
            sat_tex: Vec::new(),
            sat_gen: u64::MAX,
            ws2: false,
            lineup2: Vec::new(),
            ws2_assets: simis::IsAssets::default(),
        }
    }

    fn build_pages(&mut self, wx: &Weather, profile: &Profile) {
        if self.ws2 {
            use simws2::Package as P;
            let mut packages = Vec::new();
            if !self.ws_intro_done {
                packages.push(P::Intro);
            }
            packages.push(P::Forecast);
            for (on, p) in [
                (profile.ws2_minicore, P::MiniCore),
                (profile.ws2_extra_local, P::ExtraLocal),
                (profile.ws2_spanish, P::Spanish),
                (profile.ws2_travel, P::Travel),
                (profile.ws2_airport, P::Airport),
                (profile.ws2_radar, P::Radar),
            ] {
                if on {
                    packages.push(p);
                }
            }
            let list = simws2::screens(wx, &packages, profile.radar_enabled);
            self.pages = list
                .iter()
                .enumerate()
                .map(|(i, (_, s, secs))| Page {
                    seg: Seg::CurrentConditions,
                    sub: i,
                    count: 1,
                    clip: simws2::narration(*s).map(str::to_string),
                    secs: *secs,
                })
                .collect();
            self.lineup2 = list.into_iter().map(|(p, s, _)| (p, s)).collect();
            return;
        }
        if self.weatherscan {
            let mut packages = vec![simws::Package::Forecast];
            if profile.ws_extra_local {
                packages.push(simws::Package::ExtraLocal);
            }
            if profile.ws_minicore {
                packages.push(simws::Package::MiniCore);
            }
            if profile.ws_spanish {
                packages.push(simws::Package::Spanish);
            }
            if profile.ws_airport {
                packages.push(simws::Package::Airport);
            }
            let list = simws::screens(wx, &packages, !self.ws_intro_done, profile.radar_enabled, if profile.satellite_enabled { wx.satellites.len() } else { 0 });
            self.pages = list
                .iter()
                .enumerate()
                .map(|(i, (s, secs))| Page {
                    seg: Seg::CurrentConditions,
                    sub: i,
                    count: 1,
                    clip: simws::narration(*s).map(str::to_string),
                    secs: *secs,
                })
                .collect();
            self.screensws = list.into_iter().map(|(s, _)| s).collect();
            return;
        }
        if self.istar {
            let list = simis::screens(wx, &profile.is_flavor, profile.radar_enabled);
            self.pages = list
                .iter()
                .enumerate()
                .map(|(i, (_, secs))| Page { seg: Seg::CurrentConditions, sub: i, count: 1, clip: None, secs: *secs })
                .collect();
            self.screensis = list.into_iter().map(|(s, _)| s).collect();
            return;
        }
        if self.xl {
            let list = simxl::screens(wx, &profile.xl_flavor);
            self.pages = list
                .iter()
                .enumerate()
                .map(|(i, (_, secs))| Page { seg: Seg::CurrentConditions, sub: i, count: 1, clip: None, secs: *secs })
                .collect();
            self.screensxl = list.into_iter().map(|(s, _)| s).collect();
            return;
        }
        if self.three_k {
            let list = sim3k::screens(wx, self.chars3k, profile.radar_enabled);
            self.pages = list
                .iter()
                .enumerate()
                .map(|(i, (_, secs))| Page { seg: Seg::CurrentConditions, sub: i, count: 1, clip: None, secs: *secs })
                .collect();
            self.screens3k = list.into_iter().map(|(s, _)| s).collect();
            return;
        }
        let secs = profile.page_seconds.clamp(4.0, 30.0) as f64;
        let mut pages = Vec::new();
        if !wx.alerts.is_empty() {
            pages.push(Page { seg: Seg::LocalUpdate, sub: usize::MAX, count: 1, clip: None, secs: secs * 2.0 });
        }
        for (seg, clip) in &self.flavor.segments {
            let lines = lf_lines(wx).len();
            let count = match seg {
                Seg::LocalForecast => lines.div_ceil(LF_LINES).clamp(1, 3),
                Seg::ExtendedForecast => ef_days(wx, &Zone::new(&wx.timezone)).len().div_ceil(3).clamp(1, 2),
                Seg::CurrentRadar | Seg::LocalRadar if !profile.radar_enabled => 0,
                _ => 1,
            };
            for sub in 0..count {
                let page_secs = match seg {
                    Seg::LocalForecast => {
                        let on_page = lines.saturating_sub(sub * LF_LINES).min(LF_LINES);
                        (on_page as f64 * LF_SECS_PER_LINE).max(LF_MIN_SECS)
                    }
                    Seg::CurrentRadar | Seg::LocalRadar => radar_secs(wx.radar.len()),
                    Seg::Travel => travel_secs(wx),
                    _ => secs,
                };
                pages.push(Page { seg: *seg, sub, count, clip: if sub == 0 { Some(clip.clone()) } else { None }, secs: page_secs });
            }
        }
        self.pages = pages;
    }

    /// Advances the timeline; plays narration at the start of each segment.
    pub fn update(&mut self, now: f64, wx: &Weather, profile: &Profile, assets: &mut Assets, audio: &mut Audio) {
        if self.pages.is_empty() {
            self.build_pages(wx, profile);
            self.page_start = now;
            self.narrated = false;
            self.current = self.start_page.min(self.pages.len().saturating_sub(1));
            self.built_with_data = wx.updated.is_some();
        } else if !self.built_with_data && wx.updated.is_some() {
            // The first data arrived after the pages were laid out: lay them out again.
            let seg = self.pages.get(self.current).map(|p| p.seg);
            let screen = self.screens3k.get(self.current).copied();
            let screen_xl = self.screensxl.get(self.current).copied();
            let screen_is = self.screensis.get(self.current).copied();
            let screen_ws = self.screensws.get(self.current).copied();
            let screen_ws2 = self.lineup2.get(self.current).copied();
            self.build_pages(wx, profile);
            self.built_with_data = true;
            if self.hold {
                self.current = self.start_page.min(self.pages.len().saturating_sub(1));
                self.page_start = now;
                return;
            }
            self.current = if self.ws2 {
                screen_ws2.and_then(|s| self.lineup2.iter().position(|x| *x == s)).unwrap_or(0)
            } else if self.weatherscan {
                screen_ws.and_then(|s| self.screensws.iter().position(|x| *x == s)).unwrap_or(0)
            } else if self.istar {
                screen_is.and_then(|s| self.screensis.iter().position(|x| *x == s)).unwrap_or(0)
            } else if self.xl {
                screen_xl.and_then(|s| self.screensxl.iter().position(|x| *x == s)).unwrap_or(0)
            } else if self.three_k {
                screen.and_then(|s| self.screens3k.iter().position(|x| *x == s)).unwrap_or(0)
            } else {
                seg.and_then(|s| self.pages.iter().position(|p| p.seg == s)).unwrap_or(0)
            };
        }
        let Some(page) = self.pages.get(self.current).cloned() else { return };
        if !self.narrated {
            self.narrated = true;
            if profile.narration {
                if let Some(clip) = &page.clip {
                    if let Some(data) = assets.bytes(clip) {
                        audio.narrate(data, profile.narration_volume);
                    }
                }
            }
        }
        if now - self.page_start >= page.secs && !self.hold {
            self.current += 1;
            self.page_start = now;
            self.narrated = false;
            if self.current >= self.pages.len() {
                if profile.loop_continuously {
                    self.current = 0;
                    self.ws_intro_done = true;
                    self.build_pages(wx, profile);
                } else {
                    self.finished = true;
                    self.current = self.pages.len() - 1;
                }
            }
        }
    }

    pub fn current_title(&self) -> String {
        self.pages.get(self.current).map(|p| p.seg.title().to_string()).unwrap_or_default()
    }

    pub fn skip(&mut self, now: f64) {
        self.page_start = now - 1000.0;
    }

    pub fn draw(&mut self, ctx: &Context, painter: &Painter, area: Rect, now: f64, wx: &Weather, profile: &Profile, assets: &mut Assets) {
        let s = (area.width() / W).min(area.height() / H);
        let o = area.center() - Vec2::new(W, H) * s / 2.0;
        let painter = painter.with_clip_rect(Rect::from_min_size(o, Vec2::new(W, H) * s));
        let c = Canvas { p: &painter, o, s };
        c.fill(0.0, 0.0, W, H, Color32::BLACK);

        let fonts = (|| {
            Some(Fonts {
                p: assets.font(ctx, "star4000p")?,
                small: assets.font(ctx, "star4000smalla")?,
                a: assets.font(ctx, "star4000a")?,
                large: assets.font(ctx, "star4000largee")?,
                ext: assets.font(ctx, "star4000extendede")?,
                num: assets.font(ctx, "star4000numbersa")?,
            })
        })();
        let Some(f) = fonts else {
            painter.text(area.center(), egui::Align2::CENTER_CENTER, "Resources not loaded", egui::FontId::monospace(16.0), WHITE);
            return;
        };

        if self.ws2 {
            let tz = Zone::new(&wx.timezone);
            let t = now - self.page_start;
            let since = now - self.started;
            let lineup = self.lineup2.clone();
            let current = self.current;
            let mut wa = std::mem::take(&mut self.ws2_assets);
            wa.set_pack(&assets.zip_paths());
            // Draws the radar map and echoes into a frame-coordinate box (1620 x 1080 frame).
            let mut radar_in = |cv: &Canvas, (x, y, w, h): (f32, f32, f32, f32)| {
                let (fx, fy) = (W / 1620.0, H / 1080.0);
                let k = (w * fx) / W;
                let s = cv.s * k;
                let top = cv.o.y + (y * fy) * cv.s + (h * fy * cv.s - H * s) / 2.0;
                let sub = Canvas { p: cv.p, o: egui::pos2(cv.o.x + x * fx * cv.s, top), s };
                self.draw_radar(ctx, &sub, assets, wx, profile, true, t, false);
            };
            simws2::draw(&c, ctx, &mut wa, &lineup, current, t, since, wx, profile, &tz, &mut radar_in);
            self.ws2_assets = wa;
            return;
        }

        if self.weatherscan {
            let tz = Zone::new(&wx.timezone);
            let screen = self.screensws.get(self.current).copied().unwrap_or(simws::Screen::Intro);
            let t = now - self.page_start;
            if matches!(screen, simws::Screen::Doppler | simws::Screen::RegionalRadar) {
                self.draw_radar(ctx, &c, assets, wx, profile, true, t, false);
            }
            if let simws::Screen::RegionalSat(i) = screen {
                self.draw_satellite(ctx, &c, assets, wx, i, t);
            }
            // What the up-next slide lists: the rest of this package.
            let rest: Vec<simws::Screen> = self
                .screensws
                .iter()
                .skip(self.current + 1)
                .take_while(|s| !matches!(s, simws::Screen::UpNext(_)))
                .copied()
                .collect();
            let mut wa = std::mem::take(&mut self.ws_assets);
            wa.set_pack(&assets.zip_paths());
            simws::draw(&c, ctx, &mut wa, screen, &rest, t, now - self.started, wx, profile, &tz);
            self.ws_assets = wa;
            return;
        }

        if self.istar {
            let tz = Zone::new(&wx.timezone);
            let screen = self.screensis.get(self.current).copied().unwrap_or(simis::Screen::Current);
            let t = now - self.page_start;
            let mut origin = None;
            match screen {
                simis::Screen::RegionalRadar | simis::Screen::LocalRadar => {
                    self.draw_radar(ctx, &c, assets, wx, profile, true, t, false);
                }
                simis::Screen::MapCurrent | simis::Screen::MapForecast(_) => {
                    if let Some(h) = &profile.home {
                        let atlas = maps::REGIONAL;
                        let (ox, oy) = atlas.view_origin(h.lat, h.lon, MAP_VIEW.0, MAP_VIEW.1);
                        draw_atlas(ctx, &c, assets, &atlas, atlas.prefix, ox, oy, MAP_VIEW.0, MAP_VIEW.1);
                        origin = Some((ox, oy));
                    }
                }
                _ => {}
            }
            let mut ia = std::mem::take(&mut self.is_assets);
            ia.set_pack(&assets.zip_paths());
            ia.set_version(&profile.is_version);
            simis::draw(&c, ctx, &mut ia, screen, t, now - self.started, wx, profile, &tz, origin);
            self.is_assets = ia;
            return;
        }

        if self.xl {
            let tz = Zone::new(&wx.timezone);
            let screen = self.screensxl.get(self.current).copied().unwrap_or(simxl::Screen::Current);
            let t = now - self.page_start;
            if screen == simxl::Screen::Radar {
                self.draw_radar(ctx, &c, assets, wx, profile, true, t, false);
            }
            let mut xa = std::mem::take(&mut self.xl_assets);
            xa.set_pack(&assets.zip_paths());
            xa.set_package(&profile.xl_package);
            simxl::draw(&c, ctx, &mut xa, screen, t, now, now - self.started, wx, profile, &tz);
            self.xl_assets = xa;
            return;
        }

        if self.three_k {
            let tz = Zone::new(&wx.timezone);
            let pen = sim3k::Pen { c: &c, ttf: self.ttf, bitmap: f.p.clone() };
            self.chars3k = sim3k::chars_for(&pen);
            let screen = self.screens3k.get(self.current).copied().unwrap_or(sim3k::Screen::Current);
            let secs = self.pages.get(self.current).map(|p| p.secs).unwrap_or(sim3k::PAGE_SECS);
            if screen == sim3k::Screen::Radar {
                self.draw_radar(ctx, &c, assets, wx, profile, true, now - self.page_start, false);
            }
            sim3k::draw(&pen, screen, now - self.page_start, secs, now - self.started, wx, profile, &tz);
            if profile.scanlines {
                for y in (0..H as i32).step_by(2) {
                    c.fill(0.0, y as f32 + 1.0, W, 1.0, Color32::from_black_alpha(60));
                }
            }
            return;
        }

        let tz = Zone::new(&wx.timezone);
        let page = self.pages.get(self.current).cloned().unwrap_or(Page {
            seg: Seg::CurrentConditions,
            sub: 0,
            count: 1,
            clip: None,
            secs: 10.0,
        });
        let t = now - self.page_start;
        let era = self.flavor.era.clone();

        match page.seg {
            Seg::CurrentRadar | Seg::LocalRadar => {
                self.draw_radar(ctx, &c, assets, wx, profile, page.seg == Seg::LocalRadar, t, true);
            }
            Seg::RegionalObs | Seg::RegionalForecast => {
                draw_regional(ctx, &c, assets, &f, wx, profile, page.seg == Seg::RegionalForecast, now, &era);
                self.header(ctx, &c, assets, &f, profile, &tz, page.seg.title(), regional_subtitle(page.seg, wx, &tz).as_deref());
            }
            _ => {
                let bg = if era == "92" || era == "95" { "Layers/backgroundgradient" } else { "Layers/1990-91backgroundgradient" };
                if let Some(g) = assets.tex(ctx, bg) {
                    c.img(&g, 0.0, 0.0, W, H);
                }
                let (title, sub) = match page.seg {
                    Seg::LocalUpdate if page.sub == usize::MAX => ("Weather Bulletin".to_string(), None),
                    Seg::LocalForecast => ("Local Forecast".to_string(), None),
                    Seg::Travel => ("Travel Forecast".to_string(), travel_day(wx, &tz)),
                    Seg::ExtendedForecast => ("Extended Forecast".to_string(), None),
                    Seg::Almanac => ("Almanac".to_string(), None),
                    Seg::LatestObs => ("Latest Observations".to_string(), None),
                    _ => ("Current Conditions".to_string(), None),
                };
                self.header(ctx, &c, assets, &f, profile, &tz, &title, sub.as_deref());
                match page.seg {
                    Seg::LocalUpdate if page.sub == usize::MAX => draw_bulletin(ctx, &c, assets, &f, wx, t, page.secs),
                    Seg::CurrentConditions | Seg::LocalUpdate => draw_cc(ctx, &c, assets, &f, wx, profile, now, &era),
                    Seg::LatestObs => draw_latest(ctx, &c, assets, &f, wx),
                    Seg::LocalForecast => draw_lf(ctx, &c, assets, &f, wx, page.sub),
                    Seg::ExtendedForecast => draw_ef(ctx, &c, assets, &f, wx, &tz, now, page.sub),
                    Seg::Almanac => draw_almanac(ctx, &c, assets, &f, wx, profile, &tz),
                    Seg::Travel => draw_travel(ctx, &c, assets, &f, wx, t, now),
                    _ => {}
                }
            }
        }
        draw_ldl(&c, &f, wx, profile, now - self.started);
        if profile.scanlines {
            for y in (0..H as i32).step_by(2) {
                c.fill(0.0, y as f32 + 1.0, W, 1.0, Color32::from_black_alpha(60));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn header(&mut self, ctx: &Context, c: &Canvas, assets: &mut Assets, f: &Fonts, profile: &Profile, tz: &Zone, title: &str, sub: Option<&str>) {
        if let Some(b) = assets.tex(ctx, "Layers/banner") {
            c.img(&b, 0.0, 24.0, 500.0, 60.0);
        }
        // The person's own logo (Simulation Customization), if any.
        if self.logo.as_ref().map(|l| l.0 != profile.logo_path).unwrap_or(true) {
            let tex = load_file_texture(ctx, &profile.logo_path);
            self.logo = Some((profile.logo_path.clone(), tex));
        }
        if let Some((_, Some(logo))) = &self.logo {
            let [w, h] = logo.size();
            let k = (56.0 / h as f32).min(120.0 / w as f32);
            c.img(logo, 40.0, 26.0 + (56.0 - h as f32 * k) / 2.0, w as f32 * k, h as f32 * k);
        }
        let words: Vec<&str> = title.split(' ').collect();
        let x = 170.0;
        match sub {
            Some(s) => {
                c.text(&f.p, title, x, 26.0, YELLOW);
                c.text(&f.p, s, x, 52.0, YELLOW);
            }
            None if words.len() >= 2 && f.p.width(title) > 300.0 => {
                c.text(&f.p, words[0], x, 26.0, YELLOW);
                c.text(&f.p, &words[1..].join(" "), x, 52.0, YELLOW);
            }
            None if words.len() == 2 => {
                c.text(&f.p, words[0], x, 26.0, YELLOW);
                c.text(&f.p, words[1], x, 52.0, YELLOW);
            }
            None => c.text(&f.p, title, x, 39.0, YELLOW),
        }
        let now = tz.now();
        c.text(&f.small, &now.0, 420.0, 40.0, WHITE);
        c.text(&f.small, &now.1, 420.0, 60.0, WHITE);
    }

    #[allow(clippy::too_many_arguments)]
    /// The regional map with the latest satellite cloud layer over it.
    pub(crate) fn draw_satellite(&mut self, ctx: &Context, c: &Canvas, assets: &mut Assets, wx: &Weather, which: usize, t: f64) {
        let atlas = maps::REGIONAL;
        let (ox, oy) = wx.satellite_origin;
        draw_atlas(ctx, c, assets, &atlas, atlas.prefix, ox, oy, MAP_VIEW.0, MAP_VIEW.1);
        let Some(l) = wx.satellites.get(which) else { return };
        if self.sat_gen != wx.generation || self.sat_tex.len() != wx.satellites.len() {
            self.sat_gen = wx.generation;
            self.sat_tex = wx
                .satellites
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    l.frames
                        .iter()
                        .enumerate()
                        .map(|(j, f)| ctx.load_texture(format!("sat{i}-{j}"), (*f.image).clone(), egui::TextureOptions::LINEAR))
                        .collect()
                })
                .collect();
        }
        let i = crate::nws::sat_frame_index(l.frames.len(), t);
        if let Some(tex) = self.sat_tex.get(which).and_then(|v| v.get(i)) {
            c.img(tex, 0.0, 0.0, W, H);
        }
    }

    pub(crate) fn draw_radar(&mut self, ctx: &Context, c: &Canvas, assets: &mut Assets, wx: &Weather, profile: &Profile, local: bool, t: f64, banner: bool) {
        let atlas: Atlas = maps::RADAR;
        let (vw, vh) = MAP_VIEW;
        let (ox, oy) = match &profile.home {
            Some(h) if wx.radar.is_empty() => atlas.view_origin(h.lat, h.lon, vw, vh),
            _ => wx.radar_origin,
        };
        // Both radar pages show the map at its own size (zooming blurs its labels).
        let zoom = 1.0;
        let (zx, zy) = (ox + vw * (1.0 - 1.0 / zoom) / 2.0, oy + vh * (1.0 - 1.0 / zoom) / 2.0);
        let (zw, zh) = (vw / zoom, vh / zoom);
        draw_atlas(ctx, c, assets, &atlas, atlas.prefix, zx, zy, zw, zh);
        if self.radar_gen != wx.generation || self.radar_tex.len() != wx.radar.len() {
            self.radar_gen = wx.generation;
            self.radar_tex = wx
                .radar
                .iter()
                .enumerate()
                .map(|(i, fr)| ctx.load_texture(format!("radar{i}"), (*fr.image).clone(), egui::TextureOptions::NEAREST))
                .collect();
        }
        if !self.radar_tex.is_empty() {
            let n = self.radar_tex.len();
            // Walk the loop schedule to the frame showing at time t; the loop restarts if the page runs longer.
            let schedule = radar_schedule(n);
            let total = radar_secs(n);
            let mut left = t % total;
            let mut i = n - 1;
            for (frame, steps) in schedule {
                let d = steps as f64 * RADAR_STEP_SECS;
                if left < d {
                    i = frame;
                    break;
                }
                left -= d;
            }
            let tex = &self.radar_tex[i.min(n - 1)];
            let uv = Rect::from_min_max(
                Pos2::new(((zx - ox) / vw) as f32, ((zy - oy) / vh) as f32),
                Pos2::new(((zx - ox + zw) / vw) as f32, ((zy - oy + zh) / vh) as f32),
            );
            c.img_uv(tex, 0.0, 0.0, W, H, uv);
        }
        if let Some(ov) = atlas.overlay {
            draw_atlas(ctx, c, assets, &atlas, ov, zx, zy, zw, zh);
        }
        if !banner {
            return;
        }
        let banner = if local { "Layers/RadarBannerLocal" } else { "Layers/RadarBannerCurrent" };
        if let Some(b) = assets.tex(ctx, banner) {
            let [bw, bh] = b.size();
            c.img(&b, 0.0, 0.0, bw as f32, bh as f32);
        }
        if self.radar_tex.is_empty() {
            if let Some(u) = assets.tex(ctx, "Layers/RadarUnavailable") {
                c.img(&u, (W - 397.0) / 2.0, 150.0, 397.0, 232.0);
            }
        }
    }
}

fn load_file_texture(ctx: &Context, path: &str) -> Option<TextureHandle> {
    if path.trim().is_empty() {
        return None;
    }
    let img = image::open(path).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(ctx.load_texture("logo", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_atlas(ctx: &Context, c: &Canvas, assets: &mut Assets, atlas: &Atlas, prefix: &str, x: f64, y: f64, w: f64, h: f64) {
    let k = W as f64 / w;
    for (i, tx, ty) in atlas.tiles_in(x, y, w, h) {
        if let Some(t) = assets.tex(ctx, &format!("{prefix}{i}")) {
            let sx = ((tx - x) * k) as f32;
            let sy = ((ty - y) * k) as f32;
            c.img(&t, sx, sy, (atlas.tile_w * k) as f32, (atlas.tile_h * k) as f32);
        }
    }
}

/// Time zone of the home city (from the NWS), falling back to this computer's.
pub struct Zone(Option<chrono_tz::Tz>);

impl Zone {
    pub fn new(name: &str) -> Zone {
        Zone(name.parse().ok())
    }
    pub fn fmt(&self, t: DateTime<Utc>, f: &str) -> String {
        match self.0 {
            Some(tz) => t.with_timezone(&tz).format(f).to_string(),
            None => t.with_timezone(&chrono::Local).format(f).to_string(),
        }
    }
    pub fn date(&self, t: DateTime<Utc>) -> chrono::NaiveDate {
        match self.0 {
            Some(tz) => t.with_timezone(&tz).date_naive(),
            None => t.with_timezone(&chrono::Local).date_naive(),
        }
    }
    pub fn hour(&self, t: DateTime<Utc>) -> u32 {
        match self.0 {
            Some(tz) => t.with_timezone(&tz).hour(),
            None => t.with_timezone(&chrono::Local).hour(),
        }
    }
    /// Clock lines: "10:35:21 PM" and "WED NOV 18".
    pub fn now(&self) -> (String, String) {
        let t = Utc::now();
        let time = self.fmt(t, "%l:%M:%S %p").trim_start().to_string();
        (time, self.fmt(t, "%a %b %e").to_uppercase().replace("  ", " "))
    }
}

// ---------------------------------------------------------------- icons

#[derive(Clone, Copy, PartialEq)]
pub enum IconSet {
    Current,
    Extended,
    Regional,
}

fn icon_candidates(code: &str, text: &str, day: bool) -> Vec<String> {
    let d = if day { "1" } else { "0" };
    let v: Vec<&str> = match code {
        "skc" | "few" | "hot" | "cold" => vec!["Clear#"],
        "sct" => vec!["PartlyCloudy#"],
        "bkn" => vec!["MostlyCloudy#"],
        "ovc" => vec!["Cloudy"],
        "wind_skc" | "wind_few" => vec!["WindySunny", "Windy", "Clear#"],
        "wind_sct" | "wind_bkn" | "wind_ovc" => vec!["Windy", "MostlyCloudy#"],
        "snow" => vec!["Snow"],
        "blizzard" => vec!["BlowSnow", "WindySnow", "Snow"],
        "rain_snow" => vec!["RainSnow", "Mix"],
        "rain_sleet" => vec!["SleetRain", "Sleet"],
        "snow_sleet" => vec!["SleetSnow", "Sleet"],
        "fzra" | "rain_fzra" => vec!["FreezingRain"],
        "snow_fzra" => vec!["SnowIce", "SleetIce", "FreezingRain"],
        "sleet" => vec!["Sleet"],
        "rain" => vec!["Rain"],
        "rain_showers" => vec!["Showers", "Rain"],
        "rain_showers_hi" => vec!["ScatShowers", "Showers"],
        "tsra" | "tornado" | "hurricane" | "tropical_storm" => vec!["TStorm"],
        "tsra_sct" => vec!["ScatTStorms", "TStorm"],
        "tsra_hi" => vec!["IsolatedTStorms", "ScatTStorms", "TStorm"],
        "dust" | "smoke" | "haze" => vec!["Haze#", "Fog"],
        "fog" => vec!["Fog"],
        _ => {
            let t = text.to_lowercase();
            if t.contains("thunder") {
                vec!["TStorm"]
            } else if t.contains("snow") && t.contains("rain") {
                vec!["RainSnow"]
            } else if t.contains("snow") {
                vec!["Snow"]
            } else if t.contains("freezing") {
                vec!["FreezingRain"]
            } else if t.contains("sleet") {
                vec!["Sleet"]
            } else if t.contains("shower") {
                vec!["Showers"]
            } else if t.contains("rain") || t.contains("drizzle") {
                vec!["Rain"]
            } else if t.contains("fog") || t.contains("mist") {
                vec!["Fog"]
            } else if t.contains("haze") || t.contains("smoke") {
                vec!["Haze#"]
            } else if t.contains("mostly cloudy") {
                vec!["MostlyCloudy#"]
            } else if t.contains("partly") || t.contains("mostly sunny") || t.contains("mostly clear") {
                vec!["PartlyCloudy#"]
            } else if t.contains("cloudy") || t.contains("overcast") {
                vec!["Cloudy"]
            } else {
                vec!["Clear#"]
            }
        }
    };
    let mut out = Vec::new();
    for n in v {
        out.push(n.replace('#', d));
        if n.contains('#') {
            out.push(n.replace('#', "1"));
        }
    }
    out.push("Cloudy".into());
    out
}

fn icon_dir(set: IconSet, era: &str) -> &'static str {
    match set {
        IconSet::Extended => "ExtendedIcons/9209/",
        IconSet::Regional => "RegionalIcons/9209/",
        IconSet::Current => match era {
            "91" => "CurrentConditionsIcons/0591/",
            "92" | "95" => "CurrentConditionsIcons/0791/",
            _ => "CurrentConditionsIcons/",
        },
    }
}

/// Draws an animated icon centred on (cx, cy); returns the frame size.
#[allow(clippy::too_many_arguments)]
fn draw_icon(ctx: &Context, c: &Canvas, assets: &mut Assets, set: IconSet, era: &str, code: &str, text: &str, day: bool, cx: f32, cy: f32, now: f64, max: Option<Vec2>) {
    let dir = icon_dir(set, era);
    for cand in icon_candidates(code, text, day) {
        let mut name = format!("{dir}{cand}");
        // Spellings differ between the icon sets.
        for (a, b) in [("Thunder", "Thunde2"), ("ThunderSnow", "Thundersnow")] {
            if !assets.has(&name) && name.ends_with(a) {
                name = name.replace(a, b);
            }
        }
        if !assets.has(&name) {
            continue;
        }
        if let Some(strip) = assets.strip(ctx, &name) {
            let fw = strip.size[0] as f32 / strip.frames as f32;
            let fh = strip.size[1] as f32;
            let frame = ((now / ICON_FRAME_SECS) as usize) % strip.frames;
            let uv = Rect::from_min_max(
                Pos2::new(frame as f32 / strip.frames as f32, 0.0),
                Pos2::new((frame + 1) as f32 / strip.frames as f32, 1.0),
            );
            let k = max.map(|m| (m.x / fw).min(m.y / fh).min(1.0)).unwrap_or(1.0);
            let (w, h) = (fw * k, fh * k);
            c.img_uv(&strip.tex, cx - w / 2.0, cy - h / 2.0, w, h, uv);
            return;
        }
    }
}

// ---------------------------------------------------------------- text helpers

fn compass(deg: f64) -> &'static str {
    const D: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    D[((deg.rem_euclid(360.0) + 22.5) / 45.0) as usize % 8]
}

pub fn short_condition(text: &str, max: usize) -> String {
    let mut s = text.to_string();
    for (a, b) in [
        ("Thunderstorms", "T'storms"), ("Thunderstorm", "T'storm"), ("Light ", "Lt "), ("Heavy ", "Hvy "),
        ("Showers", "Shwrs"), ("Freezing", "Frz"), ("Partly", "P"), ("Mostly", "M"), ("and", "&"),
        ("Chance", "Chc"), ("Scattered", "Sct"), ("Isolated", "Iso"), ("Slight", "Sl"),
    ] {
        if s.chars().count() <= max {
            break;
        }
        s = s.replace(a, b);
    }
    s.chars().take(max).collect()
}

pub(crate) fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

pub(crate) fn fmt_temp(t: Option<f64>) -> String {
    t.map(|v| format!("{}", v.round() as i64)).unwrap_or_else(|| "--".into())
}

fn obs_wind(o: &Obs) -> String {
    match (o.wind_mph, o.wind_deg) {
        (Some(s), _) if s < 1.0 => "Calm".into(),
        (Some(s), Some(d)) => format!("{} {}", compass(d), s.round() as i64),
        (Some(s), None) => format!("VAR {}", s.round() as i64),
        _ => "--".into(),
    }
}

fn box_bg(ctx: &Context, c: &Canvas, assets: &mut Assets) {
    if let Some(b) = assets.tex(ctx, "Layers/bluebox") {
        c.img(&b, 54.0, 90.0, 532.0, 309.0);
    }
}

// ---------------------------------------------------------------- pages

#[allow(clippy::too_many_arguments)]
fn draw_cc(ctx: &Context, c: &Canvas, assets: &mut Assets, f: &Fonts, wx: &Weather, profile: &Profile, now: f64, era: &str) {
    box_bg(ctx, c, assets);
    let Some(o) = &wx.cc else {
        c.text_c(&f.p, "Conditions not available", 320.0, 220.0, WHITE);
        return;
    };
    let lx = 190.0;
    c.text_c(&f.large, &format!("{}°", fmt_temp(o.temp_f)), lx, 100.0, WHITE);
    c.text_c(&f.p, &short_condition(&o.text, 14), lx, 162.0, WHITE);
    draw_icon(ctx, c, assets, IconSet::Current, era, &o.icon, &o.text, o.is_day, lx, 255.0, now, Some(Vec2::new(200.0, 110.0)));
    c.text(&f.p, &format!("Wind: {}", obs_wind(o)), 74.0, 318.0, WHITE);
    if let Some(g) = o.gust_mph.filter(|g| *g >= 1.0) {
        c.text(&f.p, &format!("Gusts to {}", g.round() as i64), 74.0, 352.0, WHITE);
    }

    let rx = 335.0;
    c.text(&f.p, &short_condition(&profile.ldl_name(), 14), rx, 100.0, YELLOW);
    let mut lines = vec![
        format!("Humidity: {}%", o.rh.map(|h| (h.round() as i64).to_string()).unwrap_or("--".into())),
        format!("Dewpoint: {}°", fmt_temp(o.dew_f)),
        match o.ceiling_ft {
            Some(cft) => format!("Ceiling: {} ft.", ((cft / 100.0).round() * 100.0) as i64),
            None => "Ceiling:Unlimited".into(),
        },
        format!("Visibility: {} mi.", o.visibility_mi.map(|v| format!("{}", v.round().min(10.0) as i64)).unwrap_or("--".into())),
        format!("Pressure: {} {}", o.pressure_in.map(|p| format!("{p:.2}")).unwrap_or("--".into()), o.trend),
    ];
    if let Some(hi) = o.heat_index_f.filter(|hi| o.temp_f.map(|t| hi - t >= 1.0).unwrap_or(false)) {
        lines.push(format!("Heat Index: {}°", hi.round() as i64));
    } else if let Some(wc) = o.wind_chill_f.filter(|wc| o.temp_f.map(|t| t - wc >= 1.0).unwrap_or(false)) {
        lines.push(format!("Wind Chill: {}°", wc.round() as i64));
    }
    for (i, l) in lines.iter().enumerate() {
        c.text(&f.p, l, rx, 138.0 + i as f32 * 36.0, WHITE);
    }
}

/// Drops station codes in front of a name ("EW9965 Lakeside" -> "Lakeside", "KPIT Pittsburgh" ->
/// "Pittsburgh"): leading words with a digit in them, or 4-letter all-capital ICAO codes.
pub(crate) fn strip_station_code(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let is_code = |w: &str| {
        let w = w.trim_matches(|c: char| !c.is_alphanumeric());
        (w.chars().any(|c| c.is_ascii_digit()) && w.chars().any(|c| c.is_ascii_alphabetic())) || (w.len() == 4 && w.chars().all(|c| c.is_ascii_uppercase()))
    };
    let skip = words.iter().take_while(|w| is_code(w)).count();
    if skip >= words.len() {
        return name.trim().to_string();
    }
    words[skip..].join(" ")
}

/// A station's name for a list: no code in front, no "International Airport" and the like.
/// Pages fit it to their own column.
pub(crate) fn station_label(name: &str) -> String {
    let name = strip_station_code(name);
    let mut s = name.split([',', '-', '/', '(']).next().unwrap_or(&name).trim().to_string();
    for w in [" International", " Regional", " Municipal", " Airport", " Field", " County", " Executive", " Memorial", " Intl", " Arpt"] {
        s = s.replace(w, "");
    }
    s.trim().to_string()
}

fn draw_latest(ctx: &Context, c: &Canvas, assets: &mut Assets, f: &Fonts, wx: &Weather) {
    box_bg(ctx, c, assets);
    c.text_r(&f.p, "°F", 340.0, 100.0, YELLOW);
    c.text(&f.p, "WEATHER", 360.0, 100.0, YELLOW);
    c.text(&f.p, "WIND", 500.0, 100.0, YELLOW);
    if wx.latest.is_empty() {
        c.text_c(&f.p, "No observations", 320.0, 220.0, WHITE);
    }
    for (i, o) in wx.latest.iter().take(7).enumerate() {
        let y = 136.0 + i as f32 * 36.0;
        // Names end before the temperature column (right edge 340, room for "100").
        let name = fit_to(&station_label(&o.name), 225.0, &|s| f.p.width(s));
        c.text(&f.p, &name, 70.0, y, WHITE);
        c.text_r(&f.p, &fmt_temp(o.temp_f), 340.0, y, WHITE);
        c.text(&f.p, &short_condition(&o.text, 8), 360.0, y, WHITE);
        let wind = obs_wind(o);
        c.text(&f.p, &short_condition(&wind, 6), 500.0, y, WHITE);
    }
}

fn lf_lines(wx: &Weather) -> Vec<String> {
    let mut lines = Vec::new();
    for p in wx.periods.iter().take(3) {
        let text = format!("{}...{}", p.name.to_uppercase(), p.detailed.to_uppercase());
        lines.extend(wrap(&text, LF_CHARS));
    }
    lines
}

fn draw_lf(ctx: &Context, c: &Canvas, assets: &mut Assets, f: &Fonts, wx: &Weather, sub: usize) {
    box_bg(ctx, c, assets);
    let lines = lf_lines(wx);
    if lines.is_empty() {
        c.text_c(&f.p, "Forecast not available", 320.0, 220.0, WHITE);
        return;
    }
    for (i, l) in lines.iter().skip(sub * LF_LINES).take(LF_LINES).enumerate() {
        c.text(&f.p, l, 66.0, 100.0 + i as f32 * 40.0, WHITE);
    }
}

/// Up to three days after today: (day name, day period, following night's period).
pub(crate) fn ef_days<'a>(wx: &'a Weather, tz: &Zone) -> Vec<(String, &'a Period, Option<&'a Period>)> {
    let today = tz.date(Utc::now());
    let mut out = Vec::new();
    for (i, p) in wx.periods.iter().enumerate() {
        if !p.is_day {
            continue;
        }
        let Some(start) = p.start else { continue };
        if tz.date(start) <= today {
            continue;
        }
        let night = wx.periods.get(i + 1).filter(|n| !n.is_day);
        out.push((tz.fmt(start, "%a").to_uppercase(), p, night));
        if out.len() == 6 {
            break;
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn draw_ef(ctx: &Context, c: &Canvas, assets: &mut Assets, f: &Fonts, wx: &Weather, tz: &Zone, now: f64, sub: usize) {
    // Two pages of three days each (ws4kp extendedforecast.mjs totalScreens 2).
    let days: Vec<_> = ef_days(wx, tz).into_iter().skip(sub * 3).take(3).collect();
    if days.is_empty() {
        box_bg(ctx, c, assets);
        c.text_c(&f.p, "Forecast not available", 320.0, 220.0, WHITE);
        return;
    }
    let efbox = assets.tex(ctx, "Layers/efbox");
    for (i, (name, day, night)) in days.iter().enumerate() {
        let x = 59.0 + i as f32 * 176.0;
        if let Some(b) = &efbox {
            c.img(b, x, 95.0, 174.0, 297.0);
        }
        let cx = x + 87.0;
        c.text_c(&f.p, name, cx, 102.0, YELLOW);
        draw_icon(ctx, c, assets, IconSet::Extended, "92", &day.icon, &day.short, true, cx, 182.0, now, Some(Vec2::new(160.0, 90.0)));
        let words = wrap(&short_condition(&day.short, 22), 10);
        for (j, l) in words.iter().take(2).enumerate() {
            c.text_c(&f.ext, l, cx, 236.0 + j as f32 * 30.0, WHITE);
        }
        c.text_c(&f.p, "Lo", x + 45.0, 300.0, CYAN);
        c.text_c(&f.p, "Hi", x + 129.0, 300.0, YELLOW);
        let lo = night.and_then(|n| n.temp).map(|t| t.to_string()).unwrap_or("--".into());
        let hi = day.temp.map(|t| t.to_string()).unwrap_or("--".into());
        c.text_c(&f.large, &lo, x + 45.0, 330.0, WHITE);
        c.text_c(&f.large, &hi, x + 129.0, 330.0, WHITE);
    }
}

fn draw_almanac(ctx: &Context, c: &Canvas, assets: &mut Assets, f: &Fonts, _wx: &Weather, profile: &Profile, tz: &Zone) {
    box_bg(ctx, c, assets);
    let Some(home) = &profile.home else { return };
    let today = tz.date(Utc::now());
    let days = [today, today + Duration::days(1)];
    for (i, d) in days.iter().enumerate() {
        let x = 330.0 + i as f32 * 150.0;
        c.text_c(&f.p, &d.format("%A").to_string(), x, 100.0, YELLOW);
        let (rise, set) = match astro::sun_times(*d, home.lat, home.lon) {
            Some((r, s)) => (tz.fmt(r, "%l:%M %P").trim().to_string(), tz.fmt(s, "%l:%M %P").trim().to_string()),
            None => ("--".into(), "--".into()),
        };
        c.text_c(&f.p, &rise, x, 136.0, WHITE);
        c.text_c(&f.p, &set, x, 172.0, WHITE);
    }
    c.text_r(&f.p, "Sunrise:", 240.0, 136.0, YELLOW);
    c.text_r(&f.p, "Sunset:", 240.0, 172.0, YELLOW);

    c.text(&f.p, "Moon Data:", 70.0, 214.0, YELLOW);
    for (i, (phase, when)) in astro::next_phases(Utc::now()).iter().enumerate() {
        let cx = 125.0 + i as f32 * 130.0;
        c.text_c(&f.p, phase.label(), cx, 246.0, YELLOW);
        if let Some(t) = assets.tex(ctx, &format!("Almanac/{}", phase.label())) {
            c.img(&t, cx - 33.0, 280.0, 66.0, 63.0);
        }
        c.text_c(&f.p, &tz.fmt(*when, "%b %e").replace("  ", " "), cx, 350.0, WHITE);
    }
}

fn travel_day(wx: &Weather, tz: &Zone) -> Option<String> {
    let first = wx.travel.iter().find_map(|t| t.periods.iter().find(|p| p.is_day))?;
    Some(format!("For {}", tz.fmt(first.start?, "%A")))
}

/// The travel list scrolls up once through every city (timing in `travel_secs`).
fn draw_travel(ctx: &Context, c: &Canvas, assets: &mut Assets, f: &Fonts, wx: &Weather, t: f64, now: f64) {
    if let Some(g) = assets.tex(ctx, "Layers/tcfgradient") {
        c.img(&g, 0.0, 90.0, 640.0, 289.0);
    }
    c.text_r(&f.p, "LOW", 470.0, 98.0, CYAN);
    c.text_r(&f.p, "HIGH", 570.0, 98.0, YELLOW);
    if wx.travel.is_empty() {
        c.text_c(&f.p, "Travel forecast not available", 320.0, 220.0, WHITE);
        return;
    }
    let max = travel_scroll(wx);
    let offset = (((t - TRAVEL_PAUSE).max(0.0) * TRAVEL_SCROLL_SPEED) as f32).min(max);
    let clip = c.p.with_clip_rect(c.rect(0.0, 130.0, W, TRAVEL_VISIBLE + 6.0));
    let c = &Canvas { p: &clip, o: c.o, s: c.s };
    for (i, city) in wx.travel.iter().enumerate() {
        let y = 134.0 + i as f32 * TRAVEL_ROW - offset;
        if !(90.0..380.0).contains(&y) {
            continue;
        }
        c.text(&f.p, &short_condition(&city.place.name, 14), 60.0, y, WHITE);
        let day = city.periods.iter().position(|p| p.is_day);
        if let Some(di) = day {
            let p = &city.periods[di];
            draw_icon(ctx, c, assets, IconSet::Regional, "92", &p.icon, &p.short, true, 340.0, y + 16.0, now, Some(Vec2::new(60.0, 36.0)));
            let lo = city.periods.get(di + 1).and_then(|n| n.temp).map(|t| t.to_string()).unwrap_or("--".into());
            c.text_r(&f.p, &lo, 470.0, y, WHITE);
            c.text_r(&f.p, &p.temp.map(|t| t.to_string()).unwrap_or("--".into()), 570.0, y, WHITE);
        }
    }
}

fn regional_subtitle(seg: Seg, wx: &Weather, tz: &Zone) -> Option<String> {
    if seg != Seg::RegionalForecast {
        return None;
    }
    let p = wx.regional.iter().find_map(|r| r.periods.iter().find(|p| p.is_day && p.start.map(|s| tz.hour(s) < 18).unwrap_or(true)))?;
    Some(format!("For {}", tz.fmt(p.start?, "%A")))
}

#[allow(clippy::too_many_arguments)]
fn draw_regional(ctx: &Context, c: &Canvas, assets: &mut Assets, f: &Fonts, wx: &Weather, profile: &Profile, forecast: bool, now: f64, _era: &str) {
    let atlas = maps::REGIONAL;
    let Some(home) = &profile.home else { return };
    let (vw, vh) = MAP_VIEW;
    let (ox, oy) = atlas.view_origin(home.lat, home.lon, vw, vh);
    draw_atlas(ctx, c, assets, &atlas, atlas.prefix, ox, oy, vw, vh);
    if wx.regional.is_empty() {
        c.text_c(&f.p, "Loading regional cities...", 320.0, 240.0, WHITE);
    }
    for city in &wx.regional {
        let (x, y) = atlas.to_px(city.place.lat, city.place.lon);
        let (sx, sy) = ((x - ox) as f32, (y - oy) as f32);
        let (icon, text, day, temp) = if forecast {
            match city.periods.iter().find(|p| p.is_day) {
                Some(p) => (p.icon.clone(), p.short.clone(), true, p.temp.map(|t| t as f64)),
                None => continue,
            }
        } else {
            match &city.obs {
                Some(o) => (o.icon.clone(), o.text.clone(), o.is_day, o.temp_f),
                None => continue,
            }
        };
        draw_icon(ctx, c, assets, IconSet::Regional, "92", &icon, &text, day, sx - 20.0, sy + 4.0, now, Some(Vec2::new(44.0, 38.0)));
        c.text(&f.num, &fmt_temp(temp), sx + 6.0, sy - 10.0, YELLOW);
        c.text_c(&f.a, &short_condition(&city.place.name, 12), sx, sy - 40.0, WHITE);
    }
    let _ = nws::WS_RADAR;
}

fn draw_bulletin(ctx: &Context, c: &Canvas, assets: &mut Assets, f: &Fonts, wx: &Weather, t: f64, secs: f64) {
    box_bg(ctx, c, assets);
    let mut lines = Vec::new();
    for a in &wx.alerts {
        lines.push(a.event.to_uppercase());
        lines.extend(wrap(&a.description.replace('\n', " ").to_uppercase(), LF_CHARS));
        lines.push(String::new());
    }
    let visible = LF_LINES as f64;
    let total = lines.len() as f64;
    let scroll = if total > visible { ((t / secs) * (total - visible + 1.0) * 40.0) as f32 } else { 0.0 };
    let clip = c.p.with_clip_rect(c.rect(60.0, 96.0, 520.0, 296.0));
    let cc = Canvas { p: &clip, o: c.o, s: c.s };
    for (i, l) in lines.iter().enumerate() {
        let y = 100.0 + i as f32 * 40.0 - scroll;
        if y > 60.0 && y < 400.0 {
            let col = if i == 0 || lines.get(i.wrapping_sub(1)).map(|p| p.is_empty()).unwrap_or(false) { YELLOW } else { WHITE };
            cc.text(&f.p, l, 66.0, y, col);
        }
    }
}

/// The lower display line: current conditions in turn, then the crawl message.
fn draw_ldl(c: &Canvas, f: &Fonts, wx: &Weather, profile: &Profile, t: f64) {
    let mut msgs: Vec<String> = Vec::new();
    if let Some(o) = &wx.cc {
        msgs.push(format!("Conditions at {}", short_condition(&profile.ldl_name(), 22)));
        msgs.push(short_condition(&o.text, 36));
        msgs.push(format!("Temp: {}°F", fmt_temp(o.temp_f)));
        msgs.push(format!(
            "Humidity: {}%   Dewpoint: {}°",
            o.rh.map(|h| (h.round() as i64).to_string()).unwrap_or("--".into()),
            fmt_temp(o.dew_f)
        ));
        msgs.push(format!("Barometric Pressure: {} {}", o.pressure_in.map(|p| format!("{p:.2}")).unwrap_or("--".into()), o.trend));
        msgs.push(format!("Wind: {}", obs_wind(o)));
        msgs.push(format!(
            "Visib: {} mi.  Ceiling: {}",
            o.visibility_mi.map(|v| format!("{}", v.round().min(10.0) as i64)).unwrap_or("--".into()),
            o.ceiling_ft.map(|cf| format!("{} ft.", ((cf / 100.0).round() * 100.0) as i64)).unwrap_or("Unlimited".into())
        ));
    } else if wx.busy {
        msgs.push("Receiving weather data...".into());
    } else if !wx.status.is_empty() {
        msgs.push(short_condition(&wx.status, 38));
    }
    let crawl = if profile.crawl_enabled { current_crawl(profile) } else { None };
    let cycle_msgs = msgs.len() as f64 * LDL_SECS;
    let crawl_secs = crawl.as_ref().map(|m| CRAWL_START_DELAY + (f.p.width(m) as f64 + W as f64) / CRAWL_SPEED).unwrap_or(0.0);
    let cycle = cycle_msgs + crawl_secs;
    if cycle <= 0.0 {
        return;
    }
    let pos = t % cycle;
    if pos < cycle_msgs {
        let i = (pos / LDL_SECS) as usize;
        if let Some(m) = msgs.get(i) {
            c.text(&f.p, m, 56.0, 412.0, WHITE);
        }
    } else if let Some(m) = crawl {
        let x = W - ((pos - cycle_msgs - CRAWL_START_DELAY).max(0.0) * CRAWL_SPEED) as f32;
        c.text(&f.p, &m, x, 412.0, WHITE);
    }
}

/// The crawl message for this time of day: messages take turns, one per interval from midnight.
fn current_crawl(profile: &Profile) -> Option<String> {
    let msgs: Vec<&String> = profile.crawl.iter().filter(|m| !m.trim().is_empty()).collect();
    if msgs.is_empty() {
        return None;
    }
    let now = chrono::Local::now();
    let minutes = now.hour() * 60 + now.minute();
    let slot = (minutes / profile.crawl_interval_min.max(15)) as usize;
    Some(msgs[slot % msgs.len()].clone())
}

/// Shortens `s` until `width(s) <= max`: whole words dropped from the end first, then letters.
pub(crate) fn fit_to(s: &str, max: f32, width: &dyn Fn(&str) -> f32) -> String {
    if width(s) <= max {
        return s.to_string();
    }
    let words: Vec<&str> = s.split_whitespace().collect();
    for n in (1..words.len()).rev() {
        let t = words[..n].join(" ");
        if width(&t) <= max {
            return t;
        }
    }
    let mut t: String = s.to_string();
    while !t.is_empty() && width(&t) > max {
        t.pop();
    }
    t.trim_end().to_string()
}
