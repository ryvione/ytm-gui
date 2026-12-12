
use egui::{Color32, Mesh, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};

pub const BG: Color32 = Color32::from_rgb(0, 0, 0);
pub const SURFACE: Color32 = Color32::from_rgb(18, 18, 18);
pub const ELEVATED: Color32 = Color32::from_rgb(36, 36, 36);
pub const HOVER: Color32 = Color32::from_rgb(42, 42, 42);
pub const DIM: Color32 = Color32::from_rgb(179, 179, 179);
pub const FAINT: Color32 = Color32::from_rgb(130, 130, 130);

pub fn accent(ui: &Ui) -> Color32 {
    ui.visuals().selection.bg_fill
}

pub fn on(c: Color32) -> Color32 {
    let l = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
    if l > 150.0 { Color32::BLACK } else { Color32::WHITE }
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    lerp(a, b, t)
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}

pub fn top_gradient(p: &egui::Painter, rect: Rect, round: f32, top: Color32, bottom: Color32) {
    let mut outline: Vec<Pos2> = Vec::new();
    let arc = |c: Pos2, a0: f32, out: &mut Vec<Pos2>| {
        for i in 0..=8 {
            let a = a0 + i as f32 / 8.0 * std::f32::consts::FRAC_PI_2;
            out.push(c + vec2(a.cos(), a.sin()) * round);
        }
    };
    arc(pos2(rect.left() + round, rect.top() + round), std::f32::consts::PI, &mut outline);
    arc(pos2(rect.right() - round, rect.top() + round), 1.5 * std::f32::consts::PI, &mut outline);
    outline.push(rect.right_bottom());
    outline.push(rect.left_bottom());
    let col = |p: Pos2| lerp(top, bottom, ((p.y - rect.top()) / rect.height()).clamp(0.0, 1.0));
    let mut m = Mesh::default();
    let c = rect.center();
    m.colored_vertex(c, col(c));
    for q in &outline {
        m.colored_vertex(*q, col(*q));
    }
    let n = outline.len() as u32;
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(Shape::mesh(m));
}

