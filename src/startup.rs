use windows::{core::w, Win32::System::Registry::*};

pub fn set_startup(enable: bool) -> windows::core::Result<()> {
    unsafe {
        let mut key = HKEY::default();
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            0,
            KEY_SET_VALUE,
            &mut key,
        )
        .ok()?;

        let result = if enable {
            let exe = std::env::current_exe().unwrap_or_default();
            let value: Vec<u8> = format!("\"{}\"", exe.display())
                .encode_utf16()
                .chain(Some(0))
                .flat_map(u16::to_le_bytes)
                .collect();
            RegSetValueExW(key, w!("trtmenu"), 0, REG_SZ, Some(&value)).ok()
        } else {
            let _ = RegDeleteValueW(key, w!("trtmenu"));
            Ok(())
        };

        let _ = RegCloseKey(key);
        result
    }
}
