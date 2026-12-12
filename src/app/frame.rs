use super::*;

pub(in crate::app) struct Frame {
    pub accent: Color32,
    pub st: crate::player::PState,
    pub playing: bool,
    pub now: Option<Item>,
    pub cuts: Vec<(f64, f64)>,
    pub lclock: crate::segments::LyricClock,
    pub lpos: f64,
    pub lyrics_view_open: bool,
    pub lyr_state: Option<LState>,
    pub lyrics_ok: bool,
    pub lyrics_reason: &'static str,
    pub act: Option<Act>,
    pub goto: Option<(String, Source)>,
    pub open_login: bool,
    pub open_settings: bool,
    pub share_url: Option<String>,
    pub copy_to_ytm: Option<(String, Vec<Item>)>,
    pub sign_out_google: bool,
    pub back: bool,
    pub jump: Option<usize>,
    pub remove: Option<usize>,
    pub seek_to: Option<f64>,
    pub clear_queue: bool,
    pub want_like: bool,
    pub want_add: Option<(String, String)>,
    pub toggle_play: bool,
    pub new_playlist: Option<Vec<String>>,
    pub dialog: Option<Dialog>,
    pub drag_start: Option<(String, usize, usize)>,
    pub drop_at: Option<(String, usize, usize, usize)>,
    pub prev_track: bool,
    pub next_track: bool,
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        self.drain(ctx);
        let st = self.player.as_ref().map(|p| p.state.lock().unwrap().clone()).unwrap_or_default();
        let playing = self.started && !st.paused;
        let now = self.queue.get(self.qpos).cloned();
        if let Some(m) = &mut self.mpris {
            m.sync(now.as_ref(), playing, st.pos, st.dur);
        }
        self.skip_marked_parts(ctx, &st);
    }

    fn ui(&mut self, root: &mut egui::Ui, _f: &mut eframe::Frame) {
        let ctx = &root.ctx().clone();
        if self.last_evict.elapsed() > Duration::from_secs(5) {
            evict_images(ctx);
            self.last_evict = Instant::now();
        }
        let st = self.player.as_ref().map(|p| p.state.lock().unwrap().clone()).unwrap_or_default();
        let playing = self.started && !st.paused;
        let now = self.queue.get(self.qpos).cloned();
        let (cuts, lclock) = self.lyric_clock(&st);
        let lpos = lclock.to_lyrics(&cuts, clock(&st, playing));
        {
            let show = self.settings.discord_enabled && playing && !st.loading && st.dur > 0.0;
            if !show {
                if self.rpc_sent.is_some() {
                    self.rpc_sent = None;
                    self.discord.send(crate::discord::Cmd::Clear);
                }
            } else if let Some(n) = &now {
                let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
                let start = unix - st.pos as i64;
                let stale = self.rpc_sent.as_ref().map(|(id, _, s)| id != &n.video_id || (start - s).abs() > 3).unwrap_or(true);
                if stale {
                    self.rpc_sent = Some((n.video_id.clone(), true, start));
                    self.discord.send(crate::discord::Cmd::Set(crate::discord::Activity {
                        title: n.title.clone(),
                        artist: n.artist.clone(),
                        album: String::new(),
                        art: if self.settings.discord_artwork { n.art().map(|u| crate::model::sized(&u, 544)) } else { None },
                        video_id: n.video_id.clone(),
                        start,
                        end: Some(start + st.dur as i64),
                        buttons: self.settings.discord_buttons,
                    }));
                }
            }
        }
        self.try_crossfade(st.pos, st.dur);
        let lyrics_view_open = self.nav.last().map(String::as_str) == Some("lyrics");
        let want_lyric_frames = playing && (lyrics_view_open || matches!(self.right, Some(Right::Lyrics) | Some(Right::NowPlaying)));
        if want_lyric_frames {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
        if playing && st.dur > 0.0 {
            if let Some(id) = now.as_ref().and_then(|n| n.video_id.clone()) {
                if self.counted.as_deref() != Some(id.as_str()) && st.pos >= (st.dur * 0.6).min(30.0).max(10.0) {
                    self.counted = Some(id.clone());
                    self.cache.record_play(&id);
                }
            }
        }
        if playing && st.dur > 0.0 {
            if let Some(n) = &now {
                if n.video_id.is_some() && self.notified_for != n.video_id {
                    self.notified_for = n.video_id.clone();
                    if self.settings.notify_track_change && !ctx.input(|i| i.focused) {
                        let by = if n.artist.is_empty() { n.subtitle.clone() } else { n.artist.clone() };
                        crate::notify::track(&self.rt, n.title.clone(), by, n.art());
                    }
                }
            }
        }
        {
            let q = self.search_text.trim().to_string();
            if self.search_open && !q.is_empty() && q != self.suggest_for {
                if self.suggest_typed.elapsed() >= Duration::from_millis(180) {
                    self.fetch_suggestions(q.clone(), ctx);
                } else {
                    ctx.request_repaint_after(Duration::from_millis(200));
                }
            }
            if q.is_empty() {
                self.suggest.clear();
                self.suggest_for.clear();
            }
        }
        let hovered: Vec<String> = std::mem::take(&mut *PREFETCH.lock().unwrap());
        for id in hovered {
            if self.cache.path(&id).is_none() {
                self.resolver.resolve(&id, false);
            }
        }

        {
            if let Some(n) = &now {
                if let (Some(id), false) = (n.video_id.clone(), n.artist.is_empty()) {
                    if !self.lyrics.contains_key(&id) {
                        self.lyrics.insert(id.clone(), LState::Loading);
                        let (tx, c2) = (self.tx.clone(), ctx.clone());
                        let (artist, title, dur) = (n.artist.clone(), n.title.clone(), n.dur_secs());
                        let (client, prov) = (self.client.clone(), self.settings.lyrics_provider);
                        let keys = lyrics::Keys { spicy: self.settings.spicy_key.clone(), musixmatch: self.settings.musixmatch_token.clone() };
                        self.rt.spawn(async move {
                            let l = match client {
                                Some(c) => lyrics::fetch(c, prov, keys, &id, &artist, &title, dur).await,
                                None => None,
                            };
                            let _ = tx.send(Msg::Lyrics(id, l));
                            c2.request_repaint();
                        });
                    }
                }
            }
        }

        let lyr_state = now.as_ref().and_then(|n| n.video_id.as_ref()).and_then(|id| self.lyrics.get(id)).cloned();
        let lyrics_ok = matches!(&lyr_state, Some(LState::Done(Some(_))));
        let lyrics_reason = match (&now, &lyr_state) {
            (None, _) => "Play a song to see its lyrics",
            (Some(n), _) if n.artist.is_empty() => "Waiting for the song's details\u{2026}",
            (_, None | Some(LState::Loading)) => "Checking for lyrics\u{2026}",
            (_, Some(LState::Done(None))) => "No lyrics available for this song",
            _ => "Lyrics",
        };
        let mut fr = Frame {
            accent: self.accent(),
            st,
            playing,
            now,
            cuts,
            lclock,
            lpos,
            lyrics_view_open,
            lyr_state,
            lyrics_ok,
            lyrics_reason,
            act: None,
            goto: None,
            open_login: false,
            open_settings: false,
            share_url: None,
            copy_to_ytm: None,
            sign_out_google: false,
            back: false,
            jump: None,
            remove: None,
            seek_to: None,
            clear_queue: false,
            want_like: false,
            want_add: None,
            toggle_play: false,
            new_playlist: None,
            dialog: None,
            drag_start: None,
            drop_at: None,
            prev_track: false,
            next_track: false,
        };

        if !ctx.egui_wants_keyboard_input() && self.dialog.is_none() {
            use egui::Key;
            let k = |key: Key| ctx.input(|i| i.key_pressed(key));
            let (shift, cmd) = ctx.input(|i| (i.modifiers.shift, i.modifiers.command));
            if k(Key::Space) {
                fr.toggle_play = true;
            }
            if k(Key::ArrowLeft) {
                if shift { fr.prev_track = true } else if fr.st.dur > 0.0 { fr.seek_to = Some((fr.st.pos - 5.0).max(0.0)) }
            }
            if k(Key::ArrowRight) {
                if shift { fr.next_track = true } else if fr.st.dur > 0.0 { fr.seek_to = Some((fr.st.pos + 5.0).min(fr.st.dur - 0.5)) }
            }
            for (key, d) in [(Key::ArrowUp, 5.0), (Key::ArrowDown, -5.0)] {
                if k(key) {
                    if let Some(p) = &self.player {
                        p.set_volume((fr.st.volume + d).clamp(0.0, 100.0));
                        self.dirty = true;
                    }
                }
            }
            if cmd && k(Key::L) {
                fr.want_like = true;
            } else if k(Key::L) {
                self.toggle_lyrics_view();
            }
            if k(Key::Q) {
                self.right = if self.right == Some(Right::Queue) { None } else { Some(Right::Queue) };
            }
            if k(Key::S) {
                self.shuffle = !self.shuffle;
                self.dirty = true;
                self.prefetch_ahead();
                self.toast(if self.shuffle { "Shuffle on" } else { "Shuffle off" });
            }
            if k(Key::R) {
                self.repeat = (self.repeat + 1) % 3;
                self.dirty = true;
                self.toast(["Repeat off", "Repeat all", "Repeat one"][self.repeat as usize]);
            }
            if k(Key::M) {
                self.toggle_mute(fr.st.volume);
            }
            if k(Key::Questionmark) {
                self.show_help = !self.show_help;
            }
            if k(Key::Escape) {
                if self.show_help {
                    self.show_help = false;
                } else if self.nav.last().map(String::as_str) == Some("lyrics") {
                    self.nav.pop();
                }
            }
        }

        self.top_bar(root, &mut fr);
        egui::Panel::bottom("player").exact_size(84.0).frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin { left: 8, right: 8, top: 4, bottom: 6 })).show(root, |ui| {
            self.player_bar(ui, &fr.st, fr.playing, &fr.now, fr.lyrics_ok, fr.lyrics_reason, &mut fr.seek_to, &mut fr.toggle_play, &mut fr.want_like);
        });

        self.side_bar(root, ctx, &mut fr);
        self.right_panel(root, ctx, &mut fr);
        self.content(root, ctx, &mut fr);
        self.overlays(ctx, &mut fr);
        if let Some(d) = fr.drag_start {
            self.drag = Some(d);
        }
        if let Some((dk, _, from)) = &self.drag {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) || self.nav.last() != Some(dk) {
                self.drag = None;
            } else if let Some(t) = self.pages.get(dk).and_then(|s| s.data.as_ref()).and_then(|d| d.shelves.iter().flat_map(|s| s.items.get(*from)).next()).map(|i| i.title.clone()) {
                if let Some(p) = ctx.input(|i| i.pointer.latest_pos()) {
                    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("drag_ghost")));
                    let g = painter.layout_no_wrap(ellipsize(&t, 40), egui::FontId::proportional(14.0), Color32::BLACK);
                    let r = egui::Rect::from_min_size(p + Vec2::new(14.0, 6.0), g.size() + Vec2::new(24.0, 14.0));
                    painter.rect_filled(r, 14.0, Color32::WHITE);
                    painter.galley(r.min + Vec2::new(12.0, 7.0), g, Color32::BLACK);
                }
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            }
        }
        if let Some((key, si, from, to)) = fr.drop_at {
            self.drag = None;
            self.move_in_playlist(key, si, from, to, ctx);
        }
        if let Some(songs) = fr.new_playlist {
            fr.dialog = Some(Dialog::Create { name: String::new(), desc: String::new(), privacy: 0, songs, focus: true });
        }
        if fr.dialog.is_some() {
            self.dialog = fr.dialog;
        }
        self.dialog_ui(ctx);
        if self.show_help {
            let m = egui::Modal::new(egui::Id::unique("help"))
                .backdrop_color(Color32::from_black_alpha(150))
                .frame(egui::Frame::new().shadow(egui::Shadow { offset: [0, 8], blur: 32, spread: 0, color: Color32::from_black_alpha(140) }).fill(Color32::from_rgb(40, 40, 40)).corner_radius(12.0).inner_margin(22))
                .show(ctx, |ui| {
                    ui.set_width(380.0);
                    ui.label(RichText::new("Keyboard shortcuts").size(20.0).strong().color(Color32::WHITE));
                    ui.add_space(12.0);
                    egui::Grid::new("keys").num_columns(2).spacing([28.0, 10.0]).show(ui, |ui| {
                        for (k, what) in [
                            ("Space", "Play / pause"),
                            ("\u{2190}  \u{2192}", "Seek 5 seconds"),
                            ("Shift + \u{2190}  \u{2192}", "Previous / next song"),
                            ("\u{2191}  \u{2193}", "Volume"),
                            ("M", "Mute"),
                            ("Ctrl + L", "Like the current song"),
                            ("L", "Lyrics"),
                            ("Q", "Queue"),
                            ("S  /  R", "Shuffle / repeat"),
                            ("/", "Search"),
                            ("Esc", "Close"),
                            ("?", "This help"),
                        ] {
                            egui::Frame::new().fill(Color32::from_rgb(62, 62, 62)).corner_radius(5.0).inner_margin(egui::Margin::symmetric(8, 3)).show(ui, |ui| {
                                ui.label(RichText::new(k).size(13.0).monospace().color(Color32::WHITE));
                            });
                            ui.label(RichText::new(what).size(14.0).color(DIM));
                            ui.end_row();
                        }
                    });
                });
            if m.should_close() {
                self.show_help = false;
            }
        }

        if fr.back && self.nav.len() > 1 {
            self.nav.pop();
        }
        if let Some((k, src)) = fr.goto {
            self.go(&k, src, ctx);
        }
        if fr.open_login {
            self.open_login();
        }
        if fr.open_settings && self.nav.last().map(String::as_str) != Some("settings") {
            self.nav.push("settings".into());
        }
        if fr.sign_out_google {
            self.sign_out_google(ctx);
        }
        if let Some((name, songs)) = fr.copy_to_ytm {
            self.copy_to_ytm(name, songs, ctx);
        }
        if fr.share_url.is_some() {
            self.share(fr.share_url, ctx);
        }

        match fr.act {
            Some(Act::Play(i)) => self.play_one(i),
            Some(Act::PlayList(l, i)) => self.play_list(l, i),
            Some(Act::Shuffle(l)) => {
                self.shuffle = true;
                self.dirty = true;
                let n = l.iter().filter(|i| playable(i)).count().max(1);
                let i = (self.rand() % n as u64) as usize;
                self.play_list(l, i);
            }
            Some(Act::Open(i)) => self.open(&i, ctx),
            Some(Act::SpSave(uris, save)) => self.sp_save(uris, save),
            None => {}
        }
        if fr.toggle_play {
            self.toggle();
        }
        if fr.prev_track {
            self.prev();
        }
        if fr.next_track {
            self.advance(false);
        }
        if let Some(t) = fr.seek_to {
            if let Some(p) = &self.player {
                p.seek(t);
            }
        }
        if let Some(i) = fr.jump {
            self.qpos = i;
            self.start_current(None);
        }
        if let Some(i) = fr.remove {
            if i < self.queue.len() {
                self.queue.remove(i);
                if i < self.qpos {
                    self.qpos -= 1;
                } else if i == self.qpos {
                    self.qpos = self.qpos.min(self.queue.len().saturating_sub(1));
                    if self.started && !self.queue.is_empty() {
                        self.start_current(None);
                    }
                }
                self.dirty = true;
            }
        }
        if fr.clear_queue {
            let keep = self.queue.get(self.qpos).cloned();
            self.queue = keep.into_iter().collect();
            self.qpos = 0;
            self.dirty = true;
        }
        if fr.want_like {
            self.toggle_like(ctx);
        }
        if let Some((pid, name)) = fr.want_add {
            self.add_to_playlist(pid, name, ctx);
        }

        if (self.dirty && self.last_save.elapsed() > Duration::from_secs(1)) || (fr.playing && self.last_save.elapsed() > Duration::from_secs(5)) {
            self.save_session();
        }
    }
}
