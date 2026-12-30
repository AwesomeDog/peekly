//! Viewer rendering: zoom layout, spread view, alpha background and drawing helpers.

use super::*;
use crate::config::TransparentBackground;
use crate::decode::DecodedPage;
use crate::icons::paint_icon;
use egui::{Align2, Color32, Context, CursorIcon, Mesh, Pos2, Rect, Shape, Stroke, Ui, Vec2};
use std::time::{Duration, Instant};

impl App {
    /// Base scale (screen points per image pixel) for the active zoom mode.
    fn mode_scale(&self, ppp: f32, w: f32, h: f32, area_w: f32, area_h: f32) -> f32 {
        let actual = 1.0 / ppp.max(0.01);
        let fit = (area_w / w).min(area_h / h);
        match self.zoom_mode {
            ZoomMode::Actual => actual,
            ZoomMode::FitWindow => fit,
            ZoomMode::FitWidth => area_w / w,
            ZoomMode::FitHeight => area_h / h,
            ZoomMode::ShrinkOnly => fit.min(actual),
        }
    }

    pub(crate) fn draw_viewer(&mut self, ctx: &Context, ui: &mut Ui, rect: Rect) {
        let painter = ui.painter_at(rect);
        let bg = self.background_color();
        painter.rect_filled(rect, 0.0, bg);

        self.cache.poll();
        self.poll_resample(ctx);
        let anim_info = self.cache.peek(self.cur_key()).map(|lp| {
            let n = lp.decoded.frames.len();
            let delay = lp.decoded.frames.get(self.frame_idx % n.max(1)).map(|f| f.delay_ms).unwrap_or(100);
            (n, delay)
        });
        if let Some((n, delay)) = anim_info {
            if n > 1 && self.anim_playing {
                let delay = delay.max(20);
                let now = Instant::now();
                if now.duration_since(self.anim_last).as_millis() as u32 >= delay {
                    self.frame_idx = (self.frame_idx + 1) % n;
                    self.anim_last = now;
                }
                ctx.request_repaint_after(Duration::from_millis(delay as u64));
            }
        }

        if self.lib.as_ref().and_then(|l| l.pages.get(self.current)).is_none() {
            self.draw_drop_zone(ui, rect);
            if let Some(e) = self.lib.as_ref().and_then(|l| l.units.iter().find_map(|u| u.error.clone())) {
                painter.text(rect.center(), Align2::CENTER_CENTER, e, egui::FontId::proportional(15.0), Color32::LIGHT_GRAY);
            }
            return;
        }
        self.ensure_current_loaded();
        let (first, second) = self.spread_pair();
        let mut indices = vec![first];
        if second != first {
            indices.push(second);
        }

        let mut sizes: Vec<(usize, f32, f32)> = Vec::new();
        for &i in &indices {
            if let Some(lp) = self.cache.peek(self.key_of(i)) {
                let (w, h) = oriented_size(&lp.decoded, self.rotation, self.cfg.exif_auto_orient);
                sizes.push((i, w, h));
            }
        }
        if sizes.first().map(|s| s.0) != Some(first) {
            // Current page not decoded yet: keep showing the previous image meanwhile.
            for m in &self.last_meshes {
                painter.add(Shape::mesh(m.clone()));
            }
            if let Some(err) = self.cache.error(self.cur_key()) {
                painter.text(rect.center(), Align2::CENTER_CENTER, format!("{err}"), egui::FontId::proportional(18.0), Color32::LIGHT_GRAY);
            } else if self.last_meshes.is_empty() {
                painter.text(rect.center(), Align2::CENTER_CENTER, "Loading…", egui::FontId::proportional(16.0), Color32::GRAY);
            }
            return;
        }
        let ppp = ctx.pixels_per_point();
        let mut meshes: Vec<Mesh> = Vec::new();
        let spread_active = self.spread != SpreadMode::Single && sizes.len() == 2;
        if !spread_active {
            // Single page: scaled per zoom mode.
            let (idx, w, h) = sizes[0];
            let scale = (self.mode_scale(ppp, w, h, rect.width(), rect.height()) * self.zoom).max(0.0001);
            let sw = w * scale;
            let sh = h * scale;
            self.view_overflow = Vec2::new((sw - rect.width()).max(0.0), (sh - rect.height()).max(0.0));
            if self.align_top {
                self.align_top = false;
                self.pan = Vec2::new(0.0, self.view_overflow.y / 2.0);
            }
            self.pan = self.pan.clamp(-self.view_overflow / 2.0, self.view_overflow / 2.0);
            let img_rect = Rect::from_center_size(rect.center() + self.pan, Vec2::new(sw, sh));
            let key = self.key_of(idx);
            let frame_i = if idx == self.current { self.frame_idx } else { 0 };
            let lp = self.cache.peek(key);
            let orientation = lp.as_ref().map(|l| l.decoded.orientation).unwrap_or(1);
            let exif_o = if self.cfg.exif_auto_orient { Some(orientation) } else { None };
            // Texture pixel size in source orientation.
            let quarter = (self.rotation + if self.cfg.exif_auto_orient { exif_rot(orientation) } else { 0 }).rem_euclid(2) == 1;
            let (tw, th) = if quarter { (sh, sw) } else { (sw, sh) };
            let target = [(tw * ppp).round() as usize, (th * ppp).round() as usize];
            let tex = self.resampled_texture(ctx, key, target).or_else(|| self.ensure_texture(ctx, key, frame_i));
            if let Some(tex) = tex {
                let has_alpha = lp.as_ref().map(|l| l.decoded.has_alpha).unwrap_or(false);
                if has_alpha && self.alpha_enabled {
                    self.draw_alpha_bg(&painter, img_rect);
                }
                meshes.push(build_mesh(tex.id(), img_rect, self.rotation, self.flip_h, self.flip_v, exif_o));
            } else {
                painter.rect_filled(img_rect, 0.0, Color32::from_gray(40));
            }
        } else {
            // Spread view: two pages side by side.
            let ordered: Vec<(usize, f32, f32)> = if self.spread == SpreadMode::RightToLeft { vec![sizes[1], sizes[0]] } else { sizes.clone() };
            let realistic = self.cfg.use_realistic_appearance;
            let half_w = (rect.width() / 2.0 - if realistic { 10.0 } else { 0.0 }).max(1.0);
            let avail_h = rect.height().max(1.0);
            let mut widths: Vec<f32> = Vec::new();
            let mut heights: Vec<f32> = Vec::new();
            for (_, w, h) in &ordered {
                let scale = self.mode_scale(ppp, *w, *h, half_w, avail_h) * self.zoom;
                widths.push((w * scale).max(1.0));
                heights.push((h * scale).max(1.0));
            }
            let total_w: f32 = widths.iter().sum();
            let max_h = heights.iter().cloned().fold(0.0, f32::max);
            self.view_overflow = Vec2::new((total_w - rect.width()).max(0.0), (max_h - rect.height()).max(0.0));
            if self.align_top {
                self.align_top = false;
                self.pan = Vec2::new(0.0, self.view_overflow.y / 2.0);
            }
            self.pan = self.pan.clamp(-self.view_overflow / 2.0, self.view_overflow / 2.0);
            let start_x = rect.center().x - total_w / 2.0 + self.pan.x;
            let cy = rect.center().y + self.pan.y;
            let mut x = start_x;
            for (i, (idx, _w, _h)) in ordered.iter().enumerate() {
                let sw = widths[i];
                let sh = heights[i];
                let img_rect = Rect::from_center_size(Pos2::new(x + sw / 2.0, cy), Vec2::new(sw, sh));
                let frame_i = if *idx == self.current { self.frame_idx } else { 0 };
                let is_left_page = i == 0;
                if realistic {
                    // White rounded page with drop shadow.
                    let shadow_off = if is_left_page { 5.0 } else { -5.0 };
                    let shadow = img_rect.translate(Vec2::new(shadow_off, 5.0));
                    painter.rect_filled(shadow, 3.0, Color32::from_rgba_unmultiplied(128, 128, 128, 60));
                    painter.rect_filled(shadow.translate(Vec2::new(shadow_off * 0.4, 4.0)), 3.0, Color32::from_rgba_unmultiplied(128, 128, 128, 30));
                    painter.rect_filled(img_rect, 3.0, Color32::WHITE);
                }
                let key = self.key_of(*idx);
                if let Some(tex) = self.ensure_texture(ctx, key, frame_i) {
                    let lp = self.cache.peek(key);
                    let has_alpha = lp.as_ref().map(|l| l.decoded.has_alpha).unwrap_or(false);
                    if has_alpha && self.alpha_enabled && !realistic {
                        self.draw_alpha_bg(&painter, img_rect);
                    }
                    let orientation = lp.as_ref().map(|l| l.decoded.orientation).unwrap_or(1);
                    let exif_o = if self.cfg.exif_auto_orient { Some(orientation) } else { None };
                    meshes.push(build_mesh(tex.id(), img_rect, self.rotation, self.flip_h, self.flip_v, exif_o));
                }
                x += sw;
            }
        }
        for m in &meshes {
            painter.add(Shape::mesh(m.clone()));
        }
        self.last_meshes = meshes;
        self.preupload_neighbors(ctx);
    }

