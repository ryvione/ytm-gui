
use crate::config::{Auth, config_dir};
use crate::innertube::Client;
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

pub const SIGNED_OUT: &str = "signed out";

const DEFAULT_UA: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pasted {
    pub cookie: String,
    pub user_agent: Option<String>,
    pub auth_user: Option<String>,
}

pub fn parse(text: &str) -> Result<Pasted> {
    let mut p = Pasted::default();
    let text = text.trim();
    if text.is_empty() {
        bail!("Paste the request headers first.");
    }

    let mut set = |name: &str, value: &str| {
        let value = value.trim().trim_end_matches('\\').trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "cookie" => p.cookie = value.to_string(),
            "user-agent" => p.user_agent = Some(value.to_string()),
            "x-goog-authuser" => p.auth_user = Some(value.to_string()),
            _ => {}
        }
    };

    if text.starts_with("curl ") {
        let mut rest = text;
        while let Some(i) = rest.find(['\'', '"']) {
            let quote = rest.as_bytes()[i] as char;
            let before = rest[..i].trim_end();
            let after = &rest[i + 1..];
            let Some(end) = after.find(quote) else { break };
            let arg = &after[..end];
            if before.ends_with("-b") || before.ends_with("--cookie") {
                set("cookie", arg);
            } else if before.ends_with("-H") || before.ends_with("--header") {
                if let Some((k, v)) = arg.split_once(':') {
                    set(k, v);
                }
            }
            rest = &after[end + 1..];
        }
    } else if text.lines().count() == 1 && !text.to_ascii_lowercase().starts_with("cookie:") && text.contains('=') {
        set("cookie", text);
    } else {
        let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let mut i = 0;
        while i < lines.len() {
            let line = lines[i].trim_start_matches(':');
            match line.split_once(':') {
                Some((k, v)) if !v.trim().is_empty() => set(k, v),
                Some((k, _)) if i + 1 < lines.len() => {
                    set(k, lines[i + 1]);
                    i += 1;
                }
                _ => {}
            }
            i += 1;
        }
    }

    if p.cookie.is_empty() {
        bail!("No cookie found. Make sure you copied the request headers of a music.youtube.com request (they include a \"Cookie\" line).");
    }
    if !p.cookie.split(';').any(|c| matches!(c.trim().split_once('='), Some(("SAPISID" | "__Secure-3PAPISID", _)))) {
        bail!("That cookie has no SAPISID, so it isn't from a signed-in session. Sign in on music.youtube.com and copy the headers again.");
    }
    Ok(p)
}

pub struct Verified {
    pub auth: Auth,
    pub account: Option<String>,
}

fn account_name(v: &Value) -> Option<String> {
    match v {
        Value::Object(m) => {
            if let Some(h) = m.get("activeAccountHeaderRenderer") {
                return h.pointer("/accountName/runs/0/text").and_then(|t| t.as_str()).map(String::from);
            }
            m.values().find_map(account_name)
        }
        Value::Array(a) => a.iter().find_map(account_name),
        _ => None,
    }
}

pub async fn check(client: &Client) -> Result<Option<String>> {
    let v = client.browse("FEmusic_liked_playlists").await?;
    if crate::parse::logged_in(&v) != Some(true) {
        bail!(SIGNED_OUT);
    }
    let name = client.call("account/account_menu", json!({})).await.ok().as_ref().and_then(account_name);
    Ok(name)
}

pub async fn verify(p: Pasted, brand_account_id: String) -> Result<Verified> {
    let wanted = p.auth_user.clone().unwrap_or_else(|| "0".into());
    let mut order = vec![wanted.clone()];
    order.extend((0..5).map(|i| i.to_string()).filter(|i| *i != wanted));
    for au in order {
        let auth = Auth {
            cookie: p.cookie.clone(),
            user_agent: p.user_agent.clone().filter(|u| !u.is_empty()).unwrap_or_else(|| DEFAULT_UA.into()),
            auth_user: au,
            brand_account_id: brand_account_id.clone(),
        };
        let client = Client::new(auth.clone())?;
        if let Ok(account) = check(&client).await {
            return Ok(Verified { auth, account });
        }
    }
    bail!(
        "YouTube Music did not accept this login (it answered as signed out). Copy the headers again from a \
         music.youtube.com tab where you are signed in, and don't sign out of that browser afterwards."
    )
}

pub fn save(auth: &Auth) -> Result<()> {
    let dir = config_dir();
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join("auth.json");
    if path.exists() {
        let _ = std::fs::copy(&path, dir.join("auth.json.bak"));
    }
    let v = json!({
        "accept": "*/*",
        "accept-encoding": "gzip, deflate",
        "content-encoding": "gzip",
        "content-type": "application/json",
        "cookie": auth.cookie,
        "origin": "https://music.youtube.com",
        "user-agent": auth.user_agent,
        "x-goog-authuser": auth.auth_user,
    });
    let tmp = dir.join("auth.json.gui-tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&v)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CK: &str = "SID=a; SAPISID=xyz; HSID=b";

    #[test]
    fn bare_cookie() {
        let p = parse(CK).unwrap();
        assert_eq!(p.cookie, CK);
        assert_eq!(p.auth_user, None);
    }

    #[test]
    fn firefox_headers() {
        let t = format!("POST /youtubei/v1/browse HTTP/2\nHost: music.youtube.com\nUser-Agent: UA/1\nCookie: {CK}\nX-Goog-AuthUser: 1\n");
        let p = parse(&t).unwrap();
        assert_eq!((p.cookie.as_str(), p.user_agent.as_deref(), p.auth_user.as_deref()), (CK, Some("UA/1"), Some("1")));
    }

    #[test]
    fn chrome_raw_headers() {
        let t = format!(":authority:\nmusic.youtube.com\ncookie:\n{CK}\nuser-agent:\nUA/2\nx-goog-authuser:\n2\n");
        let p = parse(&t).unwrap();
        assert_eq!((p.cookie.as_str(), p.user_agent.as_deref(), p.auth_user.as_deref()), (CK, Some("UA/2"), Some("2")));
    }

    #[test]
    fn curl_command() {
        let t = format!("curl 'https://music.youtube.com/youtubei/v1/browse' \\\n  -H 'user-agent: UA/3' \\\n  -b '{CK}' \\\n  -H 'x-goog-authuser: 0' \\\n  --data-raw '{{}}'");
        let p = parse(&t).unwrap();
        assert_eq!((p.cookie.as_str(), p.user_agent.as_deref(), p.auth_user.as_deref()), (CK, Some("UA/3"), Some("0")));
    }

    #[test]
    fn rejects_signed_out_cookie() {
        assert!(parse("PREF=f6=1; VISITOR_INFO1_LIVE=x").is_err());
        assert!(parse("").is_err());
    }
}
