
use crate::lyrics::{Lyrics, parse_lrc};
use serde_json::Value;
use std::time::Duration;

const UA: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0";

fn http() -> Option<reqwest::Client> {
    reqwest::Client::builder().user_agent(UA).timeout(Duration::from_secs(10)).build().ok()
}

pub fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

pub fn loose_eq(a: &str, b: &str) -> bool {
    let (a, b) = (norm(a), norm(b));
    !a.is_empty() && !b.is_empty() && (a.contains(&b) || b.contains(&a))
}

fn main_artist(artist: &str) -> &str {
    let mut a = artist;
    for sep in [",", " & ", " feat", " ft.", " x ", " and "] {
        if let Some(i) = a.to_lowercase().find(sep) {
            a = &a[..i];
        }
    }
    a.trim()
}

fn same_song(title: &str, artist: &str, got_title: &str, got_artist: &str) -> bool {
    loose_eq(title, got_title) && (artist.is_empty() || loose_eq(main_artist(artist), got_artist) || loose_eq(artist, got_artist))
}

fn lines_of(synced: &[(f64, String)]) -> Vec<Vec<(f64, String)>> {
    vec![Vec::new(); synced.len()]
}

pub async fn spicy(key: &str, artist: &str, title: &str, duration: u32) -> Option<Lyrics> {
    if key.trim().is_empty() {
        return None;
    }
    let http = http()?;
    let auth = format!("Bearer {}", key.trim());
    let mut q = vec![("title", title.to_string()), ("artist", main_artist(artist).to_string())];
    if duration > 0 {
        q.push(("duration", duration.to_string()));
    }
    let r = http.get("https://api.spicylyrics.org/v1/tracks/search").header("Authorization", &auth).query(&q).send().await.ok()?;
    if !r.status().is_success() {
        logf!("spicy lyrics search: HTTP {}", r.status());
        return None;
    }
    let v: Value = r.json().await.ok()?;
    let hit = v.pointer("/Body/results")?.as_array()?.iter().find(|h| {
        let tier = h.get("tier").and_then(|t| t.as_str()).unwrap_or("");
        let near = duration == 0 || h.get("duration").and_then(|d| d.as_f64()).is_none_or(|d| (d - duration as f64).abs() <= 5.0);
        matches!(tier, "exact" | "likely") && near
    })?;
    let id = hit.get("id")?.as_str()?;
    let r = http.get(format!("https://api.spicylyrics.org/v1/lyrics/{id}")).header("Authorization", &auth).send().await.ok()?;
    if !r.status().is_success() {
        if r.status().as_u16() != 404 {
            logf!("spicy lyrics {id}: HTTP {}", r.status());
        }
        return None;
    }
    let v: Value = r.json().await.ok()?;
    parse_spicy(v.get("Body")?)
}

