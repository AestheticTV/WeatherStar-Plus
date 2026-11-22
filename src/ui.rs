//! The configuration window, laid out like the original's: a title strip, a
//! File / Simulation / Support menu, the banner, and one folding section each.

#[cfg(target_arch = "wasm32")]
use crate::rfd;

/// Whether this is the web version (no file dialogs, no Exit).
const WEB: bool = cfg!(target_arch = "wasm32");

use crate::assets::Assets;
use crate::cities::{self, City};
use crate::config::{Place, Profile, Song};
use crate::flavors;
use crate::nws::Weather;
use egui::{Color32, RichText, Sense, Ui, Vec2};

pub const BG: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
pub const TITLE: Color32 = Color32::from_rgb(0x41, 0x41, 0x6e);
pub const MENU: Color32 = Color32::from_rgb(0x4e, 0x4e, 0x61);
pub const HEADER: Color32 = Color32::from_rgb(0x42, 0x42, 0x68);
pub const HEADER_ACTIVE: Color32 = Color32::from_rgb(0x7e, 0x7e, 0x12);
pub const POPUP_BG: Color32 = Color32::from_rgb(0x13, 0x13, 0x21);
pub const POPUP_TITLE: Color32 = Color32::from_rgb(0x50, 0x50, 0x9a);
pub const BUTTON: Color32 = Color32::from_rgb(0x67, 0x3b, 0x40);
pub const BUTTON_HOVER: Color32 = Color32::from_rgb(0x84, 0x63, 0x67);
pub const TEXT: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xe6);
pub const DISABLED: Color32 = Color32::from_rgb(0x79, 0x79, 0x79);
/// Text size matching the original's 7-pixel-wide interface font.
pub const UI_FONT: f32 = 11.2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    Local,
    Regional,
    Travel,
    Radar,
    Flavors,
    Playlists,
    Crawl,
    Render,
    Customize,
    About,
}

const SECTIONS: &[(Section, &str, &str, bool)] = &[
    (Section::Local, "Local", "GUI_Icons/home", false),
    (Section::Regional, "Regional", "GUI_Icons/regional", true),
    (Section::Travel, "Travel Cities", "GUI_Icons/luggage-tag", true),
    (Section::Radar, "Radar", "GUI_Icons/radar", true),
    (Section::Flavors, "Flavors", "GUI_Icons/layers", true),
    (Section::Playlists, "Seasonal Playlists", "GUI_Icons/leaf", false),
    (Section::Crawl, "Ad Crawl Messages", "GUI_Icons/crawl", false),
    (Section::Render, "Render Options", "GUI_Icons/gpu", false),
    (Section::Customize, "Simulation Customization", "GUI_Icons/simulator", false),
    (Section::About, "About the simulator/Credits", "GUI_Icons/information", false),
];

pub enum Action {
    None,
    StartSim,
    /// Start the simulation over from its first page (intro included).
    RestartSim,
    Refresh,
    LocateData,
    ExtractAll,
    LoadProfile,
    Exit,
    ChooseCity,
    SaveZip,
    MakeDatapacks,
    /// Serve web/dist on this computer and open it in the browser (desktop only).
    OpenWeb,
}

pub struct UiState {
    pub open: Vec<Section>,
    pub active: Section,
    pub home_query: String,
    pub regional_query: String,
    pub travel_query: String,
    pub show_first_run: bool,
    pub message: Option<(String, String)>,
    pub scroll_to_local: bool,
}

impl UiState {
    pub fn new(first_run: bool) -> UiState {
        UiState {
            // WS4000_OPEN_FLAVORS (for testing) opens the Flavors section at start.
            open: if std::env::var("WS4000_OPEN_FLAVORS").is_ok() { vec![Section::Flavors] } else { vec![Section::About] },
            active: Section::Local,
            home_query: String::new(),
            regional_query: String::new(),
            travel_query: String::new(),
            show_first_run: first_run,
            message: None,
            scroll_to_local: false,
        }
    }
}

pub fn style(ctx: &egui::Context) {
    let mut st = (*ctx.style()).clone();
    st.override_font_id = Some(egui::FontId::monospace(UI_FONT));
    st.text_styles.insert(egui::TextStyle::Button, egui::FontId::monospace(UI_FONT));
    st.text_styles.insert(egui::TextStyle::Body, egui::FontId::monospace(UI_FONT));
    st.spacing.item_spacing = Vec2::new(6.0, 4.0);
    st.spacing.button_padding = Vec2::new(4.0, 2.0);
    let v = &mut st.visuals;
    *v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = POPUP_BG;
    v.window_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x6e, 0x6e, 0x80));
    v.window_corner_radius = egui::CornerRadius::ZERO;
    v.override_text_color = Some(TEXT);
    v.widgets.inactive.weak_bg_fill = BUTTON;
    v.widgets.inactive.bg_fill = Color32::from_rgb(0x29, 0x29, 0x4a);
    v.widgets.hovered.weak_bg_fill = BUTTON_HOVER;
    v.widgets.hovered.bg_fill = BUTTON_HOVER;
    v.widgets.active.weak_bg_fill = Color32::from_rgb(0x9a, 0x6e, 0x72);
    v.extreme_bg_color = Color32::from_rgb(0x29, 0x29, 0x4a);
    v.selection.bg_fill = HEADER_ACTIVE;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.noninteractive] {
        w.corner_radius = egui::CornerRadius::ZERO;
    }
    ctx.set_style(st);
}

