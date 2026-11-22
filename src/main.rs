#![windows_subsystem = "windows"]

mod airports;
mod assets;
mod astro;
#[cfg_attr(target_arch = "wasm32", path = "audio_web.rs")]
mod audio;
mod cities;
mod config;
mod datafile;
mod datapacks;
mod flavors;
mod font;
mod maps;
mod nws;
mod sim;
mod sim3k;
mod simxl;
mod simis;
mod simws;
mod simws2;
mod ui;
#[cfg(not(target_arch = "wasm32"))]
mod serve;
#[cfg(target_arch = "wasm32")]
#[path = "rfd_web.rs"]
mod rfd;
#[cfg(target_arch = "wasm32")]
mod web;

use assets::Assets;
use audio::Audio;
use cities::City;
use config::Profile;
use eframe::egui;
use egui::{Color32, Vec2};
use nws::Fetcher;
use sim::Sim;
use std::path::PathBuf;
use ui::{Action, UiState};

const TITLE: &str = "WeatherSTAR Plus";

/// The window icon: the WeatherSTAR Plus icon (assets/icon), also built into the program file.
#[cfg(not(target_arch = "wasm32"))]
fn window_icon() -> Option<egui::IconData> {
    // The same icon that is built into wsplus.exe (no datapack needed).
    let img = image::load_from_memory(include_bytes!("../assets/icon/wsplus-256.png")).ok()?.to_rgba8();
    Some(egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() })
}

/// Command-line options: `--simulate` starts the forecast at once, `--page n`
/// opens on page n, `--frames n` waits n frames before `--screenshot`.
struct TestOptions {
    simulate: bool,
    page: usize,
    frames: u32,
    hold: bool,
}

struct App {
    profile: Profile,
    assets: Assets,
    db: Option<Vec<City>>,
    fetcher: Fetcher,
    audio: Audio,
    sim: Option<Sim>,
    simulating: bool,
    /// The window title last sent; it names the personality while the simulation plays.
    shown_title: String,
    ui: UiState,
    screenshot: Option<PathBuf>,
    frames: u32,
    shot_frames: u32,
    shot_sent: bool,
    applied_scale: f32,
    /// Star3000 fonts: the override folder last applied (None = the bundled fonts), and whether they loaded.
    star3000_dir: Option<(Option<PathBuf>, Option<PathBuf>)>,
    star3000_ready: bool,
    /// Web version: how many datapack downloads had finished when the resources were last opened.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    packs_seen: u64,
    /// The port the web version is served on, once File → Open web version started it.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    web_port: Option<u16>,
}

impl App {
    fn new(cc: &eframe::CreationContext, screenshot: Option<PathBuf>, opts: TestOptions) -> App {
        ui::style(&cc.egui_ctx);
        let loaded = Profile::load();
        let first_run = loaded.as_ref().map(|p| p.home.is_none()).unwrap_or(true);
        #[allow(unused_mut)]
        let mut profile = loaded.unwrap_or_default();
        #[allow(unused_mut)]
        let mut opts = opts;
        #[cfg(target_arch = "wasm32")]
        let first_run = web_link_options(&mut profile, &mut opts) && first_run;
        let assets = Assets::new(profile.data_file.as_deref().map(std::path::Path::new));
        let fetcher = Fetcher::start(cc.egui_ctx.clone());
        if profile.home.is_some() {
            fetcher.refresh(&profile);
        }
        let mut app = App {
            audio: Audio::new(screenshot.is_none()),
            applied_scale: profile.scale,
            profile,
            assets,
            db: None,
            fetcher,
            sim: None,
            simulating: false,
            shown_title: TITLE.to_string(),
            ui: UiState::new(first_run),
            screenshot,
            frames: 0,
            shot_frames: 120,
            shot_sent: false,
            star3000_dir: None,
            star3000_ready: false,
            packs_seen: 0,
            web_port: None,
        };
        app.check_star3000(&cc.egui_ctx);
        app.shot_frames = opts.frames;
        if opts.simulate && app.profile.home.is_some() {
            app.start_sim(&cc.egui_ctx);
            if let Some(s) = &mut app.sim {
                s.start_page = opts.page;
                s.hold = opts.hold;
            }
        }
        app
    }

