//! Centered bottom control bar.

use super::*;
use crate::icons::paint_icon;
use egui::{Align2, Color32, Context, CursorIcon, Frame, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};

impl App {
    /// A bottom-bar icon button: translucent rounded square (or circle), white vector icon.
    pub(crate) fn bar_button(&mut self, ui: &mut Ui, icon: &str, tip: &str, active: bool, round: bool) -> bool {
        let size = Vec2::splat(if round { BAR_ROUND_SIZE } else { BAR_BUTTON_SIZE });
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let painter = ui.painter();
        let radius = if round { BAR_ROUND_SIZE / 2.0 } else { BAR_BUTTON_RADIUS };
        let bg = if resp.hovered() {
            Color32::from_white_alpha(48)
        } else if round {
            Color32::from_white_alpha(26)
        } else {
            Color32::from_white_alpha(14)
        };
        painter.rect_filled(rect, radius, bg);
        if active {
            painter.rect_stroke(rect, radius, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Inside);
        }
        // Shrink the icon slightly while pressed.
        let icon_size = if round { 20.0 } else { 18.0 };
        let icon_rect = if resp.is_pointer_button_down_on() {
            Rect::from_center_size(rect.center(), Vec2::splat(icon_size * 0.95))
        } else {
            Rect::from_center_size(rect.center(), Vec2::splat(icon_size))
        };
        paint_icon(painter, icon_rect, icon, Color32::WHITE);
        if resp.hovered() {
            self.hover_tip = Some((rect, tip.to_string()));
        }
        resp.clicked()
    }

