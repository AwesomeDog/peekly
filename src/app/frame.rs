//! Frame loop: per-tick state updates, the eframe entry point and status messages.

use super::*;
use crate::app::viewer::draw_edge_arrows;
use crate::cache::LoadError;
use crate::exifinfo;
use egui::{Align2, Color32, Context, CursorIcon, Frame, RichText, Sense, Ui, ViewportCommand};
use std::time::{Duration, Instant};

impl App {
    pub(crate) fn tick(&mut self, ctx: &Context) {
        if let Some(t) = self.status_until {
            if Instant::now() > t {
                self.status.clear();
                self.status_until = None;
            }
        }
        if let Some(p) = self.clipboard_text.take() {
            ctx.copy_text(p);
            self.set_status_msg("Path copied".into());
        }
        if !self.repaint_hooked {
            self.repaint_hooked = true;
            let c = ctx.clone();
            self.cache.set_waker(move || c.request_repaint());
            if let Some(inbox) = &self.inbox {
                inbox.set_ctx(ctx.clone());
            }
        }
        let forwarded = self.inbox.as_ref().map(|i| i.take()).unwrap_or_default();
        if let Some(paths) = forwarded.into_iter().last() {
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            if !paths.is_empty() {
                self.open_paths(&paths, false);
            }
        }
        // A page that turned out to need a password while loading.
        if self.dialog == Dialog::None {
            if let Some(LoadError::Locked(e)) = self.cache.error(self.cur_key()) {
                self.ask_password(e);
            }
        }
        self.tex_tick += 1;
        if let Some(p) = ctx.input(|i| i.pointer.latest_pos()) {
            if self.last_pointer.map(|lp| (lp - p).length() > 2.0).unwrap_or(false) {
                self.last_mouse_move = Instant::now();
            }
            self.last_pointer = Some(p);
        }
        if let Some(interval) = self.slideshow {
            if self.lib.is_some() && self.dialog == Dialog::None {
                let now = Instant::now();
                if now.duration_since(self.slideshow_last).as_secs_f32() >= interval {
                    self.slideshow_last = now;
                    let n = self.page_count();
                    if n > 0 {
                        if self.slideshow_random {
                            self.rng = self.rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                            let target = ((self.rng >> 33) as usize) % n;
                            if target != self.current { self.goto(target); }
                        } else if self.current + 1 < n {
                            self.goto(self.current + 1);
                        } else if self.slideshow_loop {
                            self.goto(0);
                        } else {
                            self.stop_slideshow();
                        }
                    }
                }
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        self.cache.poll();
        while let Ok((key, bytes)) = self.info_rx.try_recv() {
            if Some(key) == self.info_pending {
                self.info_pending = None;
                if let Some(info) = &mut self.info {
                    if !bytes.is_empty() {
                        info.file_size = bytes.len() as u64;
                        let raw = (info.width as f64) * (info.height as f64) * 4.0;
                        info.compression_ratio = Some(raw / info.file_size as f64);
                        exifinfo::read_info(&bytes, info);
                    }
                }
            }
            ctx.request_repaint();
        }
        if self.info_pending.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        // Bottom bar appears when the cursor is in the bottom 100px; top bar for the
        // first 2 seconds after launch, then only when the cursor is in the top 100px.
        let elapsed = self.started_at.elapsed();
        let hover = ctx.pointer_hover_pos();
        let screen = ctx.content_rect();
        let (top_hover, bottom_hover) = if let Some(p) = hover {
            (p.y < screen.min.y + 100.0, p.y > screen.max.y - 100.0)
        } else {
            (false, false)
        };
        let initial_top = elapsed < Duration::from_secs(2) && self.lib.is_some();
        // During a slideshow, moving the mouse brings the bars and the cursor back briefly.
        let mouse_awake = self.slideshow.is_some() && self.last_mouse_move.elapsed() < Duration::from_secs(2);
        let show_top = (self.cfg.show_top_bar && (top_hover || initial_top || mouse_awake)) || self.top_locked;
        let show_bottom = (self.cfg.show_bottom_bar && (bottom_hover || initial_top || mouse_awake)) || self.bottom_locked;
        if show_top != self.show_top || show_bottom != self.show_bottom {
            self.show_top = show_top;
            self.show_bottom = show_bottom;
            ctx.request_repaint();
        }
        if elapsed < Duration::from_secs(2) {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if self.slideshow.is_some() && !top_hover && !bottom_hover && !mouse_awake {
            ctx.set_cursor_icon(CursorIcon::None);
        }
        if mouse_awake {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        if self.slideshow.is_some() || (self.anim_playing && self.cache.peek(self.cur_key()).map(|l| l.decoded.is_animated).unwrap_or(false)) {
            ctx.request_repaint();
        }
    }

    pub(crate) fn set_status_msg(&mut self, msg: String) {
        self.status = msg;
        self.status_until = Some(Instant::now() + Duration::from_secs(4));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.hover_tip = None;
        self.tick(&ctx);
        let screen = ctx.content_rect();
        if self.dialog == Dialog::None {
            self.handle_keys(&ctx);
            self.handle_mouse(&ctx, screen);
        }
        self.handle_dropped_files(&ctx);

        let bg = self.background_color();
        egui::CentralPanel::no_frame().frame(Frame::new().fill(bg)).show(ui, |ui| {
            let rect = ui.max_rect();
            let resp = ui.allocate_rect(rect, Sense::click_and_drag());
            let clicked = resp.clicked();
            let click_pos = resp.interact_pointer_pos();
            let dragged = resp.dragged();
            let drag_delta = resp.drag_delta();
            let double = resp.double_clicked();
            self.draw_viewer(&ctx, ui, rect);
            draw_edge_arrows(&ctx, &ui.painter_at(rect), rect, self.lib.is_some() && self.dialog == Dialog::None);
            if dragged {
                if self.view_overflow.x > 0.5 || self.view_overflow.y > 0.5 {
                    self.pan += drag_delta;
                } else if !self.show_top && !self.show_bottom {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
            }
            if double {
                self.toggle_fullscreen(&ctx);
            }
            if clicked {
                if let Some(pos) = click_pos {
                    let w = rect.width();
                    if pos.x < w * 0.15 {
                        if self.spread == SpreadMode::RightToLeft { self.next(); } else { self.prev(); }
                    } else if pos.x > w * 0.85 {
                        if self.spread == SpreadMode::RightToLeft { self.prev(); } else { self.next(); }
                    }
                }
            }
            self.draw_context_menu(&ctx, &resp);
        });

        self.draw_sidebar(&ctx, screen);
        self.draw_bottom_bar(&ctx, screen);
        self.draw_info_panel(&ctx);
        self.draw_help(&ctx);
        self.draw_dialogs(&ctx);
        self.draw_tooltip(&ctx);

        if !self.status.is_empty() {
            egui::Area::new(egui::Id::unique("toast")).anchor(Align2::CENTER_BOTTOM, [0.0, -72.0]).order(egui::Order::Tooltip).show(&ctx, |ui| {
                Frame::new().fill(Color32::from_black_alpha(178)).corner_radius(4).inner_margin(egui::Margin::symmetric(8, 5)).show(ui, |ui| {
                    ui.label(RichText::new(&self.status).size(12.0).color(Color32::WHITE));
                });
            });
        }

        self.evict_textures();
        let title = self.window_title();
        ctx.send_viewport_cmd(ViewportCommand::Title(title));
    }
}

pub(crate) fn set_status(status: &mut String, until: &mut Option<Instant>, msg: String) {
    *status = msg;
    *until = Some(Instant::now() + Duration::from_secs(4));
}
