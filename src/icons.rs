
use egui::{Color32, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Play,
    Next,
    Prev,
    Shuffle,
    Repeat,
    RepeatOne,
    Heart(bool),
    Plus,
    Queue,
    Lyrics,
    NowPlaying,
    Volume,
    Close,
    Back,
    Down,
    Home,
    Search,
    Library,
    Gear,
    User,
    External,
    SignOut,
    Share,
    Edit,
    Trash,
}

fn tri(p: &egui::Painter, a: Pos2, b: Pos2, c: Pos2, col: Color32) {
    p.add(Shape::convex_polygon(vec![a, b, c], col, Stroke::NONE));
}

pub fn icon(ui: &mut Ui, kind: Icon, size: f32, active: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size + 12.0), Sense::click());
    let hot = resp.hovered();
    let enabled = ui.is_enabled();
    let col = if !enabled { Color32::from_gray(70) } else if active { Color32::WHITE } else if hot { Color32::from_gray(235) } else { Color32::from_gray(170) };
    let col = if let Icon::Heart(true) = kind { ui.visuals().selection.bg_fill } else { col };
    let r = Rect::from_center_size(rect.center(), Vec2::splat(size));
    if let Icon::Heart(filled) = kind {
        let src = if filled { egui::include_image!("../assets/icons/heart-filled.svg") } else { egui::include_image!("../assets/icons/heart.svg") };
        egui::Image::new(src).tint(col).fit_to_exact_size(Vec2::splat(size + 2.0)).paint_at(ui, r.expand(1.0));
        return resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter();
    let (l, t, rt, b, c) = (r.left(), r.top(), r.right(), r.bottom(), r.center());
    let st = Stroke::new(2.0, col);
    match kind {
        Icon::Play => tri(p, pos2(l + size * 0.15, t), pos2(l + size * 0.15, b), pos2(rt, c.y), col),
        Icon::Next => {
            tri(p, pos2(l, t + 2.0), pos2(l, b - 2.0), pos2(rt - size * 0.2, c.y), col);
            p.rect_filled(Rect::from_min_max(pos2(rt - size * 0.2, t + 2.0), pos2(rt, b - 2.0)), 1.0, col);
        }
        Icon::Prev => {
            tri(p, pos2(rt, t + 2.0), pos2(rt, b - 2.0), pos2(l + size * 0.2, c.y), col);
            p.rect_filled(Rect::from_min_max(pos2(l, t + 2.0), pos2(l + size * 0.2, b - 2.0)), 1.0, col);
        }
        Icon::Shuffle => {
            p.line_segment([pos2(l, b - 4.0), pos2(l + size * 0.35, b - 4.0)], st);
            p.line_segment([pos2(l + size * 0.35, b - 4.0), pos2(l + size * 0.65, t + 4.0)], st);
            p.line_segment([pos2(l + size * 0.65, t + 4.0), pos2(rt - 4.0, t + 4.0)], st);
            p.line_segment([pos2(l, t + 4.0), pos2(l + size * 0.35, t + 4.0)], st);
            p.line_segment([pos2(l + size * 0.35, t + 4.0), pos2(l + size * 0.65, b - 4.0)], st);
            p.line_segment([pos2(l + size * 0.65, b - 4.0), pos2(rt - 4.0, b - 4.0)], st);
            tri(p, pos2(rt - 5.0, t), pos2(rt - 5.0, t + 8.0), pos2(rt, t + 4.0), col);
            tri(p, pos2(rt - 5.0, b - 8.0), pos2(rt - 5.0, b), pos2(rt, b - 4.0), col);
        }
        Icon::Repeat | Icon::RepeatOne => {
            p.rect_stroke(r.shrink2(vec2(1.0, size * 0.18)), 5.0, st, egui::StrokeKind::Inside);
            tri(p, pos2(rt - 6.0, t + size * 0.18 - 4.0), pos2(rt - 6.0, t + size * 0.18 + 4.0), pos2(rt - 1.0, t + size * 0.18), col);
            if kind == Icon::RepeatOne {
                p.text(c, egui::Align2::CENTER_CENTER, "1", egui::FontId::proportional(size * 0.55), col);
            }
        }
        Icon::Heart(_) => {}
        Icon::Plus => {
            p.line_segment([pos2(c.x, t + 2.0), pos2(c.x, b - 2.0)], st);
            p.line_segment([pos2(l + 2.0, c.y), pos2(rt - 2.0, c.y)], st);
        }
        Icon::Queue => {
            for i in 0..3 {
                let y = t + 3.0 + i as f32 * (size - 6.0) / 2.0;
                p.line_segment([pos2(l, y), pos2(rt - size * 0.3, y)], st);
            }
            tri(p, pos2(rt - size * 0.25, c.y - 3.0), pos2(rt - size * 0.25, c.y + 7.0), pos2(rt, c.y + 2.0), col);
        }
        Icon::Lyrics => {
            p.rect_stroke(r.shrink2(vec2(0.0, 1.0)), 4.0, st, egui::StrokeKind::Inside);
            for (i, f) in [0.62, 0.8, 0.45].into_iter().enumerate() {
                let y = t + size * (0.3 + 0.2 * i as f32);
                p.line_segment([pos2(l + size * 0.2, y), pos2(l + size * (0.2 + f * 0.6), y)], Stroke::new(1.6, col));
            }
        }
        Icon::NowPlaying => {
            p.rect_stroke(r.shrink2(vec2(0.0, 1.0)), 4.0, st, egui::StrokeKind::Inside);
            p.rect_filled(Rect::from_min_max(pos2(c.x + size * 0.05, c.y - size * 0.18), pos2(rt - size * 0.12, b - size * 0.2)), 2.0, col);
        }
        Icon::Volume => {
            p.rect_filled(Rect::from_min_max(pos2(l, c.y - size * 0.18), pos2(l + size * 0.22, c.y + size * 0.18)), 0.0, col);
            tri(p, pos2(l + size * 0.22, c.y - size * 0.18), pos2(l + size * 0.22, c.y + size * 0.18), pos2(l + size * 0.6, b - 2.0), col);
            tri(p, pos2(l + size * 0.22, c.y - size * 0.18), pos2(l + size * 0.6, t + 2.0), pos2(l + size * 0.6, b - 2.0), col);
            p.line_segment([pos2(rt - 4.0, c.y - 5.0), pos2(rt - 4.0, c.y + 5.0)], st);
        }
        Icon::Close => {
            p.line_segment([pos2(l + 3.0, t + 3.0), pos2(rt - 3.0, b - 3.0)], st);
            p.line_segment([pos2(l + 3.0, b - 3.0), pos2(rt - 3.0, t + 3.0)], st);
        }
        Icon::Down => {
            p.line_segment([pos2(l + 1.0, t + 5.0), pos2(c.x, b - 5.0)], st);
            p.line_segment([pos2(c.x, b - 5.0), pos2(rt - 1.0, t + 5.0)], st);
        }
        Icon::Home => {
            let roof = [pos2(l, c.y - 1.0), pos2(c.x, t + 1.0), pos2(rt, c.y - 1.0)];
            p.line_segment([roof[0], roof[1]], st);
            p.line_segment([roof[1], roof[2]], st);
            p.line_segment([pos2(l + size * 0.16, c.y - 3.0), pos2(l + size * 0.16, b - 1.0)], st);
            p.line_segment([pos2(rt - size * 0.16, c.y - 3.0), pos2(rt - size * 0.16, b - 1.0)], st);
            p.line_segment([pos2(l + size * 0.16, b - 1.0), pos2(c.x - size * 0.12, b - 1.0)], st);
            p.line_segment([pos2(c.x + size * 0.12, b - 1.0), pos2(rt - size * 0.16, b - 1.0)], st);
            p.line_segment([pos2(c.x - size * 0.12, b - 1.0), pos2(c.x - size * 0.12, c.y + size * 0.12)], st);
            p.line_segment([pos2(c.x + size * 0.12, b - 1.0), pos2(c.x + size * 0.12, c.y + size * 0.12)], st);
            p.line_segment([pos2(c.x - size * 0.12, c.y + size * 0.12), pos2(c.x + size * 0.12, c.y + size * 0.12)], st);
        }
        Icon::Search => {
            let rr = size * 0.32;
            let cc = pos2(l + size * 0.42, t + size * 0.42);
            p.circle_stroke(cc, rr, st);
            p.line_segment([cc + vec2(rr * 0.72, rr * 0.72), pos2(rt - 1.0, b - 1.0)], Stroke::new(2.4, col));
        }
        Icon::Library => {
            p.line_segment([pos2(l + 2.0, t + 1.0), pos2(l + 2.0, b - 1.0)], st);
            p.line_segment([pos2(l + size * 0.32, t + 1.0), pos2(l + size * 0.32, b - 1.0)], st);
            p.line_segment([pos2(l + size * 0.56, t + 3.0), pos2(rt - 1.0, b - 1.0)], st);
        }
        Icon::Gear => {
            let rr = size * 0.5;
            for i in 0..8 {
                let a = i as f32 / 8.0 * std::f32::consts::TAU;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * rr * 0.62, c + d * rr * 0.98], Stroke::new(3.0, col));
            }
            p.circle_stroke(c, rr * 0.62, st);
            p.circle_filled(c, rr * 0.22, col);
        }
        Icon::User => {
            p.circle_stroke(pos2(c.x, t + size * 0.3), size * 0.22, st);
            let pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let a = std::f32::consts::PI + i as f32 / 16.0 * std::f32::consts::PI;
                    pos2(c.x + a.cos() * size * 0.42, b - 1.0 + a.sin() * size * 0.36)
                })
                .collect();
            p.add(Shape::line(pts, st));
        }
        Icon::External => {
            let k = size * 0.42;
            p.line_segment([pos2(l + 1.0, t + k), pos2(l + 1.0, b - 1.0)], st);
            p.line_segment([pos2(l + 1.0, b - 1.0), pos2(rt - k, b - 1.0)], st);
            p.line_segment([pos2(rt - 1.0, b - k), pos2(rt - 1.0, b - 1.0 - size * 0.18)], st);
            p.line_segment([pos2(l + 1.0, t + k), pos2(l + k - size * 0.12, t + k)], st);
            p.line_segment([pos2(c.x - 1.0, c.y + 1.0), pos2(rt, t)], st);
            p.line_segment([pos2(rt - size * 0.38, t), pos2(rt, t)], st);
            p.line_segment([pos2(rt, t), pos2(rt, t + size * 0.38)], st);
        }
        Icon::SignOut => {
            p.line_segment([pos2(l + size * 0.45, t + 1.0), pos2(l + 1.0, t + 1.0)], st);
            p.line_segment([pos2(l + 1.0, t + 1.0), pos2(l + 1.0, b - 1.0)], st);
            p.line_segment([pos2(l + 1.0, b - 1.0), pos2(l + size * 0.45, b - 1.0)], st);
            p.line_segment([pos2(l + size * 0.35, c.y), pos2(rt, c.y)], st);
            p.line_segment([pos2(rt - size * 0.25, c.y - size * 0.25), pos2(rt, c.y)], st);
            p.line_segment([pos2(rt - size * 0.25, c.y + size * 0.25), pos2(rt, c.y)], st);
        }
        Icon::Share => {
            let a = pos2(rt - size * 0.18, t + size * 0.18);
            let m = pos2(l + size * 0.18, c.y);
            let z = pos2(rt - size * 0.18, b - size * 0.18);
            p.line_segment([a, m], Stroke::new(1.6, col));
            p.line_segment([z, m], Stroke::new(1.6, col));
            for q in [a, m, z] {
                p.circle_filled(q, size * 0.17, col);
            }
        }
        Icon::Edit => {
            let tip = pos2(l + size * 0.1, b - size * 0.1);
            let top = pos2(rt - size * 0.12, t + size * 0.12);
            let along = (top - tip).normalized();
            let d = vec2(along.y, -along.x) * -size * 0.11;
            let neck = tip + along * size * 0.26;
            p.add(Shape::closed_line(vec![tip, neck + d, top + d, top - d, neck - d], st));
            p.line_segment([neck + d, neck - d], Stroke::new(1.2, col));
        }
        Icon::Trash => {
            p.line_segment([pos2(l + 1.0, t + size * 0.22), pos2(rt - 1.0, t + size * 0.22)], st);
            p.line_segment([pos2(c.x - size * 0.14, t + 1.5), pos2(c.x + size * 0.14, t + 1.5)], st);
            let body = Rect::from_min_max(pos2(l + size * 0.16, t + size * 0.22), pos2(rt - size * 0.16, b - 1.0));
            p.rect_stroke(body, 2.0, st, egui::StrokeKind::Inside);
            for x in [c.x - size * 0.1, c.x + size * 0.1] {
                p.line_segment([pos2(x, t + size * 0.4), pos2(x, b - size * 0.2)], Stroke::new(1.4, col));
            }
        }
        Icon::Back => {
            p.line_segment([pos2(l + 2.0, c.y), pos2(rt - 2.0, c.y)], st);
            p.line_segment([pos2(l + 2.0, c.y), pos2(c.x, t + 3.0)], st);
            p.line_segment([pos2(l + 2.0, c.y), pos2(c.x, b - 3.0)], st);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn logo(ui: &mut Ui, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    let (c, r) = (rect.center(), size / 2.0);
    p.circle_filled(c, r, Color32::from_rgb(255, 0, 0));
    p.circle_stroke(c, r * 0.70, Stroke::new((size * 0.045).max(1.2), Color32::WHITE));
    let k = r * 0.36;
    tri(p, pos2(c.x - k * 0.7, c.y - k), pos2(c.x - k * 0.7, c.y + k), pos2(c.x + k * 1.05, c.y), Color32::WHITE);
    resp
}

pub fn window_icon() -> egui::IconData {
    let n: usize = 128;
    let mut rgba = vec![0u8; n * n * 4];
    let ss = 4;
    for y in 0..n {
        for x in 0..n {
            let (mut red, mut white) = (0.0f32, 0.0f32);
            for sy in 0..ss {
                for sx in 0..ss {
                    let px = (x as f32 + (sx as f32 + 0.5) / ss as f32) / n as f32 - 0.5;
                    let py = (y as f32 + (sy as f32 + 0.5) / ss as f32) / n as f32 - 0.5;
                    let d = (px * px + py * py).sqrt();
                    if d <= 0.5 {
                        let ring = (d - 0.35).abs() <= 0.0225;
                        let (ax, ay, bx, by, cx, cy) = (-0.09, -0.18, -0.09, 0.18, 0.17, 0.0);
                        let s1 = (px - bx) * (ay - by) - (ax - bx) * (py - by);
                        let s2 = (px - cx) * (by - cy) - (bx - cx) * (py - cy);
                        let s3 = (px - ax) * (cy - ay) - (cx - ax) * (py - ay);
                        let tri = (s1 < 0.0 && s2 < 0.0 && s3 < 0.0) || (s1 > 0.0 && s2 > 0.0 && s3 > 0.0);
                        if ring || tri { white += 1.0 } else { red += 1.0 }
                    }
                }
            }
            let tot = (ss * ss) as f32;
            let a = (red + white) / tot;
            if a > 0.0 {
                let w = white / (red + white);
                let i = (y * n + x) * 4;
                rgba[i] = 255;
                rgba[i + 1] = (255.0 * w) as u8;
                rgba[i + 2] = (255.0 * w) as u8;
                rgba[i + 3] = (255.0 * a) as u8;
            }
        }
    }
    egui::IconData { rgba, width: n as u32, height: n as u32 }
}