pub fn parse_spicy(b: &Value) -> Option<Lyrics> {
    let t = |v: &Value| v.as_f64();
    let src = b.get("source").and_then(|s| s.as_str()).unwrap_or("unknown");
    let mut out = Lyrics { source: match src {
        "apple_music" => "Spicy Lyrics \u{2022} Apple Music".into(),
        "spotify" => "Spicy Lyrics \u{2022} Spotify".into(),
        _ => "Spicy Lyrics".into(),
    }, ..Default::default() };
    if let Some(a) = b.get("UploadAttribution") {
        for (k, label) in [("Maker", "synced by"), ("Uploader", "uploaded by")] {
            if let Some(c) = a.get(k) {
                let name = c.get("username").and_then(|x| x.as_str()).unwrap_or("");
                if !name.is_empty() {
                    out.credits.push((format!("{label} {name}"), c.get("url").and_then(|x| x.as_str()).map(String::from)));
                }
            }
        }
    }
    match b.get("Type").and_then(|x| x.as_str())? {
        "Syllable" => {
            let mut lines: Vec<(f64, Vec<(f64, String)>)> = Vec::new();
            for l in b.get("Content")?.as_array()? {
                let mut groups: Vec<&Value> = l.get("Lead").into_iter().collect();
                if let Some(bg) = l.get("Background").and_then(|x| x.as_array()) {
                    groups.extend(bg.iter());
                }
                for g in groups {
                    let syl = g.get("Syllables").and_then(|x| x.as_array()).cloned().unwrap_or_default();
                    let mut words: Vec<(f64, String)> = Vec::new();
                    for s in &syl {
                        let (Some(st), Some(text)) = (s.get("StartTime").and_then(t), s.get("Text").and_then(|x| x.as_str())) else { continue };
                        let joined = s.get("IsPartOfWord").and_then(|x| x.as_bool()).unwrap_or(false);
                        words.push((st, if joined { text.to_string() } else { format!("{text} ") }));
                    }
                    if let Some(last) = words.last_mut() {
                        last.1 = last.1.trim_end().to_string();
                    }
                    let start = g.get("StartTime").and_then(t).or(words.first().map(|w| w.0));
                    if let (Some(start), false) = (start, words.is_empty()) {
                        lines.push((start, words));
                    }
                }
            }
            lines.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (start, words) in lines {
                let text = words.iter().map(|w| w.1.as_str()).collect::<String>();
                out.synced.push((start, text.split_whitespace().collect::<Vec<_>>().join(" ")));
                out.words.push(words);
            }
        }
        "Line" => {
            for l in b.get("Content")?.as_array()? {
                if let (Some(st), Some(text)) = (l.get("StartTime").and_then(t), l.get("Text").and_then(|x| x.as_str())) {
                    out.synced.push((st, text.to_string()));
                }
            }
            out.words = lines_of(&out.synced);
        }
        _ => {
            let lines = b.get("Lines")?.as_array()?;
            out.plain = lines.iter().filter_map(|l| l.get("Text").and_then(|x| x.as_str())).collect::<Vec<_>>().join("\n");
        }
    }
    (!out.synced.is_empty() || !out.plain.trim().is_empty()).then_some(out)
}

pub async fn musixmatch(token: &str, artist: &str, title: &str, duration: u32) -> Option<Lyrics> {
    if token.trim().is_empty() {
        return None;
    }
    let http = http()?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut q: Vec<(&str, String)> = vec![
        ("format", "json".into()),
        ("namespace", "lyrics_richsynched".into()),
        ("subtitle_format", "lrc".into()),
        ("app_id", "web-desktop-app-v1.0".into()),
        ("q_artist", main_artist(artist).into()),
        ("q_track", title.into()),
        ("optional_calls", "track.richsync".into()),
        ("usertoken", token.trim().into()),
        ("t", now.to_string()),
    ];
    if duration > 0 {
        q.push(("q_duration", duration.to_string()));
    }
    let r = http
        .get("https://apic-desktop.musixmatch.com/ws/1.1/macro.subtitles.get")
        .header("Cookie", "AWSELBCORS=0; AWSELB=0")
        .query(&q)
        .send()
        .await
        .ok()?;
    let v: Value = r.json().await.ok()?;
    let calls = v.pointer("/message/body/macro_calls")?;
    let body = |name: &str| calls.get(name).and_then(|c| c.pointer("/message/body")).filter(|b| b.is_object());
    let status = |name: &str| calls.get(name).and_then(|c| c.pointer("/message/header/status_code")).and_then(|s| s.as_i64()).unwrap_or(0);
    if status("matcher.track.get") == 401 {
        logf!("musixmatch: the token was refused (401); get a new one in Settings > Lyrics");
        return None;
    }
    let track = body("matcher.track.get")?.get("track")?;
    let got_t = track.get("track_name").and_then(|x| x.as_str()).unwrap_or("");
    let got_a = track.get("artist_name").and_then(|x| x.as_str()).unwrap_or("");
    if !same_song(title, artist, got_t, got_a) {
        logf!("musixmatch: answered with a different song ({got_a} - {got_t}); ignoring (an anonymous or expired token gets decoys)");
        return None;
    }
    let mut out = Lyrics { source: "Musixmatch".into(), ..Default::default() };
    if let Some(rs) = body("track.richsync.get").and_then(|b| b.pointer("/richsync/richsync_body")).and_then(|x| x.as_str()) {
        if let Ok(Value::Array(lines)) = serde_json::from_str::<Value>(rs) {
            for l in &lines {
                let Some(ts) = l.get("ts").and_then(|x| x.as_f64()) else { continue };
                let mut words: Vec<(f64, String)> = Vec::new();
                for p in l.get("l").and_then(|x| x.as_array()).into_iter().flatten() {
                    let c = p.get("c").and_then(|x| x.as_str()).unwrap_or("");
                    let o = p.get("o").and_then(|x| x.as_f64()).unwrap_or(0.0);
                    if c.trim().is_empty() {
                        if let Some(w) = words.last_mut() {
                            w.1.push_str(c);
                        }
                    } else {
                        words.push((ts + o, c.to_string()));
                    }
                }
                let text = l.get("x").and_then(|x| x.as_str()).map(String::from).unwrap_or_else(|| words.iter().map(|w| w.1.as_str()).collect());
                out.synced.push((ts, text.trim().to_string()));
                out.words.push(words);
            }
        }
    }
    if out.synced.is_empty() {
        if let Some(lrc) = body("track.subtitles.get").and_then(|b| b.pointer("/subtitle_list/0/subtitle/subtitle_body")).and_then(|x| x.as_str()) {
            let (s, w) = parse_lrc(lrc);
            out.synced = s;
            out.words = w;
        }
    }
    if let Some(p) = body("track.lyrics.get").and_then(|b| b.pointer("/lyrics/lyrics_body")).and_then(|x| x.as_str()) {
        out.plain = p.trim().to_string();
    }
    (!out.synced.is_empty() || !out.plain.is_empty()).then_some(out)
}