    /// Web version: downloads the core pack and the chosen personality's, and reopens the
    /// resources (and fonts) whenever one arrives.
    #[cfg(target_arch = "wasm32")]
    fn web_packs(&mut self, ctx: &egui::Context) {
        web::want_pack("weatherstar-plus-core.zip", ctx);
        for p in packs_for(&self.profile.personality) {
            web::want_pack(p, ctx);
        }
        if web::arrived() != self.packs_seen {
            self.packs_seen = web::arrived();
            if self.assets.open(std::path::Path::new("datapacks")).is_ok() {
                self.star3000_dir = None;
                self.db = None;
            }
        }
    }

    fn save(&mut self) {
        if let Err(e) = self.profile.save() {
            self.ui.message = Some(("Could not save settings".into(), e));
        }
    }

    /// Throws the running simulation away and starts a fresh one from its first page.
    fn restart_sim(&mut self, ctx: &egui::Context) {
        self.sim = None;
        self.start_sim(ctx);
    }

    fn start_sim(&mut self, ctx: &egui::Context) {
        if self.profile.home.is_none() {
            self.ui.show_first_run = true;
            return;
        }
        let now = ctx.input(|i| i.time);
        let three_k = self.profile.is_3000();
        let xl = self.profile.is_xl();
        let istar = self.profile.is_intellistar();
        let weatherscan = self.profile.is_weatherscan();
        // Weatherscan v1 plays v2's lineup in its own full-screen frame.
        let ws2 = self.profile.is_weatherscan2() || self.profile.is_weatherscan1();
        if self.sim.as_ref().map(|s| s.finished || s.flavor.name != self.profile.flavor || s.three_k != three_k || s.xl != xl || s.istar != istar || s.weatherscan != weatherscan || s.ws2 != ws2).unwrap_or(true) {
            let mut sim = Sim::new(flavors::find(&self.profile.flavor), now);
            sim.three_k = three_k;
            sim.xl = xl;
            sim.istar = istar;
            sim.weatherscan = weatherscan;
            sim.ws2 = ws2;
            self.sim = Some(sim);
        }
        if let Some(s) = &mut self.sim {
            s.ttf = self.star3000_ready;
        }
        self.simulating = true;
        if self.profile.fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
    }

    /// Registers the Star3000 fonts (bundled, or the person's own folder) once, and again if that folder changes.
    fn check_star3000(&mut self, ctx: &egui::Context) {
        let dir = |s: &str| Some(s.trim()).filter(|s| !s.is_empty()).map(PathBuf::from);
        let key = (dir(&self.profile.star3000_fonts), dir(&self.profile.xl_fonts));
        if self.star3000_dir.as_ref() != Some(&key) {
            let assets = &mut self.assets;
            self.star3000_ready = sim3k::load_fonts(ctx, key.0.as_deref(), key.1.as_deref(), &mut |n: &str| assets.bytes(n));
            self.star3000_dir = Some(key);
            if let Some(s) = &mut self.sim {
                s.ttf = self.star3000_ready;
            }
        }
    }

    fn stop_sim(&mut self, ctx: &egui::Context) {
        self.simulating = false;
        self.audio.stop();
        if self.profile.fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
    }

