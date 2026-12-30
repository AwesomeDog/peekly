//! Navigation and reading controls: paging, boundaries, zoom, transforms and slideshow.

use super::*;
use crate::app::viewer::oriented_size;
use crate::config::BoundaryAction;
use crate::library::{self, UnitKind};
use egui::{Context, Vec2, ViewportCommand};
use std::time::Instant;

impl App {
    pub(crate) fn spread_pair(&self) -> (usize, usize) {
        if self.spread == SpreadMode::Single {
            return (self.current, self.current);
        }
        let Some(lib) = &self.lib else { return (self.current, self.current) };
        let n = lib.pages.len();
        if self.current >= n {
            return (self.current, self.current);
        }
        if self.is_wide(self.current) {
            return (self.current, self.current);
        }
        // Cover offset: the first page of each folder / archive stands alone.
        if self.cfg.double_page_cover_offset && library::first_page_of_unit(lib, lib.pages[self.current].unit) == Some(self.current) {
            return (self.current, self.current);
        }
        if self.current + 1 < n
            && lib.pages[self.current + 1].unit == lib.pages[self.current].unit
            && !self.is_wide(self.current + 1)
        {
            return (self.current, self.current + 1);
        }
        (self.current, self.current)
    }

    pub(crate) fn is_wide(&self, idx: usize) -> bool {
        let Some(lp) = self.cache.peek(self.key_of(idx)) else { return false };
        let (w, h) = oriented_size(&lp.decoded, 0, self.cfg.exif_auto_orient);
        w > h
    }

    pub(crate) fn goto(&mut self, idx: usize) {
        let n = self.page_count();
        if n == 0 {
            return;
        }
        let idx = idx.min(n - 1);
        if idx == self.current {
            return;
        }
        self.current = idx;
        self.after_navigate();
    }

    pub(crate) fn next(&mut self) {
        let n = self.page_count();
        if n == 0 {
            return;
        }
        let (_, second) = self.spread_pair();
        if second + 1 < n {
            self.goto(second + 1);
        } else {
            self.boundary(true);
        }
    }

    pub(crate) fn prev(&mut self) {
        let n = self.page_count();
        if n == 0 {
            return;
        }
        let (first, second) = self.spread_pair();
        let step = if second > first { 2 } else { 1 };
        if first > 0 {
            self.goto(first.saturating_sub(step));
        } else {
            self.boundary(false);
        }
    }

    pub(crate) fn next_of_reading_order(&mut self) {
        // Reading-direction-aware paging for left/right arrow keys.
        match self.spread {
            SpreadMode::Single => {
                if self.cfg.use_left_key_to_go_next_when_single {
                    self.prev();
                } else {
                    self.next();
                }
            }
            SpreadMode::RightToLeft => self.next(),
            SpreadMode::LeftToRight => self.prev(),
        }
    }

    pub(crate) fn prev_of_reading_order(&mut self) {
        match self.spread {
            SpreadMode::Single => {
                if self.cfg.use_left_key_to_go_next_when_single {
                    self.next();
                } else {
                    self.prev();
                }
            }
            SpreadMode::RightToLeft => self.prev(),
            SpreadMode::LeftToRight => self.next(),
        }
    }

    pub(crate) fn boundary(&mut self, forward: bool) {
        let Some(lib) = &self.lib else { return };
        let Some(page) = lib.pages.get(self.current) else { return };
        let unit = page.unit;
        let is_archive = matches!(lib.units[unit].kind, UnitKind::Archive { .. });
        let action = if is_archive { self.cfg.boundary_archive_action } else { self.cfg.boundary_folder_action };
        match action {
            BoundaryAction::Loop => {
                let target = if forward { 0 } else { lib.pages.len().saturating_sub(1) };
                self.goto(target);
            }
            BoundaryAction::NextUnit => {
                if !self.jump_unit(forward) {
                    let n = self.page_count();
                    self.goto(if forward { 0 } else { n.saturating_sub(1) });
                }
            }
            BoundaryAction::Ask => {
                self.dialog = Dialog::BoundaryAsk { next: forward };
            }
        }
    }

