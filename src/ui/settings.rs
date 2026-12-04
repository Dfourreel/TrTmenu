use super::{
    apply_theme, sound,
    style::glyph,
    widgets::{self, Kind},
    Palette,
};
use crate::{
    app::{Pick, TrtApp},
    apps,
    config::{Config, Theme},
    hotkey::Action,
    startup,
};
use eframe::egui::{self, vec2, Color32, RichText, Sense, Stroke, Ui};

const ACCENTS: [[u8; 3]; 8] = [
    [59, 130, 246],
    [139, 92, 246],
    [236, 72, 153],
    [239, 68, 68],
    [249, 115, 22],
    [250, 204, 21],
    [34, 197, 94],
    [6, 182, 212],
];

#[derive(Default)]
struct Changes {
    save: bool,
    theme: bool,
    background: bool,
}

pub fn page(app: &mut TrtApp, ui: &mut Ui, p: &Palette) {
    let mut c = Changes::default();
    egui::ScrollArea::vertical().id_salt("reglages").auto_shrink(false).show(ui, |ui| {
        ui.set_width(ui.available_width() - 10.0);
        widgets::card(ui, "Couleurs", p, |ui| colors(app, ui, &mut c, p));
        widgets::card(ui, "Fond", p, |ui| backdrop(app, ui, &mut c, p));
        widgets::card(ui, "Bulle fermée", p, |ui| {
            ui.horizontal(|ui| {
                ui.label("Titre");
                let title = ui.add(
                    egui::TextEdit::singleline(&mut app.cfg.title)
                        .desired_width(180.0)
                        .char_limit(32),
                );
                c.save |= title.lost_focus();
            });
            c.save |= widgets::toggle(ui, &mut app.cfg.show_title, "Afficher le titre", p);
            c.save |= widgets::toggle(ui, &mut app.cfg.show_clock, "Afficher l'heure", p);
            c.save |= slider(ui, "Largeur", &mut app.cfg.pill_width, 170.0..=460.0, " px", 0);
        });
        widgets::card(ui, "Menu", p, |ui| {
            let mut resized = false;
            resized |= slider(ui, "Largeur", &mut app.cfg.menu_width, 580.0..=1200.0, " px", 0);
            resized |= slider(ui, "Hauteur", &mut app.cfg.menu_height, 380.0..=860.0, " px", 0);
            c.background |= resized;
            c.save |= resized;
            c.save |= slider(ui, "Taille des tuiles", &mut app.cfg.tile_size, 76.0..=140.0, " px", 0);
            c.save |= slider(ui, "Arrondi", &mut app.cfg.radius, 0.0..=44.0, " px", 0);
            let mut position = app.cfg.position * 100.0;
            if slider(ui, "Position (gauche → droite)", &mut position, 0.0..=100.0, " %", 0) {
                c.save = true;
            }
            app.cfg.position = position / 100.0;
        });
        widgets::card(ui, "Animations et comportement", p, |ui| {
            c.save |= slider(ui, "Vitesse des animations", &mut app.cfg.animation_speed, 0.4..=2.5, " x", 2);
            c.save |= slider(ui, "Fluidité max (plus = plus de CPU)", &mut app.cfg.max_fps, 30.0..=240.0, " img/s", 0);
            c.save |= slider(ui, "Délai d'ouverture au survol", &mut app.cfg.hover_delay, 0.0..=1.0, " s", 2);
            c.save |= widgets::toggle(ui, &mut app.cfg.show_media, "Lecteur de musique (Spotify, YouTube…)", p);
            c.save |= widgets::toggle(ui, &mut app.cfg.auto_hide, "Cacher la bulle quand elle est inutilisée", p);
            if app.cfg.auto_hide {
                c.save |= slider(ui, "Cacher après", &mut app.cfg.hide_delay, 0.3..=15.0, " s", 1);
            }
        });
        widgets::card(ui, "Raccourcis clavier", p, |ui| {
            ui.horizontal_wrapped(|ui| {
                sound::shortcut(app, ui, Action::Menu, "Ouvrir le menu", p);
                sound::shortcut(app, ui, Action::Audio, "Retour son", p);
            });
        });
        widgets::card(ui, "Système", p, |ui| system(app, ui, &mut c, p));
    });

    if c.theme {
        apply_theme(ui.ctx(), &app.cfg);
    }
    if c.save || c.theme || c.background {
        app.save();
    }
    if c.background {
        app.reload_background(ui.ctx());
    }
}

fn slider(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    unit: &str,
    decimals: usize,
) -> bool {
    ui.horizontal(|ui| {
        ui.add_sized(vec2(200.0, 18.0), egui::Label::new(label).truncate());
        ui.spacing_mut().slider_width = (ui.available_width() - 90.0).max(80.0);
        let response =
            ui.add(egui::Slider::new(value, range).show_value(false).trailing_fill(true));
        ui.label(RichText::new(format!("{value:.decimals$}{unit}")).size(12.0));
        response.drag_stopped() || (response.changed() && !response.dragged())
    })
    .inner
}

