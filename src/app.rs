use crate::{
    apps,
    audio::AudioRouter,
    background::{Background, Style},
    config::{Config, Pin, Slot, Theme},
    hotkey::{self, Action, Hotkey},
    icons::Icons,
    media::Media,
    ui,
    watcher::{self, Watcher},
    win32,
};
use eframe::egui::{self, pos2, vec2, Rect, Vec2};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    path::PathBuf,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use windows::Win32::Foundation::HWND;

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 28.0;
pub const PILL_HEIGHT: f32 = 40.0;
const HIDDEN: Vec2 = vec2(120.0, 5.0);
const CLOSE_DELAY: f64 = 0.35;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Hidden,
    Pill,
    Open,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    Desktop,
    Apps,
    Custom(usize),
    Sound,
    Settings,
}

impl From<Slot> for Tab {
    fn from(slot: Slot) -> Self {
        match slot {
            Slot::Desktop => Tab::Desktop,
            Slot::Apps => Tab::Apps,
            Slot::Custom(i) => Tab::Custom(i),
        }
    }
}

#[derive(Clone, Copy)]
pub enum Pick {
    Media,
    Files(usize),
    Folder(usize),
}

#[derive(Default)]
struct Spring {
    value: f32,
    speed: f32,
}

impl Spring {
    fn at(value: f32) -> Self {
        Self { value, speed: 0.0 }
    }

    fn step(&mut self, target: f32, omega: f32, dt: f32) -> bool {
        let damping = if target > self.value { 0.74 } else { 1.0 };
        let steps = (dt * 240.0).ceil().max(1.0);
        let h = dt / steps;
        for _ in 0..steps as u32 {
            let force = omega * omega * (target - self.value) - 2.0 * damping * omega * self.speed;
            self.speed += force * h;
            self.value += self.speed * h;
        }
        let moving = (target - self.value).abs() > 0.4 || self.speed.abs() > 4.0;
        if !moving {
            *self = Self::at(target);
        }
        moving
    }
}

pub struct TrtApp {
    pub cfg: Config,
    pub audio: AudioRouter,
    pub desktop: Vec<Pin>,
    pub installed: Vec<Pin>,
    pub icons: Icons,
    pub media: Media,
    pub logo: Option<((egui::Color32, u32), egui::TextureHandle)>,
    pub background: Option<Background>,
    pub tab: Tab,
    pub tab_since: f64,
    pub query: String,
    pub focus_search: bool,
    pub adding: bool,
    pub confirm_delete: bool,
    pub recording: Option<Action>,
    pub hotkey_ok: [bool; 2],
    pub dialog: Option<(Pick, mpsc::Receiver<Vec<PathBuf>>)>,
    pub toast: Option<(String, f64)>,
    hotkey: Hotkey,
    watcher: Option<Watcher>,
    mode: Mode,
    width: Spring,
    height: Spring,
    top: Spring,
    last_inside: f64,
    hover_since: Option<f64>,
    peek_until: f64,
    armed: bool,
    held_open: Option<f64>,
    frame_at: Instant,
    settling: bool,
    hwnd: Option<HWND>,
    placed: Option<[i32; 4]>,
    region: Option<([i32; 4], i32)>,
    blur: Option<(bool, bool)>,
}

