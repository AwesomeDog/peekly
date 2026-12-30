//! Keyboard and mouse input handling (PRD section 4 shortcuts).

use super::*;
use egui::{Context, Event, Key, Modifiers, Rect, ViewportCommand};

impl App {
    pub(crate) fn handle_keys(&mut self, ctx: &Context) {
        let (events, star) = ctx.input(|i| {
            let keys: Vec<(Key, Modifiers)> = i
                .events
                .iter()
                .filter_map(|e| match e {
                    Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                    _ => None,
                })
                .collect();
            // "*" has no egui PageKey (Shift+8 / numpad multiply): read it from text input.
            let star = i.events.iter().any(|e| matches!(e, Event::Text(t) if t == "*"));
            (keys, star)
        });
        if star {
            self.set_zoom_mode(ZoomMode::Actual);
        }
        for (key, m) in events {
            let ctrl = m.ctrl;
            let alt = m.alt;
            let shift = m.shift;
            if (key == Key::Escape && !ctrl && !alt) || (key == Key::X && !ctrl && !alt && !shift) || (key == Key::W && ctrl && !alt) {
                ctx.send_viewport_cmd(ViewportCommand::Close);
                continue;
            }
            if ctrl && alt && shift && key == Key::C {
                self.copy_path();
                continue;
            }
            if ctrl && !alt {
                match key {
                    Key::O => { self.open_file_dialog(); continue; }
                    Key::A => { self.toggle_always_on_top(ctx); continue; }
                    Key::R => { self.rotate(1); continue; }
                    Key::L => { self.rotate(3); continue; }
                    Key::M => { self.flip_h = !self.flip_h; continue; }
                    Key::F => { self.flip_v = !self.flip_v; continue; }
                    Key::C if !shift => { self.copy_bitmap(); continue; }
                    Key::G => { self.open_image_picker(); continue; }
                    Key::B => { self.toggle_bookmark(); continue; }
                    Key::OpenBracket => { self.goto_prev_bookmark(); continue; }
                    Key::CloseBracket => { self.goto_next_bookmark(); continue; }
                    Key::E => { self.dialog = Dialog::BookmarksList; continue; }
                    Key::Comma => { self.dialog = Dialog::Settings; continue; }
                    Key::PageDown => { let t = (self.current + 10).min(self.page_count().saturating_sub(1)); self.goto(t); continue; }
                    Key::PageUp => { let t = self.current.saturating_sub(10); self.goto(t); continue; }
                    Key::Num1 | Key::Num2 | Key::Num3 | Key::Num4 | Key::Num5 | Key::Num6 | Key::Num7 | Key::Num8 | Key::Num9 => {
                        let secs = match key {
                            Key::Num1 => 1.0, Key::Num2 => 2.0, Key::Num3 => 3.0, Key::Num4 => 4.0, Key::Num5 => 5.0,
                            Key::Num6 => 6.0, Key::Num7 => 7.0, Key::Num8 => 8.0, _ => 9.0,
                        };
                        self.start_slideshow(secs);
                        continue;
                    }
                    Key::Num0 => { self.stop_slideshow(); continue; }
                    Key::Enter => { self.reveal_current(); continue; }
                    _ => {}
                }
            }
            if alt {
                match key {
                    Key::ArrowRight => { self.rotate(1); continue; }
                    Key::ArrowLeft => { self.rotate(3); continue; }
                    Key::ArrowUp => { self.reset_transform(); continue; }
                    Key::Enter => { self.toggle_fullscreen(ctx); continue; }
                    Key::T => { self.alpha_enabled = !self.alpha_enabled; continue; }
                    Key::PageUp => { self.subpage(false); continue; }
                    Key::PageDown => { self.subpage(true); continue; }
                    _ => {}
                }
            }
            if shift && key == Key::Delete {
                self.pending_delete = self.current_file_path();
                self.dialog = Dialog::ConfirmPermanentDelete;
                continue;
            }
            if ctrl || alt {
                continue;
            }
            match key {
                Key::PageDown | Key::ArrowDown => self.next(),
                Key::PageUp | Key::ArrowUp => self.prev(),
                Key::ArrowRight => self.prev_of_reading_order(),
                Key::ArrowLeft => self.next_of_reading_order(),
                Key::Backspace => self.prev(),
                Key::Space => { if shift { self.prev() } else { self.next() } }
                Key::Home => self.goto(0),
                Key::End => self.goto(self.page_count().saturating_sub(1)),
                Key::OpenBracket => { self.jump_unit(false); }
                Key::CloseBracket => { self.jump_unit(true); }
                Key::Plus | Key::Equals => self.zoom_in(),
                Key::Minus => self.zoom_out(),
                // egui reports main-row 0 and numpad 0 as the same key; 0 is "actual size".
                Key::Num0 => self.set_zoom_mode(ZoomMode::Actual),
                Key::Num1 | Key::Num9 => self.set_zoom_mode(ZoomMode::FitWindow),
                // Shift+8 is "*" on most layouts, handled through text input above.
                Key::Num8 if !shift => self.set_zoom_mode(ZoomMode::FitWidth),
                Key::Num7 => self.set_spread(SpreadMode::LeftToRight),
                Key::Num6 => self.set_spread(SpreadMode::RightToLeft),
                Key::Num2 => {
                    self.spread = match self.spread {
                        SpreadMode::Single => SpreadMode::LeftToRight,
                        SpreadMode::LeftToRight => SpreadMode::RightToLeft,
                        SpreadMode::RightToLeft => SpreadMode::LeftToRight,
                    };
                }
                Key::N | Key::F11 => self.toggle_fullscreen(ctx),
                Key::F2 => self.open_file_dialog(),
                Key::F => self.open_folder_dialog(),
                Key::F4 => self.close_current(),
                Key::F5 => self.dialog = Dialog::Settings,
                Key::F3 => self.open_bookmark_edit(None),
                Key::B => self.toggle_bookmark(),
                Key::P => self.anim_playing = !self.anim_playing,
                Key::Comma => { self.anim_playing = false; self.step_frame(false); }
                Key::Period => { self.anim_playing = false; self.step_frame(true); }
                Key::Tab => {
                    self.show_exif = !self.show_exif;
                    if self.show_exif { self.load_info(); }
                }
                Key::Delete => self.trash_current(),
                Key::Backtick => {
                    if shift { self.bottom_locked = !self.bottom_locked; } else { self.top_locked = !self.top_locked; }
                }
                Key::Questionmark => self.show_help = !self.show_help,
                _ => {}
            }
        }
    }