fn swatch(ui: &mut Ui, color: Color32, selected: bool, p: &Palette) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.12);
    let on = ui.ctx().animate_bool_with_time(response.id.with("choisi"), selected, 0.18);
    ui.painter().circle_filled(rect.center(), 9.0 + 2.0 * hover - 1.0 * on, color);
    ui.painter().circle_stroke(rect.center(), 9.0 + 2.0 * hover, Stroke::new(1.0_f32, p.tint(0.3)));
    if on > 0.01 {
        ui.painter().circle_stroke(rect.center(), 13.0, Stroke::new(2.0 * on, p.text));
    }
    response.clicked()
}

fn colors(app: &mut TrtApp, ui: &mut Ui, c: &mut Changes, p: &Palette) {
    ui.horizontal(|ui| {
        for (theme, name) in [(Theme::Noir, "Noir"), (Theme::Blanc, "Blanc")] {
            let selected = app.cfg.theme == theme;
            let (icon, kind) = if selected {
                (Some(glyph::CHECK), Kind::Primary)
            } else {
                (None, Kind::Normal)
            };
            if widgets::icon_text_button(ui, icon, name, kind, p).clicked() {
                app.cfg.theme = theme;
                c.theme = true;
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Couleur");
        let mono = Palette::of(&Config { accent: None, ..app.cfg.clone() }).accent;
        if swatch(ui, mono, app.cfg.accent.is_none(), p) {
            app.cfg.accent = None;
            c.theme = true;
        }
        for accent in ACCENTS {
            let color = Color32::from_rgb(accent[0], accent[1], accent[2]);
            if swatch(ui, color, app.cfg.accent == Some(accent), p) {
                app.cfg.accent = Some(accent);
                c.theme = true;
            }
        }
        ui.label("Autre");
        let mut custom = app.cfg.accent.unwrap_or([128, 128, 128]);
        if ui.color_edit_button_srgb(&mut custom).changed() {
            app.cfg.accent = Some(custom);
            c.theme = true;
        }
    });
}

fn backdrop(app: &mut TrtApp, ui: &mut Ui, c: &mut Changes, p: &Palette) {
    ui.horizontal(|ui| {
        if widgets::icon_text_button(ui, Some(glyph::PHOTO), "Choisir une image ou une vidéo", Kind::Primary, p).clicked() {
            app.pick(Pick::Media, ui.ctx());
        }
        if app.cfg.media_path.is_some() && widgets::button(ui, "Retirer", Kind::Normal, p).clicked() {
            app.cfg.media_path = None;
            c.background = true;
        }
    });
    if let Some(path) = &app.cfg.media_path {
        ui.add(egui::Label::new(RichText::new(path).color(p.dim).size(11.0)).truncate());
    }
    if let Some(error) = app.background.as_ref().and_then(|b| b.error()) {
        ui.label(RichText::new(error).strong());
    }
    c.background |= widgets::toggle(ui, &mut app.cfg.blur, "Flou (plus léger pour le PC avec une vidéo)", p);
    if app.cfg.media_path.is_some() {
        c.background |= widgets::toggle(ui, &mut app.cfg.grayscale, "Noir et blanc", p);
        c.save |= slider(ui, "Voile par-dessus", &mut app.cfg.veil, 0.0..=0.9, "", 2);
        c.save |= widgets::toggle(ui, &mut app.cfg.video_in_pill, "Animer aussi la bulle fermée (consomme plus)", p);
        let mut fps = app.cfg.video_fps as f32;
        if slider(ui, "Images par seconde", &mut fps, 10.0..=60.0, "", 0) {
            c.background = true;
        }
        app.cfg.video_fps = fps.round() as u32;
    } else {
        c.save |= slider(ui, "Opacité", &mut app.cfg.opacity, 0.25..=1.0, "", 2);
    }
}

fn system(app: &mut TrtApp, ui: &mut Ui, c: &mut Changes, p: &Palette) {
    if widgets::toggle(ui, &mut app.cfg.launch_at_startup, "Lancer avec Windows", p) {
        if let Err(e) = startup::set_startup(app.cfg.launch_at_startup) {
            let now = ui.input(|i| i.time);
            app.notify(format!("Démarrage automatique : {}", e.message()), now);
            app.cfg.launch_at_startup = !app.cfg.launch_at_startup;
        }
        c.save = true;
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if widgets::button(ui, "Actualiser les applications", Kind::Normal, p).clicked() {
            app.installed = apps::installed();
            app.desktop = apps::desktop();
            app.icons.clear();
        }
        if widgets::button(ui, "Apparence par défaut", Kind::Normal, p).clicked() {
            let d = Config::default();
            let cfg = &mut app.cfg;
            (cfg.theme, cfg.accent, cfg.opacity, cfg.veil, cfg.radius) =
                (d.theme, d.accent, d.opacity, d.veil, d.radius);
            (cfg.menu_width, cfg.menu_height, cfg.tile_size, cfg.pill_width) =
                (d.menu_width, d.menu_height, d.tile_size, d.pill_width);
            (cfg.position, cfg.animation_speed) = (d.position, d.animation_speed);
            c.theme = true;
            c.background = true;
        }
        if widgets::icon_text_button(ui, Some(glyph::POWER), "Quitter trtmenu", Kind::Normal, p).clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    });
}