/// The WeatherSTAR Plus banner (our own art, in the style of the original's): a rounded bar with a
/// lavender rim, a copper stripe across the middle, a lighter wedge at the right end, and the name
/// in gold block letters with a black outline and shadow. Drawn row by row so it scales cleanly.
pub fn banner(ui: &mut Ui, font: Option<&crate::font::BitmapFont>, name: &str) {
    let size = Vec2::new(513.0, 80.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect.expand(4.0));
    let (w, h) = (rect.width(), rect.height());
    let radius = 13.0;
    let lerp = |a: Color32, b: Color32, t: f32| {
        let t = t.clamp(0.0, 1.0);
        let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
        Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
    };
    // Colour down the bar (fraction of the height -> colour), and a lighter one for the wedge.
    let rim = Color32::from_rgb(0x9a, 0x96, 0xd6);
    let violet = Color32::from_rgb(0x4a, 0x3c, 0x7c);
    let copper_hi = Color32::from_rgb(0xd8, 0x8e, 0x3c);
    let copper_lo = Color32::from_rgb(0x7a, 0x44, 0x1e);
    let night = Color32::from_rgb(0x1c, 0x16, 0x34);
    let body = |f: f32| {
        if f < 0.12 {
            lerp(rim, violet, f / 0.12)
        } else if f < 0.24 {
            lerp(violet, copper_hi, (f - 0.12) / 0.12)
        } else if f < 0.62 {
            lerp(copper_hi, copper_lo, (f - 0.24) / 0.38)
        } else if f < 0.74 {
            lerp(copper_lo, violet, (f - 0.62) / 0.12)
        } else {
            lerp(violet, night, (f - 0.74) / 0.26)
        }
    };
    let wedge = |f: f32| lerp(Color32::from_rgb(0x8d, 0x85, 0xd0), Color32::from_rgb(0x3b, 0x31, 0x6e), f);
    // Shadow under the bar.
    p.rect_filled(rect.translate(Vec2::new(3.0, 3.0)), radius, Color32::from_black_alpha(110));
    let rows = (h * ui.ctx().pixels_per_point()).ceil() as i32;
    for r in 0..rows {
        let f = (r as f32 + 0.5) / rows as f32;
        let y = rect.top() + f * h;
        // Rounded ends: inset each row near the top and bottom.
        let d = (radius - (f * h).min(h - f * h)).max(0.0);
        let inset = radius - (radius * radius - d * d).max(0.0).sqrt();
        let (x0, x1) = (rect.left() + inset, rect.right() - inset);
        let row_h = h / rows as f32 + 0.6;
        // The wedge's slanted left edge runs from 68 px in at the top to 22 px in at the bottom.
        let wx = rect.right() - 68.0 + 46.0 * f;
        p.rect_filled(egui::Rect::from_min_max(egui::pos2(x0, y - row_h / 2.0), egui::pos2(wx.min(x1), y + row_h / 2.0)), 0.0, body(f));
        if wx < x1 {
            p.rect_filled(egui::Rect::from_min_max(egui::pos2(wx, y - row_h / 2.0), egui::pos2(x1, y + row_h / 2.0)), 0.0, wedge(f));
        }
    }
    // A thin highlight along the slant and the outline.
    p.line_segment([egui::pos2(rect.right() - 68.0, rect.top() + 1.0), egui::pos2(rect.right() - 22.0, rect.bottom() - 1.0)], egui::Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(0xd8, 0xd4, 0xff, 140)));
    p.rect_stroke(rect, radius, egui::Stroke::new(2.0_f32, Color32::from_rgb(0x10, 0x0c, 0x1c)), egui::StrokeKind::Inside);
    p.rect_stroke(rect.shrink(2.0), radius - 2.0, egui::Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 50)), egui::StrokeKind::Inside);

    let gold = Color32::from_rgb(0xf2, 0xd6, 0x1e);
    match font {
        Some(f) => {
            // Centre the name on the whole bar, just below its middle, clear of the wedge on the right.
            let natural = f.width(name);
            let room = w - 2.0 * 68.0 - 20.0;
            let scale = (room / natural).min(44.0 / f.line_height.max(1.0)).min(2.0);
            let tw = natural * scale;
            let origin = egui::pos2(rect.center().x - tw / 2.0, rect.top() + h * 0.53 - f.line_height * scale / 2.0);
            let map = |q: egui::Pos2| origin + (q.to_vec2() - origin.to_vec2()) * scale;
            f.draw(&p, &map, scale, name, origin, gold, crate::font::Edge::Shadow);
        }
        None => {
            let id = egui::FontId::monospace(30.0);
            let at = egui::pos2(rect.center().x, rect.top() + h * 0.53);
            p.text(at + Vec2::new(2.0, 2.0), egui::Align2::CENTER_CENTER, name, id.clone(), Color32::BLACK);
            p.text(at, egui::Align2::CENTER_CENTER, name, id, gold);
        }
    }
}

