//! Sidebar: page list and folder picker.

use super::*;
use crate::icons::paint_icon;
use egui::{Align, Align2, Color32, Context, Frame, Pos2, Rect, RichText, Sense, Vec2};

impl App {
    pub(crate) fn draw_sidebar(&mut self, ctx: &Context, screen: Rect) {
        if !self.show_sidebar {
            return;
        }
        let side_w = 220.0f32;
        let mut pick: Option<usize> = None;
        let mut pick_folder = false;
        egui::Area::new(egui::Id::unique("sidebar_panel"))
            .fixed_pos(screen.min)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                Frame::new().fill(Color32::from_rgb(30, 30, 30)).show(ui, |ui| {
                    ui.set_width(side_w);
                    ui.set_min_height(screen.height());
                    // Header: height 48, Color.secondary.opacity(0.1), folder button trailing padding 10.
                    let (hr, _) = ui.allocate_exact_size(Vec2::new(side_w, 48.0), Sense::hover());
                    ui.painter().rect_filled(hr, 0.0, Color32::from_rgba_unmultiplied(142, 142, 147, 26));
                    let btn = Rect::from_center_size(Pos2::new(hr.max.x - 10.0 - 12.0, hr.center().y), Vec2::splat(24.0));
                    let bresp = ui.interact(btn, egui::Id::unique("sidebar_folder_btn"), Sense::click());
                    let fg = ui.visuals().text_color();
                    paint_icon(ui.painter(), Rect::from_center_size(btn.center(), Vec2::splat(20.0)), "folder", if bresp.hovered() { Color32::WHITE } else { fg });
                    if bresp.clicked() {
                        pick_folder = true;
                    }
                    if self.lib.is_none() {
                        ui.add_space(120.0);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new("Please select a folder").color(Color32::from_gray(150)));
                            ui.add_space(10.0);
                            if ui.button("Select").clicked() {
                                pick_folder = true;
                            }
                        });
                        ui.add_space(40.0);
                        return;
                    }
                    let current = self.current;
                    let rows: Vec<String> = self
                        .lib
                        .as_ref()
                        .map(|l| l.pages.iter().map(|p| sidebar_name(&p.display_path)).collect())
                        .unwrap_or_default();
                    egui::ScrollArea::vertical()
                        .id_salt("sidebar_scroll")
                        .auto_shrink([false, false])
                        .max_height(screen.height() - 48.0)
                        .show(ui, |ui| {
                            for (i, name) in rows.iter().enumerate() {
                                let (row, resp) = ui.allocate_exact_size(Vec2::new(side_w, 26.0), Sense::click());
                                if i == current {
                                    ui.painter().rect_filled(row, 5.0, Color32::from_rgb(10, 132, 255));
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(row, 5.0, Color32::from_white_alpha(14));
                                }
                                paint_icon(ui.painter(), Rect::from_center_size(Pos2::new(row.min.x + 16.0, row.center().y), Vec2::splat(16.0)), "photo", if i == current { Color32::WHITE } else { Color32::from_gray(150) });
                                let color = if i == current { Color32::WHITE } else { Color32::from_gray(220) };
                                ui.painter().text(Pos2::new(row.min.x + 32.0, row.center().y), Align2::LEFT_CENTER, truncate_middle(name, 28), egui::FontId::proportional(13.0), color);
                                if resp.clicked() {
                                    pick = Some(i);
                                }
                                if self.sidebar_scroll_to == Some(i) {
                                    ui.scroll_to_rect(row, Some(Align::Center));
                                }
                            }
                        });
                });
            });
        self.sidebar_scroll_to = None;
        if let Some(i) = pick {
            self.goto(i);
        }
        if pick_folder {
            if let Some(p) = rfd::FileDialog::new().pick_file() {
                self.open_paths(&[p], false);
            }
        }
    }
}

pub fn sidebar_name(display_path: &str) -> String {
    match display_path.rfind('\\') {
        Some(i) => display_path[i + 1..].to_string(),
        None => display_path.to_string(),
    }
}

pub fn truncate_middle(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        return s.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let head = keep / 2;
    let tail = keep - head;
    let h: String = chars[..head].iter().collect();
    let t: String = chars[chars.len() - tail..].iter().collect();
    format!("{h}…{t}")
}
