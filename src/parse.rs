
use crate::model::*;
use serde_json::Value;

fn runs(v: &Value) -> Vec<String> {
    v.get("runs")
        .and_then(|r| r.as_array())
        .map(|a| a.iter().filter_map(|x| x.get("text")?.as_str().map(String::from)).collect())
        .unwrap_or_default()
}

fn first_run(v: &Value) -> String {
    runs(v).into_iter().next().unwrap_or_default()
}

fn upgrade(url: &str) -> String {
    if (url.contains("googleusercontent.com") || url.contains("ggpht.com")) && url.contains("=w") {
        if let Some(i) = url.rfind("=w") {
            return format!("{}=w360-h360-l90-rj", &url[..i]);
        }
    }
    url.to_string()
}

fn thumb(v: &Value) -> Option<String> {
    for p in [
        "/thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails",
        "/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails",
        "/thumbnail/croppedSquareThumbnailRenderer/thumbnail/thumbnails",
        "/thumbnail/thumbnails",
        "/foregroundThumbnail/musicThumbnailRenderer/thumbnail/thumbnails",
    ] {
        if let Some(a) = v.pointer(p).and_then(|a| a.as_array()) {
            if let Some(u) = a.last().and_then(|t| t.get("url")).and_then(|u| u.as_str()) {
                return Some(upgrade(u));
            }
        }
    }
    None
}

fn ids(nav: &Value) -> (Option<String>, Option<String>, Option<String>) {
    let s = |p: &str| nav.pointer(p).and_then(|x| x.as_str()).map(String::from);
    let video = s("/watchEndpoint/videoId");
    let playlist = s("/watchEndpoint/playlistId").or_else(|| s("/watchPlaylistEndpoint/playlistId"));
    let browse = s("/browseEndpoint/browseId");
    (video, browse, playlist)
}

fn classify(video: &Option<String>, browse: &Option<String>, playlist: &Option<String>) -> Kind {
    if video.is_some() {
        return Kind::Song;
    }
    match browse.as_deref() {
        Some(b) if b.starts_with("MPRE") => Kind::Album,
        Some(b) if b.starts_with("UC") => Kind::Artist,
        Some(b) if b.starts_with("VL") || b.starts_with("PL") => Kind::Playlist,
        Some(_) => Kind::Other,
        None if playlist.is_some() => Kind::Playlist,
        None => Kind::Other,
    }
}

fn finish(
    title: String,
    subtitle: String,
    thumb: Option<String>,
    nav: &Value,
    duration: String,
) -> Option<Item> {
    if title.is_empty() || title == "Shuffle all" || title == "Play all" {
        return None;
    }
    let (video_id, mut browse_id, playlist_id) = ids(nav);
    let kind = classify(&video_id, &browse_id, &playlist_id);
    if kind == Kind::Playlist && browse_id.is_none() {
        browse_id = playlist_id.as_ref().map(|p| format!("VL{p}"));
    }
    if kind == Kind::Other {
        return None;
    }
    let artist = guess_artist(&subtitle);
    Some(Item { kind, title, subtitle, thumb, video_id, browse_id, playlist_id, duration, artist, liked: false, set_video_id: None, raw: None, sp_uri: None, album: String::new(), added: String::new() })
}

