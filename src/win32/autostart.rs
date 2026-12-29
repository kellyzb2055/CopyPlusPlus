use super::controls::to_wide;
use std::ptr;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};

const RUN_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "CopyPlusPlus";

pub fn set_autostart(enabled: bool) {
    let path_w = to_wide(RUN_PATH);
    let name_w = to_wide(VALUE_NAME);
    let mut hkey: HKEY = ptr::null_mut();

    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            path_w.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if status != 0 {
        return;
    }

    unsafe {
        if enabled {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\" /AutoStart", exe.display());
                let cmd_w = to_wide(&cmd);
                let byte_len = (cmd_w.len() * std::mem::size_of::<u16>()) as u32;
                RegSetValueExW(
                    hkey,
                    name_w.as_ptr(),
                    0,
                    REG_SZ,
                    cmd_w.as_ptr() as *const u8,
                    byte_len,
                );
            }
        } else {
            RegDeleteValueW(hkey, name_w.as_ptr());
        }
        RegCloseKey(hkey);
    }
}
