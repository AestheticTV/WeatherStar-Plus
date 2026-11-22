# WeatherSTAR Plus (rebuild of WS4000 Simulator v4.2) — mechanics sheet

Addresses are in `WS4000v4.exe` (x86-64, image base 0x140000000). "Estimated"
means the value was looked for in the code and not found; the number used is a
best guess from the pictures.

## Resource pack (Data.000)

Read by `0x14008a4f0` (index loader) and `0x14008e960` (`DataManager::GetData`).

| Item | Value | Source |
|---|---|---|
| Index start | file offset `0x54efe2f` | `0x14008a4f0` (`FUN_140092d40(stream, 0x54efe2f, 0)`) |
| Resource count | 663 (`0x297`) names, kept in the program, in index order | `0x14008a4f0` |
| Index entry | u64 chunk count, 16-byte IV, 1-byte pad count (25 bytes = `0x19`) | `0x14008a4f0` |
| Chunk record | u64 file offset, u64 length, u64 destination offset | `0x14008a4f0` |
| Chunk data | at `offset + 0x20` (32-byte file header) | `0x14008e960` |
| Cipher | AES-256-CBC (Crypto++ `Rijndael::Dec` + `CBC_Decryption`), chunks decrypted in list order with one running CBC state | `0x14008e960` |
| Plain size | sum of chunk lengths minus the pad count | `0x14008e960` |
| Key | 8 words: `k[i] = mix(0x2962 + 0x4e86 + i)` for i = 0,4,…,28, little-endian | `0x14010de80` |
| `mix(x)` | `x ^= x << 13; ((x*x*0x3d73 + 0xc0ae5)*x + 0xd208dd0d) & 0x7fffffff` (32-bit wrap) | `0x14011a180` |
| Aliases | `RegionalIcons/9209/SnowToRain`→`RainSnow`, `ExtendedIcons/9209/WindySunny`→`Windy`, `WindySnow`→`Snow` | `0x14008a4f0` |

Contents: 446 PNG pictures, 202 FLAC narration clips, 1 WAV (`Audio/warn`), 14 data files
(fonts metrics, city/station/zone databases, tz data).

## Fonts

`fonts/<name>` is a white glyph sheet; `fonts/<name>-bin` holds 16-byte records:
u16 char, u16 advance, u16 x, u16 y, u16 w, u16 h, i16 x-offset, i16 y-offset
(read from the files; layout confirmed against `star4000p` 104 glyphs).
Outline and drop shadow: the original builds `_Outline` / `_Shadow` textures at run time
(log: `SpriteFont::Init`); here a 1-px black outline plus a (2,2)/(3,3) black shadow — **estimated**.

## City database (DB/Cities)

1-byte tag, u64 count (40869), 4 bytes class info, then per city: length-prefixed (u64)
name, country, state, ZIP, then f32 longitude, f32 latitude. Read from the file; count
matches the log line "I have 40869 cities".

## Maps

Tiled atlases cut by `MapAtlas` (`0x140095410`): tile = ceil(width/cols) × ceil(height/rows),
index = row × cols + col. Grid sizes found by stitching the tiles.

| Map | Tiles | Projection | Source |
|---|---|---|---|
| Radar (`Radar/RadarMapBG_n`, overlay `RadarMapOverlay_n`) | 11 × 9 of 676 × 494 | x = 14751 + 115.56·lon, y = 7669.5 − 148.3·lat (flat lat/lon, ±7 px) | fitted to airport marks LWT, BIL, MLS, GDV, PHX, TUS, YUM, ACY, MVY on the overlay tiles |
| Regional (`Regional/map n`) | 6 × 5 of 800 × 600 | x = 57.35·(lon + 137.55), y = 3846.4 − 3164.6·ln tan(45° + lat/2) (Mercator) | fitted to state lines 49°N, 45.94°N, 45°N, 42°N, 37°N and 117.04°W, 111.05°W, 104.05°W |

Both views are 640 × 480 map pixels centred on the home city (clamped to the map).

## Radar colours