pub fn parse_item(v: &Value) -> Option<(Item, bool)> {
    if let Some(r) = v.get("musicTwoRowItemRenderer") {
        let title = first_run(r.get("title")?);
        let subtitle = runs(r.get("subtitle").unwrap_or(&Value::Null)).join("");
        let mut nav = r.get("navigationEndpoint").cloned().unwrap_or(Value::Null);
        if let Some(w) = r.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint") {
            if nav.pointer("/browseEndpoint").is_none() {
                nav = w.clone();
            }
        }
        return finish(title, subtitle, thumb(r), &nav, String::new()).map(|i| (i, false));
    }
    if let Some(r) = v.get("musicResponsiveListItemRenderer") {
        let cols = r.get("flexColumns")?.as_array()?;
        let col = |i: usize| -> Vec<String> {
            cols.get(i)
                .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
                .map(runs)
                .unwrap_or_default()
        };
        let title = col(0).into_iter().next().unwrap_or_default();
        let sub: Vec<String> = (1..cols.len()).map(|i| col(i).join("")).filter(|c| !c.is_empty()).collect();
        let subtitle = sub.join(" \u{2022} ");
        let duration = r
            .pointer("/fixedColumns/0/musicResponsiveListItemFixedColumnRenderer/text")
            .map(first_run)
            .unwrap_or_default();
        let mut nav = r.get("navigationEndpoint").cloned().unwrap_or(Value::Null);
        if let Some(vid) = r.pointer("/playlistItemData/videoId") {
            nav = serde_json::json!({"watchEndpoint": {"videoId": vid}});
        } else if nav.is_null() {
            if let Some(n) = cols
                .first()
                .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs/0/navigationEndpoint"))
            {
                nav = n.clone();
            }
        }
        let liked = json_has(r, "likeStatus", "LIKE");
        let svid = r.pointer("/playlistItemData/playlistSetVideoId").and_then(|x| x.as_str()).map(String::from);
        return finish(title, subtitle, thumb(r), &nav, duration).map(|mut i| {
            i.liked = liked;
            i.set_video_id = svid;
            (i, true)
        });
    }
    None
}