/// A small fixed dialog with the original's purple title strip.
pub fn popup<R>(ctx: &egui::Context, title: &str, pos: egui::Pos2, body: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Area::new(egui::Id::new(("popup", title)))
        .fixed_pos(pos)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(POPUP_BG)
                .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(0x6e, 0x6e, 0x80)))
                .show(ui, |ui| {
                    ui.set_max_width(260.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let strip_idx = ui.painter().add(egui::Shape::Noop);
                    let width = ui.fonts(|f| f.layout_no_wrap(title.to_string(), egui::FontId::monospace(UI_FONT), TEXT).size().x) + 12.0;
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 18.0), Sense::hover());
                    ui.painter().text(rect.left_center() + Vec2::new(5.0, 0.0), egui::Align2::LEFT_CENTER, title, egui::FontId::monospace(UI_FONT), TEXT);
                    let r = egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(6, 5))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            body(ui)
                        })
                        .inner;
                    let strip = egui::Rect::from_min_max(rect.min, egui::pos2(ui.min_rect().right(), rect.max.y));
                    ui.painter().set(strip_idx, egui::Shape::rect_filled(strip, 0.0, POPUP_TITLE));
                    r
                })
                .inner
        })
        .inner
}

/// The strip across the top that reads "Configuration".
pub fn title_strip(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, TITLE);
    ui.painter().text(rect.left_center() + Vec2::new(5.0, 0.0), egui::Align2::LEFT_CENTER, "Configuration", egui::FontId::monospace(UI_FONT), TEXT);
}

pub fn menu_bar(ui: &mut Ui, sim_running: bool) -> Action {
    let mut act = Action::None;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, MENU);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(4.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    egui::menu::bar(&mut child, |ui| {
        ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        ui.menu_button("File", |ui| {
            if ui.button("Choose home city...").clicked() {
                act = Action::ChooseCity;
                ui.close_menu();
            }
            // The rest pick or write files on the computer, which a web page can't do.
            if WEB {
                ui.label("(the web version keeps its settings in this browser)");
                return;
            }
            if ui.button("Load existing profile...").clicked() {
                act = Action::LoadProfile;
                ui.close_menu();
            }
            if ui.button("Locate Data.000 or resource zip...").clicked() {
                act = Action::LocateData;
                ui.close_menu();
            }
            if ui.button("Extract all resources to a folder...").clicked() {
                act = Action::ExtractAll;
                ui.close_menu();
            }
            if ui.button("Build datapacks into a folder...").clicked() {
                act = Action::MakeDatapacks;
                ui.close_menu();
            }
            if ui.button("Save all resources as a .zip...").clicked() {
                act = Action::SaveZip;
                ui.close_menu();
            }
            if ui.button("Open web version in browser").on_hover_text("Serves the web version (web/dist) on this computer only").clicked() {
                act = Action::OpenWeb;
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Exit").clicked() {
                act = Action::Exit;
                ui.close_menu();
            }
        });
        ui.menu_button("Simulation", |ui| {
            if ui.button(if sim_running { "Resume simulation" } else { "Start simulation" }).clicked() {
                act = Action::StartSim;
                ui.close_menu();
            }
            if ui.button("Restart simulation").on_hover_text("Start over from the first page (R while it plays)").clicked() {
                act = Action::RestartSim;
                ui.close_menu();
            }
            if ui.button("Refresh weather now").clicked() {
                act = Action::Refresh;
                ui.close_menu();
            }
        });
        ui.menu_button("Support", |ui| {
            ui.label("Weather data: National Weather Service");
            ui.hyperlink_to("api.weather.gov status", "https://www.weather.gov/documentation/services-web-api");
            ui.hyperlink_to("NWS radar mosaic", "https://opengeo.ncep.noaa.gov/geoserver/web/");
        });
    });
    act
}

fn header(ui: &mut Ui, assets: &mut Assets, label: &str, icon: &str, open: bool, active: bool, enabled: bool) -> bool {
    let ctx = ui.ctx().clone();
    let width = ui.available_width();
    // Folding headers are 20 px high; greyed-out rows (no home city yet) are 17.
    let height = if enabled { 20.0 } else { 17.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), if enabled { Sense::click() } else { Sense::hover() });
    let icon_rect = egui::Rect::from_center_size(egui::pos2(rect.min.x + 11.0, rect.center().y), Vec2::splat(16.0));
    if let Some(t) = assets.tex(&ctx, icon) {
        let tint = if enabled { Color32::WHITE } else { Color32::from_white_alpha(90) };
        ui.painter().image(t.id(), icon_rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), tint);
    }
    let bar = egui::Rect::from_min_max(rect.min + Vec2::new(24.0, 1.0), rect.max - Vec2::new(0.0, 1.0));
    let font = egui::FontId::monospace(UI_FONT);
    if enabled {
        let fill = if active || resp.hovered() { HEADER_ACTIVE } else { HEADER };
        ui.painter().rect_filled(bar, 0.0, fill);
        let c = bar.left_center() + Vec2::new(12.0, 0.0);
        let pts = if open {
            vec![c + Vec2::new(-4.5, -2.5), c + Vec2::new(4.5, -2.5), c + Vec2::new(0.0, 3.5)]
        } else {
            vec![c + Vec2::new(-2.5, -4.5), c + Vec2::new(-2.5, 4.5), c + Vec2::new(4.0, 0.0)]
        };
        ui.painter().add(egui::Shape::convex_polygon(pts, TEXT, egui::Stroke::NONE));
        ui.painter().text(bar.left_center() + Vec2::new(24.0, 0.0), egui::Align2::LEFT_CENTER, label, font, TEXT);
    } else {
        ui.painter().text(bar.left_center() + Vec2::new(4.0, 0.0), egui::Align2::LEFT_CENTER, label, font, DISABLED);
    }
    resp.clicked()
}

