//! Browsing session: opening paths, password retry, look-ahead prefetch and config reload.

use super::*;
use crate::app::frame::set_status;
use crate::cache::Key as PageKey;
use crate::archive::{self, ArchiveError};
use crate::exifinfo::ImageInfo;
use crate::library::{self, UnitKind};
use egui::{Context, Vec2};
use std::path::PathBuf;
use std::time::Instant;

impl App {
    pub fn open_paths(&mut self, paths: &[PathBuf], recursive: bool) {
        match library::build(paths, recursive, &self.cfg) {
            Ok((lib, idx)) => {
                self.lib = Some(lib);
                self.cache.clear();
                self.clear_textures();
                self.thumbs.clear();
                self.password_dismissed.clear();
                let l = self.lib.as_ref().unwrap();
                let target = if let Some(sel) = self.cli.select.take() {
                    library::find_page_for_select(l, &sel).unwrap_or(idx)
                } else if let Some(p) = self.cli.page.take() {
                    p.min(l.pages.len().saturating_sub(1))
                } else {
                    idx
                };
                let first_locked = l.units.iter().find_map(|u| u.locked.clone());
                self.current = target;
                self.reset_view();
                self.after_navigate();
                if let Some(e) = first_locked {
                    self.ask_password(e);
                }
            }
            Err(e) => set_status(&mut self.status, &mut self.status_until, format!("Open failed: {e}")),
        }
    }

    pub fn reset_view(&mut self) {
        self.zoom = 1.0;
        self.zoom_mode = ZoomMode::FitWindow;
        self.pan = Vec2::ZERO;
        self.rotation = 0;
        self.flip_h = false;
        self.flip_v = false;
        self.frame_idx = 0;
        self.sub = 0;
        self.anim_playing = true;
        self.anim_last = Instant::now();
    }

    pub(crate) fn clear_textures(&mut self) {
        self.textures.clear();
        self.tex_bytes = 0;
        self.resampled.clear();
        self.resample_want = None;
        self.last_meshes.clear();
    }

    /// Cache key of a page: the current page carries the selected inner page.
    pub(crate) fn key_of(&self, idx: usize) -> PageKey {
        if idx == self.current { (idx, self.sub) } else { (idx, 0) }
    }

    pub(crate) fn cur_key(&self) -> PageKey {
        (self.current, self.sub)
    }

    pub(crate) fn ask_password(&mut self, e: ArchiveError) {
        if let ArchiveError::Locked { key, label, wrong } = e {
            if !self.password_dismissed.contains(&key) {
                self.dialog_buf.clear();
                self.dialog = Dialog::Password { key, label, wrong };
            }
        }
    }

    /// Re-list archives that were waiting for a password, keeping the current page.
    pub(crate) fn rescan_locked(&mut self) {
        let cfg = self.cfg.clone();
        let Some(lib) = &mut self.lib else { return };
        let cur = lib.pages.get(self.current).map(|p| (lib.units[p.unit].path.clone(), p.entry.clone()));
        let mut changed = false;
        for u in &mut lib.units {
            if u.locked.is_some() {
                library::scan_archive(u, &cfg);
                changed = true;
            }
        }
        if changed {
            library::rebuild_pages(lib);
            if let Some((path, entry)) = cur {
                if let Some(pos) = lib.pages.iter().position(|p| lib.units[p.unit].path == path && p.entry == entry) {
                    self.current = pos;
                }
            }
            self.current = self.current.min(lib.pages.len().saturating_sub(1));
            self.cache.clear();
            self.clear_textures();
            self.thumbs.clear();
        } else {
            self.cache.clear_errors();
        }
        let next = self.lib.as_ref().and_then(|l| l.units.iter().find_map(|u| u.locked.clone()));
        self.dialog = Dialog::None;
        if let Some(e) = next {
            self.ask_password(e);
        }
        self.after_navigate();
    }

    pub(crate) fn page_count(&self) -> usize {
        self.lib.as_ref().map(|l| l.pages.len()).unwrap_or(0)
    }

