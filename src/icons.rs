//! Vector-drawn icons for the viewer chrome.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

/// Paint a 20x20-scale icon centered in the icon box, with the given color.
pub fn paint_icon(painter: &Painter, rect: Rect, name: &str, color: Color32) {
    let s = rect.width().min(rect.height()) / 20.0;
    let r = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(Pos2::new(rect.min.x + x * s, rect.min.y + y * s), Vec2::new(w * s, h * s));
    let rr = |rad: f32| egui::CornerRadius::same((rad * s) as u8);
    match name {
        "sidebar" => {
            painter.rect_stroke(r(1.5, 2.5, 17.0, 15.0), rr(2.5), Stroke::new(1.5 * s, color), egui::StrokeKind::Inside);
            painter.line_segment([Pos2::new(rect.min.x + 8.0 * s, rect.min.y + 2.5 * s), Pos2::new(rect.min.x + 8.0 * s, rect.min.y + 17.5 * s)], Stroke::new(1.5 * s, color));
            for y in [6.0f32, 10.0, 14.0] {
                painter.line_segment([Pos2::new(rect.min.x + 10.5 * s, rect.min.y + y * s), Pos2::new(rect.min.x + 16.0 * s, rect.min.y + y * s)], Stroke::new(1.3 * s, color));
            }
        }
        "play" => {
            painter.add(Shape::convex_polygon(vec![Pos2::new(rect.min.x + 6.0 * s, rect.min.y + 3.5 * s), Pos2::new(rect.min.x + 16.0 * s, rect.min.y + 10.0 * s), Pos2::new(rect.min.x + 6.0 * s, rect.min.y + 16.5 * s)], color, Stroke::NONE));
        }
        "pause" => {
            painter.rect_filled(r(5.0, 3.5, 4.0, 13.0), rr(1.0), color);
            painter.rect_filled(r(11.0, 3.5, 4.0, 13.0), rr(1.0), color);
        }
        "bookmark" | "bookmark_fill" => {
            let pts = [
                Pos2::new(rect.min.x + 5.5 * s, rect.min.y + 2.5 * s),
                Pos2::new(rect.min.x + 14.5 * s, rect.min.y + 2.5 * s),
                Pos2::new(rect.min.x + 14.5 * s, rect.min.y + 17.5 * s),
                Pos2::new(rect.min.x + 10.0 * s, rect.min.y + 13.5 * s),
                Pos2::new(rect.min.x + 5.5 * s, rect.min.y + 17.5 * s),
            ];
            if name == "bookmark_fill" {
                painter.add(Shape::convex_polygon(pts[..3].to_vec(), color, Stroke::NONE));
                painter.add(Shape::convex_polygon(pts[2..].to_vec(), color, Stroke::NONE));
            } else {
                for i in 0..5 {
                    painter.line_segment([pts[i], pts[(i + 1) % 5]], Stroke::new(1.5 * s, color));
                }
            }
        }
        "doc_text" => {
            let pts = [
                Pos2::new(rect.min.x + 4.0 * s, rect.min.y + 2.5 * s),
                Pos2::new(rect.min.x + 12.5 * s, rect.min.y + 2.5 * s),
                Pos2::new(rect.min.x + 16.0 * s, rect.min.y + 6.0 * s),
                Pos2::new(rect.min.x + 16.0 * s, rect.min.y + 17.5 * s),
                Pos2::new(rect.min.x + 4.0 * s, rect.min.y + 17.5 * s),
            ];
            for i in 0..5 {
                painter.line_segment([pts[i], pts[(i + 1) % 5]], Stroke::new(1.5 * s, color));
            }
            for y in [8.0f32, 11.0, 14.0] {
                painter.line_segment([Pos2::new(rect.min.x + 7.0 * s, rect.min.y + y * s), Pos2::new(rect.min.x + 13.0 * s, rect.min.y + y * s)], Stroke::new(1.2 * s, color));
            }
        }
        "doc_text_fill" => {
            painter.rect_filled(r(4.0, 2.0, 12.0, 16.0), rr(2.0), color);
            for y in [7.0f32, 10.0, 13.0] {
                painter.line_segment([Pos2::new(rect.min.x + 7.0 * s, rect.min.y + y * s), Pos2::new(rect.min.x + 13.0 * s, rect.min.y + y * s)], Stroke::new(1.3 * s, Color32::from_black_alpha(150)));
            }
        }
        "book_fill" => {
            let left = vec![
                Pos2::new(rect.min.x + 2.0 * s, rect.min.y + 4.5 * s),
                Pos2::new(rect.min.x + 9.5 * s, rect.min.y + 6.0 * s),
                Pos2::new(rect.min.x + 9.5 * s, rect.min.y + 16.5 * s),
                Pos2::new(rect.min.x + 2.0 * s, rect.min.y + 15.0 * s),
            ];
            let right = vec![
                Pos2::new(rect.min.x + 18.0 * s, rect.min.y + 4.5 * s),
                Pos2::new(rect.min.x + 10.5 * s, rect.min.y + 6.0 * s),
                Pos2::new(rect.min.x + 10.5 * s, rect.min.y + 16.5 * s),
                Pos2::new(rect.min.x + 18.0 * s, rect.min.y + 15.0 * s),
            ];
            painter.add(Shape::convex_polygon(left, color, Stroke::NONE));
            painter.add(Shape::convex_polygon(right, color, Stroke::NONE));
        }
        "arrow_right" => {
            let cy = rect.center().y;
            painter.line_segment([Pos2::new(rect.min.x + 3.0 * s, cy), Pos2::new(rect.min.x + 16.0 * s, cy)], Stroke::new(1.8 * s, color));
            painter.line_segment([Pos2::new(rect.min.x + 11.0 * s, cy - 5.0 * s), Pos2::new(rect.min.x + 16.0 * s, cy)], Stroke::new(1.8 * s, color));
            painter.line_segment([Pos2::new(rect.min.x + 11.0 * s, cy + 5.0 * s), Pos2::new(rect.min.x + 16.0 * s, cy)], Stroke::new(1.8 * s, color));
        }
        "arrow_left" => {
            let cy = rect.center().y;
            painter.line_segment([Pos2::new(rect.min.x + 4.0 * s, cy), Pos2::new(rect.min.x + 17.0 * s, cy)], Stroke::new(1.8 * s, color));
            painter.line_segment([Pos2::new(rect.min.x + 9.0 * s, cy - 5.0 * s), Pos2::new(rect.min.x + 4.0 * s, cy)], Stroke::new(1.8 * s, color));
            painter.line_segment([Pos2::new(rect.min.x + 9.0 * s, cy + 5.0 * s), Pos2::new(rect.min.x + 4.0 * s, cy)], Stroke::new(1.8 * s, color));
        }
        "folder" => {
            painter.rect_filled(r(2.0, 5.0, 6.0, 3.0), rr(1.0), color);
            painter.add(Shape::convex_polygon(vec![
                Pos2::new(rect.min.x + 8.0 * s, rect.min.y + 5.0 * s),
                Pos2::new(rect.min.x + 9.5 * s, rect.min.y + 7.0 * s),
                Pos2::new(rect.min.x + 8.0 * s, rect.min.y + 8.0 * s),
            ], color, Stroke::NONE));
            painter.rect_filled(r(2.0, 7.0, 16.0, 8.5), rr(1.5), color);
        }
        "photo" => {
            painter.rect_stroke(r(2.0, 3.5, 16.0, 13.0), rr(1.5), Stroke::new(1.3 * s, color), egui::StrokeKind::Inside);
            painter.circle_filled(Pos2::new(rect.min.x + 7.0 * s, rect.min.y + 7.5 * s), 1.5 * s, color);
            painter.add(Shape::convex_polygon(vec![
                Pos2::new(rect.min.x + 4.0 * s, rect.min.y + 15.5 * s),
                Pos2::new(rect.min.x + 9.5 * s, rect.min.y + 10.0 * s),
                Pos2::new(rect.min.x + 13.0 * s, rect.min.y + 13.0 * s),
                Pos2::new(rect.min.x + 15.0 * s, rect.min.y + 11.0 * s),
                Pos2::new(rect.min.x + 17.0 * s, rect.min.y + 15.5 * s),
            ], color, Stroke::NONE));
        }
        "xmark_circle" => {
            let c = rect.center();
            painter.circle_filled(c, 8.5 * s, color);
            let g = Color32::from_black_alpha(180);
            painter.line_segment([Pos2::new(c.x - 3.2 * s, c.y - 3.2 * s), Pos2::new(c.x + 3.2 * s, c.y + 3.2 * s)], Stroke::new(1.6 * s, g));
            painter.line_segment([Pos2::new(c.x + 3.2 * s, c.y - 3.2 * s), Pos2::new(c.x - 3.2 * s, c.y + 3.2 * s)], Stroke::new(1.6 * s, g));
        }
        "doc_down" => {
            painter.rect_filled(r(4.0, 2.0, 12.0, 16.0), rr(2.5), color);
            let c = Color32::from_black_alpha(170);
            let cx = rect.center().x;
            painter.line_segment([Pos2::new(cx, rect.min.y + 5.0 * s), Pos2::new(cx, rect.min.y + 12.5 * s)], Stroke::new(1.8 * s, c));
            painter.line_segment([Pos2::new(cx - 3.2 * s, rect.min.y + 9.5 * s), Pos2::new(cx, rect.min.y + 12.8 * s)], Stroke::new(1.8 * s, c));
            painter.line_segment([Pos2::new(cx + 3.2 * s, rect.min.y + 9.5 * s), Pos2::new(cx, rect.min.y + 12.8 * s)], Stroke::new(1.8 * s, c));
            painter.line_segment([Pos2::new(cx - 3.0 * s, rect.min.y + 15.0 * s), Pos2::new(cx + 3.0 * s, rect.min.y + 15.0 * s)], Stroke::new(1.6 * s, c));
        }
        "list" => {
            for y in [5.5f32, 10.0, 14.5] {
                painter.line_segment([Pos2::new(rect.min.x + 4.0 * s, rect.min.y + y * s), Pos2::new(rect.min.x + 16.0 * s, rect.min.y + y * s)], Stroke::new(1.6 * s, color));
            }
        }
        "minus" | "plus" => {
            let cy = rect.min.y + 10.0 * s;
            painter.line_segment([Pos2::new(rect.min.x + 4.0 * s, cy), Pos2::new(rect.min.x + 16.0 * s, cy)], Stroke::new(1.8 * s, color));
            if name == "plus" {
                let cx = rect.min.x + 10.0 * s;
                painter.line_segment([Pos2::new(cx, rect.min.y + 4.0 * s), Pos2::new(cx, rect.min.y + 16.0 * s)], Stroke::new(1.8 * s, color));
            }
        }
        "chevron_left" | "chevron_right" => {
            let (tx, ax) = if name == "chevron_left" { (7.5, 13.0) } else { (12.5, 7.0) };
            let cy = rect.min.y + 10.0 * s;
            painter.line_segment([Pos2::new(rect.min.x + ax * s, cy - 5.0 * s), Pos2::new(rect.min.x + tx * s, cy)], Stroke::new(1.8 * s, color));
            painter.line_segment([Pos2::new(rect.min.x + ax * s, cy + 5.0 * s), Pos2::new(rect.min.x + tx * s, cy)], Stroke::new(1.8 * s, color));
        }
        "rotate_ccw" | "rotate_cw" => {
            let ccw = name == "rotate_ccw";
            let c = Pos2::new(rect.min.x + 10.0 * s, rect.min.y + 10.0 * s);
            let rad = 6.5 * s;
            let sign = if ccw { 1.0 } else { -1.0 };
            let start = 0.8f32;
            let sweep = 4.4 * sign;
            let mut prev: Option<Pos2> = None;
            for i in 0..15 {
                let ang = start + sweep * (i as f32 / 14.0);
                let q = Pos2::new(c.x + rad * ang.cos(), c.y + rad * ang.sin());
                if let Some(p) = prev {
                    painter.line_segment([p, q], Stroke::new(1.5 * s, color));
                }
                prev = Some(q);
            }
            let tip = prev.unwrap_or(c);
            let tangent = start + sweep + sign * std::f32::consts::FRAC_PI_2;
            let back = |a: f32| Pos2::new(tip.x - 3.5 * s * a.cos(), tip.y - 3.5 * s * a.sin());
            painter.line_segment([tip, back(tangent + 0.6)], Stroke::new(1.5 * s, color));
            painter.line_segment([tip, back(tangent - 0.6)], Stroke::new(1.5 * s, color));
        }
        "lock" | "unlock" => {
            painter.rect_filled(r(4.5, 9.0, 11.0, 8.5), rr(1.8), color);
            let cx = rect.min.x + 10.0 * s;
            let cy = rect.min.y + 9.0 * s;
            let rad = 3.5 * s;
            let span = if name == "lock" { std::f32::consts::PI } else { std::f32::consts::PI * 0.7 };
            let mut prev: Option<Pos2> = None;
            for i in 0..11 {
                let ang = std::f32::consts::PI + span * (i as f32 / 10.0);
                let q = Pos2::new(cx + rad * ang.cos(), cy + rad * ang.sin());
                if let Some(p) = prev {
                    painter.line_segment([p, q], Stroke::new(1.6 * s, color));
                }
                prev = Some(q);
            }
            painter.circle_filled(Pos2::new(cx, cy + 4.0 * s), 1.2 * s, Color32::from_black_alpha(180));
        }
        "images" => {
            painter.rect_stroke(r(6.0, 3.0, 11.5, 10.5), rr(1.5), Stroke::new(1.5 * s, color), egui::StrokeKind::Inside);
            for (ax, ay, bx, by) in [
                (2.5, 8.0, 2.5, 15.5),
                (2.5, 15.5, 11.0, 15.5),
                (7.0, 12.5, 10.8, 8.7),
                (10.8, 8.7, 13.5, 11.2),
                (13.5, 11.2, 16.5, 9.0),
            ] {
                painter.line_segment([Pos2::new(rect.min.x + ax * s, rect.min.y + ay * s), Pos2::new(rect.min.x + bx * s, rect.min.y + by * s)], Stroke::new(1.5 * s, color));
            }
            painter.circle_filled(Pos2::new(rect.min.x + 9.0 * s, rect.min.y + 6.5 * s), 1.1 * s, color);
        }
        "zoom_out" | "zoom_in" => {
            painter.circle_stroke(Pos2::new(rect.min.x + 8.5 * s, rect.min.y + 8.5 * s), 5.5 * s, Stroke::new(1.5 * s, color));
            for (ax, ay, bx, by) in [(12.6, 12.6, 17.2, 17.2), (5.8, 8.5, 11.2, 8.5)] {
                painter.line_segment([Pos2::new(rect.min.x + ax * s, rect.min.y + ay * s), Pos2::new(rect.min.x + bx * s, rect.min.y + by * s)], Stroke::new(1.6 * s, color));
            }
            if name == "zoom_in" {
                painter.line_segment([Pos2::new(rect.min.x + 8.5 * s, rect.min.y + 5.8 * s), Pos2::new(rect.min.x + 8.5 * s, rect.min.y + 11.2 * s)], Stroke::new(1.6 * s, color));
            }
        }
        "columns_2" => {
            painter.rect_stroke(r(2.5, 3.0, 15.0, 14.0), rr(2.0), Stroke::new(1.5 * s, color), egui::StrokeKind::Inside);
            painter.line_segment([Pos2::new(rect.min.x + 10.0 * s, rect.min.y + 3.0 * s), Pos2::new(rect.min.x + 10.0 * s, rect.min.y + 17.0 * s)], Stroke::new(1.5 * s, color));
        }
        "arrow_left_right" => {
            for (ax, ay, bx, by) in [
                (3.0, 6.5, 17.0, 6.5),
                (6.5, 3.5, 3.0, 6.5),
                (6.5, 9.5, 3.0, 6.5),
                (3.0, 13.5, 17.0, 13.5),
                (13.5, 10.5, 17.0, 13.5),
                (13.5, 16.5, 17.0, 13.5),
            ] {
                painter.line_segment([Pos2::new(rect.min.x + ax * s, rect.min.y + ay * s), Pos2::new(rect.min.x + bx * s, rect.min.y + by * s)], Stroke::new(1.6 * s, color));
            }
        }
        "pin" => {
            for (ax, ay, bx, by) in [
                (4.0, 4.0, 16.0, 4.0),
                (6.0, 4.0, 7.5, 11.0),
                (14.0, 4.0, 12.5, 11.0),
                (7.5, 11.0, 12.5, 11.0),
                (10.0, 11.0, 10.0, 17.0),
            ] {
                painter.line_segment([Pos2::new(rect.min.x + ax * s, rect.min.y + ay * s), Pos2::new(rect.min.x + bx * s, rect.min.y + by * s)], Stroke::new(1.6 * s, color));
            }
        }
        _ => {}
    }
}
