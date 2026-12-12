use super::*;

impl App {
    pub(in crate::app) fn overlays(&mut self, ctx: &egui::Context, fr: &mut Frame) {
        let sp_target = self.settings.spotify_mode && self.spotify.is_some() && self.add_target.as_ref().or(self.queue.get(self.qpos)).is_some_and(|i| i.sp_uri.is_some());
        if self.add_menu && sp_target {
            let mut open = true;
            egui::Window::new("Add to playlist")
                .anchor(egui::Align2::RIGHT_BOTTOM, [-24.0, -96.0])
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.set_width(280.0);
                    match self.pages.get(SP_LIB.0) {
                        Some(Slot { data: Some(d), .. }) => {
                            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                                for it in d.shelves.iter().flat_map(|s| &s.items).filter(|i| i.kind == Kind::Playlist) {
                                    let Some(uri) = it.sp_uri.as_deref().filter(|u| *u != crate::spotify::LIKED) else { continue };
                                    if ui.add(egui::Button::new(ellipsize(&it.title, 32)).frame(false).min_size(Vec2::new(ui.available_width(), 28.0))).clicked() {
                                        fr.want_add = Some((uri.to_string(), it.title.clone()));
                                    }
                                }
                            });
                        }
                        Some(Slot { error: Some(e), .. }) => {
                            ui.colored_label(Color32::LIGHT_RED, e);
                        }
                        _ => {
                            ui.spinner();
                        }
                    }
                });
            if !open || fr.want_add.is_some() {
                self.add_menu = false;
            }
        }
        if self.add_menu && !sp_target {
            if !self.pages.contains_key("lib:playlists") {
                self.fetch("lib:playlists", Source::Browse("FEmusic_liked_playlists".into()), ctx);
            }
            let mut open = true;
            egui::Window::new("Save to playlist")
                .anchor(egui::Align2::RIGHT_BOTTOM, [-24.0, -96.0])
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.set_width(280.0);
                    if menu_row(ui, Icon::Plus, "New playlist").clicked() {
                        let target = self.add_target.as_ref().or(self.queue.get(self.qpos)).and_then(|i| i.video_id.clone());
                        fr.new_playlist = Some(target.into_iter().collect());
                    }
                    divider(ui);
                    match self.pages.get("lib:playlists") {
                        Some(Slot { data: Some(d), .. }) => {
                            let mut any = false;
                            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                                for it in d.shelves.iter().flat_map(|s| &s.items) {
                                    let Some(pid) = it.browse_id.as_deref().and_then(|b| b.strip_prefix("VLPL")) else { continue };
                                    any = true;
                                    if ui.add(egui::Button::new(ellipsize(&it.title, 32)).frame(false).min_size(Vec2::new(ui.available_width(), 28.0))).clicked() {
                                        fr.want_add = Some((format!("PL{pid}"), it.title.clone()));
                                    }
                                }
                            });
                            if !any {
                                ui.label(RichText::new("No playlists in your library.").color(DIM));
                            }
                        }
                        Some(Slot { error: Some(e), .. }) => {
                            ui.colored_label(Color32::LIGHT_RED, e);
                        }
                        _ => {
                            ui.spinner();
                        }
                    }
                });
            if !open || fr.want_add.is_some() || fr.new_playlist.is_some() {
                self.add_menu = false;
            }
        }

        if let Some((t, at)) = &self.toast {
            if at.elapsed() < Duration::from_secs(3) {
                egui::Area::new(egui::Id::unique("toast")).order(egui::Order::Tooltip).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -104.0]).show(ctx, |ui| {
                    egui::Frame::new().fill(Color32::WHITE).corner_radius(18.0).inner_margin(egui::Margin::symmetric(18, 10)).shadow(egui::Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(120) }).show(ui, |ui| {
                        ui.label(RichText::new(t.as_str()).size(14.5).color(Color32::BLACK));
                    });
                });
                ctx.request_repaint_after(Duration::from_millis(500));
            } else {
                self.toast = None;
            }
        }

        if let Some(req) = MENU_REQ.lock().unwrap().take() {
            let key = self.nav.last().cloned().unwrap_or_default();
            let editable = (key.starts_with("detail:VL") || key.starts_with("detail:sp:spotify:playlist:")) && self.pages.get(&key).and_then(|s| s.data.as_ref()).is_some_and(|d| d.editable);
            let from_pl = (editable && req.item.set_video_id.is_some() && req.qidx.is_none()).then(|| (key.trim_start_matches("detail:VL").trim_start_matches("detail:sp:").to_string(), key.clone()));
            self.ctx_menu = Some(CtxMenu { item: req.item, pos: req.pos, qidx: req.qidx, fresh: true, from_pl });
        }
        if let Some(cm) = self.ctx_menu.clone() {
            let mut mact: Option<MAct> = None;
            let liked = cm.item.liked || self.queue.iter().any(|q| q.liked && q.video_id.is_some() && q.video_id == cm.item.video_id);
            let sp_song = self.spotify_song(&cm.item).is_some();
            let sp_saveable = cm.item.kind != Kind::Song && self.spotify.is_some() && cm.item.sp_uri.as_deref().is_some_and(|u| u != crate::spotify::LIKED);
            let in_lib = cm.item.sp_uri.as_deref().is_some_and(|u| self.sp_in_library(u));
            let area = egui::Area::new(egui::Id::unique("ctx_menu")).order(egui::Order::Foreground).fixed_pos(cm.pos).constrain(true).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).fill(Color32::from_rgb(40, 40, 40)).corner_radius(8.0).inner_margin(6).show(ui, |ui| {
                    ui.set_width(270.0);
                    ui.horizontal(|ui| {
                        ui.add_space(4.0);
                        let round = if cm.item.kind == Kind::Artist { 20.0 } else { 4.0 };
                        thumb(ui, cm.item.art(), 40.0, round);
                        ui.add_space(2.0);
                        let (r, _) = ui.allocate_exact_size(Vec2::new(200.0, 40.0), Sense::hover());
                        ui.painter().text(egui::pos2(r.left(), r.top() + 12.0), egui::Align2::LEFT_CENTER, fit(&cm.item.title, 200.0, 14.5), egui::FontId::proportional(14.5), Color32::WHITE);
                        ui.painter().text(egui::pos2(r.left(), r.top() + 30.0), egui::Align2::LEFT_CENTER, fit(&cm.item.subtitle, 200.0, 12.5), egui::FontId::proportional(12.5), DIM);
                    });
                    ui.add_space(6.0);
                    divider(ui);
                    ui.add_space(2.0);
                    if cm.item.kind == Kind::Song {
                        if menu_row(ui, Icon::Play, "Play now").clicked() {
                            mact = Some(MAct::PlayNow);
                        }
                        if menu_row(ui, Icon::Next, "Play next").clicked() {
                            mact = Some(MAct::PlayNext);
                        }
                        if menu_row(ui, Icon::Queue, "Add to queue").clicked() {
                            mact = Some(MAct::AddQueue);
                        }
                        ui.add_space(2.0);
                        divider(ui);
                        ui.add_space(2.0);
                        if menu_row(ui, Icon::Plus, "Save to playlist").clicked() {
                            mact = Some(MAct::SaveTo);
                        }
                        let label = match (sp_song, liked) {
                            (true, true) => "Remove from your Liked Songs",
                            (true, false) => "Save to your Liked Songs",
                            (false, true) => "Remove from Liked music",
                            (false, false) => "Save to Liked music",
                        };
                        if menu_row(ui, Icon::Heart(liked), label).clicked() {
                            mact = Some(MAct::Like(!liked));
                        }
                    } else if menu_row(ui, Icon::External, "Open").clicked() {
                        mact = Some(MAct::Open);
                    }
                    if sp_saveable && menu_row(ui, Icon::Heart(in_lib), if in_lib { "Remove from Your Library" } else { "Add to Your Library" }).clicked() {
                        mact = Some(MAct::SpSave(!in_lib));
                    }
                    if menu_row(ui, Icon::Share, "Copy link").clicked() {
                        mact = Some(MAct::Share);
                    }
                    if let Some(i) = cm.qidx {
                        ui.add_space(2.0);
                        divider(ui);
                        ui.add_space(2.0);
                        if menu_row(ui, Icon::Close, "Remove from queue").clicked() {
                            mact = Some(MAct::RemoveQ(i));
                        }
                    }
                    if let Some((pid, key)) = &cm.from_pl {
                        ui.add_space(2.0);
                        divider(ui);
                        ui.add_space(2.0);
                        if menu_row(ui, Icon::Trash, "Remove from this playlist").clicked() {
                            mact = Some(MAct::RemoveFromPl(pid.clone(), key.clone()));
                        }
                    }
                });
            });
            let outside_click = !cm.fresh
                && ctx.input(|i| i.pointer.any_pressed())
                && ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| !area.response.rect.contains(p));
            let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            if let Some(a) = mact {
                let item = cm.item.clone();
                match a {
                    MAct::PlayNow => self.play_one(item),
                    MAct::PlayNext => self.queue_next(item),
                    MAct::AddQueue => self.queue_add(item),
                    MAct::SaveTo => {
                        self.add_target = Some(item);
                        self.add_menu = true;
                    }
                    MAct::Like(like) => self.rate_item(&item, like, ctx),
                    MAct::Open => self.open(&item, ctx),
                    MAct::Share => self.share(item.share_url(), ctx),
                    MAct::RemoveQ(i) => fr.remove = Some(i),
                    MAct::RemoveFromPl(pid, key) => self.remove_from_playlist(pid, key, &item, ctx),
                    MAct::SpSave(save) => self.sp_save(item.sp_uri.into_iter().collect(), save),
                }
                self.ctx_menu = None;
            } else if outside_click || escape {
                self.ctx_menu = None;
            } else if let Some(m) = &mut self.ctx_menu {
                m.fresh = false;
            }
        }
    }
}
