
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

pub const DEFAULT_CLIENT_ID: &str = "1517429270115258490";

#[derive(Clone, PartialEq)]
pub struct Activity {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art: Option<String>,
    pub video_id: Option<String>,
    pub start: i64,
    pub end: Option<i64>,
    pub buttons: bool,
}

pub enum Cmd {
    Set(Activity),
    Clear,
    Configure(String),
    Shutdown,
}

pub struct Discord {
    tx: Sender<Cmd>,
}

impl Discord {
    pub fn start() -> Self {
        let (tx, rx) = channel();
        std::thread::spawn(move || worker(rx));
        Self { tx }
    }
    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
}

impl Drop for Discord {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Shutdown);
    }
}

fn socket_dirs() -> Vec<PathBuf> {
    let mut v = vec![];
    if let Some(r) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) {
        v.push(r.clone());
        v.push(r.join("app/com.discordapp.Discord"));
        v.push(r.join("app/com.discordapp.DiscordCanary"));
        v.push(r.join("snap.discord"));
        v.push(r.join("snap.discord-canary"));
    }
    v.push(PathBuf::from("/tmp"));
    v
}

fn frame(op: u32, v: &Value) -> Vec<u8> {
    let body = v.to_string().into_bytes();
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

fn read_frame(s: &mut UnixStream) -> Option<(u32, Value)> {
    let mut h = [0u8; 8];
    s.read_exact(&mut h).ok()?;
    let op = u32::from_le_bytes(h[0..4].try_into().ok()?);
    let len = u32::from_le_bytes(h[4..8].try_into().ok()?) as usize;
    if len > 1 << 20 {
        return None;
    }
    let mut b = vec![0u8; len];
    s.read_exact(&mut b).ok()?;
    Some((op, serde_json::from_slice(&b).unwrap_or(Value::Null)))
}

fn connect(client_id: &str) -> Option<UnixStream> {
    for dir in socket_dirs() {
        for n in 0..10 {
            let Ok(mut s) = UnixStream::connect(dir.join(format!("discord-ipc-{n}"))) else { continue };
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
            if s.write_all(&frame(0, &json!({ "v": 1, "client_id": client_id }))).is_err() {
                continue;
            }
            match read_frame(&mut s) {
                Some((1, v)) if v.get("evt").and_then(|e| e.as_str()) == Some("READY") => {
                    logf!("discord: connected (ipc {n})");
                    return Some(s);
                }
                other => logf!("discord: handshake refused: {:?}", other.map(|o| o.1)),
            }
        }
    }
    None
}

fn set_activity(s: &mut UnixStream, activity: Option<&Activity>) -> bool {
    let act = activity.map(|a| {
        let trunc = |t: &str| t.chars().take(128).collect::<String>();
        let mut ts = json!({ "start": a.start });
        if let Some(e) = a.end {
            ts["end"] = json!(e);
        }
        let mut v = json!({
            "type": 2,
            "details": trunc(if a.title.is_empty() { "Unknown Track" } else { &a.title }),
            "state": trunc(if a.artist.is_empty() { "Unknown Artist" } else { &a.artist }),
            "timestamps": ts,
            "assets": {
                "large_image": a.art.clone().unwrap_or_else(|| "ytm_icon".into()),
                "large_text": trunc(if a.album.is_empty() { "YouTube Music" } else { &a.album }),
            },
        });
        if a.buttons {
            if let Some(id) = &a.video_id {
                v["buttons"] = json!([{ "label": "Listen on YouTube Music", "url": format!("https://music.youtube.com/watch?v={id}") }]);
            }
        }
        v
    });
    let payload = json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": std::process::id(), "activity": act },
        "nonce": format!("{:x}", Instant::now().elapsed().as_nanos() ^ rand_bits()),
    });
    if s.write_all(&frame(1, &payload)).is_err() {
        return false;
    }
    match read_frame(s) {
        Some((_, v)) => {
            if v.get("evt").and_then(|e| e.as_str()) == Some("ERROR") {
                logf!("discord: SET_ACTIVITY error: {}", v);
            }
            true
        }
        None => false,
    }
}

fn rand_bits() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
}

fn worker(rx: Receiver<Cmd>) {
    let mut client_id = DEFAULT_CLIENT_ID.to_string();
    let mut conn: Option<UnixStream> = None;
    let mut want: Option<Activity> = None;
    let mut sent: Option<Option<Activity>> = None;
    let mut next_try = Instant::now();
    let mut last_send = Instant::now() - Duration::from_secs(10);
    loop {
        match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(Cmd::Set(a)) => want = Some(a),
            Ok(Cmd::Clear) => want = None,
            Ok(Cmd::Configure(id)) => {
                client_id = if id.trim().is_empty() { DEFAULT_CLIENT_ID.into() } else { id.trim().into() };
                conn = None;
                sent = None;
                next_try = Instant::now();
            }
            Ok(Cmd::Shutdown) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                if let Some(s) = conn.as_mut() {
                    set_activity(s, None);
                }
                return;
            }
            Err(_) => {}
        }
        while let Ok(c) = rx.try_recv() {
            match c {
                Cmd::Set(a) => want = Some(a),
                Cmd::Clear => want = None,
                Cmd::Configure(_) => {}
                Cmd::Shutdown => return,
            }
        }
        if sent.as_ref() == Some(&want) {
            continue;
        }
        if want.is_none() && conn.is_none() {
            sent = Some(None);
            continue;
        }
        if conn.is_none() {
            if Instant::now() < next_try {
                continue;
            }
            conn = connect(&client_id);
            if conn.is_none() {
                next_try = Instant::now() + Duration::from_secs(15);
                continue;
            }
        }
        if last_send.elapsed() < Duration::from_secs(4) {
            continue;
        }
        if let Some(s) = conn.as_mut() {
            if set_activity(s, want.as_ref()) {
                last_send = Instant::now();
                sent = Some(want.clone());
            } else {
                logf!("discord: connection lost");
                conn = None;
                next_try = Instant::now() + Duration::from_secs(5);
            }
        }
    }
}
