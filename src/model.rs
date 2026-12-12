#[derive(Clone, Debug, PartialEq, Copy)]
pub enum Kind {
    Song,
    Album,
    Playlist,
    Artist,
    Other,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub kind: Kind,
    pub title: String,
    pub subtitle: String,
    pub thumb: Option<String>,
    pub video_id: Option<String>,
    pub browse_id: Option<String>,
    pub playlist_id: Option<String>,
    pub duration: String,
    pub artist: String,
    pub liked: bool,
    pub set_video_id: Option<String>,
    pub raw: Option<serde_json::Value>,
    pub sp_uri: Option<String>,
    pub album: String,
    pub added: String,
}

impl Item {
    pub fn art(&self) -> Option<String> {
        self.thumb.clone().or_else(|| {
            self.video_id.as_ref().map(|v| format!("https://i.ytimg.com/vi/{v}/mqdefault.jpg"))
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct Shelf {
    pub title: String,
    pub items: Vec<Item>,
    pub list: bool,
}

#[derive(Clone, Debug, Default)]
pub struct PageData {
    pub title: String,
    pub subtitle: String,
    pub thumb: Option<String>,
    pub shelves: Vec<Shelf>,
    pub continuation: Option<String>,
    pub editable: bool,
}

pub fn browse_link(browse_id: &str) -> String {
    const M: &str = "https://music.youtube.com";
    if browse_id == "VLLM" {
        format!("{M}/playlist?list=LM")
    } else if let Some(p) = browse_id.strip_prefix("VL") {
        format!("{M}/playlist?list={p}")
    } else if browse_id.starts_with("UC") {
        format!("{M}/channel/{browse_id}")
    } else {
        format!("{M}/browse/{browse_id}")
    }
}

impl Item {
    pub fn share_url(&self) -> Option<String> {
        if let Some((kind, id)) = self.sp_uri.as_deref().and_then(|u| u.strip_prefix("spotify:")).and_then(|u| u.split_once(':')) {
            return Some(format!("https://open.spotify.com/{kind}/{id}"));
        }
        if let (Kind::Song, Some(v)) = (self.kind, &self.video_id) {
            return Some(format!("https://music.youtube.com/watch?v={v}"));
        }
        if let Some(b) = &self.browse_id {
            return Some(browse_link(b));
        }
        if let Some(p) = &self.playlist_id {
            return Some(format!("https://music.youtube.com/playlist?list={p}"));
        }
        self.video_id.as_ref().map(|v| format!("https://music.youtube.com/watch?v={v}"))
    }

    pub fn dur_secs(&self) -> u32 {
        let mut t = 0;
        for p in self.duration.split(':') {
            t = t * 60 + p.trim().parse::<u32>().unwrap_or(0);
        }
        t
    }
}

pub fn guess_artist(subtitle: &str) -> String {
    subtitle
        .split(" \u{2022} ")
        .map(|s| s.trim())
        .find(|s| {
            !s.is_empty()
                && !["Song", "Video", "Single", "EP", "Album", "Playlist", "Artist"].contains(s)
                && !s.contains(':')
                && !s.to_lowercase().contains("views")
                && !s.to_lowercase().contains("plays")
                && !s.chars().all(|c| c.is_ascii_digit())
        })
        .unwrap_or("")
        .to_string()
}

pub fn sized(url: &str, px: u32) -> String {
    if url.contains("i.ytimg.com/vi") {
        if let Some(i) = url.find("/vi/") {
            let rest = &url[i + 4..];
            if let Some(j) = rest.find('/') {
                return format!("https://i.ytimg.com/vi/{}/mqdefault.jpg", &rest[..j]);
            }
        }
        return url.to_string();
    }
    if (url.contains("googleusercontent.com") || url.contains("ggpht.com")) && url.contains("=w") {
        if let Some(i) = url.rfind("=w") {
            return format!("{}=w{px}-h{px}-l90-rj", &url[..i]);
        }
    }
    url.to_string()
}