    pub fn after_navigate(&mut self) {
        self.frame_idx = 0;
        self.anim_playing = true;
        self.anim_last = Instant::now();
        self.pan = Vec2::ZERO;
        self.align_top = true;
        self.info = None;
        self.info_pending = None;
        self.sidebar_scroll_to = Some(self.current);
        self.prefetch_neighbors();
        if self.show_exif {
            self.load_info();
        }
    }

    /// Queue the current page first, then the spread partner and look-ahead pages.
    pub(crate) fn prefetch_neighbors(&self) {
        let Some(lib) = &self.lib else { return };
        let n = self.cfg.look_ahead.max(1);
        let total = lib.pages.len();
        let mut keys: Vec<PageKey> = vec![self.cur_key()];
        for d in 1..=n + 1 {
            if self.current + d < total {
                keys.push((self.current + d, 0));
            }
        }
        for d in 1..=2 {
            if self.current >= d {
                keys.push((self.current - d, 0));
            }
        }
        self.cache.schedule(lib, &keys, 2);
    }

    /// Page indices whose decoded data / textures are worth keeping around.
    pub(crate) fn window_contains(&self, idx: usize) -> bool {
        let n = self.cfg.look_ahead.max(1) + 1;
        idx + 2 >= self.current && idx <= self.current + n
    }

    pub(crate) fn load_info(&mut self) {
        let Some(lib) = &self.lib else { return };
        let Some(page) = lib.pages.get(self.current) else { return };
        let unit = &lib.units[page.unit];
        let key = self.cur_key();
        let path = unit.path.clone();
        let is_archive = matches!(unit.kind, UnitKind::Archive { .. });
        let entry = page.entry.clone().unwrap_or_default();
        let tx = self.info_tx.clone();
        let unit_size = unit.size;
        let display_path = page.display_path.clone();
        let mut info = ImageInfo::default();
        info.file_name = display_path.clone();
        info.path = display_path;
        info.file_size = unit_size;
        info.full_path = self.full_path();
        info.index = Some((self.current + 1, lib.pages.len()));
        if let Some(lp) = self.cache.peek(self.cur_key()) {
            if lp.decoded.page_count > 1 {
                info.subpage = Some((self.sub + 1, lp.decoded.page_count));
            }
            info.width = lp.decoded.width;
            info.height = lp.decoded.height;
            info.bit_depth = "8-bit".into();
            info.color_space = if lp.decoded.has_alpha { "RGBA".into() } else { "sRGB".into() };
        }
        self.info = Some(info);
        self.info_pending = Some(key);
        std::thread::spawn(move || {
            let bytes = if is_archive {
                crate::archive::read_entry(&path, &entry).unwrap_or_default()
            } else {
                std::fs::read(&path).unwrap_or_default()
            };
            let _ = tx.send((key, bytes));
        });
    }

    /// Make sure the current page is queued for background decoding.
    pub(crate) fn ensure_current_loaded(&mut self) {
        if self.lib.is_none() {
            return;
        }
        let key = self.cur_key();
        if self.cache.peek(key).is_none() && self.cache.error(key).is_none() && !self.cache.is_pending(key) {
            self.prefetch_neighbors();
        }
    }

    pub(crate) fn apply_config(&mut self) {
        self.cache.set_limit(self.cfg.cache_memory_mb.max(32) * 1024 * 1024);
        archive::set_temp_base(self.cfg.temp_dir.clone());
        if self.cfg.single_instance && self.inbox.is_none() {
            self.inbox = crate::instance::listen();
            self.repaint_hooked = false;
        }
        let _ = self.cfg.save();
    }

    pub(crate) fn close_current(&mut self) {
        self.lib = None;
        self.cache.clear();
        self.clear_textures();
        self.thumbs.clear();
        self.current = 0;
        self.info = None;
        self.stop_slideshow();
        self.reset_view();
    }

    pub(crate) fn handle_dropped_files(&mut self, ctx: &Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !dropped.is_empty() {
            self.open_paths(&dropped, false);
        }
    }
}
