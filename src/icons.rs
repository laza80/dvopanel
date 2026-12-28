//! Male iscrtane ikonice za donju traku (prate boje teme, oštre na svakoj veličini).

use crate::pane::Cmd;
use eframe::egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Stroke, StrokeKind};

pub fn paint(p: &Painter, r: Rect, cmd: Cmd, col: Color32) {
    let s = Stroke::new(1.4, col);
    let c = r.center();
    let u = r.width() / 16.0; // jedinica: ikonica je zamišljena na mreži 16×16
    let at = |x: f32, y: f32| -> Pos2 { pos2(r.left() + x * u, r.top() + y * u) };
    let rr = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(at(x, y), vec2(w * u, h * u));
    match cmd {
        Cmd::Rename => {
            // polje sa tekstom i kursorom
            p.rect_stroke(rr(1.5, 4.5, 13.0, 7.0), 1.5, s, StrokeKind::Middle);
            p.line_segment([at(4.0, 8.0), at(8.0, 8.0)], Stroke::new(1.6, col.gamma_multiply(0.6)));
            p.line_segment([at(10.5, 2.5), at(10.5, 13.5)], s);
            p.line_segment([at(9.0, 2.5), at(12.0, 2.5)], s);
            p.line_segment([at(9.0, 13.5), at(12.0, 13.5)], s);
        }
        Cmd::Copy => {
            p.rect_stroke(rr(5.0, 5.0, 8.5, 9.5), 1.5, s, StrokeKind::Middle);
            p.rect_stroke(rr(2.5, 1.5, 8.5, 9.5), 1.5, Stroke::new(1.4, col.gamma_multiply(0.55)), StrokeKind::Middle);
        }
        Cmd::Move => {
            p.line_segment([at(1.5, 8.0), at(10.5, 8.0)], s);
            p.line_segment([at(7.5, 5.0), at(10.5, 8.0)], s);
            p.line_segment([at(7.5, 11.0), at(10.5, 8.0)], s);
            p.line_segment([at(13.5, 3.0), at(13.5, 13.0)], Stroke::new(1.8, col));
        }
        Cmd::Mkdir => {
            folder(p, rr(1.0, 3.5, 12.0, 9.0), u, col);
            p.line_segment([at(13.0, 9.5), at(13.0, 15.0)], Stroke::new(1.6, col));
            p.line_segment([at(10.25, 12.25), at(15.75, 12.25)], Stroke::new(1.6, col));
        }
        Cmd::Delete | Cmd::DeletePermanent => {
            p.line_segment([at(2.5, 4.0), at(13.5, 4.0)], s);
            p.line_segment([at(6.0, 4.0), at(6.5, 2.0)], s);
            p.line_segment([at(6.5, 2.0), at(9.5, 2.0)], s);
            p.line_segment([at(9.5, 2.0), at(10.0, 4.0)], s);
            p.line_segment([at(3.8, 4.0), at(4.8, 14.0)], s);
            p.line_segment([at(4.8, 14.0), at(11.2, 14.0)], s);
            p.line_segment([at(11.2, 14.0), at(12.2, 4.0)], s);
            p.line_segment([at(6.8, 6.5), at(7.0, 11.5)], Stroke::new(1.2, col.gamma_multiply(0.7)));
            p.line_segment([at(9.2, 6.5), at(9.0, 11.5)], Stroke::new(1.2, col.gamma_multiply(0.7)));
        }
        Cmd::Terminal | Cmd::ExternalTerminal => {
            p.rect_stroke(rr(1.0, 2.5, 14.0, 11.0), 2.0, s, StrokeKind::Middle);
            p.line_segment([at(4.0, 6.0), at(6.5, 8.0)], s);
            p.line_segment([at(6.5, 8.0), at(4.0, 10.0)], s);
            p.line_segment([at(8.0, 10.5), at(11.5, 10.5)], s);
        }
        Cmd::View => {
            // oko
            let n = 14;
            let top: Vec<Pos2> = (0..=n).map(|i| { let x = i as f32 / n as f32; at(1.5 + 13.0 * x, 8.0 - 4.2 * (std::f32::consts::PI * x).sin()) }).collect();
            let bot: Vec<Pos2> = (0..=n).map(|i| { let x = i as f32 / n as f32; at(1.5 + 13.0 * x, 8.0 + 4.2 * (std::f32::consts::PI * x).sin()) }).collect();
            p.add(eframe::egui::Shape::line(top, s));
            p.add(eframe::egui::Shape::line(bot, s));
            p.circle_stroke(at(8.0, 8.0), 2.2 * u, s);
            let _ = c;
        }
        Cmd::Edit => {
            // olovka
            p.line_segment([at(3.0, 13.0), at(4.0, 9.8)], s);
            p.line_segment([at(3.0, 13.0), at(6.2, 12.0)], s);
            p.line_segment([at(4.0, 9.8), at(11.5, 2.3)], s);
            p.line_segment([at(6.2, 12.0), at(13.7, 4.5)], s);
            p.line_segment([at(11.5, 2.3), at(13.7, 4.5)], s);
            p.line_segment([at(10.0, 3.8), at(12.2, 6.0)], Stroke::new(1.2, col.gamma_multiply(0.6)));
        }
        Cmd::Search => {
            p.circle_stroke(at(6.5, 6.5), 4.5 * u, s);
            p.line_segment([at(10.0, 10.0), at(14.5, 14.5)], Stroke::new(2.0, col));
        }
        Cmd::Compare | Cmd::CompareDirs => {
            p.rect_stroke(rr(1.0, 2.0, 6.0, 12.0), 1.2, s, StrokeKind::Middle);
            p.rect_stroke(rr(9.0, 2.0, 6.0, 12.0), 1.2, s, StrokeKind::Middle);
            for (y, w1, w2) in [(5.0, 3.5, 3.5), (8.0, 2.5, 3.8), (11.0, 3.8, 2.0)] {
                p.line_segment([at(2.5, y), at(2.5 + w1, y)], Stroke::new(1.0, col.gamma_multiply(0.7)));
                p.line_segment([at(10.5, y), at(10.5 + w2, y)], Stroke::new(1.0, col.gamma_multiply(0.7)));
            }
        }
        Cmd::Pack => {
            boxed(p, r, u, col);
            p.line_segment([at(8.0, 1.0), at(8.0, 6.5)], s);
            p.line_segment([at(6.0, 4.5), at(8.0, 6.5)], s);
            p.line_segment([at(10.0, 4.5), at(8.0, 6.5)], s);
        }
        Cmd::Unpack => {
            boxed(p, r, u, col);
            p.line_segment([at(8.0, 1.0), at(8.0, 6.5)], s);
            p.line_segment([at(6.0, 3.0), at(8.0, 1.0)], s);
            p.line_segment([at(10.0, 3.0), at(8.0, 1.0)], s);
        }
        _ => {
            p.circle_stroke(c, 5.0 * u, s);
        }
    }
}

fn folder(p: &Painter, r: Rect, u: f32, col: Color32) {
    let s = Stroke::new(1.4, col);
    let tab = Rect::from_min_size(r.left_top(), vec2(5.0 * u, 2.0 * u));
    p.rect_stroke(tab, 1.0, s, StrokeKind::Middle);
    p.rect_stroke(Rect::from_min_max(r.left_top() + vec2(0.0, 2.0 * u), r.right_bottom()), 1.5, s, StrokeKind::Middle);
}

fn boxed(p: &Painter, r: Rect, u: f32, col: Color32) {
    let s = Stroke::new(1.4, col);
    let b = Rect::from_min_max(pos2(r.left() + 2.0 * u, r.top() + 7.5 * u), pos2(r.left() + 14.0 * u, r.top() + 14.5 * u));
    p.rect_stroke(b, 1.5, s, StrokeKind::Middle);
    p.line_segment([pos2(b.left(), b.top() + 2.5 * u), pos2(b.right(), b.top() + 2.5 * u)], Stroke::new(1.0, col.gamma_multiply(0.7)));
}
