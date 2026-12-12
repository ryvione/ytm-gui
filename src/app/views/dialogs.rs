use super::*;

impl App {
    pub(in crate::app) fn dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let mut done = false;
        let mut submit = false;
        let frame = egui::Frame::new().shadow(egui::Shadow { offset: [0, 8], blur: 32, spread: 0, color: Color32::from_black_alpha(140) }).fill(Color32::from_rgb(40, 40, 40)).corner_radius(12.0).inner_margin(24);
        let m = egui::Modal::new(egui::Id::unique("dialog")).backdrop_color(Color32::from_black_alpha(150)).frame(frame).show(ctx, |ui| {
            ui.set_width(420.0);
            let field = |ui: &mut egui::Ui, text: &mut String, hint: &str, multi: bool, focus: &mut bool| {
                let te = if multi { egui::TextEdit::multiline(text).desired_rows(3) } else { egui::TextEdit::singleline(text) };
                let r = egui::Frame::new().fill(Color32::from_rgb(62, 62, 62)).corner_radius(6.0).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                    ui.add(te.hint_text(hint).frame(egui::Frame::NONE).desired_width(f32::INFINITY).font(egui::FontId::proportional(15.0)))
                }).inner;
                if std::mem::take(focus) {
                    r.request_focus();
                }
                r
            };
            let (title, ok) = match &mut d {
                Dialog::Create { name, desc, privacy, songs, focus } => {
                    let t = if songs.is_empty() { "Create playlist" } else { "Save to new playlist" };
                    ui.label(RichText::new(t).size(21.0).strong().color(Color32::WHITE));
                    ui.add_space(14.0);
                    let r = field(ui, name, "Name", false, focus);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit = true;
                    }
                    ui.add_space(8.0);
                    field(ui, desc, "Add an optional description", true, &mut false);
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        for (i, (label, _)) in PRIVACY.iter().enumerate() {
                            if pill(ui, label, *privacy == i, Color32::WHITE).clicked() {
                                *privacy = i;
                            }
                        }
                    });
                    ("Create", !name.trim().is_empty())
                }
                Dialog::Rename { name, focus, .. } => {
                    ui.label(RichText::new("Rename playlist").size(21.0).strong().color(Color32::WHITE));
                    ui.add_space(14.0);
                    let r = field(ui, name, "Name", false, focus);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit = true;
                    }
                    ("Save", !name.trim().is_empty())
                }
                Dialog::Delete { name, .. } => {
                    ui.label(RichText::new("Delete playlist?").size(21.0).strong().color(Color32::WHITE));
                    ui.add_space(10.0);
                    ui.label(RichText::new(format!("\"{name}\" will be deleted from your YouTube Music library. This can't be undone.")).size(14.5).color(DIM));
                    ("Delete", true)
                }
            };
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    let danger = matches!(d, Dialog::Delete { .. });
                    let (fill, fg) = if danger { (Color32::from_rgb(233, 20, 41), Color32::WHITE) } else { (Color32::WHITE, Color32::BLACK) };
                    let b = egui::Button::new(RichText::new(title).strong().color(fg)).fill(fill).corner_radius(18.0).min_size(Vec2::new(96.0, 36.0));
                    if ui.add_enabled(ok, b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        submit = true;
                    }
                    if ui.add(egui::Button::new(RichText::new("Cancel").strong()).frame(false).min_size(Vec2::new(80.0, 36.0))).clicked() {
                        done = true;
                    }
                });
            });
            ok
        });
        if m.should_close() {
            done = true;
        }
        if submit && m.inner {
            match d {
                Dialog::Create { name, desc, privacy, songs, .. } => self.create_playlist(name.trim().to_string(), desc.trim().to_string(), PRIVACY[privacy].1, songs, ctx),
                Dialog::Rename { pid, name, .. } => self.rename_playlist(pid, name.trim().to_string(), ctx),
                Dialog::Delete { pid, name } => self.delete_playlist(pid, name, ctx),
            }
            return;
        }
        if !done {
            self.dialog = Some(d);
        }
    }
}
