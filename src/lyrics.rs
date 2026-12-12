
use crate::innertube::Client;
use crate::lyric_sources as src;
use serde_json::{Value, json};

#[derive(Clone, Debug, Default)]
pub struct Lyrics {
    pub synced: Vec<(f64, String)>,
    pub words: Vec<Vec<(f64, String)>>,
    pub plain: String,
    pub source: String,
    pub credits: Vec<(String, Option<String>)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Provider {
    YtmThenLrclib,
    Ytm,
    Lrclib,
    Spicy,
    Musixmatch,
    Genius,
}

impl Provider {
    pub const ALL: [Provider; 6] = [Provider::YtmThenLrclib, Provider::Spicy, Provider::Musixmatch, Provider::Ytm, Provider::Lrclib, Provider::Genius];

    pub fn label(self) -> &'static str {
        match self {
            Provider::YtmThenLrclib => "Best available (all sources)",
            Provider::Ytm => "YouTube Music only",
            Provider::Lrclib => "LRCLIB only",
            Provider::Spicy => "Spicy Lyrics only",
            Provider::Musixmatch => "Musixmatch only",
            Provider::Genius => "Genius only (not synced)",
        }
    }
}

#[derive(Clone, Default)]
pub struct Keys {
    pub spicy: String,
    pub musixmatch: String,
}

fn lrc_time(tag: &str) -> Option<f64> {
    let (m, sec) = tag.trim().split_once(':')?;
    Some(m.parse::<f64>().ok()? * 60.0 + sec.parse::<f64>().ok()?)
}

fn parse_words(text: &str) -> Vec<(f64, String)> {
    let mut out: Vec<(f64, String)> = Vec::new();
    let mut rest = text;
    if let Some(i) = rest.find('<') {
        rest = &rest[i..];
    } else {
        return out;
    }
    while let Some(r) = rest.strip_prefix('<') {
        let Some((tag, after)) = r.split_once('>') else { break };
        let Some(t) = lrc_time(tag) else { break };
        let end = after.find('<').unwrap_or(after.len());
        let word = &after[..end];
        if !word.trim().is_empty() {
            out.push((t, word.to_string()));
        }
        rest = &after[end..];
    }
    out
}

