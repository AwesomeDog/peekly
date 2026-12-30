//! File operations and bookmarks: clipboard, trash, rename, dialogs and bookmark jumps.

use super::*;
use crate::app::frame::set_status;
use crate::bookmarks::{self, Bookmark};
use crate::config::{ARCHIVE_EXTS, IMAGE_EXTS};
use crate::exifinfo;
use crate::library;
use std::path::PathBuf;

impl App {
    pub(crate) fn current_file_path(&self) -> Option<PathBuf> {
        let lib = self.lib.as_ref()?;
        let page = lib.pages.get(self.current)?;
        Some(lib.units[page.unit].path.clone())
    }

    pub(crate) fn current_display_path(&self) -> String {
        self.lib.as_ref().and_then(|l| l.pages.get(self.current)).map(|p| p.display_path.clone()).unwrap_or_default()
    }

    pub(crate) fn window_title(&self) -> String {
        let Some(lib) = &self.lib else { return "Peekly".to_string() };
        let Some(page) = lib.pages.get(self.current) else { return "Peekly".to_string() };
        let unit = &lib.units[page.unit];
        let n = lib.pages.len();
        let i = self.current + 1;
        let sub = match self.cache.peek(self.cur_key()).map(|lp| lp.decoded.page_count) {
            Some(c) if c > 1 => format!(" [{}/{}]", self.sub + 1, c),
            _ => String::new(),
        };
        match &page.entry {
            Some(e) => format!("{} - {} ({}/{}){sub}", unit.display_name, library::display_entry(e), i, n),
            None => {
                let folder = unit.path.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                format!("{}/{} ({}/{}){sub}", folder, unit.display_name, i, n)
            }
        }
    }

    /// Absolute path of the current page; archive entries as "archive path\entry".
    pub(crate) fn full_path(&self) -> String {
        let Some(lib) = &self.lib else { return String::new() };
        let Some(page) = lib.pages.get(self.current) else { return String::new() };
        let unit = &lib.units[page.unit];
        match &page.entry {
            Some(e) => format!("{}\\{}", unit.path.to_string_lossy(), library::display_entry(e)),
            None => unit.path.to_string_lossy().to_string(),
        }
    }

    pub(crate) fn copy_path(&mut self) {
        let p = self.full_path();
        if !p.is_empty() {
            self.clipboard_text = Some(p);
        }
    }

    pub(crate) fn open_image_picker(&mut self) {
        if self.page_count() == 0 {
            return;
        }
        self.dialog_buf = (self.current + 1).to_string();
        self.dialog = Dialog::ImagePicker;
    }

    /// F3: edit the note of the current page's bookmark (created on save).
    pub(crate) fn open_bookmark_edit(&mut self, index: Option<usize>) {
        if index.is_none() && self.lib.is_none() {
            self.dialog = Dialog::BookmarksList;
            return;
        }
        let idx = index.or_else(|| self.current_bookmark());
        self.dialog_buf = idx.and_then(|i| self.bookmarks.items.get(i)).map(|b| b.note.clone()).unwrap_or_default();
        self.dialog = Dialog::BookmarkEdit { index: idx };
    }

    pub(crate) fn copy_bitmap(&mut self) {
        let Some(lp) = self.cache.peek(self.cur_key()) else { return };
        if lp.decoded.frames.is_empty() {
            return;
        }
        let frame = &lp.decoded.frames[self.frame_idx.min(lp.decoded.frames.len() - 1)];
        let img = arboard::ImageData {
            width: frame.width as usize,
            height: frame.height as usize,
            bytes: std::borrow::Cow::Borrowed(&frame.rgba),
        };
        match arboard::Clipboard::new().and_then(|mut c| c.set_image(img)) {
            Ok(()) => set_status(&mut self.status, &mut self.status_until, "Image copied to clipboard".into()),
            Err(e) => set_status(&mut self.status, &mut self.status_until, format!("Copy failed: {e}")),
        }
    }

    pub(crate) fn reveal_current(&mut self) {
        if let Some(p) = self.current_file_path() {
            exifinfo::reveal_in_file_manager(&p);
        }
    }

    pub(crate) fn trash_current(&mut self) {
        let Some(p) = self.current_file_path() else { return };
        match trash::delete(&p) {
            Ok(()) => {
                set_status(&mut self.status, &mut self.status_until, format!("Moved to trash: {}", p.display()));
                self.remove_current_unit();
            }
            Err(e) => set_status(&mut self.status, &mut self.status_until, format!("Trash failed: {e}")),
        }
    }

    pub(crate) fn remove_current_unit(&mut self) {
        let Some(lib) = &mut self.lib else { return };
        let Some(page) = lib.pages.get(self.current) else { return };
        let unit = page.unit;
        let first = library::first_page_of_unit(lib, unit).unwrap_or(self.current);
        let last = library::last_page_of_unit(lib, unit).unwrap_or(self.current);
        lib.pages.drain(first..=last);
        if library::first_page_of_unit(lib, unit).is_none() {
            lib.units.remove(unit);
            for p in &mut lib.pages {
                if p.unit > unit {
                    p.unit -= 1;
                }
            }
        }
        self.cache.clear();
        if lib.pages.is_empty() {
            self.lib = None;
            self.reset_view();
            return;
        }
        self.current = first.min(lib.pages.len() - 1);
        self.after_navigate();
    }

