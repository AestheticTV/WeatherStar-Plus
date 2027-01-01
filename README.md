# WeatherSTAR Plus

[![maintained by Neo-Desktop](https://raw.githubusercontent.com/Neo-Desktop/Neo-Desktop/main/brand/neo-desktop-tag.svg)](https://github.com/Neo-Desktop)

An updated version of the WS4000+ Simulator that works with today's weather feeds: the National
Weather Service (api.weather.gov), the NWS radar mosaic, GOES satellite pictures (NASA GIBS and
NOAA nowCOAST) and FAA airport delays. Written in Rust with egui; runs as a Windows desktop
program, in a web browser (WebAssembly), or as a small service that hosts the web version.

Personalities: WeatherSTAR 4000+, WeatherSTAR 3000+, WeatherSTAR XL (v1/v2/v3), IntelliSTAR
(2007-2010), Weatherscan Local, Weatherscan v1 and Weatherscan v2 (2005/2007/2010 looks).

## What's in this repository

| Path | What |
|---|---|
| `src/` | the program (`wsplus`) and `src/bin/extract.rs` (resource extractor) |
| `assets/pack-src/` | the other personalities' artwork, icons, fonts and voice clips, each folder with its project's licence in `assets/pack-src/licenses/` (stored with Git LFS) |
| `assets/font-originals/` | the original WOFF fonts the TTFs were converted from (Git LFS) |
| `assets/icon/` | the WeatherSTAR Plus icon |
| `web/` | the web page and `build-web.ps1`, which builds the web version into `web/dist` |
| `start-service.cmd`, `stop-service.cmd` | start and stop service mode |
| `MECHANICS.md`, `mechanics.json` | how each personality's layout and timing were sourced or estimated |

Not included: the WeatherSTAR 4000 resources (fonts, maps, narration) from the original WS4000
Simulator's `Data.000`. They belong to that simulator, so each person builds them from their own
copy (below).

## Getting it

Install [Git LFS](https://git-lfs.com) **before** cloning, or the pictures arrive as small
pointer files:

```
git lfs install
git clone https://github.com/AestheticTV/WeatherStar-Plus.git
```

(A copy downloaded as a ZIP from GitHub also has only pointer files for the LFS assets; the
program still builds, but the XL, IntelliSTAR and Weatherscan looks need the real files.)

## Building

Needs [Rust](https://rustup.rs) (stable).

```
cargo build --release
```

The program is `target/release/wsplus.exe`.

### Resources (datapacks)

Point it at the original simulator's `Data.000` once to build the datapacks, one zip per
personality plus `datapacks.json`:

```
target/release/wsplus.exe --make-datapacks target/release/datapacks "C:\path\to\WS4000v4\Data.000"
target/release/wsplus.exe --verify-datapacks target/release/datapacks
```

The program finds a `datapacks` folder next to itself. (`File > Locate Data.000` also works
without building packs.)

### Web version

```
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130
powershell -ExecutionPolicy Bypass -File web/build-web.ps1 -Datapacks target/release/datapacks
```

This writes `web/dist`. Open it with `File > Open web version in browser`, or host it with
service mode:

```
target/release/wsplus.exe --service 8080
```

Service mode opens no window, serves `web/dist` to the network and relays the web version's
weather requests (including the FAA's, which browsers can't read directly). Its log is
`%APPDATA%\WeatherStarPlus\service.log`. A link such as
`http://localhost:8080/?name=Pittsburgh&state=PA&lat=40.44&lon=-80.0&personality=weatherscan2&simulate`
opens straight on a place and look.

## Git LFS and GitHub limits

`assets/pack-src` and `assets/font-originals` are about 0.8 GB in Git LFS. GitHub accounts come
with a limited LFS allowance for storage and for monthly downloads, and every clone downloads
the whole set, so check the allowance under your account's Billing settings. If downloads become
a problem, attach the built third-party datapacks (`weatherstar-plus-xl.zip`, `-intellistar`,
`-weatherscan`, `-weatherscan1`, `-weatherscan2`, `-3000`) to a GitHub Release instead: release
files can be up to 2 GB each and don't count against LFS. Never attach
`weatherstar-plus-core.zip` or `ws4000-assets.zip`: they hold the original simulator's resources.

## Credits

- Original simulator framework: WS4000+ © Bill Goodwill
- WeatherSTAR 3000+ layout and timing: netbymatt/ws3kp (MIT); WeatherSTAR 4000 timing: netbymatt/ws4kp
- WeatherSTAR XL: MistWeatherMedia/weatherstar-xl (GPL-3.0)
- IntelliSTAR 1: MistWeatherMedia/intellistar-1 (GPL-3.0)
- Weatherscan Local, v1 and v2: MistWeatherMedia/weatherscan-local, weatherscan-v1, weatherscan-v2 (GPL-3.0)
- Weather data: National Weather Service, NOAA, NASA GIBS, FAA

The artwork in `assets/pack-src` comes from those projects under their licences (see
`assets/pack-src/licenses`); The Weather Channel names and logos belong to their owners.
