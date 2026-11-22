//! Weather from today's National Weather Service feeds:
//! api.weather.gov (points, stations, observations, forecasts, alerts) and the
//! NWS GeoServer radar mosaic (opengeo.ncep.noaa.gov, WMS).

use crate::airports::{self, Airport, AirportWx, Delays};
use crate::cities;
use crate::config::{Place, Profile};
use crate::maps::{self, Atlas};
use chrono::{DateTime, Duration, Timelike, Utc};
use egui::{Color32, ColorImage};
use serde_json::Value;
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};

const API: &str = "https://api.weather.gov";
const RADAR_WMS: &str = "https://opengeo.ncep.noaa.gov/geoserver/conus/conus_bref_qcd/ows";
/// GOES water-vapor and snow/ice pictures from NOAA nowCOAST (free, no key; keeps about 7 hours).
const SATELLITE_WMS: &str = "https://nowcoast.noaa.gov/geoserver/satellite/wms";
/// GOES-East clean infrared (band 13) from NASA GIBS (free, no key; keeps months), for the cloud loop.
const GIBS_WMS: &str = "https://gibs.earthdata.nasa.gov/wms/epsg3857/best/wms.cgi";
const GIBS_IR_LAYER: &str = "GOES-East_ABI_Band13_Clean_Infrared";
/// The satellite loop: 11 pictures an hour apart, the newest about 30 minutes old (archives lag).
pub const SAT_LOOP_HOURS: i64 = 10;
const SAT_LAG_MINUTES: i64 = 30;

/// Satellite pictures and how each is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SatProduct {
    /// Infrared cloud tops in white.
    Clouds,
    /// Upper-level moisture on a green, yellow, red scale.
    WaterVapor,
    /// Snow and ice (band 5, daylight only) in purple.
    SnowIce,
}

impl SatProduct {
    pub fn label(self) -> &'static str {
        match self {
            SatProduct::Clouds => "Clouds",
            SatProduct::WaterVapor => "Water Vapor",
            SatProduct::SnowIce => "Snow & Ice",
        }
    }
}

#[derive(Clone)]
pub struct SatLoop {
    pub product: SatProduct,
    /// Oldest first.
    pub frames: Vec<RadarFrame>,
}

/// Grey levels where each product starts to show and where it is full strength (estimated).
fn sat_color(product: SatProduct, v: f32) -> Color32 {
    let ramp = |lo: f32, hi: f32| ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    match product {
        SatProduct::Clouds => Color32::from_white_alpha((ramp(160.0, 230.0) * 235.0) as u8),
        SatProduct::WaterVapor => {
            let k = ramp(115.0, 185.0);
            if k <= 0.0 {
                return Color32::TRANSPARENT;
            }
            // Green to yellow to red as the moisture deepens.
            let (r, g) = if k < 0.5 { ((k * 2.0 * 255.0) as u8, 255) } else { (255, ((1.0 - (k - 0.5) * 2.0) * 255.0) as u8) };
            Color32::from_rgba_unmultiplied(r, g, 0, (90.0 + 130.0 * k) as u8)
        }
        SatProduct::SnowIce => {
            let k = ramp(70.0, 200.0);
            Color32::from_rgba_unmultiplied(0x9b, 0x4d, 0xe0, (k * 225.0) as u8)
        }
    }
}

/// Seconds per satellite loop picture, and the extra hold on the newest (estimated).
pub const SAT_STEP_SECS: f64 = 0.6;
pub const SAT_HOLD_SECS: f64 = 2.4;

/// Which picture of an `n`-picture loop shows `t` seconds into the slide.
pub fn sat_frame_index(n: usize, t: f64) -> usize {
    if n == 0 {
        return 0;
    }
    let cycle = n as f64 * SAT_STEP_SECS + SAT_HOLD_SECS;
    (((t % cycle) / SAT_STEP_SECS) as usize).min(n - 1)
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
const USER_AGENT: &str = "WeatherStarPlus/4.2 (desktop weather display)";

/// The screen area the radar and regional maps fill (atlas pixels = screen pixels).
pub const MAP_VIEW: (f64, f64) = (640.0, 480.0);

#[derive(Clone, Debug, Default)]
pub struct Obs {
    pub station: String,
    pub name: String,
    pub temp_f: Option<f64>,
    pub dew_f: Option<f64>,
    pub rh: Option<f64>,
    pub wind_deg: Option<f64>,
    pub wind_mph: Option<f64>,
    pub gust_mph: Option<f64>,
    pub pressure_in: Option<f64>,
    pub trend: char,
    pub visibility_mi: Option<f64>,
    pub ceiling_ft: Option<f64>,
    pub heat_index_f: Option<f64>,
    pub wind_chill_f: Option<f64>,
    pub text: String,
    pub icon: String,
    pub is_day: bool,
    pub time: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Default)]