#[allow(clippy::too_many_arguments)]
pub fn sections(ui: &mut Ui, st: &mut UiState, p: &mut Profile, assets: &mut Assets, db: &mut Option<Vec<City>>, wx: &Weather, playing: &str, star3000_ready: bool) -> (bool, Action) {
    let mut changed = false;
    let mut act = Action::None;
    let has_home = p.home.is_some();
    for (sec, label, icon, needs_home) in SECTIONS {
        let enabled = !needs_home || has_home;
        let open = enabled && st.open.contains(sec);
        let resp_clicked = header(ui, assets, label, icon, open, st.active == *sec, enabled);
        if *sec == Section::Local && st.scroll_to_local {
            ui.scroll_to_cursor(Some(egui::Align::TOP));
            st.scroll_to_local = false;
        }
        if resp_clicked {
            st.active = *sec;
            if open {
                st.open.retain(|s| s != sec);
            } else {
                st.open.push(*sec);
            }
        }
        if open {
            ui.indent(label, |ui| {
                ui.add_space(2.0);
                let (c, a) = match sec {
                    Section::Local => local(ui, st, p, assets, db, wx),
                    Section::Regional => (regional(ui, st, p, assets, db), Action::None),
                    Section::Travel => (travel(ui, st, p, assets, db), Action::None),
                    Section::Radar => (radar(ui, p), Action::None),
                    Section::Flavors => (flavor(ui, p, star3000_ready), Action::None),
                    Section::Playlists => (playlist(ui, p, playing), Action::None),
                    Section::Crawl => (crawl(ui, p), Action::None),
                    Section::Render => (render(ui, p), Action::None),
                    Section::Customize => customize(ui, p),
                    Section::About => {
                        about(ui);
                        (false, Action::None)
                    }
                };
                changed |= c;
                if !matches!(a, Action::None) {
                    act = a;
                }
                ui.add_space(4.0);
            });
        }
    }
    (changed, act)
}

fn ensure_db(assets: &mut Assets, db: &mut Option<Vec<City>>) {
    if db.is_none() {
        if let Some(bytes) = assets.bytes("DB/Cities") {
            *db = Some(cities::parse(&bytes));
        }
    }
}

/// A search box over the city database; returns the place picked, if any.
fn city_search(ui: &mut Ui, id: &str, query: &mut String, assets: &mut Assets, db: &mut Option<Vec<City>>) -> Option<Place> {
    ensure_db(assets, db);
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.label("Find city");
        ui.add(egui::TextEdit::singleline(query).id_salt(id).hint_text("name, state or ZIP").desired_width(220.0));
    });
    match db {
        Some(list) => {
            for c in cities::search(list, query, 8) {
                let text = format!("{}, {} {}  ({:.2}, {:.2})", c.name, c.state, c.zip, c.lat, c.lon);
                if ui.selectable_label(false, text).clicked() {
                    picked = Some(c.place());
                }
            }
        }
        None => {
            ui.colored_label(DISABLED, "The city list comes from Data.000, which isn't loaded.");
        }
    }
    if picked.is_some() {
        query.clear();
    }
    picked
}

fn local(ui: &mut Ui, st: &mut UiState, p: &mut Profile, assets: &mut Assets, db: &mut Option<Vec<City>>, wx: &Weather) -> (bool, Action) {
    let mut changed = false;
    let mut act = Action::None;
    match &p.home {
        Some(h) => {
            ui.label(RichText::new(format!("Home city: {}  ({:.3}, {:.3})", h.label(), h.lat, h.lon)).color(Color32::WHITE));
        }
        None => {
            ui.colored_label(Color32::from_rgb(0xff, 0xd8, 0x60), "No home city yet: search for one below.");
        }
    }
    if let Some(place) = city_search(ui, "home", &mut st.home_query, assets, db) {
        p.home = Some(place);
        p.cc_station.clear();
        p.cc_backup_station.clear();
        changed = true;
        act = Action::Refresh;
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.label("LDL Name");
        changed |= ui.add(egui::TextEdit::singleline(&mut p.ldl_name).hint_text(p.home.as_ref().map(|h| h.name.clone()).unwrap_or_default()).desired_width(200.0)).changed();
    });
    if !wx.office.is_empty() {
        ui.label(format!("NWS office {}   zone {}   time zone {}", wx.office, wx.zone, wx.timezone));
    }
    ui.add_space(4.0);
    ui.label(RichText::new("Current Conditions Cities").color(Color32::WHITE));
    for (label, value) in [("Primary City", &mut p.cc_station), ("Backup City", &mut p.cc_backup_station)] {
        ui.horizontal(|ui| {
            ui.label(format!("{label:<13}"));
            let shown = if value.is_empty() { "Nearest station".to_string() } else { value.clone() };
            egui::ComboBox::from_id_salt(label).selected_text(shown).width(260.0).show_ui(ui, |ui| {
                if ui.selectable_label(value.is_empty(), "Nearest station").clicked() {
                    value.clear();
                    changed = true;
                }
                for s in &wx.stations {
                    let text = format!("{}  {}", s.id, s.name);
                    if ui.selectable_label(*value == s.id, text).clicked() {
                        *value = s.id.clone();
                        changed = true;
                    }
                }
            });
        });
    }
    ui.horizontal(|ui| {
        ui.label("Latest Observations Cities");
        changed |= ui.add(egui::Slider::new(&mut p.latest_obs_count, 1..=7)).changed();
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let status = if wx.busy { format!("{} ", wx.status) } else { wx.status.clone() };
        ui.label(status);
        if ui.button("Refresh now").clicked() {
            act = Action::Refresh;
        }
    });
    for e in &wx.errors {
        ui.colored_label(Color32::from_rgb(0xe0, 0x90, 0x90), e);
    }
    (changed, act)
}