pub async fn genius(artist: &str, title: &str) -> Option<Lyrics> {
    let http = http()?;
    let q = format!("{} {title}", main_artist(artist));
    let v: Value = http.get("https://genius.com/api/search/multi").query(&[("per_page", "5"), ("q", q.as_str())]).send().await.ok()?.json().await.ok()?;
    let url = v.pointer("/response/sections")?.as_array()?.iter().filter(|s| s.get("type").and_then(|t| t.as_str()) == Some("song")).flat_map(|s| s.get("hits").and_then(|h| h.as_array()).into_iter().flatten()).find_map(|h| {
        let r = h.get("result")?;
        let t = r.get("title").and_then(|x| x.as_str()).unwrap_or("");
        let a = r.pointer("/primary_artist/name").and_then(|x| x.as_str()).unwrap_or("");
        same_song(title, artist, t, a).then(|| r.get("url")?.as_str().map(String::from)).flatten()
    })?;
    let html = http.get(&url).send().await.ok()?.text().await.ok()?;
    let text = genius_extract(&html);
    (!text.trim().is_empty()).then(|| Lyrics { plain: text, source: "Genius".into(), credits: vec![("view on Genius".into(), Some(url))], ..Default::default() })
}

fn div_end(s: &str, start: usize) -> usize {
    let mut depth = 0usize;
    let mut i = start;
    while i < s.len() {
        let rest = &s[i..];
        if rest.starts_with("<div") {
            depth += 1;
            i += 4;
        } else if rest.starts_with("</div>") {
            depth = depth.saturating_sub(1);
            i += 6;
            if depth == 0 {
                return i;
            }
        } else {
            i += rest.chars().next().map_or(1, |c| c.len_utf8());
        }
    }
    s.len()
}

