//! Overlay UI: info panel, shortcuts help, tooltips and context menu.

use super::*;
use crate::exifinfo;
use egui::{Align2, Color32, Context, Frame, Pos2, Response, RichText, Ui, ViewportCommand};

impl App {
    pub(crate) fn draw_info_panel(&mut self, ctx: &Context) {
        if !self.show_exif {
            return;
        }
        // (Re)load once the decoded size is known.
        if self.info.as_ref().map(|i| i.width == 0 && self.cache.peek(self.cur_key()).is_some()).unwrap_or(true) {
            self.load_info();
        }
        let mut open_map: Option<String> = None;
        egui::Window::new("Info").anchor(Align2::RIGHT_TOP, [-12.0, 64.0]).collapsible(false).resizable(false).show(ctx, |ui| {
            if let Some(info) = &self.info {
                egui::Grid::new("info_grid").num_columns(2).show(ui, |ui| {
                    let row = |ui: &mut Ui, k: &str, v: String| {
                        ui.label(RichText::new(k).color(Color32::GRAY));
                        ui.label(v);
                        ui.end_row();
                    };
                    if let Some((i, n)) = info.index { row(ui, "Index", format!("{i} / {n}")); }
                    if let Some((i, n)) = info.subpage { row(ui, "Page", format!("{i} / {n}")); }
                    row(ui, "File", info.file_name.clone());
                    row(ui, "Path", info.full_path.clone());
                    if info.width > 0 { row(ui, "Size", format!("{} × {}", info.width, info.height)); }
                    row(ui, "Bytes", format_bytes(info.file_size));
                    if !info.color_space.is_empty() { row(ui, "Color", info.color_space.clone()); }
                    if let Some(r) = info.compression_ratio { row(ui, "Compression", format!("{:.2}x", r)); }
                    if let Some(v) = &info.camera_make { row(ui, "Make", v.clone()); }
                    if let Some(v) = &info.camera_model { row(ui, "Model", v.clone()); }
                    if let Some(v) = &info.aperture { row(ui, "Aperture", v.clone()); }
                    if let Some(v) = &info.shutter { row(ui, "Shutter", v.clone()); }
                    if let Some(v) = &info.iso { row(ui, "ISO", v.clone()); }
                    if let Some(v) = &info.focal_length { row(ui, "Focal", v.clone()); }
                    if let Some(v) = &info.taken_at { row(ui, "Taken", v.clone()); }
                    if let Some((lat, lon)) = info.gps { row(ui, "GPS", format!("{lat:.5}, {lon:.5}")); }
                });
                if let Some(url) = info.map_url() {
                    if ui.button("Open in map").clicked() { open_map = Some(url); }
                }
            }
        });
        if let Some(u) = open_map { exifinfo::open_url(&u); }
    }

    pub(crate) fn draw_help(&mut self, ctx: &Context) {
        if !self.show_help {
            return;
        }
        egui::Window::new("Shortcuts").collapsible(true).default_width(560.0).show(ctx, |ui| {            ui.label(HELP_TEXT);
        });
    }

