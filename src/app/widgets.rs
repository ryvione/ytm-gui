use super::*;

pub(in crate::app) fn paint_art(ui: &egui::Ui, rect: egui::Rect, url: Option<String>, round: f32) {
    let Some(u) = url else {
        ui.painter().rect_filled(rect, round, CARD);
        return;
    };
    if !ui.is_rect_visible(rect) {
        return;
    }
    let want = rect.width() * ui.ctx().pixels_per_point();
    let px = [64.0, 128.0, 256.0, 360.0, 544.0].into_iter().find(|b| *b >= want).unwrap_or(544.0) as u32;
    let uri = sized(&u, px);
    let crop = uri.contains("i.ytimg.com/vi/");
    IMG_USED.lock().unwrap().insert(uri.clone(), Instant::now());
    let mut img = egui::Image::from_uri(uri).fit_to_exact_size(rect.size()).corner_radius(round);
    if crop {
        img = img.uv(egui::Rect::from_min_max(egui::pos2(0.125, 0.0), egui::pos2(0.875, 1.0)));
    }
    img.paint_at(ui, rect);
}

pub(in crate::app) fn evict_images(ctx: &egui::Context) {
    let mut used = IMG_USED.lock().unwrap();
    let stale: Vec<String> = used.iter().filter(|(_, t)| t.elapsed() > Duration::from_secs(20)).map(|(u, _)| u.clone()).collect();
    for u in stale {
        ctx.forget_image(&u);
        used.remove(&u);
    }
}

pub(in crate::app) fn thumb(ui: &mut egui::Ui, url: Option<String>, size: f32, round: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    paint_art(ui, rect, url, round);
    resp
}

pub(in crate::app) fn ellipsize(s: &str, max: usize) -> String {
    if s.chars().count() <= max { s.to_string() } else { format!("{}\u{2026}", s.chars().take(max.saturating_sub(1)).collect::<String>()) }
}

pub(in crate::app) fn request_menu(item: &Item, pos: egui::Pos2, qidx: Option<usize>) {
    *MENU_REQ.lock().unwrap() = Some(MenuReq { item: item.clone(), pos, qidx });
}

pub(in crate::app) fn dots_button(ui: &mut egui::Ui, center: egui::Pos2, id: egui::Id, bg: Color32) -> egui::Response {
    let r = egui::Rect::from_center_size(center, Vec2::splat(26.0));
    let resp = ui.interact(r, id, Sense::click());
    ui.painter().rect_filled(r, 13.0, bg);
    let col = if resp.hovered() { Color32::WHITE } else { Color32::from_gray(200) };
    for d in [-5.0f32, 0.0, 5.0] {
        ui.painter().circle_filled(center + Vec2::new(0.0, d), 1.9, col);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(in crate::app) fn hover_prefetch(ui: &egui::Ui, resp: &egui::Response, item: &Item) {
    let Some(id) = item.video_id.clone().filter(|_| item.kind == Kind::Song) else { return };
    if !resp.contains_pointer() {
        return;
    }
    let mut h = HOVER_PF.lock().unwrap();
    match &mut *h {
        Some((hid, t, sent)) if *hid == id => {
            if !*sent {
                if t.elapsed() >= Duration::from_millis(350) {
                    *sent = true;
                    PREFETCH.lock().unwrap().push(id);
                } else {
                    ui.ctx().request_repaint_after(Duration::from_millis(400));
                }
            }
        }
        _ => {
            *h = Some((id, Instant::now(), false));
            ui.ctx().request_repaint_after(Duration::from_millis(400));
        }
    }
}

pub(in crate::app) fn fit(s: &str, max_w: f32, size: f32) -> String {
    ellipsize(s, ((max_w / (size * 0.47)) as usize).max(4))
}

pub(in crate::app) fn card(ui: &mut egui::Ui, item: &Item) -> bool {
    let w = 184.0;
    let pad = 12.0;
    let art = w - 2.0 * pad;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, art + pad + 62.0), Sense::click());
    let hover = resp.contains_pointer();
    hover_prefetch(ui, &resp, item);
    let t = ui.ctx().animate_bool_with_time(resp.id.with("hov"), hover, 0.15);
    let mut clicked = resp.clicked();
    if ui.is_rect_visible(rect) {
        if t > 0.0 {
            ui.painter().rect_filled(rect, 8.0, HOVER.gamma_multiply(t));
        }
        let round = if item.kind == Kind::Artist { art / 2.0 } else { 6.0 };
        let ar = egui::Rect::from_min_size(rect.min + Vec2::splat(pad), Vec2::splat(art));
        ui.painter().rect_filled(ar.translate(Vec2::new(0.0, 4.0)), round, Color32::from_black_alpha(70));
        paint_art(ui, ar, item.art(), round);
        let p = ui.painter();
        p.text(egui::pos2(ar.left(), ar.bottom() + 18.0), egui::Align2::LEFT_CENTER, fit(&item.title, art, 15.0), egui::FontId::proportional(15.0), Color32::WHITE);
        p.text(egui::pos2(ar.left(), ar.bottom() + 39.0), egui::Align2::LEFT_CENTER, fit(&item.subtitle, art, 13.0), egui::FontId::proportional(13.0), DIM);
        if t > 0.01 {
            let c = egui::pos2(ar.right() - 28.0, ar.bottom() - 28.0 + 10.0 * (1.0 - t));
            if play_circle(ui, c, 22.0 * (0.85 + 0.15 * t), resp.id.with("play"), false).clicked() {
                clicked = true;
            }
            let d = dots_button(ui, ar.right_top() + Vec2::new(-20.0, 20.0), resp.id.with("dots"), Color32::from_black_alpha(190));
            if d.clicked() {
                request_menu(item, d.rect.left_bottom(), None);
            }
        }
    }
    if resp.secondary_clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            request_menu(item, p, None);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    clicked
}

