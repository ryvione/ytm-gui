
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default, Clone)]
pub struct PState {
    pub paused: bool,
    pub pos: f64,
    pub pos_at: Option<std::time::Instant>,
    pub dur: f64,
    pub volume: f64,
    pub loading: bool,
    pub buffering: bool,
    pub finished: bool,
    pub failed: bool,
    resolving: bool,
    armed: bool,
    hold: Option<std::time::Instant>,
}

pub struct Player {
    sock: Arc<Mutex<PathBuf>>,
    child: Mutex<Child>,
    cookies: Option<PathBuf>,
    fading: Arc<AtomicBool>,
    serial: AtomicU32,
    pub state: Arc<Mutex<PState>>,
}

fn spawn_mpv(sock: &Path, volume: f64, cookies: &Option<PathBuf>) -> anyhow::Result<Child> {
    let _ = std::fs::remove_file(sock);
    let mut cmd = Command::new("mpv");
    cmd.env("LC_NUMERIC", "C")
        .args(["--idle=yes", "--no-video", "--no-terminal", "--force-window=no", "--audio-display=no"])
        .args(["--no-config", "--load-scripts=no", "--osc=no", "--no-input-default-bindings", "--cache=yes"])
        .args(["--demuxer-max-bytes=16MiB", "--demuxer-max-back-bytes=2MiB", "--cache-secs=60", "--demuxer-readahead-secs=60", "--audio-buffer=0.3"])
        .arg(format!("--log-file={}", crate::log::mpv_log_path().display()))
        .arg("--msg-level=all=warn,ytdl_hook=info")
        .arg("--ytdl-format=bestaudio/best")
        .arg(format!("--volume={volume}"))
        .arg(format!("--input-ipc-server={}", sock.display()));
    if let Some(c) = cookies.as_ref().filter(|c| c.exists()) {
        cmd.arg(format!("--ytdl-raw-options=cookies={}", c.display()));
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                Ok(())
            });
        }
    }
    let child = cmd.stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    for _ in 0..50 {
        if sock.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(child)
}

fn ipc(sock: &Path, args: Vec<Value>) -> Option<Value> {
    let mut s = UnixStream::connect(sock).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    writeln!(s, "{}", json!({ "command": args })).ok()?;
    let mut r = BufReader::new(s);
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let v: Value = serde_json::from_str(&line).ok()?;
        if let Some(e) = v.get("error") {
            return if e == "success" { Some(v.get("data").cloned().unwrap_or(Value::Null)) } else { None };
        }
    }
}

