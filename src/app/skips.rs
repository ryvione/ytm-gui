use super::*;

impl App {
    pub(in crate::app) fn skip_marked_parts(&mut self, ctx: &egui::Context, st: &crate::player::PState) {
        if !self.started {
            return;
        }
        if let Some((id, _, _, since)) = &self.held {
            let ready = matches!(self.segs.get(id), Some(Some(_)));
            if ready || since.elapsed() >= HOLD_FOR_SEGS {
                let (id, src, start, _) = self.held.take().unwrap();
                self.play_now(&id, src, start);
            } else {
                ctx.request_repaint_after(HOLD_FOR_SEGS.saturating_sub(since.elapsed()));
            }
            return;
        }
        if st.loading || st.paused || st.dur <= 0.0 {
            return;
        }
        const LEAD: f64 = 0.25;
        let skips = self.active_skips(st.dur);
        let pos = clock(st, true);
        if let (Some(p), Some(&(_, end))) = (&self.player, skips.iter().find(|(a, b)| pos >= *a - LEAD && pos < *b - 0.5)) {
            logf!("skip: {pos:.1}s -> {end:.1}s");
            p.seek(end.min(st.dur - 0.1));
        } else if let Some(&(a, _)) = skips.iter().find(|(a, _)| *a - LEAD > pos) {
            let wait = a - LEAD - pos;
            if wait < 2.0 {
                ctx.request_repaint_after(Duration::from_secs_f64(wait));
            }
        }
    }

    pub(in crate::app) fn active_skips(&self, dur: f64) -> Vec<(f64, f64)> {
        let Some(id) = self.queue.get(self.qpos).and_then(|i| i.video_id.as_deref()) else { return Vec::new() };
        if !self.settings.skip_intros || self.stitched.as_deref() == Some(id) {
            return Vec::new();
        }
        match self.segs.get(id) {
            Some(Some(segs)) => crate::segments::usable(segs, dur),
            _ => Vec::new(),
        }
    }

    pub(in crate::app) fn lyric_clock(&self, st: &crate::player::PState) -> (Vec<(f64, f64)>, crate::segments::LyricClock) {
        use crate::segments::LyricClock;
        let cur = self.queue.get(self.qpos);
        let id = cur.and_then(|i| i.video_id.as_deref());
        let segs = id.and_then(|id| self.segs.get(id)).and_then(|s| s.as_ref());
        let (Some(id), Some(segs), true) = (id, segs, self.settings.skip_intros) else { return (Vec::new(), LyricClock::Same) };
        let stitched = self.stitched.as_deref() == Some(id);
        let video = crate::segments::video_len(segs).unwrap_or(if stitched { 0.0 } else { st.dur });
        let cuts = crate::segments::usable(segs, if video > 0.0 { video } else { st.dur });
        let cut: f64 = cuts.iter().map(|(a, b)| b - a).sum();
        let video = if video > 0.0 { video } else { st.dur + cut };
        let lyrics_len = cur.map_or(0, |i| i.dur_secs()) as f64;
        (cuts, LyricClock::pick(stitched, lyrics_len, video, cut))
    }

    pub(in crate::app) fn want_segs(&mut self, id: &str) {
        if !self.settings.skip_intros || self.segs.contains_key(id) {
            return;
        }
        self.segs.insert(id.to_string(), None);
        let (tx, ctx, id) = (self.tx.clone(), self.ctx.clone(), id.to_string());
        self.rt.spawn(async move {
            let segs = crate::segments::fetch(&id).await;
            let _ = tx.send(Msg::Segments(id, segs));
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn launch(&mut self, id: &str, src: String, start: Option<f64>) {
        if self.settings.skip_intros && matches!(self.segs.get(id), Some(None)) {
            logf!("start {id}: waiting for skip list");
            self.held = Some((id.to_string(), src, start, Instant::now()));
            self.ctx.request_repaint_after(HOLD_FOR_SEGS);
            if let Some(p) = &self.player {
                p.silence();
            }
            return;
        }
        self.play_now(id, src, start);
    }

    pub(in crate::app) fn play_now(&mut self, id: &str, src: String, start: Option<f64>) {
        let Some(p) = &self.player else { return };
        match self.stitch_for(id, self.qpos, &src) {
            Some(edl) => {
                logf!("start {id}: skippable parts cut out");
                p.play(&edl, true, start);
                self.stitched = Some(id.to_string());
            }
            None => {
                p.play(&src, true, start);
                self.stitched = None;
            }
        }
    }

    pub(in crate::app) fn stitch_for(&self, id: &str, qi: usize, src: &str) -> Option<String> {
        if !self.settings.skip_intros {
            return None;
        }
        let segs = self.segs.get(id)?.as_ref()?;
        let dur = crate::segments::video_len(segs).unwrap_or(self.queue.get(qi)?.dur_secs() as f64);
        let skips = crate::segments::usable(segs, dur);
        (!skips.is_empty()).then(|| crate::segments::stitch(src, &skips, dur))
    }
}

pub(in crate::app) fn clock(st: &crate::player::PState, playing: bool) -> f64 {
    let moving = playing && !st.loading && !st.buffering;
    st.pos + st.pos_at.filter(|_| moving).map_or(0.0, |t| t.elapsed().as_secs_f64().min(0.6))
}