    fn handle(&mut self, act: Action, ctx: &egui::Context) {
        match act {
            Action::None => {}
            Action::StartSim => self.start_sim(ctx),
            Action::RestartSim => self.restart_sim(ctx),
            #[cfg(not(target_arch = "wasm32"))]
            Action::OpenWeb => {
                let port = match self.web_port {
                    Some(p) => Ok(p),
                    None => serve::web_dir().ok_or_else(|| "The web version isn't built yet: run web/build-web.ps1 in the app folder.".to_string()).and_then(|d| serve::start(d, 8080, false)),
                };
                match port {
                    Ok(p) => {
                        self.web_port = Some(p);
                        ctx.open_url(egui::OpenUrl::new_tab(format!("http://localhost:{p}/")));
                    }
                    Err(e) => self.ui.message = Some(("Could not open the web version".into(), e)),
                }
            }
            #[cfg(target_arch = "wasm32")]
            Action::OpenWeb => {}
            Action::Refresh => self.fetcher.refresh(&self.profile),
            Action::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Action::MakeDatapacks => {
                if let Some(dir) = rfd::FileDialog::new().set_title("Folder for the datapacks").pick_folder() {
                    let source = self.assets.path.clone();
                    let msg = match datapacks::make(&dir, source.as_deref()) {
                        Ok(r) => {
                            let (v, ok) = datapacks::verify(&dir);
                            let _ = std::fs::write(dir.join("datapacks-report.txt"), format!("{r}\n{v}"));
                            (if ok { "Datapacks built" } else { "Datapacks built with problems" }.to_string(), format!("Written to {} (see datapacks-report.txt)", dir.display()))
                        }
                        Err(e) => ("Building datapacks failed".to_string(), e),
                    };
                    self.ui.message = Some(msg);
                }
            }
            Action::SaveZip => {
                if !self.assets.loaded() {
                    self.ui.message = Some(("Nothing to save".into(), "No resources are loaded.".into()));
                } else if let Some(f) = rfd::FileDialog::new().set_file_name(assets::BUNDLE_NAME).add_filter("Zip", &["zip"]).save_file() {
                    let msg = match self.assets.save_zip(&f, assets::pack_source_dir().as_deref()) {
                        Ok(n) => ("Resources saved".to_string(), format!("{n} files written to {}", f.display())),
                        Err(e) => ("Saving failed".to_string(), e),
                    };
                    self.ui.message = Some(msg);
                }
            }
            Action::ChooseCity => {
                self.ui.open.retain(|s| *s != ui::Section::Local);
                self.ui.open.insert(0, ui::Section::Local);
                self.ui.active = ui::Section::Local;
                self.ui.scroll_to_local = true;
            }
            Action::LocateData => {
                if let Some(f) = rfd::FileDialog::new().add_filter("WeatherSTAR Plus resources", &["000", "zip"]).pick_file() {
                    match self.assets.open(&f) {
                        Ok(()) => {
                            self.profile.data_file = Some(f.to_string_lossy().to_string());
                            self.star3000_dir = None;
                            self.db = None;
                            self.save();
                        }
                        Err(e) => self.ui.message = Some(("Could not open that file".into(), e)),
                    }
                }
            }
            Action::ExtractAll => {
                if !self.assets.loaded() {
                    self.ui.message = Some(("Nothing to extract".into(), "Data.000 is not loaded.".into()));
                } else if let Some(dir) = rfd::FileDialog::new().set_title("Folder for the extracted resources").pick_folder() {
                    let msg = match self.assets.extract_all(&dir) {
                        Ok(n) => ("Resources extracted".to_string(), format!("{n} files written to {}", dir.display())),
                        Err(e) => ("Extraction failed".to_string(), e),
                    };
                    self.ui.message = Some(msg);
                }
            }
            Action::LoadProfile => {
                if let Some(f) = rfd::FileDialog::new().add_filter("Profile", &["json"]).pick_file() {
                    match Profile::load_from(&f) {
                        Some(p) => {
                            self.profile = p;
                            self.ui.show_first_run = false;
                            self.save();
                            self.fetcher.refresh(&self.profile);
                        }
                        None => self.ui.message = Some(("Could not load profile".into(), "That file isn't a saved profile.".into())),
                    }
                }
            }
        }
    }