impl Player {
    pub fn start(volume: f64, cookies: Option<PathBuf>, ctx: egui::Context) -> anyhow::Result<Self> {
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| "/tmp".into());
        let sock = dir.join(format!("ytm-gui-mpv-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&sock);
        let child = spawn_mpv(&sock, volume, &cookies)?;
        let state = Arc::new(Mutex::new(PState { volume, ..Default::default() }));
        let sock = Arc::new(Mutex::new(sock));
        let fading = Arc::new(AtomicBool::new(false));
        let (st, sk_cell, fd) = (state.clone(), sock.clone(), fading.clone());
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(400));
            let sk = sk_cell.lock().unwrap().clone();
            let get = |p: &str| ipc(&sk, vec![json!("get_property"), json!(p)]);
            let idle = get("idle-active").and_then(|v| v.as_bool());
            let Some(idle) = idle else { continue };
            let mut s = st.lock().unwrap();
            if !idle {
                s.armed = true;
                s.loading = false;
            }
            let held_now = s.hold.is_some_and(|t| t > std::time::Instant::now());
            if idle && s.loading && !s.resolving && !held_now {
                s.loading = false;
                s.failed = true;
                logf!("mpv: load failed (went idle while loading)");
            }
            let held = s.hold.is_some_and(|t| t > std::time::Instant::now());
            if idle && held {
                s.armed = false;
            } else if idle && s.armed && !s.loading {
                s.armed = false;
                s.finished = true;
            }
            let before = (s.paused, s.pos as u64, s.buffering, s.loading, s.volume as u64);
            s.paused = get("pause").and_then(|v| v.as_bool()).unwrap_or(false);
            let core_idle = get("core-idle").and_then(|v| v.as_bool()).unwrap_or(false);
            s.buffering = core_idle && !s.paused && !idle;
            s.pos = get("time-pos").and_then(|v| v.as_f64()).unwrap_or(0.0);
            s.pos_at = Some(std::time::Instant::now());
            s.dur = get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
            if !fd.load(Ordering::Relaxed) {
                if let Some(v) = get("volume").and_then(|v| v.as_f64()) {
                    s.volume = v;
                }
            }
            let after = (s.paused, s.pos as u64, s.buffering, s.loading, s.volume as u64);
            let changed = before != after || s.finished;
            drop(s);
            if changed {
                ctx.request_repaint();
            }
        });
        Ok(Self { sock, child: Mutex::new(child), cookies, fading, serial: AtomicU32::new(0), state })
    }

    fn send(&self, args: Vec<Value>) {
        let sock = self.sock.lock().unwrap().clone();
        std::thread::spawn(move || {
            ipc(&sock, args);
        });
    }

    pub fn silence(&self) {
        {
            let mut s = self.state.lock().unwrap();
            s.loading = true;
            s.resolving = true;
            s.armed = false;
            s.finished = false;
            s.pos = 0.0;
            s.dur = 0.0;
            s.hold = Some(std::time::Instant::now() + Duration::from_millis(1500));
        }
        self.send(vec![json!("stop")]);
    }

    pub fn play(&self, source: &str, direct: bool, start: Option<f64>) {
        {
            let mut s = self.state.lock().unwrap();
            s.loading = true;
            s.resolving = false;
            s.failed = false;
            s.armed = false;
            s.finished = false;
            s.pos = 0.0;
            s.dur = 0.0;
            s.paused = false;
            s.hold = Some(std::time::Instant::now() + Duration::from_millis(800));
        }
        logf!("mpv: play {} (direct={direct}, start={start:?})", loggable(source));
        let mut opts: Vec<String> = vec![];
        if direct {
            opts.push("ytdl=no".into());
        }
        if let Some(t) = start.filter(|t| *t > 1.0) {
            opts.push(format!("start={t}"));
        }
        let mut args = vec![json!("loadfile"), json!(source), json!("replace")];
        if !opts.is_empty() {
            args.push(json!(-1));
            args.push(json!(opts.join(",")));
        }
        self.send(args);
        self.send(vec![json!("set_property"), json!("pause"), json!(false)]);
    }

    pub fn crossfade(&self, source: &str, direct: bool, secs: f64) {
        let n = self.serial.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| "/tmp".into());
        let new_sock = dir.join(format!("ytm-gui-mpv-{}-x{n}.sock", std::process::id()));
        let target = self.state.lock().unwrap().volume;
        let new_child = match spawn_mpv(&new_sock, 0.0, &self.cookies) {
            Ok(c) => c,
            Err(e) => {
                logf!("crossfade: cannot start second mpv: {e}");
                return;
            }
        };
        logf!("crossfade: {secs:.1}s into {}", loggable(source));
        self.fading.store(true, Ordering::Relaxed);
        {
            let mut s = self.state.lock().unwrap();
            s.loading = true;
            s.resolving = false;
            s.failed = false;
            s.armed = false;
            s.finished = false;
            s.pos = 0.0;
            s.dur = 0.0;
            s.paused = false;
            s.hold = Some(std::time::Instant::now() + Duration::from_millis(1500));
        }
        let mut args = vec![json!("loadfile"), json!(source), json!("replace")];
        if direct {
            args.push(json!(-1));
            args.push(json!("ytdl=no"));
        }
        let old_sock = std::mem::replace(&mut *self.sock.lock().unwrap(), new_sock.clone());
        let old_child = std::mem::replace(&mut *self.child.lock().unwrap(), new_child);
        let fading = self.fading.clone();
        let state = self.state.clone();
        std::thread::spawn(move || {
            let mut old_child = old_child;
            ipc(&new_sock, args);
            ipc(&new_sock, vec![json!("set_property"), json!("pause"), json!(false)]);
            for _ in 0..80 {
                if ipc(&new_sock, vec![json!("get_property"), json!("idle-active")]).and_then(|v| v.as_bool()) == Some(false)
                    && ipc(&new_sock, vec![json!("get_property"), json!("core-idle")]).and_then(|v| v.as_bool()) == Some(false)
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let steps = (secs * 20.0).max(1.0) as u32;
            for i in 1..=steps {
                let t = i as f64 / steps as f64;
                let up = target * (t * std::f64::consts::FRAC_PI_2).sin();
                let down = target * (t * std::f64::consts::FRAC_PI_2).cos();
                ipc(&new_sock, vec![json!("set_property"), json!("volume"), json!(up)]);
                ipc(&old_sock, vec![json!("set_property"), json!("volume"), json!(down)]);
                state.lock().unwrap().volume = up;
                std::thread::sleep(Duration::from_millis(50));
            }
            ipc(&new_sock, vec![json!("set_property"), json!("volume"), json!(target)]);
            state.lock().unwrap().volume = target;
            fading.store(false, Ordering::Relaxed);
            let _ = old_child.kill();
            let _ = old_child.wait();
            let _ = std::fs::remove_file(&old_sock);
        });
    }

    pub fn toggle(&self) {
        self.send(vec![json!("cycle"), json!("pause")]);
    }
    pub fn seek(&self, t: f64) {
        {
            let mut s = self.state.lock().unwrap();
            s.pos = t;
            s.pos_at = Some(std::time::Instant::now());
        }
        self.send(vec![json!("seek"), json!(t), json!("absolute")]);
    }
    pub fn set_volume(&self, v: f64) {
        self.state.lock().unwrap().volume = v;
        self.send(vec![json!("set_property"), json!("volume"), json!(v)]);
    }
    pub fn stop(&self) {
        self.send(vec![json!("stop")]);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.child.lock().unwrap().kill();
        let _ = std::fs::remove_file(&*self.sock.lock().unwrap());
    }
}

fn loggable(source: &str) -> &str {
    if source.starts_with("edl://") {
        "edl://(stitched)"
    } else if source.starts_with("http") {
        source.split('?').next().unwrap_or(source)
    } else {
        source
    }
}