    pub(crate) fn handle_mouse(&mut self, ctx: &Context, rect: Rect) {
        let (scroll, raw_scroll, zoomdelta, middle, ctrl, pointer_pos) = ctx.input(|i| {
            let scroll = if i.modifiers.ctrl { 0.0 } else { i.smooth_scroll_delta.y };
            // Wheel notches as page steps: line units count directly, pixel units by ~60 points.
            let raw: f32 = if i.modifiers.ctrl {
                0.0
            } else {
                i.events
                    .iter()
                    .map(|e| match e {
                        Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, .. } => delta.y / 60.0,
                        Event::MouseWheel { delta, .. } => delta.y.signum(),
                        _ => 0.0,
                    })
                    .sum()
            };
            let zoom = if i.modifiers.ctrl { i.zoom_delta() } else { 1.0 };
            let middle = i.pointer.button_clicked(egui::PointerButton::Middle);
            (scroll, raw, zoom, middle, i.modifiers.ctrl, i.pointer.hover_pos())
        });
        if let Some(pos) = pointer_pos {
            if rect.contains(pos) {
                if middle {
                    if ctrl { self.set_zoom_mode(ZoomMode::Actual); } else { self.toggle_fullscreen(ctx); }
                }
                if zoomdelta != 1.0 {
                    self.zoom_by(zoomdelta);
                } else if scroll != 0.0 || raw_scroll != 0.0 {
                    // Scroll through an image taller than the window before turning the page.
                    let limit = self.view_overflow.y / 2.0;
                    let dir = if raw_scroll != 0.0 { raw_scroll } else { scroll };
                    let at_edge = if dir > 0.0 { self.pan.y >= limit - 0.5 } else { self.pan.y <= -limit + 0.5 };
                    if limit > 0.5 && !at_edge {
                        self.pan.y = (self.pan.y + scroll).clamp(-limit, limit);
                    } else if raw_scroll != 0.0 {
                        self.wheel_accum += raw_scroll;
                        if self.wheel_accum >= 1.0 {
                            self.wheel_accum = 0.0;
                            self.prev();
                        } else if self.wheel_accum <= -1.0 {
                            self.wheel_accum = 0.0;
                            self.next();
                        }
                    }
                }
            }
        }
    }
}