Eight precipitation colours sampled from `Layers/RadarBannerCurrent`:
`#31d216 #1c8a12 #145a0f #0a280a #c4b346 #be4813 #ab0e0e #731f04` (light → heavy).
NWS reflectivity is binned to them as <20, 20, 25, 30, 35, 40, 45, ≥50 dBZ — **estimated**.
Lightest echo shown: 5.0–15.0 dBZ in 0.5 steps (option list in the program's strings).

## Flavors and narration

Flavor names, page codes and narration clips come from the clip table in the program's
strings (`Early 90 A The Current Conditions` → `_90E_A_CC`, …). Code = era, flavor letters,
page: CC current conditions, LU local update, OL latest observations, RO regional
observations, CR current radar, LR local radar, RF regional forecast, LF local (36-hour)
forecast, EF extended forecast, AL almanac, TF travel forecast. Dated variants (J8, K8, M12…)
use their base flavor's pages with their own clips.
Page order inside a flavor follows ws4kp's display order (netbymatt/ws4kp, MIT,
`registerDisplay` ids): hazards, CC, LU, OL, TF, RO, RF, LF, EF, AL, CR, LR.

## Timing (from netbymatt/ws4kp)

| Item | Value | Source |
|---|---|---|
| Ordinary page | 9 s (adjustable 4–20 s) | `weatherdisplay.mjs` baseDelay 9000 |
| Local forecast page | 1.5 s per text line, at least 5 s | `localforecast.mjs` SECONDS_PER_LINE, MIN_SCREEN_SECONDS |
| Extended forecast | 2 pages of 3 days | `extendedforecast.mjs` totalScreens 2 |
| Radar loop | 6 frames, 0.35 s steps: newest 4 steps, then three passes each ending on the newest (4, 4, 12 steps) = 13.65 s | `filmstrip-weather-display.mjs` buildDelay, `radar.mjs` imageMax 6, startOnLastFrame |
| Travel list | scrolls 50 px/s after 3 s, holds 3 s; 5 s when it all fits | `utils/scroll-timing.mjs`, `travelforecast.mjs` staticDisplay 5.0 |
| Lower display line | 4 s per message | `currentweatherscroll.mjs` DEFAULT_UPDATE |
| Crawl | 100 px/s after a 1 s pause | `currentweatherscroll.mjs` SCROLL_SPEED, startDelayTime |
| Bulletin page | 2 × page — **estimated** | |
| Icon frame | 0.18 s — **estimated** (ws4kp uses animated GIFs with their own timing) | |

## Resource datapack

