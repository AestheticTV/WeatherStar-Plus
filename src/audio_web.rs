//! Sound in the web version: narration clips play through the browser's audio element (it plays
//! the packs' WAV and FLAC files). The music playlist is made of files on the person's computer,
//! which a web page can't open, so it stays silent.

pub struct Audio {
    enabled: bool,
    narration: Option<(web_sys::HtmlAudioElement, String)>,
    pub now_playing: String,
}

impl Audio {
    pub fn new(enabled: bool) -> Audio {
        Audio { enabled, narration: None, now_playing: String::new() }
    }

    pub fn narrate(&mut self, data: Vec<u8>, volume: f32) {
        if !self.enabled {
            return;
        }
        self.stop();
        let parts = js_sys::Array::new();
        parts.push(&js_sys::Uint8Array::from(data.as_slice()));
        let Ok(blob) = web_sys::Blob::new_with_u8_array_sequence(&parts) else { return };
        let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else { return };
        let Ok(el) = web_sys::HtmlAudioElement::new_with_src(&url) else { return };
        el.set_volume(volume.clamp(0.0, 1.0) as f64);
        // Browsers refuse sound until the person has clicked the page; that's fine, it just stays quiet.
        if let Ok(p) = el.play() {
            wasm_bindgen_futures::spawn_local(async move {
                let _ = wasm_bindgen_futures::JsFuture::from(p).await;
            });
        }
        self.narration = Some((el, url));
    }

    pub fn tick_music(&mut self, _songs: &[String], _volume: f32) {}

    pub fn stop(&mut self) {
        if let Some((el, url)) = self.narration.take() {
            let _ = el.pause();
            let _ = web_sys::Url::revoke_object_url(&url);
        }
        self.now_playing.clear();
    }
}