    pub(crate) fn draw_drop_zone(&self, ui: &mut Ui, rect: Rect) {
        let painter = ui.painter_at(rect);
        // Dashed rounded rectangle inset by 40px, radius 20, stroke 3, dash 10.
        let inner = rect.shrink(40.0);
        let radius = 20.0;
        let col = Color32::from_gray(128);
        let stroke = Stroke::new(3.0, col);
        let seg = 10.0;
        let dash = 10.0;
        // Dashed rounded rectangle
        // Top edge
        dash_line(&painter, Pos2::new(inner.min.x + radius, inner.min.y), Pos2::new(inner.max.x - radius, inner.min.y), stroke, seg, dash);
        // Bottom edge
        dash_line(&painter, Pos2::new(inner.min.x + radius, inner.max.y), Pos2::new(inner.max.x - radius, inner.max.y), stroke, seg, dash);
        // Left edge
        dash_line(&painter, Pos2::new(inner.min.x, inner.min.y + radius), Pos2::new(inner.min.x, inner.max.y - radius), stroke, seg, dash);
        // Right edge
        dash_line(&painter, Pos2::new(inner.max.x, inner.min.y + radius), Pos2::new(inner.max.x, inner.max.y - radius), stroke, seg, dash);
        // Corner arcs (approximate with polyline)
        for (cx, cy, a0) in [
            (inner.max.x - radius, inner.min.y + radius, -90.0f32),
            (inner.max.x - radius, inner.max.y - radius, 0.0),
            (inner.min.x + radius, inner.max.y - radius, 90.0),
            (inner.min.x + radius, inner.min.y + radius, 180.0),
        ] {
            let mut prev: Option<Pos2> = None;
            let steps = 10;
            for s in 0..=steps {
                let a = (a0 + 90.0 * s as f32 / steps as f32).to_radians();
                let p = Pos2::new(cx + radius * a.cos(), cy + radius * a.sin());
                if let Some(pp) = prev {
                    if (s % 2) == 1 {
                        painter.line_segment([pp, p], stroke);
                    }
                }
                prev = Some(p);
            }
        }
        // Arrow-down doc icon, 60pt, gray
        let icon_rect = Rect::from_center_size(Pos2::new(rect.center().x, rect.center().y - 26.0), Vec2::splat(60.0));
        paint_icon(&painter, icon_rect, "doc_down", col);
        painter.text(Pos2::new(rect.center().x, rect.center().y + 24.0), Align2::CENTER_CENTER, "Drop your images here", egui::FontId::proportional(17.0), col);
    }

