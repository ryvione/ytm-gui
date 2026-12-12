
use std::collections::HashMap;
use std::io::{BufRead, Read};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::oneshot;

type Done = Arc<dyn Fn(String, Option<String>) + Send + Sync>;

struct Inner {
    urls: Mutex<HashMap<String, (String, u64)>>,
    inflight: Mutex<HashMap<String, bool>>,
    cookies: Option<PathBuf>,
    on_done: Done,
    helper: tokio::sync::Mutex<Option<Helper>>,
    helper_off: AtomicBool,
}

type Pending = Arc<Mutex<HashMap<String, Vec<oneshot::Sender<Option<String>>>>>>;

struct Helper {
    stdin: tokio::process::ChildStdin,
    pending: Pending,
    alive: Arc<AtomicBool>,
    _child: tokio::process::Child,
}

#[derive(Clone)]
pub struct Resolver {
    inner: Arc<Inner>,
    rt: tokio::runtime::Handle,
    sem: Arc<tokio::sync::Semaphore>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn expiry(url: &str) -> u64 {
    url.split(['?', '&'])
        .find_map(|kv| kv.strip_prefix("expire=")?.parse::<u64>().ok())
        .unwrap_or_else(|| now() + 3600)
}

async fn run(id: &str, cookies: &Option<PathBuf>) -> Option<String> {
    let t0 = std::time::Instant::now();
    let mut cmd = Command::new("yt-dlp");
    cmd.args(["-g", "-f", "bestaudio/best", "--no-playlist", "--no-warnings"]);
    if let Some(c) = cookies.as_ref().filter(|c| c.exists()) {
        cmd.arg("--cookies").arg(c);
    }
    cmd.arg(format!("https://music.youtube.com/watch?v={id}")).kill_on_drop(true);
    let out = match tokio::time::timeout(Duration::from_secs(45), cmd.output()).await {
        Ok(Ok(o)) => o,
        Ok(Err(e)) => {
            logf!("resolve {id}: cannot run yt-dlp: {e}");
            return None;
        }
        Err(_) => {
            logf!("resolve {id} timed out after 45s");
            return None;
        }
    };
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        logf!("resolve {id} yt-dlp failed in {:.1}s: {}", t0.elapsed().as_secs_f32(), err.lines().last().unwrap_or("").chars().take(300).collect::<String>());
        return None;
    }
    let url = String::from_utf8_lossy(&out.stdout).lines().map(str::trim).find(|l| l.starts_with("http")).map(String::from);
    logf!("resolve {id} {} in {:.1}s", if url.is_some() { "ok" } else { "no url in output" }, t0.elapsed().as_secs_f32());
    url
}

fn yt_dlp_python() -> Option<(String, Vec<String>)> {
    let path = std::env::var_os("PATH")?;
    let exe = std::env::split_paths(&path).map(|d| d.join("yt-dlp")).find(|p| p.is_file())?;
    let mut first = String::new();
    std::io::BufReader::new(std::fs::File::open(exe).ok()?.take(256)).read_line(&mut first).ok()?;
    let mut parts = first.strip_prefix("#!")?.split_whitespace().map(String::from);
    Some((parts.next()?, parts.collect()))
}

