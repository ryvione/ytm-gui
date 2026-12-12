use super::*;

impl App {
    pub(in crate::app) fn fetch_spotify(&mut self, key: &str, id: String, ctx: &egui::Context) {
        let Some(sp) = self.spotify.clone() else {
            let e = "Connect your Spotify account in Settings to see this.".to_string();
            self.pages.insert(key.to_string(), Slot { error: Some(e), ..Default::default() });
            return;
        };
        self.pages.insert(key.to_string(), Slot { loading: true, ..Default::default() });
        let (tx, ctx, key) = (self.tx.clone(), ctx.clone(), key.to_string());
        self.rt.spawn(async move {
            let res = match id.strip_prefix("sp:search:") {
                Some(q) => sp.search(q).await,
                None => sp.page(&id).await,
            };
            let _ = tx.send(Msg::Page(key, res.map_err(|e| format!("{e:#}"))));
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn spotify_side(&mut self, ui: &mut egui::Ui, cur: &str) -> (Option<(String, Source)>, Option<Act>) {
        let (goto, mut act) = (None, None);
        if self.spotify.is_none() {
            egui::Frame::new().fill(ELEVATED).corner_radius(8.0).inner_margin(12).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Connect Spotify").strong().color(Color32::WHITE));
                ui.label(RichText::new("Sign in to Spotify in Settings to see your library here.").size(12.5).color(DIM));
            });
            return (goto, act);
        }
        let (key, id) = SP_LIB;
        if !self.pages.contains_key(key) {
            let ctx = self.ctx.clone();
            self.fetch(key, Source::Browse(id.into()), &ctx);
        }
        let accent = self.accent();
        ui.horizontal_wrapped(|ui| {
            if self.sp_filter.is_some() && ui.add(egui::Button::new(RichText::new("\u{2715}").color(Color32::WHITE)).corner_radius(16.0).min_size(Vec2::new(32.0, 32.0))).on_hover_text("Clear filter").clicked() {
                self.sp_filter = None;
            }
            for (label, kind) in [("Playlists", Kind::Playlist), ("Albums", Kind::Album), ("Artists", Kind::Artist)] {
                let on = self.sp_filter == Some(kind);
                if (self.sp_filter.is_none() || on) && pill(ui, label, on, accent).clicked() {
                    self.sp_filter = if on { None } else { Some(kind) };
                }
            }
        });
        ui.add_space(4.0);
        ui.add(egui::TextEdit::singleline(&mut self.sp_find).hint_text("Search in Your Library").desired_width(ui.available_width()).margin(egui::Margin::symmetric(8, 5)));
        ui.add_space(6.0);
        let find = self.sp_find.trim().to_lowercase();
        let filter = self.sp_filter;
        let mut retry = false;
        egui::ScrollArea::vertical().id_salt("side_lib").auto_shrink([false, false]).show(ui, |ui| {
            let w = ui.available_width();
            match self.pages.get(key) {
                Some(Slot { data: Some(d), .. }) => {
                    let pinned = d.shelves.first().map(|s| s.items.len()).unwrap_or(0);
                    let shown = d.shelves.iter().flat_map(|s| &s.items).enumerate().filter(|(_, it)| {
                        filter.is_none_or(|k| it.kind == k) && (find.is_empty() || it.title.to_lowercase().contains(&find) || it.subtitle.to_lowercase().contains(&find))
                    });
                    for (n, it) in shown {
                        let sel = it.browse_id.as_ref().is_some_and(|b| cur == format!("detail:{b}"));
                        let round = if it.kind == Kind::Artist { 22.0 } else { 4.0 };
                        let sub = if n < pinned { format!("\u{25B2} Pinned \u{2022} {}", it.subtitle) } else { it.subtitle.clone() };
                        let r = lib_item(ui, it.art(), round, &it.title, &sub, sel, it.browse_id.as_deref().is_some_and(|b| b.ends_with(crate::spotify::LIKED)), w);
                        if r.clicked() {
                            act = Some(Act::Open(it.clone()));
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
                Some(Slot { error: Some(e), .. }) => {
                    ui.label(RichText::new("Couldn't load your Spotify library.").color(DIM).size(12.5));
                    ui.label(RichText::new(e).color(DIM).size(11.5));
                    if ui.button("Try again").clicked() {
                        retry = true;
                    }
                }
                _ => {}
            }
        });
        if retry {
            self.pages.remove(key);
        }
        (goto, act)
    }

    pub(in crate::app) fn spotify_song(&self, item: &Item) -> Option<String> {
        item.sp_uri.clone().filter(|u| u.starts_with("spotify:track:") && self.spotify.is_some())
    }

    pub(in crate::app) fn sp_in_library(&self, uri: &str) -> bool {
        self.pages.get(SP_LIB.0).and_then(|s| s.data.as_ref()).is_some_and(|d| d.shelves.iter().flat_map(|s| &s.items).any(|i| i.sp_uri.as_deref() == Some(uri)))
    }

    pub(in crate::app) fn sp_save(&mut self, uris: Vec<String>, save: bool) {
        let Some(sp) = self.spotify.clone() else {
            self.toast("Connect Spotify in Settings first");
            return;
        };
        self.mark_sp_saved(&uris, save);
        for u in uris.iter().filter(|u| u.starts_with("spotify:track:")) {
            if let Some(it) = self.find_sp_item(u) {
                self.sync_liked_lists(&it, save);
            }
        }
        self.dirty = true;
        let songs = uris.iter().all(|u| u.starts_with("spotify:track:"));
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            let msg = match (sp.set_saved(&uris, save).await, songs, save) {
                (Ok(()), true, true) => Msg::SpSaved(uris, true, "Added to Liked Songs".into()),
                (Ok(()), true, false) => Msg::SpSaved(uris, false, "Removed from Liked Songs".into()),
                (Ok(()), false, true) => Msg::SpSaved(uris, true, "Added to Your Library".into()),
                (Ok(()), false, false) => Msg::SpSaved(uris, false, "Removed from Your Library".into()),
                (Err(e), _, _) => Msg::SpSaved(uris, !save, format!("Could not update Spotify: {e:#}")),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn find_sp_item(&self, uri: &str) -> Option<Item> {
        let pages = self.pages.values().filter_map(|s| s.data.as_ref()).flat_map(|d| d.shelves.iter()).flat_map(|s| s.items.iter());
        self.queue.iter().chain(pages).find(|i| i.sp_uri.as_deref() == Some(uri)).cloned()
    }

    pub(in crate::app) fn mark_sp_saved(&mut self, uris: &[String], saved: bool) {
        let hit = |i: &Item| i.sp_uri.as_ref().is_some_and(|u| uris.contains(u));
        for i in self.queue.iter_mut().filter(|i| hit(i)) {
            i.liked = saved;
        }
        for i in self.pages.values_mut().filter_map(|s| s.data.as_mut()).flat_map(|d| d.shelves.iter_mut()).flat_map(|s| s.items.iter_mut()).filter(|i| hit(i)) {
            i.liked = saved;
        }
    }

    pub(in crate::app) fn home_src(&self) -> Source {
        Source::Browse(if self.settings.spotify_mode { "sp:home" } else { "FEmusic_home" }.into())
    }

    pub(in crate::app) fn set_spotify_mode(&mut self, on: bool) {
        self.switch_service(on);
        self.nav.push("settings".into());
    }

    fn switch_service(&mut self, spotify: bool) {
        self.settings.spotify_mode = spotify;
        self.settings.save();
        let a = self.settings.accent_rgb();
        self.ctx.all_styles_mut(|st| st.visuals.selection.bg_fill = Color32::from_rgb(a[0], a[1], a[2]));
        self.pages.clear();
        self.nav.clear();
        let ctx = self.ctx.clone();
        self.go("home", self.home_src(), &ctx);
    }

    pub(in crate::app) fn choose_service(&mut self, spotify: bool) {
        self.settings.welcomed = true;
        self.switch_service(spotify);
        if spotify {
            if self.spotify.is_none() {
                self.spotify_login();
            }
        } else if self.client.is_none() {
            self.open_login();
        }
    }

    pub(in crate::app) fn spotify_login(&mut self) {
        if self.spotify_busy {
            return;
        }
        self.spotify_busy = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            let r = crate::spotify::login().await.map_err(|e| format!("{e:#}"));
            let _ = tx.send(Msg::SpotifyLogin(r));
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn fill_matches(&self, items: &mut [Item]) {
        for i in items.iter_mut().filter(|i| i.video_id.is_none()) {
            i.video_id = i.sp_uri.as_deref().and_then(|u| self.matches.get(u)).cloned();
        }
    }

    pub(in crate::app) fn want_match(&mut self, item: &Item) {
        let Some(uri) = item.sp_uri.clone().filter(|_| item.video_id.is_none()) else { return };
        if !self.matching.insert(uri.clone()) {
            return;
        }
        let (tx, ctx, item, client) = (self.tx.clone(), self.ctx.clone(), item.clone(), self.client.clone());
        self.rt.spawn(async move {
            let found = match client {
                Some(c) => find_on_ytm(&c, &item).await,
                None => None,
            };
            let _ = tx.send(Msg::Matched(uri, found));
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn copy_to_ytm(&mut self, name: String, items: Vec<Item>, ctx: &egui::Context) {
        if self.client.is_none() {
            self.toast("Sign in to YouTube Music first");
            return;
        }
        self.toast(format!("Copying \"{name}\" to YouTube Music\u{2026}"));
        let tx = self.tx.clone();
        self.lib_task(ctx, move |c| async move {
            let mut ids = Vec::new();
            let mut missed = 0;
            for chunk in items.chunks(6) {
                let lookups: Vec<_> = chunk
                    .iter()
                    .cloned()
                    .map(|it| {
                        let c = c.clone();
                        tokio::spawn(async move {
                            let v = match it.video_id.clone() {
                                Some(v) => Some(v),
                                None => find_on_ytm(&c, &it).await,
                            };
                            (it, v)
                        })
                    })
                    .collect();
                for l in lookups {
                    match l.await {
                        Ok((it, Some(v))) => {
                            if let (Some(u), None) = (it.sp_uri.clone(), &it.video_id) {
                                let _ = tx.send(Msg::Matched(u, Some(v.clone())));
                            }
                            ids.push(v);
                        }
                        _ => missed += 1,
                    }
                }
            }
            if ids.is_empty() {
                return Err("None of these songs were found on YouTube Music".into());
            }
            c.create_playlist(&name, "Copied from Spotify", "PRIVATE", &ids).await.map_err(|e| format!("Could not create the playlist: {e:#}"))?;
            let toast = match missed {
                0 => format!("Copied \"{name}\" to YouTube Music"),
                n => format!("Copied \"{name}\" to YouTube Music ({n} songs not found)"),
            };
            Ok(Msg::LibDone { toast, refresh: vec!["lib:playlists".into()], open: None, back: false })
        });
    }
}

pub(in crate::app) fn playable(i: &Item) -> bool {
    i.video_id.is_some() || (i.kind == Kind::Song && i.sp_uri.is_some())
}

pub(in crate::app) async fn find_on_ytm(client: &Client, want: &Item) -> Option<String> {
    let q = format!("{} {}", want.artist, want.title);
    let songs = FILTERS.iter().find(|(n, _)| *n == "Songs").and_then(|(_, p)| *p);
    for filter in [songs, None] {
        let Ok(page) = load_page(client, &Source::Search(q.clone(), filter)).await else { continue };
        let best = page
            .shelves
            .iter()
            .flat_map(|s| &s.items)
            .filter(|i| i.kind == Kind::Song && i.video_id.is_some())
            .map(|i| (crate::spotify::match_score(want, i), i))
            .filter(|(s, _)| *s >= 0)
            .max_by_key(|(s, _)| *s);
        if let Some((_, i)) = best {
            return i.video_id.clone();
        }
    }
    None
}
