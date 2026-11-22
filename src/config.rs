//! The person's settings ("profile"), saved as JSON in their app-data folder.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Place {
    pub name: String,
    pub state: String,
    pub lat: f64,
    pub lon: f64,
}

impl Place {
    pub fn label(&self) -> String {
        if self.state.is_empty() {
            self.name.clone()
        } else {
            format!("{}, {}", self.name, self.state)
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Song {
    pub path: String,
    pub flavor: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub data_file: Option<String>,
    pub home: Option<Place>,
    /// Name shown on the lower display line; the home city's name when empty.
    pub ldl_name: String,
    /// Observation station for current conditions; the nearest one when empty.
    pub cc_station: String,
    pub cc_backup_station: String,
    pub latest_obs_count: usize,
    pub regional_auto: bool,
    pub regional: Vec<Place>,
    pub travel: Vec<Place>,
    pub radar_enabled: bool,
    pub radar_frames: usize,
    pub radar_min_dbz: f32,
    pub flavor: String,
    pub narration: bool,
    pub narration_volume: f32,
    pub music_volume: f32,
    pub playlist: Vec<Song>,
    pub vscroll_song: String,
    pub crawl: Vec<String>,
    pub crawl_interval_min: u32,
    pub crawl_enabled: bool,
    pub page_seconds: f32,
    pub loop_continuously: bool,
    pub logo_path: String,
    pub scale: f32,
    pub scanlines: bool,
    pub fullscreen: bool,
    pub refresh_minutes: u32,
    /// "4000" (WeatherSTAR 4000, the original) or "3000" (WeatherSTAR 3000+, after ws3kp).
    pub personality: String,
    /// Folder holding the Star3000 fonts; the app-data fonts folder when empty.
    pub star3000_fonts: String,
    /// WeatherSTAR XL flavor: "D" (1 min), "K" (90 s) or "M" (2 min).
    pub xl_flavor: String,
    /// Folder holding the XL fonts (Akzidenz Grotesk etc.); system fonts when empty.
    pub xl_fonts: String,
    /// IntelliSTAR flavor: "D" (60 s), "K" (90 s) or "M" (120 s).
    pub is_flavor: String,
    /// WeatherSTAR XL graphics package: "v1", "v2" or "v3".
    pub xl_package: String,
    /// IntelliSTAR graphics version: "2007", "2008", "2009" or "2010".
    pub is_version: String,
    /// Weatherscan Local: the provider named on the provider slide, and the packages in the lineup.
    pub ws_provider: String,
    pub ws_extra_local: bool,
    pub ws_minicore: bool,
    pub ws_spanish: bool,
    /// Fetch GOES satellite pictures (NOAA nowCOAST) for the satellite slides.
    pub satellite_enabled: bool,
    /// Which satellite loops to show: infrared clouds, water vapor, snow and ice.
    pub sat_clouds: bool,
    pub sat_water_vapor: bool,
    pub sat_snow_ice: bool,
    /// Weatherscan v2 (and v1): provider name and the packages after the forecast.
    pub ws2_provider: String,
    pub ws2_minicore: bool,
    pub ws2_extra_local: bool,
    pub ws2_spanish: bool,
    pub ws2_travel: bool,
    pub ws2_radar: bool,
    /// Weatherscan v2 look: "2005", "2007" or "2010" (icon set and background of that era).
    pub ws2_version: String,
    /// The airport package (FAA delays and airport weather) in Weatherscan v1/v2 and in Weatherscan Local.
    pub ws2_airport: bool,
    pub ws_airport: bool,
    /// Weatherscan branding: the provider's logo (a picture's name in the datapack's tvproviders
    /// folder, empty for none) and the taglines; `{provider}` and `{year}` are filled in.
    pub ws2_provider_logo: String,
    pub ws2_tagline: String,
    pub ws2_copyright: String,
    pub ws_provider_logo: String,
    pub ws_tagline: String,
}

pub const WS2_TAGLINE: &str = "Weatherscan is only available on {provider}";
pub const WS2_COPYRIGHT: &str = "© {year} The Weather Channel, Inc. All Rights Reserved";
pub const WS_TAGLINE: &str = "Your Source for Weatherscan Local";

/// A tagline with `{provider}` and `{year}` filled in.
pub fn brand(template: &str, provider: &str, year: &str) -> String {
    template.replace("{provider}", provider).replace("{year}", year)
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            data_file: None,
            home: None,
            ldl_name: String::new(),
            cc_station: String::new(),
            cc_backup_station: String::new(),
            latest_obs_count: 7,
            regional_auto: true,
            regional: Vec::new(),
            travel: Vec::new(),
            radar_enabled: true,
            radar_frames: 6,
            radar_min_dbz: 10.0,
            flavor: "92 D".into(),
            narration: true,
            narration_volume: 0.8,
            music_volume: 0.6,
            playlist: Vec::new(),
            vscroll_song: String::new(),
            crawl: vec!["Thanks for watching your local forecast".into()],
            crawl_interval_min: 60,
            crawl_enabled: true,
            page_seconds: 9.0,
            loop_continuously: true,
            logo_path: String::new(),
            scale: 1.0,
            scanlines: false,
            fullscreen: false,
            refresh_minutes: 10,
            personality: "4000".into(),
            star3000_fonts: String::new(),
            xl_flavor: "M".into(),
            xl_fonts: String::new(),
            is_flavor: "M".into(),
            xl_package: "v2".into(),
            is_version: "2009".into(),
            ws_provider: String::new(),
            ws_extra_local: true,
            ws_minicore: true,
            ws_spanish: true,
            satellite_enabled: true,
            sat_clouds: true,
            sat_water_vapor: true,
            sat_snow_ice: true,
            ws2_provider: String::new(),
            ws2_minicore: true,
            ws2_extra_local: true,
            ws2_spanish: true,
            ws2_travel: true,
            ws2_radar: false,
            ws2_version: "2010".into(),
            ws2_airport: true,
            ws_airport: true,
            ws2_provider_logo: String::new(),
            ws2_tagline: WS2_TAGLINE.into(),
            ws2_copyright: WS2_COPYRIGHT.into(),
            ws_provider_logo: String::new(),
            ws_tagline: WS_TAGLINE.into(),
        }
    }
}

/// Where the web version keeps the settings (the browser's local storage).
#[cfg(target_arch = "wasm32")]
const WEB_KEY: &str = "weatherstar-plus-profile";

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn profile_path() -> PathBuf {
    if let Ok(p) = std::env::var("WS4000_PROFILE") {
        return PathBuf::from(p);
    }
    let base = std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
    base.join("WeatherStarPlus").join("profile.json")
}

/// Where settings were kept before the project was renamed WeatherSTAR Plus.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn old_profile_path() -> Option<PathBuf> {
    if std::env::var("WS4000_PROFILE").is_ok() {
        return None;
    }
    std::env::var("APPDATA").ok().map(|a| PathBuf::from(a).join("WS4000Rebuild").join("profile.json"))
}