    pub(crate) fn draw_alpha_bg(&self, painter: &egui::Painter, rect: Rect) {
        match self.cfg.transparent_background {
            TransparentBackground::Checkerboard => {
                let cell = 16.0;
                let nx = (rect.width() / cell).ceil() as i32;
                let ny = (rect.height() / cell).ceil() as i32;
                for y in 0..ny {
                    for x in 0..nx {
                        let c = if (x + y) % 2 == 0 { Color32::from_gray(210) } else { Color32::from_gray(170) };
                        let r = Rect::from_min_size(Pos2::new(rect.min.x + x as f32 * cell, rect.min.y + y as f32 * cell), Vec2::splat(cell)).intersect(rect);
                        painter.rect_filled(r, 0.0, c);
                    }
                }
            }
            TransparentBackground::White => { painter.rect_filled(rect, 0.0, Color32::WHITE); }
            TransparentBackground::Black => { painter.rect_filled(rect, 0.0, Color32::BLACK); }
            TransparentBackground::Custom => {
                let [r, g, b, a] = self.cfg.custom_bg_color;
                painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(r, g, b, a));
            }
        }
    }
}

pub(crate) fn oriented_size(d: &DecodedPage, rotation: i32, auto_exif: bool) -> (f32, f32) {
    let (mut w, mut h) = (d.width as f32, d.height as f32);
    let mut rot = rotation.rem_euclid(4);
    if auto_exif {
        rot = (rot + exif_rot(d.orientation)).rem_euclid(4);
    }
    if rot % 2 == 1 {
        std::mem::swap(&mut w, &mut h);
    }
    (w, h)
}

fn exif_rot(orientation: u16) -> i32 {
    match orientation {
        3 | 4 => 2,
        5 | 6 => 1,
        7 | 8 => 3,
        _ => 0,
    }
}

