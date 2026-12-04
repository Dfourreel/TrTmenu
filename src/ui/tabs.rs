use super::{style::glyph, widgets, Palette};
use crate::{
    app::Tab,
    config::{Config, Slot},
};
use eframe::egui::{self, Ui};

#[derive(Default)]
pub struct Outcome {
    pub chosen: Option<Tab>,
    pub create: bool,
    pub save: bool,
}

pub fn id(slot: Slot) -> egui::Id {
    egui::Id::new(("onglet", slot))
}

pub fn movable(ui: &mut Ui, cfg: &mut Config, current: Tab, p: &Palette) -> Outcome {
    let mut outcome = Outcome::default();
    let mut moved = None;
    let mut dragged = None;
    let mut centers = Vec::new();
    egui::ScrollArea::horizontal()
        .id_salt("onglets")
        .drag_to_scroll(false)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                for (index, slot) in cfg.order.iter().copied().enumerate() {
                    let name = match slot {
                        Slot::Desktop => "Bureau",
                        Slot::Apps => "Applications",
                        Slot::Custom(i) => match cfg.tabs.get(i) {
                            Some(tab) if !tab.name.is_empty() => tab.name.as_str(),
                            _ => "…",
                        },
                    };
                    let tab = Tab::from(slot);
                    let response = widgets::movable_tab(ui, id(slot), current == tab, name, p);
                    centers.push(response.rect.center().x);
                    if response.clicked() {
                        outcome.chosen = Some(tab);
                    }
                    if response.dragged() {
                        dragged = response.interact_pointer_pos().map(|at| (slot, index, at.x));
                    }
                    outcome.save |= response.drag_stopped();
                    response
                        .on_hover_text("Glisse pour déplacer. Le premier s'ouvre en premier.")
                        .context_menu(|ui| {
                            let choices = [
                                ("Mettre en premier", 0),
                                ("Vers la gauche", index.saturating_sub(1)),
                                ("Vers la droite", index + 1),
                            ];
                            for (label, to) in choices {
                                if ui.button(label).clicked() {
                                    moved = Some((slot, to));
                                    ui.close_menu();
                                }
                            }
                        });
                }
                outcome.create =
                    widgets::icon_tab(ui, egui::Id::new("nouvel_onglet"), false, glyph::ADD, p)
                        .on_hover_text("Nouvel onglet")
                        .clicked();
            });
        });
    if let Some((slot, from, x)) = dragged {
        let left = centers.iter().take(from).position(|c| x < *c);
        let right = centers.iter().enumerate().skip(from + 1).rev().find(|(_, c)| x > **c);
        if let Some(to) = left.or(right.map(|(i, _)| i)) {
            cfg.move_slot(slot, to);
            ui.ctx().request_repaint();
        }
    }
    if let Some((slot, to)) = moved {
        cfg.move_slot(slot, to);
        outcome.save = true;
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, Event, Modifiers, PointerButton, Pos2, RawInput, Rect};

    fn frame(ctx: &egui::Context, cfg: &mut Config, time: f64, events: Vec<Event>) -> Outcome {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(700.0, 500.0))),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut result = Outcome::default();
        if time == 0.0 {
            crate::ui::install_fonts(ctx);
        }
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let palette = Palette::of(cfg);
                result = movable(ui, cfg, Tab::Desktop, &palette);
            });
        });
        result
    }

    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
    }

    #[test]
    fn dragging_a_tab_to_the_front_and_back() {
        let ctx = egui::Context::default();
        let mut cfg = Config::default();
        frame(&ctx, &mut cfg, 0.0, vec![]);
        let mut time = 0.0;
        for (grabbed, edge, expected) in [
            (Slot::Custom(0), 1.0, [Slot::Custom(0), Slot::Desktop, Slot::Apps]),
            (Slot::Custom(0), 600.0, [Slot::Desktop, Slot::Apps, Slot::Custom(0)]),
        ] {
            let start = ctx.read_response(id(grabbed)).unwrap().rect.center();
            let end = pos2(edge, start.y);
            let mut saved = false;
            let steps = [
                vec![Event::PointerMoved(start)],
                vec![button(start, true)],
                vec![Event::PointerMoved(start + egui::vec2(12.0, 0.0))],
                vec![Event::PointerMoved(end)],
                vec![Event::PointerMoved(end)],
                vec![button(end, false)],
                vec![],
            ];
            for events in steps {
                time += 0.2;
                saved |= frame(&ctx, &mut cfg, time, events).save;
            }
            assert_eq!(cfg.order, expected);
            assert!(saved);
        }
    }

    #[test]
    fn a_simple_click_selects_without_moving() {
        let ctx = egui::Context::default();
        let mut cfg = Config::default();
        frame(&ctx, &mut cfg, 0.0, vec![]);
        let at = ctx.read_response(id(Slot::Apps)).unwrap().rect.center();
        frame(&ctx, &mut cfg, 0.1, vec![Event::PointerMoved(at)]);
        frame(&ctx, &mut cfg, 0.2, vec![button(at, true)]);
        let outcome = frame(&ctx, &mut cfg, 0.25, vec![button(at, false)]);
        assert_eq!(outcome.chosen, Some(Tab::Apps));
        assert_eq!(cfg.order, Config::default().order);
    }
}
