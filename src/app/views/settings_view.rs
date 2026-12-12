use super::*;

impl App {
    pub(in crate::app) fn settings_ui(&mut self, ui: &mut egui::Ui) {
        use crate::lyrics::Provider;
        let before = self.settings.clone();
        let mut open_login = false;
        let mut show_help = false;
        let mut sign_out = false;
        let (mut sp_connect, mut sp_disconnect) = (false, false);
        let mut sp_mode = self.settings.spotify_mode;
        let is_google = self.client.as_ref().is_some_and(|c| c.is_google());
        let (name, status) = match &self.account {
            Account::SignedIn(n) => (
                n.clone().unwrap_or_else(|| "Signed in".into()),
                if is_google { "Signed in with Google" } else { "Signed in with a browser cookie (shared with the ytm CLI)" },
            ),
            Account::SignedOut => ("Signed out".to_string(), "Your login expired. Sign in again to see your library."),
            Account::Unknown => (
                if self.client.is_some() { "Checking\u{2026}".to_string() } else { "Not signed in".to_string() },
                "",
            ),
        };
        let used_mb = self.cache.used_bytes() as f64 / 1048576.0;
        let mut clear_cache = false;
        let mut reload_lyrics = false;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let w = (ui.available_width() - 16.0).min(840.0);
            ui.set_max_width(w);
            ui.add_space(8.0);
            ui.label(RichText::new("Settings").size(32.0).strong().color(Color32::WHITE));
            ui.add_space(22.0);

            section(ui, "Account", |ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    avatar(ui, if self.account == Account::SignedOut { "?" } else { &name }, 56.0);
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.add_space(8.0);
                        ui.label(RichText::new(&name).size(18.0).strong().color(Color32::WHITE));
                        ui.label(RichText::new(status).size(12.5).color(DIM));
                    });
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if is_google && pill(ui, "Sign out", false, Color32::WHITE).clicked() {
                            sign_out = true;
                        }
                        let label = if self.account == Account::SignedOut || self.client.is_none() { "Sign in" } else { "Switch account" };
                        if ui.add(egui::Button::new(RichText::new(label).strong().color(Color32::BLACK)).fill(Color32::WHITE).corner_radius(16.0).min_size(Vec2::new(0.0, 32.0))).clicked() {
                            open_login = true;
                        }
                    });
                });
                ui.add_space(8.0);
                divider(ui);
                let s = &mut self.settings;
                egui::CollapsingHeader::new(RichText::new("Google sign-in setup").size(15.0).color(Color32::WHITE))
                    .id_salt("oauth_setup")
                    .default_open(s.oauth_client_id.is_empty() && crate::oauth::DEFAULT_CLIENT_ID.is_empty())
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "Needed for \"Continue with Google\". In Google Cloud Console: enable YouTube Data API v3, add yourself as a \
                                     test user on the OAuth consent screen, then create an OAuth client ID of type \"TVs and Limited Input \
                                     devices\". Leave empty to use the built-in client.",
                                )
                                .size(12.5)
                                .color(DIM),
                            )
                            .wrap(),
                        );
                        ui.add_space(8.0);
                        let fw = (ui.available_width() - 120.0).clamp(160.0, 420.0);
                        egui::Grid::new("oauth_grid").num_columns(2).spacing([14.0, 10.0]).show(ui, |ui| {
                            ui.label(RichText::new("Client ID").color(Color32::WHITE));
                            ui.add(egui::TextEdit::singleline(&mut s.oauth_client_id).hint_text("\u{2026}.apps.googleusercontent.com").desired_width(fw).margin(egui::Margin::symmetric(8, 6)));
                            ui.end_row();
                            ui.label(RichText::new("Client secret").color(Color32::WHITE));
                            ui.add(egui::TextEdit::singleline(&mut s.oauth_client_secret).password(true).desired_width(fw).margin(egui::Margin::symmetric(8, 6)));
                            ui.end_row();
                        });
                        ui.add_space(8.0);
                    });
                ui.add_space(4.0);
            });

            section(ui, "Spotify", |ui| {
                let connected = self.spotify.is_some();
                setting_row(
                    ui,
                    "Spotify account",
                    if self.spotify_busy {
                        "Finish signing in in your browser\u{2026}"
                    } else if connected {
                        "Connected. Your Spotify library, mixes and search are available."
                    } else {
                        "Sign in through your browser to browse your Spotify library, Daily Mixes and Made For You."
                    },
                    |ui| {
                        if connected {
                            if ui.button("Disconnect").clicked() {
                                sp_disconnect = true;
                            }
                        } else if ui.add_enabled(!self.spotify_busy, egui::Button::new("Connect")).clicked() {
                            sp_connect = true;
                        }
                    },
                );
                divider(ui);
                setting_row(
                    ui,
                    "Use Spotify",
                    "Show Spotify's home, library and search instead of YouTube Music's. Songs still play through their YouTube Music match, so cache, lyrics and skipping keep working. \
                     This uses Spotify's private web player API: it isn't allowed by Spotify's terms and can stop working whenever Spotify changes it.",
                    |ui| {
                        toggle(ui, &mut sp_mode);
                    },
                );
            });

            let s = &mut self.settings;
            section(ui, "Appearance", |ui| {
                setting_block(ui, "Accent colour", "Buttons, the playing track and the header wash.", |ui| {
                    for c in [[255, 0, 0], [255, 120, 40], [240, 196, 40], [30, 215, 96], [0, 200, 190], [80, 150, 255], [150, 95, 255], [255, 90, 170]] {
                        if swatch(ui, Color32::from_rgb(c[0], c[1], c[2]), s.accent == c).clicked() {
                            s.accent = c;
                        }
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new("Custom").size(13.0).color(DIM));
                    ui.color_edit_button_srgb(&mut s.accent);
                });
                divider(ui);
                setting_block(ui, "Interface size", "Scales everything in the window.", |ui| {
                    for (label, v) in [("90%", 0.9), ("100%", 1.0), ("110%", 1.1), ("125%", 1.25), ("150%", 1.5)] {
                        if pill(ui, label, (s.ui_scale - v).abs() < 0.01, Color32::WHITE).clicked() {
                            s.ui_scale = v;
                        }
                    }
                });
            });

            section(ui, "Playback", |ui| {
                setting_row(ui, "Crossfade", "Blends the end of a song into the next one. 0 turns it off.", |ui| {
                    ui.spacing_mut().slider_width = 200.0;
                    ui.add(egui::Slider::new(&mut s.crossfade_secs, 0.0..=12.0).step_by(0.5).fixed_decimals(1).suffix(" s"));
                });
                divider(ui);
                setting_row(ui, "Skip intros", "Jumps over intros and non-music parts (sound effects, talking) that the community marked on a song, using SponsorBlock. Sends the song's video ID to sponsor.ajay.app.", |ui| {
                    toggle(ui, &mut s.skip_intros);
                });
                divider(ui);
                setting_row(ui, "Prefer audio-only versions", "Plays a music video's official audio-only version (the song itself) when YouTube Music has one, so its skits and sound effects aren't there in the first place.", |ui| {
                    toggle(ui, &mut s.prefer_audio);
                });
                divider(ui);
                setting_row(ui, "Song change notifications", "A desktop notification with the artwork when a new song starts while the window is in the background.", |ui| {
                    toggle(ui, &mut s.notify_track_change);
                });
                divider(ui);
                setting_row(ui, "Keyboard shortcuts", "Space, arrows, L for lyrics, Q for queue. Press ? anywhere to see them all.", |ui| {
                    if pill(ui, "Show shortcuts", false, Color32::WHITE).clicked() {
                        show_help = true;
                    }
                });
            });

            section(ui, "Lyrics", |ui| {
                setting_row(ui, "Source", "Best available asks Spicy Lyrics, Musixmatch, YouTube Music and LRCLIB at once and keeps the most precise (word-synced, then line-synced); Genius fills in plain lyrics when none of them has any.", |ui| {
                    egui::ComboBox::from_id_salt("lyr_prov").width(250.0).selected_text(s.lyrics_provider.label()).show_ui(ui, |ui| {
                        for p in Provider::ALL {
                            ui.selectable_value(&mut s.lyrics_provider, p, p.label());
                        }
                    });
                });
                divider(ui);
                let key_field = |ui: &mut egui::Ui, v: &mut String, hint: &str| {
                    let te = egui::TextEdit::singleline(v).password(true).hint_text(hint).background_color(Color32::from_rgb(42, 42, 42)).margin(egui::Margin::symmetric(10, 8)).align(egui::Align2::LEFT_CENTER);
                    ui.add_sized(Vec2::new(240.0, 34.0), te)
                };
                setting_row(ui, "Spicy Lyrics key", "Word-synced community and Apple Music lyrics. Create an application at developers.spicylyrics.org and paste its secret key (sl_sk_...).", |ui| {
                    if key_field(ui, &mut s.spicy_key, "sl_sk_...").lost_focus() {
                        reload_lyrics = true;
                    }
                });
                divider(ui);
                setting_row(ui, "Musixmatch token", "Word-synced lyrics from Musixmatch. Needs the user token of your own signed-in Musixmatch session (the 'usertoken' parameter of its requests); anonymous access only gets decoy lyrics.", |ui| {
                    if key_field(ui, &mut s.musixmatch_token, "usertoken").lost_focus() {
                        reload_lyrics = true;
                    }
                });
                divider(ui);
                setting_row(ui, "Text size", "", |ui| {
                    ui.spacing_mut().slider_width = 200.0;
                    ui.add(egui::Slider::new(&mut s.lyrics_size, 14.0..=32.0).step_by(1.0).fixed_decimals(0).suffix(" pt"));
                });
                divider(ui);
                setting_row(ui, "Reload lyrics", "Fetch lyrics again for every song.", |ui| {
                    if pill(ui, "Reload", false, Color32::WHITE).clicked() {
                        reload_lyrics = true;
                    }
                });
            });

            section(ui, "Offline cache", |ui| {
                setting_row(ui, "Storage", &format!("Songs you play often are kept on disk so they start instantly and work offline. Using {used_mb:.0} MB of {} MB.", s.cache_mb), |ui| {
                    if pill(ui, "Clear", false, Color32::WHITE).clicked() {
                        clear_cache = true;
                    }
                    let (r, _) = ui.allocate_exact_size(Vec2::new(160.0, 6.0), Sense::hover());
                    let f = (used_mb / s.cache_mb.max(1) as f64).clamp(0.0, 1.0) as f32;
                    ui.painter().rect_filled(r, 3.0, Color32::from_white_alpha(40));
                    ui.painter().rect_filled(egui::Rect::from_min_size(r.min, Vec2::new(r.width() * f, r.height())), 3.0, Color32::WHITE);
                });
                divider(ui);
                setting_row(ui, "Maximum size", "", |ui| {
                    ui.spacing_mut().slider_width = 200.0;
                    ui.add(egui::Slider::new(&mut s.cache_mb, 128..=20480).logarithmic(true).suffix(" MB"));
                });
                divider(ui);
                setting_row(ui, "Keep a song after", "Number of plays before a song is saved.", |ui| {
                    ui.spacing_mut().slider_width = 200.0;
                    ui.add(egui::Slider::new(&mut s.cache_plays, 1..=10).suffix(" plays"));
                });
            });

            section(ui, "Discord", |ui| {
                setting_row(ui, "Show what I'm listening to", "Rich Presence. Needs the Discord desktop app running.", |ui| {
                    toggle(ui, &mut s.discord_enabled);
                });
                ui.add_enabled_ui(s.discord_enabled, |ui| {
                    divider(ui);
                    setting_row(ui, "Album art", "", |ui| {
                        toggle(ui, &mut s.discord_artwork);
                    });
                    divider(ui);
                    setting_row(ui, "\"Listen\" button", "Lets friends open the song.", |ui| {
                        toggle(ui, &mut s.discord_buttons);
                    });
                    divider(ui);
                    setting_row(ui, "Application ID", "Leave empty to use the ytm CLI's app.", |ui| {
                        ui.add(egui::TextEdit::singleline(&mut s.discord_client_id).hint_text("default").desired_width(220.0));
                    });
                });
            });

            section(ui, "About", |ui| {
                setting_row(ui, "ytm-gui", concat!("Version ", env!("CARGO_PKG_VERSION"), ". Unofficial client, not affiliated with YouTube or Google."), |_| {});
                divider(ui);
                setting_row(ui, "Files", "Settings, login and session live in ~/.config; cache and log in ~/.cache/ytm-gui.", |ui| {
                    if pill(ui, "Open log folder", false, Color32::WHITE).clicked() {
                        if let Some(d) = dirs::cache_dir() {
                            open_url(&d.join("ytm-gui").to_string_lossy());
                        }
                    }
                    if pill(ui, "Open config folder", false, Color32::WHITE).clicked() {
                        open_url(&crate::config::config_dir().to_string_lossy());
                    }
                });
            });
        });
        if clear_cache {
            self.cache.clear();
        }
        if reload_lyrics {
            self.lyrics.clear();
        }
        if self.settings.accent != before.accent {
            let a = self.settings.accent_rgb();
            ui.ctx().all_styles_mut(|st| st.visuals.selection.bg_fill = Color32::from_rgb(a[0], a[1], a[2]));
        }
        if (self.settings.cache_mb, self.settings.cache_plays) != (before.cache_mb, before.cache_plays) {
            self.cache.configure(self.settings.cache_mb, self.settings.cache_plays);
        }
        if self.settings.lyrics_provider != before.lyrics_provider {
            self.lyrics.clear();
        }
        if self.settings.discord_client_id != before.discord_client_id {
            self.discord.send(crate::discord::Cmd::Configure(self.settings.discord_client_id.clone()));
            self.rpc_sent = None;
        }
        if self.settings.discord_enabled != before.discord_enabled || self.settings.discord_artwork != before.discord_artwork || self.settings.discord_buttons != before.discord_buttons {
            self.rpc_sent = None;
        }
        if !ui.ctx().input(|i| i.pointer.any_down()) && (self.settings.ui_scale - self.applied_scale).abs() > 0.001 {
            ui.ctx().set_zoom_factor(self.settings.ui_scale);
            self.applied_scale = self.settings.ui_scale;
        }
        if serde_json::to_string(&self.settings).ok() != serde_json::to_string(&before).ok() {
            self.settings.save();
        }
        if show_help {
            self.show_help = true;
        }
        if open_login {
            self.open_login();
        }
        if sign_out {
            let ctx = ui.ctx().clone();
            self.sign_out_google(&ctx);
        }
        if sp_connect {
            self.spotify_login();
        }
        if sp_disconnect {
            crate::spotify::Spotify::sign_out();
            self.spotify = None;
            self.pages.retain(|k, _| !k.starts_with("sp") && !k.starts_with("detail:sp:") && k != "home");
            self.toast("Disconnected from Spotify");
        }
        if sp_mode != self.settings.spotify_mode {
            self.set_spotify_mode(sp_mode);
        }
    }
}