pub fn parse_lrc(s: &str) -> (Vec<(f64, String)>, Vec<Vec<(f64, String)>>) {
    let mut out: Vec<(f64, String, Vec<(f64, String)>)> = Vec::new();
    for line in s.lines() {
        let mut rest = line.trim();
        let mut stamps = vec![];
        while let Some(r) = rest.strip_prefix('[') {
            let Some((tag, after)) = r.split_once(']') else { break };
            if let Some(t) = lrc_time(tag) {
                stamps.push(t);
            }
            rest = after;
        }
        let words = parse_words(rest);
        let text = if words.is_empty() { rest.trim().to_string() } else { words.iter().map(|(_, w)| w.as_str()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ") };
        let first = stamps.first().copied().unwrap_or(0.0);
        for t in stamps {
            let w = words.iter().map(|(wt, x)| (wt - first + t, x.clone())).collect();
            out.push((t, text.clone(), w));
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    let words = out.iter().map(|(_, _, w)| w.clone()).collect();
    (out.into_iter().map(|(t, x, _)| (t, x)).collect(), words)
}

impl Lyrics {
    pub fn has_words(&self) -> bool {
        self.words.iter().any(|w| !w.is_empty())
    }
}

fn sanitize(title: &str, artist: &str) -> String {
    const NOISE: [&str; 14] = [
        "official", "lyric", "video", "audio", "hd", "4k", "remaster", "live", "visualizer", "explicit", "deluxe",
        "feat", "ft.", "with ",
    ];
    let mut out = String::new();
    let mut chars = title.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '(' || c == '[' {
            let close = if c == '(' { ')' } else { ']' };
            let mut inner = String::new();
            for d in chars.by_ref() {
                if d == close {
                    break;
                }
                inner.push(d);
            }
            let l = inner.to_lowercase();
            if NOISE.iter().any(|n| l.contains(n)) {
                continue;
            }
            out.push(c);
            out.push_str(&inner);
            out.push(close);
        } else {
            out.push(c);
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let prefix = format!("{} - ", artist.to_lowercase());
    let out = if !artist.is_empty() && out.to_lowercase().starts_with(&prefix) { out[prefix.len()..].to_string() } else { out };
    if out.is_empty() { title.to_string() } else { out }
}

fn find_key<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m.get(key).or_else(|| m.values().find_map(|x| find_key(x, key))),
        Value::Array(a) => a.iter().find_map(|x| find_key(x, key)),
        _ => None,
    }
}

fn find_lyrics_browse_id(v: &Value) -> Option<String> {
    match v {
        Value::Object(m) => {
            if let Some(Value::String(id)) = m.get("browseId") {
                if id.starts_with("MPLYt") {
                    return Some(id.clone());
                }
            }
            m.values().find_map(find_lyrics_browse_id)
        }
        Value::Array(a) => a.iter().find_map(find_lyrics_browse_id),
        _ => None,
    }
}

async fn from_ytm(client: &Client, video_id: &str) -> Option<Lyrics> {
    let watch = client.call("next", json!({ "videoId": video_id, "isAudioOnly": true })).await.ok()?;
    let Some(browse_id) = find_lyrics_browse_id(&watch) else {
        logf!("lyrics {video_id}: YouTube Music lists no lyrics tab");
        return None;
    };
    let android = client.call_android("browse", json!({ "browseId": browse_id })).await;
    if let Err(e) = &android {
        logf!("lyrics {video_id}: timed lyrics request failed ({e:#}), trying plain");
    }
    if let Ok(r) = android {
        if let Some(Value::Array(lines)) = find_key(&r, "timedLyricsData") {
            let synced: Vec<(f64, String)> = lines
                .iter()
                .filter_map(|l| {
                    let t = l.pointer("/cueRange/startTimeMilliseconds")?;
                    let ms = t.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| t.as_f64())?;
                    Some((ms / 1000.0, l.get("lyricLine")?.as_str()?.to_string()))
                })
                .collect();
            if !synced.is_empty() {
                let source = find_key(&r, "sourceMessage").and_then(|s| s.as_str()).unwrap_or("YouTube Music").to_string();
                let words = vec![Vec::new(); synced.len()];
                return Some(Lyrics { synced, words, plain: String::new(), source, ..Default::default() });
            }
        }
    }
    let r = client.call("browse", json!({ "browseId": browse_id })).await.ok()?;
    let shelf = find_key(&r, "musicDescriptionShelfRenderer")?;
    let plain = shelf.pointer("/description/runs/0/text")?.as_str()?.to_string();
    if plain.trim().is_empty() {
        return None;
    }
    let source = shelf.pointer("/footer/runs/0/text").and_then(|s| s.as_str()).unwrap_or("YouTube Music").to_string();
    Some(Lyrics { plain, source, ..Default::default() })
}

async fn from_lrclib(artist: &str, title: &str, duration: u32) -> Option<Lyrics> {
    let http = reqwest::Client::builder()
        .user_agent("ytm-gui/1.0 (ytm-player compatible)")
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .ok()?;
    let clean = sanitize(title, artist);
    let mut v: Option<Value> = None;
    for t in [clean.as_str(), title] {
        let mut q: Vec<(&str, String)> = vec![("artist_name", artist.to_string()), ("track_name", t.to_string())];
        if duration > 0 {
            q.push(("duration", duration.to_string()));
        }
        if let Ok(r) = http.get("https://lrclib.net/api/get").query(&q).send().await {
            if r.status().is_success() {
                v = r.json().await.ok();
                if v.is_some() {
                    break;
                }
            }
        }
    }
    if v.is_none() {
        let near = |x: &Value| duration == 0 || x.get("duration").and_then(|d| d.as_f64()).is_some_and(|d| (d - duration as f64).abs() <= 4.0);
        for q in [format!("{artist} {clean}"), clean.clone()] {
            let Ok(r) = http.get("https://lrclib.net/api/search").query(&[("q", q)]).send().await else { continue };
            let Ok(arr) = r.json::<Vec<Value>>().await else { continue };
            let timed = |x: &&Value| x.get("syncedLyrics").is_some_and(|s| s.is_string());
            v = arr.iter().filter(|x| near(x)).find(timed).cloned();
            if v.is_some() {
                break;
            }
        }
    }
    let v = v?;
    let (synced, words) = v.get("syncedLyrics").and_then(|s| s.as_str()).map(parse_lrc).unwrap_or_default();
    let plain = v.get("plainLyrics").and_then(|s| s.as_str()).unwrap_or("").to_string();
    if synced.is_empty() && plain.is_empty() {
        return None;
    }
    Some(Lyrics { synced, words, plain, source: "LRCLIB".into(), ..Default::default() })
}

pub async fn fetch(client: Client, provider: Provider, keys: Keys, video_id: &str, artist: &str, title: &str, duration: u32) -> Option<Lyrics> {
    let r = fetch_inner(client, provider, keys, video_id, artist, title, duration).await;
    match &r {
        Some(l) => logf!("lyrics {video_id} ({artist} - {title}, {duration}s): {} timed lines{}, {} plain chars, source {}", l.synced.len(), if l.has_words() { " (word-timed)" } else { "" }, l.plain.len(), l.source),
        None => logf!("lyrics {video_id} ({artist} - {title}, {duration}s): none found"),
    }
    r
}

fn rank(l: &Option<Lyrics>) -> u8 {
    match l {
        Some(l) if l.has_words() => 3,
        Some(l) if !l.synced.is_empty() => 2,
        Some(l) if !l.plain.trim().is_empty() => 1,
        _ => 0,
    }
}

fn best(cands: Vec<Option<Lyrics>>) -> Option<Lyrics> {
    let mut out: Option<Lyrics> = None;
    for c in cands {
        if rank(&c) > rank(&out) {
            out = c;
        }
    }
    out
}

async fn fetch_inner(client: Client, provider: Provider, keys: Keys, video_id: &str, artist: &str, title: &str, duration: u32) -> Option<Lyrics> {
    let clean = sanitize(title, artist);
    match provider {
        Provider::Ytm => from_ytm(&client, video_id).await,
        Provider::Lrclib => from_lrclib(artist, title, duration).await,
        Provider::Spicy => src::spicy(&keys.spicy, artist, &clean, duration).await,
        Provider::Musixmatch => src::musixmatch(&keys.musixmatch, artist, &clean, duration).await,
        Provider::Genius => src::genius(artist, &clean).await,
        Provider::YtmThenLrclib => {
            let (s, m, y, l) = tokio::join!(
                src::spicy(&keys.spicy, artist, &clean, duration),
                src::musixmatch(&keys.musixmatch, artist, &clean, duration),
                from_ytm(&client, video_id),
                from_lrclib(artist, title, duration),
            );
            let found = best(vec![s, m, y, l]);
            if rank(&found) >= 1 {
                return found;
            }
            src::genius(artist, &clean).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn best_prefers_precision() {
        let plain = Some(Lyrics { plain: "a".into(), source: "A".into(), ..Default::default() });
        let (s, w) = parse_lrc("[00:01.00]x");
        let line = Some(Lyrics { synced: s, words: w, source: "B".into(), ..Default::default() });
        let (s, w) = parse_lrc("[00:01.00]<00:01.00>x");
        let word = Some(Lyrics { synced: s, words: w, source: "C".into(), ..Default::default() });
        assert_eq!(best(vec![plain.clone(), line.clone()]).unwrap().source, "B");
        assert_eq!(best(vec![line.clone(), word, plain]).unwrap().source, "C");
        assert_eq!(best(vec![line.clone(), line]).unwrap().source, "B");
        assert!(best(vec![None, None]).is_none());
    }

    #[test]
    fn plain_lrc() {
        let (l, w) = parse_lrc("[00:01.00]Hello there\n[00:03.50]Second line\n");
        assert_eq!(l, vec![(1.0, "Hello there".into()), (3.5, "Second line".into())]);
        assert!(w.iter().all(|x| x.is_empty()));
    }

    #[test]
    fn enhanced_lrc_words() {
        let (l, w) = parse_lrc("[00:10.00]<00:10.00>Hello <00:10.50>big <00:11.20>world\n");
        assert_eq!(l[0], (10.0, "Hello big world".into()));
        assert_eq!(w[0].iter().map(|(t, _)| *t).collect::<Vec<_>>(), vec![10.0, 10.5, 11.2]);
        assert_eq!(w[0][1].1.trim(), "big");
    }

    #[test]
    fn repeated_line_shifts_words() {
        let (l, w) = parse_lrc("[00:10.00][00:20.00]<00:10.00>la <00:10.40>la\n");
        assert_eq!(l.len(), 2);
        assert_eq!(w[1][1].0, 20.4);
    }
}
