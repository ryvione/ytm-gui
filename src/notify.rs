
use std::path::PathBuf;

fn art_path() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(|| PathBuf::from("/tmp")).join("ytm-gui").join("notify-art.jpg")
}

pub fn track(rt: &tokio::runtime::Handle, title: String, artist: String, art: Option<String>) {
    rt.spawn(async move {
        let mut icon = "ytm-gui".to_string();
        if let Some(u) = art {
            let url = crate::model::sized(&u, 128);
            if let Ok(r) = reqwest::get(&url).await {
                if let Ok(b) = r.bytes().await {
                    let p = art_path();
                    if let Some(d) = p.parent() {
                        let _ = std::fs::create_dir_all(d);
                    }
                    if std::fs::write(&p, &b).is_ok() {
                        icon = p.to_string_lossy().into_owned();
                    }
                }
            }
        }
        let _ = tokio::process::Command::new("notify-send")
            .args(["-a", "YouTube Music", "-u", "low", "-t", "4000"])
            .args(["-h", "string:x-canonical-private-synchronous:ytm-gui", "-h", "string:desktop-entry:ytm-gui"])
            .arg("-i")
            .arg(icon)
            .arg(title)
            .arg(artist)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .await;
    });
}
