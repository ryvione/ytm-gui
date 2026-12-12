
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Seg {
    pub start: f64,
    pub end: f64,
    video_dur: f64,
}

pub async fn fetch(video_id: &str) -> Vec<Seg> {
    let Ok(http) = reqwest::Client::builder().timeout(Duration::from_secs(8)).build() else { return vec![] };
    let r = http
        .get("https://sponsor.ajay.app/api/skipSegments")
        .query(&[
            ("videoID", video_id),
            ("categories", r#"["intro","music_offtopic","outro","filler","sponsor","selfpromo","interaction"]"#),
            ("actionTypes", r#"["skip"]"#),
        ])
        .send()
        .await;
    let Ok(r) = r else { return vec![] };
    let Ok(v) = r.json::<serde_json::Value>().await else { return vec![] };
    let mut out: Vec<Seg> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| {
            let votes = s.get("votes").and_then(|x| x.as_i64()).unwrap_or(0);
            let locked = s.get("locked").and_then(|x| x.as_i64()).unwrap_or(0) != 0;
            votes >= 0 || locked
        })
        .filter_map(|s| {
            let seg = s.get("segment")?.as_array()?;
            let video_dur = s.get("videoDuration").and_then(|x| x.as_f64()).unwrap_or(0.0);
            Some(Seg { start: seg.first()?.as_f64()?, end: seg.get(1)?.as_f64()?, video_dur })
        })
        .filter(|s| s.end > s.start)
        .collect();
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    out
}

pub fn video_len(segs: &[Seg]) -> Option<f64> {
    let mut counts: Vec<(i64, usize, f64)> = Vec::new();
    for s in segs.iter().filter(|s| s.video_dur > 0.0) {
        let k = s.video_dur.round() as i64;
        match counts.iter_mut().find(|c| (c.0 - k).abs() <= 1) {
            Some(c) => c.1 += 1,
            None => counts.push((k, 1, s.video_dur)),
        }
    }
    counts.into_iter().max_by_key(|c| c.1).map(|c| c.2)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LyricClock {
    Same,
    RemoveCuts,
    AddCuts,
}

impl LyricClock {
    pub fn pick(stitched: bool, lyrics_len: f64, video_len: f64, cut: f64) -> Self {
        let full = lyrics_len > 0.0 && cut > 0.0 && (lyrics_len - video_len).abs() < (lyrics_len - (video_len - cut)).abs();
        match (stitched, full) {
            (true, true) => Self::AddCuts,
            (false, false) if cut > 0.0 => Self::RemoveCuts,
            _ => Self::Same,
        }
    }

    pub fn to_lyrics(self, cuts: &[(f64, f64)], pos: f64) -> f64 {
        match self {
            Self::Same => pos,
            Self::RemoveCuts => music_time(cuts, pos),
            Self::AddCuts => play_time(cuts, pos),
        }
    }

    pub fn to_player(self, cuts: &[(f64, f64)], t: f64) -> f64 {
        match self {
            Self::Same => t,
            Self::RemoveCuts => play_time(cuts, t),
            Self::AddCuts => music_time(cuts, t),
        }
    }
}

pub fn usable(segs: &[Seg], dur: f64) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    if dur <= 0.0 {
        return out;
    }
    for s in segs.iter().filter(|s| s.video_dur <= 0.0 || (s.video_dur - dur).abs() <= 3.0) {
        let (a, b) = (s.start.max(0.0), s.end.min(dur));
        if b - a < 0.3 {
            continue;
        }
        match out.last_mut() {
            Some(last) if a <= last.1 + 0.5 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

pub fn stitch(src: &str, skips: &[(f64, f64)], dur: f64) -> String {
    let mut parts = Vec::new();
    let mut from = 0.0;
    for &(a, b) in skips {
        if a - from > 0.05 {
            parts.push(format!("%{}%{src},start={from:.3},length={:.3}", src.len(), a - from));
        }
        from = b;
    }
    if dur - from > 0.5 {
        parts.push(format!("%{}%{src},start={from:.3}", src.len()));
    }
    format!("edl://{}", parts.join(";"))
}

pub fn music_time(skips: &[(f64, f64)], pos: f64) -> f64 {
    pos - skips.iter().filter(|(a, _)| *a < pos).map(|(a, b)| b.min(pos) - a).sum::<f64>()
}

pub fn play_time(skips: &[(f64, f64)], t: f64) -> f64 {
    let mut p = t;
    for (a, b) in skips {
        if *a <= p {
            p += b - a;
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(start: f64, end: f64, video_dur: f64) -> Seg {
        Seg { start, end, video_dur }
    }

    #[test]
    fn drops_other_cuts_and_merges() {
        let segs = [seg(0.0, 10.0, 240.0), seg(9.8, 15.0, 0.0), seg(100.0, 120.0, 300.0), seg(150.0, 160.0, 241.0)];
        assert_eq!(usable(&segs, 240.5), vec![(0.0, 15.0), (150.0, 160.0)]);
        assert!(usable(&segs, 0.0).is_empty());
    }

    #[test]
    fn lyric_clock_follows_what_the_lyrics_were_timed_on() {
        assert_eq!(LyricClock::pick(true, 260.0, 300.0, 40.0), LyricClock::Same);
        assert_eq!(LyricClock::pick(false, 260.0, 300.0, 40.0), LyricClock::RemoveCuts);
        assert_eq!(LyricClock::pick(true, 299.0, 300.0, 40.0), LyricClock::AddCuts);
        assert_eq!(LyricClock::pick(false, 299.0, 300.0, 40.0), LyricClock::Same);
        let cuts = [(100.0, 140.0)];
        let c = LyricClock::AddCuts;
        assert_eq!(c.to_lyrics(&cuts, 110.0), 150.0);
        assert_eq!(c.to_player(&cuts, 150.0), 110.0);
        assert_eq!(video_len(&[seg(0.0, 1.0, 300.2), seg(5.0, 6.0, 299.9), seg(7.0, 8.0, 250.0)]), Some(300.2));
    }

    #[test]
    fn stitches_music_parts() {
        let src = "/a,b.webm";
        assert_eq!(
            stitch(src, &[(0.0, 10.0), (100.0, 120.0)], 200.0),
            "edl://%9%/a,b.webm,start=10.000,length=90.000;%9%/a,b.webm,start=120.000"
        );
        assert_eq!(stitch(src, &[(180.0, 200.0)], 200.0), "edl://%9%/a,b.webm,start=0.000,length=180.000");
    }

    #[test]
    fn lyric_clock_round_trips() {
        let skips = [(0.0, 10.0), (100.0, 120.0)];
        assert_eq!(music_time(&skips, 5.0), 0.0);
        assert_eq!(music_time(&skips, 50.0), 40.0);
        assert_eq!(music_time(&skips, 110.0), 90.0);
        assert_eq!(music_time(&skips, 130.0), 100.0);
        for t in [0.0, 40.0, 89.0, 95.0, 150.0] {
            let p = play_time(&skips, t);
            assert!(!skips.iter().any(|(a, b)| p > *a && p < *b), "{t} -> {p} lands inside a skip");
            assert!((music_time(&skips, p) - t).abs() < 1e-9);
        }
    }
}
