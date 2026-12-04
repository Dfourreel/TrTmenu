use super::{
    ease_out, mix,
    style::{self, glyph},
    widgets::{self, Kind},
    Palette,
};
use crate::{
    app::{Pick, Tab, TrtApp},
    config::Pin,
    win32,
};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, RichText, Sense, Stroke, Ui};
use std::{collections::HashSet, path::Path};

const GAP: f32 = 6.0;

enum Act {
    Open(String),
    Reveal(String),
    Pin(usize, Pin),
    PinNew(Pin),
    Remove(usize),
    Move(usize, isize),
}

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Library,
    Custom,
    Picker,
}

pub fn desktop(app: &mut TrtApp, ui: &mut Ui, age: f32, p: &Palette) {
    let list = app.desktop.clone();
    show(app, ui, &list, Source::Library, age, p);
}

pub fn apps(app: &mut TrtApp, ui: &mut Ui, age: f32, p: &Palette) {
    let list = app.installed.clone();
    show(app, ui, &list, Source::Library, age, p);
}

fn matching(app: &TrtApp) -> Vec<Pin> {
    let needle = app.query.trim().to_lowercase();
    let mut seen = HashSet::new();
    let mut found: Vec<Pin> = app
        .cfg
        .tabs
        .iter()
        .flat_map(|t| &t.pins)
        .chain(&app.desktop)
        .chain(&app.installed)
        .filter(|a| a.name.to_lowercase().contains(&needle))
        .filter(|a| seen.insert(a.name.to_lowercase()))
        .cloned()
        .collect();
    found.sort_by_key(|a| !a.name.to_lowercase().starts_with(&needle));
    found
}

pub fn search_results(app: &mut TrtApp, ui: &mut Ui, submitted: bool, age: f32, p: &Palette) {
    let found = matching(app);
    match found.first() {
        Some(first) if submitted => app.launch(&first.target),
        _ => show(app, ui, &found, Source::Library, age, p),
    }
}

pub fn custom(app: &mut TrtApp, ui: &mut Ui, index: usize, age: f32, p: &Palette) {
    if index >= app.cfg.tabs.len() {
        let now = ui.input(|i| i.time);
        app.set_tab(app.first_tab(), now);
        return;
    }
    let now = ui.input(|i| i.time);
    let ctx = ui.ctx().clone();
    let mut delete = false;
    ui.horizontal(|ui| {
        let name = ui.add(
            egui::TextEdit::singleline(&mut app.cfg.tabs[index].name)
                .desired_width(110.0)
                .char_limit(24)
                .font(style::strong(13.0))
                .hint_text("Nom")
                .margin(vec2(10.0, 7.0)),
        );
        if name.lost_focus() {
            app.save();
        }
        if widgets::icon_text_button(ui, Some(glyph::FILE), "Fichier ou appli", Kind::Normal, p).clicked() {
            app.pick(Pick::Files(index), &ctx);
        }
        if widgets::icon_text_button(ui, Some(glyph::FOLDER), "Dossier", Kind::Normal, p).clicked() {
            app.pick(Pick::Folder(index), &ctx);
        }
        let (icon, label, kind) = if app.adding {
            (glyph::CHECK, "Terminé", Kind::Primary)
        } else {
            (glyph::LIST, "Depuis la liste", Kind::Normal)
        };
        if widgets::icon_text_button(ui, Some(icon), label, kind, p).clicked() {
            app.adding = !app.adding;
            app.query.clear();
            app.tab_since = now;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = if app.confirm_delete { "Confirmer" } else { "Supprimer" };
            if widgets::icon_text_button(ui, Some(glyph::DELETE), label, Kind::Normal, p).clicked() {
                delete = app.confirm_delete;
                app.confirm_delete = true;
            }
        });
    });
    ui.add_space(6.0);

    if delete {
        app.cfg.remove_tab(index);
        app.save();
        app.tab = Tab::Settings;
        app.set_tab(app.first_tab(), now);
        return;
    }
    if app.adding {
        ui.label(
            RichText::new("Clique sur une application pour l'épingler. La recherche filtre la liste.")
                .size(12.0)
                .color(p.dim),
        );
        let list = if app.query.trim().is_empty() { app.installed.clone() } else { matching(app) };
        show(app, ui, &list, Source::Picker, age, p);
        return;
    }
    let list = app.cfg.tabs[index].pins.clone();
    if list.is_empty() {
        empty(ui, glyph::ADD, "Onglet vide", "Ajoute avec les boutons, ou glisse des fichiers et dossiers ici.", p);
    } else {
        show(app, ui, &list, Source::Custom, age, p);
    }
}

