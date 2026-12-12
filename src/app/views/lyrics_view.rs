use super::*;

impl App {
    pub(in crate::app) fn lyrics_view(&mut self, ui: &mut egui::Ui, now: Option<&Item>, lpos: f64, lyr: (&[(f64, f64)], crate::segments::LyricClock), seek_to: &mut Option<f64>, close: &mut bool) {
        let ctx = ui.ctx().clone();
        let area = ui.available_rect_before_wrap();
        let cr = egui::Rect::from_center_size(egui::pos2(area.right() - 24.0, area.top() + 14.0), Vec2::splat(36.0));
        if ui.put(cr, |ui: &mut egui::Ui| round_icon(ui, Icon::Down, 36.0, true)).on_hover_text("Close lyrics (Esc)").interact(Sense::click()).clicked() {
            *close = true;
        }
        let Some(n) = now else {
            ui.add_space(80.0);
            ui.vertical_centered(|ui| ui.label(RichText::new("Nothing playing").size(26.0).strong().color(Color32::WHITE)));
            return;
        };
        let wide = area.width() > 900.0;
        let left_w = if wide { (area.width() * 0.34).clamp(300.0, 420.0) } else { 0.0 };
        if wide {
            let lr = egui::Rect::from_min_size(area.min + Vec2::new(8.0, 40.0), Vec2::new(left_w - 40.0, area.height() - 40.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(lr), |ui| {
                let s = lr.width().min(lr.height() - 160.0).clamp(160.0, 360.0);
                let (r, _) = ui.allocate_exact_size(Vec2::splat(s), Sense::hover());
                ui.painter().add(egui::Shadow { offset: [0, 14], blur: 40, spread: 0, color: Color32::from_black_alpha(120) }.as_shape(r, 8.0));
                paint_art(ui, r, n.art(), 8.0);
                ui.add_space(18.0);
                ui.add(egui::Label::new(RichText::new(&n.title).size(24.0).strong().color(Color32::WHITE)).wrap());
                ui.add_space(2.0);
                let by = if n.artist.is_empty() { &n.subtitle } else { &n.artist };
                ui.add(egui::Label::new(RichText::new(by).size(16.0).color(Color32::from_white_alpha(190))).wrap());
            });
        }
        let id = n.video_id.clone();
        let lstate = id.as_ref().and_then(|i| self.lyrics.get(i)).cloned();
        let col_w = (area.width() - left_w - 40.0).min(780.0);
        let lr = egui::Rect::from_min_size(egui::pos2(area.left() + left_w, area.top() + 36.0), Vec2::new(col_w, area.height() - 36.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(lr), |ui| {
            ui.spacing_mut().scroll.fade.strength = 0.0;
            let big = self.settings.lyrics_size + 13.0;
            match &lstate {
                None | Some(LState::Loading) => {
                    ui.add_space(80.0);
                    ui.add(egui::Spinner::new().size(28.0).color(Color32::WHITE));
                }
                Some(LState::Done(None)) => {
                    ui.add_space(80.0);
                    ui.label(RichText::new("No lyrics for this song").size(big).strong().color(Color32::WHITE));
                    ui.label(RichText::new("Neither YouTube Music nor LRCLIB has them yet.").size(15.0).color(Color32::from_white_alpha(170)));
                }
                Some(LState::Done(Some(l))) if l.synced.is_empty() => {
                    egui::ScrollArea::vertical().id_salt("lyrics_plain").auto_shrink([false, false]).show(ui, |ui| {
                        ui.add_space(20.0);
                        ui.add(egui::Label::new(RichText::new(&l.plain).size(big - 6.0).strong().color(Color32::from_white_alpha(225))).wrap());
                        ui.add_space(20.0);
                        ui.label(RichText::new(format!("Lyrics from {} \u{2022} not time-synced", l.source)).size(12.5).color(Color32::from_white_alpha(150)));
                        credits_ui(ui, &l.credits);
                        ui.add_space(40.0);
                    });
                }
                Some(LState::Done(Some(l))) => {
                    let cur = l.synced.iter().rposition(|(t, _)| *t <= lpos + 0.1);
                    let manual = self.lyric_manual.is_some_and(|t| t.elapsed() < Duration::from_secs(3));
                    let mut sa = egui::ScrollArea::vertical().id_salt("lyrics_view").auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
                    if !manual {
                        sa = sa.vertical_scroll_offset(self.lyric_off);
                    }
                    let mut cur_center: Option<f32> = None;
                    let wrap = ui.available_width() - 16.0;
                    let out = sa.show(ui, |ui| {
                        ui.add_space(ui.clip_rect().height() * 0.3);
                        for (i, (t, text)) in l.synced.iter().enumerate() {
                            let is_cur = Some(i) == cur;
                            let k = ctx.animate_bool_with_time(egui::Id::unique(("lyrv", i)), is_cur, 0.3);
                            let past = cur.is_some_and(|c| i < c);
                            let base = if past { 0.55 } else { 0.42 };
                            let words = l.words.get(i).filter(|w| !w.is_empty()).map(|w| w.as_slice());
                            let txt = if text.is_empty() { "\u{266A}" } else { text.as_str() };
                            let end = l.synced.get(i + 1).map(|x| x.0).unwrap_or(t + 5.0);
                            let size = big * (1.0 + 0.06 * k);
                            let r = lyric_line(ui, txt, words, end, lpos, size, base + (1.0 - base) * k, is_cur, wrap);
                            if r.clicked() {
                                *seek_to = Some(lyr.1.to_player(lyr.0, *t));
                                self.lyric_manual = None;
                            }
                            if is_cur {
                                cur_center = Some(r.rect.center().y);
                            }
                            ui.add_space(big * 0.55);
                        }
                        ui.add_space(14.0);
                        let synced = if l.has_words() { "word-synced" } else { "line-synced" };
                        ui.label(RichText::new(format!("Lyrics from {} \u{2022} {synced}", l.source)).size(12.5).color(Color32::from_white_alpha(150)));
                        credits_ui(ui, &l.credits);
                        ui.add_space(ui.clip_rect().height() * 0.6);
                    });
                    let vp = out.inner_rect;
                    let scrolled_now = ui.input(|i| i.smooth_scroll_delta.y != 0.0) && ui.rect_contains_pointer(vp);
                    if scrolled_now {
                        self.lyric_manual = Some(Instant::now());
                    }
                    if manual || scrolled_now {
                        self.lyric_off = out.state.unclamped_offset().y;
                    } else if let Some(cy) = cur_center {
                        let target = (cy - vp.min.y + out.state.unclamped_offset().y - vp.height() * 0.36).max(0.0);
                        let dt = ui.input(|i| i.stable_dt).min(0.1);
                        let diff = target - self.lyric_off;
                        self.lyric_off = if diff.abs() < 0.5 { target } else { self.lyric_off + diff * (1.0 - (-dt * 6.0).exp()) };
                        if diff.abs() >= 0.5 {
                            ctx.request_repaint();
                        }
                    }
                    self.last_lyric_line = cur;
                }
            }
        });
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::app) fn lyric_line(ui: &mut egui::Ui, text: &str, words: Option<&[(f64, String)]>, line_end: f64, pos_s: f64, size: f32, alpha: f32, current: bool, wrap: f32) -> egui::Response {
    use egui::text::{CCursor, LayoutJob, TextFormat};
    let font = egui::FontId::new(size, egui::FontFamily::Proportional);
    let white = Color32::WHITE;
    let rest = Color32::from_white_alpha((alpha * 255.0) as u8);
    let upcoming = Color32::from_white_alpha(105);
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    let mut sweep: Option<(usize, usize, f32)> = None;
    match words {
        Some(ws) if current => {
            let mut ci = 0;
            for (j, (t0, w)) in ws.iter().enumerate() {
                let t1 = ws.get(j + 1).map(|x| x.0).unwrap_or(line_end).min(t0 + 2.0).max(t0 + 0.05);
                let n = w.chars().count();
                let col = if pos_s >= t1 { white } else { upcoming };
                if pos_s >= *t0 && pos_s < t1 {
                    let core = w.trim_end().chars().count();
                    sweep = Some((ci, ci + core, ((pos_s - t0) / (t1 - t0)) as f32));
                }
                job.append(w, 0.0, TextFormat::simple(font.clone(), col));
                ci += n;
            }
        }
        _ => job.append(text, 0.0, TextFormat::simple(font.clone(), if current && words.is_none() { white } else { rest })),
    }
    let galley = ui.painter().layout_job(job);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(wrap, galley.size().y), Sense::click());
    if ui.is_rect_visible(rect) {
        if resp.hovered() && !current {
            ui.painter().rect_filled(rect.expand(6.0), 8.0, Color32::from_white_alpha(10));
        }
        ui.painter().galley(rect.min, galley.clone(), white);
        if let Some((a, b, k)) = sweep {
            let ra = galley.pos_from_cursor(CCursor::new(a));
            let rb = galley.pos_from_cursor(CCursor::new(b));
            let x1 = if (rb.min.y - ra.min.y).abs() < 1.0 { rb.min.x } else { galley.rect.right() };
            let x = ra.min.x + (x1 - ra.min.x) * k.clamp(0.0, 1.0);
            let mut white_job = LayoutJob::simple(text_of(&galley), font, white, wrap);
            white_job.wrap.max_width = wrap;
            let wg = ui.painter().layout_job(white_job);
            let clip = egui::Rect::from_min_max(rect.min + Vec2::new(ra.min.x, ra.min.y), rect.min + Vec2::new(x, ra.max.y)).intersect(ui.clip_rect());
            ui.painter().with_clip_rect(clip).galley(rect.min, wg, white);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(in crate::app) fn credits_ui(ui: &mut egui::Ui, credits: &[(String, Option<String>)]) {
    if credits.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for (i, (text, url)) in credits.iter().enumerate() {
            if i > 0 {
                ui.label(RichText::new("\u{2022}").size(12.5).color(Color32::from_white_alpha(120)));
            }
            let rt = RichText::new(text).size(12.5).color(Color32::from_white_alpha(190));
            match url {
                Some(u) => {
                    if ui.add(egui::Label::new(rt.underline()).sense(Sense::click())).on_hover_text(u).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        open_url(u);
                    }
                }
                None => {
                    ui.label(rt);
                }
            }
        }
    });
}