impl TrtApp {
    pub fn new(cc: &eframe::CreationContext, cfg: Config) -> Self {
        let hwnd = match cc.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => Some(HWND(h.hwnd.get() as *mut _)),
            _ => None,
        };
        ui::install_fonts(&cc.egui_ctx);
        ui::apply_theme(&cc.egui_ctx, &cfg);
        let hotkey = Hotkey::spawn(cc.egui_ctx.clone());
        hotkey.bind(Action::Audio, cfg.hotkey_mods, cfg.hotkey_vk);
        hotkey.bind(Action::Menu, cfg.menu_mods, cfg.menu_vk);
        let mut app = Self {
            audio: AudioRouter::new(),
            desktop: apps::desktop(),
            installed: apps::installed(),
            icons: Icons::spawn(cc.egui_ctx.clone()),
            media: Media::spawn(cc.egui_ctx.clone()),
            logo: None,
            background: None,
            tab: Tab::Desktop,
            tab_since: 0.0,
            query: String::new(),
            focus_search: false,
            adding: false,
            confirm_delete: false,
            recording: None,
            hotkey_ok: [true; 2],
            dialog: None,
            toast: None,
            hotkey,
            watcher: hwnd.map(|h| Watcher::spawn(h, cc.egui_ctx.clone())),
            mode: Mode::Pill,
            width: Spring::at(cfg.pill_width),
            height: Spring::at(PILL_HEIGHT),
            top: Spring::at(GAP),
            last_inside: 0.0,
            hover_since: None,
            peek_until: 3.0,
            armed: true,
            held_open: None,
            frame_at: Instant::now(),
            settling: false,
            hwnd,
            placed: None,
            region: None,
            blur: None,
            cfg,
        };
        app.tab = app.first_tab();
        app.reload_background(&cc.egui_ctx);
        app
    }

    pub fn panel(&self) -> Vec2 {
        vec2(self.cfg.menu_width, self.cfg.menu_height)
    }

    pub fn window_size(cfg: &Config) -> Vec2 {
        vec2(cfg.menu_width + 2.0 * MARGIN, cfg.menu_height + GAP + MARGIN)
    }

    pub fn open_rect(&self) -> Rect {
        Rect::from_min_size(pos2(MARGIN, GAP), self.panel())
    }

    pub fn save(&mut self) {
        if let Err(e) = self.cfg.save() {
            self.toast = Some((format!("Réglages non enregistrés : {e}"), f64::MAX));
        }
    }

    pub fn notify(&mut self, message: impl Into<String>, now: f64) {
        self.toast = Some((message.into(), now + 2.2));
    }

    pub fn background_style(&self) -> Style {
        let divide = if self.cfg.blur { 3.0 } else { 1.0 };
        Style {
            size: [
                (self.cfg.menu_width / divide) as usize,
                (self.cfg.menu_height / divide) as usize,
            ],
            grayscale: self.cfg.grayscale,
            blur: self.cfg.blur,
            fps: self.cfg.video_fps,
        }
    }

    pub fn reload_background(&mut self, ctx: &egui::Context) {
        let style = self.background_style();
        self.background = self
            .cfg
            .media_path
            .clone()
            .map(|path| Background::start(path, style, ctx.clone()));
    }

    pub fn set_tab(&mut self, tab: Tab, now: f64) {
        if self.tab != tab {
            self.tab = tab;
            self.tab_since = now;
        }
        self.query.clear();
        self.adding = false;
        self.confirm_delete = false;
        self.recording = None;
        if tab == Tab::Sound {
            self.audio.refresh();
        }
    }

    pub fn toggle_audio(&mut self) {
        if self.audio.active() {
            self.audio.stop();
        } else {
            self.audio.start(&self.cfg.sources, self.cfg.audio_sink.as_deref());
        }
    }

    pub fn restart_audio(&mut self) {
        self.audio.error = None;
        if self.audio.active() {
            self.audio.stop();
            if !self.cfg.sources.is_empty() {
                self.toggle_audio();
            }
        }
    }

    pub fn set_hotkey(&mut self, action: Action, mods: u32, vk: u32) {
        match action {
            Action::Audio => (self.cfg.hotkey_mods, self.cfg.hotkey_vk) = (mods, vk),
            Action::Menu => (self.cfg.menu_mods, self.cfg.menu_vk) = (mods, vk),
        }
        self.hotkey.bind(action, mods, vk);
        self.save();
    }

    pub fn launch(&mut self, target: &str) {
        win32::launch(target);
        self.query.clear();
        self.mode = Mode::Pill;
        self.held_open = None;
        self.armed = false;
        self.last_inside = 0.0;
    }

    pub fn new_tab(&mut self, now: f64) -> usize {
        let name = format!("Onglet {}", self.cfg.tabs.len() + 1);
        let index = self.cfg.add_tab(name);
        self.set_tab(Tab::Custom(index), now);
        self.save();
        index
    }

    pub fn add_paths(&mut self, tab: usize, paths: &[PathBuf], now: f64) {
        let mut added = 0;
        for path in paths {
            added += self.cfg.pin(tab, apps::from_path(path)) as usize;
        }
        let message = match added {
            0 => "Déjà présent".to_owned(),
            1 => "1 raccourci ajouté".to_owned(),
            n => format!("{n} raccourcis ajoutés"),
        };
        self.notify(message, now);
        self.save();
    }

    pub fn pick(&mut self, what: Pick, ctx: &egui::Context) {
        if self.dialog.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            use crate::background::{IMAGE_EXTENSIONS, VIDEO_EXTENSIONS};
            let dialog = rfd::FileDialog::new();
            let chosen = match what {
                Pick::Media => {
                    let all: Vec<&str> =
                        IMAGE_EXTENSIONS.iter().chain(VIDEO_EXTENSIONS).copied().collect();
                    dialog.add_filter("Image ou vidéo", &all).pick_file().into_iter().collect()
                }
                Pick::Files(_) => dialog.pick_files().unwrap_or_default(),
                Pick::Folder(_) => dialog.pick_folders().unwrap_or_default(),
            };
            let _ = tx.send(chosen);
            ctx.request_repaint();
        });
        self.dialog = Some((what, rx));
    }

    pub fn first_tab(&self) -> Tab {
        self.cfg.order.first().map_or(Tab::Desktop, |s| Tab::from(*s))
    }

    fn open(&mut self, now: f64) {
        self.mode = Mode::Open;
        self.set_tab(self.first_tab(), now);
        self.tab_since = now;
        self.desktop = apps::desktop();
        self.audio.refresh();
    }

    fn close(&mut self) {
        self.mode = Mode::Pill;
        self.held_open = None;
        self.hover_since = None;
        self.query.clear();
        self.recording = None;
        self.adding = false;
    }

    fn handle_events(&mut self, ctx: &egui::Context, now: f64) {
        while let Ok(event) = self.hotkey.events.try_recv() {
            match event {
                hotkey::Event::Registered(action, ok) => self.hotkey_ok[action as usize] = ok,
                hotkey::Event::Pressed(Action::Audio) => {
                    self.toggle_audio();
                    self.peek_until = now + 1.8;
                    let state = if self.audio.active() { "activé" } else { "coupé" };
                    self.notify(format!("Retour son {state}"), now);
                }
                hotkey::Event::Pressed(Action::Menu) => {
                    if self.mode == Mode::Open {
                        self.close();
                        self.armed = false;
                    } else {
                        self.open(now);
                        self.held_open = Some(now);
                        self.focus_search = true;
                        if let Some(hwnd) = self.hwnd {
                            win32::focus(hwnd);
                        }
                    }
                }
            }
        }
        self.audio.poll();

        let finished = self.dialog.as_ref().and_then(|(what, rx)| match rx.try_recv() {
            Ok(paths) => Some((*what, paths)),
            Err(mpsc::TryRecvError::Disconnected) => Some((*what, Vec::new())),
            Err(mpsc::TryRecvError::Empty) => None,
        });
        if let Some((what, paths)) = finished {
            self.dialog = None;
            self.last_inside = now;
            match what {
                _ if paths.is_empty() => {}
                Pick::Media => {
                    self.cfg.media_path = Some(paths[0].to_string_lossy().into_owned());
                    self.save();
                    self.reload_background(ctx);
                }
                Pick::Files(tab) | Pick::Folder(tab) => self.add_paths(tab, &paths, now),
            }
        }

        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !dropped.is_empty() {
            if self.mode != Mode::Open {
                self.open(now);
            }
            let tab = match self.tab {
                Tab::Custom(i) => i,
                _ if !self.cfg.tabs.is_empty() => 0,
                _ => self.new_tab(now),
            };
            self.set_tab(Tab::Custom(tab), now);
            self.add_paths(tab, &dropped, now);
            self.last_inside = now;
        }
    }

    fn target(&self) -> (Vec2, f32) {
        match self.mode {
            Mode::Hidden => (HIDDEN, 0.0),
            Mode::Pill => (vec2(self.cfg.pill_width, PILL_HEIGHT), GAP),
            Mode::Open => (self.panel(), GAP),
        }
    }

    fn zone(&self, ppp: f32) -> [i32; 4] {
        let Some([x, y, w, _]) = self.placed else { return [0; 4] };
        let center = w as f32 / 2.0;
        let (half, bottom) = match self.mode {
            Mode::Hidden => (self.cfg.pill_width / 2.0, 5.0),
            _ => {
                let (size, top) = self.target();
                (size.x / 2.0 + 4.0, top + size.y + 4.0)
            }
        };
        [
            x + (center - half * ppp) as i32,
            y,
            x + (center + half * ppp) as i32,
            y + (bottom * ppp) as i32,
        ]
    }

    fn update_mode(&mut self, ctx: &egui::Context, inside: bool, now: f64) {
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        let dragging = ctx.input(|i| i.pointer.any_down() || !i.raw.hovered_files.is_empty());
        if !focused {
            self.recording = None;
        }
        if inside {
            self.last_inside = now;
        } else {
            self.armed = true;
            self.hover_since = None;
        }
        match self.mode {
            Mode::Hidden => {
                if inside || now < self.peek_until || !self.cfg.auto_hide {
                    self.mode = Mode::Pill;
                    self.last_inside = now;
                    if let (Some(hwnd), Some(frame)) = (self.hwnd, self.placed) {
                        win32::place_topmost(hwnd, frame);
                    }
                }
            }
            Mode::Pill => {
                if inside && self.armed {
                    let since = *self.hover_since.get_or_insert(now);
                    if now - since >= self.cfg.hover_delay as f64 {
                        self.open(now);
                    }
                } else if self.cfg.auto_hide
                    && !inside
                    && now >= self.peek_until
                    && now - self.last_inside >= self.cfg.hide_delay as f64
                {
                    self.mode = Mode::Hidden;
                }
            }
            Mode::Open => {
                let escape =
                    self.recording.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape));
                if inside {
                    self.held_open = None;
                }
                let busy = (focused && ctx.wants_keyboard_input() && !self.query.is_empty())
                    || self.recording.is_some()
                    || self.dialog.is_some()
                    || dragging;
                let leave = match self.held_open {
                    Some(since) => !focused && now - since > 0.6,
                    None => !inside && !busy && now - self.last_inside >= CLOSE_DELAY,
                };
                if escape || leave {
                    self.close();
                    self.armed = !escape;
                }
            }
        }
    }

    fn schedule(&self, ctx: &egui::Context, inside: bool, now: f64) {
        let mut next = f64::INFINITY;
        let mut at = |time: f64| {
            if time > now {
                next = next.min(time);
            }
        };
        match self.mode {
            Mode::Hidden => at(self.peek_until),
            Mode::Pill => {
                if let Some(since) = self.hover_since {
                    at(since + self.cfg.hover_delay as f64);
                }
                if self.cfg.auto_hide && !inside {
                    at(self.peek_until.max(self.last_inside + self.cfg.hide_delay as f64));
                }
            }
            Mode::Open => {
                if !inside {
                    at(self.last_inside + CLOSE_DELAY);
                    at(now + 0.25);
                }
            }
        }
        if self.mode != Mode::Hidden {
            if self.cfg.show_clock {
                at(now + 60.5 - win32::clock().seconds as f64);
            }
            if self.audio.active() {
                at(now + 1.0 / 20.0);
            }
            if self.cfg.show_media && self.media.track().is_some_and(|t| t.playing) {
                let rate = if self.mode == Mode::Open { 15.0 } else { 12.0 };
                at(now + 1.0 / rate);
            }
        }
        if let Some((_, until)) = &self.toast {
            at(*until);
        }
        if next.is_finite() {
            ctx.request_repaint_after(Duration::from_secs_f64((next - now).max(0.001)));
        }
    }

    fn sync_window(&mut self, ctx: &egui::Context, ppp: f32, rect: Rect, rounding: f32) {
        let Some(hwnd) = self.hwnd else { return };
        let size = Self::window_size(&self.cfg) * ppp;
        let (width, height) = (size.x.round() as i32, size.y.round() as i32);
        let free = win32::screen_width() as f32 - self.cfg.menu_width * ppp;
        let x = (free * self.cfg.position - MARGIN * ppp).round() as i32;
        let frame = [x, 0, width, height];
        let dragging = ctx.input(|i| i.pointer.any_down());
        if self.placed != Some(frame) && (!dragging || self.placed.is_none()) {
            win32::place_topmost(hwnd, frame);
            self.placed = Some(frame);
            self.region = None;
        }
        let px = |v: f32| (v * ppp).round() as i32;
        let region = (
            [px(rect.left()), px(rect.top()), px(rect.right()), px(rect.bottom())],
            px(rounding),
        );
        if self.region != Some(region) {
            win32::set_round_region(hwnd, region.0, region.1);
            self.region = Some(region);
        }
        let blur = (
            self.cfg.blur && self.cfg.media_path.is_none() && self.mode != Mode::Hidden,
            self.cfg.theme == Theme::Blanc,
        );
        if self.blur != Some(blur) {
            win32::set_blur(hwnd, blur.0, blur.1);
            self.blur = Some(blur);
        }
    }
}

