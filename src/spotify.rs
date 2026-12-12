
use crate::model::{Item, Kind, PageData, Shelf};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;

const CLIENT_ID: &str = "65b708073fc0480ea92a077233ca87bd";
const AUTHORIZE_URL: &str = "https://accounts.spotify.com/authorize";
const TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
const CLIENT_TOKEN_URL: &str = "https://clienttoken.spotify.com/v1/clienttoken";
const PATHFINDER_URL: &str = "https://api-partner.spotify.com/pathfinder/v2/query";
const ORIGIN: &str = "https://xpui.app.spotify.com";
const APP_PLATFORM: &str = "OSX_ARM64";
const SCOPES: &str = "app-remote-control playlist-modify playlist-modify-private playlist-modify-public \
playlist-read playlist-read-collaborative playlist-read-private streaming ugc-image-upload user-follow-modify \
user-follow-read user-library-modify user-library-read user-modify user-modify-playback-state user-modify-private \
user-personalized user-read-birthdate user-read-currently-playing user-read-email user-read-play-history \
user-read-playback-position user-read-playback-state user-read-private user-read-recently-played user-top-read";

pub const LIKED: &str = "spotify:playlist:37i9dQZF1F5p3rmiWPIYgZ";

const Q_HOME: (&str, &str) = ("home", "5fb7da7a03ee2776c0670856609cb85a189a3cecc36cc160b91cde79063b9cf1");
const Q_LIBRARY: (&str, &str) = ("libraryV3", "390c78e5b951029bad359785e69b07b536a509c581cbcd0aded5e5067f187455");
const Q_PLAYLIST: (&str, &str) = ("fetchPlaylist", "21ea11a6ac75a5f3e01fd365d29c18e0a4a8b7dc09f89bbb5d73910190c6acaf");
const Q_PLAYLIST_MORE: (&str, &str) = ("fetchPlaylistContents", "21ea11a6ac75a5f3e01fd365d29c18e0a4a8b7dc09f89bbb5d73910190c6acaf");
const Q_ALBUM: (&str, &str) = ("getAlbum", "0b6ce3511e1b02e4a40fa95440f992acbe85080eb308af9194322d708fc1914f");
const Q_ARTIST: (&str, &str) = ("queryArtistOverview", "eafb1620d783ece118e72fbfede2b0064483e029d3c1aafafa1c2de0e25a89e7");
const Q_IN_LIBRARY: (&str, &str) = ("areEntitiesInLibrary", "134337999233cc6fdd6b1e6dbf94841409f04a946c5c7b744b09ba0dfe5a85ed");
const Q_ADD_TO_LIBRARY: (&str, &str) = ("addToLibrary", "896ebcb47815681340860d121cb5d494e157e2a78d3950385cd54e0393c67148");
const Q_REMOVE_FROM_LIBRARY: (&str, &str) = ("removeFromLibrary", "896ebcb47815681340860d121cb5d494e157e2a78d3950385cd54e0393c67148");
const Q_ADD_TO_PLAYLIST: (&str, &str) = ("addToPlaylist", "b907ad6b088d5bf7680fa81198996d58398c2d55dfcdf59fcc959e0be98a418a");
const Q_REMOVE_FROM_PLAYLIST: (&str, &str) = ("removeFromPlaylist", "b907ad6b088d5bf7680fa81198996d58398c2d55dfcdf59fcc959e0be98a418a");
const Q_MOVE_IN_PLAYLIST: (&str, &str) = ("moveItemsInPlaylist", "b907ad6b088d5bf7680fa81198996d58398c2d55dfcdf59fcc959e0be98a418a");
const Q_SEARCH_TRACKS: (&str, &str) = ("searchTracks", "b02683192a98dde7966b5e6655a79eeb62713eab703eda9902c932818dd52751");
const Q_SEARCH_ALBUMS: (&str, &str) = ("searchAlbums", "202cb3305e31e5a0767ba7925f28bd728cf8f8b0217e6da43909056071cd70e9");
const Q_SEARCH_PLAYLISTS: (&str, &str) = ("searchPlaylists", "d520014e748f9ea44f7707d8df1819867ac1205e8b7f3e28f22fe5fc858921b1");

pub const PREFIX: &str = "sp:";

fn path() -> PathBuf {
    crate::oauth::path().with_file_name("spotify.json")
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn write_private(p: &std::path::Path, text: &str) -> Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&tmp, p)?;
    Ok(())
}

#[derive(Clone, Serialize, Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: String,
    expires_at: u64,
    device_id: String,
}

pub struct Spotify {
    http: reqwest::Client,
    tokens: tokio::sync::Mutex<Tokens>,
    client_token: tokio::sync::Mutex<Option<(String, u64)>>,
}

impl Spotify {
    pub fn load() -> Option<std::sync::Arc<Self>> {
        let t: Tokens = serde_json::from_str(&std::fs::read_to_string(path()).ok()?).ok()?;
        Some(std::sync::Arc::new(Self::with(t)))
    }

    fn with(t: Tokens) -> Self {
        Self { http: reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build().unwrap_or_default(), tokens: tokio::sync::Mutex::new(t), client_token: tokio::sync::Mutex::new(None) }
    }

    pub fn sign_out() {
        let _ = std::fs::remove_file(path());
    }

