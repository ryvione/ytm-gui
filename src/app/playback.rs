use super::*;

impl App {
    pub(in crate::app) fn toggle_mute(&mut self, volume: f64) {
        if let Some(p) = &self.player {
            if volume > 0.0 {
                self.unmute_to = volume;
                p.set_volume(0.0);
            } else {
                p.set_volume(if self.unmute_to > 0.0 { self.unmute_to } else { 60.0 });
            }
        }
        self.dirty = true;
    }

    pub(in crate::app) fn play_one(&mut self, mut item: Item) {
        self.fill_matches(std::slice::from_mut(&mut item));
        let spotify = item.sp_uri.is_some();
        let Some(id) = item.video_id.clone().or_else(|| item.sp_uri.clone()) else { return };
        self.queue = vec![item];
        self.qpos = 0;
        self.start_current(None);
        if !spotify {
            self.start_radio(id);
        }
    }

    pub(in crate::app) fn play_list(&mut self, mut items: Vec<Item>, idx: usize) {
        self.fill_matches(&mut items);
        let qpos = items.iter().take(idx).filter(|i| playable(i)).count();
        self.queue = items.into_iter().filter(playable).collect();
        self.qpos = qpos.min(self.queue.len().saturating_sub(1));
        self.start_current(None);
    }

    pub(in crate::app) fn start_current(&mut self, start: Option<f64>) {
        self.dirty = true;
        self.matching_for = None;
        self.audio_for = None;
        let Some(cur) = self.queue.get(self.qpos).cloned() else { return };
        if self.player.is_none() {
            return;
        }
        let Some(id) = cur.video_id.clone() else {
            let Some(uri) = cur.sp_uri.clone() else { return };
            if self.client.is_none() {
                self.toast("Sign in to YouTube Music to play Spotify songs");
                return;
            }
            logf!("start {uri}: looking it up on YouTube Music");
            if let Some(p) = &self.player {
                p.silence();
            }
            self.started = true;
            self.waiting_for = None;
            self.held = None;
            self.matching_for = Some(uri);
            self.want_match(&cur);
            self.prefetch_ahead();
            return;
        };
        let id = match self.audio_id(&id) {
            Some(a) => a,
            None => {
                logf!("start {id}: checking for an audio-only version");
                if let Some(p) = &self.player {
                    p.silence();
                }
                self.started = true;
                self.waiting_for = None;
                self.held = None;
                self.audio_for = Some((id.clone(), start));
                self.want_audio(&id);
                return;
            }
        };
        if cur.video_id.as_deref() != Some(id.as_str()) {
            logf!("start {}: playing its audio-only version {id}", cur.video_id.as_deref().unwrap_or(""));
            if let Some(q) = self.queue.get_mut(self.qpos) {
                q.video_id = Some(id.clone());
            }
            if let Some(u) = &cur.sp_uri {
                self.matches.insert(u.clone(), id.clone());
            }
        }
        self.started = true;
        self.counted = None;
        self.waiting_for = None;
        self.fallback_for = None;
        self.stitched = None;
        self.held = None;
        self.want_segs(&id);
        logf!("start {id}: {}", self.queue.get(self.qpos).map(|i| i.title.as_str()).unwrap_or(""));
        if let Some(path) = self.cache.path(&id) {
            logf!("start {id}: from disk cache");
            self.cache.touch(&path);
            self.launch(&id, path.to_string_lossy().into_owned(), start);
        } else if let Some(url) = self.resolver.cached(&id) {
            logf!("start {id}: pre-resolved URL");
            self.launch(&id, url, start);
        } else {
            if let Some(p) = &self.player {
                p.silence();
            }
            logf!("start {id}: resolving URL");
            self.waiting_for = Some(id.clone());
            self.waiting_start = start;
            self.waiting_since = Instant::now();
            self.resolver.resolve(&id, true);
        }
        self.prefetch_ahead();
    }

    pub(in crate::app) fn shuffle_pick(&mut self) -> Option<usize> {
        if self.queue.len() < 2 {
            return None;
        }
        if let Some((i, id)) = &self.shuffle_next {
            if *i != self.qpos && self.queue.get(*i).and_then(|q| q.video_id.as_ref()) == Some(id) {
                return Some(*i);
            }
        }
        loop {
            let n = (self.rand() % self.queue.len() as u64) as usize;
            if n != self.qpos {
                self.shuffle_next = self.queue[n].video_id.clone().map(|id| (n, id));
                return Some(n);
            }
        }
    }

    pub(in crate::app) fn audio_id(&self, video_id: &str) -> Option<String> {
        if !self.settings.prefer_audio || self.client.is_none() {
            return Some(video_id.to_string());
        }
        match self.audio.get(video_id)? {
            Some(a) => Some(a.clone()),
            None => Some(video_id.to_string()),
        }
    }