    fn bar_separator(ui: &mut Ui) {
        let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 20.0), Sense::hover());
        ui.painter().line_segment(
            [Pos2::new(r.center().x, r.min.y), Pos2::new(r.center().x, r.max.y)],
            Stroke::new(1.0, Color32::from_white_alpha(45)),
        );
    }

    pub(crate) fn draw_bottom_bar(&mut self, ctx: &Context, screen: Rect) {
        let visible = self.show_bottom || self.bottom_locked;
        if !visible {
            self.slider_hover = None;
            return;
        }
        let n = self.page_count();
        // Honeyview-style centered dock: progress row on top, grouped icon row below.
        let text = if n == 0 { "- / -".to_string() } else { format!("{} / {}", self.current + 1, n) };
        let show_slider = n > 1;
        let text_w = 46.0f32;
        let total_w = (screen.width() - 40.0).clamp(360.0, 700.0);
        let slider_w = (total_w - 24.0 - text_w - 16.0).max(80.0);
        let bar_h = 84.0;
        let running = self.slideshow.is_some();
        let bm = self.is_current_bookmarked();
        let spread_on = self.spread != SpreadMode::Single;
        let rtl = self.spread == SpreadMode::RightToLeft;
        let sidebar_on = self.show_sidebar;
        let locked = self.bottom_locked;
        let mut new_index: Option<usize> = None;
        let mut open_picker = false;
        let mut hover_index: Option<usize> = None;
        let mut actions: Vec<&'static str> = Vec::new();
        let mut auto_toggle = false;
        let mut interval_changed = false;
        let mut new_interval = self.auto_interval;
        egui::Area::new(egui::Id::unique("bottom_bar"))
            .anchor(Align2::CENTER_BOTTOM, [0.0, -10.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.allocate_ui_with_layout(Vec2::new(total_w, bar_h), egui::Layout::top_down(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    Frame::new()
                        .fill(self.control_bar_color())
                        .corner_radius(14)
                        .inner_margin(egui::Margin { left: 12, right: 12, top: 10, bottom: 10 })
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 8.0);
                            ui.vertical(|ui| {
                                ui.horizontal_centered(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                                    let (tr, tresp) = ui.allocate_exact_size(Vec2::new(text_w, 16.0), Sense::click());
                                    ui.painter().text(Pos2::new(tr.min.x, tr.center().y), Align2::LEFT_CENTER, &text, egui::FontId::proportional(12.0), Color32::WHITE);
                                    if tresp.clicked() {
                                        open_picker = true;
                                    }
                                    if show_slider {
                                        ui.add_space(4.0);
                                        let (sr, sresp) = ui.allocate_exact_size(Vec2::new(slider_w, 20.0), Sense::click_and_drag());
                                        let p = ui.painter_at(sr);
                                        let cy = sr.center().y;
                                        let track = Rect::from_min_max(Pos2::new(sr.min.x, cy - 2.0), Pos2::new(sr.max.x, cy + 2.0));
                                        p.rect_filled(track, 0.0, Color32::from_rgba_unmultiplied(142, 142, 147, 77));
                                        let denom = (n - 1).max(1) as f32;
                                        let ratio = self.current as f32 / denom;
                                        let fill_w = ratio * sr.width();
                                        let fill = Rect::from_min_max(Pos2::new(sr.min.x, cy - 2.0), Pos2::new(sr.min.x + fill_w, cy + 2.0));
                                        let blue = Color32::from_rgb(10, 132, 255); // macOS system blue
                                        p.rect_filled(fill, 0.0, blue);
                                        let thumb = Rect::from_center_size(Pos2::new(sr.min.x + ratio * sr.width(), cy), Vec2::new(12.0, 18.0));
                                        p.rect_filled(thumb, 4.0, blue);
                                        let pos = sresp.hover_pos().or(sresp.interact_pointer_pos());
                                        let idx_at = |x: f32| -> usize {
                                            let r = ((x - sr.min.x) / sr.width()).clamp(0.0, 1.0);
                                            ((r * denom).round() as usize).min(n - 1)
                                        };
                                        if let Some(pp) = pos {
                                            hover_index = Some(idx_at(pp.x));
                                            if sresp.dragged() || sresp.clicked() {
                                                new_index = Some(idx_at(pp.x));
                                            }
                                        }
                                        if sresp.hovered() || sresp.dragged() {
                                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                        }
                                    }
                                });
                                ui.horizontal_centered(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                                    if self.bar_button(ui, "sidebar", "Toggle Sidebar", sidebar_on, true) { actions.push("sidebar"); }
                                    if self.bar_button(ui, "images", "Select Image", false, true) { actions.push("picker"); }
                                    Self::bar_separator(ui);
                                    if self.bar_button(ui, "zoom_out", "Zoom Out", false, false) { actions.push("zoomout"); }
                                    if self.bar_button(ui, "zoom_in", "Zoom In", false, false) { actions.push("zoomin"); }
                                    if self.bar_button(ui, "rotate_ccw", "Rotate 90 Degrees Counterclockwise", false, false) { actions.push("rotccw"); }
                                    if self.bar_button(ui, "rotate_cw", "Rotate 90 Degrees", false, false) { actions.push("rotcw"); }
                                    Self::bar_separator(ui);
                                    if self.bar_button(ui, "columns_2", "Single Page/Spread View", spread_on, false) { actions.push("viewmode"); }
                                    if self.bar_button(ui, "arrow_left_right", "Reading Direction", rtl, false) { actions.push("direction"); }
                                    Self::bar_separator(ui);
                                    if self.bar_button(ui, if bm { "bookmark_fill" } else { "bookmark" }, "Add/Remove Bookmark", bm, false) { actions.push("bookmark"); }
                                    Frame::new()
                                        .fill(Color32::from_white_alpha(18))
                                        .corner_radius(14)
                                        .inner_margin(egui::Margin::symmetric(8, 5))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
                                                let (r, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                                                paint_icon(ui.painter(), r, if running { "pause" } else { "play" }, Color32::WHITE);
                                                if resp.hovered() {
                                                    self.hover_tip = Some((r, if running { "Stop Auto Page Turn".to_string() } else { "Start Auto Page Turn".to_string() }));
                                                }
                                                if resp.clicked() {
                                                    auto_toggle = true;
                                                }
                                                let (sr, sresp) = ui.allocate_exact_size(Vec2::new(56.0, 20.0), Sense::click_and_drag());
                                                let track = Rect::from_min_max(Pos2::new(sr.min.x, sr.center().y - 2.0), Pos2::new(sr.max.x, sr.center().y + 2.0));
                                                ui.painter().rect_filled(track, 2.0, Color32::from_white_alpha(60));
                                                let ratio = ((self.auto_interval - SLIDESHOW_MIN) / (SLIDESHOW_MAX - SLIDESHOW_MIN)).clamp(0.0, 1.0);
                                                let fill = Rect::from_min_max(track.min, Pos2::new(track.min.x + track.width() * ratio, track.max.y));
                                                ui.painter().rect_filled(fill, 2.0, Color32::WHITE);
                                                let thumb = Pos2::new(track.min.x + track.width() * ratio, sr.center().y);
                                                ui.painter().circle_filled(thumb, 6.0, Color32::WHITE);
                                                if sresp.hovered() {
                                                    self.hover_tip = Some((sr, "Set Auto Page Turn Interval (1 to 60 seconds)".to_string()));
                                                }
                                                if sresp.dragged() || sresp.clicked() {
                                                    if let Some(p) = sresp.interact_pointer_pos() {
                                                        let rr = ((p.x - sr.min.x) / sr.width()).clamp(0.0, 1.0);
                                                        let v = SLIDESHOW_MIN + rr * (SLIDESHOW_MAX - SLIDESHOW_MIN);
                                                        new_interval = (v * 2.0).round() / 2.0;
                                                        interval_changed = true;
                                                    }
                                                }
                                                ui.label(RichText::new(format!("{:.1} seconds", self.auto_interval)).size(12.0).color(Color32::WHITE));
                                            });
                                        });
                                    if self.bar_button(ui, "pin", "Lock Bottom Bar", locked, false) { actions.push("lock"); }
                                    ui.add_space((ui.available_width() - (BAR_ROUND_SIZE * 2.0 + 6.0)).max(0.0));
                                    if self.bar_button(ui, "chevron_left", "Previous Image", false, true) { actions.push("prev"); }
                                    if self.bar_button(ui, "chevron_right", "Next Image", false, true) { actions.push("next"); }
                                });
                            });
                        });
                });
            });
        for a in actions {
            match a {
                "sidebar" => self.show_sidebar = !self.show_sidebar,
                "picker" => self.open_image_picker(),
                "zoomout" => self.zoom_out(),
                "zoomin" => self.zoom_in(),
                "rotccw" => self.rotate(-1),
                "rotcw" => self.rotate(1),
                "viewmode" => {
                    self.spread = if self.spread != SpreadMode::Single { SpreadMode::Single } else { SpreadMode::LeftToRight };
                }
                "direction" => {
                    self.spread = if self.spread == SpreadMode::RightToLeft { SpreadMode::LeftToRight } else { SpreadMode::RightToLeft };
                }
                "bookmark" => self.toggle_bookmark(),
                "lock" => self.bottom_locked = !self.bottom_locked,
                "prev" => self.prev(),
                "next" => self.next(),
                _ => {}
            }
        }
        if auto_toggle {
            self.toggle_autoscroll();
        }
        if interval_changed {
            self.auto_interval = new_interval.clamp(SLIDESHOW_MIN, SLIDESHOW_MAX);
            if self.slideshow.is_some() {
                self.slideshow = Some(self.auto_interval);
            }
            self.cfg.slideshow_interval = self.auto_interval;
        }
        self.slider_hover = hover_index;
        if let Some(i) = new_index {
            self.goto(i);
        }
        if open_picker {
            self.open_image_picker();
        }
        // Slider preview (SliderPreviewView): shown when hovering the slider.
        if let Some(hi) = hover_index {
            if hi < n && self.slider_hover.is_some() {
                let _ = self.thumb(ctx, hi, 256);
                let pw = (screen.width() * 0.4).max(80.0);
                let ph = (screen.height() * 0.4).max(60.0);
                let center = Pos2::new(screen.center().x, screen.max.y - screen.height() * 0.3);
                let rect = Rect::from_center_size(center, Vec2::new(pw, ph + 22.0));
                egui::Area::new(egui::Id::unique("slider_preview"))
                    .fixed_pos(rect.min)
                    .order(egui::Order::Foreground)
                    .interactable(false)
                    .show(ctx, |ui| {
                        let (r, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
                        let p = ui.painter();
                        // shadow radius 5 (approx with a soft offset dark layer)
                        p.rect_filled(r.translate(Vec2::new(0.0, 3.0)).expand(2.0), 10.0, Color32::from_black_alpha(60));
                        p.rect_filled(r, 10.0, Color32::WHITE);
                        let img_area = Rect::from_min_size(r.min, Vec2::new(pw, ph));
                        if let Some(tex) = self.thumbs.get(&format!("{hi}:256")).and_then(|t| t.clone()) {
                            let sz = tex.resolution_vec2();
                            let scale = (img_area.width() / sz.x).min(img_area.height() / sz.y);
                            let draw = Rect::from_center_size(img_area.center(), sz * scale);
                            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                            let mut m = Mesh::with_texture(tex.id());
                            m.add_rect_with_uv(draw, uv, Color32::WHITE);
                            p.add(Shape::mesh(m));
                        }
                        // Text("\(hoverIndex+1) / \(count)") caption, padding 4, bg black 0.6, white, radius 4
                        let cap = format!("{} / {}", hi + 1, n);
                        let galley = p.layout_no_wrap(cap, egui::FontId::proportional(12.0), Color32::WHITE);
                        let cap_rect = Rect::from_center_size(Pos2::new(r.center().x, r.max.y - 14.0), galley.size() + Vec2::splat(8.0));
                        p.rect_filled(cap_rect, 4.0, Color32::from_black_alpha(153));
                        p.galley(Pos2::new(cap_rect.center().x - galley.size().x / 2.0, cap_rect.center().y - galley.size().y / 2.0), galley, Color32::WHITE);
                    });
            }
        }
    }
}