fn items_of(arr: Option<&Value>) -> (Vec<Item>, bool) {
    let mut list = false;
    let items = arr
        .and_then(|a| a.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    parse_item(x).map(|(i, l)| {
                        list |= l;
                        i
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    (items, list)
}

pub fn shelves(v: &Value, out: &mut Vec<Shelf>) {
    match v {
        Value::Object(m) => {
            let mut handled = false;
            for (key, title_ptr) in [
                ("musicCarouselShelfRenderer", "/header/musicCarouselShelfBasicHeaderRenderer/title"),
                ("musicImmersiveCarouselShelfRenderer", "/header/musicCarouselShelfBasicHeaderRenderer/title"),
                ("musicShelfRenderer", "/title"),
                ("musicPlaylistShelfRenderer", "/title"),
                ("gridRenderer", "/header/gridHeaderRenderer/title"),
            ] {
                if let Some(r) = m.get(key) {
                    let title = r.pointer(title_ptr).map(first_run).unwrap_or_default();
                    let (items, list) = items_of(r.get("contents").or_else(|| r.get("items")));
                    if !items.is_empty() {
                        out.push(Shelf { title, items, list });
                    }
                    handled = true;
                }
            }
            if let Some(r) = m.get("itemSectionRenderer") {
                let (items, _) = items_of(r.get("contents"));
                if !items.is_empty() {
                    match out.last_mut() {
                        Some(last) if last.title == "Results" => last.items.extend(items),
                        _ => out.push(Shelf { title: "Results".into(), items, list: true }),
                    }
                } else if let Some(c) = r.get("contents") {
                    shelves(c, out);
                }
                handled = true;
            }
            if let Some(r) = m.get("musicCardShelfRenderer") {
                let mut items = Vec::new();
                let nav = r.get("onTap").cloned().unwrap_or(Value::Null);
                let title = r.get("title").map(first_run).unwrap_or_default();
                let sub = runs(r.get("subtitle").unwrap_or(&Value::Null)).join("");
                if let Some(i) = finish(title, sub, thumb(r), &nav, String::new()) {
                    items.push(i);
                }
                let (more, _) = items_of(r.get("contents"));
                if !items.is_empty() {
                    out.push(Shelf { title: "Top result".into(), items, list: false });
                }
                if !more.is_empty() {
                    out.push(Shelf { title: "Songs".into(), items: more, list: true });
                }
                handled = true;
            }
            if !handled {
                m.values().for_each(|x| shelves(x, out));
            }
        }
        Value::Array(a) => a.iter().for_each(|x| shelves(x, out)),
        _ => {}
    }
}

pub fn continuation(v: &Value) -> Option<String> {
    match v {
        Value::Object(m) => {
            if let Some(t) = m.get("nextContinuationData").and_then(|n| n.get("continuation")).and_then(|c| c.as_str()) {
                return Some(t.to_string());
            }
            if let Some(t) = m
                .get("continuationItemRenderer")
                .and_then(|r| r.pointer("/continuationEndpoint/continuationCommand/token"))
                .and_then(|c| c.as_str())
            {
                return Some(t.to_string());
            }
            m.values().find_map(continuation)
        }
        Value::Array(a) => a.iter().find_map(continuation),
        _ => None,
    }
}

fn header(v: &Value) -> Option<(String, String, Option<String>)> {
    match v {
        Value::Object(m) => {
            for k in [
                "musicResponsiveHeaderRenderer",
                "musicDetailHeaderRenderer",
                "musicImmersiveHeaderRenderer",
                "musicVisualHeaderRenderer",
            ] {
                if let Some(h) = m.get(k) {
                    let title = h.get("title").map(first_run).unwrap_or_default();
                    let sub = runs(h.get("subtitle").unwrap_or(&Value::Null)).join("");
                    return Some((title, sub, thumb(h)));
                }
            }
            m.values().find_map(header)
        }
        Value::Array(a) => a.iter().find_map(header),
        _ => None,
    }
}

pub fn logged_in(v: &Value) -> Option<bool> {
    v.pointer("/responseContext/serviceTrackingParams")?
        .as_array()?
        .iter()
        .filter_map(|s| s.get("params")?.as_array())
        .flatten()
        .find(|p| p.get("key").and_then(|k| k.as_str()) == Some("logged_in"))
        .and_then(|p| p.get("value")?.as_str())
        .map(|v| v == "1")
}

pub fn page(v: &Value) -> PageData {
    let mut p = PageData::default();
    shelves(v, &mut p.shelves);
    if let Some((t, s, th)) = header(v) {
        p.title = t;
        p.subtitle = s;
        p.thumb = th;
    }
    p.continuation = continuation(v);
    p.editable = has_key(v, "musicEditablePlaylistDetailHeaderRenderer");
    p
}

fn has_key(v: &Value, key: &str) -> bool {
    match v {
        Value::Object(m) => m.contains_key(key) || m.values().any(|x| has_key(x, key)),
        Value::Array(a) => a.iter().any(|x| has_key(x, key)),
        _ => false,
    }
}

pub fn suggestions(v: &Value) -> Vec<String> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                if let Some(r) = m.get("searchSuggestionRenderer") {
                    let t = runs(r.get("suggestion").unwrap_or(&Value::Null)).join("");
                    if !t.is_empty() && !out.contains(&t) {
                        out.push(t);
                    }
                    return;
                }
                m.values().for_each(|x| walk(x, out));
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(v, &mut out);
    out.truncate(8);
    out
}

fn video_type(r: &Value) -> &str {
    r.pointer("/navigationEndpoint/watchEndpoint/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType").and_then(|t| t.as_str()).unwrap_or("")
}

fn vid(r: &Value) -> Option<&str> {
    r.get("videoId").and_then(|x| x.as_str())
}

fn pair(w: &Value) -> Vec<&Value> {
    let mut v: Vec<&Value> = w.pointer("/primaryRenderer/playlistPanelVideoRenderer").into_iter().collect();
    v.extend(w.get("counterpart").and_then(|c| c.as_array()).into_iter().flatten().filter_map(|c| c.pointer("/counterpartRenderer/playlistPanelVideoRenderer")));
    v
}

pub fn audio_version(v: &Value, video_id: &str) -> Option<String> {
    match v {
        Value::Object(m) => {
            if let Some(w) = m.get("playlistPanelVideoWrapperRenderer") {
                let rs = pair(w);
                if rs.iter().any(|r| vid(r) == Some(video_id)) {
                    return rs.iter().find(|r| video_type(r) == "MUSIC_VIDEO_TYPE_ATV" && vid(r) != Some(video_id)).and_then(|r| vid(r)).map(String::from);
                }
                return None;
            }
            m.values().find_map(|x| audio_version(x, video_id))
        }
        Value::Array(a) => a.iter().find_map(|x| audio_version(x, video_id)),
        _ => None,
    }
}

pub fn watch_queue(v: &Value, out: &mut Vec<Item>) {
    match v {
        Value::Object(m) => {
            if let Some(w) = m.get("playlistPanelVideoWrapperRenderer") {
                let rs = pair(w);
                if let Some(r) = rs.iter().find(|r| video_type(r) == "MUSIC_VIDEO_TYPE_ATV").or(rs.first()) {
                    watch_queue(&serde_json::json!({ "playlistPanelVideoRenderer": r }), out);
                }
                return;
            }
            if let Some(r) = m.get("playlistPanelVideoRenderer") {
                if let Some(id) = r.get("videoId").and_then(|x| x.as_str()) {
                    let title = r.get("title").map(first_run).unwrap_or_default();
                    let sub = runs(r.get("longBylineText").unwrap_or(&Value::Null)).join("");
                    let dur = r.get("lengthText").map(first_run).unwrap_or_default();
                    let artist = r
                        .get("longBylineText")
                        .map(first_run)
                        .filter(|a| !a.is_empty())
                        .unwrap_or_else(|| guess_artist(&sub));
                    out.push(Item {
                        kind: Kind::Song,
                        title,
                        subtitle: sub,
                        thumb: thumb(r),
                        video_id: Some(id.to_string()),
                        browse_id: None,
                        playlist_id: None,
                        duration: dur,
                        artist,
                        liked: json_has(r, "likeStatus", "LIKE"),
                        set_video_id: None,
                        raw: None,
                        sp_uri: None,
                        album: String::new(),
                        added: String::new(),
                    });
                }
                return;
            }
            m.values().for_each(|x| watch_queue(x, out));
        }
        Value::Array(a) => a.iter().for_each(|x| watch_queue(x, out)),
        _ => {}
    }
}

fn json_has(v: &Value, key: &str, val: &str) -> bool {
    match v {
        Value::Object(m) => m.iter().any(|(k, x)| (k == key && x.as_str() == Some(val)) || json_has(x, key, val)),
        Value::Array(a) => a.iter().any(|x| json_has(x, key, val)),
        _ => false,
    }
}

pub fn continuation_items(v: &Value) -> (Vec<Item>, Option<String>) {
    fn find<'a>(v: &'a Value) -> Option<&'a Value> {
        match v {
            Value::Object(m) => {
                for k in ["musicShelfContinuation", "musicPlaylistShelfContinuation", "gridContinuation"] {
                    if let Some(x) = m.get(k) {
                        return Some(x);
                    }
                }
                if let Some(x) = m.get("appendContinuationItemsAction") {
                    return Some(x);
                }
                m.values().find_map(find)
            }
            Value::Array(a) => a.iter().find_map(find),
            _ => None,
        }
    }
    match find(v) {
        Some(c) => (
            items_of(c.get("contents").or_else(|| c.get("items")).or_else(|| c.get("continuationItems"))).0,
            continuation(c),
        ),
        None => (vec![], None),
    }
}

