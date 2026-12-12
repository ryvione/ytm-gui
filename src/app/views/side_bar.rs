use super::*;

impl App {
    pub(in crate::app) fn side_bar(&mut self, root: &mut egui::Ui, ctx: &egui::Context, fr: &mut Frame) {
        let spotify_mode = self.settings.spotify_mode;
        let mut side_fetch: Option<(&str, &str)> = None;
        egui::Panel::left("side").exact_size(300.0).frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin { left: 8, right: 0, top: 0, bottom: 0 })).show(root, |ui| {
            let cur = self.nav.last().cloned().unwrap_or_default();
            egui::Frame::new().fill(SURFACE).corner_radius(10.0).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if nav_item(ui, Icon::Home, "Home", cur == "home").clicked() {
                    fr.goto = Some(("home".into(), self.home_src()));
                }
                if !spotify_mode && nav_item(ui, Icon::Search, "Explore", cur == "explore").clicked() {
                    fr.goto = Some(("explore".into(), Source::Browse("FEmusic_explore".into())));
                }
            });
            ui.add_space(8.0);
            egui::Frame::new().fill(SURFACE).corner_radius(10.0).inner_margin(egui::Margin::symmetric(8, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(ui.available_height());
                let hr = nav_item(ui, Icon::Library, "Your Library", cur.starts_with("lib:") || cur == SP_LIB.0);
                let pr = egui::Rect::from_center_size(egui::pos2(hr.rect.right() - 22.0, hr.rect.center().y), Vec2::splat(30.0));
                if spotify_mode {
                    if hr.clicked() {
                        fr.goto = Some((SP_LIB.0.into(), Source::Browse(SP_LIB.1.into())));
                    }
                    ui.add_space(8.0);
                    let (g, a) = self.spotify_side(ui, &cur);
                    fr.goto = fr.goto.take().or(g);
                    fr.act = fr.act.take().or(a);
                    return;
                }
                if self.client.is_some() && ui.put(pr, |ui: &mut egui::Ui| icon(ui, Icon::Plus, 13.0, false)).on_hover_text("Create playlist").clicked() {
                    fr.new_playlist = Some(Vec::new());
                } else if hr.clicked() {
                    fr.goto = Some(("lib:playlists".into(), Source::Browse("FEmusic_liked_playlists".into())));
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    for (i, (name, _, _)) in SIDE_LIB.iter().enumerate() {
                        if pill(ui, name, self.side_lib == i, fr.accent).clicked() {
                            self.side_lib = i;
                        }
                    }
                });
                ui.add_space(8.0);
                if self.account == Account::SignedOut {
                    egui::Frame::new().fill(ELEVATED).corner_radius(8.0).inner_margin(12).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new("You're signed out").strong().color(Color32::WHITE));
                        ui.label(RichText::new("Your login expired. Sign in to see your library.").size(12.5).color(DIM));
                        ui.add_space(6.0);
                        if ui.add(egui::Button::new(RichText::new("Sign in").strong().color(Color32::BLACK)).fill(Color32::WHITE).corner_radius(16.0).min_size(Vec2::new(90.0, 32.0))).clicked() {
                            fr.open_login = true;
                        }
                    });
                    ui.add_space(8.0);
                }
                let (_, key, id) = SIDE_LIB[self.side_lib];
                if !self.pages.contains_key(key) && self.client.is_some() {
                    side_fetch = Some((key, id));
                }
                egui::ScrollArea::vertical().id_salt("side_lib").auto_shrink([false, false]).show(ui, |ui| {
                    let w = ui.available_width();
                    if self.side_lib == 0 && lib_item(ui, None, 0.0, "Liked music", "Playlist \u{2022} Auto", cur == "likes", true, w).clicked() {
                        fr.goto = Some(("likes".into(), Source::Browse("VLLM".into())));
                    }
                    match self.pages.get(key) {
                        Some(Slot { data: Some(d), .. }) => {
                            for it in d.shelves.iter().flat_map(|s| &s.items) {
                                if it.browse_id.as_deref() == Some("VLLM") {
                                    continue;
                                }
                                let sel = it.browse_id.as_ref().is_some_and(|b| cur == format!("detail:{b}"));
                                let round = if it.kind == Kind::Artist { 22.0 } else { 4.0 };
                                let r = lib_item(ui, it.art(), round, &it.title, &it.subtitle, sel, false, w);
                                if r.clicked() {
                                    fr.act = Some(if it.kind == Kind::Song { Act::Play(it.clone()) } else { Act::Open(it.clone()) });
                                }
                                if r.secondary_clicked() {
                                    if let Some(p) = r.interact_pointer_pos() {
                                        request_menu(it, p, None);
                                    }
                                }
                            }
                        }
                        Some(Slot { loading: true, .. }) => {
                            ui.add_space(12.0);
                            ui.vertical_centered(|ui| ui.spinner());
                        }
                        Some(Slot { error: Some(_), .. }) if self.account != Account::SignedOut => {
                            ui.label(RichText::new("Couldn't load your library.").color(DIM).size(12.5));
                        }
                        _ => {}
                    }
                });
            });
        });
        if let Some((k, id)) = side_fetch {
            self.fetch(k, Source::Browse(id.into()), ctx);
        }
    }
}
