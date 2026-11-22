//! The browser side of the web version: fetching over HTTP, the datapacks downloaded from the
//! site (kept in memory, opened like files under `datapacks/`), and settings in local storage.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

fn js_err(e: wasm_bindgen::JsValue) -> String {
    e.as_string().or_else(|| js_sys::JSON::stringify(&e).ok().and_then(|s| s.as_string())).unwrap_or_else(|| "request failed".into())
}

thread_local! {
    /// Whether the site that served this page relays weather requests (WeatherSTAR Plus in service
    /// mode): unknown until the first request finds out.
    static RELAY: RefCell<Option<bool>> = const { RefCell::new(None) };
}

/// The body and content type of one address. When this page came from WeatherSTAR Plus in service
/// mode, every request goes through its relay (`api/fetch?url=`), so the services see one
/// well-identified client and the FAA, which refuses web pages, answers too; from any other web
/// server the browser asks the services itself.
pub async fn fetch(url: &str, accept: Option<&str>) -> Result<(String, Vec<u8>), String> {
    if url.starts_with("https://") && RELAY.with(|r| *r.borrow()) != Some(false) {
        let encoded: String = js_sys::encode_uri_component(url).into();
        match fetch_direct(&format!("api/fetch?url={encoded}"), accept).await {
            Ok(r) => {
                RELAY.with(|r| *r.borrow_mut() = Some(true));
                return Ok(r);
            }
            // A plain web server has no relay: ask the services directly from now on.
            Err(e) if RELAY.with(|r| r.borrow().is_none()) && e == "status code 404" => RELAY.with(|r| *r.borrow_mut() = Some(false)),
            Err(e) => return Err(e),
        }
    }
    fetch_direct(url, accept).await
}

async fn fetch_direct(url: &str, accept: Option<&str>) -> Result<(String, Vec<u8>), String> {
    let opts = web_sys::RequestInit::new();
    opts.set_method("GET");
    opts.set_mode(web_sys::RequestMode::Cors);
    let req = web_sys::Request::new_with_str_and_init(url, &opts).map_err(js_err)?;
    if let Some(a) = accept {
        req.headers().set("Accept", a).map_err(js_err)?;
    }
    let win = web_sys::window().ok_or("no window")?;
    let resp: web_sys::Response = JsFuture::from(win.fetch_with_request(&req)).await.map_err(|_| "the service could not be reached (it may not allow web pages)".to_string())?.dyn_into().map_err(js_err)?;
    if !resp.ok() {
        return Err(format!("status code {}", resp.status()));
    }
    let kind = resp.headers().get("content-type").ok().flatten().unwrap_or_default();
    let buf = JsFuture::from(resp.array_buffer().map_err(js_err)?).await.map_err(js_err)?;
    Ok((kind, js_sys::Uint8Array::new(&buf).to_vec()))
}

thread_local! {
    /// Downloaded files by path (`datapacks/weatherstar-plus-core.zip`).
    static FILES: RefCell<HashMap<String, Arc<[u8]>>> = RefCell::new(HashMap::new());
    /// Packs asked for (downloading or done), and a count that changes when one arrives.
    static ASKED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static ARRIVED: RefCell<u64> = const { RefCell::new(0) };
    static STATUS: RefCell<String> = const { RefCell::new(String::new()) };
}

pub fn file(path: &str) -> Option<Arc<[u8]>> {
    FILES.with(|f| f.borrow().get(path).cloned())
}

/// Paths of downloaded files under `dir/`, sorted.
pub fn files_in(dir: &str) -> Vec<String> {
    let prefix = format!("{}/", dir.trim_end_matches('/'));
    let mut v: Vec<String> = FILES.with(|f| f.borrow().keys().filter(|k| k.starts_with(&prefix)).cloned().collect());
    v.sort();
    v
}

/// Changes whenever a download finishes (so the app reopens its resources).
pub fn arrived() -> u64 {
    ARRIVED.with(|a| *a.borrow())
}

/// What's downloading, for the settings screen ("" when nothing is).
pub fn status() -> String {
    STATUS.with(|s| s.borrow().clone())
}

/// Downloads `datapacks/<name>` from the site once, in the background.
pub fn want_pack(name: &str, ctx: &egui::Context) {
    let path = format!("datapacks/{name}");
    if ASKED.with(|a| a.borrow().contains(&path)) {
        return;
    }
    ASKED.with(|a| a.borrow_mut().push(path.clone()));
    STATUS.with(|s| *s.borrow_mut() = format!("Downloading {name}..."));
    let ctx = ctx.clone();
    wasm_bindgen_futures::spawn_local(async move {
        match fetch(&path, None).await {
            Ok((_, bytes)) => {
                FILES.with(|f| f.borrow_mut().insert(path.clone(), Arc::from(bytes.into_boxed_slice())));
                STATUS.with(|s| s.borrow_mut().clear());
            }
            Err(e) => STATUS.with(|s| *s.borrow_mut() = format!("Could not download {path}: {e}")),
        }
        ARRIVED.with(|a| *a.borrow_mut() += 1);
        ctx.request_repaint();
    });
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

pub fn load_setting(key: &str) -> Option<String> {
    storage()?.get_item(key).ok()?
}

pub fn save_setting(key: &str, value: &str) -> Result<(), String> {
    storage().ok_or("this browser has no local storage")?.set_item(key, value).map_err(js_err)
}
