
use std::io::Write;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

fn path() -> &'static std::path::PathBuf {
    static P: OnceLock<std::path::PathBuf> = OnceLock::new();
    P.get_or_init(|| {
        let base = std::env::var_os("XDG_CACHE_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| dirs::home_dir().map(|h| h.join(".cache")))
            .unwrap_or_else(|| ".".into())
            .join("ytm-gui");
        let _ = std::fs::create_dir_all(&base);
        let p = base.join("ytm-gui.log");
        if std::fs::metadata(&p).map(|m| m.len() > 1_000_000).unwrap_or(false) {
            let _ = std::fs::remove_file(&p);
        }
        p
    })
}

pub fn mpv_log_path() -> std::path::PathBuf {
    path().with_file_name("mpv.log")
}

pub fn write(msg: &str) {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let s = d.as_secs() % 86400;
    let line = format!("[{:02}:{:02}:{:02}.{:03}] {msg}\n", s / 3600, s / 60 % 60, s % 60, d.subsec_millis());
    eprint!("{line}");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path()) {
        let _ = f.write_all(line.as_bytes());
    }
}

#[macro_export]
macro_rules! logf {
    ($($a:tt)*) => { $crate::log::write(&format!($($a)*)) };
}
