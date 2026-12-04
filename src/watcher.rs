use crate::win32;
use eframe::egui;
use std::{
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};
use windows::Win32::Foundation::HWND;

#[derive(Clone, Default)]
pub struct Watcher {
    zone: Arc<Mutex<[i32; 4]>>,
}

pub fn contains([l, t, r, b]: [i32; 4], (x, y): (i32, i32)) -> bool {
    x >= l && x <= r && y >= t && y <= b
}

impl Watcher {
    pub fn spawn(hwnd: HWND, ctx: egui::Context) -> Self {
        let watcher = Self::default();
        let zone = watcher.zone.clone();
        let handle = hwnd.0 as isize;
        thread::spawn(move || {
            let mut inside = false;
            let mut tick = 0u32;
            loop {
                thread::sleep(Duration::from_millis(40));
                let now = contains(*zone.lock().unwrap(), win32::cursor_pos());
                if now != inside {
                    inside = now;
                    ctx.request_repaint();
                }
                tick = tick.wrapping_add(1);
                if tick % 12 == 0 {
                    win32::keep_on_all_desktops(HWND(handle as *mut _));
                }
            }
        });
        watcher
    }

    pub fn watch(&self, zone: [i32; 4]) {
        *self.zone.lock().unwrap() = zone;
    }
}