    async fn access_token(&self, force: bool) -> Result<String> {
        let mut t = self.tokens.lock().await;
        if !force && t.expires_at > now() + 60 {
            return Ok(t.access_token.clone());
        }
        let body = form(&[("grant_type", "refresh_token"), ("refresh_token", &t.refresh_token), ("client_id", CLIENT_ID)]);
        let v = post_token(&self.http, body).await.context("Spotify login refresh failed (sign in to Spotify again in Settings)")?;
        t.access_token = v.access_token;
        if let Some(r) = v.refresh_token {
            t.refresh_token = r;
        }
        t.expires_at = now() + v.expires_in;
        write_private(&path(), &serde_json::to_string_pretty(&*t)?)?;
        Ok(t.access_token.clone())
    }

    async fn client_token(&self, force: bool) -> Result<String> {
        let mut ct = self.client_token.lock().await;
        if let Some((tok, _)) = ct.as_ref().filter(|(_, exp)| !force && *exp > now() + 60) {
            return Ok(tok.clone());
        }
        let device_id = self.tokens.lock().await.device_id.clone();
        let r = self
            .http
            .post(CLIENT_TOKEN_URL)
            .header("Content-Type", "application/x-protobuf")
            .header("Accept", "application/x-protobuf")
            .body(pb::client_token_request(CLIENT_ID, &device_id))
            .send()
            .await?;
        let status = r.status();
        let bytes = r.bytes().await?;
        if !status.is_success() {
            bail!("Spotify client token request failed (HTTP {status})");
        }
        let (tok, life) = pb::client_token_response(&bytes).context("Spotify refused a client token")?;
        *ct = Some((tok.clone(), now() + life));
        Ok(tok)
    }

    async fn query(&self, op: (&str, &str), variables: Value) -> Result<Value> {
        let body = json!({
            "variables": variables,
            "operationName": op.0,
            "extensions": { "persistedQuery": { "version": 1, "sha256Hash": op.1 } },
        });
        let mut retried = false;
        loop {
            let access = self.access_token(retried).await?;
            let ct = self.client_token(retried).await?;
            let r = self
                .http
                .post(PATHFINDER_URL)
                .bearer_auth(access)
                .header("Client-Token", ct)
                .header("App-Platform", APP_PLATFORM)
                .header("Origin", ORIGIN)
                .header("Referer", ORIGIN)
                .header("Content-Type", "application/json;charset=UTF-8")
                .body(body.to_string())
                .send()
                .await?;
            let status = r.status();
            logf!("spotify {}: HTTP {status}", op.0);
            let refused = status == 401 || (r.headers().contains_key("client-token-error") && !status.is_success());
            if refused && !retried {
                retried = true;
                continue;
            }
            let text = r.text().await?;
            let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            if let Some(e) = v.pointer("/errors/0") {
                let msg = e.get("message").and_then(|m| m.as_str()).unwrap_or("");
                let code = e.pointer("/extensions/code").and_then(|m| m.as_str()).unwrap_or("");
                if msg.contains("PersistedQueryNotFound") || code.contains("PersistedQueryNotFound") || status == 412 {
                    bail!("Spotify changed its web player ({} no longer exists): this app needs an update", op.0);
                }
                if v.get("data").is_none_or(Value::is_null) {
                    bail!("Spotify: {msg}");
                }
            }
            if !status.is_success() {
                bail!("Spotify {} failed (HTTP {status})", op.0);
            }
            return v.get("data").cloned().context("Spotify sent no data");
        }
    }

    pub async fn page(&self, id: &str) -> Result<PageData> {
        let id = id.strip_prefix(PREFIX).unwrap_or(id);
        let mut page = self.page_inner(id).await?;
        let liked = self.liked_of(page.shelves.iter().flat_map(|s| &s.items), id == LIKED).await;
        for i in page.shelves.iter_mut().flat_map(|s| s.items.iter_mut()) {
            i.liked = i.sp_uri.as_ref().is_some_and(|u| liked.contains(u));
        }
        Ok(page)
    }

