//! Bookmark persistence (YAML).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bookmark {
    pub path: String,
    /// Archive entry name if inside an archive.
    pub entry: Option<String>,
    /// Sub-page for multi-page files.
    pub subpage: usize,
    pub page_index: usize,
    pub note: String,
    pub created: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Bookmarks {
    pub items: Vec<Bookmark>,
}

fn store_path() -> PathBuf {
    crate::config::data_dir().join("bookmarks.yaml")
}

impl Bookmarks {
    pub fn load() -> Self {
        std::fs::read_to_string(store_path())
            .ok()
            .and_then(|s| serde_yaml_ng::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let p = store_path();
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(s) = serde_yaml_ng::to_string(self) {
            let _ = std::fs::write(p, s);
        }
    }

    pub fn add(&mut self, b: Bookmark) {
        // Replace existing bookmark for the same location.
        self.items.retain(|x| !(x.path == b.path && x.entry == b.entry && x.subpage == b.subpage));
        self.items.push(b);
        self.save();
    }

    pub fn set_note(&mut self, idx: usize, note: String) {
        if let Some(b) = self.items.get_mut(idx) {
            b.note = note;
            self.save();
        }
    }

    pub fn remove(&mut self, idx: usize) {
        if idx < self.items.len() {
            self.items.remove(idx);
            self.save();
        }
    }
}

pub fn now_string() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}