#[cfg(test)]
mod audio_tests {
    use super::*;
    use serde_json::json;

    fn r(id: &str, ty: &str) -> Value {
        json!({ "playlistPanelVideoRenderer": { "videoId": id, "title": { "runs": [{ "text": id }] },
            "navigationEndpoint": { "watchEndpoint": { "watchEndpointMusicSupportedConfigs": { "watchEndpointMusicConfig": { "musicVideoType": ty } } } } } })
    }

    #[test]
    fn finds_the_song_of_a_music_video() {
        let v = json!({ "contents": [
            { "playlistPanelVideoWrapperRenderer": {
                "primaryRenderer": r("omv1", "MUSIC_VIDEO_TYPE_OMV"),
                "counterpart": [{ "counterpartRenderer": r("atv1", "MUSIC_VIDEO_TYPE_ATV") }] } },
            r("other", "MUSIC_VIDEO_TYPE_ATV"),
        ] });
        assert_eq!(audio_version(&v, "omv1").as_deref(), Some("atv1"));
        assert_eq!(audio_version(&v, "atv1"), None);
        assert_eq!(audio_version(&v, "other"), None);
        let mut q = Vec::new();
        watch_queue(&v, &mut q);
        let ids: Vec<_> = q.iter().filter_map(|i| i.video_id.as_deref()).collect();
        assert_eq!(ids, ["atv1", "other"]);
    }
}