    pub(crate) fn draw_tooltip(&mut self, ctx: &Context) {
        let Some((rect, text)) = self.hover_tip.take() else { return };
        // InstantTooltip: 12pt, padding 6, bg black 0.7, white, radius 4, 24px away from the bar.
        let above = rect.center().y > ctx.content_rect().center().y;
        let pos = Pos2::new(rect.center().x, if above { rect.min.y - 24.0 } else { rect.max.y + 24.0 });
        egui::Area::new(egui::Id::unique("instant_tooltip"))
            .fixed_pos(pos)
            .pivot(Align2::CENTER_CENTER)
            .order(egui::Order::Tooltip)
            .interactable(false)
            .show(ctx, |ui| {
                Frame::new().fill(Color32::from_black_alpha(178)).corner_radius(4).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
                    ui.label(RichText::new(text).size(12.0).color(Color32::WHITE));
                });
            });
    }

    pub(crate) fn draw_context_menu(&mut self, ctx: &Context, response: &Response) {
        let mut action: Option<&'static str> = None;
        let mut zoom_pick: Option<ZoomMode> = None;
        response.context_menu(|ui| {
            let row = |ui: &mut Ui, text: &str, shortcut: &str| -> bool { ui.button(format!("{text}    {shortcut}")).clicked() };
            if row(ui, "Open", "Ctrl+O") { action = Some("open"); ui.close(); }
            if row(ui, "Show in File Manager", "Ctrl+Enter") { action = Some("reveal"); ui.close(); }
            if row(ui, "Go to Page...", "Ctrl+G") { action = Some("picker"); ui.close(); }
            ui.separator();
            if row(ui, "Single Page View", "Ctrl+1") { action = Some("single"); ui.close(); }
            if row(ui, "Spread View (Right to Left)", "Ctrl+2") { action = Some("rtl"); ui.close(); }
            if row(ui, "Spread View (Left to Right)", "Ctrl+3") { action = Some("ltr"); ui.close(); }
            ui.separator();
            if row(ui, "Settings", "Ctrl+,") { action = Some("settings"); ui.close(); }
            ui.separator();
            let bm = self.is_current_bookmarked();
            if row(ui, if bm { "Remove Bookmark" } else { "Add Bookmark" }, "Ctrl+B") { action = Some("bookmark"); ui.close(); }
            if row(ui, "Next Bookmark", "Ctrl+]") { action = Some("nextbm"); ui.close(); }
            if row(ui, "Previous Bookmark", "Ctrl+[") { action = Some("prevbm"); ui.close(); }
            if row(ui, "Edit Bookmark...", "F3") { action = Some("bmedit"); ui.close(); }
            if row(ui, "Show Bookmark List", "Ctrl+E") { action = Some("bmlist"); ui.close(); }
            ui.separator();
            if row(ui, "Rotate 90 Degrees", "Ctrl+R") { action = Some("rotcw"); ui.close(); }
            if row(ui, "Rotate 90 Degrees Counterclockwise", "Ctrl+L") { action = Some("rotccw"); ui.close(); }
            if ui.button("Rotate 180 Degrees").clicked() { action = Some("rot180"); ui.close(); }
            if row(ui, "Flip Horizontal", "Ctrl+M") { action = Some("fliph"); ui.close(); }
            if row(ui, "Flip Vertical", "Ctrl+F") { action = Some("flipv"); ui.close(); }
            ui.separator();
            if row(ui, "Zoom In", "Ctrl++") { action = Some("zoomin"); ui.close(); }
            if row(ui, "Zoom Out", "Ctrl+-") { action = Some("zoomout"); ui.close(); }
            if row(ui, "Reset Zoom", "Alt+Up") { action = Some("resetzoom"); ui.close(); }
            ui.menu_button("Zoom Mode", |ui| {
                for (m, name, key) in [(ZoomMode::Actual, "Actual Size (100%)", "0"), (ZoomMode::FitWindow, "Fit Window", "9"), (ZoomMode::FitWidth, "Fit Width", "8"), (ZoomMode::FitHeight, "Fit Height", ""), (ZoomMode::ShrinkOnly, "Shrink Large Images Only", "")] {
                    let label = format!("{}{name}    {key}", if self.zoom_mode == m { "✓ " } else { "" });
                    if ui.button(label).clicked() { zoom_pick = Some(m); ui.close(); }
                }
            });
            ui.separator();
            ui.menu_button("Sort by", |ui| {
                for (k, name) in [(crate::library::SortKey::Name, "Name"), (crate::library::SortKey::Modified, "Modified"), (crate::library::SortKey::Size, "Size"), (crate::library::SortKey::Type, "Type")] {
                    if ui.button(format!("{name} ↑")).clicked() { self.sort_by(k, false); ui.close(); }
                    if ui.button(format!("{name} ↓")).clicked() { self.sort_by(k, true); ui.close(); }
                }
            });
            ui.separator();
            if ui.button("Rename...").clicked() { action = Some("rename"); ui.close(); }
            if ui.button("Move to Trash").clicked() { action = Some("trash"); ui.close(); }
            if ui.button("Delete Permanently...").clicked() { action = Some("delete"); ui.close(); }
            ui.separator();
            if self.slideshow.is_some() {
                if ui.button("Stop Auto Page Turn").clicked() { action = Some("stopss"); ui.close(); }
            } else if ui.button("Start Auto Page Turn").clicked() { action = Some("startss"); ui.close(); }
            if ui.button("Info Panel (EXIF)").clicked() { action = Some("info"); ui.close(); }
            if ui.button("Close Current File").clicked() { action = Some("close"); ui.close(); }
            if ui.button("Quit").clicked() { action = Some("quit"); ui.close(); }
        });
        if let Some(m) = zoom_pick {
            self.set_zoom_mode(m);
        }
        if let Some(a) = action {
            match a {
                "picker" => self.open_image_picker(),
                "bmedit" => self.open_bookmark_edit(None),
                "rot180" => self.rotate(2),
                "fliph" => self.flip_h = !self.flip_h,
                "flipv" => self.flip_v = !self.flip_v,
                "open" => self.open_file_dialog(),
                "reveal" => self.reveal_current(),
                "single" => self.spread = SpreadMode::Single,
                "rtl" => self.spread = SpreadMode::RightToLeft,
                "ltr" => self.spread = SpreadMode::LeftToRight,
                "settings" => { self.settings_tab = 0; self.dialog = Dialog::Settings; }
                "bookmark" => self.toggle_bookmark(),
                "nextbm" => self.goto_next_bookmark(),
                "prevbm" => self.goto_prev_bookmark(),
                "bmlist" => self.dialog = Dialog::BookmarksList,
                "rotcw" => self.rotate(1),
                "rotccw" => self.rotate(3),
                "zoomin" => self.zoom_in(),
                "zoomout" => self.zoom_out(),
                "resetzoom" => self.set_zoom_mode(ZoomMode::FitWindow),
                "rename" => {
                    let name = self.lib.as_ref().and_then(|l| l.pages.get(self.current).and_then(|p| l.units.get(p.unit))).and_then(|u| u.path.file_name().map(|s| s.to_string_lossy().to_string())).unwrap_or_default();
                    self.dialog_buf = name;
                    self.dialog = Dialog::Rename;
                }
                "trash" => self.trash_current(),
                "delete" => { self.pending_delete = self.current_file_path(); self.dialog = Dialog::ConfirmPermanentDelete; }
                "startss" => { let s = self.auto_interval; self.start_slideshow(s); }
                "stopss" => self.stop_slideshow(),
                "info" => { self.show_exif = !self.show_exif; if self.show_exif { self.load_info(); } }
                "close" => self.close_current(),
                "quit" => ctx.send_viewport_cmd(ViewportCommand::Close),
                _ => {}
            }
        }
    }
}

