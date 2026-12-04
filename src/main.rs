#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod apps;
mod audio;
mod background;
mod config;
mod hotkey;
mod icons;
mod logo;
mod media;
mod startup;
mod ui;
mod watcher;
mod win32;

use eframe::egui;

fn main() -> eframe::Result<()> {
    if !win32::single_instance() {
        return Ok(());
    }
    let cfg = config::Config::load();

    if !cfg!(debug_assertions) {
        if let Err(e) = startup::set_startup(cfg.launch_at_startup) {
            eprintln!("démarrage automatique : {e}");
        }
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("trtmenu")
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top()
            .with_inner_size(app::TrtApp::window_size(&cfg)),
        ..Default::default()
    };
    eframe::run_native("trtmenu", options, Box::new(|cc| Ok(Box::new(app::TrtApp::new(cc, cfg)))))
}
