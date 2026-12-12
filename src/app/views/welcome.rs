use super::*;

impl App {
    pub(in crate::app) fn welcome_ui(&mut self, ui: &mut egui::Ui) {
        let mut chosen: Option<bool> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(56.0);
            ui.vertical_centered(|ui| {
                crate::icons::logo(ui, 56.0);
                ui.add_space(14.0);
                ui.label(RichText::new("Welcome").size(32.0).strong().color(Color32::WHITE));
                ui.add_space(6.0);
                ui.label(RichText::new("Which library do you want to start with? You can switch any time in Settings.").color(DIM).size(15.0));
            });
            ui.add_space(32.0);
            let card_w = 300.0;
            let gap = 20.0;
            ui.horizontal(|ui| {
                ui.add_space(((ui.available_width() - card_w * 2.0 - gap) / 2.0).max(0.0));
                ui.spacing_mut().item_spacing.x = gap;
                let cards = [
                    (false, "YouTube Music", "Your YouTube Music library, mixes and uploads. Sign in with Google or a browser cookie.", Color32::from_rgb(255, 0, 0)),
                    (true, "Spotify", "Your Spotify library, Daily Mixes and Made For You. Songs play through their YouTube Music match.", Color32::from_rgb(30, 215, 96)),
                ];
                for (spotify, name, desc, color) in cards {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, 190.0), Sense::click());
                    let hover = resp.hovered();
                    let p = ui.painter();
                    p.rect_filled(rect, 12.0, if hover { Color32::from_rgb(44, 44, 44) } else { ELEVATED });
                    if hover {
                        p.rect_stroke(rect, 12.0, egui::Stroke::new(2.0, color), egui::StrokeKind::Inside);
                    }
                    p.circle_filled(egui::pos2(rect.left() + 40.0, rect.top() + 40.0), 16.0, color);
                    p.text(egui::pos2(rect.left() + 24.0, rect.top() + 82.0), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(22.0), Color32::WHITE);
                    let galley = p.layout(desc.to_string(), egui::FontId::proportional(13.5), DIM, card_w - 48.0);
                    p.galley(egui::pos2(rect.left() + 24.0, rect.top() + 104.0), galley, DIM);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        chosen = Some(spotify);
                    }
                }
            });
        });
        if let Some(spotify) = chosen {
            self.choose_service(spotify);
        }
    }
}
