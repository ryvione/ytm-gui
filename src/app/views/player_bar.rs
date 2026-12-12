use super::*;

impl App {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::app) fn player_bar(
        &mut self,
        ui: &mut egui::Ui,
        st: &crate::player::PState,
        playing: bool,
        now: &Option<Item>,
        lyrics_ok: bool,
        lyrics_reason: &str,
        seek_to: &mut Option<f64>,
        toggle_play: &mut bool,
        want_like: &mut bool,
    ) {
        let loading = self.started && (st.loading || st.buffering || self.waiting_for.is_some() || self.held.is_some() || self.matching_for.is_some() || self.audio_for.is_some());
        let full = ui.max_rect();
        let side_w = (full.width() * 0.3).min(380.0);
        let mid_w = (full.width() - 2.0 * side_w).clamp(320.0, 720.0);
        let left = egui::Rect::from_min_size(full.min, Vec2::new(side_w, full.height()));
        let mid = egui::Rect::from_center_size(full.center(), Vec2::new(mid_w, full.height()));
        let right = egui::Rect::from_min_max(egui::pos2(full.right() - side_w, full.top()), full.max);

        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
            ui.horizontal_centered(|ui| {
                ui.add_space(6.0);
                let Some(n) = now else {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
                    ui.painter().rect_filled(r, 6.0, ELEVATED);
                    return;
                };
                thumb(ui, n.art(), 56.0, 6.0);
                ui.add_space(6.0);
                let by = if n.artist.is_empty() { &n.subtitle } else { &n.artist };
                let longest = n.title.chars().count().max(by.chars().count()) as f32 * 14.5 * 0.5;
                let tw = longest.clamp(40.0, (side_w - 130.0).max(60.0));
                let (r, _) = ui.allocate_exact_size(Vec2::new(tw, 56.0), Sense::hover());
                let p = ui.painter();
                p.text(egui::pos2(r.left(), r.top() + 18.0), egui::Align2::LEFT_CENTER, fit(&n.title, tw, 14.5), egui::FontId::proportional(14.5), Color32::WHITE);
                p.text(egui::pos2(r.left(), r.top() + 38.0), egui::Align2::LEFT_CENTER, fit(by, tw, 12.5), egui::FontId::proportional(12.5), DIM);
                let liked = n.liked;
                if icon(ui, Icon::Heart(liked), 16.0, liked).on_hover_text(if liked { "Remove from Liked music" } else { "Save to Liked music" }).clicked() {
                    *want_like = true;
                }
            });
        });

        ui.scope_builder(egui::UiBuilder::new().max_rect(mid), |ui| {
            ui.add_space(6.0);
            ui.allocate_ui_with_layout(Vec2::new(mid_w, 38.0), egui::Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let row_w = 4.0 * 28.0 + 36.0 + 4.0 * 12.0;
                ui.add_space(((mid_w - row_w) / 2.0).max(0.0));
                if icon(ui, Icon::Shuffle, 16.0, self.shuffle).on_hover_text(if self.shuffle { "Shuffle: on" } else { "Shuffle: off" }).clicked() {
                    self.shuffle = !self.shuffle;
                    self.dirty = true;
                    self.prefetch_ahead();
                }
                if icon(ui, Icon::Prev, 16.0, false).on_hover_text("Previous").clicked() {
                    self.prev();
                }
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
                if loading {
                    ui.put(egui::Rect::from_center_size(r.center(), Vec2::splat(24.0)), egui::Spinner::new().size(24.0).color(Color32::WHITE));
                } else {
                    let k = if resp.hovered() { 1.06 } else { 1.0 };
                    ui.painter().circle_filled(r.center(), 17.0 * k, Color32::WHITE);
                    glyph(ui.painter(), r.center(), 6.5, playing, Color32::BLACK);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(if playing { "Pause" } else { "Play" }).clicked() {
                        *toggle_play = true;
                    }
                }
                if icon(ui, Icon::Next, 16.0, false).on_hover_text("Next").clicked() {
                    self.advance(false);
                }
                let rep = if self.repeat == 2 { Icon::RepeatOne } else { Icon::Repeat };
                let rep_txt = ["Repeat: off", "Repeat: all", "Repeat: one"][self.repeat as usize % 3];
                if icon(ui, rep, 16.0, self.repeat != 0).on_hover_text(rep_txt).clicked() {
                    self.repeat = (self.repeat + 1) % 3;
                    self.dirty = true;
                }
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let tw = 42.0;
                ui.add_sized([tw, 16.0], egui::Label::new(RichText::new(fmt_time(st.pos)).size(11.5).color(DIM)));
                let bw = (ui.available_width() - tw - 8.0).max(60.0);
                let frac = if st.dur > 0.0 { (st.pos / st.dur) as f32 } else { 0.0 };
                if let Some(f) = slim_bar(ui, bw, frac, egui::Id::unique("seek_bar")) {
                    if st.dur > 0.0 {
                        *seek_to = Some(f as f64 * st.dur);
                    }
                }
                let t = if loading && st.dur == 0.0 { "\u{2026}".to_string() } else { fmt_time(st.dur) };
                ui.add_sized([tw, 16.0], egui::Label::new(RichText::new(t).size(11.5).color(DIM)));
            });
        });

        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add_space(10.0);
                let v = (st.volume / 100.0) as f32;
                if let Some(f) = slim_bar(ui, 100.0, v, egui::Id::unique("vol_bar")) {
                    if let Some(p) = &self.player {
                        p.set_volume((f * 100.0) as f64);
                    }
                    self.dirty = true;
                }
                if icon(ui, Icon::Volume, 15.0, false).on_hover_text(if st.volume > 0.0 { "Mute (M)" } else { "Unmute (M)" }).clicked() {
                    self.toggle_mute(st.volume);
                }
                ui.add_space(6.0);
                let toggle = |cur: Option<Right>, t: Right| if cur == Some(t) { None } else { Some(t) };
                if icon(ui, Icon::NowPlaying, 16.0, self.right == Some(Right::NowPlaying)).on_hover_text("Now playing view").clicked() {
                    self.right = toggle(self.right, Right::NowPlaying);
                }
                if icon(ui, Icon::Queue, 16.0, self.right == Some(Right::Queue)).on_hover_text("Queue").clicked() {
                    self.right = toggle(self.right, Right::Queue);
                }
                let in_view = self.nav.last().map(String::as_str) == Some("lyrics");
                let lr = ui.add_enabled_ui(lyrics_ok, |ui| icon(ui, Icon::Lyrics, 16.0, in_view)).inner;
                let lr = if lyrics_ok { lr.on_hover_text("Lyrics (L)") } else { lr.on_disabled_hover_text(lyrics_reason) };
                if lyrics_ok && lr.clicked() {
                    self.toggle_lyrics_view();
                }
                if icon(ui, Icon::Share, 15.0, false).on_hover_text("Copy link to this song").clicked() {
                    let url = now.as_ref().and_then(|n| n.share_url());
                    self.share(url, ui.ctx());
                }
                if icon(ui, Icon::Plus, 16.0, self.add_menu).on_hover_text("Save to playlist").clicked() && now.is_some() {
                    self.add_menu = !self.add_menu;
                    self.add_target = None;
                }
            });
        });
    }
}