pub(in crate::app) fn quick_tile(ui: &mut egui::Ui, item: &Item, w: f32) -> bool {
    let h = 64.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let hover = resp.contains_pointer();
    hover_prefetch(ui, &resp, item);
    let mut clicked = resp.clicked();
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, 6.0, Color32::from_white_alpha(if hover { 32 } else { 18 }));
        paint_art(ui, egui::Rect::from_min_size(rect.min, Vec2::splat(h)), item.art(), 6.0);
        let text_w = w - h - if hover { 64.0 } else { 24.0 };
        ui.painter().text(egui::pos2(rect.left() + h + 14.0, rect.center().y), egui::Align2::LEFT_CENTER, fit(&item.title, text_w, 15.0), egui::FontId::proportional(15.0), Color32::WHITE);
        if hover && play_circle(ui, egui::pos2(rect.right() - 30.0, rect.center().y), 17.0, resp.id.with("play"), false).clicked() {
            clicked = true;
        }
    }
    if resp.secondary_clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            request_menu(item, p, None);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    clicked
}

pub(in crate::app) fn top_result(ui: &mut egui::Ui, item: &Item, w: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 220.0), Sense::click());
    let hover = resp.contains_pointer();
    hover_prefetch(ui, &resp, item);
    let mut clicked = resp.clicked();
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, 8.0, if hover { HOVER } else { Color32::from_rgb(28, 28, 28) });
        let round = if item.kind == Kind::Artist { 46.0 } else { 6.0 };
        let ar = egui::Rect::from_min_size(rect.min + Vec2::splat(20.0), Vec2::splat(92.0));
        paint_art(ui, ar, item.art(), round);
        let p = ui.painter();
        p.text(egui::pos2(rect.left() + 20.0, ar.bottom() + 30.0), egui::Align2::LEFT_CENTER, fit(&item.title, w - 40.0, 28.0), egui::FontId::proportional(28.0), Color32::WHITE);
        let kind = match item.kind {
            Kind::Song => "Song",
            Kind::Album => "Album",
            Kind::Artist => "Artist",
            Kind::Playlist => "Playlist",
            Kind::Other => "",
        };
        let kr = p.text(egui::pos2(rect.left() + 32.0, ar.bottom() + 66.0), egui::Align2::LEFT_CENTER, kind, egui::FontId::proportional(12.5), Color32::WHITE);
        p.rect_filled(kr.expand2(Vec2::new(12.0, 5.0)), 12.0, Color32::from_black_alpha(120));
        p.text(egui::pos2(rect.left() + 32.0, ar.bottom() + 66.0), egui::Align2::LEFT_CENTER, kind, egui::FontId::proportional(12.5), Color32::WHITE);
        if !item.artist.is_empty() && item.kind != Kind::Artist {
            p.text(egui::pos2(kr.right() + 22.0, ar.bottom() + 66.0), egui::Align2::LEFT_CENTER, fit(&item.artist, w - 160.0, 13.0), egui::FontId::proportional(13.0), DIM);
        }
        if hover && play_circle(ui, egui::pos2(rect.right() - 44.0, rect.bottom() - 44.0), 24.0, resp.id.with("play"), false).clicked() {
            clicked = true;
        }
    }
    if resp.secondary_clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            request_menu(item, p, None);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    clicked
}

