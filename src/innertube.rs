
use crate::config::Auth;
use anyhow::{Context, Result};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::time::{SystemTime, UNIX_EPOCH};

const ORIGIN: &str = "https://music.youtube.com";

#[derive(Clone)]
enum Creds {
    Cookie(Auth),
    OAuth(std::sync::Arc<crate::oauth::Session>),
}

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    creds: Creds,
    brand_account_id: String,
}

const OAUTH_UA: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0";

fn today_ymd() -> String {
    let days = (SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() / 86400) as i64;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}{m:02}{d:02}")
}

impl Client {
    fn http() -> Result<reqwest::Client> {
        Ok(reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build()?)
    }

    pub fn new(auth: Auth) -> Result<Self> {
        let brand_account_id = auth.brand_account_id.clone();
        Ok(Self { http: Self::http()?, creds: Creds::Cookie(auth), brand_account_id })
    }

    pub fn with_oauth(session: std::sync::Arc<crate::oauth::Session>, brand_account_id: String) -> Result<Self> {
        Ok(Self { http: Self::http()?, creds: Creds::OAuth(session), brand_account_id })
    }

    pub fn is_google(&self) -> bool {
        matches!(self.creds, Creds::OAuth(_))
    }

    fn sapisidhash(auth: &Auth) -> Result<String> {
        let sapisid = auth.sapisid().context("cookie has no SAPISID")?;
        let ts = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let mut h = Sha1::new();
        h.update(format!("{ts} {sapisid} {ORIGIN}"));
        Ok(format!("SAPISIDHASH {ts}_{}", hex::encode(h.finalize())))
    }

    fn context(&self) -> Value {
        self.context_for("WEB_REMIX", &format!("1.{}.01.00", today_ymd()))
    }

    fn context_for(&self, name: &str, version: &str) -> Value {
        let mut user = json!({});
        if !self.brand_account_id.is_empty() {
            user["onBehalfOfUser"] = json!(self.brand_account_id);
        }
        json!({
            "client": {
                "clientName": name,
                "clientVersion": version,
                "hl": "en",
            },
            "user": user,
        })
    }

    pub async fn call(&self, endpoint: &str, body: Value) -> Result<Value> {
        let ctx = self.context();
        self.call_ctx(endpoint, body, ctx).await
    }

    pub async fn call_android(&self, endpoint: &str, body: Value) -> Result<Value> {
        let ctx = self.context_for("ANDROID_MUSIC", "7.21.50");
        self.call_ctx(endpoint, body, ctx).await
    }

    async fn call_ctx(&self, endpoint: &str, mut body: Value, ctx: Value) -> Result<Value> {
        body["context"] = ctx;
        let mut req = self
            .http
            .post(format!("{ORIGIN}/youtubei/v1/{endpoint}?prettyPrint=false"))
            .header("Origin", ORIGIN)
            .header("X-Origin", ORIGIN)
            .json(&body);
        req = match &self.creds {
            Creds::Cookie(a) => req
                .header("User-Agent", &a.user_agent)
                .header("Cookie", &a.cookie)
                .header("Authorization", Self::sapisidhash(a)?)
                .header("X-Goog-AuthUser", &a.auth_user),
            Creds::OAuth(s) => {
                let token = s.access_token(&self.http).await?;
                let ts = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
                req.header("User-Agent", OAUTH_UA)
                    .header("Authorization", format!("Bearer {token}"))
                    .header("X-Goog-Request-Time", ts.to_string())
            }
        };
        let resp = req.send().await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            let detail = serde_json::from_str::<Value>(&body).ok().and_then(|v| v["error"]["message"].as_str().map(str::to_string));
            match detail {
                Some(d) => anyhow::bail!("{endpoint}: HTTP {status}: {d}"),
                None => anyhow::bail!("{endpoint}: HTTP {status}"),
            }
        }
        Ok(resp.json().await?)
    }

    pub async fn browse(&self, browse_id: &str) -> Result<Value> {
        self.call("browse", json!({ "browseId": browse_id })).await
    }

    pub async fn browse_continuation(&self, token: &str) -> Result<Value> {
        self.call("browse", json!({ "continuation": token })).await
    }

    pub async fn search(&self, query: &str, params: Option<&str>) -> Result<Value> {
        let mut b = json!({ "query": query });
        if let Some(p) = params {
            b["params"] = json!(p);
        }
        self.call("search", b).await
    }

    pub async fn radio(&self, video_id: &str) -> Result<Value> {
        self.call(
            "next",
            json!({
                "enablePersistentPlaylistPanel": true,
                "isAudioOnly": true,
                "tunerSettingValue": "AUTOMIX_SETTING_NORMAL",
                "videoId": video_id,
                "playlistId": format!("RDAMVM{video_id}"),
            }),
        )
        .await
    }

    pub async fn rate(&self, video_id: &str, like: bool) -> Result<()> {
        let ep = if like { "like/like" } else { "like/removelike" };
        self.call(ep, json!({ "target": { "videoId": video_id } })).await?;
        Ok(())
    }

    pub async fn search_suggestions(&self, input: &str) -> Result<Value> {
        self.call("music/get_search_suggestions", json!({ "input": input })).await
    }

    pub async fn create_playlist(&self, title: &str, description: &str, privacy: &str, video_ids: &[String]) -> Result<String> {
        let mut b = json!({ "title": title, "description": description, "privacyStatus": privacy });
        if !video_ids.is_empty() {
            b["videoIds"] = json!(video_ids);
        }
        let v = self.call("playlist/create", b).await?;
        v.get("playlistId").and_then(|p| p.as_str()).map(String::from).context("YouTube Music did not return the new playlist")
    }

    pub async fn delete_playlist(&self, playlist_id: &str) -> Result<()> {
        self.call("playlist/delete", json!({ "playlistId": playlist_id })).await?;
        Ok(())
    }

    pub async fn edit_playlist(&self, playlist_id: &str, actions: Value) -> Result<()> {
        let v = self.call("browse/edit_playlist", json!({ "playlistId": playlist_id, "actions": actions })).await?;
        anyhow::ensure!(v.get("status").and_then(|s| s.as_str()) == Some("STATUS_SUCCEEDED"), "YouTube Music refused the change");
        Ok(())
    }

    pub async fn add_to_playlist(&self, playlist_id: &str, video_id: &str) -> Result<()> {
        let v = self
            .call(
                "browse/edit_playlist",
                json!({
                    "playlistId": playlist_id,
                    "actions": [{
                        "action": "ACTION_ADD_VIDEO",
                        "addedVideoId": video_id,
                        "dedupeOption": "DEDUPE_OPTION_SKIP",
                    }],
                }),
            )
            .await?;
        anyhow::ensure!(v.get("status").and_then(|s| s.as_str()) == Some("STATUS_SUCCEEDED"), "playlist edit refused");
        Ok(())
    }
}
