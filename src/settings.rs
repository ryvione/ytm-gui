
use crate::lyrics::Provider;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub lyrics_provider: Provider,
    pub lyrics_size: f32,
    pub cache_mb: u64,
    pub cache_plays: u32,
    pub accent: [u8; 3],
    pub ui_scale: f32,
    pub crossfade_secs: f32,
    pub discord_enabled: bool,
    pub discord_client_id: String,
    pub discord_buttons: bool,
    pub discord_artwork: bool,
    pub oauth_client_id: String,
    pub oauth_client_secret: String,
    pub notify_track_change: bool,
    pub skip_intros: bool,
    pub spotify_mode: bool,
    pub welcomed: bool,
    pub prefer_audio: bool,
    pub spicy_key: String,
    pub musixmatch_token: String,
    pub recent_searches: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { lyrics_provider: Provider::YtmThenLrclib, lyrics_size: 20.0, cache_mb: 1024, cache_plays: 3, accent: [255, 0, 0], ui_scale: 1.0, crossfade_secs: 4.0, discord_enabled: false, discord_client_id: String::new(), discord_buttons: true, discord_artwork: true, oauth_client_id: String::new(), oauth_client_secret: String::new(), notify_track_change: false, skip_intros: true, spotify_mode: false, welcomed: false, prefer_audio: true, spicy_key: String::new(), musixmatch_token: String::new(), recent_searches: Vec::new() }
    }
}

fn path() -> PathBuf {
    crate::config::config_dir().parent().map(|p| p.join("ytm-gui")).unwrap_or_else(|| PathBuf::from(".")).join("settings.json")
}

impl Settings {
    pub fn oauth_client(&self) -> Option<(String, String)> {
        let (id, secret) = if self.oauth_client_id.trim().is_empty() {
            (crate::oauth::DEFAULT_CLIENT_ID.to_string(), crate::oauth::DEFAULT_CLIENT_SECRET.to_string())
        } else {
            (self.oauth_client_id.trim().to_string(), self.oauth_client_secret.trim().to_string())
        };
        (!id.is_empty()).then_some((id, secret))
    }

    pub fn load() -> Self {
        std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn accent_rgb(&self) -> [u8; 3] {
        if self.spotify_mode { [30, 215, 96] } else { self.accent }
    }

    pub fn save(&self) {
        let p = path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(&p, s);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
            }
        }
    }
}