pub(crate) fn draw_edge_arrows(ctx: &Context, painter: &egui::Painter, rect: Rect, active: bool) {
    // Edge zones: each 15% wide, at most 40% of the window height,
    // vertically centered, with a white gradient at opacity 0.2 fading to clear.
    if !active {
        return;
    }
    let Some(pos) = ctx.pointer_hover_pos() else { return };
    let zone_w = rect.width() * 0.15;
    let zone_h = rect.height() * 0.4;
    let left_rect = Rect::from_min_size(Pos2::new(rect.min.x, rect.center().y - zone_h / 2.0), Vec2::new(zone_w, zone_h));
    let right_zone = Rect::from_min_max(Pos2::new(rect.max.x - zone_w, rect.center().y - zone_h / 2.0), Pos2::new(rect.max.x, rect.center().y + zone_h / 2.0));
    let left_hover = left_rect.contains(pos);
    let right_hover = right_zone.contains(pos);
    if left_hover {
        gradient_rect(painter, left_rect, true);
        paint_chevron(painter, Pos2::new(left_rect.min.x + 5.0 + 15.0, left_rect.center().y), false);
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    } else if right_hover {
        gradient_rect(painter, right_zone, false);
        paint_chevron(painter, Pos2::new(right_zone.max.x - 5.0 - 15.0, right_zone.center().y), true);
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
}

fn gradient_rect(painter: &egui::Painter, rect: Rect, from_left: bool) {
    let inner = Color32::from_white_alpha(51);
    let outer = Color32::from_white_alpha(0);
    let (c0, c1) = if from_left { (inner, outer) } else { (outer, inner) };
    let mut mesh = Mesh::default();
    let uv = egui::epaint::WHITE_UV;
    mesh.vertices.extend_from_slice(&[
        egui::epaint::Vertex { pos: rect.left_top(), uv, color: c0 },
        egui::epaint::Vertex { pos: rect.right_top(), uv, color: c1 },
        egui::epaint::Vertex { pos: rect.left_bottom(), uv, color: c0 },
        egui::epaint::Vertex { pos: rect.right_bottom(), uv, color: c1 },
    ]);
    mesh.indices.extend_from_slice(&[0, 1, 2, 2, 1, 3]);
    painter.add(Shape::mesh(mesh));
}

fn paint_chevron(painter: &egui::Painter, center: Pos2, point_right: bool) {
    let color = Color32::from_white_alpha(153);
    let stroke = Stroke::new(3.0, color);
    let half_h = 10.5;
    let depth = 10.0;
    let tip_x = if point_right { center.x + depth / 2.0 } else { center.x - depth / 2.0 };
    let back_x = if point_right { center.x - depth / 2.0 } else { center.x + depth / 2.0 };
    painter.line_segment([Pos2::new(back_x, center.y - half_h), Pos2::new(tip_x, center.y)], stroke);
    painter.line_segment([Pos2::new(back_x, center.y + half_h), Pos2::new(tip_x, center.y)], stroke);
}

fn build_mesh(tex_id: egui::TextureId, rect: Rect, rotation: i32, flip_h: bool, flip_v: bool, exif: Option<u16>) -> Mesh {
    let mut u0 = 0.0f32;
    let mut u1 = 1.0f32;
    let mut v0 = 0.0f32;
    let mut v1 = 1.0f32;
    if flip_h { std::mem::swap(&mut u0, &mut u1); }
    if flip_v { std::mem::swap(&mut v0, &mut v1); }
    if let Some(o) = exif {
        match o {
            2 => std::mem::swap(&mut u0, &mut u1),
            4 => std::mem::swap(&mut v0, &mut v1),
            5 | 7 => { std::mem::swap(&mut u0, &mut u1); std::mem::swap(&mut v0, &mut v1); }
            _ => {}
        }
    }
    let rot = (rotation.rem_euclid(4) + if let Some(o) = exif { exif_rot(o) } else { 0 }).rem_euclid(4);
    let c = rect.center();
    let vw = rect.width() / 2.0;
    let vh = rect.height() / 2.0;
    let (hw, hh) = if rot % 2 == 1 { (vh, vw) } else { (vw, vh) };
    let corners: [(f32, f32); 4] = match rot {
        0 => [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)],
        1 => [(hw, -hh), (hw, hh), (-hw, hh), (-hw, -hh)],
        2 => [(hw, hh), (-hw, hh), (-hw, -hh), (hw, -hh)],
        _ => [(-hw, hh), (-hw, -hh), (hw, -hh), (hw, hh)],
    };
    let uvs: [(f32, f32); 4] = [(u0, v0), (u1, v0), (u1, v1), (u0, v1)];
    let mut mesh = Mesh::with_texture(tex_id);
    for i in 0..4 {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(c.x + corners[i].0, c.y + corners[i].1),
            uv: Pos2::new(uvs[i].0, uvs[i].1),
            color: Color32::WHITE,
        });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    mesh
}

fn dash_line(painter: &egui::Painter, a: Pos2, b: Pos2, stroke: Stroke, seg: f32, gap: f32) {
    let len = (b - a).length();
    if len <= 0.0 {
        return;
    }
    let dir = (b - a) / len;
    let mut t = 0.0;
    while t < len {
        let e = (t + seg).min(len);
        painter.line_segment([a + dir * t, a + dir * e], stroke);
        t += seg + gap;
    }
}
