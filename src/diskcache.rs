
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use tokio::process::Command;

pub struct DiskCache {
    dir: PathBuf,
    plays_file: PathBuf,
    plays: Mutex<HashMap<String, u32>>,
    busy: Mutex<HashSet<String>>,
    cookies: Option<PathBuf>,
    cap_bytes: std::sync::atomic::AtomicU64,
    threshold: std::sync::atomic::AtomicU32,
    rt: tokio::runtime::Handle,
}

fn env_num(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

impl DiskCache {
    pub fn new(rt: tokio::runtime::Handle, cookies: Option<PathBuf>) -> Self {
        let base = std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| dirs::home_dir().map(|h| h.join(".cache")))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("ytm-gui");
        let dir = base.join("audio");
        let _ = std::fs::create_dir_all(&dir);
        let plays_file = base.join("plays.json");
        let plays = std::fs::read_to_string(&plays_file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Self {
            dir,
            plays_file,
            plays: Mutex::new(plays),
            busy: Default::default(),
            cookies,
            cap_bytes: std::sync::atomic::AtomicU64::new(env_num("YTM_GUI_CACHE_MB", 1024) * 1024 * 1024),
            threshold: std::sync::atomic::AtomicU32::new(env_num("YTM_GUI_CACHE_PLAYS", 3) as u32),
            rt,
        }
    }

    pub fn path(&self, id: &str) -> Option<PathBuf> {
        std::fs::read_dir(&self.dir).ok()?.flatten().map(|e| e.path()).find(|p| {
            p.file_stem().and_then(|s| s.to_str()) == Some(id)
                && !matches!(p.extension().and_then(|e| e.to_str()), Some("part" | "ytdl" | "tmp"))
        })
    }

    pub fn configure(&self, mb: u64, plays: u32) {
        self.cap_bytes.store(mb * 1024 * 1024, std::sync::atomic::Ordering::Relaxed);
        self.threshold.store(plays.max(1), std::sync::atomic::Ordering::Relaxed);
    }

    pub fn used_bytes(&self) -> u64 {
        std::fs::read_dir(&self.dir).map(|d| d.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()).unwrap_or(0)
    }

    pub fn clear(&self) {
        if let Ok(d) = std::fs::read_dir(&self.dir) {
            for e in d.flatten() {
                let _ = std::fs::remove_file(e.path());
            }
        }
        self.plays.lock().unwrap().clear();
        let _ = std::fs::write(&self.plays_file, "{}");
    }

    pub fn touch(&self, p: &PathBuf) {
        if let Ok(f) = std::fs::OpenOptions::new().append(true).open(p) {
            let _ = f.set_modified(std::time::SystemTime::now());
        }
    }

    pub fn record_play(&self, id: &str) {
        let count = {
            let mut m = self.plays.lock().unwrap();
            let c = m.entry(id.to_string()).or_insert(0);
            *c += 1;
            let c = *c;
            if let Ok(s) = serde_json::to_string(&*m) {
                let _ = std::fs::write(&self.plays_file, s);
            }
            c
        };
        if count < self.threshold.load(std::sync::atomic::Ordering::Relaxed) || self.path(id).is_some() || !self.busy.lock().unwrap().insert(id.to_string()) {
            return;
        }
        let (dir, cookies, id) = (self.dir.clone(), self.cookies.clone(), id.to_string());
        let cap = self.cap_bytes.load(std::sync::atomic::Ordering::Relaxed);
        self.rt.spawn(async move {
            let mut ok = false;
            for fast in [true, false] {
                let mut cmd = Command::new("nice");
                cmd.args(["-n", "10", "yt-dlp", "-f", "bestaudio/best", "--no-playlist", "--no-warnings", "-o"])
                    .arg(dir.join(format!("{id}.%(ext)s")));
                if let Some(c) = cookies.as_ref().filter(|c| c.exists()) {
                    cmd.arg("--cookies").arg(c);
                }
                if fast {
                    cmd.args(["--extractor-args", "youtube:player_skip=webpage,configs"]);
                }
                cmd.arg(format!("https://music.youtube.com/watch?v={id}")).kill_on_drop(true);
                if let Ok(Ok(o)) = tokio::time::timeout(std::time::Duration::from_secs(300), cmd.output()).await {
                    if o.status.success() {
                        ok = true;
                        break;
                    }
                }
            }
            let _ = ok;
            evict(&dir, cap);
        });
    }
}

fn evict(dir: &PathBuf, cap: u64) {
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort_by_key(|f| f.0);
    for (_, len, path) in files {
        if total <= cap {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}
