
use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::PathBuf;

pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".config")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ytm-player")
}

pub fn brand_account_id() -> String {
    std::fs::read_to_string(config_dir().join("config.toml"))
        .ok()
        .and_then(|s| toml::from_str::<ConfigToml>(&s).ok())
        .map(|c| c.general.brand_account_id)
        .unwrap_or_default()
}

#[derive(Clone)]
pub struct Auth {
    pub cookie: String,
    pub user_agent: String,
    pub auth_user: String,
    pub brand_account_id: String,
}

#[derive(Deserialize, Default)]
struct AuthFile {
    #[serde(default)]
    cookie: String,
    #[serde(rename = "user-agent", default)]
    user_agent: String,
    #[serde(rename = "x-goog-authuser", default)]
    auth_user: String,
}

#[derive(Deserialize, Default)]
struct ConfigToml {
    #[serde(default)]
    general: General,
}

#[derive(Deserialize, Default)]
struct General {
    #[serde(default)]
    brand_account_id: String,
}

impl Auth {
    pub fn load() -> Result<Self> {
        let dir = config_dir();
        let raw = std::fs::read_to_string(dir.join("auth.json"))
            .context("no auth.json found - run `ytm setup` in the CLI first")?;
        let f: AuthFile = serde_json::from_str(&raw).context("auth.json is not valid")?;
        anyhow::ensure!(!f.cookie.is_empty(), "auth.json has no cookie");
        let brand = brand_account_id();
        Ok(Auth {
            cookie: f.cookie,
            user_agent: if f.user_agent.is_empty() {
                "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0".into()
            } else {
                f.user_agent
            },
            auth_user: if f.auth_user.is_empty() { "0".into() } else { f.auth_user },
            brand_account_id: brand,
        })
    }

    pub fn sapisid(&self) -> Option<String> {
        for name in ["SAPISID", "__Secure-3PAPISID"] {
            for part in self.cookie.split(';') {
                if let Some((k, v)) = part.trim().split_once('=') {
                    if k == name {
                        return Some(v.to_string());
                    }
                }
            }
        }
        None
    }

    pub fn cookies_path() -> PathBuf {
        config_dir().join("stream_cookies.txt")
    }
}