pub struct Period {
    pub name: String,
    pub temp: Option<i64>,
    pub is_day: bool,
    pub short: String,
    pub detailed: String,
    pub icon: String,
    pub start: Option<DateTime<Utc>>,
    /// "NW 10" (direction and speed in mph).
    pub wind: String,
    /// Chance of precipitation, percent.
    pub pop: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct CityWx {
    pub place: Place,
    pub obs: Option<Obs>,
    pub periods: Vec<Period>,
}

#[derive(Clone, Debug)]
pub struct Alert {
    pub event: String,
    pub headline: String,
    pub description: String,
}

#[derive(Clone)]
pub struct RadarFrame {
    pub time: DateTime<Utc>,
    pub image: Arc<ColorImage>,
}

#[derive(Clone, Debug)]
pub struct Station {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Default)]
pub struct Weather {
    pub generation: u64,
    pub timezone: String,
    pub office: String,
    pub zone: String,
    pub stations: Vec<Station>,
    pub cc: Option<Obs>,
    pub latest: Vec<Obs>,
    pub periods: Vec<Period>,
    /// Hourly forecast (for the XL daypart page).
    pub hourly: Vec<Period>,
    pub alerts: Vec<Alert>,
    pub regional: Vec<CityWx>,
    pub travel: Vec<CityWx>,
    pub radar: Vec<RadarFrame>,
    pub radar_origin: (f64, f64),
    /// Latest satellite cloud layer over the regional map view, and that view's origin.
    pub satellites: Vec<SatLoop>,
    pub satellite_origin: (f64, f64),
    /// The airports nearest home and the national list, each with its weather and FAA delays
    /// (fetched only for the Weatherscan airport packages).
    pub airports: Vec<AirportWx>,
    pub national_airports: Vec<AirportWx>,
    pub updated: Option<DateTime<Utc>>,
    pub busy: bool,
    pub status: String,
    pub errors: Vec<String>,
}

#[cfg(not(target_arch = "wasm32"))]
pub enum Request {
    Refresh(Box<Profile>),
}

/// The desktop fetcher: a background thread that refreshes on request and every few minutes.
#[cfg(not(target_arch = "wasm32"))]
pub struct Fetcher {
    pub shared: Arc<Mutex<Weather>>,
    tx: Sender<Request>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Fetcher {
    pub fn start(ctx: egui::Context) -> Fetcher {
        let shared = Arc::new(Mutex::new(Weather::default()));
        let (tx, rx) = std::sync::mpsc::channel();
        let s = shared.clone();
        std::thread::spawn(move || worker(s, rx, ctx));
        Fetcher { shared, tx }
    }

    pub fn refresh(&self, profile: &Profile) {
        let _ = self.tx.send(Request::Refresh(Box::new(profile.clone())));
    }

    /// The thread keeps its own time; nothing to do each frame.
    pub fn tick(&self) {}

    pub fn snapshot(&self) -> Weather {
        self.shared.lock().map(|w| w.clone()).unwrap_or_default()
    }
}

/// Whether a new profile moved the places, so the slow (regional, travel) round runs at once.
fn places_changed(old: Option<&Profile>, new: &Profile) -> bool {
    old.map(|o| o.home != new.home || o.regional != new.regional || o.travel != new.travel).unwrap_or(true)
}

/// The web fetcher: one refresh at a time on the page's own task queue (no threads in a browser);
/// `tick`, called every frame, starts the periodic refresh.
#[cfg(target_arch = "wasm32")]
pub struct Fetcher {
    pub shared: Arc<Mutex<Weather>>,
    state: std::rc::Rc<std::cell::RefCell<WebState>>,
    ctx: egui::Context,
}

#[cfg(target_arch = "wasm32")]
struct WebState {
    /// Taken while a refresh runs.
    client: Option<Client>,
    profile: Option<Profile>,
    pending: Option<Profile>,
    last_slow: DateTime<Utc>,
    last_run: DateTime<Utc>,
}

#[cfg(target_arch = "wasm32")]
impl Fetcher {
    pub fn start(ctx: egui::Context) -> Fetcher {
        let long_ago = Utc::now() - Duration::hours(2);
        let state = WebState { client: Some(Client::new()), profile: None, pending: None, last_slow: long_ago, last_run: long_ago };
        Fetcher { shared: Arc::new(Mutex::new(Weather::default())), state: std::rc::Rc::new(std::cell::RefCell::new(state)), ctx }
    }

    pub fn refresh(&self, profile: &Profile) {
        self.state.borrow_mut().pending = Some(profile.clone());
        web_kick(self.state.clone(), self.shared.clone(), self.ctx.clone());
    }

    pub fn tick(&self) {
        let due = {
            let st = self.state.borrow();
            st.client.is_some() && st.pending.is_none() && st.profile.as_ref().map(|p| Utc::now() - st.last_run > Duration::minutes(p.refresh_minutes.max(5) as i64)).unwrap_or(false)
        };
        if due {
            let p = self.state.borrow().profile.clone();
            self.state.borrow_mut().pending = p;
            web_kick(self.state.clone(), self.shared.clone(), self.ctx.clone());
        }
    }

