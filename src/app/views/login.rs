use super::*;

impl App {
    pub(in crate::app) fn login_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let accent = self.accent();
        let mut submit = false;
        let mut google = false;
        let mut cancel = false;
        let mut close = false;
        let mut to_settings = false;
        let has_google = self.settings.oauth_client().is_some();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let w = ui.available_width().min(460.0);
            ui.add_space(48.0);
            ui.horizontal(|ui| {
                ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.vertical_centered(|ui| {
                        crate::icons::logo(ui, 56.0);
                        ui.add_space(14.0);
                        ui.label(RichText::new("Sign in to YouTube Music").size(30.0).strong().color(Color32::WHITE));
                        ui.add_space(6.0);
                        let why = if self.auth_error.is_some() {
                            "Sign in to see your library, playlists and likes."
                        } else if self.account == Account::SignedOut {
                            "Your login expired. Sign in again to pick up where you left off."
                        } else {
                            "Switch to another account."
                        };
                        ui.label(RichText::new(why).color(DIM).size(15.0));
                    });
                    ui.add_space(28.0);

                    if let Some((code, url)) = self.login.google.clone() {
                        egui::Frame::new().fill(ELEVATED).corner_radius(12.0).inner_margin(20).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new("Enter this code on the Google page that just opened").color(DIM));
                                ui.add_space(10.0);
                                ui.label(RichText::new(&code).size(36.0).strong().monospace().color(Color32::WHITE));
                                ui.label(RichText::new("(already copied to your clipboard)").color(DIM).size(12.0));
                                ui.add_space(14.0);
                                ui.horizontal(|ui| {
                                    ui.add_space(((ui.available_width() - 250.0) / 2.0).max(0.0));
                                    if pill(ui, "Open page again", false, accent).clicked() {
                                        open_url(&url);
                                    }
                                    if pill(ui, "Copy code", false, accent).clicked() {
                                        ctx.copy_text(code.clone());
                                    }
                                });
                                ui.add_space(14.0);
                                ui.horizontal(|ui| {
                                    ui.add_space(((ui.available_width() - 190.0) / 2.0).max(0.0));
                                    ui.spinner();
                                    ui.label(RichText::new("Waiting for you to approve\u{2026}").color(DIM));
                                });
                                ui.add_space(8.0);
                                if ui.link("Cancel").clicked() {
                                    cancel = true;
                                }
                            });
                        });
                    } else {
                        let b = egui::Button::new(RichText::new("Continue with Google").size(16.0).strong().color(Color32::BLACK))
                            .fill(Color32::WHITE)
                            .min_size(Vec2::new(w, 48.0))
                            .corner_radius(24.0);
                        let r = ui.add_enabled(!self.login.busy && has_google, b);
                        if r.clicked() {
                            google = true;
                        }
                        if !has_google {
                            ui.add_space(6.0);
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new("Needs a Google OAuth client.").color(DIM).size(12.5));
                                if ui.link("Set it up in Settings \u{2192} Account").clicked() {
                                    to_settings = true;
                                }
                            });
                        }
                    }

                    if let Some(e) = &self.login.error {
                        ui.add_space(14.0);
                        egui::Frame::new().fill(Color32::from_rgb(60, 20, 20)).corner_radius(8.0).inner_margin(12).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(e).color(Color32::from_rgb(255, 190, 190)));
                        });
                    }

                    ui.add_space(24.0);
                    ui.horizontal(|ui| {
                        let line = |ui: &mut egui::Ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::new((w - 190.0) / 2.0, 12.0), Sense::hover());
                            ui.painter().hline(r.x_range(), r.center().y, egui::Stroke::new(1.0, Color32::from_gray(50)));
                        };
                        line(ui);
                        let t = if self.login.advanced { "Hide other ways to sign in" } else { "Other ways to sign in" };
                        if ui.add(egui::Label::new(RichText::new(t).color(DIM).size(12.5)).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.login.advanced = !self.login.advanced;
                        }
                        line(ui);
                    });

                    if self.login.advanced {
                        ui.add_space(12.0);
                        egui::Frame::new().fill(ELEVATED).corner_radius(12.0).inner_margin(16).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new("Paste browser headers").strong().size(15.0));
                            ui.add_space(6.0);
                            for (n, t) in [
                                ("1", "Sign in on music.youtube.com (a private window is best; close it later without signing out)."),
                                ("2", "F12 \u{2192} Network, filter \"browse\", then click Library."),
                                ("3", "Right-click a POST browse request \u{2192} Copy Request Headers (Firefox) or Copy as cURL (Chrome)."),
                            ] {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(n).strong().color(accent));
                                    ui.label(RichText::new(t).color(DIM).size(13.0));
                                });
                            }
                            ui.add_space(8.0);
                            ui.add_enabled(
                                !self.login.busy,
                                egui::TextEdit::multiline(&mut self.login.text)
                                    .hint_text("Paste request headers, a cURL command, or the cookie\u{2026}")
                                    .font(egui::TextStyle::Monospace)
                                    .desired_rows(6)
                                    .desired_width(f32::INFINITY),
                            );
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Account index").size(13.0));
                                ui.add_enabled(!self.login.busy, egui::TextEdit::singleline(&mut self.login.auth_user).hint_text("auto").desired_width(44.0));
                                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                    if self.login.busy && self.login.google.is_none() {
                                        ui.spinner();
                                    } else if ui.add_enabled(!self.login.text.trim().is_empty() && !self.login.busy, egui::Button::new(RichText::new("Sign in").strong().color(Color32::BLACK)).fill(accent).corner_radius(16.0).min_size(Vec2::new(90.0, 32.0))).clicked() {
                                        submit = true;
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            ui.label(RichText::new("Saved to ~/.config/ytm-player/auth.json, shared with the ytm CLI (previous copy kept as auth.json.bak).").color(DIM).size(11.5));
                        });
                    }

                    if self.client.is_some() && self.nav.len() > 1 {
                        ui.add_space(20.0);
                        ui.vertical_centered(|ui| {
                            if ui.link("Back").clicked() {
                                close = true;
                            }
                        });
                    }
                    ui.add_space(40.0);
                });
            });
        });
        if submit {
            self.submit_login(&ctx);
        }
        if google {
            self.google_login(&ctx);
        }
        if cancel {
            self.cancel_login();
        }
        if close {
            self.cancel_login();
            self.nav.pop();
        }
        if to_settings {
            self.nav.push("settings".into());
        }
    }
}
