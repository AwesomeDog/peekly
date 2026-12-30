//! Settings sheet: General / Appearance / Reading tabs.

use super::*;
use crate::config::{BoundaryAction, Config, ResampleFilter, TransparentBackground};
use egui::{Align, Align2, Color32, Context, Layout, RichText, Vec2};
use std::path::PathBuf;

impl App {
    pub(crate) fn draw_settings(&mut self, ctx: &Context) {
        // Settings sheet: 500x400 with General / Appearance / Reading tabs.
        let mut open = true;
        let mut changed = false;
        let win = egui::Window::new("SettingsSheet")
            .title_bar(false)
            .fixed_size(Vec2::new(500.0, 400.0))
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0]);
        win.show(ctx, |ui| {
                ui.set_width(500.0);
                ui.set_height(400.0);
                ui.horizontal(|ui| {
                    for (i, name) in ["General", "Appearance", "Reading"].iter().enumerate() {
                        let selected = self.settings_tab == i;
                        let btn = egui::Button::new(RichText::new(*name).color(if selected { Color32::WHITE } else { Color32::from_gray(170) }))
                            .fill(if selected { Color32::from_rgb(60, 60, 64) } else { Color32::TRANSPARENT })
                            .corner_radius(6.0);
                        if ui.add(btn).clicked() {
                            self.settings_tab = i;
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Done").clicked() { open = false; }
                    });
                });
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.settings_tab {
                    0 => changed |= self.settings_general(ui),
                    1 => changed |= self.settings_appearance(ui),
                    _ => changed |= self.settings_reading(ui),
                });
            });
        if changed {
            self.apply_config();
        }
        if !open {
            self.dialog = Dialog::None;
        }
    }

    fn settings_general(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.add_space(8.0);
        ui.label("General");
        ui.add_space(6.0);
        ui.label("Configuration file");
        ui.label(RichText::new(crate::config::config_path().to_string_lossy().to_string()).color(Color32::from_gray(150)));
        ui.add_space(10.0);
        changed |= ui.checkbox(&mut self.cfg.single_instance, "Disallow multiple instances").changed();
        ui.add_space(10.0);
        egui::Grid::new("general_grid").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            for (label, id, value) in [
                ("At the end of a folder", "bf", &mut self.cfg.boundary_folder_action),
                ("At the end of an archive", "ba", &mut self.cfg.boundary_archive_action),
            ] {
                ui.label(label);
                egui::ComboBox::from_id_salt(id).selected_text(boundary_name(*value)).show_ui(ui, |ui| {
                    for v in [BoundaryAction::Ask, BoundaryAction::Loop, BoundaryAction::NextUnit] {
                        if ui.selectable_value(value, v, boundary_name(v)).changed() { changed = true; }
                    }
                });
                ui.end_row();
            }
            ui.label("Nested archive levels");
            changed |= ui.add(egui::DragValue::new(&mut self.cfg.max_levels).range(1..=64)).changed();
            ui.end_row();
            ui.label("Temporary folder");
            ui.horizontal(|ui| {
                let hint = std::env::temp_dir().to_string_lossy().to_string();
                if ui.add(egui::TextEdit::singleline(&mut self.temp_buf).hint_text(hint).desired_width(180.0)).changed() {
                    let t = self.temp_buf.trim();
                    self.cfg.temp_dir = if t.is_empty() { None } else { Some(PathBuf::from(t)) };
                    changed = true;
                }
                if ui.button("Browse…").clicked() {
                    if let Some(d) = rfd::FileDialog::new().pick_folder() {
                        self.temp_buf = d.to_string_lossy().to_string();
                        self.cfg.temp_dir = Some(d);
                        changed = true;
                    }
                }
                if ui.button("Default").clicked() {
                    self.temp_buf.clear();
                    self.cfg.temp_dir = None;
                    changed = true;
                }
            });
            ui.end_row();
            ui.label("Preload pages ahead");
            changed |= ui.add(egui::DragValue::new(&mut self.cfg.look_ahead).range(1..=32)).changed();
            ui.end_row();
            ui.label("Memory limit (MB)");
            changed |= ui.add(egui::DragValue::new(&mut self.cfg.cache_memory_mb).range(64..=65536).speed(16)).changed();
            ui.end_row();
        });
        ui.add_space(14.0);
        if ui.button("Reset Settings").clicked() {
            let bgc = self.cfg.background_color;
            let cbc = self.cfg.control_bar_color;
            self.cfg = Config::default();
            self.cfg.background_color = bgc;
            self.cfg.control_bar_color = cbc;
            self.temp_buf.clear();
            changed = true;
        }
        changed
    }

    fn settings_appearance(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.add_space(8.0);
        ui.label("Appearance");
        ui.add_space(6.0);
        egui::Grid::new("appearance_grid").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            ui.label("Background Color");
            let mut c = self.cfg.background_color;
            if ui.color_edit_button_srgba_unmultiplied(&mut c).changed() { self.cfg.background_color = c; changed = true; }
            ui.end_row();
            ui.label("Control Bar Color");
            let mut c = self.cfg.control_bar_color;
            if ui.color_edit_button_srgba_unmultiplied(&mut c).changed() { self.cfg.control_bar_color = c; changed = true; }
            ui.end_row();
            ui.label("Transparent background");
            egui::ComboBox::from_id_salt("bg_combo").selected_text(format!("{:?}", self.cfg.transparent_background)).show_ui(ui, |ui| {
                for v in [TransparentBackground::Checkerboard, TransparentBackground::White, TransparentBackground::Black, TransparentBackground::Custom] {
                    if ui.selectable_value(&mut self.cfg.transparent_background, v, format!("{:?}", v)).changed() { changed = true; }
                }
            });
            ui.end_row();
            ui.label("Custom color");
            let mut c = self.cfg.custom_bg_color;
            if ui.color_edit_button_srgba_unmultiplied(&mut c).changed() { self.cfg.custom_bg_color = c; changed = true; }
            ui.end_row();
            ui.label("Top bar");
            changed |= ui.checkbox(&mut self.cfg.show_top_bar, "Show on hover").changed();
            ui.end_row();
            ui.label("Bottom bar");
            changed |= ui.checkbox(&mut self.cfg.show_bottom_bar, "Show on hover").changed();
            ui.end_row();
            ui.label("Resample filter");
            egui::ComboBox::from_id_salt("filter_combo").selected_text(format!("{:?}", self.cfg.resample_filter)).show_ui(ui, |ui| {
                for v in [ResampleFilter::Nearest, ResampleFilter::Bilinear, ResampleFilter::CatmullRom, ResampleFilter::Lanczos3] {
                    if ui.selectable_value(&mut self.cfg.resample_filter, v, format!("{:?}", v)).changed() { changed = true; self.clear_textures(); }
                }
            });
            ui.end_row();
        });
        changed
    }

    fn settings_reading(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.add_space(8.0);
        ui.label("View Mode");
        ui.add_space(4.0);
        let mut spread_on = self.spread != SpreadMode::Single;
        let mut rtl = self.spread == SpreadMode::RightToLeft;
        if ui.checkbox(&mut spread_on, "Enable Spread View").changed() {
            self.spread = if spread_on { if rtl { SpreadMode::RightToLeft } else { SpreadMode::LeftToRight } } else { SpreadMode::Single };
        }
        if ui.add_enabled(spread_on, egui::Checkbox::new(&mut rtl, "Right to Left Reading")).changed() && spread_on {
            self.spread = if rtl { SpreadMode::RightToLeft } else { SpreadMode::LeftToRight };
        }
        changed |= ui.checkbox(&mut self.cfg.double_page_cover_offset, "Cover offset (first page alone)").changed();
        ui.add_space(12.0);
        ui.label("Image");
        if ui.checkbox(&mut self.cfg.exif_auto_orient, "Auto-rotate by EXIF orientation").changed() {
            changed = true;
            self.last_meshes.clear();
        }
        ui.horizontal(|ui| {
            ui.label("Zoom step");
            changed |= ui.add(egui::DragValue::new(&mut self.cfg.zoom_step).range(1.05..=3.0).speed(0.01).fixed_decimals(2)).changed();
        });
        ui.add_space(12.0);
        ui.label("Navigation");
        changed |= ui.checkbox(&mut self.cfg.use_left_key_to_go_next_when_single, "Reverse left-right key direction").changed();
        ui.add_space(12.0);
        ui.label("Appearance");
        changed |= ui.checkbox(&mut self.cfg.use_realistic_appearance, "Use realistic appearance").changed();
        ui.add_space(12.0);
        ui.label("Auto Page Turn");
        if ui.add(egui::Slider::new(&mut self.auto_interval, crate::app::SLIDESHOW_MIN..=crate::app::SLIDESHOW_MAX).step_by(0.5).text("Interval (s)")).changed() {
            changed = true;
            self.cfg.slideshow_interval = self.auto_interval;
            if self.slideshow.is_some() {
                self.slideshow = Some(self.auto_interval);
            }
        }
        if ui.checkbox(&mut self.cfg.slideshow_random, "Random order").changed() { changed = true; self.slideshow_random = self.cfg.slideshow_random; }
        if ui.checkbox(&mut self.cfg.slideshow_loop, "Loop").changed() { changed = true; self.slideshow_loop = self.cfg.slideshow_loop; }
        changed
    }
}

fn boundary_name(a: BoundaryAction) -> &'static str {
    match a {
        BoundaryAction::Ask => "Ask to open the next folder",
        BoundaryAction::Loop => "Go to the first file (loop)",
        BoundaryAction::NextUnit => "Open the next folder automatically",
    }
}
