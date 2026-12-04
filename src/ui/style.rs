use eframe::egui::{
    self, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2, Rect, Ui,
};

pub mod glyph {
    pub const PLAY: char = '\u{E768}';
    pub const PAUSE: char = '\u{E769}';
    pub const NEXT: char = '\u{E893}';
    pub const PREVIOUS: char = '\u{E892}';
    pub const SPEAKER: char = '\u{E767}';
    pub const MICROPHONE: char = '\u{E720}';
    pub const SETTINGS: char = '\u{E713}';
    pub const SEARCH: char = '\u{E721}';
    pub const ADD: char = '\u{E710}';
    pub const CLOSE: char = '\u{E711}';
    pub const CHECK: char = '\u{E73E}';
    pub const MUSIC: char = '\u{E8D6}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const FILE: char = '\u{E8E5}';
    pub const LIST: char = '\u{E71D}';
    pub const DELETE: char = '\u{E74D}';
    pub const REFRESH: char = '\u{E72C}';
    pub const PHOTO: char = '\u{E91B}';
    pub const POWER: char = '\u{E7E8}';
}

fn semibold() -> FontFamily {
    FontFamily::Name("gras".into())
}

fn symbols() -> FontFamily {
    FontFamily::Name("symboles".into())
}

pub fn strong(size: f32) -> FontId {
    FontId::new(size, semibold())
}

pub fn text(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn install(ctx: &egui::Context) {
    let directory = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()) + "\\Fonts\\";
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    for (name, family, files) in [
        ("segoe", FontFamily::Proportional, &["segoeui.ttf"][..]),
        ("segoe_gras", semibold(), &["seguisb.ttf", "segoeui.ttf"][..]),
        ("fluent", symbols(), &["SegoeIcons.ttf", "segmdl2.ttf"][..]),
    ] {
        let found = files.iter().find_map(|f| std::fs::read(directory.clone() + f).ok());
        let mut chain = Vec::new();
        if let Some(bytes) = found {
            fonts.font_data.insert(name.into(), FontData::from_owned(bytes));
            chain.push(name.to_owned());
        }
        chain.extend(fallback.iter().cloned());
        fonts.families.insert(family, chain);
    }
    ctx.set_fonts(fonts);
}

pub fn symbol(painter: &Painter, center: Pos2, glyph: char, size: f32, color: Color32) {
    painter.text(center, Align2::CENTER_CENTER, glyph, FontId::new(size, symbols()), color);
}

pub fn line(ui: &Ui, area: Rect, value: &str, font: FontId, color: Color32) -> f32 {
    let mut job = egui::text::LayoutJob::simple_singleline(value.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(area.width().max(0.0));
    let galley = ui.fonts(|f| f.layout_job(job));
    let width = galley.size().x;
    let at = egui::pos2(area.left(), area.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, color);
    width
}

pub fn equalizer(ui: &Ui, center: Pos2, playing: bool, level: f32, color: Color32) {
    let time = ui.input(|i| i.time) as f32;
    for i in 0..4 {
        let phase = (time * (6.0 + i as f32 * 1.9) + i as f32 * 1.7).sin() * 0.5 + 0.5;
        let height = if playing { 4.0 + 10.0 * level * (0.35 + 0.65 * phase) } else { 3.0 };
        let x = center.x - 6.75 + i as f32 * 4.5;
        let bar = Rect::from_center_size(egui::pos2(x, center.y), egui::vec2(2.5, height));
        ui.painter().rect_filled(bar, 1.25, color);
    }
}