fn empty(ui: &mut Ui, icon: char, title: &str, hint: &str, p: &Palette) {
    let center = ui.available_rect_before_wrap().center();
    style::symbol(ui.painter(), center - vec2(0.0, 36.0), icon, 28.0, p.dim);
    ui.painter().text(center + vec2(0.0, 2.0), Align2::CENTER_CENTER, title, style::strong(17.0), p.text);
    ui.painter().text(center + vec2(0.0, 26.0), Align2::CENTER_CENTER, hint, style::text(12.5), p.dim);
}

fn show(app: &mut TrtApp, ui: &mut Ui, list: &[Pin], source: Source, age: f32, p: &Palette) {
    if list.is_empty() {
        empty(ui, glyph::SEARCH, "Rien à afficher", "Essaie une autre recherche.", p);
        return;
    }
    let tile = vec2(app.cfg.tile_size, app.cfg.tile_size * 0.94);
    let usable = ui.available_width() - 10.0;
    let columns = (((usable + GAP) / (tile.x + GAP)) as usize).max(1);
    let spare = (usable - columns as f32 * (tile.x + GAP) + GAP).max(0.0);
    let spread = GAP + spare / (columns.max(2) - 1) as f32;
    let rows = list.len().div_ceil(columns);
    let mut actions = Vec::new();
    let speed = app.cfg.animation_speed;
    ui.spacing_mut().item_spacing = vec2(spread, GAP);
    egui::ScrollArea::vertical()
        .id_salt(("grille", list.len(), source == Source::Picker))
        .auto_shrink(false)
        .show_rows(ui, tile.y, rows, |ui, visible| {
            let first = visible.start;
            for row in visible {
                ui.horizontal(|ui| {
                    for column in 0..columns {
                        let index = row * columns + column;
                        let Some(entry) = list.get(index) else { break };
                        let order = ((row - first) * columns + column) as f32;
                        let delay = (order * 0.012).min(0.25);
                        let appear = ease_out((age * speed - delay) / 0.24);
                        if appear < 1.0 {
                            ui.ctx().request_repaint();
                        }
                        let (rect, _) = ui.allocate_exact_size(tile, Sense::hover());
                        let id = ui.id().with((&entry.target, index));
                        let response = ui.interact(rect, id, Sense::click());
                        let pinned = match (source, app.tab) {
                            (Source::Picker, Tab::Custom(t)) => app.cfg.tabs.get(t).is_some_and(|t| {
                                t.pins.iter().any(|pin| pin.target == entry.target)
                            }),
                            _ => false,
                        };
                        paint(app, ui, rect, &response, entry, appear, pinned, p);
                        if response.clicked() {
                            actions.push(match (source, app.tab) {
                                (Source::Picker, Tab::Custom(t)) => Act::Pin(t, entry.clone()),
                                _ => Act::Open(entry.target.clone()),
                            });
                        }
                        context_menu(app, &response, entry, index, source, &mut actions);
                    }
                });
            }
        });
    apply(app, ui, actions);
}

