use super::{
    mix,
    style::{self, glyph},
    Palette,
};
use eframe::egui::{self, pos2, vec2, Color32, Rect, Response, Sense, Stroke, Ui, Vec2};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Normal,
    Primary,
}

fn animate(ui: &Ui, response: &Response) -> (f32, f32) {
    let ctx = ui.ctx();
    let hover = ctx.animate_bool_with_time(response.id.with("survol"), response.hovered(), 0.14);
    let press = ctx.animate_bool_with_time(
        response.id.with("appui"),
        response.is_pointer_button_down_on(),
        0.07,
    );
    (hover, press)
}

pub fn button(ui: &mut Ui, text: &str, kind: Kind, p: &Palette) -> Response {
    icon_text_button(ui, None, text, kind, p)
}

pub fn icon_text_button(ui: &mut Ui, icon: Option<char>, text: &str, kind: Kind, p: &Palette) -> Response {
    let font = style::strong(13.0);
    let galley = ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER));
    let lead = if icon.is_some() { 22.0 } else { 0.0 };
    let size = vec2(galley.size().x + lead + 26.0, 32.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let (hover, press) = animate(ui, &response);
    let (fill, ink) = match kind {
        Kind::Primary => (mix(p.accent, p.base, 0.14 * (1.0 - hover)), p.on_accent),
        Kind::Normal => (p.tint(0.09 + 0.09 * hover), p.text),
    };
    let shape = rect.shrink(1.5 * press);
    ui.painter().rect_filled(shape, 9.0, fill);
    if let Some(icon) = icon {
        style::symbol(ui.painter(), pos2(shape.left() + 20.0, shape.center().y), icon, 13.0, ink);
    }
    let at = pos2(shape.left() + 13.0 + lead, shape.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, ink);
    response
}

pub fn round_button(ui: &mut Ui, rect: Rect, id: egui::Id, icon: char, filled: bool, p: &Palette) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    let (hover, press) = animate(ui, &response);
    let radius = rect.width() / 2.0 + hover - 2.0 * press;
    let (fill, ink) = if filled {
        (p.accent, p.on_accent)
    } else {
        (p.tint(0.12 * hover), mix(p.text.gamma_multiply(0.85), p.text, hover))
    };
    ui.painter().circle_filled(rect.center(), radius, fill);
    style::symbol(ui.painter(), rect.center(), icon, rect.width() * 0.43, ink);
    response
}

pub fn icon_tab(ui: &mut Ui, id: egui::Id, selected: bool, icon: char, p: &Palette) -> Response {
    let (_, rect) = ui.allocate_space(vec2(36.0, 30.0));
    let response = ui.interact(rect, id, Sense::click());
    let (hover, press) = animate(ui, &response);
    let on = ui.ctx().animate_bool_with_time(id.with("choisi"), selected, 0.2);
    let shape = rect.shrink(1.5 * press);
    ui.painter().rect_filled(shape, 9.0, mix(p.tint(0.10 * hover), p.accent, on));
    let ink = mix(mix(p.dim, p.text, hover), p.on_accent, on);
    style::symbol(ui.painter(), shape.center(), icon, 15.0, ink);
    response
}

pub fn movable_tab(ui: &mut Ui, id: egui::Id, selected: bool, text: &str, p: &Palette) -> Response {
    let font = style::strong(13.5);
    let galley = ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER));
    let size = vec2(galley.size().x + 22.0, 30.0);
    let (_, rect) = ui.allocate_space(size);
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let (hover, _) = animate(ui, &response);
    let on = ui.ctx().animate_bool_with_time(id.with("choisi"), selected, 0.2);

    let origin = ui.min_rect().left();
    let pointer = response.interact_pointer_pos().filter(|_| response.dragged());
    let target = pointer.map_or(rect.left() - origin, |at| at.x - size.x / 2.0 - origin);
    let duration = if pointer.is_some() { 0.0 } else { 0.16 };
    let x = origin + ui.ctx().animate_value_with_time(id.with("place"), target, duration);
    let shape = Rect::from_min_size(pos2(x, rect.top()), size);

    let held = if pointer.is_some() { 0.18 } else { 0.08 * hover * (1.0 - on) };
    ui.painter().rect_filled(shape.shrink2(vec2(1.0, 2.0)), 8.0, p.tint(held));
    let ink = mix(mix(p.dim, p.text, hover), p.text, on);
    let at = pos2(shape.center().x - galley.size().x / 2.0, shape.top() + 5.0);
    ui.painter().galley(at, galley, ink);
    if on > 0.01 {
        let mark = Rect::from_center_size(
            pos2(shape.center().x, shape.bottom() - 2.0),
            vec2((size.x - 22.0) * on, 2.5),
        );
        ui.painter().rect_filled(mark, 1.25, p.accent);
    }
    response
}