    async fn liked_of<'a>(&self, items: impl Iterator<Item = &'a Item>, all: bool) -> std::collections::HashSet<String> {
        let songs: Vec<String> = items.filter(|i| i.kind == Kind::Song).filter_map(|i| i.sp_uri.clone()).collect();
        if all {
            return songs.into_iter().collect();
        }
        self.saved(&songs).await.unwrap_or_else(|e| {
            logf!("spotify liked lookup: {e:#}");
            Default::default()
        })
    }

    pub async fn more(&self, token: &str) -> Result<(Vec<Item>, Option<String>)> {
        let (uri, offset, total) = parse_more(token).context("bad Spotify continuation")?;
        let more = self.query(Q_PLAYLIST_MORE, json!({ "uri": uri, "offset": offset, "limit": CHUNK })).await?;
        let rows = arr(more.pointer("/playlistV2/content/items"));
        let mut items = rows_to_tracks(rows);
        let liked = self.liked_of(items.iter(), uri == LIKED).await;
        for i in items.iter_mut() {
            i.liked = i.sp_uri.as_ref().is_some_and(|u| liked.contains(u));
        }
        let next = offset + rows.len();
        Ok((items, (!rows.is_empty() && next < total).then(|| more_token(uri, next, total))))
    }

    pub async fn saved(&self, uris: &[String]) -> Result<std::collections::HashSet<String>> {
        let mut out = std::collections::HashSet::new();
        for chunk in uris.chunks(50) {
            let d = self.query(Q_IN_LIBRARY, json!({ "uris": chunk })).await?;
            for (u, e) in chunk.iter().zip(arr(d.get("lookup"))) {
                if e.pointer("/data/saved").and_then(|v| v.as_bool()) == Some(true) {
                    out.insert(u.clone());
                }
            }
        }
        Ok(out)
    }

    pub async fn set_saved(&self, uris: &[String], save: bool) -> Result<()> {
        let (op, key) = if save { (Q_ADD_TO_LIBRARY, "addLibraryItems") } else { (Q_REMOVE_FROM_LIBRARY, "removeLibraryItems") };
        let d = self.query(op, json!({ "libraryItemUris": uris })).await?;
        mutation_ok(d.get(key), "Response")
    }

    pub async fn add_to_playlist(&self, playlist_uri: &str, track_uris: &[String]) -> Result<()> {
        let d = self.query(Q_ADD_TO_PLAYLIST, json!({ "playlistUri": playlist_uri, "playlistItemUris": track_uris, "newPosition": { "moveType": "BOTTOM_OF_PLAYLIST" } })).await?;
        mutation_ok(d.get("addItemsToPlaylist"), "Payload")
    }

    pub async fn remove_from_playlist(&self, playlist_uri: &str, uids: &[String]) -> Result<()> {
        let d = self.query(Q_REMOVE_FROM_PLAYLIST, json!({ "playlistUri": playlist_uri, "uids": uids })).await?;
        mutation_ok(d.get("removeItemsFromPlaylist"), "Payload")
    }

    pub async fn move_in_playlist(&self, playlist_uri: &str, uid: &str, before: Option<&str>) -> Result<()> {
        let pos = match before {
            Some(b) => json!({ "moveType": "BEFORE_UID", "fromUid": b }),
            None => json!({ "moveType": "BOTTOM_OF_PLAYLIST" }),
        };
        let d = self.query(Q_MOVE_IN_PLAYLIST, json!({ "playlistUri": playlist_uri, "uids": [uid], "newPosition": pos })).await?;
        mutation_ok(d.get("moveItemsInPlaylist"), "Payload")
    }

    async fn page_inner(&self, id: &str) -> Result<PageData> {
        match id {
            "home" => self.home().await,
            "library" => self.library().await,
            u if u.starts_with("spotify:playlist:") => self.playlist(u).await,
            u if u.starts_with("spotify:album:") => self.album(u).await,
            u if u.starts_with("spotify:artist:") => self.artist(u).await,
            _ => bail!("This Spotify page isn't supported yet"),
        }
    }

    async fn home(&self) -> Result<PageData> {
        let device_id = self.tokens.lock().await.device_id.clone();
        let d = self.query(Q_HOME, json!({ "timeZone": time_zone(), "homeEndUserIntegration": "INTEGRATION_WEB_PLAYER", "sp_t": device_id })).await?;
        let home = d.get("home").context("Spotify sent no home page")?;
        if home.get("__typename").and_then(|t| t.as_str()) != Some("HomeResponsePayload") {
            bail!("Spotify couldn't load your home page");
        }
        let mut page = PageData::default();
        for s in arr(home.pointer("/sectionContainer/sections/items")) {
            let title = str_at(s, "/data/title/transformedLabel");
            let items: Vec<Item> = arr(s.pointer("/sectionItems/items")).iter().filter_map(|i| card(i.get("content")?)).collect();
            if !items.is_empty() && (!title.is_empty() || page.shelves.is_empty()) {
                page.shelves.push(Shelf { title, items, list: false });
            }
        }
        Ok(page)
    }

    async fn library(&self) -> Result<PageData> {
        let liked = format!("{PREFIX}{LIKED}");
        let (p, a, r) = tokio::join!(self.library_kind("Playlists"), self.library_kind("Albums"), self.library_kind("Artists"));
        let mut all = Vec::new();
        let mut failed = Vec::new();
        for (kind, res) in [("playlists", p), ("albums", a), ("artists", r)] {
            match res {
                Ok(v) => all.extend(v),
                Err(e) => {
                    logf!("spotify library {kind}: {e:#}");
                    failed.push(e);
                }
            }
        }
        if all.is_empty() {
            if let Some(e) = failed.into_iter().next() {
                return Err(e);
            }
        }
        all.retain(|(_, _, i)| i.browse_id.as_deref() != Some(liked.as_str()));
        all.sort_by(|x, y| y.0.cmp(&x.0).then_with(|| y.1.cmp(&x.1)));
        let liked_item = Item { kind: Kind::Playlist, title: "Liked Songs".into(), subtitle: "Playlist".into(), browse_id: Some(liked), ..blank() };
        let (pinned, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|(pin, _, _)| *pin);
        Ok(PageData {
            shelves: vec![
                Shelf { title: "Pinned".into(), items: std::iter::once(liked_item).chain(pinned.into_iter().map(|x| x.2)).collect(), list: false },
                Shelf { title: String::new(), items: rest.into_iter().map(|x| x.2).collect(), list: false },
            ],
            ..Default::default()
        })
    }

    async fn library_kind(&self, filter: &str) -> Result<Vec<(bool, String, Item)>> {
        let mut out = Vec::new();
        let mut offset = 0;
        loop {
            let d = self
                .query(Q_LIBRARY, json!({ "filters": [filter], "offset": offset, "limit": 50, "textFilter": "", "flatten": true, "expandedFolders": [], "includeFoldersWhenFlattening": false }))
                .await?;
            let lib = d.pointer("/me/libraryV3").context("Spotify sent no library")?;
            if let Some(t) = lib.get("__typename").and_then(|t| t.as_str()).filter(|t| t.contains("Error")) {
                bail!("Spotify library error ({t})");
            }
            let got = arr(lib.get("items"));
            for i in got {
                if let Some(it) = i.pointer("/item/data").and_then(entity) {
                    let pinned = i.get("pinned").and_then(|p| p.as_bool()).unwrap_or(false);
                    out.push((pinned, str_at(i, "/addedAt/isoString"), it));
                }
            }
            offset += got.len();
            let total = lib.get("totalCount").and_then(|t| t.as_u64()).unwrap_or(0) as usize;
            if got.is_empty() || offset >= total || offset >= 1000 {
                break;
            }
        }
        logf!("spotify library {filter}: {} items", out.len());
        Ok(out)
    }

    async fn artist(&self, uri: &str) -> Result<PageData> {
        let d = self.query(Q_ARTIST, json!({ "uri": uri, "locale": "", "includePrerelease": true })).await?;
        let a = d.get("artistUnion").context("Spotify sent no artist")?;
        if let Some(m) = a.get("message").and_then(|m| m.as_str()).filter(|_| a.get("profile").is_none()) {
            bail!("Spotify: {m}");
        }
        let disc = a.get("discography");
        let top: Vec<Item> = arr(disc.and_then(|d| d.pointer("/topTracks/items"))).iter().filter_map(|t| track(t.get("track")?, None)).collect();
        let releases = |group: &str| -> Vec<Item> {
            arr(disc.and_then(|d| d.pointer(&format!("/{group}/items"))))
                .iter()
                .flat_map(|g| arr(g.pointer("/releases/items")).iter().chain(std::iter::once(g).filter(|g| g.get("uri").is_some())))
                .filter_map(|r| {
                    let uri = r.get("uri")?.as_str()?;
                    let year = r.pointer("/date/year").and_then(|y| y.as_u64()).map(|y| y.to_string()).unwrap_or_default();
                    let kind = str_at(r, "/type");
                    let kind = match kind.as_str() {
                        "SINGLE" => "Single",
                        "COMPILATION" => "Compilation",
                        "EP" => "EP",
                        _ => "Album",
                    };
                    let subtitle = if year.is_empty() { kind.to_string() } else { format!("{year} \u{2022} {kind}") };
                    Some(Item { kind: Kind::Album, title: str_at(r, "/name"), subtitle, thumb: image(r.get("coverArt")), browse_id: Some(format!("{PREFIX}{uri}")), sp_uri: Some(uri.to_string()), ..blank() })
                })
                .collect()
        };
        let mut shelves = vec![
            Shelf { title: "Popular".into(), items: top, list: true },
            Shelf { title: "Albums".into(), items: releases("albums"), list: false },
            Shelf { title: "Singles and EPs".into(), items: releases("singles"), list: false },
            Shelf { title: "Compilations".into(), items: releases("compilations"), list: false },
        ];
        shelves.retain(|s| !s.items.is_empty());
        Ok(PageData {
            title: str_at(a, "/profile/name"),
            subtitle: "Artist".into(),
            thumb: image(a.pointer("/visuals/headerImage")).or_else(|| image(a.pointer("/visuals/avatarImage"))),
            shelves,
            ..Default::default()
        })
    }

    async fn playlist(&self, uri: &str) -> Result<PageData> {
        let d = self.query(Q_PLAYLIST, json!({ "uri": uri, "offset": 0, "limit": CHUNK, "enableWatchFeedEntrypoint": false })).await?;
        let p = d.get("playlistV2").context("Spotify sent no playlist")?;
        if p.get("__typename").and_then(|t| t.as_str()) != Some("Playlist") {
            bail!("Spotify couldn't open this playlist");
        }
        let total = p.pointer("/content/totalCount").and_then(|t| t.as_u64()).unwrap_or(0) as usize;
        let rows = arr(p.pointer("/content/items"));
        let tracks = rows_to_tracks(rows);
        let continuation = (!rows.is_empty() && rows.len() < total).then(|| more_token(uri, rows.len(), total));
        let owner = str_at(p, "/ownerV2/data/name");
        let desc = strip_tags(&str_at(p, "/description"));
        Ok(PageData {
            title: if uri == LIKED { "Liked Songs".into() } else { str_at(p, "/name") },
            subtitle: [desc, [owner, if continuation.is_some() { format!("{total} songs") } else { count_and_length(&tracks) }].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" \u{2022} ")]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n"),
            thumb: image(p.pointer("/images/items/0")),
            shelves: vec![Shelf { title: String::new(), items: tracks, list: true }],
            continuation,
            editable: uri != LIKED && p.pointer("/currentUserCapabilities/canEditItems").and_then(|c| c.as_bool()) == Some(true),
            ..Default::default()
        })
    }

    async fn album(&self, uri: &str) -> Result<PageData> {
        let d = self.query(Q_ALBUM, json!({ "uri": uri, "locale": "", "offset": 0, "limit": 300 })).await?;
        let a = d.get("albumUnion").context("Spotify sent no album")?;
        let cover = image(a.get("coverArt"));
        let album = str_at(a, "/name");
        let tracks: Vec<Item> = arr(a.pointer("/tracksV2/items")).iter().filter_map(|r| track(r.get("track")?, Some((album.as_str(), &cover)))).collect();
        let year = a.pointer("/date/isoString").and_then(|d| d.as_str()).and_then(|d| d.get(..4)).unwrap_or("").to_string();
        Ok(PageData {
            title: album.clone(),
            subtitle: [artists(a.get("artists")), year, count_and_length(&tracks)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" \u{2022} "),
            thumb: cover.clone(),
            shelves: vec![Shelf { title: String::new(), items: tracks, list: true }],
            ..Default::default()
        })
    }

    pub async fn suggestions(&self, q: &str) -> Result<Vec<String>> {
        let vars = json!({
            "searchTerm": q, "offset": 0, "limit": 6, "numberOfTopResults": 6, "includePreReleases": false,
            "includeArtistHasConcertsField": false, "includeAudiobooks": false, "includeAuthors": false,
            "includeEpisodeContentRatingsV2": false,
        });
        let d = self.query(Q_SEARCH_TRACKS, vars).await?;
        let mut out: Vec<String> = Vec::new();
        for i in arr(d.pointer("/searchV2/tracksV2/items")) {
            let Some(t) = i.get("data").or_else(|| i.pointer("/item/data")).and_then(|t| track(t, None)) else { continue };
            let s = format!("{} {}", t.title, t.artist).to_lowercase();
            if !out.contains(&s) {
                out.push(s);
            }
        }
        Ok(out)
    }

    pub async fn search(&self, q: &str) -> Result<PageData> {
        let vars = json!({
            "searchTerm": q, "offset": 0, "limit": 20, "numberOfTopResults": 20, "includePreReleases": true,
            "includeArtistHasConcertsField": false, "includeAudiobooks": false, "includeAuthors": false,
            "includeEpisodeContentRatingsV2": false,
        });
        let (t, a, p) = tokio::join!(self.query(Q_SEARCH_TRACKS, vars.clone()), self.query(Q_SEARCH_ALBUMS, vars.clone()), self.query(Q_SEARCH_PLAYLISTS, vars));
        let t = t?;
        let found = |d: &Value, key: &str| -> Vec<Value> {
            arr(d.pointer(&format!("/searchV2/{key}/items"))).iter().filter_map(|i| i.get("data").or_else(|| i.pointer("/item/data")).cloned()).collect()
        };
        let mut page = PageData::default();
        let songs: Vec<Item> = found(&t, "tracksV2").iter().filter_map(|v| track(v, None)).collect();
        page.shelves.push(Shelf { title: "Songs".into(), items: songs, list: true });
        if let Ok(a) = a {
            page.shelves.push(Shelf { title: "Albums".into(), items: found(&a, "albumsV2").iter().filter_map(entity).collect(), list: false });
        }
        if let Ok(p) = p {
            page.shelves.push(Shelf { title: "Playlists".into(), items: found(&p, "playlists").iter().filter_map(entity).collect(), list: false });
        }
        page.shelves.retain(|s| !s.items.is_empty());
        Ok(page)
    }
}