pub(in crate::app) fn nav_item(ui: &mut egui::Ui, ic: Icon, label: &str, sel: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.0), Sense::click());
    let hot = resp.hovered();
    let col = if sel || hot { Color32::WHITE } else { DIM };
    let ir = egui::Rect::from_center_size(egui::pos2(rect.left() + 20.0, rect.center().y), Vec2::splat(34.0));
    let r2 = ui.put(ir, |ui: &mut egui::Ui| icon(ui, ic, 20.0, sel || hot));
    ui.painter().text(egui::pos2(rect.left() + 46.0, rect.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(15.5), col);
    resp.union(r2).on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[allow(clippy::too_many_arguments)]
pub(in crate::app) fn lib_item(ui: &mut egui::Ui, art: Option<String>, round: f32, title: &str, sub: &str, sel: bool, liked_tile: bool, w: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 60.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let hot = resp.hovered();
    if sel || hot {
        ui.painter().rect_filled(rect, 6.0, if sel { ELEVATED } else { Color32::from_rgb(26, 26, 26) });
    }
    let ar = egui::Rect::from_min_size(rect.min + Vec2::new(6.0, 6.0), Vec2::splat(48.0));
    let mut resp = resp;
    if liked_tile {
        let a = accent(ui);
        top_gradient(ui.painter(), ar, 4.0, mix(a, Color32::WHITE, 0.35), mix(a, Color32::BLACK, 0.45));
        let r2 = ui.put(egui::Rect::from_center_size(ar.center(), Vec2::splat(30.0)), |ui: &mut egui::Ui| icon(ui, Icon::Heart(false), 16.0, true));
        resp = resp.union(r2);
    } else {
        paint_art(ui, ar, art, round);
    }
    let tw = w - 74.0;
    let p = ui.painter();
    p.text(egui::pos2(rect.left() + 66.0, rect.top() + 21.0), egui::Align2::LEFT_CENTER, fit(title, tw, 15.0), egui::FontId::proportional(15.0), if sel { accent(ui) } else { Color32::WHITE });
    p.text(egui::pos2(rect.left() + 66.0, rect.top() + 41.0), egui::Align2::LEFT_CENTER, fit(sub, tw, 13.0), egui::FontId::proportional(13.0), DIM);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(in crate::app) fn row(ui: &mut egui::Ui, item: &Item, width: f32, current: bool) -> egui::Response {
    row_q(ui, item, width, current, None)
}

pub(in crate::app) fn row_q(ui: &mut egui::Ui, item: &Item, width: f32, current: bool, qidx: Option<usize>) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 58.0), Sense::click());
    let hover = resp.contains_pointer();
    hover_prefetch(ui, &resp, item);
    if ui.is_rect_visible(rect) {
        if hover || current {
            ui.painter().rect_filled(rect, 6.0, if hover { HOVER } else { Color32::from_rgb(28, 28, 28) });
        }
        let round = if item.kind == Kind::Artist { 23.0 } else { 4.0 };
        let img = egui::Rect::from_min_size(rect.min + Vec2::new(6.0, 6.0), Vec2::splat(46.0));
        paint_art(ui, img, item.art(), round);
        if hover && item.kind == Kind::Song {
            ui.painter().rect_filled(img, 4.0, Color32::from_black_alpha(130));
            glyph(ui.painter(), img.center(), 8.0, false, Color32::WHITE);
        }
        let x = rect.min.x + 64.0;
        let tw = width - 64.0 - 110.0;
        let tcol = if current { accent(ui) } else { Color32::WHITE };
        let p = ui.painter();
        p.text(egui::pos2(x, rect.min.y + 20.0), egui::Align2::LEFT_CENTER, fit(&item.title, tw, 15.0), egui::FontId::proportional(15.0), tcol);
        p.text(egui::pos2(x, rect.min.y + 40.0), egui::Align2::LEFT_CENTER, fit(&item.subtitle, tw, 13.0), egui::FontId::proportional(13.0), DIM);
        if !item.duration.is_empty() {
            p.text(egui::pos2(rect.max.x - 14.0, rect.center().y), egui::Align2::RIGHT_CENTER, &item.duration, egui::FontId::proportional(13.0), DIM);
        }
        if hover {
            let d = dots_button(ui, egui::pos2(rect.max.x - 70.0, rect.center().y), resp.id.with("dots"), HOVER);
            if d.clicked() {
                request_menu(item, d.rect.left_bottom(), qidx);
            }
        }
    }
    if resp.secondary_clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            request_menu(item, pos, qidx);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn table_cols(width: f32) -> Option<(f32, f32)> {
    (width >= 760.0).then(|| (104.0 + (width - 224.0) * 0.45, 104.0 + (width - 224.0) * 0.78))
}

