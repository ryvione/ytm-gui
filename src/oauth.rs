
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DEFAULT_CLIENT_ID: &str = "";
pub const DEFAULT_CLIENT_SECRET: &str = "";

const DEVICE_URL: &str = "https://oauth2.googleapis.com/device/code";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const SCOPE: &str = "https://www.googleapis.com/auth/youtube";

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn path() -> PathBuf {
    crate::config::config_dir().parent().map(|p| p.join("ytm-gui")).unwrap_or_else(|| PathBuf::from(".")).join("oauth.json")
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Tokens {
    pub client_id: String,
    pub client_secret: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: u64,
}

impl Tokens {
    pub fn save(&self) -> Result<()> {
        let p = path();
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = p.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(&tmp, &p)?;
        Ok(())
    }
}

pub struct Session {
    tokens: tokio::sync::Mutex<Tokens>,
}

impl Session {
    pub fn new(t: Tokens) -> Arc<Self> {
        Arc::new(Self { tokens: tokio::sync::Mutex::new(t) })
    }

    pub fn load() -> Option<Arc<Self>> {
        let t: Tokens = serde_json::from_str(&std::fs::read_to_string(path()).ok()?).ok()?;
        (!t.refresh_token.is_empty()).then(|| Self::new(t))
    }

    pub async fn access_token(&self, http: &reqwest::Client) -> Result<String> {
        let mut t = self.tokens.lock().await;
        if t.expires_at > now() + 60 {
            return Ok(t.access_token.clone());
        }
        let v: Value = http
            .post(TOKEN_URL)
            .form(&[
                ("client_id", t.client_id.as_str()),
                ("client_secret", t.client_secret.as_str()),
                ("grant_type", "refresh_token"),
                ("refresh_token", t.refresh_token.as_str()),
            ])
            .send()
            .await?
            .json()
            .await?;
        if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
            if e == "invalid_grant" {
                bail!("Google sign-in expired (signed out or revoked). Sign in again.");
            }
            bail!("Google token refresh failed: {e}");
        }
        t.access_token = v.get("access_token").and_then(|x| x.as_str()).context("no access_token in refresh reply")?.to_string();
        t.expires_at = now() + v.get("expires_in").and_then(|x| x.as_u64()).unwrap_or(3600);
        if let Some(r) = v.get("refresh_token").and_then(|x| x.as_str()) {
            t.refresh_token = r.to_string();
        }
        let _ = t.save();
        Ok(t.access_token.clone())
    }
}

pub fn sign_out() {
    let _ = std::fs::remove_file(path());
}

pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_url: String,
    pub interval: u64,
    pub expires_in: u64,
}

fn google_error(v: &Value) -> Option<String> {
    let e = v.get("error")?.as_str()?.to_string();
    let d = v.get("error_description").and_then(|d| d.as_str()).unwrap_or("");
    Some(if d.is_empty() { e } else { format!("{e}: {d}") })
}

pub async fn start(http: &reqwest::Client, client_id: &str) -> Result<DeviceCode> {
    let v: Value = http.post(DEVICE_URL).form(&[("client_id", client_id), ("scope", SCOPE)]).send().await?.json().await?;
    if let Some(e) = google_error(&v) {
        if e.starts_with("invalid_client") || e.starts_with("unauthorized_client") {
            bail!(
                "Google rejected the OAuth client ({e}). It must be a \"TVs and Limited Input devices\" client \
                 with the YouTube Data API v3 enabled."
            );
        }
        bail!("Google: {e}");
    }
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(String::from);
    Ok(DeviceCode {
        device_code: s("device_code").context("no device_code from Google")?,
        user_code: s("user_code").context("no user_code from Google")?,
        verification_url: s("verification_url").or_else(|| s("verification_uri")).unwrap_or_else(|| "https://www.google.com/device".into()),
        interval: v.get("interval").and_then(|x| x.as_u64()).unwrap_or(5).max(1),
        expires_in: v.get("expires_in").and_then(|x| x.as_u64()).unwrap_or(1800),
    })
}

pub async fn wait(http: &reqwest::Client, client_id: &str, client_secret: &str, dc: &DeviceCode, cancel: Arc<AtomicBool>) -> Result<Option<Tokens>> {
    let deadline = now() + dc.expires_in;
    let mut interval = dc.interval;
    loop {
        for _ in 0..interval * 4 {
            if cancel.load(Ordering::Relaxed) {
                return Ok(None);
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        if now() > deadline {
            bail!("The code expired before it was approved. Try again.");
        }
        let v: Value = http
            .post(TOKEN_URL)
            .form(&[
                ("client_id", client_id),
                ("client_secret", client_secret),
                ("device_code", dc.device_code.as_str()),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ])
            .send()
            .await?
            .json()
            .await?;
        match v.get("error").and_then(|e| e.as_str()) {
            None => {
                let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(String::from);
                return Ok(Some(Tokens {
                    client_id: client_id.into(),
                    client_secret: client_secret.into(),
                    access_token: s("access_token").context("no access_token from Google")?,
                    refresh_token: s("refresh_token").context("no refresh_token from Google")?,
                    expires_at: now() + v.get("expires_in").and_then(|x| x.as_u64()).unwrap_or(3600),
                }));
            }
            Some("authorization_pending") => {}
            Some("slow_down") => interval += 5,
            Some("access_denied") => bail!("Access was denied in the browser."),
            Some("expired_token") => bail!("The code expired before it was approved. Try again."),
            Some(_) => bail!("Google: {}", google_error(&v).unwrap_or_default()),
        }
    }
}