    pub fn snapshot(&self) -> Weather {
        self.shared.lock().map(|w| w.clone()).unwrap_or_default()
    }
}

/// Starts the waiting refresh unless one is running (that one starts it when it finishes).
#[cfg(target_arch = "wasm32")]
fn web_kick(state: std::rc::Rc<std::cell::RefCell<WebState>>, shared: Arc<Mutex<Weather>>, ctx: egui::Context) {
    let (mut client, p, slow) = {
        let mut st = state.borrow_mut();
        let Some(client) = st.client.take() else { return };
        let Some(p) = st.pending.take() else {
            st.client = Some(client);
            return;
        };
        if places_changed(st.profile.as_ref(), &p) {
            st.last_slow = Utc::now() - Duration::hours(2);
        }
        let slow = Utc::now() - st.last_slow > Duration::minutes(30);
        if slow {
            st.last_slow = Utc::now();
        }
        st.last_run = Utc::now();
        st.profile = Some(p.clone());
        (client, p, slow)
    };
    wasm_bindgen_futures::spawn_local(async move {
        if let Some(home) = p.home.clone() {
            fetch_all(&mut client, &shared, &ctx, &p, &home, slow).await;
        }
        state.borrow_mut().client = Some(client);
        web_kick(state, shared, ctx);
    });
}

struct PointInfo {
    forecast: String,
    hourly: String,
    stations_url: String,
    timezone: String,
    office: String,
    zone: String,
}

struct Client {
    #[cfg(not(target_arch = "wasm32"))]
    agent: ureq::Agent,
    points: HashMap<String, PointInfo>,
    nearest_station: HashMap<String, Vec<Station>>,
    /// Satellite pictures by address, kept between refreshes (old ones are dropped).
    sat_cache: HashMap<String, (ColorImage, bool)>,
    /// For the FAA: its firewall refuses the built-in TLS, so this uses the system's (SChannel on Windows).
    #[cfg(not(target_arch = "wasm32"))]
    faa: ureq::Agent,
}

impl Client {
    /// The body and content type of one address. The desktop asks with its own client (and the
    /// system's TLS for the FAA, whose firewall refuses the built-in one); the web version uses the
    /// browser's fetch, which can't set a User-Agent and only reaches services that allow it (CORS).
    async fn fetch(&self, url: &str, accept: Option<&str>, faa: bool) -> Result<(String, Vec<u8>), String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let agent = if faa { &self.faa } else { &self.agent };
            let mut req = agent.get(url).set("User-Agent", USER_AGENT);
            if let Some(a) = accept {
                req = req.set("Accept", a);
            }
            let resp = req.call().map_err(|e| short_err(url, &e.to_string()))?;
            let kind = resp.content_type().to_string();
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut resp.into_reader(), &mut bytes).map_err(|e| short_err(url, &e.to_string()))?;
            Ok((kind, bytes))
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = faa;
            crate::web::fetch(url, accept).await.map_err(|e| short_err(url, &e))
        }
    }

    async fn get(&self, url: &str) -> Result<Value, String> {
        let (_, body) = self.fetch(url, Some("application/geo+json"), false).await?;
        serde_json::from_slice(&body).map_err(|e| short_err(url, &e.to_string()))
    }

    /// The FAA's airport events (delays, ground stops, closures).
    async fn faa_events(&self) -> Result<Value, String> {
        // The FAA lets no web page read its feed (CORS): the web version gets it through WeatherSTAR
        // Plus in service mode, which relays it like every other request (see web::fetch).
        let (_, body) = self.fetch(airports::FAA_EVENTS, None, true).await.map_err(|e| short_err("FAA", &e))?;
        serde_json::from_slice(&body).map_err(|e| short_err("FAA", &e.to_string()))
    }

    async fn point(&mut self, lat: f64, lon: f64) -> Result<&PointInfo, String> {
        let key = format!("{lat:.4},{lon:.4}");
        if !self.points.contains_key(&key) {
            let v = self.get(&format!("{API}/points/{key}")).await?;
            let p = &v["properties"];
            let info = PointInfo {
                forecast: p["forecast"].as_str().unwrap_or_default().to_string(),
                hourly: p["forecastHourly"].as_str().unwrap_or_default().to_string(),
                stations_url: p["observationStations"].as_str().unwrap_or_default().to_string(),
                timezone: p["timeZone"].as_str().unwrap_or_default().to_string(),
                office: p["cwa"].as_str().unwrap_or_default().to_string(),
                zone: p["forecastZone"].as_str().unwrap_or_default().rsplit('/').next().unwrap_or_default().to_string(),
            };
            if info.forecast.is_empty() {
                return Err(format!("No NWS forecast is available for {key}"));
            }
            self.points.insert(key.clone(), info);
        }
        Ok(&self.points[&key])
    }

    async fn stations(&mut self, url: &str) -> Result<Vec<Station>, String> {
        if let Some(s) = self.nearest_station.get(url) {
            return Ok(s.clone());
        }
        let v = self.get(url).await?;
        let list: Vec<Station> = v["features"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|f| Station {
                        id: f["properties"]["stationIdentifier"].as_str().unwrap_or_default().to_string(),
                        name: f["properties"]["name"].as_str().unwrap_or_default().to_string(),
                    })
                    .filter(|s| !s.id.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        self.nearest_station.insert(url.to_string(), list.clone());
        Ok(list)
    }

    async fn observations(&self, station: &Station, limit: usize) -> Result<Vec<Obs>, String> {
        let v = self.get(&format!("{API}/stations/{}/observations?limit={limit}", station.id)).await?;
        Ok(v["features"]
            .as_array()
            .map(|a| a.iter().map(|f| parse_obs(&f["properties"], station)).collect())
            .unwrap_or_default())
    }

    async fn latest(&self, station: &Station) -> Result<Obs, String> {
        let v = self.get(&format!("{API}/stations/{}/observations/latest", station.id)).await?;
        Ok(parse_obs(&v["properties"], station))
    }

    async fn forecast(&self, url: &str) -> Result<Vec<Period>, String> {
        let v = self.get(url).await?;
        Ok(v["properties"]["periods"]
            .as_array()
            .map(|a| a.iter().map(parse_period).collect())
            .unwrap_or_default())
    }

    async fn alerts(&self, lat: f64, lon: f64) -> Result<Vec<Alert>, String> {
        let v = self.get(&format!("{API}/alerts/active?point={lat:.4},{lon:.4}")).await?;
        Ok(v["features"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|f| {
                        let p = &f["properties"];
                        Alert {
                            event: p["event"].as_str().unwrap_or_default().to_string(),
                            headline: p["headline"].as_str().unwrap_or_default().to_string(),
                            description: p["description"].as_str().unwrap_or_default().to_string(),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    /// One satellite picture of a lat/lon box at a time, as a coloured layer for `product`.
    /// Pictures already fetched for the same time and box are reused.
    async fn satellite_frame(&mut self, product: SatProduct, bbox: (f64, f64, f64, f64), time: DateTime<Utc>) -> Result<(ColorImage, bool), String> {
        const R: f64 = 6378137.0;
        let mx = |lon: f64| R * lon.to_radians();
        let my = |lat: f64| R * (std::f64::consts::FRAC_PI_4 + lat.to_radians() / 2.0).tan().ln();
        let (w, h) = MAP_VIEW;
        let (base, layer, stamp) = match product {
            SatProduct::Clouds => (GIBS_WMS, GIBS_IR_LAYER, time.format("%Y-%m-%dT%H:%M:00Z").to_string()),
            SatProduct::WaterVapor => (SATELLITE_WMS, "goes_water_vapor_imagery", time.format("%Y-%m-%dT%H:%M:00.000Z").to_string()),
            SatProduct::SnowIce => (SATELLITE_WMS, "goes_snow_ice_imagery", time.format("%Y-%m-%dT%H:%M:00.000Z").to_string()),
        };
        let url = format!(
            "{base}?service=WMS&version=1.1.1&request=GetMap&layers={layer}&styles=&format=image/png&transparent=true&srs=EPSG:3857&bbox={:.0},{:.0},{:.0},{:.0}&width={}&height={}&time={stamp}",
            mx(bbox.0), my(bbox.1), mx(bbox.2), my(bbox.3), w as u32, h as u32
        );
        if let Some(img) = self.sat_cache.get(&url) {
            return Ok(img.clone());
        }
        let (kind, bytes) = self.fetch(&url, None, false).await.map_err(|e| short_err("satellite", &e))?;
        if !kind.starts_with("image/png") {
            return Err("The satellite service did not return a picture".into());
        }
        let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?.to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        // Whether the service had a picture for this time (missing times come back see-through).
        let has_data = img.pixels().filter(|p| p.0[3] > 30).count() * 2 > (img.width() * img.height()) as usize;
        let pixels: Vec<Color32> = img
            .pixels()
            .map(|p| if p.0[3] < 20 { Color32::TRANSPARENT } else { sat_color(product, (p.0[0] as f32 + p.0[1] as f32 + p.0[2] as f32) / 3.0) })
            .collect();
        let out = ColorImage { size, pixels };
        self.sat_cache.insert(url, (out.clone(), has_data));
        Ok((out, has_data))
    }

    /// One radar image of the view, in the original's eight precipitation colours.
    async fn radar_frame(&self, bbox: (f64, f64, f64, f64), time: Option<DateTime<Utc>>, min_dbz: f32) -> Result<ColorImage, String> {
        let (w, h) = MAP_VIEW;
        let mut url = format!(
            "{RADAR_WMS}?service=WMS&version=1.1.1&request=GetMap&layers=conus_bref_qcd&styles=&format=image/png&transparent=true&srs=EPSG:4326&bbox={:.4},{:.4},{:.4},{:.4}&width={}&height={}",
            bbox.0, bbox.1, bbox.2, bbox.3, w as u32, h as u32
        );
        if let Some(t) = time {
            url.push_str(&format!("&time={}", t.format("%Y-%m-%dT%H:%M:00.000Z")));
        }
        let (kind, bytes) = self.fetch(&url, None, false).await.map_err(|e| short_err("radar", &e))?;
        if !kind.starts_with("image/png") {
            return Err("The radar service did not return a picture".into());
        }
        let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?.to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        let pixels = img.pixels().map(|p| recolor(p.0, min_dbz)).collect();
        Ok(ColorImage { size, pixels })
    }
}

fn short_err(what: &str, e: &str) -> String {
    let what = what.trim_start_matches(API);
    format!("{what}: {}", e.chars().take(120).collect::<String>())
}

fn num(v: &Value) -> Option<f64> {
    v["value"].as_f64()
}

fn c_to_f(c: f64) -> f64 {
    c * 9.0 / 5.0 + 32.0
}

/// NWS icon address -> its first condition code, e.g. ".../day/tsra_sct,40?size=medium" -> "tsra_sct".
pub fn icon_code(url: &str) -> (String, bool) {
    let path = url.split('?').next().unwrap_or_default();
    let is_day = !path.contains("/night/");
    let mut parts = path.rsplit('/');
    let mut last = parts.next().unwrap_or_default();
    let prev = parts.next().unwrap_or_default();
    // "…/day/rain,40/snow" has two conditions; the first one is shown.
    if prev != "day" && prev != "night" && !prev.is_empty() {
        last = prev;
    }
    (last.split(',').next().unwrap_or_default().to_string(), is_day)
}

fn parse_obs(p: &Value, station: &Station) -> Obs {
    let (icon, is_day) = icon_code(p["icon"].as_str().unwrap_or_default());
    let ceiling_ft = p["cloudLayers"].as_array().and_then(|layers| {
        layers
            .iter()
            .filter(|l| matches!(l["amount"].as_str(), Some("BKN") | Some("OVC") | Some("VV")))
            .filter_map(|l| l["base"]["value"].as_f64())
            .map(|m| m * 3.28084)
            .reduce(f64::min)
    });
    Obs {
        station: station.id.clone(),
        name: station.name.clone(),
        temp_f: num(&p["temperature"]).map(c_to_f),
        dew_f: num(&p["dewpoint"]).map(c_to_f),
        rh: num(&p["relativeHumidity"]),
        wind_deg: num(&p["windDirection"]),
        wind_mph: num(&p["windSpeed"]).map(|k| k * 0.621371),
        gust_mph: num(&p["windGust"]).map(|k| k * 0.621371),
        pressure_in: num(&p["barometricPressure"]).map(|pa| pa / 3386.389),
        trend: 'S',
        visibility_mi: num(&p["visibility"]).map(|m| m / 1609.344),
        ceiling_ft,
        heat_index_f: num(&p["heatIndex"]).map(c_to_f),
        wind_chill_f: num(&p["windChill"]).map(c_to_f),
        text: p["textDescription"].as_str().unwrap_or_default().to_string(),
        icon,
        is_day,
        time: p["timestamp"].as_str().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).map(|t| t.with_timezone(&Utc)),
    }
}

fn parse_period(p: &Value) -> Period {
    let (icon, _) = icon_code(p["icon"].as_str().unwrap_or_default());
    Period {
        name: p["name"].as_str().unwrap_or_default().to_string(),
        temp: p["temperature"].as_i64(),
        is_day: p["isDaytime"].as_bool().unwrap_or(true),
        short: p["shortForecast"].as_str().unwrap_or_default().to_string(),
        detailed: p["detailedForecast"].as_str().unwrap_or_default().to_string(),
        icon,
        start: p["startTime"].as_str().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).map(|t| t.with_timezone(&Utc)),
        wind: format!("{} {}", p["windDirection"].as_str().unwrap_or_default(), p["windSpeed"].as_str().unwrap_or_default().replace(" mph", "")).trim().to_string(),
        pop: p["probabilityOfPrecipitation"]["value"].as_i64(),
    }
}

/// Standard NWS reflectivity colours and the dBZ each stands for.
const NWS_PALETTE: &[([u8; 3], f32)] = &[
    ([4, 233, 231], 5.0), ([1, 159, 244], 10.0), ([3, 0, 244], 15.0), ([2, 253, 2], 20.0), ([1, 197, 1], 25.0),
    ([0, 142, 0], 30.0), ([253, 248, 2], 35.0), ([229, 188, 0], 40.0), ([253, 149, 0], 45.0), ([253, 0, 0], 50.0),
    ([212, 0, 0], 55.0), ([188, 0, 0], 60.0), ([248, 0, 253], 65.0), ([152, 84, 198], 70.0), ([253, 253, 253], 75.0),
];

/// The original's eight precipitation colours, light to heavy (sampled from Layers/RadarBannerCurrent).
pub const WS_RADAR: [[u8; 3]; 8] = [
    [0x31, 0xd2, 0x16], [0x1c, 0x8a, 0x12], [0x14, 0x5a, 0x0f], [0x0a, 0x28, 0x0a],
    [0xc4, 0xb3, 0x46], [0xbe, 0x48, 0x13], [0xab, 0x0e, 0x0e], [0x73, 0x1f, 0x04],
];

fn recolor(p: [u8; 4], min_dbz: f32) -> Color32 {
    if p[3] < 40 {
        return Color32::TRANSPARENT;
    }
    let dist = |c: &[u8; 3]| (0..3).map(|i| (c[i] as i32 - p[i] as i32).pow(2)).sum::<i32>();
    let dbz = NWS_PALETTE.iter().min_by_key(|(c, _)| dist(c)).map(|x| x.1).unwrap_or(0.0);
    if dbz < min_dbz {
        return Color32::TRANSPARENT;
    }
    let level = match dbz as i32 {
        ..=19 => 0,
        20..=24 => 1,
        25..=29 => 2,
        30..=34 => 3,
        35..=39 => 4,
        40..=44 => 5,
        45..=49 => 6,
        _ => 7,
    };
    let c = WS_RADAR[level];
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Regional cities chosen automatically: well-known cities inside the regional
/// map view around home, kept at least 110 map pixels apart.
pub fn auto_regional(home: &Place) -> Vec<Place> {
    let atlas = maps::REGIONAL;
    let (w, h) = MAP_VIEW;
    let (ox, oy) = atlas.view_origin(home.lat, home.lon, w, h);
    let mut picked: Vec<(Place, f64, f64)> = vec![];
    let (hx, hy) = atlas.to_px(home.lat, home.lon);
    picked.push((home.clone(), hx, hy));
    let mut cands: Vec<(Place, f64, f64)> = cities::notable_places()
        .into_iter()
        .map(|p| {
            let (x, y) = atlas.to_px(p.lat, p.lon);
            (p, x, y)
        })
        .filter(|(_, x, y)| *x > ox + 75.0 && *x < ox + w - 75.0 && *y > oy + 140.0 && *y < oy + h - 90.0)
        .collect();
    cands.sort_by(|a, b| {
        let da = (a.1 - hx).hypot(a.2 - hy);
        let db = (b.1 - hx).hypot(b.2 - hy);
        db.partial_cmp(&da).unwrap()
    });
    for c in cands {
        if picked.len() >= 9 {
            break;
        }
        if picked.iter().all(|p| (p.1 - c.1).hypot(p.2 - c.2) > 110.0) {
            picked.push(c);
        }
    }
    picked.into_iter().map(|p| p.0).collect()
}

fn publish(shared: &Arc<Mutex<Weather>>, ctx: &egui::Context, f: impl FnOnce(&mut Weather)) {
    if let Ok(mut w) = shared.lock() {
        f(&mut w);
        w.generation += 1;
    }
    ctx.request_repaint();
}

impl Client {
    fn new() -> Client {
        Client {
            #[cfg(not(target_arch = "wasm32"))]
            agent: ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(20)).build(),
            points: HashMap::new(),
            nearest_station: HashMap::new(),
            sat_cache: HashMap::new(),
            #[cfg(not(target_arch = "wasm32"))]
            faa: native_tls::TlsConnector::new()
                .map(|t| ureq::AgentBuilder::new().tls_connector(Arc::new(t)))
                .unwrap_or_else(|_| ureq::AgentBuilder::new())
                .timeout(std::time::Duration::from_secs(20))
                .build(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn worker(shared: Arc<Mutex<Weather>>, rx: Receiver<Request>, ctx: egui::Context) {
    let mut client = Client::new();
    let mut profile: Option<Profile> = None;
    let mut last_slow = Utc::now() - Duration::hours(2);
    loop {
        let wait = profile.as_ref().map(|p| p.refresh_minutes.max(5) as u64 * 60).unwrap_or(3600);
        match rx.recv_timeout(std::time::Duration::from_secs(wait)) {
            Ok(Request::Refresh(p)) => {
                if places_changed(profile.as_ref(), &p) {
                    last_slow = Utc::now() - Duration::hours(2);
                }
                profile = Some(*p);
                while let Ok(Request::Refresh(p)) = rx.try_recv() {
                    profile = Some(*p);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let Some(p) = profile.clone() else { continue };
        let Some(home) = p.home.clone() else { continue };
        let slow = Utc::now() - last_slow > Duration::minutes(30);
        // The desktop's requests block, so the async steps finish as they're polled.
        pollster::block_on(fetch_all(&mut client, &shared, &ctx, &p, &home, slow));
        if slow {
            last_slow = Utc::now();
        }
    }
}

async fn fetch_all(c: &mut Client, shared: &Arc<Mutex<Weather>>, ctx: &egui::Context, p: &Profile, home: &Place, slow: bool) {
    let mut errors = Vec::new();
    publish(shared, ctx, |w| {
        w.busy = true;
        w.status = "Contacting the National Weather Service...".into();
    });

    // Home point: forecast office, zone, time zone, nearby stations.
    let (forecast_url, stations_url, hourly_url) = match c.point(home.lat, home.lon).await {
        Ok(info) => {
            let (f, s, tz, office, zone) =
                (info.forecast.clone(), info.stations_url.clone(), info.timezone.clone(), info.office.clone(), info.zone.clone());
            let h = info.hourly.clone();
            publish(shared, ctx, |w| {
                w.timezone = tz;
                w.office = office;
                w.zone = zone;
            });
            (f, s, h)
        }
        Err(e) => {
            publish(shared, ctx, |w| {
                w.busy = false;
                w.status = format!("Weather unavailable: {e}");
                w.errors = vec![e];
            });
            return;
        }
    };
    let stations = c.stations(&stations_url).await.unwrap_or_else(|e| {
        errors.push(e);
        Vec::new()
    });

    // Current conditions: chosen station, then backup, then nearest ones with a temperature.
    let mut order: Vec<Station> = Vec::new();
    for id in [&p.cc_station, &p.cc_backup_station] {
        if !id.trim().is_empty() {
            let id = id.trim().to_uppercase();
            let name = stations.iter().find(|s| s.id == id).map(|s| s.name.clone()).unwrap_or_default();
            order.push(Station { id, name });
        }
    }
    order.extend(stations.iter().take(4).cloned());
    let mut cc = None;
    for s in &order {
        match c.observations(s, 8).await {
            Ok(list) if list.first().map(|o| o.temp_f.is_some()).unwrap_or(false) => {
                let mut o = list[0].clone();
                o.trend = pressure_trend(&list);
                cc = Some(o);
                break;
            }
            Ok(_) => {}
            Err(e) => errors.push(e),
        }
    }
    let st = stations.clone();
    publish(shared, ctx, |w| {
        w.stations = st;
        w.cc = cc;
    });

    match c.forecast(&forecast_url).await {
        Ok(periods) => publish(shared, ctx, |w| w.periods = periods),
        Err(e) => errors.push(e),
    }
    match c.forecast(&hourly_url).await {
        Ok(hourly) => publish(shared, ctx, |w| w.hourly = hourly),
        Err(e) => errors.push(e),
    }
    match c.alerts(home.lat, home.lon).await {
        Ok(alerts) => publish(shared, ctx, |w| w.alerts = alerts),
        Err(e) => errors.push(e),
    }

    if p.wants_airports() {
        publish(shared, ctx, |w| w.status = "Loading airport delays...".into());
        let delays = match c.faa_events().await {
            Ok(v) => Some(airports::parse_events(&v, Utc::now())),
            Err(e) => {
                errors.push(e);
                None
            }
        };
        // An airport the FAA lists nothing for (or no FAA answer) shows "No Delay".
        let delays_for = |iata: &str| delays.as_ref().and_then(|d| d.get(iata).cloned()).unwrap_or_else(Delays::none);
        let national_list: &[Airport] = if p.is_weatherscan() { &airports::NATIONAL_LOCAL } else { &airports::NATIONAL };
        let old = shared.lock().map(|w| w.national_airports.clone()).unwrap_or_default();
        let same_list = old.len() == national_list.len() && old.iter().zip(national_list).all(|(h, a)| h.iata == a.0);
        // The sixteen national airports' weather is fetched on the slow rounds; delays every time.
        let mut lists: [Vec<AirportWx>; 2] = [Vec::new(), Vec::new()];
        for (k, (list, with_obs)) in [(airports::nearest(home), true), (national_list.to_vec(), slow || !same_list)].into_iter().enumerate() {
            for a in list {
                let obs = if with_obs {
                    c.latest(&Station { id: a.1.into(), name: a.2.into() }).await.ok().filter(|o| o.temp_f.is_some())
                } else {
                    old.iter().find(|o| o.iata == a.0).and_then(|o| o.obs.clone())
                };
                lists[k].push(AirportWx { iata: a.0.into(), name: a.2.into(), obs, delays: delays_for(a.0) });
            }
        }
        let [local, national] = lists;
        publish(shared, ctx, |w| {
            w.airports = local;
            w.national_airports = national;
        });
    }

    if p.radar_enabled {
        publish(shared, ctx, |w| w.status = "Loading radar...".into());
        let atlas: Atlas = maps::RADAR;
        let (ox, oy) = atlas.view_origin(home.lat, home.lon, MAP_VIEW.0, MAP_VIEW.1);
        let (top, left) = atlas.to_latlon(ox, oy);
        let (bottom, right) = atlas.to_latlon(ox + MAP_VIEW.0, oy + MAP_VIEW.1);
        let bbox = (left, bottom, right, top);
        let now = Utc::now();
        let base = now - Duration::minutes(now.minute() as i64 % 10 + 10);
        let base = base.with_second(0).unwrap_or(base);
        let n = p.radar_frames.clamp(1, 10);
        let mut frames = Vec::new();
        for k in (1..n).rev() {
            let t = base - Duration::minutes(10 * (k as i64 - 1));
            if let Ok(img) = c.radar_frame(bbox, Some(t), p.radar_min_dbz).await {
                frames.push(RadarFrame { time: t, image: Arc::new(img) });
            }
        }
        match c.radar_frame(bbox, None, p.radar_min_dbz).await {
            Ok(img) => frames.push(RadarFrame { time: now, image: Arc::new(img) }),
            Err(e) => errors.push(e),
        }
        publish(shared, ctx, |w| {
            w.radar = frames;
            w.radar_origin = (ox, oy);
        });
    }

    if p.satellite_enabled {
        publish(shared, ctx, |w| w.status = "Loading satellite loops...".into());
        // The regional map's view; its y is linear in Mercator, so a Web Mercator picture lines up.
        let atlas: Atlas = maps::REGIONAL;
        let (ox, oy) = atlas.view_origin(home.lat, home.lon, MAP_VIEW.0, MAP_VIEW.1);
        let (top, left) = atlas.to_latlon(ox, oy);
        let (bottom, right) = atlas.to_latlon(ox + MAP_VIEW.0, oy + MAP_VIEW.1);
        let bbox = (left, bottom, right, top);
        let newest = Utc::now() - Duration::minutes(SAT_LAG_MINUTES);
        let newest = newest - Duration::minutes(newest.minute() as i64 % 10);
        let newest = newest.with_second(0).unwrap_or(newest);
        if c.sat_cache.len() > 120 {
            c.sat_cache.clear();
        }
        let mut loops = Vec::new();
        for (product, on) in [(SatProduct::Clouds, p.sat_clouds), (SatProduct::WaterVapor, p.sat_water_vapor), (SatProduct::SnowIce, p.sat_snow_ice)] {
            if !on {
                continue;
            }
            let mut frames = Vec::new();
            for k in (0..=SAT_LOOP_HOURS).rev() {
                let t = newest - Duration::hours(k);
                match c.satellite_frame(product, bbox, t).await {
                    Ok((img, true)) => frames.push(RadarFrame { time: t, image: Arc::new(img) }),
                    Ok(_) => {}
                    Err(e) => {
                        if errors.len() < 6 {
                            errors.push(e);
                        }
                    }
                }
            }
            if !frames.is_empty() {
                loops.push(SatLoop { product, frames });
            }
        }
        publish(shared, ctx, |w| {
            w.satellites = loops;
            w.satellite_origin = (ox, oy);
        });
    }

    // Latest observations: nearby stations.
    let mut latest = Vec::new();
    for s in stations.iter().take(p.latest_obs_count.clamp(1, 10)) {
        if let Ok(o) = c.latest(s).await {
            if o.temp_f.is_some() {
                latest.push(o);
            }
        }
    }
    publish(shared, ctx, |w| w.latest = latest);

    if slow {
        publish(shared, ctx, |w| w.status = "Loading regional and travel cities...".into());
        let regional_places = if p.regional_auto || p.regional.is_empty() { auto_regional(home) } else { p.regional.clone() };
        let mut regional = Vec::new();
        for place in regional_places {
            regional.push(city_weather(c, &place, true, &mut errors).await);
        }
        publish(shared, ctx, |w| w.regional = regional);
        let travel_places = if p.travel.is_empty() { cities::travel_defaults() } else { p.travel.clone() };
        let mut travel = Vec::new();
        for place in travel_places {
            travel.push(city_weather(c, &place, false, &mut errors).await);
        }
        publish(shared, ctx, |w| w.travel = travel);
    }

    errors.truncate(6);
    publish(shared, ctx, |w| {
        w.busy = false;
        w.updated = Some(Utc::now());
        w.status = if errors.is_empty() {
            "Weather data is up to date".into()
        } else {
            format!("Updated with {} problem(s)", errors.len())
        };
        w.errors = errors;
    });
}

async fn city_weather(c: &mut Client, place: &Place, with_obs: bool, errors: &mut Vec<String>) -> CityWx {
    let mut out = CityWx { place: place.clone(), obs: None, periods: Vec::new() };
    let (forecast, stations_url) = match c.point(place.lat, place.lon).await {
        Ok(i) => (i.forecast.clone(), i.stations_url.clone()),
        Err(e) => {
            errors.push(e);
            return out;
        }
    };
    if with_obs {
        if let Ok(st) = c.stations(&stations_url).await {
            for s in st.iter().take(2) {
                if let Ok(o) = c.latest(s).await {
                    if o.temp_f.is_some() {
                        out.obs = Some(o);
                        break;
                    }
                }
            }
        }
    }
    match c.forecast(&forecast).await {
        Ok(p) => out.periods = p,
        Err(e) => errors.push(e),
    }
    out
}

/// Rising, falling or steady: latest pressure against one about three hours older.
fn pressure_trend(list: &[Obs]) -> char {
    let Some(first) = list.first() else { return 'S' };
    let (Some(p0), Some(t0)) = (first.pressure_in, first.time) else { return 'S' };
    for o in list.iter().skip(1) {
        if let (Some(p), Some(t)) = (o.pressure_in, o.time) {
            if t0 - t >= Duration::minutes(150) {
                let d = p0 - p;
                return if d > 0.02 { 'R' } else if d < -0.02 { 'F' } else { 'S' };
            }
        }
    }
    'S'
}
