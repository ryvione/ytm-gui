
use crate::config::config_dir;
use crate::model::*;
use serde_json::{Value, json};
use std::path::PathBuf;

const SCHEMA: i64 = 1;

pub fn path() -> PathBuf {
    config_dir().join("session.json")
}

#[derive(Default)]
pub struct Session {
    pub volume: Option<f64>,
    pub repeat: String,
    pub shuffle: bool,
    pub queue: Vec<Item>,
    pub index: usize,
    pub resume: Option<(String, f64)>,
}

fn dur_text(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn from_cli(t: &Value) -> Option<Item> {
    let id = t.get("video_id")?.as_str()?.to_string();
    let artist = t.get("artist").and_then(|a| a.as_str()).unwrap_or("").to_string();
    let album = t.get("album").and_then(|a| a.as_str()).unwrap_or("");
    Some(Item {
        kind: Kind::Song,
        title: t.get("title")?.as_str()?.to_string(),
        subtitle: if album.is_empty() { artist.clone() } else { format!("{artist} \u{2022} {album}") },
        thumb: t.get("thumbnail_url").and_then(|u| u.as_str()).map(String::from),
        video_id: Some(id),
        browse_id: None,
        playlist_id: None,
        duration: t.get("duration").and_then(|d| d.as_u64()).map(dur_text).unwrap_or_default(),
        artist,
        liked: t.get("likeStatus").and_then(|l| l.as_str()) == Some("LIKE"),
        set_video_id: None,
        raw: Some(t.clone()),
        sp_uri: None,
        album: String::new(),
        added: String::new(),
    })
}

fn to_cli(i: &Item) -> Value {
    let mut v = i.raw.clone().unwrap_or_else(|| {
        json!({
            "video_id": i.video_id,
            "title": i.title,
            "artist": i.artist,
            "artists": [{ "name": i.artist, "id": null }],
            "album": "",
            "album_id": null,
            "duration": i.dur_secs(),
            "thumbnail_url": i.thumb,
            "is_video": false,
        })
    });
    v["likeStatus"] = json!(if i.liked { "LIKE" } else { "INDIFFERENT" });
    v
}

fn read_raw() -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path()).ok()?).ok()
}

pub fn load() -> Session {
    let mut s = load_cli();
    if let Some((queue, index)) = load_gui_queue() {
        let cur = queue.get(index).and_then(|i| i.video_id.clone());
        s.resume = s.resume.filter(|(id, _)| Some(id) == cur.as_ref());
        s.queue = queue;
        s.index = index;
    }
    s
}

fn gui_queue_path() -> PathBuf {
    crate::oauth::path().with_file_name("queue.json")
}

fn modified(p: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

fn load_gui_queue() -> Option<(Vec<Item>, usize)> {
    let p = gui_queue_path();
    if modified(&path()).zip(modified(&p)).is_some_and(|(cli, ours)| cli > ours + std::time::Duration::from_secs(5)) {
        return None;
    }
    let v: Value = serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()?;
    let s = |t: &Value, k: &str| t.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let o = |t: &Value, k: &str| t.get(k).and_then(|x| x.as_str()).map(String::from);
    let items: Vec<Item> = v
        .get("items")?
        .as_array()?
        .iter()
        .map(|t| Item {
            kind: Kind::Song,
            title: s(t, "title"),
            subtitle: s(t, "subtitle"),
            thumb: o(t, "thumb"),
            video_id: o(t, "video_id"),
            browse_id: None,
            playlist_id: None,
            duration: s(t, "duration"),
            artist: s(t, "artist"),
            liked: t.get("liked").and_then(|x| x.as_bool()).unwrap_or(false),
            set_video_id: None,
            raw: None,
            sp_uri: o(t, "sp_uri"),
            album: s(t, "album"),
            added: String::new(),
        })
        .filter(|i| i.video_id.is_some() || i.sp_uri.is_some())
        .collect();
    let index = v.get("index").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
    (!items.is_empty()).then(|| (items.clone(), index.min(items.len() - 1)))
}

fn save_gui_queue(queue: &[Item], index: usize) {
    let p = gui_queue_path();
    if !queue.iter().any(|i| i.sp_uri.is_some()) {
        let _ = std::fs::remove_file(p);
        return;
    }
    let items: Vec<Value> = queue
        .iter()
        .map(|i| json!({ "title": i.title, "subtitle": i.subtitle, "thumb": i.thumb, "video_id": i.video_id, "duration": i.duration, "artist": i.artist, "liked": i.liked, "sp_uri": i.sp_uri, "album": i.album }))
        .collect();
    if let Ok(text) = serde_json::to_string(&json!({ "index": index, "items": items })) {
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, p);
        }
    }
}

fn load_cli() -> Session {
    let mut s = Session { repeat: "off".into(), ..Default::default() };
    let Some(v) = read_raw() else { return s };
    if v.get("schema_version").and_then(|x| x.as_i64()) != Some(SCHEMA) {
        return s;
    }
    s.volume = v.get("volume").and_then(|x| x.as_f64());
    s.repeat = v.get("repeat").and_then(|x| x.as_str()).unwrap_or("off").to_string();
    s.shuffle = v.get("shuffle").and_then(|x| x.as_bool()).unwrap_or(false);
    s.queue = v.get("queue_tracks").and_then(|q| q.as_array()).map(|a| a.iter().filter_map(from_cli).collect()).unwrap_or_default();
    s.index = v.get("queue_index").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
    s.resume = v.get("resume").and_then(|r| {
        Some((r.get("video_id")?.as_str()?.to_string(), r.get("position").and_then(|p| p.as_f64()).unwrap_or(0.0)))
    });
    s
}

pub struct Snapshot<'a> {
    pub volume: f64,
    pub repeat: &'a str,
    pub shuffle: bool,
    pub queue: &'a [Item],
    pub index: usize,
    pub position: f64,
}

pub fn save(snap: &Snapshot) {
    save_gui_queue(snap.queue, snap.index);
    let mut v = match read_raw() {
        Some(v) if v.is_object() && v.get("schema_version").and_then(|x| x.as_i64()) == Some(SCHEMA) => v,
        Some(_) => return,
        None if path().exists() => return,
        None => json!({ "schema_version": SCHEMA }),
    };
    v["volume"] = json!(snap.volume.round() as i64);
    v["repeat"] = json!(snap.repeat);
    v["shuffle"] = json!(snap.shuffle);
    let kept = |i: &&Item| i.video_id.is_some();
    v["queue_tracks"] = Value::Array(snap.queue.iter().filter(kept).map(to_cli).collect());
    v["queue_index"] = json!(snap.queue.iter().take(snap.index).filter(kept).count());
    if let Some(cur) = snap.queue.get(snap.index).and_then(|i| i.video_id.clone()) {
        let pl = v.pointer("/resume/playlist_id").cloned().unwrap_or(Value::Null);
        v["resume"] = json!({ "video_id": cur, "position": snap.position, "playlist_id": pl });
    }
    let Ok(text) = serde_json::to_string_pretty(&v) else { return };
    let tmp = path().with_extension("json.gui-tmp");
    if let Some(d) = tmp.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if std::fs::write(&tmp, text).is_ok() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        let _ = std::fs::rename(&tmp, path());
    }
}