fn place_list(ui: &mut Ui, id: &str, list: &mut Vec<Place>) -> bool {
    let mut remove = None;
    for (i, c) in list.iter().enumerate() {
        ui.horizontal(|ui| {
            if ui.small_button("x").on_hover_text("Remove").clicked() {
                remove = Some(i);
            }
            ui.label(c.label());
        });
    }
    let _ = id;
    if let Some(i) = remove {
        list.remove(i);
        return true;
    }
    false
}

fn regional(ui: &mut Ui, st: &mut UiState, p: &mut Profile, assets: &mut Assets, db: &mut Option<Vec<City>>) -> bool {
    let mut changed = ui.checkbox(&mut p.regional_auto, "Pick regional cities automatically around the home city").changed();
    if p.regional_auto {
        if let Some(h) = &p.home {
            let names: Vec<String> = crate::nws::auto_regional(h).iter().map(|c| c.name.clone()).collect();
            ui.label(format!("Shown: {}", names.join(", ")));
        }
        return changed;
    }
    changed |= place_list(ui, "regional", &mut p.regional);
    if p.regional.len() < 12 {
        if let Some(pl) = city_search(ui, "regional", &mut st.regional_query, assets, db) {
            p.regional.push(pl);
            changed = true;
        }
    }
    changed
}

fn travel(ui: &mut Ui, st: &mut UiState, p: &mut Profile, assets: &mut Assets, db: &mut Option<Vec<City>>) -> bool {
    let mut changed = false;
    if p.travel.is_empty() {
        ui.label("Using the standard nationwide list:");
        ui.label(cities::TRAVEL_DEFAULT.join(", "));
        if ui.button("Edit this list").clicked() {
            p.travel = cities::travel_defaults();
            changed = true;
        }
        return changed;
    }
    changed |= place_list(ui, "travel", &mut p.travel);
    if let Some(pl) = city_search(ui, "travel", &mut st.travel_query, assets, db) {
        p.travel.push(pl);
        changed = true;
    }
    if ui.button("Reset to the standard list").clicked() {
        p.travel.clear();
        changed = true;
    }
    changed
}

fn radar(ui: &mut Ui, p: &mut Profile) -> bool {
    let mut changed = ui.checkbox(&mut p.radar_enabled, "Show radar pages").changed();
    ui.horizontal(|ui| {
        ui.label("Frames in the loop");
        changed |= ui.add(egui::Slider::new(&mut p.radar_frames, 1..=10)).changed();
    });
    ui.horizontal(|ui| {
        ui.label("Lightest echo shown");
        egui::ComboBox::from_id_salt("dbz").selected_text(format!("{:.1} dbz", p.radar_min_dbz)).show_ui(ui, |ui| {
            for i in 0..=20 {
                let v = 5.0 + i as f32 * 0.5;
                if ui.selectable_label((p.radar_min_dbz - v).abs() < 0.01, format!("{v:.1} dbz")).clicked() {
                    p.radar_min_dbz = v;
                    changed = true;
                }
            }
        });
    });
    ui.colored_label(DISABLED, "Echoes: NWS national reflectivity mosaic, redrawn in the 4000's eight colours.");
    changed |= ui.checkbox(&mut p.satellite_enabled, "Show satellite pages (10-hour loops)").changed();
    ui.horizontal(|ui| {
        ui.label("Loops:");
        changed |= ui.checkbox(&mut p.sat_clouds, "Clouds").changed();
        changed |= ui.checkbox(&mut p.sat_water_vapor, "Water vapor").changed();
        changed |= ui.checkbox(&mut p.sat_snow_ice, "Snow & ice").changed();
    });
    ui.colored_label(DISABLED, "Clouds: GOES-East infrared from NASA GIBS (10 hours).");
    ui.colored_label(DISABLED, "Water vapor (green-yellow-red) and snow & ice (purple, daylight only):");
    ui.colored_label(DISABLED, "NOAA nowCOAST, which keeps about 7 hours.");
    changed
}

/// Provider logos in the datapack (weatherscan2/tvproviders and weatherscan/tvproviders).
const WS2_LOGOS: [&str; 39] = [
    "Adelphia", "Americast", "at&t", "BlueRidge", "brighthouse", "cableone", "Cablevision", "charter", "Comcast", "comporium",
    "ConsolidatedCommuncationsWhite", "Cox", "Cox-blue", "frankfort", "FrankfortPBC", "genericable", "grande", "insight", "Knology",
    "mediacom", "metrocast", "metrocastWhite", "mist", "mistdc", "mistdc2025", "polotiks", "serviceelectric", "ServiceElectric V2 logo",
    "southerncoastalcable", "spectrum", "suddenlink", "the6tv v1 original", "TimeWarner", "touch_digital", "verizon", "Xfinity",
    "Xfinity-red", "YourLogoHere", "yourlogotwo",
];
const WS_LOGOS: [&str; 30] = [
    "Blue_Ridge", "Bright_House", "Broadstripe", "Buckeye", "CableOne", "cablevision", "Cebridge", "Charter", "comcast", "Consolidated",
    "Cox", "DirecTV", "Dish", "Frankfort", "Frontier", "Grande", "Insight", "Knology", "Mediacom", "Midcontinent", "Mist", "Mist2000s",
    "mistdigitalcableblack", "Qwest", "RCN", "Service_Electric", "Susquehanna", "Time_Warner", "Wave", "wideopenwest",
];

