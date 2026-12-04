use std::ffi::c_void;
use windows::{
    core::{s, w, HSTRING},
    Win32::{
        Foundation::{GetLastError, BOOL, ERROR_ALREADY_EXISTS, HWND, POINT},
        Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn},
        System::{
            LibraryLoader::{GetModuleHandleW, GetProcAddress},
            SystemInformation::GetLocalTime,
            Threading::CreateMutexW,
        },
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
};

pub fn single_instance() -> bool {
    unsafe {
        match CreateMutexW(None, false, w!("Local\\trtmenu-instance")) {
            Ok(_) => GetLastError() != ERROR_ALREADY_EXISTS,
            Err(_) => true,
        }
    }
}

pub fn screen_width() -> i32 {
    unsafe { GetSystemMetrics(SM_CXSCREEN) }
}

pub fn cursor_pos() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

pub fn keep_on_all_desktops(hwnd: HWND) {
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if style & WS_EX_TOOLWINDOW.0 != 0 && style & WS_EX_APPWINDOW.0 == 0 {
            return;
        }
        let visible = IsWindowVisible(hwnd).as_bool();
        if visible {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        let style = (style | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0;
        SetWindowLongW(hwnd, GWL_EXSTYLE, style as i32);
        if visible {
            let _ = ShowWindow(hwnd, SW_SHOWNA);
        }
    }
}

pub fn place_topmost(hwnd: HWND, [x, y, w, h]: [i32; 4]) {
    unsafe {
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
    }
}

pub fn focus(hwnd: HWND) {
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
}

pub fn set_round_region(hwnd: HWND, [l, t, r, b]: [i32; 4], radius: i32) {
    unsafe {
        let region = CreateRoundRectRgn(l, t, r + 1, b + 1, radius * 2, radius * 2);
        SetWindowRgn(hwnd, region, true);
    }
}

pub fn set_blur(hwnd: HWND, enabled: bool, light: bool) {
    #[repr(C)]
    struct AccentPolicy {
        state: u32,
        flags: u32,
        color: u32,
        animation: u32,
    }
    #[repr(C)]
    struct CompositionData {
        attribute: u32,
        data: *mut c_void,
        size: usize,
    }
    type SetComposition = unsafe extern "system" fn(HWND, *mut CompositionData) -> BOOL;

    const WCA_ACCENT_POLICY: u32 = 19;
    const ACCENT_ACRYLIC: u32 = 4;

    unsafe {
        let Ok(user32) = GetModuleHandleW(w!("user32.dll")) else { return };
        let Some(proc) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) else { return };
        let set: SetComposition = std::mem::transmute(proc);
        let mut accent = AccentPolicy {
            state: if enabled { ACCENT_ACRYLIC } else { 0 },
            flags: 0,
            color: if light { 0x40FF_FFFF } else { 0x4000_0000 },
            animation: 0,
        };
        let mut data = CompositionData {
            attribute: WCA_ACCENT_POLICY,
            data: &mut accent as *mut _ as *mut c_void,
            size: std::mem::size_of::<AccentPolicy>(),
        };
        let _ = set(hwnd, &mut data);
    }
}

pub struct Clock {
    pub time: String,
    pub date: String,
    pub seconds: u16,
}

pub fn clock() -> Clock {
    const DAYS: [&str; 7] = ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"];
    const MONTHS: [&str; 12] = [
        "janvier", "février", "mars", "avril", "mai", "juin",
        "juillet", "août", "septembre", "octobre", "novembre", "décembre",
    ];
    let t = unsafe { GetLocalTime() };
    Clock {
        time: format!("{:02}:{:02}", t.wHour, t.wMinute),
        date: format!(
            "{} {} {}",
            DAYS[t.wDayOfWeek as usize % 7],
            t.wDay,
            MONTHS[(t.wMonth as usize).saturating_sub(1) % 12],
        ),
        seconds: t.wSecond,
    }
}

pub fn launch(target: &str) {
    shell(target, None);
}

pub fn reveal(path: &str) {
    shell("explorer.exe", Some(&format!("/select,\"{path}\"")));
}

fn shell(file: &str, arguments: Option<&str>) {
    let arguments = arguments.map(HSTRING::from);
    unsafe {
        ShellExecuteW(
            HWND::default(),
            w!("open"),
            &HSTRING::from(file),
            arguments.as_ref().map_or(windows::core::PCWSTR::null(), |a| windows::core::PCWSTR(a.as_ptr())),
            None,
            SW_SHOWNORMAL,
        );
    }
}