const HELP_TEXT: &str = "Navigation: PgDn/Down next; PgUp/Up prev; Left/Right follow reading direction; Space/Backspace next/prev; Home/End first/last
Ctrl+PgDn / Ctrl+PgUp: +/-10; [ / ]: sibling folder or archive; Alt+PgUp / Alt+PgDn: sub-page of multi-page file
Zoom: + / - and Ctrl+wheel; 0, * or Ctrl+middle click: actual size; 9 or 1: fit window; 8: fit width; Ctrl+G: go to page
Fullscreen: Alt+Enter / N / F11 / middle click; Ctrl+A: always on top
Spread: 7 L->R, 6 R->L, 2 toggle
Transform: Ctrl+R or Alt+Right rotate CW; Ctrl+L or Alt+Left CCW; 180 degrees from the context menu; Ctrl+M flip H; Ctrl+F flip V; Alt+Up reset
Animation: P play/pause; , / . step frame
Files: F2 or Ctrl+O open; F open folder; F4 close; Ctrl+C copy image; Ctrl+Alt+Shift+C copy path
Delete: move to trash; Shift+Delete: permanent delete; Ctrl+Enter: reveal in file manager; B or Ctrl+B: toggle bookmark; F3: edit bookmark
Ctrl+E bookmarks list; Ctrl+] next bookmark; Ctrl+[ previous bookmark
Tab: info panel; Ctrl+1..9: start auto page turn; Ctrl+0: stop; Alt+T: alpha toggle; backtick: lock top bar; Shift+backtick: lock bottom bar
F5 or Ctrl+, : settings; Esc / X / Ctrl+W: quit";

fn format_bytes(b: u64) -> String {
    if b < 1024 {
        format!("{b} B")
    } else if b < 1024 * 1024 {
        format!("{:.1} KB", b as f64 / 1024.0)
    } else if b < 1024 * 1024 * 1024 {
        format!("{:.2} MB", b as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", b as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}
