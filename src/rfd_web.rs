//! File dialogs in the web version: a web page can't pick folders or save into them, so every
//! dialog answers "nothing chosen" and the desktop-only menu entries say so (see ui::menu_bar).

use std::path::PathBuf;

#[derive(Default)]
pub struct FileDialog;

impl FileDialog {
    pub fn new() -> FileDialog {
        FileDialog
    }
    pub fn set_title(self, _: &str) -> Self {
        self
    }
    pub fn set_file_name(self, _: &str) -> Self {
        self
    }
    pub fn add_filter(self, _: &str, _: &[&str]) -> Self {
        self
    }
    pub fn pick_file(self) -> Option<PathBuf> {
        None
    }
    pub fn pick_files(self) -> Option<Vec<PathBuf>> {
        None
    }
    pub fn pick_folder(self) -> Option<PathBuf> {
        None
    }
    pub fn save_file(self) -> Option<PathBuf> {
        None
    }
}