impl Profile {
    /// The saved settings; the first time, the ones saved under the old name are carried over.
    pub fn load() -> Option<Profile> {
        #[cfg(target_arch = "wasm32")]
        return crate::web::load_setting(WEB_KEY).and_then(|t| serde_json::from_str(&t).ok());
        #[cfg(not(target_arch = "wasm32"))]
        Self::load_from(&profile_path()).or_else(|| old_profile_path().and_then(|p| Self::load_from(&p)))
    }

    pub fn load_from(path: &std::path::Path) -> Option<Profile> {
        let text = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn save(&self) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        return crate::web::save_setting(WEB_KEY, &serde_json::to_string(self).map_err(|e| e.to_string())?);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = profile_path();
            std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
            std::fs::write(&path, text).map_err(|e| e.to_string())
        }
    }

    pub fn is_3000(&self) -> bool {
        self.personality == "3000"
    }

    pub fn is_xl(&self) -> bool {
        self.personality == "xl"
    }

    pub fn is_weatherscan2(&self) -> bool {
        self.personality == "weatherscan2"
    }

    /// Weatherscan v1 (2003-2005, full screen) shares v2's slides, packages and settings.
    pub fn is_weatherscan1(&self) -> bool {
        self.personality == "weatherscan1"
    }

    pub fn is_weatherscan(&self) -> bool {
        self.personality == "weatherscan"
    }

    /// The personality and its flavor or version, for the window title while it plays
    /// ("WeatherSTAR XL v2, flavor M").
    pub fn title_detail(&self) -> String {
        match self.personality.as_str() {
            "3000" => "WeatherSTAR 3000+".into(),
            "xl" => format!("WeatherSTAR XL {}, flavor {}", self.xl_package, self.xl_flavor),
            "intellistar" => format!("IntelliSTAR {}, flavor {}", self.is_version, crate::simis::flavor_letter(&self.is_flavor)),
            "weatherscan" => "Weatherscan Local".into(),
            "weatherscan1" => "Weatherscan v1".into(),
            "weatherscan2" => format!("Weatherscan v2 {}", self.ws2_version),
            _ => format!("WeatherSTAR 4000+, flavor {}", self.flavor),
        }
    }

    /// Whether the chosen personality plays an airport package (only the Weatherscans have one).
    pub fn wants_airports(&self) -> bool {
        ((self.is_weatherscan2() || self.is_weatherscan1()) && self.ws2_airport) || (self.is_weatherscan() && self.ws_airport)
    }

    pub fn is_intellistar(&self) -> bool {
        self.personality == "intellistar"
    }

    pub fn star3000_dir(&self) -> PathBuf {
        if self.star3000_fonts.trim().is_empty() {
            profile_path().parent().map(|p| p.join("fonts")).unwrap_or_else(|| PathBuf::from("fonts"))
        } else {
            PathBuf::from(self.star3000_fonts.trim())
        }
    }

    pub fn ldl_name(&self) -> String {
        if !self.ldl_name.trim().is_empty() {
            self.ldl_name.clone()
        } else {
            self.home.as_ref().map(|h| h.name.clone()).unwrap_or_default()
        }
    }
}
