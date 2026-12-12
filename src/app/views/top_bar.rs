use super::*;

impl App {
    pub(in crate::app) fn top_bar(&mut self, root: &mut egui::Ui, fr: &mut Frame) {
        egui::Panel::top("top").exact_size(64.0).frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin { left: 12, right: 16, top: 8, bottom: 8 })).show(root, |ui| {
            let full = ui.max_rect();
            ui.horizontal_centered(|ui| {
                if round_icon(ui, Icon::Back, 34.0, self.nav.len() > 1).on_hover_text("Back").clicked() {
                    fr.back = true;
                }
                ui.add_space(10.0);
                crate::icons::logo(ui, 28.0);
            });
            let search_w = (full.width() - 420.0).clamp(220.0, 480.0);
            let group = egui::Rect::from_center_size(full.center(), Vec2::new(48.0 + 8.0 + search_w, 48.0));
            let home_r = egui::Rect::from_min_size(group.min, Vec2::splat(48.0));
            let home_sel = self.nav.last().is_some_and(|k| k == "home");
            let hr = ui.put(home_r, |ui: &mut egui::Ui| round_icon(ui, Icon::Home, 48.0, true));
            if home_sel {
                ui.painter().circle_stroke(home_r.center(), 24.0, egui::Stroke::new(1.5, Color32::from_gray(90)));
            }
            if hr.on_hover_text("Home").clicked() {
                fr.goto = Some(("home".into(), Source::Browse("FEmusic_home".into())));
            }
            let sr = egui::Rect::from_min_max(egui::pos2(home_r.right() + 8.0, group.top()), group.max);
            let sid = egui::Id::unique("search_box");
            let focused = ui.memory(|m| m.has_focus(sid));
            ui.painter().rect_filled(sr, 24.0, if focused { HOVER } else { ELEVATED });
            if focused {
                ui.painter().rect_stroke(sr, 24.0, egui::Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Inside);
            }
            ui.put(egui::Rect::from_center_size(egui::pos2(sr.left() + 26.0, sr.center().y), Vec2::splat(32.0)), |ui: &mut egui::Ui| icon(ui, Icon::Search, 18.0, focused));
            let te_r = egui::Rect::from_min_max(egui::pos2(sr.left() + 46.0, sr.center().y - 11.0), egui::pos2(sr.right() - 18.0, sr.center().y + 11.0));
            let te = ui.put(
                te_r,
                egui::TextEdit::singleline(&mut self.search_text)
                    .id(sid)
                    .hint_text("What do you want to play?")
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .font(egui::FontId::proportional(15.0))
                    .desired_width(te_r.width()),
            );
            if te.has_focus() {
                self.search_open = true;
            }
            if te.changed() {
                self.suggest_typed = Instant::now();
                self.suggest_sel = None;
            }
            let q_now = self.search_text.trim().to_string();
            let entries: Vec<String> = if q_now.is_empty() { self.settings.recent_searches.clone() } else { self.suggest.clone() };
            if te.has_focus() && !entries.is_empty() {
                let n = entries.len();
                if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                    self.suggest_sel = Some(self.suggest_sel.map_or(0, |s| (s + 1).min(n - 1)));
                }
                if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                    self.suggest_sel = self.suggest_sel.and_then(|s| s.checked_sub(1));
                }
            }
            let mut pick: Option<String> = None;
            if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                pick = match self.suggest_sel.and_then(|i| entries.get(i)) {
                    Some(e) => Some(e.clone()),
                    None if !q_now.is_empty() => Some(q_now.clone()),
                    None => None,
                };
            }
            if self.search_open && !entries.is_empty() && pick.is_none() {
                let mut forget: Option<String> = None;
                let mut clear_all = false;
                let area = egui::Area::new(egui::Id::unique("search_dropdown"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(egui::pos2(sr.left(), sr.bottom() + 6.0))
                    .show(ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style()).fill(Color32::from_rgb(40, 40, 40)).corner_radius(10.0).inner_margin(6).show(ui, |ui| {
                            ui.set_width(sr.width() - 12.0);
                            if q_now.is_empty() {
                                ui.horizontal(|ui| {
                                    ui.add_space(8.0);
                                    ui.label(RichText::new("Recent searches").size(13.0).strong().color(DIM));
                                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                        ui.add_space(6.0);
                                        if ui.add(egui::Label::new(RichText::new("Clear").size(12.5).color(DIM)).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                            clear_all = true;
                                        }
                                    });
                                });
                                ui.add_space(2.0);
                            }
                            for (i, e) in entries.iter().enumerate() {
                                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
                                if resp.hovered() || self.suggest_sel == Some(i) {
                                    ui.painter().rect_filled(rect, 6.0, Color32::from_white_alpha(16));
                                }
                                let ic = if q_now.is_empty() { Icon::Back } else { Icon::Search };
                                ui.put(egui::Rect::from_center_size(egui::pos2(rect.left() + 20.0, rect.center().y), Vec2::splat(28.0)), |ui: &mut egui::Ui| icon(ui, ic, 14.0, false));
                                ui.painter().text(egui::pos2(rect.left() + 42.0, rect.center().y), egui::Align2::LEFT_CENTER, fit(e, rect.width() - 90.0, 15.0), egui::FontId::proportional(15.0), Color32::WHITE);
                                let mut x_hit = false;
                                if q_now.is_empty() && resp.hovered() {
                                    let xr = ui.put(egui::Rect::from_center_size(egui::pos2(rect.right() - 20.0, rect.center().y), Vec2::splat(26.0)), |ui: &mut egui::Ui| icon(ui, Icon::Close, 10.0, false));
                                    if xr.on_hover_text("Remove").clicked() {
                                        forget = Some(e.clone());
                                        x_hit = true;
                                    }
                                }
                                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !x_hit {
                                    pick = Some(e.clone());
                                }
                            }
                        });
                    });
                let outside = ui.input(|i| i.pointer.any_pressed())
                    && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| !area.response.rect.contains(p) && !sr.contains(p));
                if outside || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.search_open = false;
                }
                if let Some(f) = forget {
                    self.settings.recent_searches.retain(|x| *x != f);
                    self.settings.save();
                }
                if clear_all {
                    self.settings.recent_searches.clear();
                    self.settings.save();
                }
            } else if !te.has_focus() && ui.input(|i| i.pointer.any_pressed()) {
                self.search_open = false;
            }
            if let Some(q) = pick {
                self.search_text = q.clone();
                self.search_open = false;
                self.suggest_sel = None;
                ui.memory_mut(|m| m.surrender_focus(sid));
                let (_, f) = FILTERS[self.search_filter];
                fr.goto = Some((format!("search:{q}:{}", self.search_filter), Source::Search(q, f)));
            }
            if ui.input(|i| i.key_pressed(egui::Key::Slash)) && !ui.ctx().egui_wants_keyboard_input() {
                ui.memory_mut(|m| m.request_focus(sid));
            }
            let name = match &self.account {
                Account::SignedIn(Some(n)) => n.clone(),
                _ => String::new(),
            };
            let av_r = egui::Rect::from_center_size(egui::pos2(full.right() - 18.0, full.center().y), Vec2::splat(32.0));
            let av = ui.put(av_r, |ui: &mut egui::Ui| avatar(ui, if name.is_empty() { "?" } else { &name }, 32.0));
            let is_google = self.client.as_ref().is_some_and(|c| c.is_google());
            let signed_out = self.account == Account::SignedOut || self.client.is_none();
            let popup_frame = egui::Frame::popup(ui.style()).fill(Color32::from_rgb(40, 40, 40)).corner_radius(8.0).inner_margin(6);
            egui::Popup::menu(&av).width(270.0).gap(8.0).frame(popup_frame).show(|ui| {
                ui.set_width(258.0);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    avatar(ui, if name.is_empty() { "?" } else { &name }, 40.0);
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.add_space(2.0);
                        ui.label(RichText::new(if name.is_empty() { "Your account" } else { &name }).size(15.0).strong().color(Color32::WHITE));
                        ui.label(RichText::new(match (signed_out, is_google) {
                            (true, _) => "Signed out",
                            (_, true) => "Google account",
                            _ => "Browser cookie",
                        }).size(12.0).color(DIM));
                    });
                });
                ui.add_space(6.0);
                divider(ui);
                ui.add_space(2.0);
                if menu_row(ui, Icon::User, if signed_out { "Sign in" } else { "Switch account" }).clicked() {
                    fr.open_login = true;
                }
                if menu_row(ui, Icon::Gear, "Settings").clicked() {
                    fr.open_settings = true;
                }
                if menu_row(ui, Icon::External, "Open YouTube Music in browser").clicked() {
                    open_url("https://music.youtube.com");
                }
                if is_google {
                    ui.add_space(2.0);
                    divider(ui);
                    ui.add_space(2.0);
                    if menu_row(ui, Icon::SignOut, "Sign out").clicked() {
                        fr.sign_out_google = true;
                    }
                }
            });
        });
    }
}