async fn spawn_helper() -> Option<Helper> {
    let Some((python, args)) = yt_dlp_python() else {
        logf!("resolver: yt-dlp is not a Python script, using the CLI per song");
        return None;
    };
    let mut child = Command::new(&python)
        .args(args)
        .arg("-c")
        .arg(include_str!("resolve_helper.py"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| logf!("resolver: cannot start {python}: {e}"))
        .ok()?;
    let stdin = child.stdin.take()?;
    let mut lines = tokio::io::BufReader::new(child.stdout.take()?).lines();
    match tokio::time::timeout(Duration::from_secs(20), lines.next_line()).await {
        Ok(Ok(Some(l))) if l.contains("\"ready\"") => {}
        _ => {
            logf!("resolver: helper did not start ({python} cannot import yt_dlp?), using the CLI per song");
            return None;
        }
    }
    logf!("resolver: helper started ({python})");
    let pending: Pending = Default::default();
    let alive = Arc::new(AtomicBool::new(true));
    let (p, a) = (pending.clone(), alive.clone());
    tokio::spawn(async move {
        while let Ok(Some(line)) = lines.next_line().await {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
            let Some(id) = v["id"].as_str() else { continue };
            let url = v["url"].as_str().map(String::from);
            if url.is_none() {
                logf!("resolve {id} yt-dlp failed: {}", v["error"].as_str().unwrap_or(""));
            }
            for tx in p.lock().unwrap().remove(id).unwrap_or_default() {
                let _ = tx.send(url.clone());
            }
        }
        logf!("resolver: helper exited");
        a.store(false, Ordering::Relaxed);
        p.lock().unwrap().clear();
    });
    Some(Helper { stdin, pending, alive, _child: child })
}

async fn via_helper(inner: &Inner, id: &str) -> Result<Option<String>, ()> {
    if inner.helper_off.load(Ordering::Relaxed) {
        return Err(());
    }
    let rx = {
        let mut slot = inner.helper.lock().await;
        if !slot.as_ref().is_some_and(|h| h.alive.load(Ordering::Relaxed)) {
            *slot = spawn_helper().await;
            if slot.is_none() {
                inner.helper_off.store(true, Ordering::Relaxed);
                return Err(());
            }
        }
        let h = slot.as_mut().unwrap();
        let (tx, rx) = oneshot::channel();
        h.pending.lock().unwrap().entry(id.to_string()).or_default().push(tx);
        let cookies = inner.cookies.as_ref().filter(|c| c.exists()).map(|c| c.to_string_lossy().into_owned());
        let req = serde_json::json!({ "id": id, "cookies": cookies }).to_string() + "\n";
        if h.stdin.write_all(req.as_bytes()).await.is_err() || h.stdin.flush().await.is_err() {
            h.alive.store(false, Ordering::Relaxed);
            h.pending.lock().unwrap().remove(id);
            return Err(());
        }
        rx
    };
    match tokio::time::timeout(Duration::from_secs(45), rx).await {
        Ok(Ok(url)) => Ok(url),
        Ok(Err(_)) => Err(()),
        Err(_) => {
            logf!("resolve {id} timed out after 45s");
            Ok(None)
        }
    }
}

async fn lookup(inner: &Inner, id: &str) -> Option<String> {
    let t0 = std::time::Instant::now();
    match via_helper(inner, id).await {
        Ok(url) => {
            logf!("resolve {id} {} in {:.1}s", if url.is_some() { "ok" } else { "failed" }, t0.elapsed().as_secs_f32());
            url
        }
        Err(()) => run(id, &inner.cookies).await,
    }
}

impl Resolver {
    pub fn new(rt: tokio::runtime::Handle, cookies: Option<PathBuf>, on_done: Done) -> Self {
        let inner = Inner {
            urls: Default::default(),
            inflight: Default::default(),
            cookies,
            on_done,
            helper: Default::default(),
            helper_off: AtomicBool::new(false),
        };
        Self { inner: Arc::new(inner), rt, sem: Arc::new(tokio::sync::Semaphore::new(3)) }
    }

    pub fn cached(&self, id: &str) -> Option<String> {
        let m = self.inner.urls.lock().unwrap();
        m.get(id).filter(|(_, exp)| *exp > now() + 300).map(|(u, _)| u.clone())
    }

    pub fn resolve(&self, id: &str, urgent: bool) {
        if self.cached(id).is_some() {
            return;
        }
        {
            let mut inflight = self.inner.inflight.lock().unwrap();
            match inflight.get(id) {
                Some(true) => return,
                Some(false) if !urgent => return,
                _ => {
                    inflight.insert(id.to_string(), urgent);
                }
            }
        }
        logf!("resolve {id}: start (urgent={urgent})");
        let (inner, sem, id) = (self.inner.clone(), self.sem.clone(), id.to_string());
        self.rt.spawn(async move {
            let _permit = if urgent {
                None
            } else {
                let permit = sem.acquire_owned().await.ok();
                let mut inflight = inner.inflight.lock().unwrap();
                match inflight.get_mut(&id) {
                    Some(running) if !*running => *running = true,
                    _ => return,
                }
                permit
            };
            let url = lookup(&inner, &id).await;
            if let Some(u) = &url {
                let exp = expiry(u);
                inner.urls.lock().unwrap().insert(id.clone(), (u.clone(), exp));
            }
            inner.inflight.lock().unwrap().remove(&id);
            (inner.on_done)(id, url);
        });
    }
}