    pub(crate) fn delete_permanently(&mut self) {
        let Some(p) = self.pending_delete.take() else { return };
        match std::fs::remove_file(&p) {
            Ok(()) => {
                set_status(&mut self.status, &mut self.status_until, format!("Deleted: {}", p.display()));
                self.remove_current_unit();
            }
            Err(e) => set_status(&mut self.status, &mut self.status_until, format!("Delete failed: {e}")),
        }
    }

    pub(crate) fn rename_current(&mut self, new_name: &str) {
        let Some(p) = self.current_file_path() else { return };
        let new_name = new_name.trim();
        if new_name.is_empty() {
            return;
        }
        let new_path = p.with_file_name(new_name);
        if new_path == p {
            return;
        }
        match std::fs::rename(&p, &new_path) {
            Ok(()) => {
                if let Some(lib) = &mut self.lib {
                    for u in &mut lib.units {
                        if u.path == p {
                            u.path = new_path.clone();
                            u.display_name = new_name.to_string();
                        }
                    }
                    library::rebuild_pages(lib);
                }
                self.cache.clear();
                self.after_navigate();
                set_status(&mut self.status, &mut self.status_until, format!("Renamed to {new_name}"));
            }
            Err(e) => set_status(&mut self.status, &mut self.status_until, format!("Rename failed: {e}")),
        }
    }

    pub(crate) fn open_file_dialog(&mut self) {
        let ext_refs = [IMAGE_EXTS, ARCHIVE_EXTS].concat();
        if let Some(files) = rfd::FileDialog::new().add_filter("Images & Archives", &ext_refs).pick_files() {
            self.open_paths(&files, false);
        }
    }

    pub(crate) fn open_folder_dialog(&mut self) {
        self.dialog = Dialog::OpenFolder { recursive: false };
    }

    pub(crate) fn pick_folder_recursive(&mut self, recursive: bool) {
        if let Some(dirs) = rfd::FileDialog::new().pick_folders() {
            self.open_paths(&dirs, recursive);
        }
    }

    pub(crate) fn toggle_bookmark(&mut self) {
        let Some(lib) = &self.lib else { return };
        let Some(page) = lib.pages.get(self.current) else { return };
        let u = &lib.units[page.unit];
        let path = u.path.to_string_lossy().to_string();
        let existing = self.bookmarks.items.iter().position(|b| {
            b.path == path && b.entry == page.entry && b.subpage == self.sub
        });
        if let Some(i) = existing {
            self.bookmarks.remove(i);
            set_status(&mut self.status, &mut self.status_until, "Bookmark removed".into());
        } else {
            let page_index = self.current;
            let entry = page.entry.clone();
            let subpage = self.sub;
            self.bookmarks.add(Bookmark {
                path,
                entry,
                subpage,
                page_index,
                note: String::new(),
                created: bookmarks::now_string(),
            });
            set_status(&mut self.status, &mut self.status_until, "Bookmark added".into());
        }
    }

    pub(crate) fn is_current_bookmarked(&self) -> bool {
        let Some(lib) = &self.lib else { return false };
        let Some(page) = lib.pages.get(self.current) else { return false };
        let u = &lib.units[page.unit];
        let path = u.path.to_string_lossy();
        self.bookmarks.items.iter().any(|b| b.path == path && b.entry == page.entry && b.subpage == self.sub)
    }

    /// Index of the bookmark for the current page (and inner page), if any.
    pub(crate) fn current_bookmark(&self) -> Option<usize> {
        let lib = self.lib.as_ref()?;
        let page = lib.pages.get(self.current)?;
        let path = lib.units[page.unit].path.to_string_lossy();
        self.bookmarks.items.iter().position(|b| b.path == path && b.entry == page.entry && b.subpage == self.sub)
    }

    pub(crate) fn bookmark_positions(&self) -> Vec<usize> {
        let mut out = Vec::new();
        if let Some(lib) = &self.lib {
            for (i, p) in lib.pages.iter().enumerate() {
                let u = &lib.units[p.unit];
                let path = u.path.to_string_lossy();
                if self.bookmarks.items.iter().any(|b| b.path == path && b.entry == p.entry) {
                    out.push(i);
                }
            }
        }
        out
    }

    pub(crate) fn goto_next_bookmark(&mut self) {
        let pos = self.bookmark_positions();
        if let Some(&p) = pos.iter().find(|&&p| p > self.current) {
            self.goto(p);
        } else if let Some(&p) = pos.first() {
            self.goto(p);
        }
    }

    pub(crate) fn goto_prev_bookmark(&mut self) {
        let pos = self.bookmark_positions();
        if let Some(&p) = pos.iter().rev().find(|&&p| p < self.current) {
            self.goto(p);
        } else if let Some(&p) = pos.last() {
            self.goto(p);
        }
    }
}
