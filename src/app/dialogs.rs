//! Modal dialogs and sheets.

use super::*;
use crate::icons::paint_icon;
use crate::library;
use egui::{Align, Align2, Color32, Context, Key, Layout, Pos2, Rect, RichText, Sense, Vec2};
use std::path::{Path, PathBuf};

impl App {
    pub fn draw_dialogs(&mut self, ctx: &Context) {
        let dlg = self.dialog.clone();
        match dlg {
            Dialog::None => {}
            Dialog::Password { key, label, wrong } => self.dialog_password(ctx, &key, &label, wrong),
            Dialog::ConfirmPermanentDelete => self.dialog_delete(ctx),
            Dialog::Rename => self.dialog_rename(ctx),
            Dialog::BookmarkEdit { index } => self.dialog_bookmark_edit(ctx, index),
            Dialog::BookmarksList => self.dialog_bookmarks(ctx),
            Dialog::ImagePicker => self.dialog_picker(ctx),
            Dialog::BoundaryAsk { next } => self.dialog_boundary(ctx, next),
            Dialog::OpenFolder { recursive } => self.dialog_open_folder(ctx, recursive),
            Dialog::Settings => self.draw_settings(ctx),
        }
    }

    /// Password prompt for one archive layer (outer or nested). The password is cached
    /// for the session; the affected archives are re-listed and the next layer that
    /// still needs a password (if any) is asked for in turn.
    fn dialog_password(&mut self, ctx: &Context, key: &str, label: &str, wrong: bool) {
        let mut submit = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::unique("pw_modal")).show(ctx, |ui| {
            ui.heading("Password required");
            ui.label(format!("Enter password for archive: {label}"));
            if wrong {
                ui.label(RichText::new("The previous password was wrong.").color(Color32::from_rgb(255, 120, 110)));
            }
            let edit = ui.add(egui::TextEdit::singleline(&mut self.dialog_buf).password(true));
            edit.request_focus();
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() || ui.input(|i| i.key_pressed(Key::Enter)) { submit = true; }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) { cancel = true; }
            });
        });
        if submit && !self.dialog_buf.is_empty() {
            let pw = std::mem::take(&mut self.dialog_buf);
            crate::archive::set_password(key, &pw);
            self.password_dismissed.remove(key);
            self.rescan_locked();
        } else if cancel {
            self.dialog_buf.clear();
            self.password_dismissed.insert(key.to_string());
            self.dialog = Dialog::None;
        }
    }

    fn dialog_delete(&mut self, ctx: &Context) {
        let name = self.current_file_path().map(|p| p.display().to_string()).unwrap_or_default();
        let mut del = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::unique("del_modal")).show(ctx, |ui| {
            ui.heading("Permanently delete?");
            ui.label(format!("This cannot be undone:\n{name}"));
            ui.horizontal(|ui| {
                if ui.button("Delete").clicked() { del = true; }
                if ui.button("Cancel").clicked() { cancel = true; }
            });
        });
        if del { self.dialog = Dialog::None; self.delete_permanently(); }
        if cancel { self.dialog = Dialog::None; self.pending_delete = None; }
    }

    fn dialog_rename(&mut self, ctx: &Context) {
        let mut ok = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::unique("rename_modal")).show(ctx, |ui| {
            ui.heading("Rename");
            let edit = ui.text_edit_singleline(&mut self.dialog_buf);
            edit.request_focus();
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() || ui.input(|i| i.key_pressed(Key::Enter)) { ok = true; }
                if ui.button("Cancel").clicked() { cancel = true; }
            });
        });
        if ok {
            let n = self.dialog_buf.clone();
            self.dialog_buf.clear();
            self.dialog = Dialog::None;
            self.rename_current(&n);
        }
        if cancel { self.dialog_buf.clear(); self.dialog = Dialog::None; }
    }

    /// Add / edit bookmark: note text, save, delete, or jump to the list.
    fn dialog_bookmark_edit(&mut self, ctx: &Context, index: Option<usize>) {
        let existing = index.and_then(|i| self.bookmarks.items.get(i).cloned());
        let mut save = false;
        let mut delete = false;
        let mut list = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::unique("bm_modal")).show(ctx, |ui| {
            ui.heading(if existing.is_some() { "Edit bookmark" } else { "Add bookmark" });
            match &existing {
                Some(b) => {
                    let place = match &b.entry {
                        Some(e) => format!("{}\\{}", b.path, library::display_entry(e)),
                        None => b.path.clone(),
                    };
                    ui.label(place);
                    ui.label(format!("Page {} · {}", b.page_index + 1, b.created));
                }
                None => {
                    ui.label(self.current_display_path());
                    ui.label(format!("Page {}", self.current + 1));
                }
            }
            ui.add_space(4.0);
            ui.label("Note");
            ui.text_edit_singleline(&mut self.dialog_buf).request_focus();
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() || ui.input(|i| i.key_pressed(Key::Enter)) { save = true; }
                if existing.is_some() && ui.button("Delete").clicked() { delete = true; }
                if ui.button("All bookmarks…").clicked() { list = true; }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) { cancel = true; }
            });
        });
        if save {
            let note = std::mem::take(&mut self.dialog_buf);
            match index {
                Some(i) => self.bookmarks.set_note(i, note),
                None => {
                    if !self.is_current_bookmarked() {
                        self.toggle_bookmark();
                    }
                    if let Some(i) = self.current_bookmark() {
                        self.bookmarks.set_note(i, note);
                    }
                }
            }
            self.dialog = Dialog::None;
        } else if delete {
            if let Some(i) = index {
                self.bookmarks.remove(i);
            }
            self.dialog_buf.clear();
            self.dialog = Dialog::None;
        } else if list {
            self.dialog_buf.clear();
            self.dialog = Dialog::BookmarksList;
        } else if cancel {
            self.dialog_buf.clear();
            self.dialog = Dialog::None;
        }
    }

    fn dialog_bookmarks(&mut self, ctx: &Context) {
        // Bookmark list sheet: 300x400, with a headline header and a close button.
        let mut close = false;
        let mut selected: Option<usize> = None;
        let mut remove: Option<usize> = None;
        let mut edit: Option<usize> = None;
        let items = self.bookmarks.items.clone();
        let win = egui::Window::new("BookmarksSheet")
            .title_bar(false)
            .fixed_size(Vec2::new(300.0, 400.0))
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0]);
        win.show(ctx, |ui| {
                ui.set_width(300.0);
                ui.set_height(400.0);
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                let (hr, _) = ui.allocate_exact_size(Vec2::new(300.0, 44.0), Sense::hover());
                ui.painter().text(Pos2::new(hr.min.x + 16.0, hr.center().y), Align2::LEFT_CENTER, "Bookmarks", egui::FontId::proportional(17.0), Color32::WHITE);
                let xr = Rect::from_center_size(Pos2::new(hr.max.x - 16.0 - 11.0, hr.center().y), Vec2::splat(22.0));
                let xresp = ui.interact(xr, egui::Id::unique("bm_close"), Sense::click());
                paint_icon(ui.painter(), Rect::from_center_size(xr.center(), Vec2::splat(20.0)), "xmark_circle", Color32::from_gray(142));
                if xresp.clicked() { close = true; }
                egui::ScrollArea::vertical()
                    .id_salt("bm_scroll")
                    .max_height(330.0)
                    .show(ui, |ui| {
                        if items.is_empty() {
                            ui.label(RichText::new("No bookmarks yet.").color(Color32::from_gray(150)));
                        }
                        for (i, b) in items.iter().enumerate() {
                            ui.horizontal(|ui| {
                                let label = if b.note.is_empty() {
                                    format!("Page {}", b.page_index + 1)
                                } else {
                                    format!("Page {} — {}", b.page_index + 1, b.note)
                                };
                                if ui.add(egui::Button::new(label).frame(false)).clicked() {
                                    selected = Some(i);
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("Remove").clicked() { remove = Some(i); }
                                    if ui.small_button("Edit").clicked() { edit = Some(i); }
                                });
                            });
                        }
                    });
            });
        if let Some(i) = remove { self.bookmarks.remove(i); }
        if let Some(i) = edit {
            self.open_bookmark_edit(Some(i));
            return;
        }
        if let Some(i) = selected {
            let b = items[i].clone();
            let path = PathBuf::from(&b.path);
            if path.exists() {
                self.open_paths(&[path], false);
                if let Some(lib) = &self.lib {
                    if let Some(pos) = lib.pages.iter().position(|p| lib.units[p.unit].path == Path::new(&b.path) && p.entry == b.entry) {
                        self.current = pos;
                    } else {
                        self.current = b.page_index.min(lib.pages.len().saturating_sub(1));
                    }
                }
                self.after_navigate();
                if b.subpage > 0 {
                    self.sub = b.subpage;
                    self.prefetch_neighbors();
                }
                self.dialog = Dialog::None;
            } else {
                self.set_status_msg("Bookmark path no longer exists".into());
            }
        }
        if close { self.dialog = Dialog::None; }
    }

    fn dialog_picker(&mut self, ctx: &Context) {
        let n = self.page_count();
        let mut go = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::unique("picker_modal")).show(ctx, |ui| {
            ui.heading(format!("Go to page (1 - {n})"));
            let edit = ui.text_edit_singleline(&mut self.dialog_buf);
            edit.request_focus();
            if let Ok(v) = self.dialog_buf.trim().parse::<usize>() {
                if v >= 1 && v <= n {
                    if let Some(lib) = &self.lib {
                        ui.label(RichText::new(&lib.pages[v - 1].display_path).color(Color32::from_gray(150)));
                    }
                }
            }
            ui.horizontal(|ui| {
                if ui.button("Go").clicked() || ui.input(|i| i.key_pressed(Key::Enter)) { go = true; }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) { cancel = true; }
            });
        });
        if go {
            if let Ok(v) = self.dialog_buf.trim().parse::<usize>() {
                if v >= 1 && v <= n {
                    self.dialog = Dialog::None;
                    self.dialog_buf.clear();
                    self.goto(v - 1);
                }
            }
        }
        if cancel { self.dialog = Dialog::None; self.dialog_buf.clear(); }
    }

    fn dialog_boundary(&mut self, ctx: &Context, next: bool) {
        let msg = if next { "Reached the end of this unit. Go to the next folder/archive?" } else { "Reached the start of this unit. Go to the previous folder/archive?" };
        let mut yes = false;
        let mut no = false;
        egui::Modal::new(egui::Id::unique("boundary_modal")).show(ctx, |ui| {
            ui.label(msg);
            ui.horizontal(|ui| {
                if ui.button("Yes").clicked() { yes = true; }
                if ui.button("No").clicked() { no = true; }
            });
        });
        if yes { self.dialog = Dialog::None; self.jump_unit(next); }
        if no { self.dialog = Dialog::None; }
    }

    fn dialog_open_folder(&mut self, ctx: &Context, mut recursive: bool) {
        let mut go = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::unique("open_folder_modal")).show(ctx, |ui| {
            ui.heading("Open folder");
            ui.checkbox(&mut recursive, "Include all files in subfolders");
            ui.horizontal(|ui| {
                if ui.button("Choose folders…").clicked() { go = true; }
                if ui.button("Cancel").clicked() { cancel = true; }
            });
        });
        if go {
            self.dialog = Dialog::None;
            self.pick_folder_recursive(recursive);
        }
        if cancel { self.dialog = Dialog::None; }
    }
}
