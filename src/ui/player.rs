use super::{
    style::{self, glyph},
    widgets, Palette,
};
use crate::{
    app::TrtApp,
    media::{Command, Track},
};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Ui};

pub const HEIGHT: f32 = 78.0;

fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub fn cover(app: &mut TrtApp, ui: &Ui, area: Rect, track: &Track, p: &Palette) {
    match app.media.art(ui.ctx(), track) {
        Some(texture) => {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            ui.painter().image(texture, area, uv, Color32::WHITE);
        }
        None => {
            ui.painter().rect_filled(area, area.width() * 0.2, p.tint(0.14));
            style::symbol(ui.painter(), area.center(), glyph::MUSIC, area.width() * 0.45, p.text);
        }
    }
}

pub fn bar(app: &mut TrtApp, ui: &mut Ui, area: Rect, track: Option<Track>, p: &Palette) {
    ui.painter().rect_filled(area, 16.0, p.tint(0.07));
    let art = Rect::from_min_size(area.min + vec2(11.0, 11.0), vec2(48.0, 48.0));
    let middle = art.center().y;
    let Some(track) = track else {
        ui.painter().rect_filled(art, 10.0, p.tint(0.10));
        style::symbol(ui.painter(), art.center(), glyph::MUSIC, 20.0, p.dim);
        ui.painter().text(
            pos2(art.right() + 14.0, middle),
            Align2::LEFT_CENTER,
            "Aucune musique en cours",
            style::text(13.5),
            p.dim,
        );
        let button = Rect::from_min_max(pos2(area.right() - 156.0, middle - 17.0), pos2(area.right() - 12.0, middle + 17.0));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(button)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        if widgets::button(&mut child, "Ouvrir Spotify", widgets::Kind::Normal, p).clicked() {
            app.launch("spotify:");
        }
        return;
    };

    cover(app, ui, art, &track, p);
    let controls = area.right() - 132.0;
    let left = art.right() + 14.0;
    let room = (controls - left - 14.0).max(40.0);
    let title = Rect::from_min_size(pos2(left, art.top() + 2.0), vec2(room, 22.0));
    style::line(ui, title, &track.title, style::strong(14.5), p.text);
    let by = if track.artist.is_empty() {
        track.app.clone()
    } else {
        format!("{}  ·  {}", track.artist, track.app)
    };
    let under = Rect::from_min_size(pos2(left, art.top() + 25.0), vec2(room, 18.0));
    style::line(ui, under, &by, style::text(12.0), p.dim);

    for (offset, symbol, command, main) in [
        (18.0, glyph::PREVIOUS, Command::Previous, false),
        (60.0, if track.playing { glyph::PAUSE } else { glyph::PLAY }, Command::Toggle, true),
        (102.0, glyph::NEXT, Command::Next, false),
    ] {
        let center = pos2(controls + offset, middle);
        let size = if main { 38.0 } else { 32.0 };
        let button = Rect::from_center_size(center, vec2(size, size));
        let id = ui.id().with(("lecture", offset as i32));
        if widgets::round_button(ui, button, id, symbol, main, p).clicked() {
            app.media.send(command);
        }
    }

    if track.duration < 1.0 {
        return;
    }
    let now = track.position_now();
    let strip = Rect::from_min_max(pos2(area.left() + 46.0, area.bottom() - 13.0), pos2(area.right() - 46.0, area.bottom() - 5.0));
    let response = ui.interact(strip.expand2(vec2(0.0, 4.0)), ui.id().with("progression"), Sense::click_and_drag());
    let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered() || response.dragged(), 0.12);
    let pointed = response
        .interact_pointer_pos()
        .map(|at| ((at.x - strip.left()) / strip.width()).clamp(0.0, 1.0));
    if response.clicked() || response.drag_stopped() {
        if let Some(ratio) = pointed {
            app.media.send(Command::Seek(ratio as f64 * track.duration));
        }
    }
    let ratio = match pointed {
        Some(ratio) if response.dragged() => ratio,
        _ => (now / track.duration) as f32,
    };
    let thickness = 3.0 + 2.0 * hover;
    let rail = Rect::from_center_size(strip.center(), vec2(strip.width(), thickness));
    ui.painter().rect_filled(rail, thickness / 2.0, p.tint(0.16));
    let done = Rect::from_min_size(rail.min, vec2(rail.width() * ratio.clamp(0.0, 1.0), thickness));
    ui.painter().rect_filled(done, thickness / 2.0, p.accent);
    ui.painter().circle_filled(pos2(done.right(), rail.center().y), 5.0 * hover, p.accent);
    let shown = ratio as f64 * track.duration;
    for (x, align, value) in [
        (strip.left() - 8.0, Align2::RIGHT_CENTER, clock(shown)),
        (strip.right() + 8.0, Align2::LEFT_CENTER, clock(track.duration)),
    ] {
        ui.painter().text(pos2(x, strip.center().y), align, value, style::text(10.5), p.dim);
    }
}
