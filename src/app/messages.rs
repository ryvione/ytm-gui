use super::*;

impl App {
    pub(in crate::app) fn drain(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Page(k, mut r) => {
                    if let Ok(d) = &mut r {
                        for sh in &mut d.shelves {
                            self.fill_matches(&mut sh.items);
                        }
                    }
                    let more = r.as_ref().ok().and_then(|d| d.continuation.clone());
                    let s = self.pages.entry(k.clone()).or_default();
                    s.loading = false;
                    match r {
                        Ok(d) => s.data = Some(d),
                        Err(e) => {
                            logf!("page load failed: {e}");
                            s.error = Some(e)
                        }
                    }
                    if let Some(t) = more {
                        self.load_more(k, t);
                    }
                }
                Msg::PageMore(k, token, r) => {
                    let current = self.pages.get(&k).and_then(|s| s.data.as_ref()).is_some_and(|d| d.continuation.as_deref() == Some(token.as_str()));
                    if !current {
                        continue;
                    }
                    match r {
                        Ok((mut items, next)) => {
                            self.fill_matches(&mut items);
                            let same = |a: &Item, b: &Item| (a.sp_uri.is_some() && a.sp_uri == b.sp_uri) || (a.sp_uri.is_none() && a.video_id.is_some() && a.video_id == b.video_id);
                            let d = self.pages.get_mut(&k).and_then(|s| s.data.as_mut()).expect("checked above");
                            if let Some(shelf) = d.shelves.last_mut() {
                                let fresh: Vec<Item> = items.into_iter().filter(|i| !shelf.items.iter().any(|s| same(s, i))).collect();
                                let follows = matches!((self.queue.last(), shelf.items.last()), (Some(q), Some(l)) if same(q, l));
                                if follows {
                                    self.queue.extend(fresh.iter().filter(|i| playable(i)).cloned());
                                    self.dirty = true;
                                }
                                shelf.items.extend(fresh);
                            }
                            d.continuation = next.clone();
                            if let Some(t) = next {
                                self.load_more(k, t);
                            }
                        }
                        Err(e) => {
                            logf!("page {k}: loading more failed: {e}");
                            if let Some(d) = self.pages.get_mut(&k).and_then(|s| s.data.as_mut()) {
                                d.continuation = None;
                            }
                        }
                    }
                }
                Msg::SpotifyLogin(r) => {
                    self.spotify_busy = false;
                    match r {
                        Ok(sp) => {
                            self.spotify = Some(sp);
                            self.pages.clear();
                            self.fetch("home", self.home_src(), ctx);
                            self.toast("Connected to Spotify");
                        }
                        Err(e) => {
                            logf!("spotify login failed: {e}");
                            self.toast(format!("Spotify sign-in failed: {e}"));
                        }
                    }
                }
                Msg::Matched(uri, found) => {
                    self.matching.remove(&uri);
                    let current = self.matching_for.as_deref() == Some(uri.as_str());
                    match found {
                        Some(vid) => {
                            logf!("matched {uri} -> {vid}");
                            self.matches.insert(uri.clone(), vid.clone());
                            let fix = |i: &mut Item| {
                                if i.sp_uri.as_deref() == Some(uri.as_str()) && i.video_id.is_none() {
                                    i.video_id = Some(vid.clone());
                                }
                            };
                            self.queue.iter_mut().for_each(fix);
                            for d in self.pages.values_mut().filter_map(|s| s.data.as_mut()) {
                                d.shelves.iter_mut().flat_map(|s| s.items.iter_mut()).for_each(fix);
                            }
                            if current {
                                self.start_current(None);
                                if self.queue.len() == 1 {
                                    self.start_radio(vid.clone());
                                }
                            } else {
                                self.prefetch_ahead();
                            }
                        }
                        None if current => {
                            let title = self.queue.get(self.qpos).map(|i| i.title.clone()).unwrap_or_default();
                            logf!("matched {uri}: nothing on YouTube Music");
                            self.toast(format!("Couldn't find \"{title}\" on YouTube Music"));
                            self.matching_for = None;
                            let before = self.qpos;
                            self.advance(false);
                            if self.qpos == before {
                                self.started = false;
                            }
                        }
                        None => {}
                    }
                }
                Msg::Radio(id, mut items) => {
                    let cur = self.queue.first().and_then(|q| q.video_id.clone());
                    let same = |v: Option<&str>| v == Some(id.as_str()) || (v.is_some() && v == cur.as_deref());
                    if self.queue.len() == 1 && (same(cur.as_deref()) || self.audio.get(&id).cloned().flatten() == cur) {
                        if !items.is_empty() && same(items[0].video_id.as_deref()) {
                            let rich = items.remove(0);
                            let cur = &mut self.queue[0];
                            cur.liked = rich.liked;
                            if !rich.artist.is_empty() {
                                cur.artist = rich.artist;
                            }
                            if cur.duration.is_empty() {
                                cur.duration = rich.duration;
                            }
                        }
                        self.queue.extend(items.into_iter().filter(|i| !same(i.video_id.as_deref())));
                        self.dirty = true;
                        self.prefetch_ahead();
                    }
                }
                Msg::Audio(id, alt) => {
                    self.audio_checking.remove(&id);
                    if let Some(a) = &alt {
                        logf!("audio version of {id}: {a}");
                        self.audio.entry(a.clone()).or_insert(None);
                    }
                    self.audio.insert(id.clone(), alt);
                    match self.audio_for.take() {
                        Some((cur, start)) if cur == id => self.start_current(start),
                        other => {
                            self.audio_for = other;
                            self.prefetch_ahead();
                        }
                    }
                }
                Msg::Segments(id, segs) => {
                    self.segs.insert(id, Some(segs));
                }
                Msg::Lyrics(id, l) => {
                    self.lyrics.insert(id, LState::Done(l.map(std::sync::Arc::new)));
                }
                Msg::Resolved(id, url) => {
                    if self.waiting_for.as_deref() == Some(id.as_str()) {
                        self.waiting_for = None;
                        let start = self.waiting_start.take();
                        logf!("resolved {id} after {:.1}s wait: {}", self.waiting_since.elapsed().as_secs_f32(), if url.is_some() { "ok" } else { "FAILED, falling back to mpv's resolver" });
                        match url {
                            Some(u) => self.launch(&id, u, start),
                            None => {
                                if let Some(p) = &self.player {
                                    p.play(&format!("https://music.youtube.com/watch?v={id}"), false, start);
                                }
                            }
                        }
                    }
                }
                Msg::Toast(t) => self.toast(t),
                Msg::Account(a) => self.account = a,
                Msg::Suggestions(q, list) => {
                    if self.search_text.trim() == q {
                        self.suggest = list;
                        self.suggest_sel = None;
                    }
                }
                Msg::ArtColor(url, c) => {
                    self.colors.insert(url, c);
                }
                Msg::LibDone { toast, refresh, open, back } => {
                    self.refresh_pages(&refresh, ctx);
                    if back && self.nav.len() > 1 {
                        self.nav.pop();
                    }
                    if let Some(b) = open {
                        self.go(&format!("detail:{b}"), Source::Browse(b), ctx);
                    }
                    self.toast(toast);
                }
                Msg::DeviceCode(code, url) => {
                    ctx.copy_text(code.clone());
                    open_url(&url);
                    self.login.google = Some((code, url));
                }
                Msg::LoginFailed(e) => {
                    self.login.busy = false;
                    self.login.google = None;
                    self.login.cancel = None;
                    self.login.error = Some(e);
                    self.login.advanced = true;
                }
                Msg::SignedIn(c, name) => {
                    logf!("signed in ({})", if c.is_google() { "Google" } else { "browser cookie" });
                    self.client = Some(c);
                    self.auth_error = None;
                    self.account = Account::SignedIn(name.clone());
                    self.login = LoginForm::default();
                    self.pages.clear();
                    self.lyrics.clear();
                    self.nav.clear();
                    self.go("home", self.home_src(), ctx);
                    self.toast(match name {
                        Some(n) => format!("Signed in as {n}"),
                        None => "Signed in".into(),
                    });
                }
                Msg::SpSaved(uris, saved, toast) => {
                    self.mark_sp_saved(&uris, saved);
                    for u in uris.iter().filter(|u| u.starts_with("spotify:track:")) {
                        if let Some(it) = self.find_sp_item(u) {
                            self.sync_liked_lists(&it, saved);
                        }
                    }
                    if uris.iter().any(|u| !u.starts_with("spotify:track:")) {
                        self.pages.remove(SP_LIB.0);
                    }
                    self.toast(toast);
                }
                Msg::LikeResult(id, liked) => {
                    if let Some(i) = self.queue.iter_mut().find(|i| i.video_id.as_deref() == Some(&id)) {
                        i.liked = liked;
                        let it = i.clone();
                        self.sync_liked_lists(&it, liked);
                    }
                }
            }
        }
        let failed = self.player.as_ref().is_some_and(|p| std::mem::take(&mut p.state.lock().unwrap().failed));
        if failed {
            if let (Some(id), Some(p)) = (self.queue.get(self.qpos).and_then(|i| i.video_id.clone()), &self.player) {
                if self.fallback_for.as_deref() != Some(id.as_str()) {
                    logf!("start {id}: direct URL failed, retrying via mpv/yt-dlp hook");
                    self.fallback_for = Some(id.clone());
                    self.stitched = None;
                    p.play(&format!("https://music.youtube.com/watch?v={id}"), false, self.resume_pos);
                } else {
                    logf!("start {id}: giving up (see ~/.cache/ytm-gui/mpv.log)");
                    self.toast("Couldn't play this song. Details in ~/.cache/ytm-gui/ytm-gui.log");
                }
            }
        }
        let finished = self.player.as_ref().is_some_and(|p| std::mem::take(&mut p.state.lock().unwrap().finished));
        if finished {
            self.advance(true);
        }
        let evs: Vec<MediaControlEvent> = self.mpris.as_ref().map(|m| m.events.try_iter().collect()).unwrap_or_default();
        for e in evs {
            let st = self.player.as_ref().map(|p| p.state.lock().unwrap().clone()).unwrap_or_default();
            let playing = self.started && !st.paused;
            match e {
                MediaControlEvent::Toggle => self.toggle(),
                MediaControlEvent::Play if !playing => self.toggle(),
                MediaControlEvent::Pause if playing => self.toggle(),
                MediaControlEvent::Next => self.advance(false),
                MediaControlEvent::Previous => self.prev(),
                MediaControlEvent::Stop => {
                    if let Some(p) = &self.player {
                        p.stop();
                    }
                    self.started = false;
                }
                MediaControlEvent::SetPosition(p) => {
                    if let Some(pl) = &self.player {
                        pl.seek(p.0.as_secs_f64());
                    }
                }
                MediaControlEvent::SeekBy(dir, d) => {
                    if let Some(pl) = &self.player {
                        let delta = d.as_secs_f64() * if matches!(dir, souvlaki::SeekDirection::Forward) { 1.0 } else { -1.0 };
                        pl.seek((st.pos + delta).max(0.0));
                    }
                }
                MediaControlEvent::Seek(dir) => {
                    if let Some(pl) = &self.player {
                        let delta = if matches!(dir, souvlaki::SeekDirection::Forward) { 5.0 } else { -5.0 };
                        pl.seek((st.pos + delta).max(0.0));
                    }
                }
                MediaControlEvent::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                _ => {}
            }
        }
    }
}