#[allow(clippy::too_many_arguments)]
fn paint(
    app: &mut TrtApp,
    ui: &Ui,
    rect: Rect,
    response: &egui::Response,
    entry: &Pin,
    appear: f32,
    pinned: bool,
    p: &Palette,
) {
    let ctx = ui.ctx();
    let hover = ctx.animate_bool_with_time(response.id.with("survol"), response.hovered(), 0.15);
    let press = ctx.animate_bool_with_time(
        response.id.with("appui"),
        response.is_pointer_button_down_on(),
        0.07,
    );
    let scale = (0.85 + 0.15 * appear) * (1.0 - 0.06 * press);
    let shape = Rect::from_center_size(rect.center(), rect.size() * scale);
    if hover > 0.01 {
        ui.painter().rect_filled(shape, 14.0, p.tint(0.10 * hover));
    }

    let side = (app.cfg.tile_size * 0.44).round() * scale * (1.0 + 0.08 * hover);
    let center = pos2(shape.center().x, shape.top() + shape.height() * 0.39 - 2.0 * hover);
    let icon = Rect::from_center_size(center, vec2(side, side));
    match app.icons.get(&entry.target) {
        Some(Some(texture)) => {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            let snapped = Rect::from_min_size(icon.min.round(), icon.size().round());
            ui.painter().image(texture, snapped, uv, Color32::WHITE.gamma_multiply(appear));
        }
        Some(None) => {
            let initial = entry.name.chars().next().unwrap_or('?').to_uppercase().to_string();
            ui.painter().rect_filled(icon, side * 0.24, p.tint(0.14 * appear));
            ui.painter().text(center, Align2::CENTER_CENTER, initial, style::strong(side * 0.5), p.text);
        }
        None => {
            ui.painter().rect_filled(icon, side * 0.24, p.tint(0.06 * appear));
        }
    }
    if pinned {
        let badge = shape.right_top() + vec2(-16.0, 14.0);
        ui.painter().circle_filled(badge, 9.0, p.accent);
        style::symbol(ui.painter(), badge, glyph::CHECK, 10.0, p.on_accent);
    }

    let ink = mix(p.text.gamma_multiply(0.86), p.text, hover).gamma_multiply(appear);
    let mut job = egui::text::LayoutJob::simple_singleline(entry.name.clone(), style::text(12.0), ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(shape.width() - 8.0);
    let name = ui.fonts(|f| f.layout_job(job));
    let at = pos2(shape.center().x - name.size().x / 2.0, shape.bottom() - 24.0 * scale);
    ui.painter().galley(at.round(), name, ink);
    if hover > 0.5 {
        let line = Stroke::new(1.0_f32, p.tint(0.10 * hover));
        ui.painter().rect_stroke(shape.shrink(0.5), 14.0, line);
    }
}

fn context_menu(
    app: &TrtApp,
    response: &egui::Response,
    entry: &Pin,
    index: usize,
    source: Source,
    actions: &mut Vec<Act>,
) {
    response.clone().on_hover_text(&entry.name).context_menu(|ui| {
        let mut chosen = None;
        if ui.button("Ouvrir").clicked() {
            chosen = Some(Act::Open(entry.target.clone()));
        }
        if Path::new(&entry.target).exists() && ui.button("Afficher dans l'explorateur").clicked() {
            chosen = Some(Act::Reveal(entry.target.clone()));
        }
        ui.separator();
        if source == Source::Custom {
            if ui.button("Déplacer avant").clicked() {
                chosen = Some(Act::Move(index, -1));
            }
            if ui.button("Déplacer après").clicked() {
                chosen = Some(Act::Move(index, 1));
            }
            if ui.button("Retirer de l'onglet").clicked() {
                chosen = Some(Act::Remove(index));
            }
            ui.separator();
        }
        for (t, tab) in app.cfg.tabs.iter().enumerate() {
            if app.tab != Tab::Custom(t) && ui.button(format!("Épingler dans {}", tab.name)).clicked() {
                chosen = Some(Act::Pin(t, entry.clone()));
            }
        }
        if ui.button("Épingler dans un nouvel onglet").clicked() {
            chosen = Some(Act::PinNew(entry.clone()));
        }
        if let Some(action) = chosen {
            actions.push(action);
            ui.close_menu();
        }
    });
}

fn apply(app: &mut TrtApp, ui: &Ui, actions: Vec<Act>) {
    let now = ui.input(|i| i.time);
    for action in actions {
        match action {
            Act::Open(target) => app.launch(&target),
            Act::Reveal(path) => win32::reveal(&path),
            Act::Pin(tab, pin) => {
                let message = if app.cfg.pin(tab, pin) { "Épinglé" } else { "Déjà présent" };
                app.notify(message, now);
                app.save();
            }
            Act::PinNew(pin) => {
                let tab = app.new_tab(now);
                app.cfg.pin(tab, pin);
                app.save();
            }
            Act::Remove(index) => {
                if let Tab::Custom(t) = app.tab {
                    if let Some(tab) = app.cfg.tabs.get_mut(t) {
                        if index < tab.pins.len() {
                            tab.pins.remove(index);
                            app.save();
                        }
                    }
                }
            }
            Act::Move(index, by) => {
                if let Tab::Custom(t) = app.tab {
                    if let Some(tab) = app.cfg.tabs.get_mut(t) {
                        let to = index.saturating_add_signed(by);
                        if index < tab.pins.len() && to < tab.pins.len() {
                            tab.pins.swap(index, to);
                            app.save();
                        }
                    }
                }
            }
        }
    }
}