/// A tagline box with a button to put the original's wording back.
fn brand_row(ui: &mut Ui, label: &str, value: &mut String, default: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        changed |= ui.add(egui::TextEdit::singleline(value).hint_text(default).desired_width(330.0)).on_hover_text("{provider} and {year} are filled in").changed();
        if value != default && ui.small_button("Reset").clicked() {
            *value = default.to_string();
            changed = true;
        }
    });
    changed
}

/// The provider logo picker ("None" draws no logo).
fn logo_row(ui: &mut Ui, id: &str, value: &mut String, logos: &[&str]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label("Provider logo");
        let shown = if value.is_empty() { "None" } else { value.as_str() };
        egui::ComboBox::from_id_salt(id).selected_text(shown).width(220.0).show_ui(ui, |ui| {
            if ui.selectable_label(value.is_empty(), "None").clicked() && !value.is_empty() {
                value.clear();
                changed = true;
            }
            for l in logos {
                if ui.selectable_label(value == l, *l).clicked() && value != l {
                    *value = l.to_string();
                    changed = true;
                }
            }
        });
    });
    changed
}

fn flavor(ui: &mut Ui, p: &mut Profile, star3000_ready: bool) -> bool {
    let mut changed = false;
    // Which personality plays, and its own choices (moved here from Simulation Customization).
    const PERSONALITIES: [(&str, &str); 7] = [
        ("3000", "WeatherSTAR 3000+"),
        ("4000", "WeatherSTAR 4000+"),
        ("xl", "WeatherSTAR XL"),
        ("intellistar", "IntelliSTAR"),
        ("weatherscan", "Weatherscan Local"),
        ("weatherscan1", "Weatherscan v1"),
        ("weatherscan2", "Weatherscan v2"),
    ];
    ui.horizontal(|ui| {
        ui.label("Personality");
        let current = PERSONALITIES.iter().find(|(v, _)| *v == p.personality).map(|(_, l)| *l).unwrap_or("WeatherSTAR 4000+");
        egui::ComboBox::from_id_salt("personality").selected_text(current).width(220.0).show_ui(ui, |ui| {
            for (v, l) in PERSONALITIES {
                if ui.selectable_label(p.personality == v, l).clicked() && p.personality != v {
                    p.personality = v.into();
                    changed = true;
                }
            }
        });
    });
    if p.is_weatherscan2() || p.is_weatherscan1() {
        ui.horizontal(|ui| {
            ui.label("Provider name");
            changed |= ui.add(egui::TextEdit::singleline(&mut p.ws2_provider).hint_text("your local cable provider").desired_width(240.0)).changed();
        });
        changed |= brand_row(ui, "Tagline", &mut p.ws2_tagline, crate::config::WS2_TAGLINE);
        if p.is_weatherscan1() {
            changed |= brand_row(ui, "Copyright line", &mut p.ws2_copyright, crate::config::WS2_COPYRIGHT);
        }
        changed |= logo_row(ui, "ws2logo", &mut p.ws2_provider_logo, &WS2_LOGOS);
        ui.horizontal_wrapped(|ui| {
            ui.label("Packages: Forecast +");
            changed |= ui.checkbox(&mut p.ws2_minicore, "Your Forecast").changed();
            changed |= ui.checkbox(&mut p.ws2_extra_local, "Extra Local").changed();
            changed |= ui.checkbox(&mut p.ws2_spanish, "Spanish").changed();
            changed |= ui.checkbox(&mut p.ws2_travel, "Travel").changed();
            changed |= ui.checkbox(&mut p.ws2_airport, "Airports").changed();
            changed |= ui.checkbox(&mut p.ws2_radar, "Radar").changed();
        });
        if p.is_weatherscan1() {
            ui.colored_label(DISABLED, "Weatherscan v1 is the 2003-2005 full-screen look with the 2005 icons.");
        } else {
            ui.horizontal(|ui| {
                ui.label("Look");
                for (v, l) in [("2005", "2005 (first icons)"), ("2007", "2007 (TWC logo)"), ("2010", "2010 (new icons)")] {
                    if ui.selectable_label(p.ws2_version == v, l).clicked() && p.ws2_version != v {
                        p.ws2_version = v.into();
                        changed = true;
                    }
                }
            });
        }
    }
    if p.is_weatherscan() {
        ui.horizontal(|ui| {
            ui.label("Provider name");
            changed |= ui.add(egui::TextEdit::singleline(&mut p.ws_provider).hint_text("Your Local Cable Provider").desired_width(240.0)).changed();
        });
        changed |= brand_row(ui, "Tagline", &mut p.ws_tagline, crate::config::WS_TAGLINE);
        changed |= logo_row(ui, "wslogo", &mut p.ws_provider_logo, &WS_LOGOS);
        ui.horizontal_wrapped(|ui| {
            ui.label("Packages: Forecast +");
            changed |= ui.checkbox(&mut p.ws_extra_local, "Extra Local").changed();
            changed |= ui.checkbox(&mut p.ws_minicore, "Mini Core").changed();
            changed |= ui.checkbox(&mut p.ws_spanish, "Spanish").changed();
            changed |= ui.checkbox(&mut p.ws_airport, "Airports").changed();
        });
    }
    if p.is_intellistar() {
        ui.horizontal(|ui| {
            ui.label("Flavor");
            // D, K and M, as on the XL (older settings saved 60, 90 or 120 seconds).
            let current = crate::simis::flavor_letter(&p.is_flavor);
            for (v, l) in [("D", "D - 1 min"), ("K", "K - 90 sec"), ("M", "M - 2 min")] {
                if ui.selectable_label(current == v, l).clicked() && current != v {
                    p.is_flavor = v.into();
                    changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Look");
            for (v, l) in [("2007", "2007 (blue text)"), ("2008", "2008"), ("2009", "2009 (blue bar)"), ("2010", "2010 (new icons)")] {
                if ui.selectable_label(p.is_version == v, l).clicked() && p.is_version != v {
                    p.is_version = v.into();
                    changed = true;
                }
            }
        });
        ui.colored_label(DISABLED, "The pages change with warnings and with rain chances over 15%.");
    }
    if p.is_xl() {
        ui.horizontal(|ui| {
            ui.label("XL flavor");
            for (v, l) in [("D", "D - 1 min"), ("K", "K - 90 sec"), ("M", "M - 2 min")] {
                if ui.selectable_label(p.xl_flavor == v, l).clicked() && p.xl_flavor != v {
                    p.xl_flavor = v.into();
                    changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Graphics");
            for (v, l) in [("v1", "v1"), ("v2", "v2"), ("v3", "v3")] {
                if ui.selectable_label(p.xl_package == v, l).clicked() && p.xl_package != v {
                    p.xl_package = v.into();
                    changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("XL fonts");
            changed |= ui.add(egui::TextEdit::singleline(&mut p.xl_fonts).hint_text("from the datapack").desired_width(260.0)).changed();
            if ui.button("...").clicked() {
                if let Some(d) = rfd::FileDialog::new().set_title("Folder with the XL fonts (e.g. weatherstar-xl/webroot/xlfonts)").pick_folder() {
                    p.xl_fonts = d.to_string_lossy().to_string();
                    changed = true;
                }
            }
        });
    }
    if p.is_3000() {
        ui.horizontal(|ui| {
            ui.label("WeatherSTAR 3000+ fonts");
            changed |= ui.add(egui::TextEdit::singleline(&mut p.star3000_fonts).hint_text("built in").desired_width(260.0)).changed();
            if ui.button("...").clicked() {
                if let Some(d) = rfd::FileDialog::new().set_title("Folder with other WeatherSTAR 3000+ fonts").pick_folder() {
                    p.star3000_fonts = d.to_string_lossy().to_string();
                    changed = true;
                }
            }
        });
        if !star3000_ready {
            ui.colored_label(Color32::from_rgb(0xff, 0xd8, 0x60), "WeatherSTAR 3000+ fonts could not be loaded: the WeatherSTAR 4000+ font stands in.");
        }
    }
    if p.personality == "4000" || p.personality.is_empty() {
    let all = flavors::all();
    ui.horizontal(|ui| {
        ui.label("Flavor");
        egui::ComboBox::from_id_salt("flavor").selected_text(&p.flavor).height(300.0).show_ui(ui, |ui| {
            for f in &all {
                if ui.selectable_label(p.flavor == f.name, &f.name).clicked() {
                    p.flavor = f.name.clone();
                    changed = true;
                }
            }
        });
    });
    let f = flavors::find(&p.flavor);
    ui.label(format!("Pages: {}", f.segments.iter().map(|(s, _)| s.title()).collect::<Vec<_>>().join(", ")));
    }
    changed |= ui.checkbox(&mut p.narration, "Enable Narration").changed();
    ui.horizontal(|ui| {
        ui.label("Narration Volume");
        changed |= ui.add(egui::Slider::new(&mut p.narration_volume, 0.0..=1.0)).changed();
    });
    ui.horizontal(|ui| {
        ui.label("Seconds per page");
        changed |= ui.add(egui::Slider::new(&mut p.page_seconds, 4.0..=20.0)).changed();
    });
    changed
}

fn playlist(ui: &mut Ui, p: &mut Profile, playing: &str) -> bool {
    let mut changed = false;
    ui.label("Selected Season: Default (all year)");
    let mut remove = None;
    for (i, s) in p.playlist.iter().enumerate() {
        ui.horizontal(|ui| {
            if ui.small_button("x").on_hover_text("Remove playlist entry").clicked() {
                remove = Some(i);
            }
            let name = std::path::Path::new(&s.path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
            ui.label(name);
        });
    }
    if let Some(i) = remove {
        p.playlist.remove(i);
        changed = true;
    }
    if p.playlist.is_empty() {
        ui.colored_label(DISABLED, "No songs yet: the forecast plays with narration only.");
    }
    if ui.button("Add multiple media files...").clicked() {
        if let Some(files) = rfd::FileDialog::new().add_filter("Audio", &["mp3", "ogg", "wav", "flac"]).pick_files() {
            for f in files {
                p.playlist.push(Song { path: f.to_string_lossy().to_string(), flavor: p.flavor.clone() });
            }
            changed = true;
        }
    }
    ui.horizontal(|ui| {
        ui.label("Volume");
        changed |= ui.add(egui::Slider::new(&mut p.music_volume, 0.0..=1.0)).changed();
    });
    if !playing.is_empty() {
        ui.label(format!("Now playing: {playing}"));
    }
    changed
}

fn crawl(ui: &mut Ui, p: &mut Profile) -> bool {
    let mut changed = ui.checkbox(&mut p.crawl_enabled, "Show crawl messages on the LDL").changed();
    ui.label("Up to ten ad crawl messages; they take turns, one per interval from midnight.");
    let mut remove = None;
    for (i, m) in p.crawl.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            if ui.small_button("x").clicked() {
                remove = Some(i);
            }
            let r = ui.add(egui::TextEdit::singleline(m).char_limit(256).desired_width(420.0));
            changed |= r.changed();
        });
    }
    if let Some(i) = remove {
        p.crawl.remove(i);
        changed = true;
    }
    if p.crawl.len() < 10 && ui.button("Add message").clicked() {
        p.crawl.push(String::new());
        changed = true;
    }
    ui.horizontal(|ui| {
        ui.label("Interval");
        let opts = [(15, "15 min"), (30, "30 min"), (60, "1 hour"), (120, "2 hours"), (180, "3 hours"), (240, "4 hours"), (360, "6 hours"), (480, "8 hours"), (720, "12 hours"), (1440, "24 hours")];
        let cur = opts.iter().find(|o| o.0 == p.crawl_interval_min).map(|o| o.1).unwrap_or("1 hour");
        egui::ComboBox::from_id_salt("interval").selected_text(cur).show_ui(ui, |ui| {
            for (v, l) in opts {
                if ui.selectable_label(p.crawl_interval_min == v, l).clicked() {
                    p.crawl_interval_min = v;
                    changed = true;
                }
            }
        });
    });
    changed
}

fn render(ui: &mut Ui, p: &mut Profile) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label("Window size");
        for (v, l) in [(1.0, "640x480"), (1.5, "960x720"), (2.0, "1280x960")] {
            if ui.selectable_label((p.scale - v).abs() < 0.01, l).clicked() {
                p.scale = v;
                changed = true;
            }
        }
    });
    changed |= ui.checkbox(&mut p.fullscreen, "Full screen while simulating").changed();
    changed |= ui.checkbox(&mut p.scanlines, "Television scan lines").changed();
    ui.horizontal(|ui| {
        ui.label("Refresh weather every");
        changed |= ui.add(egui::Slider::new(&mut p.refresh_minutes, 5..=60).suffix(" min")).changed();
    });
    changed
}

fn customize(ui: &mut Ui, p: &mut Profile) -> (bool, Action) {
    let mut changed = false;
    let act = Action::None;
    changed |= ui.checkbox(&mut p.loop_continuously, "Loop continuously").changed();
    ui.horizontal(|ui| {
        ui.label("Logo image path");
        changed |= ui.add(egui::TextEdit::singleline(&mut p.logo_path).desired_width(300.0)).changed();
        if ui.button("...").clicked() {
            if let Some(f) = rfd::FileDialog::new().add_filter("PNG", &["png"]).pick_file() {
                p.logo_path = f.to_string_lossy().to_string();
                changed = true;
            }
        }
    });
    (changed, act)
}

fn about(ui: &mut Ui) {
    ui.label(RichText::new(format!("WeatherSTAR Plus {}", env!("CARGO_PKG_VERSION"))).color(Color32::WHITE));
    ui.label("An updated version of the WS4000+ Simulator that works with modern data feeds");
    ui.label("GitHub: Neo-Desktop/wsplus");
    ui.add_space(6.0);
    ui.label("Original simulator framework: WS4000+ © Bill Goodwill");
    ui.label("v1 © 2001 - 2002");
    ui.label("v2 © 2004 - 2006, 2009");
    ui.label("v3 © 2008 - 2016");
    ui.label("v4 © 2015 - 2026");
    ui.add_space(6.0);
    ui.label("Personality Credits:");
    ui.label("WeatherSTAR 3000+: netbymatt/ws3kp (MIT)");
    ui.label("WeatherSTAR 4000+: Bill Goodwill (Proprietary)");
    ui.label("WeatherSTAR 4000+: netbymatt/ws4kp (MIT)");
    ui.label("WeatherSTAR XL: MistWeatherMedia/weatherstar-xl (GPL)");
    ui.label("IntelliSTAR 1: MistWeatherMedia/intellistar-1 (GPL)");
    ui.label("Weatherscan Local: MistWeatherMedia/weatherscan-local (GPL)");
    ui.label("Weatherscan v1: MistWeatherMedia/weatherscan-v1 (GPL)");
    ui.label("Weatherscan v2: MistWeatherMedia/weatherscan-v2 (GPL)");
    ui.add_space(6.0);
    ui.label("Weather: National Weather Service (api.weather.gov) and");
    ui.label("the NWS radar mosaic (opengeo.ncep.noaa.gov).");
}