pub fn toggle(ui: &mut Ui, value: &mut bool, label: &str, p: &Palette) -> bool {
    let galley = ui.fonts(|f| {
        f.layout_no_wrap(label.to_owned(), style::text(13.5), Color32::PLACEHOLDER)
    });
    let size = vec2(52.0 + galley.size().x, 26.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    let on = ui.ctx().animate_bool_with_time(response.id, *value, 0.18);
    let (hover, _) = animate(ui, &response);
    let track = Rect::from_min_size(pos2(rect.left(), rect.center().y - 10.0), vec2(38.0, 20.0));
    ui.painter().rect_filled(track, 10.0, mix(p.tint(0.18 + 0.1 * hover), p.accent, on));
    let knob = pos2(track.left() + 10.0 + 18.0 * on, track.center().y);
    ui.painter().circle_filled(knob, 7.0 + hover, mix(p.text, p.on_accent, on));
    let at = pos2(track.right() + 12.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, p.text);
    response.changed()
}

pub fn device_row(
    ui: &mut Ui,
    id: egui::Id,
    icon: char,
    selected: bool,
    name: &str,
    width: f32,
    p: &Palette,
) -> (Rect, bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let clickable = Rect::from_min_size(rect.min, vec2(width.min(rect.width()), rect.height()));
    let response = ui.interact(clickable, id, Sense::click());
    let (hover, _) = animate(ui, &response);
    let on = ui.ctx().animate_bool_with_time(id.with("choisi"), selected, 0.18);
    ui.painter().rect_filled(rect.shrink2(vec2(0.0, 1.0)), 10.0, p.tint(0.07 * hover + 0.06 * on));

    let badge = pos2(rect.left() + 21.0, rect.center().y);
    ui.painter().circle_filled(badge, 13.0, mix(p.tint(0.10), p.accent, on));
    style::symbol(ui.painter(), badge, icon, 12.5, mix(p.dim, p.on_accent, on));
    let ink = mix(p.dim, p.text, on.max(0.6 * hover + 0.3));
    let label = Rect::from_min_max(pos2(rect.left() + 44.0, rect.top()), pos2(clickable.right() - 30.0, rect.bottom()));
    let used = style::line(ui, label, name, style::text(13.5), ink);
    if on > 0.01 {
        let tick = pos2(label.left() + used + 14.0, rect.center().y);
        style::symbol(ui.painter(), tick, glyph::CHECK, 12.0 * on, p.text);
    }
    (rect, response.clicked())
}

pub fn card(ui: &mut Ui, title: &str, p: &Palette, content: impl FnOnce(&mut Ui)) {
    ui.add_space(2.0);
    ui.label(egui::RichText::new(title).font(style::strong(14.0)).color(p.text));
    egui::Frame::none()
        .fill(p.tint(0.055))
        .rounding(14.0)
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
    ui.add_space(8.0);
}

pub fn meter(ui: &Ui, rect: Rect, level: f32, p: &Palette) {
    let radius = rect.height() / 2.0;
    ui.painter().rect_filled(rect, radius, p.tint(0.12));
    let filled = rect.width() * level.sqrt().clamp(0.0, 1.0);
    if filled > 1.0 {
        let bar = Rect::from_min_size(rect.min, Vec2::new(filled, rect.height()));
        ui.painter().rect_filled(bar, radius, p.accent);
    }
}

pub fn search(ui: &mut Ui, query: &mut String, focus: &mut bool, p: &Palette) -> bool {
    let id = egui::Id::new("recherche");
    let typed = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(_))));
    if *focus || (typed && !ui.ctx().wants_keyboard_input()) {
        ui.memory_mut(|m| m.request_focus(id));
        *focus = false;
    }
    let active = ui.memory(|m| m.has_focus(id));
    let glow = ui.ctx().animate_bool_with_time(id.with("halo"), active, 0.18);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
    ui.painter().rect_filled(rect, 11.0, p.tint(0.07 + 0.04 * glow));
    if glow > 0.01 {
        let edge = Stroke::new(1.2_f32, p.accent.gamma_multiply(0.8 * glow));
        ui.painter().rect_stroke(rect.shrink(0.6), 11.0, edge);
    }
    let lens = pos2(rect.left() + 20.0, rect.center().y);
    style::symbol(ui.painter(), lens, glyph::SEARCH, 13.0, mix(p.dim, p.text, glow));

    let field = Rect::from_min_max(rect.min + vec2(38.0, 8.0), rect.max - vec2(40.0, 6.0));
    let edit = ui.put(
        field,
        egui::TextEdit::singleline(query)
            .id(id)
            .frame(false)
            .font(style::text(14.0))
            .hint_text(egui::RichText::new("Rechercher").color(p.dim))
            .desired_width(field.width()),
    );
    if !query.is_empty() {
        let area = Rect::from_center_size(pos2(rect.right() - 20.0, rect.center().y), vec2(24.0, 24.0));
        if round_button(ui, area, id.with("vider"), glyph::CLOSE, false, p).clicked() {
            query.clear();
        }
    }
    edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}