`assets/ws4000-assets.zip` is the one datapack for every personality (834 files): all 663 resources
of Data.000 decrypted, each under its own name plus the extension of its real format; `3000/fonts/`
(Star3000 fonts); `xl/v2/`, `xl/icons/`, `xl/moon/`, `xl/fonts/` (WeatherSTAR XL backgrounds,
animated icons, moon pictures and fonts); `licenses/`; and a README. The app reads everything from
it, falling back to Data.000 and `assets/pack-src/` (the datapack's source for the extra folders).
`ws4000 --make-bundle <out.zip> [Data.000]` or File → Save all resources as a .zip rebuilds it.
Fonts: a folder the person picks wins, then the datapack; the Star3000 fonts are also built into
the program, and the XL faces fall back to Windows' Arial.

## Data feeds (replacing tgftp.nws.noaa.gov text files, mesonet and the taiganet proxy)

| Original | Rebuild |
|---|---|
| `https://tgftp.nws.noaa.gov/data/forecasts/zone/…` (`0x140010c90`) | `api.weather.gov/points/{lat},{lon}` → `forecast` periods |
| `…/forecasts/nowcast/` (`0x140010560`) | latest observation and alerts |
| `https://www.taiganet.com/v4data.php` (obs, radar, regional) | `api.weather.gov/stations/{id}/observations`, NWS GeoServer `conus_bref_qcd` WMS (EPSG:4326 bbox of the radar view) |
| `mesonet.agron.iastate.edu/cgi-bin/request/daily.py` (almanac) | sunrise/sunset and moon phases computed locally |

Units: °C→°F, km/h→mph (×0.621371), Pa→inHg (÷3386.389), m→mi (÷1609.344), m→ft (×3.28084).
Ceiling = lowest BKN/OVC/VV layer. Pressure trend: change against an observation ≥ 150 min
older, > 0.02 inHg = R, < −0.02 = F, else S — **estimated**.
Refresh every 10 min (5–60); regional and travel cities every 30 min.

## WeatherSTAR 3000+ personality (after netbymatt/ws3kp, MIT)

Chosen in Simulation Customization. Values read from the ws3kp sources
(`server/styles/scss/*`, `server/scripts/modules/*`, `server/images/backgrounds/1.png`):

| Item | Value | Source |
|---|---|---|
| Background | `#33047b`, white 2-px divider at y = 401 | `backgrounds/1.png` |
| Text | white, 24 pt (32 px), shadow 3 px + 1.5 px black outline | `_utils.scss` `text-shadow` |
| Margins / rows | 35 px left and right, 40-px rows | `_margins.scss`, page styles |
| Screens | (hazards) current conditions, latest observations, regional forecast, local forecast pages, extended forecast ×2, almanac | `navigation` ids 1–6 |
| Page time | 9 s; local forecast pages 5 s | `weatherdisplay.mjs` baseDelay 9000, `localforecast.mjs` 5000 |
| Bottom line | 4 s per conditions line, crawl at 75 px/s with 1 s holds | `currentweatherscroll.mjs` |
| Latest obs columns | location 0, °F 280, weather 330, wind 480 px | `_latest-observations.scss` |
| Regional columns | city 0, weather 280, low right −70, hi right 0 | `_regional-forecast.scss` |
| Hazards | background rgb(112,35,35), text 80 px in from each side, 110 px down | `_hazards.scss` |
| Condition shortening | ws3kp `shortenCurrentConditions` / `shortenExtendedForecastText` rules | `utils/string.mjs`, `extendedforecast.mjs` |

Fonts: the Star3000 TrueType fonts (TWCClassics, as published in the ws3kp repo) are bundled
and built into the program; a folder of other copies can be chosen instead. Vertical text
placement inside a row — **estimated**.

## WeatherSTAR XL personality (after MistWeatherMedia/weatherstar-xl, GPL-3.0)

Chosen in Simulation Customization. Values read from the weatherstar-xl sources
(`webroot/js/config.js`, `slides.js`, `settings.js`, `ldl.js`, `wxstarxl43v2.css`). Its v2
backgrounds, icons and moon pictures ship in `assets/xl` with its GPL-3.0 licence; the code
here is our own. Animated backgrounds are shown as their final frame; icons animate.

| Item | Value | Source |
|---|---|---|
| Panel | 720 x 480 (4:3, shown at 640 x 480) | `wxstarxl43v2.css` |
| Slide time | 10 s; nearby cities up to 2 slides of 4; 36-hour forecast 3 slides | `config.js` slideDelay, `slides.js` |
| Radar | 20 s (10 s in flavor D); lower line hidden | `slides.js` dopplerRadar |
| Flavor D (1 min) | conditions, bulletin, 36-hour ×3, week ahead, radar | `settings.js` setFlavor |
| Flavor K (90 s) | conditions, nearby cities, bulletin, radar, 36-hour ×3, week ahead | `settings.js` |
| Flavor M (2 min) | conditions, nearby cities, bulletin, radar, almanac, daypart, 36-hour ×3, week ahead | `settings.js` |
| Lower line | 8 s per reading pair (7.15 s in D): conditions, temp/feels like, wind/gusts, humidity/dew point, pressure, visibility/ceiling | `ldl.js` ldlDelay |
| Crawl | 170 px/s on the 1440-wide frame (75.6 px/s here) | `ldl.js` marquee speed |
| Colours | gold #debd69 names, grey #d4d4d4 values, date #e8e9e9, weekend #001cad on white, temp bars #cfd2dd | `wxstarxl43v2.css` |
| Positions | city 81,105; labels 81,149 every 28.4; values 289; temp/cond centred at 567; nearby rows from 161 every 60; week columns from 56 every 88; almanac days at 330/486, moons at 107 + 0/146/290/435 | `wxstarxl43v2.css` |

Estimated: icon table from NWS condition codes (the XL keys icons by another service's codes),
daypart times (tomorrow 7 am, 1 pm, 6 pm, midnight from the NWS hourly forecast), temperature
bar heights, date/time placement. Fonts: the XL project's own (Akzidenz Grotesk, Helvetica Neue)
from the datapack's xl/fonts, at the person's request.
Radar uses the 4000's radar map under the XL banner (the XL project draws a Mapbox map).

## IntelliSTAR personality (after MistWeatherMedia/intellistar-1, GPL-3.0)

Chosen in Simulation Customization (flavor 60, 90 or 120 seconds). Values read from the
intellistar-1 sources (`webroot/js/extras.js` slideFlavors, `config.js`, `ldl.js`,
`css/intellistar-32-2009.css`). Its pictures, animated WebP icons, local-forecast animations and
fonts are in the datapack's `intellistar/` folder with its GPL-3.0 licence (its WOFF fonts were
converted to TTF; its music and voice clips are not included). The code here is our own.

| Item | Value | Source |
|---|---|---|
| Frame | 1620 x 1080, shown at 640 x 480 | `intellistar-32-2009.css` |
| Flavors | 60/90/120 s, each with variants for warnings (bulletin) and rain (> 15 % chance); the first of each kind is used; slides 6-12 s | `extras.js` slideFlavors, `weather.js` precipChance > 15 |
| Box | at 7 % / 16 % of the frame, 1397 x 682 | `intellistar-32-2009.css` |
| Header | 72 px at (144, 78) | same |
| Lower line | blue bar 135 px high, time and temperature tabs; one reading per 3.667 s; crawl 185 px/s | `ldl.js`, css |
| Text colour | #171717 in boxes; map temperatures #d4d400; weekend names rgb(253,233,119) | css |

Left out or estimated: Air Quality (no NWS air-quality forecast) is dropped from the flavors;
Outdoor Activity uses the next 3 pm from the NWS hourly forecast; maps and radar use the 4000's
map tiles (the original draws Mapbox/MapLibre maps); moon pictures come from the XL set; the
network logo sits right of the temperature tab; daypart bar heights; week-ahead row heights.

## Other looks

| Look | What changes | Source |
|---|---|---|
| WeatherSTAR XL v1 | its own current-conditions, almanac and background art; other pages use v2's | weatherstar-xl `wxstarxl43v1.css` (same layout as v2) |
| WeatherSTAR XL v3 | all backgrounds from images/v3 | `wxstarxl43v3.css` (same layout as v2) |
| XL daypart page | the "tomorrow" background (dpf_tomorrow) | `slides.js` dpf_<dayName> |
| IntelliSTAR 2007 | box text #304976; black lower bar; 2007 icons | intellistar-1 `settings.js` versionsChanger, `intellistar-32-2007.css` |
| IntelliSTAR 2008 | box text #171717; black lower bar; 2007 icons | `intellistar-32-2008.css` |
| IntelliSTAR 2009 | blue lower bar; 2007 icons | `intellistar-32-2009.css` |
| IntelliSTAR 2010 | 2009 look with the 2010 icons | `settings.js` (2010 uses the 2009 stylesheet) |
| Black lower bar | LDL.png across the bottom 278 px; "Currently:" #79BAF2 over the city; one reading per 6 s with an upper-case label; corner tab alternates time/temperature every 8 s | `ldl.js` blackLDL/timeTab, `intellistar-32-2008.css` |

## Weatherscan Local personality (after MistWeatherMedia/weatherscan-local, GPL-3.0)

Chosen in Simulation Customization. Values read from the weatherscan-local sources
(`webroot/js/config.js`, `slides.js`, `crawl.js`, `weatherscan.css`). Its slide backdrops
("skeletons", with titles and labels drawn in), icons (weather.com codes 0-47, with Spanish
copies), moon pictures, fonts (Berthold Akzidenz Grotesk BE, Helvetica Neue, Univers) and its two
narration clips are in the datapack's `weatherscan/` folder with its GPL-3.0 licence. Its 15
music tracks are not included (commercial recordings; the playlist can play them).

| Item | Value | Source |
|---|---|---|
| Frame | 1620 x 1080, shown at 640 x 480 | `weatherscan.css` |
| Slide time | 10 s; Doppler and regional radar 20 s; local forecast 3 x 10 s | `slides.js` slideLength |
| Lineup | intro + provider (first round only), then each package after its "Up Next" slide | `config.js` packages |
| Forecast package | (bulletin), Doppler, current conditions, nearby cities x2, Doppler, local forecast x3, extended, almanac, regional radar, Doppler | `config.js` forecastPackage |
| Extra Local / Mini Core / Spanish | as in `config.js` (extra local uses the first regional city) | same |
| Text | #e8e8e8; gold #ddc879 for names, highs and dates | `weatherscan.css` |
| Ad crawl | box #06152a at (574, 892) 1053 x 200; 120 px/s after 1 s; every 48 s | `crawl.js`, `config.js` crawlInterval |
| Narration | "Your current conditions", "Your local forecast" | `audio.js` |

Left out: the golf, health (UV index) and airport packages and the regional satellite slide
(the NWS feeds have no such data); regional radar uses the local radar view. Estimated: the
current temperature in the bottom-left box, Spanish wording of NWS conditions.

## Satellite (10-hour loops)

| Loop | Source | Colour | Reach |
|---|---|---|---|
| Clouds | NASA GIBS WMS `GOES-East_ABI_Band13_Clean_Infrared` (EPSG:3857, 10-min archive) | white, from grey 160 (clear) to 230 (opaque) — **estimated** | full 10 hours |
| Water Vapor | NOAA nowCOAST `goes_water_vapor_imagery` | green → yellow → red with moisture, grey 115 → 185, alpha 90 → 220 — **estimated** | ~7 hours (all nowCOAST keeps) |
| Snow & Ice | NOAA nowCOAST `goes_snow_ice_imagery` (band 5, 1.61 µm) | purple #9b4de0, grey 70 → 200 — **estimated** | ~7 hours; daylight only (the channel is reflected sunlight) |

Both services are free with no key. Each loop is 11 pictures one hour apart, the newest ~30 min old
(archives lag), requested in Web Mercator so they line up with the regional map. Pictures are cached
between refreshes; times a service doesn't have (it answers with a see-through picture) are dropped.
Playback: 0.6 s per picture and 2.4 s on the newest — **estimated**. Each chosen loop gets its own
Weatherscan "Regional Satellite" slide (20 s each) with the loop name, its span and the picture time.
Settings → Radar: "Show satellite pages" and the Clouds / Water vapor / Snow & ice checkboxes.

## Radar in every personality

4000, XL, IntelliSTAR and Weatherscan already drew the NWS radar mosaic. The 3000+ (ws3kp has no
radar) now has a "Local Radar" page after the regional forecast: the 4000 map and echo loop under a
3000-style purple title band, 15 s — **estimated**.

## Weatherscan v2 personality (after MistWeatherMedia/weatherscan-v2, GPL-3.0)

Chosen in Simulation Customization. Values read from the weatherscan-v2 sources
(`main/js/config.js`, `slides.js`, `loops.js`, `crawl.js`, `weatherscan.css`). Its backgrounds (incl.
city intro photos), panels, 2005/2007/2010 icon sets, moon pictures, map and road-sign art, fonts
(Frutiger, Interstate; WOFF converted to TTF) and voice clips are in the datapack's `weatherscan2/`
folder with its GPL-3.0 licence. Its 33 music tracks are not included.

| Item | Value | Source |
|---|---|---|
| Frame | 1620 x 1080, L-bar background `wxscan_default_bg_new` | `weatherscan.css` |
| Slide window | (536, 142), 973 x 516; slides laid out on a 1620 x 1080 sheet at 0.72 scale | `#slides`, `#slides-container` |
| Panels | at (162, 247) on the sheet, 1458 x 614, `middle_*` pictures | `.panel`, `.current-conditions` ... |
| Package strip | (536, 99), 1082 x 43; current package white, others rgb(179,179,179) | `#slides-scroller` |
| Forecast package | city intro 10 s, currently 12, nearby 16, radar 16, local forecast 3 x 14 (42), extended 14, almanac 10 | `config.js` forecastPackage |
| Your Forecast / Extra Local / Spanish / Travel / Radar | as `miniPackageOne`, `extraPackage`, `spanishPackage`, `travelPackage`, `radarPackage` | `config.js` |
| L-bar | city, "now", temperature, icon; one reading every 6 s; mini radar (0, 680) 505 x 223 | `loops.js`, css |
| Ticker / crawl | 202.5 px/s / ~189 px/s | `crawl.js` |
| Colours | labels #ffd40e, values #ebebeb, L-bar text rgb(20,20,20), daypart bars #cd431a → #f7f62d, wind #1e4498 | css |
| Looks (Flavors → Look) | 2005: `wxscan_old_bg` + `icons2005`; 2007: `wxscan_default_bg` (TWC logo; `wxscan_green_bg` on 22 April) + `icons2007`; 2010 (default): `wxscan_default_bg_new` + `icons2010` | `config.js` iconSet / backgroundImage, `extras.js` seticonConfiguration and the Earth Day check |

Weatherscan Local's source has a single look, so it has no Look choice. Icon names missing from
an older set fall back to the nearest one it has (e.g. mostly clear night → clear night, dust → haze).

Left out: traffic, golf, health, garden, ski, beach and international packages (no free feed
for them); the almanac shows forecast highs/lows instead of averages and records (not in the NWS
feeds). Estimated: Travel package rows (the original draws a map), ticker contents (nearby cities).

## Weatherscan v1 personality (after MistWeatherMedia/weatherscan-v1, GPL-3.0)

The 2003-2005 full-screen look. It shares v2's slides, packages, timings and settings (its
`config.js` packages and `slides.js` slide functions are the same as v2's); only the frame differs.
Its backgrounds, panels, icons (= v2's `icons2005`), moon pictures, fonts and voice clips are
byte-for-byte v2's, so its own pack (`weatherscan1/`) holds only what differs (pressure arrows,
`weatherReady.png`, its Interstate fonts) plus its licence, and needs the v2 pack.

| Item | Value | Source |
|---|---|---|
| Slides | full size on the 1620 x 1080 frame over `core_bg` (`travel_bg`, `airport_bg` by package) | `#slides`, `#slides-background`, `groupBackgrounds` |
| Title | yellow arrow 47 x 46 at (132, 168), title Frutiger Bold Cn 61 at (199, 159), place Frutiger Bold 45 right edge 1395 | `.titlearrow`, `.titletext`, `.headertext` |
| Upper line | Frutiger 45.5 #ffd40e at (201, 96), value bold; one reading every 4 s: currently at, condition, temperature, wind chill/heat index, forecast for, period condition, period high/low | `.udl`, `loops.js` udlLength 4000 |
| Up Next | Frutiger Bold 47 #ffd40e at (189, 937): "Up Next..." and the next package (city name, Espanol, Radar, Travel Forecast, Airport Conditions) | `.upnext-ticker`, `upNextTickTtls` |
| Ad crawl | Frutiger Bold 52 at (178, 933), 696 px window, 189 px/s; 8 s of Up Next then about 52 s of crawl each minute (estimated from `extras.js` crawlLength 52000) | `#crawl-main`, `crawl.js` |
| Clock | "Nov 19 3:32:07am", Frutiger Bold 43, right edge 1273, bottom 927 | `#date-time`, `data.js` |
| Logos | `wxScanLogo` 369 x 41 at (904, 939); `twcLogo` 120.5 x 87 at (1333.5, 892) | `#weatherscan-logo`, `#twc-logo` |
| Radar | the map over the whole frame under `map_banner_bg`; legend 225 x 24 at (1103, 202), "Light"/"Heavy" Frutiger Bold 36 | `.radar-overlay`, `.radar-legend-*` |
| City intro | photo, `arc_sideyellow`, black band 212 high, wordmark 697 x 75 sliding from right 288 to 510 in 2 s, TWC logo and city name (bold 83 at 405, 637) from 2 s, tagline until 6.5 s, copyright line from 7 s | `.city-intro`, `slides.js` cityIntro |

## Airport package (Weatherscan v1, v2 and Local)

| Item | Value | Source |
|---|---|---|
| Delays | FAA NAS Status `nasstatus.faa.gov/api/airport-events`: ground stop (minutes until it ends) and ground/departure delays → departures, arrival delay → arrivals, closure → "Closed"; nothing listed or no answer → "No Delay" | `data.js` grabAirportDelays |
| Weather | each airport's own NWS station (its ICAO code), latest observation | replaces weather.com observations by IATA code |
| Local airports | the two nearest of 72 airline airports within 250 miles | replaces weather.com location/near?product=airport |
| National (v1/v2) | LGA ORD LAX ATL DFW DEN BOS SLC MIA PHX MSP IAD SFO PHL SEA STL, four a page | `config` airport.national |
| National (Local) | LAX DEN DFW ORD ATL JFK SFO SEA, two pages | `data.js` nationalAirports |
| v1/v2 timing | intro 4 s, local airports 20 s shared, national 36 s over up to 4 pages | `slides.js` manageDurations |
| Local timing | up next, 10 s per local airport, two national pages of 10 s | `slides.js`, slideLength 10000 |
| v1/v2 layout | name bold 43 at (135, 1) on the panel; Arrivals/Departures bold 55 #ffd40e; DELAY/REASON bold 39 at 129; values bold 48 at 410; medium icon 242 x 218 at (977, 35); temperature bold 123 | `.airport-conditions`, `.national-airports` |

The FAA's firewall refuses the program's built-in TLS library (403 for any headers), so this one
request uses the system's TLS (SChannel on Windows).

## Weatherscan branding

Flavors → Provider name, Tagline (and Copyright line for v1) and Provider logo. Taglines fill in
`{provider}` and `{year}`; Reset puts the original wording back ("Weatherscan is only available on
{provider}", "© {year} The Weather Channel, Inc. All Rights Reserved", "Your Source for Weatherscan
Local"). Logos come from the packs' `tvproviders` folders (none by default): v2 bottom-left at
bottom 79, right 1116, 69 high x1.4; v1 top right at bottom 934, right 157, 54 high x1.4 (the
upper line makes room); Local's are whole-frame overlays shown on the provider slide and in the
corner box for 6 s of every 30 (estimated; the source moves it per slide).

## Datapacks (one per personality)

`wsplus --make-datapacks [folder] [Data.000]` (or File → Build datapacks into a folder)
writes seven zips and `datapacks.json` (each pack's files, bytes, SHA-256 and what it needs);
`--verify-datapacks [folder]` checks sizes, hashes, that each opens, and a sample of 20 resource
names across all personalities. Both write `datapacks-report.txt`. The default folder is
`datapacks` next to the program, so the debug build uses `target/debug/datapacks`.

| Pack | Holds |
|---|---|
| weatherstar-plus-core.zip | the 663 Data.000 resources (4000) |
| weatherstar-plus-3000.zip | 3000/ Star3000 fonts + their licence |
| weatherstar-plus-xl.zip | xl/ backgrounds v1-v3, icons, moons, fonts + licence |
| weatherstar-plus-intellistar.zip | intellistar/ + licence (borrows xl/moon) |
| weatherstar-plus-weatherscan.zip | weatherscan/ + licence |
| weatherstar-plus-weatherscan2.zip | weatherscan2/ + licence |
| weatherstar-plus-weatherscan1.zip | weatherscan1/ (the few files that differ from v2) + licence; needs the v2 pack |

The app looks for a datapacks folder first (next to the program, then app/assets/datapacks) and
opens every zip in it at once (the core pack first, so its names win), then falls back to the single
combined `ws4000-assets.zip`, then the original's Data.000.

## Name

The project is now **WeatherSTAR Plus** (program `wsplus.exe`, window title "WeatherSTAR
Plus", settings in %APPDATA%\WeatherStarPlus; settings saved under the old name are carried over).

## Web version

The same program compiled to WebAssembly (`web/build-web.ps1` writes `web/dist`: `index.html`,
`wsplus.js`, `wsplus_bg.wasm` about 6 MB, and `datapacks/` hard-linked to the built datapacks).
Open it with File > Open web version in browser (serves `web/dist` on this computer only and
opens the browser) or `wsplus --serve-web [folder] [port]`; any static web server works too.

| Item | Web version |
|---|---|
| Weather | through the host's relay when it's WeatherSTAR Plus (`/api/fetch?url=`); from any other web server the browser asks api.weather.gov, the NWS radar, NASA GIBS and nowCOAST itself (they allow web pages) |
| Airport delays | through the relay only: the FAA allows no web page (CORS), so on another web server they read "No Delay" |
| Resources | the core pack and the chosen personality's packs are downloaded once per visit (IntelliSTAR also takes XL's; Weatherscan v1 also takes v2's) |
| Settings | kept in the browser's local storage |
| Sound | narration plays through the browser after the page has been clicked once; the music playlist (files on the computer) and file dialogs are desktop only |
| Links | `?name=Pittsburgh&state=PA&lat=40.44&lon=-80.0&personality=weatherscan2&simulate` opens on a place and look for that visit |

### Service mode

`wsplus --service [port] [folder]` (or double-click `start-service.cmd`; `stop-service.cmd` stops
it) runs with no window, hosts `web/dist` on every network address (port 8080, or the next free
one) and logs to `%APPDATA%\WeatherStarPlus\service.log`. File > Open web version in browser and
`--serve-web` do the same for this computer only.

| Address | Answer |
|---|---|
| `/...` | the web version's files (only files under the folder) |
| `/api/fetch?url=<address>` | the address fetched by the service: only api.weather.gov, opengeo.ncep.noaa.gov, gibs.earthdata.nasa.gov, nowcoast.noaa.gov and nasstatus.faa.gov (anything else: 403); its status and body passed on; good answers reused for 60 s, so many viewers make one request; sent with the program's User-Agent and the system's TLS (which the FAA accepts) |
| `/api/airport-events` | the FAA airport events, reused for 120 s |

The web version finds out on its first request whether its host relays (a plain server answers
404) and then sends every weather request the same way.