impl eframe::App for TrtApp {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let interval = Duration::from_secs_f32(1.0 / self.cfg.max_fps);
        thread::sleep(interval.saturating_sub(self.frame_at.elapsed()));
        self.frame_at = Instant::now();
        let (now, dt) = ctx.input(|i| (i.time, i.stable_dt.min(0.05)));
        let ppp = ctx.pixels_per_point();
        self.handle_events(ctx, now);
        let icon_size = (self.cfg.tile_size * 0.44 * ppp).round() as u32;
        self.icons.pump(ctx, icon_size);

        let inside = watcher::contains(self.zone(ppp), win32::cursor_pos());
        self.update_mode(ctx, inside, now);

        let (size, top) = self.target();
        let omega = 24.0 * self.cfg.animation_speed;
        let moving = [
            self.width.step(size.x, omega, dt),
            self.height.step(size.y, omega, dt),
            self.top.step(top, omega, dt),
        ]
        .contains(&true);

        let window = Self::window_size(&self.cfg);
        let current = vec2(self.width.value.max(8.0), self.height.value.max(4.0));
        let rect = Rect::from_min_size(
            pos2((window.x - current.x) / 2.0, self.top.value.max(0.0)),
            current,
        );
        let rounding = (current.y / 2.0).min(self.cfg.radius);
        self.sync_window(ctx, ppp, rect, rounding);
        if let Some(watcher) = &self.watcher {
            watcher.watch(self.zone(ppp));
        }
        if let Some(background) = &self.background {
            let playing = match self.mode {
                Mode::Open => true,
                Mode::Pill => self.cfg.video_in_pill,
                Mode::Hidden => false,
            };
            background.set_playing(playing);
        }
        if self.toast.as_ref().is_some_and(|(_, until)| now >= *until) {
            self.toast = None;
        }

        let mode = self.mode;
        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |panel| ui::draw(self, panel, rect, rounding, mode));

        if moving {
            ctx.request_repaint();
        } else if self.settling {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        self.settling = moving;
        let inside = watcher::contains(self.zone(ppp), win32::cursor_pos());
        self.schedule(ctx, inside, now);
    }
}