    /// Jump to the first page of the previous / next folder or archive: first within
    /// the current list, then among the siblings in the parent directory on disk.
    pub(crate) fn jump_unit(&mut self, forward: bool) -> bool {
        let Some(lib) = &self.lib else { return false };
        let Some(page) = lib.pages.get(self.current) else { return false };
        if let Some(p) = library::sibling_in_list(lib, self.current, forward) {
            self.goto(p);
            return true;
        }
        let container = library::container_of(&lib.units[page.unit]);
        match library::sibling_on_disk(&container, forward, &self.cfg) {
            Some(target) => {
                self.open_paths(&[target], false);
                true
            }
            None => false,
        }
    }

    /// Alt+PgUp / Alt+PgDn: inner pages of a multi-page file, independent of paging.
    pub(crate) fn subpage(&mut self, forward: bool) {
        let count = self.cache.peek(self.cur_key()).map(|lp| lp.decoded.page_count).unwrap_or(1);
        if count <= 1 {
            return;
        }
        let next = if forward { (self.sub + 1).min(count - 1) } else { self.sub.saturating_sub(1) };
        if next == self.sub {
            return;
        }
        self.sub = next;
        self.frame_idx = 0;
        self.info = None;
        self.last_meshes.clear();
        self.prefetch_neighbors();
    }

    pub(crate) fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(0.05, 32.0);
    }

    pub(crate) fn zoom_in(&mut self) {
        let f = self.cfg.zoom_step.max(1.01);
        self.zoom_by(f);
    }

    pub(crate) fn zoom_out(&mut self) {
        let f = self.cfg.zoom_step.max(1.01);
        self.zoom_by(1.0 / f);
    }

    pub(crate) fn set_zoom_mode(&mut self, m: ZoomMode) {
        self.zoom_mode = m;
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
        self.align_top = true;
    }

    pub(crate) fn rotate(&mut self, quarter_turns: i32) {
        self.rotation = (self.rotation + quarter_turns).rem_euclid(4);
        self.pan = Vec2::ZERO;
    }

    pub(crate) fn reset_transform(&mut self) {
        self.rotation = 0;
        self.pan = Vec2::ZERO;
        self.flip_h = false;
        self.flip_v = false;
        self.set_zoom_mode(ZoomMode::FitWindow);
    }

    pub(crate) fn step_frame(&mut self, forward: bool) {
        let Some(lp) = self.cache.peek(self.cur_key()) else { return };
        let n = lp.decoded.frames.len();
        if n <= 1 {
            return;
        }
        if forward {
            self.frame_idx = (self.frame_idx + 1) % n;
        } else {
            self.frame_idx = (self.frame_idx + n - 1) % n;
        }
    }

    pub(crate) fn start_slideshow(&mut self, secs: f32) {
        self.slideshow = Some(secs.clamp(SLIDESHOW_MIN, SLIDESHOW_MAX));
        self.slideshow_last = Instant::now();
    }

    pub(crate) fn stop_slideshow(&mut self) {
        self.slideshow = None;
    }

    pub(crate) fn toggle_autoscroll(&mut self) {
        if self.slideshow.is_some() {
            self.stop_slideshow();
        } else {
            let s = self.auto_interval;
            self.start_slideshow(s);
        }
    }

    pub(crate) fn set_spread(&mut self, mode: SpreadMode) {
        self.spread = mode;
    }

    pub(crate) fn toggle_fullscreen(&mut self, ctx: &Context) {
        self.window_fullscreen = !self.window_fullscreen;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.window_fullscreen));
    }

    pub(crate) fn toggle_always_on_top(&mut self, ctx: &Context) {
        self.always_on_top = !self.always_on_top;
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if self.always_on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        }));
    }

    pub(crate) fn sort_by(&mut self, key: crate::library::SortKey, desc: bool) {
        let Some(lib) = &mut self.lib else { return };
        let current_page = lib.pages.get(self.current).map(|p| (lib.units[p.unit].path.clone(), p.entry.clone()));
        library::sort_pages(lib, key, desc);
        if let Some((path, entry)) = current_page {
            if let Some(pos) = lib.pages.iter().position(|p| lib.units[p.unit].path == path && p.entry == entry) {
                self.current = pos;
            }
        }
        // Cached pages and textures are keyed by page index, which just changed.
        let sub = self.sub;
        self.cache.clear();
        self.clear_textures();
        self.thumbs.clear();
        self.after_navigate();
        self.sub = sub;
        self.prefetch_neighbors();
    }
}
