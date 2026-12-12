use super::*;

impl App {
    pub(in crate::app) fn right_panel(&mut self, root: &mut egui::Ui, ctx: &egui::Context, fr: &mut Frame) {
        if let (Some(tab), false) = (self.right, fr.lyrics_view_open) {
            let mut new_tab = tab;
            let mut close_right = false;
            egui::Panel::right("right").exact_size(360.0).frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin { left: 0, right: 8, top: 0, bottom: 0 })).show(root, |ui| {
              egui::Frame::new().fill(SURFACE).corner_radius(10.0).inner_margin(14).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.horizontal(|ui| {
                    let title = match tab {
                        Right::NowPlaying => fr.now.as_ref().map(|n| n.title.clone()).unwrap_or_else(|| "Now playing".into()),
                        Right::Queue => "Queue".into(),
                        Right::Lyrics => "Lyrics".into(),
                    };
                    ui.label(RichText::new(ellipsize(&title, 28)).size(16.0).strong().color(Color32::WHITE));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if icon(ui, Icon::Close, 12.0, false).on_hover_text("Close").clicked() {
                            close_right = true;
                        }
                        if tab == Right::Queue && pill(ui, "Clear", false, fr.accent).clicked() {
                            fr.clear_queue = true;
                        }
                    });
                });
                ui.add_space(8.0);
                match tab {
                    Right::NowPlaying => {
                        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                            let Some(n) = &fr.now else {
                                ui.add_space(30.0);
                                ui.label(RichText::new("Nothing playing. Pick a song to start.").color(DIM));
                                return;
                            };
                            let w = ui.available_width();
                            thumb(ui, n.art(), w, 10.0);
                            ui.add_space(14.0);
                            ui.label(RichText::new(&n.title).size(24.0).strong());
                            ui.label(RichText::new(if n.artist.is_empty() { &n.subtitle } else { &n.artist }).size(15.0).color(DIM));
                            ui.add_space(12.0);
                            egui::Frame::new().fill(CARD).corner_radius(12.0).inner_margin(14).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new("Lyrics").strong().size(16.0));
                                ui.add_space(6.0);
                                match &fr.lyr_state {
                                    Some(LState::Done(Some(l))) => {
                                        if !l.synced.is_empty() {
                                            let cur = l.synced.iter().rposition(|(t, _)| *t <= fr.lpos + 0.15).unwrap_or(0);
                                            for i in cur.saturating_sub(1)..(cur + 3).min(l.synced.len()) {
                                                let k = ctx.animate_bool_with_time(egui::Id::unique(("lyr_mini", i)), i == cur, 0.3);
                                                let g = (120.0 + 135.0 * k) as u8;
                                                ui.label(RichText::new(&l.synced[i].1).size(15.0 + 3.0 * k).strong().color(Color32::from_gray(g)));
                                            }
                                        } else {
                                            ui.label(RichText::new(l.plain.lines().take(5).collect::<Vec<_>>().join("\n")).color(DIM));
                                        }
                                        ui.add_space(6.0);
                                        if ui.link("Show lyrics").clicked() {
                                            new_tab = Right::Lyrics;
                                        }
                                    }
                                    _ => {
                                        ui.label(RichText::new(fr.lyrics_reason).color(DIM));
                                    }
                                }
                            });
                            ui.add_space(12.0);
                            egui::Frame::new().fill(CARD).corner_radius(12.0).inner_margin(14).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new("Next in queue").strong().size(16.0));
                                ui.add_space(6.0);
                                let upcoming: Vec<(usize, &Item)> = self.queue.iter().enumerate().skip(self.qpos + 1).take(3).collect();
                                if upcoming.is_empty() {
                                    ui.label(RichText::new("Nothing queued after this song.").color(DIM));
                                }
                                for (i, it) in upcoming {
                                    if row(ui, it, ui.available_width(), false).clicked() {
                                        fr.jump = Some(i);
                                    }
                                }
                                if ui.link("Open queue").clicked() {
                                    new_tab = Right::Queue;
                                }
                            });
                            ui.add_space(20.0);
                        });
                    }
                    Right::Queue => {
                        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                            for (i, it) in self.queue.iter().enumerate() {
                                let cur = i == self.qpos;
                                let r = row_q(ui, it, ui.available_width(), cur, Some(i));
                                if r.clicked() {
                                    fr.jump = Some(i);
                                }
                                if cur && self.started && self.last_lyric_line.is_none() {
                                    r.scroll_to_me(Some(Align::Center));
                                }
                            }
                            if self.queue.is_empty() {
                                ui.add_space(20.0);
                                ui.label(RichText::new("Nothing queued yet").color(DIM));
                            }
                        });
                    }
                    Right::Lyrics => {
                        let id = fr.now.as_ref().and_then(|n| n.video_id.clone());
                        let lstate = id.as_ref().and_then(|i| self.lyrics.get(i)).cloned();
                        match &lstate {
                            None | Some(LState::Loading) => {
                                ui.add_space(30.0);
                                ui.vertical_centered(|ui| ui.spinner());
                            }
                            Some(LState::Done(None)) => {
                                ui.add_space(30.0);
                                ui.label(RichText::new("No lyrics found for this song.").color(DIM));
                            }
                            Some(LState::Done(Some(l))) if !l.synced.is_empty() => {
                                let l = l.clone();
                                let cur = l.synced.iter().rposition(|(t, _)| *t <= fr.lpos + 0.15);
                                let size = self.settings.lyrics_size;
                                let manual = self.lyric_manual.is_some_and(|t| t.elapsed() < Duration::from_secs(3));
                                let mut sa = egui::ScrollArea::vertical().auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
                                if !manual {
                                    sa = sa.vertical_scroll_offset(self.lyric_off);
                                }
                                let mut cur_center: Option<f32> = None;
                                let out = sa.show(ui, |ui| {
                                    ui.add_space(60.0);
                                    for (i, (t, text)) in l.synced.iter().enumerate() {
                                        let k = ctx.animate_bool_with_time(egui::Id::unique(("lyr_full", i)), Some(i) == cur, 0.35);
                                        let txt = if text.is_empty() { "\u{266A}".to_string() } else { text.clone() };
                                        let g = (95.0 + 160.0 * k) as u8;
                                        let past = cur.is_some_and(|c| i < c);
                                        let g = if past { g.saturating_sub(10) } else { g };
                                        let rt = RichText::new(txt).size(size + 5.0 * k).strong().color(Color32::from_gray(g));
                                        let r = ui.add(egui::Label::new(rt).wrap().sense(Sense::click()));
                                        if r.clicked() {
                                            fr.seek_to = Some(fr.lclock.to_player(&fr.cuts, *t));
                                        }
                                        if Some(i) == cur {
                                            cur_center = Some(r.rect.center().y);
                                        }
                                        ui.add_space(10.0);
                                    }
                                    ui.add_space(10.0);
                                    ui.label(RichText::new(format!("Lyrics from {}", l.source)).size(12.0).color(DIM));
                                    credits_ui(ui, &l.credits);
                                    ui.add_space(300.0);
                                });
                                let vp = out.inner_rect;
                                let scrolled_now = ui.input(|i| i.smooth_scroll_delta.y != 0.0) && ui.rect_contains_pointer(vp);
                                if scrolled_now {
                                    self.lyric_manual = Some(Instant::now());
                                }
                                if manual || scrolled_now {
                                    self.lyric_off = out.state.unclamped_offset().y;
                                } else if let Some(cy) = cur_center {
                                    let target = (cy - vp.min.y + out.state.unclamped_offset().y - vp.height() * 0.38).max(0.0);
                                    let dt = ui.input(|i| i.stable_dt).min(0.1);
                                    let diff = target - self.lyric_off;
                                    self.lyric_off = if diff.abs() < 0.5 { target } else { self.lyric_off + diff * (1.0 - (-dt * 7.0).exp()) };
                                    if diff.abs() >= 0.5 {
                                        ctx.request_repaint();
                                    }
                                }
                                self.last_lyric_line = cur;
                            }
                            Some(LState::Done(Some(l))) => {
                                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                                    ui.label(RichText::new(&l.plain).size(17.0));
                                    ui.add_space(12.0);
                                    ui.label(RichText::new(format!("Lyrics from {}", l.source)).size(12.0).color(DIM));
                                    credits_ui(ui, &l.credits);
                                });
                            }
                        }
                    }
                }
              });
            });
            if new_tab != tab {
                self.right = Some(new_tab);
                self.last_lyric_line = None;
            }
            if close_right {
                self.right = None;
            }
        }
    }
}
