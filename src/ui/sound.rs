use super::{
    style::glyph,
    widgets::{self, Kind},
    Palette,
};
use crate::{
    app::TrtApp,
    audio::AudioDevice,
    config::Source,
    hotkey::{self, Action},
};
use eframe::egui::{self, pos2, vec2, Rect, RichText, Ui};

pub fn page(app: &mut TrtApp, ui: &mut Ui, p: &Palette) {
    egui::ScrollArea::vertical().id_salt("son").auto_shrink(false).show(ui, |ui| {
        ui.set_width(ui.available_width() - 10.0);
        ui.horizontal(|ui| {
            let label =
                if app.audio.active() { "Arrêter le retour son" } else { "Activer le retour son" };
            if widgets::icon_text_button(ui, Some(glyph::MICROPHONE), label, Kind::Primary, p).clicked() {
                app.toggle_audio();
            }
            shortcut(app, ui, Action::Audio, "Touche", p);
            if widgets::icon_text_button(ui, Some(glyph::REFRESH), "Actualiser", Kind::Normal, p).clicked() {
                app.audio.refresh();
            }
        });
        if let Some(error) = &app.audio.error {
            ui.add_space(4.0);
            ui.label(RichText::new(error).strong());
        }
        ui.add_space(10.0);

        let devices = app.audio.devices.clone();
        let mut changed = false;
        let mut save = false;
        for (title, input) in [("Micros et entrées", true), ("Son des sorties du PC", false)] {
            widgets::card(ui, title, p, |ui| {
                let mut count = 0;
                for device in devices.iter().filter(|d| d.input == input) {
                    count += 1;
                    let (toggled, volume_done) = source_row(app, ui, device, p);
                    changed |= toggled;
                    save |= volume_done;
                }
                if count == 0 {
                    ui.label(RichText::new("Aucun périphérique détecté.").color(p.dim));
                }
                if input {
                    ui.label(
                        RichText::new("Micro sur haut-parleurs = risque de larsen : préfère un casque.")
                            .size(11.0)
                            .color(p.dim),
                    );
                }
            });
        }
        widgets::card(ui, "L'entendre sur", p, |ui| {
            if sink_row(ui, app.cfg.audio_sink.is_none(), "Sortie par défaut de Windows", p) {
                app.cfg.audio_sink = None;
                changed = true;
            }
            for device in devices.iter().filter(|d| !d.input) {
                let selected = app.cfg.audio_sink.as_ref() == Some(&device.id);
                if sink_row(ui, selected, &device.name, p) {
                    app.cfg.audio_sink = Some(device.id.clone());
                    changed = true;
                }
            }
        });
        if changed || save {
            app.save();
        }
        if changed {
            app.restart_audio();
        }
    });
}

fn sink_row(ui: &mut Ui, selected: bool, name: &str, p: &Palette) -> bool {
    let id = ui.id().with(("sortie", name));
    let width = ui.available_width();
    widgets::device_row(ui, id, glyph::SPEAKER, selected, name, width, p).1 && !selected
}
fn source_row(app: &mut TrtApp, ui: &mut Ui, device: &AudioDevice, p: &Palette) -> (bool, bool) {
    let index = app.cfg.sources.iter().position(|s| s.id == device.id);
    let id = ui.id().with(&device.id);
    let name_width = ui.available_width() * if index.is_some() { 0.52 } else { 1.0 };
    let icon = if device.input { glyph::MICROPHONE } else { glyph::SPEAKER };
    let (rect, clicked) = widgets::device_row(ui, id, icon, index.is_some(), &device.name, name_width, p);
    let mut save = false;
    if let Some(i) = index {
        let area = Rect::from_min_max(pos2(rect.left() + name_width + 8.0, rect.top()), rect.max);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(area)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        let volume = &mut app.cfg.sources[i].volume;
        child.label(RichText::new(format!("{:>3.0} %", *volume * 100.0)).size(11.5).color(p.dim));
        child.spacing_mut().slider_width = (area.width() - 130.0).max(60.0);
        let slider = child.add(
            egui::Slider::new(volume, 0.0..=2.0).show_value(false).trailing_fill(true),
        );
        if slider.changed() {
            app.audio.set_volume(&device.id, *volume);
        }
        save = slider.drag_stopped() || (slider.changed() && !slider.dragged());
        if app.audio.active() {
            let bar = Rect::from_min_size(
                pos2(rect.left() + 44.0, rect.bottom() - 4.0),
                vec2(name_width - 56.0, 2.5),
            );
            widgets::meter(ui, bar, app.audio.level(&device.id), p);
        }
    }
    if clicked {
        match index {
            Some(i) => {
                app.cfg.sources.remove(i);
            }
            None => app.cfg.sources.push(Source { id: device.id.clone(), volume: 1.0 }),
        }
    }
    (clicked, save)
}

pub fn shortcut(app: &mut TrtApp, ui: &mut Ui, action: Action, label: &str, p: &Palette) {
    let (mods, vk) = match action {
        Action::Audio => (app.cfg.hotkey_mods, app.cfg.hotkey_vk),
        Action::Menu => (app.cfg.menu_mods, app.cfg.menu_vk),
    };
    let recording = app.recording == Some(action);
    let text = if recording {
        "Appuie sur la touche… (Échap annule, Suppr efface)".to_owned()
    } else {
        format!("{label} : {}", hotkey::label(mods, vk))
    };
    let kind = if recording { Kind::Primary } else { Kind::Normal };
    if widgets::button(ui, &text, kind, p).clicked() {
        app.recording = Some(action);
        ui.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
    }
    if !app.hotkey_ok[action as usize] {
        ui.label(RichText::new("Déjà prise par un autre programme").size(11.0).strong());
    }
    if app.recording == Some(action) {
        record(app, ui, action);
    }
}

fn record(app: &mut TrtApp, ui: &Ui, action: Action) {
    let pressed = ui.input(|i| {
        i.events.iter().find_map(|event| match event {
            egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
            _ => None,
        })
    });
    let Some((key, m)) = pressed else { return };
    match key {
        egui::Key::Escape => app.recording = None,
        egui::Key::Delete | egui::Key::Backspace => {
            app.recording = None;
            app.set_hotkey(action, 0, 0);
        }
        _ => {
            let Some(vk) = hotkey::virtual_key(key) else { return };
            let mut mods = 0;
            if m.ctrl {
                mods |= hotkey::MOD_CTRL;
            }
            if m.alt {
                mods |= hotkey::MOD_ALT_KEY;
            }
            if m.shift {
                mods |= hotkey::MOD_SHIFT_KEY;
            }
            let function_key = (0x70..=0x7B).contains(&vk);
            if mods & (hotkey::MOD_CTRL | hotkey::MOD_ALT_KEY) == 0 && !function_key {
                return;
            }
            app.recording = None;
            app.set_hotkey(action, mods, vk);
        }
    }
}