    #[cfg_attr(target_arch = "wasm32", allow(unreachable_code))]
    fn popups(&mut self, ctx: &egui::Context) {
        let pos = egui::pos2(198.0, 3.0);
        if !self.assets.loaded() {
        #[cfg(target_arch = "wasm32")]
        {
            let status = web::status();
            ui::popup(ctx, "Loading the datapacks", pos, |ui| {
                ui.label("The pictures, fonts and narration");
                ui.label("are downloading from this site.");
                ui.add_space(6.0);
                ui.label(if status.is_empty() { "Opening them...".to_string() } else { status });
            });
            return;
        }
            let mut act = Action::None;
            ui::popup(ctx, "Failure reading Data.000", pos, |ui| {
                ui.label("The pictures, fonts and narration");
                ui.label("come from the original simulator's");
                ui.label("Data.000, which wasn't found.");
                ui.add_space(6.0);
                if ui.button("Locate Data.000...").clicked() {
                    act = Action::LocateData;
                }
            });
            self.handle(act, ctx);
            return;
        }
        if self.ui.show_first_run && self.profile.home.is_none() {
            let mut act = Action::None;
            ui::popup(ctx, "Failure reading Locale file", pos, |ui| {
                ui.label("No path set for default");
                ui.label("locale");
                ui.add_space(8.0);
                ui.label("Do you want to try loading");
                ui.label("a different locale or create");
                ui.label("a new one?");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Create new").clicked() {
                        act = Action::ChooseCity;
                    }
                    if ui.button("Load existing...").clicked() {
                        act = Action::LoadProfile;
                    }
                });
            });
            if matches!(act, Action::ChooseCity) {
                self.ui.show_first_run = false;
            }
            self.handle(act, ctx);
        }
        if let Some((title, body)) = self.ui.message.clone() {
            let mut close = false;
            ui::popup(ctx, &title, pos, |ui| {
                ui.label(body);
                ui.add_space(6.0);
                if ui.button("OK").clicked() {
                    close = true;
                }
            });
            if close {
                self.ui.message = None;
            }
        }
    }

    fn config_screen(&mut self, ctx: &egui::Context) {
        let wx = self.fetcher.snapshot();
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(ui::BG)).show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui::title_strip(ui);
            ui.add_space(2.0);
            let act = ui::menu_bar(ui, self.sim.is_some());
            self.handle(act, ctx);
            ui.spacing_mut().item_spacing.y = 2.5;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(6.0);
                ui.vertical_centered(|ui| {
                    let font = self.assets.font(ctx, "star4000largee");
                    ui::banner(ui, font.as_deref(), "WeatherSTAR Plus");
                });
                ui.add_space(3.0);
                let playing = self.audio.now_playing.clone();
                let (changed, act) = ui::sections(ui, &mut self.ui, &mut self.profile, &mut self.assets, &mut self.db, &wx, &playing, self.star3000_ready);
                if changed {
                    self.save();
                    if self.profile.home.is_some() {
                        self.ui.show_first_run = false;
                    }
                }
                self.handle(act, ctx);
                ui.add_space(10.0);
                if self.profile.home.is_some() {
                    ui.vertical_centered(|ui| {
                        let label = if self.sim.is_some() { "Resume simulation" } else { "Start simulation" };
                        if ui.add(egui::Button::new(label).min_size(Vec2::new(200.0, 24.0))).clicked() {
                            self.start_sim(ctx);
                        }
                    });
                }
                ui.add_space(10.0);
            });
        });
        self.popups(ctx);
    }

    fn sim_screen(&mut self, ctx: &egui::Context) {
        let wx = self.fetcher.snapshot();
        let now = ctx.input(|i| i.time);
        let back = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let skip = ctx.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::ArrowRight));
        if ctx.input(|i| i.key_pressed(egui::Key::R)) {
            self.restart_sim(ctx);
        }
        let songs: Vec<String> = self.profile.playlist.iter().map(|s| s.path.clone()).collect();
        self.audio.tick_music(&songs, self.profile.music_volume);
        let mut finished = false;
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::BLACK)).show(ctx, |ui| {
            let area = ui.max_rect();
            let resp = ui.allocate_rect(area, egui::Sense::click());
            if let Some(sim) = &mut self.sim {
                if skip {
                    sim.skip(now);
                }
                sim.update(now, &wx, &self.profile, &mut self.assets, &mut self.audio);
                sim.draw(ctx, ui.painter(), area, now, &wx, &self.profile, &mut self.assets);
                finished = sim.finished;
            }
            resp.on_hover_text_at_pointer("Esc: settings   Space: next page   R: restart");
        });
        if back || finished {
            self.stop_sim(ctx);
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.fetcher.tick();
        #[cfg(target_arch = "wasm32")]
        self.web_packs(ctx);
        self.check_star3000(ctx);
        let title = if self.simulating { format!("{TITLE} - {}", self.profile.title_detail()) } else { TITLE.to_string() };
        if title != self.shown_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.shown_title = title;
        }
        if (self.profile.scale - self.applied_scale).abs() > 0.01 {
            self.applied_scale = self.profile.scale;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(640.0, 480.0) * self.profile.scale));
        }
        if self.simulating {
            self.sim_screen(ctx);
        } else {
            self.config_screen(ctx);
        }

        if let Some(path) = self.screenshot.clone() {
            self.frames += 1;
            ctx.request_repaint();
            if self.frames >= self.shot_frames && !self.shot_sent {
                self.shot_sent = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            let shot = ctx.input(|i| {
                i.raw.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = shot {
                let [w, h] = img.size;
                let bytes: Vec<u8> = img.pixels.iter().flat_map(|p| p.to_array()).collect();
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                    let _ = buf.save(&path);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    // `--make-bundle <out.zip> [Data.000]`: write the unencrypted resource bundle and exit.
    // `--make-datapacks [folder] [Data.000]`: one datapack per personality plus datapacks.json
    // (default folder: `datapacks` next to the program, e.g. target/debug/datapacks).
    // `--verify-datapacks [folder]`: check them. Both also write their report into the folder.
    for (flag, make) in [("--make-datapacks", true), ("--verify-datapacks", false)] {
        if let Some(i) = args.iter().position(|a| a == flag) {
            let dir = args
                .get(i + 1)
                .filter(|a| !a.starts_with("--"))
                .map(PathBuf::from)
                .or_else(|| std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("datapacks"))))
                .unwrap_or_else(|| PathBuf::from("datapacks"));
            let (report, ok) = if make {
                match datapacks::make(&dir, args.get(i + 2).map(std::path::Path::new)) {
                    Ok(r) => {
                        let (v, ok) = datapacks::verify(&dir);
                        (format!("{r}\n{v}"), ok)
                    }
                    Err(e) => (e, false),
                }
            } else {
                datapacks::verify(&dir)
            };
            let _ = std::fs::write(dir.join("datapacks-report.txt"), &report);
            print!("{report}");
            std::process::exit(if ok { 0 } else { 1 });
        }
    }
    // `--service [port] [folder]`: service mode. No window: hosts the web version (web/dist) for
    // every computer on the network, with the FAA airport-delay relay, until it's stopped; what it
    // does goes to service.log beside the settings. `--serve-web [folder] [port]` does the same
    // for this computer only. Port and folder may come in either order.
    for (flag, public) in [("--service", true), ("--serve-web", false)] {
        let Some(i) = args.iter().position(|a| a == flag) else { continue };
        let rest: Vec<&String> = args.iter().skip(i + 1).take_while(|a| !a.starts_with("--")).collect();
        let port = rest.iter().find_map(|a| a.parse::<u16>().ok()).unwrap_or(8080);
        let folder = rest.iter().find(|a| a.parse::<u16>().is_err()).map(|a| PathBuf::from(a.as_str())).or_else(serve::web_dir).unwrap_or_else(|| PathBuf::from("web/dist"));
        match serve::start(folder.clone(), port, public) {
            Ok(p) => {
                let msg = format!(
                    "WeatherSTAR Plus {} on port {p}: http://localhost:{p}/ (serving {}; airport delays at /{})",
                    if public { "service started (reachable from the network)" } else { "web version" },
                    folder.display(),
                    serve::AIRPORT_EVENTS
                );
                println!("{msg}");
                serve::log(&msg);
                loop {
                    std::thread::park();
                }
            }
            Err(e) => {
                eprintln!("{e}");
                serve::log(&format!("could not start: {e}"));
                std::process::exit(1);
            }
        }
    }
    if let Some(i) = args.iter().position(|a| a == "--make-bundle") {
        let out = PathBuf::from(args.get(i + 1).map(String::as_str).unwrap_or(assets::BUNDLE_NAME));
        let src = args.get(i + 2).map(PathBuf::from);
        let mut a = Assets::new(src.as_deref());
        if let Err(e) = a.save_zip(&out, assets::pack_source_dir().as_deref()) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let screenshot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let num = |flag: &str, default: u32| {
        args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(default)
    };
    let opts = TestOptions { simulate: args.iter().any(|a| a == "--simulate"), page: num("--page", 0) as usize, frames: num("--frames", 120), hold: args.iter().any(|a| a == "--hold") };
    let scale = Profile::load().map(|p| p.scale).unwrap_or(1.0).clamp(1.0, 2.0);

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size([640.0 * scale, 480.0 * scale])
        .with_resizable(true)
        .with_maximize_button(false);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(windows)]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    if screenshot.is_some() {
        options.run_and_return = true;
        #[cfg(target_os = "macos")]
        {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            options.event_loop_builder = Some(Box::new(|b| {
                b.with_activate_ignoring_other_apps(false);
            }));
        }
    }
    eframe::run_native(TITLE, options, Box::new(move |cc| Ok(Box::new(App::new(cc, screenshot, opts)))))
}

/// The web version: the same app drawn into the page's canvas (web/index.html).
#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;
    let runner = eframe::WebRunner::new();
    wasm_bindgen_futures::spawn_local(async move {
        let Some(canvas) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("wsplus_canvas"))
            .and_then(|c| c.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        else {
            return;
        };
        let opts = TestOptions { simulate: false, page: 0, frames: 120, hold: false };
        if let Err(e) = runner.start(canvas, eframe::WebOptions::default(), Box::new(move |cc| Ok(Box::new(App::new(cc, None, opts))))).await {
            web_sys::console::error_1(&e);
        }
    });
}

/// Web version: options in the page's address, for links that open on a place and look, e.g.
/// `?name=Pittsburgh&state=PA&lat=40.44&lon=-80.0&personality=weatherscan2&simulate`. They apply to
/// this visit only (saved settings change only when the person changes something). Returns
/// whether the first-run question is still needed (false once a place is given).
#[cfg(target_arch = "wasm32")]
fn web_link_options(profile: &mut Profile, opts: &mut TestOptions) -> bool {
    let search = web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default();
    let mut get = std::collections::HashMap::new();
    for pair in search.trim_start_matches('?').split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let v = js_sys::decode_uri_component(&v.replace('+', " ")).ok().and_then(|s| s.as_string()).unwrap_or_default();
        get.insert(k.to_string(), v);
    }
    if let Some(p) = get.get("personality") {
        profile.personality = p.clone();
    }
    let num = |k: &str| get.get(k).and_then(|v| v.parse::<f64>().ok());
    if let (Some(lat), Some(lon)) = (num("lat"), num("lon")) {
        let name = get.get("name").cloned().unwrap_or_else(|| format!("{lat:.2}, {lon:.2}"));
        profile.home = Some(config::Place { name, state: get.get("state").cloned().unwrap_or_default(), lat, lon });
    }
    if get.contains_key("simulate") {
        opts.simulate = true;
    }
    profile.home.is_none()
}

/// The datapacks a personality draws from (the web version downloads only these).
#[cfg(target_arch = "wasm32")]
fn packs_for(personality: &str) -> &'static [&'static str] {
    match personality {
        "3000" => &["weatherstar-plus-3000.zip"],
        "xl" => &["weatherstar-plus-xl.zip"],
        "intellistar" => &["weatherstar-plus-intellistar.zip", "weatherstar-plus-xl.zip"],
        "weatherscan" => &["weatherstar-plus-weatherscan.zip"],
        "weatherscan1" => &["weatherstar-plus-weatherscan1.zip", "weatherstar-plus-weatherscan2.zip"],
        "weatherscan2" => &["weatherstar-plus-weatherscan2.zip"],
        _ => &[],
    }
}
