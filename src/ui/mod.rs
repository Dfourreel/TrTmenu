mod library;
mod player;
mod settings;
mod sound;
mod style;
mod tabs;
mod widgets;

use crate::{
    app::{Mode, Tab, TrtApp, PILL_HEIGHT},
    config::{Config, Theme},
    logo, win32,
};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Stroke, Ui};
use style::glyph;

const HEADER: f32 = 60.0;

pub use style::install as install_fonts;

#[derive(Clone, Copy)]
pub struct Palette {
    pub base: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
}

impl Palette {
    pub fn of(cfg: &Config) -> Self {
        let (text, base, dim) = match cfg.theme {
            Theme::Noir => (Color32::from_gray(244), Color32::from_gray(10), Color32::from_gray(158)),
            Theme::Blanc => (Color32::from_gray(18), Color32::from_gray(248), Color32::from_gray(98)),
        };
        let accent = cfg.accent.map_or(text, |[r, g, b]| Color32::from_rgb(r, g, b));
        let light = 299 * accent.r() as u32 + 587 * accent.g() as u32 + 114 * accent.b() as u32;
        let on_accent = if light > 150_000 { Color32::from_gray(10) } else { Color32::WHITE };
        Self { base, text, dim, accent, on_accent }
    }

    pub fn tint(&self, strength: f32) -> Color32 {
        self.text.gamma_multiply(strength)
    }
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let channel = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
        channel(a.a(), b.a()),
    )
}

pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

pub fn apply_theme(ctx: &egui::Context, cfg: &Config) {
    let p = Palette::of(cfg);
    let mut v = match cfg.theme {
        Theme::Noir => egui::Visuals::dark(),
        Theme::Blanc => egui::Visuals::light(),
    };
    v.override_text_color = Some(p.text);
    v.selection.bg_fill = p.accent.gamma_multiply(0.55);
    v.selection.stroke = Stroke::new(1.0_f32, p.text);
    v.extreme_bg_color = p.tint(0.08);
    v.window_fill = mix(p.base, p.text, 0.07);
    v.window_stroke = Stroke::new(1.0_f32, p.tint(0.14));
    v.window_rounding = 10.0.into();
    v.menu_rounding = 10.0.into();
    for (state, strength) in [
        (&mut v.widgets.inactive, 0.10),
        (&mut v.widgets.hovered, 0.18),
        (&mut v.widgets.active, 0.26),
        (&mut v.widgets.open, 0.18),
    ] {
        state.bg_fill = p.tint(strength);
        state.weak_bg_fill = p.tint(strength);
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke = Stroke::new(1.5_f32, p.text);
        state.rounding = 7.0.into();
    }
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.interaction.selectable_labels = false;
        for font in s.text_styles.values_mut() {
            font.size = font.size.max(13.0);
        }
    });
}

