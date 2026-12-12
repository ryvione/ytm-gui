use super::*;

impl App {
    pub(in crate::app) fn lib_task<F>(&mut self, ctx: &egui::Context, fut: impl FnOnce(Client) -> F + Send + 'static)
    where
        F: std::future::Future<Output = Result<Msg, String>> + Send + 'static,
    {
        let Some(c) = self.client.clone() else { return };
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            let m = fut(c).await.unwrap_or_else(Msg::Toast);
            let _ = tx.send(m);
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn create_playlist(&mut self, name: String, desc: String, privacy: &'static str, songs: Vec<String>, ctx: &egui::Context) {
        self.lib_task(ctx, move |c| async move {
            let id = c.create_playlist(&name, &desc, privacy, &songs).await.map_err(|e| format!("Could not create the playlist: {e:#}"))?;
            Ok(Msg::LibDone {
                toast: if songs.is_empty() { format!("Created \"{name}\"") } else { format!("Saved to new playlist \"{name}\"") },
                refresh: vec!["lib:playlists".into()],
                open: songs.is_empty().then(|| format!("VL{id}")),
                back: false,
            })
        });
    }

    pub(in crate::app) fn rename_playlist(&mut self, pid: String, name: String, ctx: &egui::Context) {
        self.lib_task(ctx, move |c| async move {
            c.edit_playlist(&pid, serde_json::json!([{ "action": "ACTION_SET_PLAYLIST_NAME", "playlistName": name }]))
                .await
                .map_err(|e| format!("Could not rename: {e:#}"))?;
            Ok(Msg::LibDone { toast: format!("Renamed to \"{name}\""), refresh: vec!["lib:playlists".into(), format!("detail:VL{pid}")], open: None, back: false })
        });
    }

    pub(in crate::app) fn delete_playlist(&mut self, pid: String, name: String, ctx: &egui::Context) {
        self.lib_task(ctx, move |c| async move {
            c.delete_playlist(&pid).await.map_err(|e| format!("Could not delete: {e:#}"))?;
            Ok(Msg::LibDone { toast: format!("Deleted \"{name}\""), refresh: vec!["lib:playlists".into()], open: None, back: true })
        });
    }

    pub(in crate::app) fn remove_from_playlist(&mut self, pid: String, key: String, item: &Item, ctx: &egui::Context) {
        let Some(svid) = item.set_video_id.clone() else { return };
        if let Some(d) = self.pages.get_mut(&key).and_then(|s| s.data.as_mut()) {
            for sh in &mut d.shelves {
                sh.items.retain(|i| i.set_video_id.as_deref() != Some(svid.as_str()));
            }
        }
        let title = item.title.clone();
        if pid.starts_with("spotify:playlist:") {
            self.sp_edit(key, move |sp| async move {
                sp.remove_from_playlist(&pid, &[svid]).await.map(|()| format!("Removed \"{title}\" from the playlist"))
            });
            return;
        }
        let Some(vid) = item.video_id.clone() else { return };
        self.lib_task(ctx, move |c| async move {
            c.edit_playlist(&pid, serde_json::json!([{ "action": "ACTION_REMOVE_VIDEO", "setVideoId": svid, "removedVideoId": vid }]))
                .await
                .map_err(|e| format!("Could not remove: {e:#}"))?;
            Ok(Msg::Toast(format!("Removed \"{title}\" from the playlist")))
        });
    }

    pub(in crate::app) fn move_in_playlist(&mut self, key: String, shelf: usize, from: usize, to: usize, ctx: &egui::Context) {
        let sp_pid = key.strip_prefix("detail:sp:").filter(|k| k.starts_with("spotify:playlist:")).map(String::from);
        let Some(pid) = key.strip_prefix("detail:VL").map(String::from).or(sp_pid.clone()) else { return };
        let Some(items) = self.pages.get_mut(&key).and_then(|s| s.data.as_mut()).and_then(|d| d.shelves.get_mut(shelf)).map(|s| &mut s.items) else { return };
        if from >= items.len() || to == from || to == from + 1 {
            return;
        }
        let it = items.remove(from);
        let at = if to > from { to - 1 } else { to }.min(items.len());
        items.insert(at, it);
        let Some(moved) = items[at].set_video_id.clone() else { return };
        let succ = items.get(at + 1).and_then(|i| i.set_video_id.clone());
        if sp_pid.is_some() {
            self.sp_edit(key, move |sp| async move { sp.move_in_playlist(&pid, &moved, succ.as_deref()).await.map(|()| "Playlist order saved".to_string()) });
            return;
        }
        let mut action = serde_json::json!({ "action": "ACTION_MOVE_VIDEO_BEFORE", "setVideoId": moved });
        if let Some(sv) = succ {
            action["movedSetVideoIdSuccessor"] = serde_json::json!(sv);
        }
        self.lib_task(ctx, move |c| async move {
            c.edit_playlist(&pid, serde_json::json!([action])).await.map_err(|e| format!("Could not move the song: {e:#}"))?;
            Ok(Msg::Toast("Playlist order saved".into()))
        });
    }

    pub(in crate::app) fn sync_liked_lists(&mut self, item: &Item, liked: bool) {
        let sp = item.sp_uri.as_deref().filter(|u| u.starts_with("spotify:track:"));
        let keys: Vec<String> = match sp {
            Some(_) => vec![format!("detail:{}{}", crate::spotify::PREFIX, crate::spotify::LIKED)],
            None if item.video_id.is_some() => vec!["likes".into(), "detail:VLLM".into(), "lib:songs".into()],
            None => return,
        };
        let same = |i: &Item| match sp {
            Some(u) => i.sp_uri.as_deref() == Some(u),
            None => i.video_id == item.video_id,
        };
        for k in keys {
            let Some(d) = self.pages.get_mut(&k).and_then(|s| s.data.as_mut()) else { continue };
            let Some(shelf) = d.shelves.iter_mut().find(|s| s.list || s.items.iter().any(|i| i.kind == Kind::Song)) else { continue };
            if !liked {
                shelf.items.retain(|i| !same(i));
            } else if !shelf.items.iter().any(same) {
                shelf.items.insert(0, Item { liked: true, set_video_id: None, added: "Just now".into(), ..item.clone() });
            }
        }
    }

    fn sp_edit<F, Fut>(&mut self, key: String, f: F)
    where
        F: FnOnce(std::sync::Arc<crate::spotify::Spotify>) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = anyhow::Result<String>> + Send,
    {
        let Some(sp) = self.spotify.clone() else { return };
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            let msg = match f(sp).await {
                Ok(t) => Msg::Toast(t),
                Err(e) => Msg::LibDone { toast: format!("Couldn't change the playlist: {e:#}"), refresh: vec![key], open: None, back: false },
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn refresh_pages(&mut self, keys: &[String], ctx: &egui::Context) {
        for k in keys {
            let was_open = self.nav.last() == Some(k);
            let shown = self.pages.remove(k).is_some();
            let src = self.sources.get(k).cloned().or_else(|| (k == "lib:playlists").then(|| Source::Browse("FEmusic_liked_playlists".into())));
            if let (Some(src), true) = (src, was_open || shown) {
                self.fetch(k, src, ctx);
            }
        }
    }

    pub(in crate::app) fn rate_item(&mut self, item: &Item, like: bool, ctx: &egui::Context) {
        if let Some(uri) = self.spotify_song(item) {
            self.sp_save(vec![uri], like);
            return;
        }
        let Some(id) = item.video_id.clone() else { return };
        if let Some(q) = self.queue.iter_mut().find(|q| q.video_id.as_deref() == Some(id.as_str())) {
            q.liked = like;
        }
        let it = item.clone();
        self.sync_liked_lists(&it, like);
        if let Some(c) = self.client.clone() {
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            self.rt.spawn(async move {
                let _ = tx.send(match c.rate(&id, like).await {
                    Ok(()) => Msg::Toast(liked_toast(like)),
                    Err(e) => Msg::Toast(format!("Could not update like: {e}")),
                });
                ctx.request_repaint();
            });
        }
    }

    pub(in crate::app) fn toggle_like(&mut self, ctx: &egui::Context) {
        if let Some((uri, liked)) = self.queue.get(self.qpos).and_then(|i| Some((self.spotify_song(i)?, i.liked))) {
            self.sp_save(vec![uri], !liked);
            return;
        }
        let Some(item) = self.queue.get_mut(self.qpos) else { return };
        let Some(id) = item.video_id.clone() else { return };
        item.liked = !item.liked;
        let like = item.liked;
        let it = item.clone();
        self.sync_liked_lists(&it, like);
        self.dirty = true;
        if let Some(c) = self.client.clone() {
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            self.rt.spawn(async move {
                match c.rate(&id, like).await {
                    Ok(()) => {
                        let _ = tx.send(Msg::Toast(liked_toast(like)));
                    }
                    Err(e) => {
                        let _ = tx.send(Msg::LikeResult(id, !like));
                        let _ = tx.send(Msg::Toast(format!("Could not update like: {e}")));
                    }
                }
                ctx.request_repaint();
            });
        }
    }

    pub(in crate::app) fn add_to_playlist(&mut self, playlist: String, name: String, ctx: &egui::Context) {
        if playlist.starts_with("spotify:playlist:") {
            let target = self.add_target.take().or_else(|| self.queue.get(self.qpos).cloned());
            if let (Some(uri), Some(sp)) = (target.and_then(|i| i.sp_uri), self.spotify.clone()) {
                let (tx, ctx) = (self.tx.clone(), ctx.clone());
                self.rt.spawn(async move {
                    let m = match sp.add_to_playlist(&playlist, &[uri]).await {
                        Ok(()) => format!("Added to {name}"),
                        Err(e) => format!("Could not add to {name}: {e:#}"),
                    };
                    let _ = tx.send(Msg::Toast(m));
                    ctx.request_repaint();
                });
            }
            return;
        }
        let target = self.add_target.take().and_then(|i| i.video_id);
        let Some(id) = target.or_else(|| self.queue.get(self.qpos).and_then(|i| i.video_id.clone())) else { return };
        if let Some(c) = self.client.clone() {
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            self.rt.spawn(async move {
                let m = match c.add_to_playlist(&playlist, &id).await {
                    Ok(()) => format!("Saved to {name}"),
                    Err(e) => format!("Could not save: {e}"),
                };
                let _ = tx.send(Msg::Toast(m));
                ctx.request_repaint();
            });
        }
    }
}

fn liked_toast(like: bool) -> String {
    if like { "Added to Liked music" } else { "Removed from Liked music" }.into()
}