#[derive(Deserialize)]
struct TokenReply {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
}

async fn post_token(http: &reqwest::Client, body: String) -> Result<TokenReply> {
    let r = http.post(TOKEN_URL).header("Content-Type", "application/x-www-form-urlencoded").body(body).send().await?;
    let status = r.status();
    let text = r.text().await?;
    if !status.is_success() {
        let err = serde_json::from_str::<Value>(&text).ok().and_then(|v| v.get("error_description").or(v.get("error")).and_then(|e| e.as_str()).map(String::from));
        bail!("HTTP {status}: {}", err.unwrap_or(text));
    }
    Ok(serde_json::from_str(&text)?)
}

pub async fn login() -> Result<std::sync::Arc<Spotify>> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let redirect = format!("http://127.0.0.1:{}/login", listener.local_addr()?.port());
    let verifier = b64url(&random(32));
    let challenge = b64url(&sha256(verifier.as_bytes()));
    let state = hex(&random(16));
    let url = format!(
        "{AUTHORIZE_URL}?{}",
        form(&[("client_id", CLIENT_ID), ("response_type", "code"), ("redirect_uri", &redirect), ("scope", SCOPES), ("state", &state), ("code_challenge_method", "S256"), ("code_challenge", &challenge)])
    );
    crate::ui_kit::open_url(&url);

    let code = tokio::time::timeout(std::time::Duration::from_secs(300), async {
        loop {
            let (mut sock, _) = match listener.accept().await {
                Ok(c) => c,
                Err(e) => return Err(anyhow::Error::from(e)),
            };
            let mut buf = vec![0u8; 8192];
            let n = sock.read(&mut buf).await.unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let target = req.split_whitespace().nth(1).unwrap_or("");
            let Some(query) = target.strip_prefix("/login?") else {
                let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                continue;
            };
            let params = parse_query(query);
            let get = |k: &str| params.iter().find(|(a, _)| a == k).map(|(_, b)| b.clone());
            if get("state").as_deref() != Some(state.as_str()) {
                let _ = sock.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                continue;
            }
            let (msg, res) = match (get("code"), get("error")) {
                (Some(c), _) => ("Signed in to Spotify. You can close this tab and go back to the app.", Ok(c)),
                (None, e) => ("Spotify sign-in was cancelled. You can close this tab.", Err(anyhow::anyhow!("Spotify sign-in failed: {}", e.unwrap_or_default()))),
            };
            let html = format!("<!DOCTYPE html><html><body style=\"font-family:sans-serif;background:#121212;color:#fff;padding:3em\"><h2>{msg}</h2></body></html>");
            let _ = sock
                .write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}", html.len()).as_bytes())
                .await;
            return res;
        }
    })
    .await
    .context("Spotify sign-in timed out")??;

    let http = reqwest::Client::new();
    let body = form(&[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", &redirect), ("client_id", CLIENT_ID), ("code_verifier", &verifier)]);
    let v = post_token(&http, body).await.context("Spotify sign-in failed")?;
    let t = Tokens { access_token: v.access_token, refresh_token: v.refresh_token.context("Spotify sent no refresh token")?, expires_at: now() + v.expires_in, device_id: hex(&random(20)) };
    write_private(&path(), &serde_json::to_string_pretty(&t)?)?;
    Ok(std::sync::Arc::new(Spotify::with(t)))
}

fn mutation_ok(r: Option<&Value>, ok_suffix: &str) -> Result<()> {
    let t = r.and_then(|r| r.get("__typename")).and_then(|t| t.as_str()).unwrap_or("");
    if t.ends_with(ok_suffix) {
        return Ok(());
    }
    let msg = r.and_then(|r| r.get("message")).and_then(|m| m.as_str()).unwrap_or(t);
    bail!("Spotify refused it ({})", if msg.is_empty() { "no answer" } else { msg })
}

fn blank() -> Item {
    Item {
        kind: Kind::Other,
        title: String::new(),
        subtitle: String::new(),
        thumb: None,
        video_id: None,
        browse_id: None,
        playlist_id: None,
        duration: String::new(),
        artist: String::new(),
        liked: false,
        set_video_id: None,
        raw: None,
        sp_uri: None,
        album: String::new(),
        added: String::new(),
    }
}

fn arr(v: Option<&Value>) -> &[Value] {
    v.and_then(|v| v.as_array()).map(Vec::as_slice).unwrap_or(&[])
}

fn str_at(v: &Value, p: &str) -> String {
    v.pointer(p).and_then(|s| s.as_str()).unwrap_or("").to_string()
}

fn image(v: Option<&Value>) -> Option<String> {
    let srcs = arr(v?.get("sources"));
    let w = |s: &Value| s.get("width").or(s.get("maxWidth")).and_then(|w| w.as_u64()).unwrap_or(0);
    srcs.iter()
        .filter(|s| w(s) >= 250)
        .min_by_key(|s| w(s))
        .or_else(|| srcs.iter().max_by_key(|s| w(s)))
        .and_then(|s| s.get("url")?.as_str().map(String::from))
}

fn artists(v: Option<&Value>) -> String {
    arr(v.and_then(|v| v.get("items"))).iter().filter_map(|a| a.pointer("/profile/name")?.as_str()).collect::<Vec<_>>().join(", ")
}

fn mmss(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

fn track(t: &Value, album: Option<(&str, &Option<String>)>) -> Option<Item> {
    let uri = t.get("uri")?.as_str()?;
    if !uri.starts_with("spotify:track:") {
        return None;
    }
    let artist = artists(t.get("artists"));
    let album_name = album.map(|a| a.0.to_string()).unwrap_or_else(|| str_at(t, "/albumOfTrack/name"));
    let ms = t.pointer("/trackDuration/totalMilliseconds").or(t.pointer("/duration/totalMilliseconds")).and_then(|d| d.as_u64()).unwrap_or(0);
    Some(Item {
        kind: Kind::Song,
        title: t.get("name")?.as_str()?.to_string(),
        subtitle: [artist.clone(), album_name].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" \u{2022} "),
        thumb: album.and_then(|a| a.1.clone()).or_else(|| image(t.pointer("/albumOfTrack/coverArt"))),
        duration: if ms > 0 { mmss(ms) } else { String::new() },
        artist: artist.split(", ").next().unwrap_or("").to_string(),
        sp_uri: Some(uri.to_string()),
        album: if album.is_some() { String::new() } else { str_at(t, "/albumOfTrack/name") },
        ..blank()
    })
}

const CHUNK: usize = 100;

pub const MORE: &str = "spmore:";

fn more_token(uri: &str, offset: usize, total: usize) -> String {
    format!("{MORE}{uri} {offset} {total}")
}

fn parse_more(t: &str) -> Option<(&str, usize, usize)> {
    let mut p = t.strip_prefix(MORE)?.split(' ');
    Some((p.next()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?))
}

fn rows_to_tracks(rows: &[Value]) -> Vec<Item> {
    rows.iter()
        .filter_map(|r| {
            Some(Item { added: date_text(&str_at(r, "/addedAt/isoString")), set_video_id: r.get("uid").and_then(|u| u.as_str()).map(String::from), ..track(r.pointer("/itemV2/data")?, None)? })
        })
        .collect()
}

fn date_text(iso: &str) -> String {
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mut p = iso.get(..10).unwrap_or("").split('-').map(|x| x.parse::<usize>().ok());
    match (p.next().flatten(), p.next().flatten(), p.next().flatten()) {
        (Some(y), Some(m @ 1..=12), Some(d)) => format!("{} {d}, {y}", M[m - 1]),
        _ => String::new(),
    }
}

fn count_and_length(tracks: &[Item]) -> String {
    let secs: u64 = tracks.iter().map(|t| t.dur_secs() as u64).sum();
    let n = tracks.len();
    let songs = if n == 1 { "1 song".to_string() } else { format!("{n} songs") };
    match (secs / 3600, (secs % 3600) / 60) {
        (0, 0) => songs,
        (0, m) => format!("{songs}, {m} min {} sec", secs % 60),
        (h, m) => format!("{songs}, about {h} hr {m} min"),
    }
}

fn entity(v: &Value) -> Option<Item> {
    let uri = v.get("uri")?.as_str()?;
    let name = v.get("name").or(v.pointer("/profile/name"))?.as_str()?.to_string();
    let (kind, subtitle, thumb) = if uri.starts_with("spotify:playlist:") {
        let owner = str_at(v, "/ownerV2/data/name");
        (Kind::Playlist, if owner.is_empty() { "Playlist".into() } else { format!("Playlist \u{2022} {owner}") }, image(v.pointer("/images/items/0")))
    } else if uri.starts_with("spotify:album:") {
        (Kind::Album, format!("Album \u{2022} {}", artists(v.get("artists"))), image(v.get("coverArt")))
    } else if uri.starts_with("spotify:artist:") {
        (Kind::Artist, "Artist".into(), image(v.pointer("/visuals/avatarImage")))
    } else {
        return None;
    };
    Some(Item { kind, title: name, subtitle, thumb, browse_id: Some(format!("{PREFIX}{uri}")), sp_uri: Some(uri.to_string()), ..blank() })
}

fn card(content: &Value) -> Option<Item> {
    match content.get("__typename")?.as_str()? {
        "PlaylistResponseWrapper" | "AlbumResponseWrapper" => {
            let mut it = entity(content.get("data")?)?;
            let desc = strip_tags(&str_at(content, "/data/description"));
            if it.kind == Kind::Playlist && !desc.is_empty() {
                it.subtitle = desc;
            }
            Some(it)
        }
        _ => None,
    }
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in s.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&").replace("&#x27;", "'").replace("&quot;", "\"")
}

fn time_zone() -> String {
    if let Ok(tz) = std::env::var("TZ") {
        let tz = tz.trim_start_matches(':');
        if tz.contains('/') {
            return tz.to_string();
        }
    }
    std::fs::read_link("/etc/localtime")
        .ok()
        .and_then(|p| p.to_string_lossy().split("zoneinfo/").nth(1).map(String::from))
        .unwrap_or_else(|| "UTC".into())
}

fn random(n: usize) -> Vec<u8> {
    use std::io::Read;
    let mut b = vec![0u8; n];
    if std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_err() {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        b = sha256(format!("{seed}{}", std::process::id()).as_bytes()).iter().cycle().take(n).copied().collect();
    }
    b
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn b64url(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..=c.len() {
            out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

fn pct(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn form(kv: &[(&str, &str)]) -> String {
    kv.iter().map(|(k, v)| format!("{}={}", pct(k), pct(v))).collect::<Vec<_>>().join("&")
}

fn parse_query(q: &str) -> Vec<(String, String)> {
    let dec = |s: &str| {
        let b = s.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                b'+' => out.push(b' '),
                b'%' if i + 2 < b.len() => {
                    match std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                        Some(x) => {
                            out.push(x);
                            i += 2;
                        }
                        None => out.push(b'%'),
                    }
                }
                x => out.push(x),
            }
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    };
    q.split('&').filter(|p| !p.is_empty()).map(|p| {
        let (k, v) = p.split_once('=').unwrap_or((p, ""));
        (dec(k), dec(v))
    }).collect()
}

fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
        0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
        0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([block[4 * i], block[4 * i + 1], block[4 * i + 2], block[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 32];
    for (i, x) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

mod pb {
    fn varint(out: &mut Vec<u8>, mut v: u64) {
        while v >= 0x80 {
            out.push((v as u8) | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
    }

    fn bytes(out: &mut Vec<u8>, field: u64, b: &[u8]) {
        varint(out, field << 3 | 2);
        varint(out, b.len() as u64);
        out.extend_from_slice(b);
    }

    pub fn client_token_request(client_id: &str, device_id: &str) -> Vec<u8> {
        let mut platform = Vec::new();
        bytes(&mut platform, 3, &[]);
        let mut sdk = Vec::new();
        bytes(&mut sdk, 1, &platform);
        bytes(&mut sdk, 2, device_id.as_bytes());
        let mut data = Vec::new();
        bytes(&mut data, 1, b"0.0.0");
        bytes(&mut data, 2, client_id.as_bytes());
        bytes(&mut data, 3, &sdk);
        let mut out = Vec::new();
        varint(&mut out, 1 << 3);
        varint(&mut out, 1);
        bytes(&mut out, 2, &data);
        out
    }

    enum Field<'a> {
        Varint(u64),
        Bytes(&'a [u8]),
    }

    fn read_varint(b: &[u8], i: &mut usize) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let x = *b.get(*i)?;
            *i += 1;
            v |= ((x & 0x7f) as u64) << shift;
            if x < 0x80 {
                return Some(v);
            }
        }
        None
    }

    fn fields(b: &[u8]) -> Vec<(u64, Field<'_>)> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < b.len() {
            let Some(key) = read_varint(b, &mut i) else { break };
            let f = match key & 7 {
                0 => match read_varint(b, &mut i) {
                    Some(v) => Field::Varint(v),
                    None => break,
                },
                2 => {
                    let Some(n) = read_varint(b, &mut i) else { break };
                    let Some(s) = b.get(i..i + n as usize) else { break };
                    i += n as usize;
                    Field::Bytes(s)
                }
                1 => {
                    i += 8;
                    continue;
                }
                5 => {
                    i += 4;
                    continue;
                }
                _ => break,
            };
            out.push((key >> 3, f));
        }
        out
    }

    pub fn client_token_response(b: &[u8]) -> Option<(String, u64)> {
        let fs = fields(b);
        let granted = fs.iter().any(|(n, f)| *n == 1 && matches!(f, Field::Varint(1)));
        if !granted {
            return None;
        }
        let inner = fs.iter().find_map(|(n, f)| match f {
            Field::Bytes(s) if *n == 2 => Some(*s),
            _ => None,
        })?;
        let inner = fields(inner);
        let tok = inner.iter().find_map(|(n, f)| match f {
            Field::Bytes(s) if *n == 1 => std::str::from_utf8(s).ok(),
            _ => None,
        })?;
        let life = inner.iter().find_map(|(n, f)| match f {
            Field::Varint(v) if *n == 2 => Some(*v),
            _ => None,
        });
        (!tok.is_empty()).then(|| (tok.to_string(), life.unwrap_or(3600)))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn request_round_trips_through_reader() {
            let req = client_token_request("cid", "dev");
            let top = fields(&req);
            assert!(matches!(top[0], (1, Field::Varint(1))));
            let Field::Bytes(data) = top[1].1 else { panic!() };
            let data = fields(data);
            assert!(matches!(data[1], (2, Field::Bytes(b"cid"))));
        }

        #[test]
        fn reads_granted_token() {
            let mut inner = Vec::new();
            bytes(&mut inner, 1, b"abc");
            varint(&mut inner, 2 << 3);
            varint(&mut inner, 1209600);
            let mut msg = vec![0x08, 0x01];
            bytes(&mut msg, 2, &inner);
            assert_eq!(client_token_response(&msg), Some(("abc".into(), 1209600)));
            assert_eq!(client_token_response(&[0x08, 0x02]), None);
        }
    }
}

fn words(s: &str) -> Vec<String> {
    let mut base = String::new();
    let mut depth = 0;
    for c in s.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            c if depth == 0 => base.push(c),
            _ => {}
        }
    }
    let base = base.split(" - ").next().unwrap_or(&base).to_lowercase();
    base.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

pub fn match_score(want: &Item, got: &Item) -> i32 {
    let (wt, gt) = (words(&want.title), words(&got.title));
    if wt.is_empty() || gt.is_empty() {
        return -1;
    }
    let common = wt.iter().filter(|w| gt.contains(w)).count();
    let title = (common * 100 / wt.len().max(gt.len())) as i32;
    let a = want.artist.to_lowercase();
    let artist_ok = !a.is_empty() && (got.subtitle.to_lowercase().contains(&a) || got.artist.to_lowercase().contains(&a));
    let (wd, gd) = (want.dur_secs() as i32, got.dur_secs() as i32);
    let dur = if wd == 0 || gd == 0 { 0 } else { (wd - gd).abs() };
    if title < 50 || (wd > 0 && gd > 0 && dur > 15) {
        return -1;
    }
    title + if artist_ok { 60 } else { 0 } + if gd > 0 && dur <= 3 { 40 } else { 0 } - dur
}

pub struct Matches {
    map: std::collections::HashMap<String, String>,
}

impl Matches {
    fn path() -> PathBuf {
        path().with_file_name("spotify-matches.json")
    }

    pub fn load() -> Self {
        let map = std::fs::read_to_string(Self::path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Self { map }
    }

    pub fn get(&self, sp_uri: &str) -> Option<&String> {
        self.map.get(sp_uri)
    }

    pub fn insert(&mut self, sp_uri: String, video_id: String) {
        self.map.insert(sp_uri, video_id);
        if let Ok(text) = serde_json::to_string(&self.map) {
            let _ = write_private(&Self::path(), &text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_and_pkce_vectors() {
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hex(&sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(b64url(&sha256(b"dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(b64url(b"f"), "Zg");
        assert_eq!(b64url(b"fo"), "Zm8");
        assert_eq!(b64url(b"foo"), "Zm9v");
    }

    #[test]
    fn query_strings() {
        assert_eq!(form(&[("a b", "x/y&z")]), "a%20b=x%2Fy%26z");
        assert_eq!(parse_query("code=AQ%2Bx&state=s+1&e"), vec![("code".into(), "AQ+x".into()), ("state".into(), "s 1".into()), ("e".into(), "".into())]);
    }

    #[test]
    fn matching_prefers_same_song() {
        let want = Item { title: "Mr. Brightside".into(), artist: "The Killers".into(), duration: "3:42".into(), ..blank() };
        let good = Item { title: "Mr. Brightside".into(), subtitle: "The Killers \u{2022} Hot Fuss".into(), duration: "3:43".into(), ..blank() };
        let live = Item { title: "Mr. Brightside (Live)".into(), subtitle: "The Killers".into(), duration: "4:20".into(), ..blank() };
        let other = Item { title: "Somebody Told Me".into(), subtitle: "The Killers".into(), duration: "3:17".into(), ..blank() };
        assert!(match_score(&want, &good) > match_score(&want, &live));
        assert!(match_score(&want, &live) < 0);
        assert!(match_score(&want, &other) < 0);
    }
}
