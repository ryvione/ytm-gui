use super::*;

impl App {
    pub(in crate::app) fn content(&mut self, root: &mut egui::Ui, ctx: &egui::Context, fr: &mut Frame) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin { left: 8, right: 8, top: 0, bottom: 0 }))
            .show(root, |ui| {
            egui::Frame::new().fill(SURFACE).corner_radius(10.0).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            let panel = ui.max_rect();
            let key = self.nav.last().cloned().unwrap_or_default();
            let detail = key.starts_with("detail:") || key == "likes";
            let lyrics_page = key == "lyrics";
            let art = if lyrics_page {
                fr.now.as_ref().and_then(|n| n.art())
            } else if detail && key != "likes" {
                self.pages.get(&key).and_then(|s| s.data.as_ref()).and_then(|d| d.thumb.clone())
            } else {
                None
            };
            let target = art.and_then(|u| self.art_color(&u, ctx)).unwrap_or(fr.accent);
            let ease = |c: u8, n: &str| ctx.animate_value_with_time(egui::Id::unique(("wash", n)), c as f32, 0.45) as u8;
            let tint = Color32::from_rgb(ease(target.r(), "r"), ease(target.g(), "g"), ease(target.b(), "b"));
            if lyrics_page {
                top_gradient(ui.painter(), panel, 10.0, mix(SURFACE, tint, 0.78), mix(SURFACE, tint, 0.38));
            } else {
                let wash = if detail { 0.5 } else { 0.22 };
                top_gradient(ui.painter(), egui::Rect::from_min_size(panel.min, Vec2::new(panel.width(), if detail { 440.0 } else { 280.0 })), 10.0, mix(SURFACE, tint, wash), SURFACE);
            }
            egui::Frame::new().inner_margin(egui::Margin { left: 24, right: 16, top: 16, bottom: 0 }).show(ui, |ui| {
            if key == "welcome" {
                self.welcome_ui(ui);
                return;
            }
            if self.auth_error.is_some() || key == "login" {
                self.login_ui(ui);
                return;
            }
            if let Some(e) = &self.player_error {
                ui.colored_label(Color32::LIGHT_RED, e);
            }
            if key == "settings" {
                self.settings_ui(ui);
                return;
            }
            if lyrics_page {
                let mut close = false;
                self.lyrics_view(ui, fr.now.as_ref(), fr.lpos, (&fr.cuts, fr.lclock), &mut fr.seek_to, &mut close);
                fr.back |= close;
                return;
            }
            let is_search = key.starts_with("search:");
            if is_search {
                ui.horizontal(|ui| {
                    for (i, (name, f)) in FILTERS.iter().enumerate() {
                        if pill(ui, name, self.search_filter == i, fr.accent).clicked() && self.search_filter != i {
                            self.search_filter = i;
                            let q = self.search_text.trim().to_string();
                            if !q.is_empty() {
                                fr.goto = Some((format!("search:{q}:{i}"), Source::Search(q, *f)));
                            }
                        }
                    }
                });
                ui.add_space(10.0);
            }
            if key.starts_with("lib:") {
                ui.label(RichText::new("Your Library").size(30.0).strong().color(Color32::WHITE));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    for (name, k, id) in LIB_TABS {
                        if pill(ui, name, key == k, fr.accent).clicked() && key != k {
                            fr.goto = Some((k.to_string(), Source::Browse(id.to_string())));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(16.0);
                        let b = egui::Button::new(RichText::new("+  New playlist").strong().color(Color32::BLACK)).fill(Color32::WHITE).corner_radius(16.0).min_size(Vec2::new(0.0, 32.0));
                        if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            fr.new_playlist = Some(Vec::new());
                        }
                    });
                });
                ui.add_space(10.0);
            }
            let Some(slot) = self.pages.get(&key) else { return };
            if slot.loading {
                ui.add_space(60.0);
                ui.vertical_centered(|ui| ui.add(egui::Spinner::new().size(28.0).color(Color32::WHITE)));
                return;
            }
            if let Some(e) = slot.error.clone() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    let signed_out = e.contains("signed out");
                    ui.label(RichText::new(if signed_out { "You're signed out" } else { "Couldn't load this page" }).size(22.0).strong().color(Color32::WHITE));
                    ui.add_space(6.0);
                    ui.label(RichText::new(&e).color(DIM));
                    ui.add_space(14.0);
                    if signed_out {
                        if ui.add(egui::Button::new(RichText::new("Sign in").strong().color(Color32::BLACK)).fill(Color32::WHITE).corner_radius(20.0).min_size(Vec2::new(110.0, 40.0))).clicked() {
                            fr.open_login = true;
                        }
                    } else if ui.add(egui::Button::new(RichText::new("Try again").strong()).corner_radius(20.0).min_size(Vec2::new(110.0, 40.0))).clicked() {
                        if let Some(s) = self.sources.get(&key).cloned() {
                            self.pages.remove(&key);
                            fr.goto = Some((key.clone(), s));
                        }
                    }
                });
                return;
            }
            let Some(data) = &slot.data else { return };
            if data.shelves.is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Nothing here yet").size(20.0).strong().color(Color32::WHITE));
                    ui.label(RichText::new("Songs, albums and playlists you save will show up here.").color(DIM));
                });
            }
            let table = detail || key == "lib:songs";
            let sp_playlist = key.starts_with("detail:sp:spotify:playlist:");
            let editable = data.editable && (key.starts_with("detail:VL") || sp_playlist);
            let drag_state = self.drag.clone();
            let cur_id = fr.now.as_ref().and_then(|n| n.video_id.clone());
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width() - 8.0);
                let full_w = ui.available_width();
                let songs: Vec<Item> = data.shelves.iter().find(|s| s.items.iter().any(|i| i.kind == Kind::Song)).map(|s| s.items.clone()).unwrap_or_default();

                if detail && !data.title.is_empty() {
                    ui.add_space(24.0);
                    ui.horizontal(|ui| {
                        let sp = key.strip_prefix("detail:sp:spotify:").unwrap_or("");
                        let artist = key.starts_with("detail:UC") || sp.starts_with("artist:");
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(220.0), Sense::hover());
                        let round = if artist { 110.0 } else { 6.0 };
                        ui.painter().rect_filled(r.translate(Vec2::new(0.0, 8.0)).expand(4.0), round, Color32::from_black_alpha(90));
                        paint_art(ui, r, data.thumb.clone(), round);
                        ui.add_space(22.0);
                        ui.vertical(|ui| {
                            ui.add_space(64.0);
                            let kind = if key == "likes" {
                                "Playlist"
                            } else if key.starts_with("detail:MPRE") || sp.starts_with("album:") {
                                "Album"
                            } else if artist {
                                "Artist"
                            } else {
                                "Playlist"
                            };
                            ui.label(RichText::new(kind).size(13.0).color(Color32::WHITE));
                            let n = data.title.chars().count().max(1) as f32;
                            let size = (ui.available_width() / (n * 0.52)).clamp(28.0, 64.0);
                            ui.add(egui::Label::new(RichText::new(&data.title).size(size).strong().color(Color32::WHITE)).wrap());
                            ui.add_space(4.0);
                            ui.label(RichText::new(&data.subtitle).size(14.0).color(DIM));
                        });
                    });
                    ui.add_space(22.0);
                    if !songs.is_empty() || editable {
                        ui.horizontal(|ui| {
                            if !songs.is_empty() {
                                let (r, _) = ui.allocate_exact_size(Vec2::splat(60.0), Sense::hover());
                                if play_circle(ui, r.center(), 28.0, egui::Id::unique("detail_play"), false).on_hover_text("Play").clicked() {
                                    fr.act = Some(Act::PlayList(songs.clone(), 0));
                                }
                                ui.add_space(10.0);
                                if icon(ui, Icon::Shuffle, 24.0, false).on_hover_text("Shuffle play").clicked() {
                                    fr.act = Some(Act::Shuffle(songs.clone()));
                                }
                            }
                            ui.add_space(4.0);
                            if editable && !sp_playlist {
                                let pid = key.trim_start_matches("detail:VL").to_string();
                                if icon(ui, Icon::Edit, 19.0, false).on_hover_text("Rename").clicked() {
                                    fr.dialog = Some(Dialog::Rename { pid: pid.clone(), name: data.title.clone(), focus: true });
                                }
                                if icon(ui, Icon::Trash, 19.0, false).on_hover_text("Delete playlist").clicked() {
                                    fr.dialog = Some(Dialog::Delete { pid, name: data.title.clone() });
                                }
                            }
                            let sp = key.strip_prefix("detail:").and_then(|k| k.strip_prefix(crate::spotify::PREFIX));
                            if let Some(uri) = sp.filter(|u| *u != crate::spotify::LIKED) {
                                let saved = self.sp_in_library(uri);
                                let tip = if saved { "Remove from Your Library" } else { "Save to Your Library" };
                                if icon(ui, Icon::Heart(saved), 22.0, saved).on_hover_text(tip).clicked() {
                                    fr.act = Some(Act::SpSave(vec![uri.to_string()], !saved));
                                }
                            }
                            if sp.is_some() && !songs.is_empty() && ui.button("Copy to YouTube Music").on_hover_text("Make a YouTube Music playlist with these songs").clicked() {
                                fr.copy_to_ytm = Some((data.title.clone(), songs.clone()));
                            }
                            if icon(ui, Icon::Share, 20.0, false).on_hover_text("Copy link").clicked() {
                                fr.share_url = Some(match (key.as_str(), sp.and_then(|u| u.strip_prefix("spotify:")).and_then(|u| u.split_once(':'))) {
                                    (_, Some((kind, id))) => format!("https://open.spotify.com/{kind}/{id}"),
                                    ("likes", _) => browse_link("VLLM"),
                                    (k, _) => browse_link(k.trim_start_matches("detail:")),
                                });
                            }
                        });
                        ui.add_space(12.0);
                    }
                } else if key == "home" {
                    ui.add_space(8.0);
                    ui.label(RichText::new(greeting()).size(30.0).strong().color(Color32::WHITE));
                    ui.add_space(14.0);
                    if let Some(first) = data.shelves.first() {
                        let cols = if full_w > 1000.0 { 4 } else { 2 };
                        let gap = 10.0;
                        let tw = (full_w - gap * (cols as f32 - 1.0)) / cols as f32;
                        for chunk in first.items.iter().take(8).collect::<Vec<_>>().chunks(cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for it in chunk {
                                    if quick_tile(ui, it, tw) {
                                        fr.act = Some(if it.kind == Kind::Song { Act::Play((*it).clone()) } else { Act::Open((*it).clone()) });
                                    }
                                }
                            });
                            ui.add_space(gap - 6.0);
                        }
                    }
                }

                let skip_first = key == "home" && data.shelves.first().is_some_and(|s| s.items.len() <= 8);
                for (si, shelf) in data.shelves.iter().enumerate() {
                    if si == 0 && skip_first {
                        continue;
                    }
                    if !shelf.title.is_empty() && !(table && data.shelves.len() == 1) {
                        ui.add_space(26.0);
                        ui.label(RichText::new(&shelf.title).size(22.0).strong().color(Color32::WHITE));
                        ui.add_space(10.0);
                    }
                    if is_search && shelf.title == "Top result" {
                        for it in &shelf.items {
                            if top_result(ui, it, full_w.min(480.0)) {
                                fr.act = Some(if it.kind == Kind::Song { Act::Play(it.clone()) } else { Act::Open(it.clone()) });
                            }
                        }
                        continue;
                    }
                    let tracklike = shelf.list || shelf.items.iter().all(|i| i.kind == Kind::Song);
                    let vertical = tracklike && (detail || is_search || key.starts_with("lib:"));
                    if vertical && table {
                        let w = full_w;
                        table_header(ui, w, shelf.items.iter().any(|i| !i.album.is_empty()), shelf.items.iter().any(|i| !i.added.is_empty()));
                        let can_drag = editable && shelf.items.iter().all(|i| i.set_video_id.is_some());
                        let mut rects = Vec::with_capacity(shelf.items.len());
                        for (idx, it) in shelf.items.iter().enumerate() {
                            let is_cur = it.video_id.is_some() && it.video_id == cur_id;
                            let dragged = drag_state.as_ref().is_some_and(|(k, s, r)| *k == key && *s == si && *r == idx);
                            let r = track_row(ui, it, idx + 1, w, is_cur, fr.playing, can_drag, dragged);
                            if can_drag && r.drag_started() {
                                fr.drag_start = Some((key.clone(), si, idx));
                            }
                            rects.push(r.rect);
                            if r.clicked() {
                                fr.act = Some(if it.kind == Kind::Song { Act::PlayList(shelf.items.clone(), idx) } else { Act::Open(it.clone()) });
                            }
                        }
                        if let Some((dk, ds, from)) = &drag_state {
                            if *dk == key && *ds == si && !rects.is_empty() {
                                let py = ui.input(|i| i.pointer.latest_pos()).map(|p| p.y);
                                if let Some(py) = py {
                                    let to = rects.iter().position(|r| py < r.center().y).unwrap_or(rects.len());
                                    let y = if to < rects.len() { rects[to].top() } else { rects[rects.len() - 1].bottom() };
                                    let a = fr.accent;
                                    ui.painter().hline(rects[0].left()..=rects[0].right(), y, egui::Stroke::new(2.0, a));
                                    ui.painter().circle_filled(egui::pos2(rects[0].left() + 3.0, y), 4.0, a);
                                    let clip = ui.clip_rect();
                                    if py < clip.top() + 40.0 {
                                        ui.scroll_with_delta(Vec2::new(0.0, 10.0));
                                    } else if py > clip.bottom() - 40.0 {
                                        ui.scroll_with_delta(Vec2::new(0.0, -10.0));
                                    }
                                    if ui.input(|i| !i.pointer.primary_down()) {
                                        fr.drop_at = Some((key.clone(), si, *from, to));
                                    }
                                } else {
                                    fr.drop_at = Some((key.clone(), si, *from, *from));
                                }
                            }
                        }
                    } else if vertical {
                        let w = full_w.min(1000.0);
                        for it in &shelf.items {
                            let is_cur = it.video_id.is_some() && it.video_id == cur_id;
                            if row(ui, it, w, is_cur).clicked() {
                                fr.act = Some(if it.kind == Kind::Song { Act::Play(it.clone()) } else { Act::Open(it.clone()) });
                            }
                        }
                    } else if shelf.list {
                        egui::ScrollArea::horizontal().id_salt(("shelf", si)).show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                for chunk in shelf.items.chunks(4) {
                                    ui.vertical(|ui| {
                                        for it in chunk {
                                            let is_cur = it.video_id.is_some() && it.video_id == cur_id;
                                            if row(ui, it, 420.0, is_cur).clicked() {
                                                fr.act = Some(if it.kind == Kind::Song { Act::Play(it.clone()) } else { Act::Open(it.clone()) });
                                            }
                                        }
                                    });
                                }
                            });
                        });
                    } else {
                        egui::ScrollArea::horizontal().id_salt(("shelf", si)).show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                for it in &shelf.items {
                                    if card(ui, it) {
                                        fr.act = Some(if it.kind == Kind::Song { Act::Play(it.clone()) } else { Act::Open(it.clone()) });
                                    }
                                }
                            });
                        });
                    }
                }
                ui.add_space(32.0);
            });
            });
            });
        });
    }
}
