use super::*;

impl App {
    pub(in crate::app) fn check_account(&self, ctx: &egui::Context) {
        let Some(c) = self.client.clone() else { return };
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            let mut a = Account::Unknown;
            for wait in [0u64, 2, 5, 15] {
                tokio::time::sleep(Duration::from_secs(wait)).await;
                match crate::login::check(&c).await {
                    Ok(name) => {
                        a = Account::SignedIn(name);
                        break;
                    }
                    Err(e) if e.to_string() == crate::login::SIGNED_OUT => {
                        a = Account::SignedOut;
                        break;
                    }
                    Err(e) => logf!("account check failed: {e:#}"),
                }
            }
            let _ = tx.send(Msg::Account(a));
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn open_login(&mut self) {
        if self.nav.last().map(String::as_str) != Some("login") {
            self.nav.push("login".into());
        }
        self.login.error = None;
    }

    pub(in crate::app) fn submit_login(&mut self, ctx: &egui::Context) {
        let mut pasted = match crate::login::parse(&self.login.text) {
            Ok(p) => p,
            Err(e) => {
                self.login.error = Some(format!("{e:#}"));
                return;
            }
        };
        let au = self.login.auth_user.trim();
        if !au.is_empty() {
            if au.parse::<u8>().is_err() {
                self.login.error = Some("Account index must be a number (0 is the first account signed in to the browser).".into());
                return;
            }
            pasted.auth_user = Some(au.to_string());
        }
        self.login.busy = true;
        self.login.error = None;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        let brand = crate::config::brand_account_id();
        self.rt.spawn(async move {
            let r = async {
                let v = crate::login::verify(pasted, brand).await?;
                crate::login::save(&v.auth).context("signed in, but could not save auth.json")?;
                crate::oauth::sign_out();
                Ok::<_, anyhow::Error>((Client::new(v.auth)?, v.account))
            }
            .await;
            let _ = tx.send(match r {
                Ok((c, name)) => Msg::SignedIn(c, name),
                Err(e) => Msg::LoginFailed(format!("{e:#}")),
            });
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn google_login(&mut self, ctx: &egui::Context) {
        let Some((id, secret)) = self.settings.oauth_client() else {
            self.login.error = Some("No Google OAuth client is set up yet: add its ID and secret in Settings \u{2192} Account.".into());
            return;
        };
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.login.cancel = Some(cancel.clone());
        self.login.busy = true;
        self.login.error = None;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        let brand = crate::config::brand_account_id();
        self.rt.spawn(async move {
            let r = async {
                let http = reqwest::Client::builder().timeout(Duration::from_secs(20)).build()?;
                let dc = crate::oauth::start(&http, &id).await?;
                let _ = tx.send(Msg::DeviceCode(dc.user_code.clone(), dc.verification_url.clone()));
                ctx.request_repaint();
                let Some(tokens) = crate::oauth::wait(&http, &id, &secret, &dc, cancel).await? else {
                    return Ok(None);
                };
                let client = Client::with_oauth(crate::oauth::Session::new(tokens.clone()), brand)?;
                let name = crate::login::check(&client).await.map_err(|e| {
                    if e.to_string() == crate::login::SIGNED_OUT {
                        anyhow::anyhow!(
                            "Google approved the sign-in, but YouTube Music did not accept the token. \
                             Use \"Other ways to sign in\" below instead."
                        )
                    } else {
                        e
                    }
                })?;
                tokens.save().context("signed in, but could not save oauth.json")?;
                Ok::<_, anyhow::Error>(Some((client, name)))
            }
            .await;
            let msg = match r {
                Ok(Some((c, name))) => Msg::SignedIn(c, name),
                Ok(None) => return,
                Err(e) => Msg::LoginFailed(format!("{e:#}")),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    pub(in crate::app) fn cancel_login(&mut self) {
        if let Some(c) = self.login.cancel.take() {
            c.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.login.google = None;
        self.login.busy = false;
    }

    pub(in crate::app) fn sign_out_google(&mut self, ctx: &egui::Context) {
        crate::oauth::sign_out();
        match Auth::load().and_then(Client::new) {
            Ok(c) => {
                self.client = Some(c);
                self.auth_error = None;
            }
            Err(e) => {
                self.client = None;
                self.auth_error = Some(format!("{e:#}"));
            }
        }
        self.account = Account::Unknown;
        self.pages.clear();
        self.nav.clear();
        self.check_account(ctx);
        self.go("home", self.home_src(), ctx);
        self.toast("Signed out of Google");
    }
}
