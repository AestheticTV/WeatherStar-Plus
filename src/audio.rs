//! Narration clips (from the resource pack) and the person's own music playlist.

use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink};
use std::io::Cursor;

pub struct Audio {
    _stream: Option<OutputStream>,
    handle: Option<OutputStreamHandle>,
    narration: Option<Sink>,
    music: Option<Sink>,
    next_song: usize,
    pub now_playing: String,
}

impl Audio {
    pub fn new(enabled: bool) -> Audio {
        let (stream, handle) = if enabled {
            match OutputStream::try_default() {
                Ok((s, h)) => (Some(s), Some(h)),
                Err(_) => (None, None),
            }
        } else {
            (None, None)
        };
        Audio { _stream: stream, handle, narration: None, music: None, next_song: 0, now_playing: String::new() }
    }

    pub fn available(&self) -> bool {
        self.handle.is_some()
    }

    pub fn narrate(&mut self, data: Vec<u8>, volume: f32) {
        let Some(h) = &self.handle else { return };
        let Ok(sink) = Sink::try_new(h) else { return };
        if let Ok(src) = Decoder::new(Cursor::new(data)) {
            sink.set_volume(volume);
            sink.append(src);
            self.narration = Some(sink);
        }
    }

    /// Keeps music going: starts the next playlist song when the last one ended.
    pub fn tick_music(&mut self, songs: &[String], volume: f32) {
        let Some(h) = &self.handle else { return };
        if songs.is_empty() {
            return;
        }
        if let Some(m) = &self.music {
            m.set_volume(volume);
            if !m.empty() {
                return;
            }
        }
        for _ in 0..songs.len() {
            let path = &songs[self.next_song % songs.len()];
            self.next_song += 1;
            let Ok(bytes) = std::fs::read(path) else { continue };
            let Ok(src) = Decoder::new(Cursor::new(bytes)) else { continue };
            if let Ok(sink) = Sink::try_new(h) {
                sink.set_volume(volume);
                sink.append(src);
                self.music = Some(sink);
                self.now_playing = std::path::Path::new(path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                return;
            }
        }
    }

    pub fn skip_song(&mut self) {
        if let Some(m) = self.music.take() {
            m.stop();
        }
    }

    pub fn stop(&mut self) {
        if let Some(n) = self.narration.take() {
            n.stop();
        }
        self.skip_song();
        self.now_playing.clear();
    }
}