pub fn draw(app: &mut TrtApp, ui: &mut Ui, rect: Rect, rounding: f32, mode: Mode) {
    let p = Palette::of(&app.cfg);
    let open = app.open_rect();
    let span = (open.height() - PILL_HEIGHT).max(1.0);
    let progress = ((rect.height() - PILL_HEIGHT) / span).clamp(0.0, 1.0);
    draw_background(app, ui, rect, rounding, progress, &p);
    if rect.height() < PILL_HEIGHT * 0.6 {
        let line = if app.audio.active() { p.accent } else { p.tint(0.55) };
        ui.painter().rect_filled(rect.shrink2(vec2(rect.width() * 0.2, 1.2)), 2.0, line);
        return;
    }
    ui.set_clip_rect(rect);

    let header_height = PILL_HEIGHT + (HEADER - PILL_HEIGHT) * progress;
    let header = Rect::from_min_size(rect.min, vec2(rect.width(), header_height));
    let compact = 1.0 - (progress / 0.35).clamp(0.0, 1.0);
    let expanded = ((progress - 0.35) / 0.65).clamp(0.0, 1.0);
    if compact > 0.0 {
        draw_pill(app, ui, header, compact, &p);
    }
    if expanded > 0.0 {
        draw_header(app, ui, header, ease_out(expanded), &p);
        let body = Rect::from_min_max(
            pos2(open.left() + 16.0, open.top() + HEADER),
            open.max - vec2(16.0, 14.0),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
        child.set_clip_rect(body.expand(6.0).intersect(rect));
        if mode != Mode::Open {
            child.disable();
        }
        child.set_opacity(ease_out(expanded));
        draw_menu(app, &mut child, body, &p);
        draw_drop_hint(&child, body, &p);
    }
    draw_toast(app, ui, rect, progress, &p);
}

fn draw_background(app: &mut TrtApp, ui: &Ui, rect: Rect, rounding: f32, progress: f32, p: &Palette) {
    let ctx = ui.ctx().clone();
    let open = app.open_rect();
    let texture = app.background.as_mut().and_then(|b| b.texture(&ctx));
    let painter = ui.painter();
    if let Some(texture) = texture {
        painter.rect_filled(rect, rounding, p.base);
        let u = |x: f32| ((x - open.left()) / open.width()).clamp(0.0, 1.0);
        let v = |y: f32| ((y - open.top()) / open.height()).clamp(0.0, 1.0);
        let uv = Rect::from_min_max(
            pos2(u(rect.left()), v(rect.top())),
            pos2(u(rect.right()), v(rect.bottom())),
        );
        egui::Image::new((texture, rect.size())).rounding(rounding).uv(uv).paint_at(ui, rect);
        let veil = app.cfg.veil + (0.78 - app.cfg.veil).max(0.0) * (1.0 - progress);
        painter.rect_filled(rect, rounding, p.base.gamma_multiply(veil));
    } else {
        painter.rect_filled(rect, rounding, p.base.gamma_multiply(app.cfg.opacity));
    }
    if progress > 0.0 {
        let edge = Stroke::new(1.0_f32, p.tint(0.12 * progress));
        painter.rect_stroke(rect.shrink(0.5), rounding, edge);
    }
}

fn brand(app: &mut TrtApp, ui: &mut Ui, center: egui::Pos2, side: f32, id: &str) -> egui::Response {
    let ctx = ui.ctx().clone();
    let p = Palette::of(&app.cfg);
    let pixels = (34.0 * ctx.pixels_per_point()).round() as u32;
    let key = (p.accent, pixels);
    if app.logo.as_ref().map(|l| l.0) != Some(key) {
        let paper = [p.accent.r(), p.accent.g(), p.accent.b()];
        let ink = [p.on_accent.r(), p.on_accent.g(), p.on_accent.b()];
        let raw = logo::render(pixels, paper, paper, ink);
        let image = egui::ColorImage::from_rgba_unmultiplied([pixels as usize; 2], &raw);
        app.logo = Some((key, ctx.load_texture("logo", image, egui::TextureOptions::LINEAR)));
    }
    let area = Rect::from_center_size(center, vec2(side, side));
    let response = ui.interact(area, ui.id().with(id), Sense::click());
    let hover = ctx.animate_bool_with_time(response.id, response.hovered(), 0.15);
    if let Some((_, texture)) = &app.logo {
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter().image(texture.id(), area.expand(1.5 * hover), uv, Color32::WHITE);
    }
    response
}

fn mic_button(app: &mut TrtApp, ui: &mut Ui, rect: Rect, id: &str, p: &Palette) {
    let id = ui.id().with(id);
    let active = app.audio.active();
    if active {
        let level = app.audio.peak().sqrt();
        ui.painter().circle_filled(rect.center(), rect.width() / 2.0 + 3.5 * level, p.accent.gamma_multiply(0.25));
    }
    let icon = glyph::MICROPHONE;
    if !active {
        ui.painter().circle_filled(rect.center(), rect.width() / 2.0, p.tint(0.11));
    }
    let clicked = widgets::round_button(ui, rect, id, icon, active, p)
        .on_hover_text(if active { "Couper le retour son" } else { "Activer le retour son" })
        .clicked();
    if clicked {
        app.toggle_audio();
        if !app.audio.active() && app.audio.error.is_some() {
            let now = ui.input(|i| i.time);
            app.set_tab(Tab::Sound, now);
        }
    }
}

fn draw_pill(app: &mut TrtApp, ui: &mut Ui, area: Rect, alpha: f32, p: &Palette) {
    let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("bulle").max_rect(area));
    ui.set_clip_rect(area);
    ui.set_opacity(alpha);
    let middle = area.center().y;
    let side = area.height() - 14.0;
    let lead = pos2(area.left() + 9.0 + side / 2.0, middle);
    let button = Rect::from_center_size(pos2(area.right() - 7.0 - side / 2.0, middle), vec2(side, side));
    let track = app.media.track().filter(|t| app.cfg.show_media && !t.title.is_empty());
    let mut right = button.left() - 10.0;
    let mut left = lead.x + side / 2.0 + 10.0;

    if let Some(track) = &track {
        let art = Rect::from_center_size(lead, vec2(side, side));
        player::cover(app, &ui, art, track, p);
        style::equalizer(&ui, pos2(right - 8.0, middle), track.playing, 1.0, p.accent);
        right -= 24.0;
    } else {
        brand(app, &mut ui, lead, side, "logo_bulle");
    }
    mic_button(app, &mut ui, button, "micro_bulle", p);

    if app.cfg.show_clock && track.is_none() {
        let time = win32::clock().time;
        let at = pos2(right, middle);
        let used = ui.painter().text(at, Align2::RIGHT_CENTER, time, style::strong(13.5), p.text);
        right = used.left() - 10.0;
    }
    let heading: Option<String> = match &track {
        Some(track) => Some(track.title.clone()),
        None => (app.cfg.show_title && !app.cfg.title.is_empty()).then(|| app.cfg.title.clone()),
    };
    if let Some(heading) = &heading {
        left = left.min(right);
        let room = Rect::from_min_max(pos2(left, area.top()), pos2(right, area.bottom()));
        style::line(&ui, room, heading, style::strong(13.5), p.text);
    }
}

