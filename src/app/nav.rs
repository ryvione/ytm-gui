use super::*;

impl App {
    pub(in crate::app) fn fetch_suggestions(&mut self, q: String, ctx: &egui::Context) {
        if self.settings.spotify_mode {
            let Some(sp) = self.spotify.clone() else { return };
            self.suggest_for = q.clone();
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            self.rt.spawn(async move {
                if let Ok(s) = sp.suggestions(&q).await {
                    let _ = tx.send(Msg::Suggestions(q, s));
                    ctx.request_repaint();
                }
            });
            return;
        }
        let Some(c) = self.client.clone() else { return };
        self.suggest_for = q.clone();
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            if let Ok(v) = c.search_suggestions(&q).await {
                let _ = tx.send(Msg::Suggestions(q, parse::suggestions(&v)));
                ctx.request_repaint();
            }
        });
    }

    pub(in crate::app) fn remember_search(&mut self, q: &str) {
        let r = &mut self.settings.recent_searches;
        r.retain(|x| !x.eq_ignore_ascii_case(q));
        r.insert(0, q.to_string());
        r.truncate(10);
        self.settings.save();
    }

    pub(in crate::app) fn go(&mut self, key: &str, src: Source, ctx: &egui::Context) {
        if let (true, Source::Search(q, _)) = (self.settings.spotify_mode, &src) {
            let q = q.clone();
            return self.go(&format!("spsearch:{q}"), Source::Browse(format!("sp:search:{q}")), ctx);
        }
        let searched = match &src {
            Source::Search(q, _) => Some(q.clone()),
            Source::Browse(id) => id.strip_prefix("sp:search:").map(String::from),
        };
        if let Some(q) = searched {
            self.remember_search(&q);
            self.search_open = false;
        }
        if self.nav.last().map(|k| k.as_str()) != Some(key) {
            if key.starts_with("lib:") && self.nav.last().is_some_and(|k| k.starts_with("lib:")) {
                self.nav.pop();
            }
            self.nav.push(key.to_string());
        }
        self.sources.insert(key.to_string(), src.clone());
        if self.pages.get(key).is_some_and(|s| s.data.is_some() || s.loading) {
            return;
        }
        self.fetch(key, src, ctx);
    }

    pub(in crate::app) fn load_more(&mut self, key: String, token: String) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        if token.starts_with(crate::spotify::MORE) {
            let Some(sp) = self.spotify.clone() else { return };
            self.rt.spawn(async move {
                let r = sp.more(&token).await.map_err(|e| format!("{e:#}"));
                let _ = tx.send(Msg::PageMore(key, token, r));
                ctx.request_repaint();
            });
        } else {
            let Some(client) = self.client.clone() else { return };
            self.rt.spawn(async move {
                let r = load_more(&client, &token).await.map_err(|e| format!("{e:#}"));
                let _ = tx.send(Msg::PageMore(key, token, r));
                ctx.request_repaint();
            });
        }
    }

    pub(in crate::app) fn fetch(&mut self, key: &str, src: Source, ctx: &egui::Context) {
        if let Source::Browse(id) = &src {
            if id.starts_with(crate::spotify::PREFIX) {
                self.fetch_spotify(key, id.clone(), ctx);
                return;
            }
        }
        let Some(client) = self.client.clone() else { return };
        self.pages.insert(key.to_string(), Slot { loading: true, ..Default::default() });
        let (tx, ctx, key) = (self.tx.clone(), ctx.clone(), key.to_string());
        self.rt.spawn(async move {
            let res = load_page(&client, &src).await.map_err(|e| format!("{e:#}"));
            let _ = tx.send(Msg::Page(key, res));
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn open(&mut self, item: &Item, ctx: &egui::Context) {
        if let Some(b) = &item.browse_id {
            self.go(&format!("detail:{b}"), Source::Browse(b.clone()), ctx);
        }
    }
}