pub fn pill(ui: &mut Ui, text: &str, selected: bool, _accent: Color32) -> Response {
    let (fill, fg) = if selected { (Color32::WHITE, Color32::BLACK) } else { (ELEVATED, Color32::WHITE) };
    let b = egui::Button::new(RichText::new(text).size(13.5).color(fg)).fill(fill).corner_radius(16.0).min_size(vec2(0.0, 32.0));
    let r = ui.add(b);
    if r.hovered() && !selected {
        ui.painter().rect_filled(r.rect, 16.0, Color32::from_white_alpha(10));
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn play_circle(ui: &mut Ui, center: Pos2, radius: f32, id: egui::Id, pause: bool) -> Response {
    let rect = Rect::from_center_size(center, Vec2::splat(radius * 2.0));
    let resp = ui.interact(rect, id, Sense::click());
    let a = accent(ui);
    let k = if resp.hovered() { 1.06 } else { 1.0 };
    let p = ui.painter();
    p.circle_filled(center + vec2(0.0, 2.0), radius * k, Color32::from_black_alpha(90));
    p.circle_filled(center, radius * k, a);
    glyph(p, center, radius * 0.42 * k, pause, on(a));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn glyph(p: &egui::Painter, c: Pos2, s: f32, pause: bool, col: Color32) {
    if pause {
        let w = s * 0.42;
        p.rect_filled(Rect::from_min_max(pos2(c.x - s * 0.62, c.y - s), pos2(c.x - s * 0.62 + w, c.y + s)), 1.0, col);
        p.rect_filled(Rect::from_min_max(pos2(c.x + s * 0.62 - w, c.y - s), pos2(c.x + s * 0.62, c.y + s)), 1.0, col);
    } else {
        let pts = vec![pos2(c.x - s * 0.7, c.y - s), pos2(c.x - s * 0.7, c.y + s), pos2(c.x + s * 1.0, c.y)];
        p.add(Shape::convex_polygon(pts, col, Stroke::NONE));
    }
}

pub fn slim_bar(ui: &mut Ui, width: f32, frac: f32, id: egui::Id) -> Option<f32> {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 16.0), Sense::hover());
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    let hot = resp.hovered() || resp.dragged();
    let out = if resp.clicked() || resp.dragged() {
        resp.interact_pointer_pos().map(|p| ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0))
    } else {
        None
    };
    let f = out.unwrap_or(frac).clamp(0.0, 1.0);
    let h = if hot { 5.0 } else { 4.0 };
    let bar = Rect::from_center_size(rect.center(), vec2(rect.width(), h));
    let p = ui.painter();
    p.rect_filled(bar, h / 2.0, Color32::from_white_alpha(60));
    let fill = Rect::from_min_size(bar.min, vec2(bar.width() * f, h));
    p.rect_filled(fill, h / 2.0, if hot { accent(ui) } else { Color32::WHITE });
    if hot {
        p.circle_filled(pos2(fill.right(), bar.center().y), 6.0, Color32::WHITE);
    }
    if hot {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    out
}

pub fn eq_bars(ui: &Ui, center: Pos2, playing: bool, col: Color32) {
    let t = ui.input(|i| i.time) as f32;
    let p = ui.painter();
    for (i, ph) in [0.0f32, 1.7, 0.9].into_iter().enumerate() {
        let h = if playing { 4.0 + 8.0 * (0.5 + 0.5 * (t * 7.0 + ph * 2.0).sin()) } else { 4.0 };
        let x = center.x - 5.0 + i as f32 * 5.0;
        p.rect_filled(Rect::from_min_max(pos2(x - 1.5, center.y + 7.0 - h), pos2(x + 1.5, center.y + 7.0)), 1.0, col);
    }
    if playing {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
    }
}

pub fn avatar(ui: &mut Ui, name: &str, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let p = ui.painter();
    p.circle_filled(rect.center(), size / 2.0 + 4.0, Color32::from_black_alpha(140));
    p.circle_filled(rect.center(), size / 2.0, accent(ui));
    let letter = name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
    p.text(rect.center(), egui::Align2::CENTER_CENTER, letter, egui::FontId::proportional(size * 0.5), on(accent(ui)));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn round_icon(ui: &mut Ui, kind: crate::icons::Icon, size: f32, enabled: bool) -> Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let hot = ui.rect_contains_pointer(rect) && enabled;
    ui.painter().circle_filled(rect.center(), size / 2.0, if hot { HOVER } else { Color32::from_rgb(31, 31, 31) });
    let r = ui.put(rect, |ui: &mut Ui| ui.add_enabled_ui(enabled, |ui| crate::icons::icon(ui, kind, size * 0.42, true)).inner);
    r
}

pub fn open_url(url: &str) {
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

pub fn greeting() -> &'static str {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as libc::time_t).unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&now, &mut tm) };
    match tm.tm_hour {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}

pub fn section(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    ui.label(RichText::new(title).size(19.0).strong().color(Color32::WHITE));
    ui.add_space(8.0);
    egui::Frame::new().fill(Color32::from_rgb(24, 24, 24)).corner_radius(10.0).inner_margin(egui::Margin::symmetric(18, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
    ui.add_space(28.0);
}

pub fn setting_row(ui: &mut Ui, title: &str, desc: &str, control: impl FnOnce(&mut Ui)) {
    let w = ui.available_width();
    let cw = 340.0f32.min(w * 0.5);
    let top = ui.cursor().min;
    let left = ui
        .scope_builder(
            egui::UiBuilder::new().max_rect(Rect::from_min_size(top, vec2(w - cw - 16.0, 2000.0))).layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                ui.add_space(10.0);
                ui.label(RichText::new(title).size(15.0).color(Color32::WHITE));
                if !desc.is_empty() {
                    ui.add(egui::Label::new(RichText::new(desc).size(12.5).color(DIM)).wrap());
                }
                ui.add_space(10.0);
            },
        )
        .response
        .rect;
    let h = left.height().max(48.0);
    let right = Rect::from_min_size(pos2(top.x + w - cw, top.y), vec2(cw, h));
    ui.scope_builder(egui::UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)), control);
    ui.allocate_rect(Rect::from_min_size(top, vec2(w, h)), Sense::hover());
}

pub fn divider(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, Color32::from_white_alpha(14)));
}

pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(44.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let enabled = ui.is_enabled();
    let mut bg = lerp(Color32::from_gray(85), accent(ui), t);
    if !enabled {
        bg = bg.gamma_multiply(0.4);
    }
    let p = ui.painter();
    p.rect_filled(rect, 12.0, bg);
    let x = rect.left() + 12.0 + (rect.width() - 24.0) * t;
    p.circle_filled(pos2(x, rect.center().y), 9.0, if enabled { Color32::WHITE } else { Color32::from_gray(140) });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn swatch(ui: &mut Ui, c: Color32, selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let p = ui.painter();
    if selected || resp.hovered() {
        p.circle_stroke(rect.center(), 13.0, Stroke::new(2.0, if selected { Color32::WHITE } else { Color32::from_gray(120) }));
    }
    p.circle_filled(rect.center(), 10.0, c);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn menu_row(ui: &mut Ui, kind: crate::icons::Icon, label: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    let hot = resp.hovered();
    if hot {
        ui.painter().rect_filled(rect, 4.0, Color32::from_white_alpha(16));
    }
    let ir = Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), Vec2::splat(30.0));
    let r2 = ui.put(ir, |ui: &mut Ui| crate::icons::icon(ui, kind, 15.0, true));
    ui.painter().text(pos2(rect.left() + 42.0, rect.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(14.5), Color32::WHITE);
    resp.union(r2).on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn setting_block(ui: &mut Ui, title: &str, desc: &str, control: impl FnOnce(&mut Ui)) {
    ui.add_space(10.0);
    ui.label(RichText::new(title).size(15.0).color(Color32::WHITE));
    if !desc.is_empty() {
        ui.add(egui::Label::new(RichText::new(desc).size(12.5).color(DIM)).wrap());
    }
    ui.add_space(8.0);
    ui.horizontal_wrapped(control);
    ui.add_space(10.0);
}