fn draw_header(app: &mut TrtApp, ui: &mut Ui, area: Rect, alpha: f32, p: &Palette) {
    let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("entete").max_rect(area));
    ui.set_clip_rect(area);
    ui.set_opacity(alpha);
    let middle = area.center().y;
    let logo_at = pos2(area.left() + 33.0, middle);
    if brand(app, &mut ui, logo_at, 32.0, "logo").clicked() {
        let now = ui.input(|i| i.time);
        app.set_tab(Tab::Settings, now);
    }
    if app.cfg.show_title {
        let room = Rect::from_min_max(
            pos2(logo_at.x + 28.0, area.top()),
            pos2(area.center().x - 80.0, area.bottom()),
        );
        style::line(&ui, room, &app.cfg.title, style::strong(17.0), p.text);
    }
    if app.cfg.show_clock {
        let clock = win32::clock();
        ui.painter().text(pos2(area.center().x, middle - 8.0), Align2::CENTER_CENTER, clock.time, style::strong(22.0), p.text);
        ui.painter().text(pos2(area.center().x, middle + 13.0), Align2::CENTER_CENTER, clock.date, style::text(12.0), p.dim);
    }
    let button = Rect::from_center_size(pos2(area.right() - 34.0, middle), vec2(34.0, 34.0));
    mic_button(app, &mut ui, button, "micro", p);
}