pub(in crate::app) fn table_header(ui: &mut egui::Ui, width: f32, album: bool, added: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::hover());
    let p = ui.painter();
    let f = egui::FontId::proportional(13.0);
    p.text(egui::pos2(r.left() + 24.0, r.center().y), egui::Align2::CENTER_CENTER, "#", f.clone(), FAINT);
    p.text(egui::pos2(r.left() + 52.0, r.center().y), egui::Align2::LEFT_CENTER, "Title", f.clone(), FAINT);
    if let Some((ax, dx)) = table_cols(width) {
        if album {
            p.text(egui::pos2(r.left() + ax, r.center().y), egui::Align2::LEFT_CENTER, "Album", f.clone(), FAINT);
        }
        if added {
            p.text(egui::pos2(r.left() + dx, r.center().y), egui::Align2::LEFT_CENTER, "Date added", f.clone(), FAINT);
        }
    }
    p.text(egui::pos2(r.right() - 14.0, r.center().y), egui::Align2::RIGHT_CENTER, "Duration", f, FAINT);
    p.hline(r.x_range(), r.bottom() - 1.0, egui::Stroke::new(1.0, Color32::from_white_alpha(25)));
    ui.add_space(6.0);
}

#[allow(clippy::too_many_arguments)]
pub(in crate::app) fn track_row(ui: &mut egui::Ui, item: &Item, num: usize, width: f32, current: bool, playing: bool, draggable: bool, dragged: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 56.0), if draggable { Sense::click_and_drag() } else { Sense::click() });
    let hover = resp.contains_pointer() && !dragged;
    if dragged {
        ui.painter().rect_filled(rect, 6.0, Color32::from_white_alpha(10));
    }
    hover_prefetch(ui, &resp, item);
    if ui.is_rect_visible(rect) {
        if hover {
            ui.painter().rect_filled(rect, 6.0, Color32::from_white_alpha(18));
        }
        let a = accent(ui);
        let nc = egui::pos2(rect.left() + 24.0, rect.center().y);
        if current {
            eq_bars(ui, nc, playing, a);
        } else if hover {
            glyph(ui.painter(), nc, 6.5, false, Color32::WHITE);
        } else {
            ui.painter().text(nc, egui::Align2::CENTER_CENTER, num.to_string(), egui::FontId::proportional(14.5), FAINT);
        }
        paint_art(ui, egui::Rect::from_min_size(egui::pos2(rect.left() + 52.0, rect.top() + 8.0), Vec2::splat(40.0)), item.art(), 4.0);
        let x = rect.left() + 104.0;
        let cols = table_cols(width).filter(|_| !item.album.is_empty() || !item.added.is_empty());
        let tw = match cols {
            Some((ax, _)) => ax - 104.0 - 16.0,
            None => width - 104.0 - 120.0,
        };
        let p = ui.painter();
        if let Some((ax, dx)) = cols {
            let f = egui::FontId::proportional(13.5);
            let col = if hover { Color32::WHITE } else { DIM };
            p.text(egui::pos2(rect.left() + ax, rect.center().y), egui::Align2::LEFT_CENTER, fit(&item.album, dx - ax - 16.0, 13.5), f.clone(), col);
            p.text(egui::pos2(rect.left() + dx, rect.center().y), egui::Align2::LEFT_CENTER, &item.added, f, DIM);
        }
        p.text(egui::pos2(x, rect.top() + 19.0), egui::Align2::LEFT_CENTER, fit(&item.title, tw, 15.0), egui::FontId::proportional(15.0), if current { a } else { Color32::WHITE });
        p.text(egui::pos2(x, rect.top() + 38.0), egui::Align2::LEFT_CENTER, fit(&item.subtitle, tw, 13.0), egui::FontId::proportional(13.0), if hover { Color32::WHITE } else { DIM });
        if !item.duration.is_empty() {
            p.text(egui::pos2(rect.right() - 14.0, rect.center().y), egui::Align2::RIGHT_CENTER, &item.duration, egui::FontId::proportional(13.5), DIM);
        }
        if hover {
            let d = dots_button(ui, egui::pos2(rect.right() - 74.0, rect.center().y), resp.id.with("dots"), Color32::TRANSPARENT);
            if d.clicked() {
                request_menu(item, d.rect.left_bottom(), None);
            }
        }
    }
    if resp.secondary_clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            request_menu(item, pos, None);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(in crate::app) fn fmt_time(s: f64) -> String {
    let s = s.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

pub(in crate::app) fn text_of(g: &egui::Galley) -> String {
    g.job.text.clone()
}
