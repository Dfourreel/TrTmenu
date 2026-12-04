use eframe::egui;
use std::{sync::mpsc, thread};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub const MOD_ALT_KEY: u32 = 1;
pub const MOD_CTRL: u32 = 2;
pub const MOD_SHIFT_KEY: u32 = 4;

const WM_REBIND: u32 = WM_APP + 1;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Audio,
    Menu,
}

pub enum Event {
    Pressed(Action),
    Registered(Action, bool),
}

pub struct Hotkey {
    thread_id: u32,
    pub events: mpsc::Receiver<Event>,
}

fn action(id: usize) -> Action {
    if id == Action::Audio as usize {
        Action::Audio
    } else {
        Action::Menu
    }
}

impl Hotkey {
    pub fn spawn(ctx: egui::Context) -> Self {
        let (tx, events) = mpsc::channel();
        let (id_tx, id_rx) = mpsc::channel();
        thread::spawn(move || unsafe {
            let mut msg = MSG::default();
            let _ = PeekMessageW(&mut msg, HWND::default(), WM_USER, WM_USER, PM_NOREMOVE);
            let _ = id_tx.send(GetCurrentThreadId());

            while GetMessageW(&mut msg, HWND::default(), 0, 0).0 > 0 {
                let event = match msg.message {
                    WM_HOTKEY => Event::Pressed(action(msg.wParam.0)),
                    WM_REBIND => {
                        let id = msg.wParam.0;
                        let (mods, vk) = ((msg.lParam.0 >> 16) as u32, (msg.lParam.0 & 0xFFFF) as u32);
                        let _ = UnregisterHotKey(HWND::default(), id as i32);
                        let ok = vk == 0
                            || RegisterHotKey(
                                HWND::default(),
                                id as i32,
                                HOT_KEY_MODIFIERS(mods) | MOD_NOREPEAT,
                                vk,
                            )
                            .is_ok();
                        Event::Registered(action(id), ok)
                    }
                    _ => continue,
                };
                if tx.send(event).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self { thread_id: id_rx.recv().unwrap_or(0), events }
    }

    pub fn bind(&self, action: Action, mods: u32, vk: u32) {
        let packed = ((mods as isize) << 16) | vk as isize;
        unsafe {
            let _ = PostThreadMessageW(
                self.thread_id,
                WM_REBIND,
                WPARAM(action as usize),
                LPARAM(packed),
            );
        }
    }
}

pub fn label(mods: u32, vk: u32) -> String {
    if vk == 0 {
        return "Aucune".into();
    }
    let mut s = String::new();
    for (bit, name) in [(MOD_CTRL, "Ctrl+"), (MOD_ALT_KEY, "Alt+"), (MOD_SHIFT_KEY, "Maj+")] {
        if mods & bit != 0 {
            s.push_str(name);
        }
    }
    match vk {
        0x20 => s.push_str("Espace"),
        0x70..=0x7B => s.push_str(&format!("F{}", vk - 0x6F)),
        _ => s.push(char::from_u32(vk).unwrap_or('?')),
    }
    s
}

pub fn virtual_key(key: egui::Key) -> Option<u32> {
    if key == egui::Key::Space {
        return Some(0x20);
    }
    let name = key.name();
    let mut chars = name.chars();
    let first = chars.next()?;
    if name.len() == 1 && first.is_ascii_alphanumeric() {
        return Some(first.to_ascii_uppercase() as u32);
    }
    let n: u32 = name.strip_prefix('F')?.parse().ok()?;
    (1..=12).contains(&n).then(|| 0x6F + n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_and_labels_keys() {
        assert_eq!(virtual_key(egui::Key::S), Some(0x53));
        assert_eq!(virtual_key(egui::Key::Num7), Some(0x37));
        assert_eq!(virtual_key(egui::Key::F9), Some(0x78));
        assert_eq!(virtual_key(egui::Key::Space), Some(0x20));
        assert_eq!(virtual_key(egui::Key::Escape), None);
        assert_eq!(label(MOD_CTRL | MOD_ALT_KEY, 0x53), "Ctrl+Alt+S");
        assert_eq!(label(0, 0x71), "F2");
        assert_eq!(label(0, 0), "Aucune");
    }
}