pub fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest[..rest.len().min(12)].find(';') else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            e if e.starts_with("#x") || e.starts_with("#X") => u32::from_str_radix(&e[2..], 16).ok().and_then(char::from_u32),
            e if e.starts_with('#') => e[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn genius_extract(html: &str) -> String {
    let mut parts = Vec::new();
    let mut from = 0;
    while let Some(i) = html[from..].find("<div data-lyrics-container=\"true\"") {
        let start = from + i;
        let end = div_end(html, start);
        let mut inner = html[start..end].to_string();
        while let Some(x) = inner.find("<div data-exclude-from-selection=\"true\"") {
            let e = div_end(&inner, x);
            inner.replace_range(x..e, "");
        }
        let inner = inner.replace("<br/>", "\n").replace("<br>", "\n");
        let mut text = String::new();
        let mut in_tag = false;
        for c in inner.chars() {
            match c {
                '<' => in_tag = true,
                '>' => in_tag = false,
                c if !in_tag => text.push(c),
                _ => {}
            }
        }
        parts.push(decode_entities(&text).trim().to_string());
        from = end;
    }
    let text = parts.join("\n");
    text.replace("\n[", "\n\n[").lines().map(str::trim_end).collect::<Vec<_>>().join("\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genius_html() {
        let html = r#"<div x><div data-lyrics-container="true" class="a"><div data-exclude-from-selection="true"><span>271 Contributors</span><div>x</div></div>[Verse 1]<br/>We&#x27;re no <i>strangers</i> to love<br/>You know the rules &amp; so do I</div><div data-lyrics-container="true">[Chorus]<br>Never gonna</div></div>"#;
        assert_eq!(genius_extract(html), "[Verse 1]\nWe're no strangers to love\nYou know the rules & so do I\n\n[Chorus]\nNever gonna");
    }

    #[test]
    fn matching() {
        assert!(same_song("Never Gonna Give You Up", "Rick Astley", "Never Gonna Give You Up", "Rick Astley"));
        assert!(same_song("PPPP (feat. Hatsune Miku & Kasane Teto)", "TAK", "PPPP", "TAK"));
        assert!(same_song("Love In A Bottle", "Hazbin Hotel, Keith David", "Love in a Bottle", "Hazbin Hotel"));
        assert!(!same_song("Never Gonna Give You Up", "Rick Astley", "NOKIA", "Drake"));
        assert!(same_song("レモン", "米津玄師", "レモン", "米津玄師"));
    }

    #[test]
    fn spicy_syllables() {
        let v: Value = serde_json::from_str(r#"{"Type":"Syllable","source":"spicy_lyrics","UploadAttribution":{"Uploader":{"id":"1","username":"up","url":"https://u"}},
          "Content":[{"Type":"Vocal","Lead":{"StartTime":1.0,"EndTime":3.0,"Syllables":[
            {"Text":"Hel","StartTime":1.0,"EndTime":1.2,"IsPartOfWord":true},{"Text":"lo","StartTime":1.2,"EndTime":1.5,"IsPartOfWord":false},
            {"Text":"world","StartTime":1.6,"EndTime":2.0,"IsPartOfWord":false}]},
            "Background":[{"StartTime":2.5,"EndTime":3.0,"Syllables":[{"Text":"(ooh)","StartTime":2.5,"EndTime":3.0}]}]}]}"#).unwrap();
        let l = parse_spicy(&v).unwrap();
        assert_eq!(l.synced, vec![(1.0, "Hello world".into()), (2.5, "(ooh)".into())]);
        assert_eq!(l.words[0].iter().map(|w| w.1.as_str()).collect::<String>(), "Hello world");
        assert_eq!(l.credits[0].0, "uploaded by up");
    }
}

#[cfg(test)]
mod live {
    use super::*;

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
    }

    #[test]
    #[ignore]
    fn live_genius() {
        let l = rt().block_on(genius("Rick Astley", "Never Gonna Give You Up")).expect("genius");
        assert!(l.plain.contains("Never gonna give you up"), "{}", &l.plain[..200.min(l.plain.len())]);
        println!("{}", &l.plain[..300.min(l.plain.len())]);
    }

    #[test]
    #[ignore]
    fn live_genius_wrong_song_rejected() {
        assert!(rt().block_on(genius("Nobody Real Artist Xyz", "Qwzx Nonexistent Song")).is_none());
    }

    #[test]
    #[ignore]
    fn live_musixmatch_decoy_rejected() {
        assert!(rt().block_on(musixmatch("00000000000000000000000000000000000000000000000000000000", "Rick Astley", "Never Gonna Give You Up", 213)).is_none());
    }
}