fn draw_menu(app: &mut TrtApp, ui: &mut Ui, body: Rect, p: &Palette) {
    let now = ui.input(|i| i.time);
    let track = app.media.track().filter(|t| !t.title.is_empty());
    let with_player = app.cfg.show_media && !matches!(app.tab, Tab::Settings | Tab::Sound);
    let reserve = if with_player { player::HEIGHT + 10.0 } else { 0.0 };

    let submitted = widgets::search(ui, &mut app.query, &mut app.focus_search, p);
    ui.add_space(6.0);
    draw_tabs(app, ui, p);
    ui.add_space(8.0);

    let age = (now - app.tab_since) as f32;
    let enter = ease_out(age * app.cfg.animation_speed / 0.26);
    if enter < 1.0 {
        ui.ctx().request_repaint();
    }
    let mut area = ui.available_rect_before_wrap();
    area.max.y = body.bottom() - reserve;
    let mut page = ui.new_child(
        egui::UiBuilder::new().max_rect(area.translate(vec2(0.0, (1.0 - enter) * 14.0))),
    );
    page.set_clip_rect(area.expand2(vec2(5.0, 1.0)).intersect(ui.clip_rect()));
    let opacity = page.painter().opacity() * enter;
    page.set_opacity(opacity);

    if !app.query.trim().is_empty() && !app.adding {
        library::search_results(app, &mut page, submitted, age, p);
    } else {
        match app.tab {
            Tab::Desktop => library::desktop(app, &mut page, age, p),
            Tab::Apps => library::apps(app, &mut page, age, p),
            Tab::Custom(index) => library::custom(app, &mut page, index, age, p),
            Tab::Sound => sound::page(app, &mut page, p),
            Tab::Settings => settings::page(app, &mut page, p),
        }
    }
    if with_player {
        let bar = Rect::from_min_max(pos2(body.left(), body.bottom() - player::HEIGHT), body.max);
        player::bar(app, ui, bar, track, p);
    }
}

fn draw_tabs(app: &mut TrtApp, ui: &mut Ui, p: &Palette) {
    let now = ui.input(|i| i.time);
    let mut chosen = None;
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    ui.painter().hline(row.x_range(), row.bottom() + 3.0, Stroke::new(1.0_f32, p.tint(0.08)));
    let split = row.right() - 80.0;
    let mut right = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("onglets_droite")
            .max_rect(Rect::from_min_max(pos2(split, row.top()), row.max))
            .layout(egui::Layout::right_to_left(egui::Align::Min)),
    );
    for (tab, icon, hint) in [
        (Tab::Settings, glyph::SETTINGS, "Réglages"),
        (Tab::Sound, glyph::SPEAKER, "Retour son"),
    ] {
        let id = egui::Id::new(("page", hint));
        if widgets::icon_tab(&mut right, id, app.tab == tab, icon, p).on_hover_text(hint).clicked() {
            chosen = Some(tab);
        }
    }

    let area = Rect::from_min_max(row.min, pos2(split - 8.0, row.bottom()));
    let mut left = ui.new_child(egui::UiBuilder::new().id_salt("onglets_gauche").max_rect(area));
    left.set_clip_rect(area.expand(2.0).intersect(ui.clip_rect()));
    let outcome = tabs::movable(&mut left, &mut app.cfg, app.tab, p);
    if outcome.save {
        app.save();
    }
    if let Some(tab) = chosen.or(outcome.chosen) {
        app.set_tab(tab, now);
    }
    if outcome.create {
        app.new_tab(now);
    }
}

fn draw_drop_hint(ui: &Ui, body: Rect, p: &Palette) {
    if ui.input(|i| i.raw.hovered_files.is_empty()) {
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(body, 18.0, p.base.gamma_multiply(0.9));
    painter.rect_stroke(body.shrink(6.0), 14.0, Stroke::new(2.0_f32, p.accent));
    style::symbol(painter, body.center() - vec2(0.0, 24.0), glyph::ADD, 30.0, p.text);
    painter.text(
        body.center() + vec2(0.0, 18.0),
        Align2::CENTER_CENTER,
        "Dépose ici pour épingler",
        style::strong(18.0),
        p.text,
    );
}

fn draw_toast(app: &TrtApp, ui: &Ui, rect: Rect, progress: f32, p: &Palette) {
    let Some((message, _)) = &app.toast else { return };
    if progress < 0.9 {
        return;
    }
    let galley = ui.fonts(|f| f.layout_no_wrap(message.clone(), style::strong(13.0), p.on_accent));
    let size = galley.size() + vec2(28.0, 14.0);
    let bubble = Rect::from_center_size(pos2(rect.center().x, rect.bottom() - 28.0), size);
    ui.painter().rect_filled(bubble, 10.0, p.accent);
    ui.painter().galley(bubble.center() - galley.size() / 2.0, galley, p.on_accent);
}