    pub(in crate::app) fn want_audio(&mut self, video_id: &str) {
        let Some(c) = self.client.clone() else { return };
        if self.audio.contains_key(video_id) || !self.audio_checking.insert(video_id.to_string()) {
            return;
        }
        let (tx, ctx, id) = (self.tx.clone(), self.ctx.clone(), video_id.to_string());
        self.rt.spawn(async move {
            let alt = match c.radio(&id).await {
                Ok(v) => parse::audio_version(&v, &id),
                Err(e) => {
                    logf!("audio version of {id}: {e:#}");
                    None
                }
            };
            let _ = tx.send(Msg::Audio(id, alt));
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn start_radio(&mut self, id: String) {
        let Some(c) = self.client.clone() else { return };
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            if let Ok(v) = c.radio(&id).await {
                let mut out = vec![];
                parse::watch_queue(&v, &mut out);
                let _ = tx.send(Msg::Radio(id, out));
                ctx.request_repaint();
            }
        });
    }

    pub(in crate::app) fn prefetch_ahead(&mut self) {
        let ahead: Vec<usize> = if self.shuffle {
            self.shuffle_pick().into_iter().collect()
        } else {
            (1..=3).map(|i| self.qpos + i).collect()
        };
        for i in ahead {
            if let Some(q) = self.queue.get(i).filter(|q| q.video_id.is_none()).cloned() {
                self.want_match(&q);
            }
            if let Some(vid) = self.queue.get(i).and_then(|q| q.video_id.clone()) {
                let Some(id) = self.audio_id(&vid) else {
                    self.want_audio(&vid);
                    continue;
                };
                self.want_segs(&id);
                if self.cache.path(&id).is_none() {
                    self.resolver.resolve(&id, false);
                }
            }
        }
    }

    pub(in crate::app) fn toggle(&mut self) {
        if !self.started && self.qpos < self.queue.len() {
            let r = self.resume_pos.take();
            self.start_current(r);
        } else if let Some(p) = &self.player {
            p.toggle();
        }
    }

    pub(in crate::app) fn try_crossfade(&mut self, pos: f64, dur: f64) {
        let secs = self.settings.crossfade_secs as f64;
        if secs < 0.5 || self.repeat == 2 || !self.started || dur < secs * 2.0 + 6.0 || self.queue.len() < 2 {
            return;
        }
        if pos < 3.0 {
            self.xfade_done_for = None;
        }
        let remaining = dur - pos;
        if remaining > secs + 0.6 || remaining < 0.3 {
            return;
        }
        let Some(cur_id) = self.queue.get(self.qpos).and_then(|i| i.video_id.clone()) else { return };
        if self.xfade_done_for.as_deref() == Some(cur_id.as_str()) {
            return;
        }
        let next = if self.shuffle {
            let Some(n) = self.shuffle_pick() else { return };
            n
        } else if self.qpos + 1 < self.queue.len() {
            self.qpos + 1
        } else if self.repeat == 1 {
            0
        } else {
            return;
        };
        let Some(next_id) = self.queue[next].video_id.clone() else { return };
        let (src, direct) = if let Some(p) = self.cache.path(&next_id) {
            (p.to_string_lossy().to_string(), true)
        } else if let Some(u) = self.resolver.cached(&next_id) {
            (u, true)
        } else {
            self.resolver.resolve(&next_id, false);
            self.xfade_done_for = Some(cur_id);
            logf!("crossfade skipped: next track {next_id} not resolved yet");
            return;
        };
        let Some(p) = &self.player else { return };
        let (src, stitched) = match self.stitch_for(&next_id, next, &src) {
            Some(edl) => (edl, Some(next_id)),
            None => (src, None),
        };
        p.crossfade(&src, direct, remaining.clamp(1.0, secs));
        self.stitched = stitched;
        self.held = None;
        self.xfade_done_for = Some(cur_id);
        self.qpos = next;
        self.counted = None;
        self.waiting_for = None;
        self.fallback_for = None;
        self.dirty = true;
        self.prefetch_ahead();
    }

    pub(in crate::app) fn advance(&mut self, natural: bool) {
        if self.queue.is_empty() {
            return;
        }
        if natural && self.repeat == 2 {
            self.start_current(None);
            return;
        }
        if let Some(n) = self.shuffle.then(|| self.shuffle_pick()).flatten() {
            self.qpos = n;
        } else if self.qpos + 1 < self.queue.len() {
            self.qpos += 1;
        } else if self.repeat == 1 {
            self.qpos = 0;
        } else if natural {
            self.started = false;
            self.dirty = true;
            return;
        } else {
            return;
        }
        self.start_current(None);
    }

    pub(in crate::app) fn prev(&mut self) {
        let pos = self.player.as_ref().map(|p| p.state.lock().unwrap().pos).unwrap_or(0.0);
        if pos > 4.0 || self.qpos == 0 {
            if let Some(p) = &self.player {
                p.seek(0.0);
            }
        } else {
            self.qpos -= 1;
            self.start_current(None);
        }
    }

    pub(in crate::app) fn queue_next(&mut self, mut item: Item) {
        self.fill_matches(std::slice::from_mut(&mut item));
        if !playable(&item) {
            return;
        }
        if self.queue.is_empty() {
            self.queue = vec![item];
            self.qpos = 0;
            self.start_current(None);
        } else {
            let at = (self.qpos + 1).min(self.queue.len());
            self.queue.insert(at, item);
            self.toast("Will play next");
        }
        self.dirty = true;
    }

    pub(in crate::app) fn queue_add(&mut self, item: Item) {
        if item.video_id.is_none() {
            return;
        }
        if self.queue.is_empty() {
            self.queue = vec![item];
            self.qpos = 0;
            self.start_current(None);
        } else {
            self.queue.push(item);
            self.toast("Added to queue");
        }
        self.dirty = true;
    }

    pub(in crate::app) fn save_session(&mut self) {
        let (vol, pos) = self
            .player
            .as_ref()
            .map(|p| {
                let s = p.state.lock().unwrap();
                (s.volume, s.pos)
            })
            .unwrap_or((80.0, 0.0));
        session::save(&session::Snapshot {
            volume: vol,
            repeat: ["off", "all", "one"][self.repeat as usize],
            shuffle: self.shuffle,
            queue: &self.queue,
            index: self.qpos,
            position: if self.started { pos } else { self.resume_pos.unwrap_or(0.0) },
        });
        self.last_save = Instant::now();
        self.dirty = false;
    }
}
