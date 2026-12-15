//! Login-time autostart via HKCU `Run` (no administrator rights required).

use std::ptr;
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, WIN32_ERROR};
use windows_sys::Win32::System::Registry::{
    RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
};

const RUN_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "gahpc-windows";

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn open_key(rights: u32) -> Result<HKEY, String> {
    let path = wide(RUN_PATH);
    let mut key: HKEY = ptr::null_mut();
    let code: WIN32_ERROR =
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, rights, &mut key) };
    if code != ERROR_SUCCESS {
        return Err(format!("打开自启注册表项失败，错误码 {code}"));
    }
    Ok(key)
}

fn launch_command() -> Result<Vec<u16>, String> {
    let exe = std::env::current_exe().map_err(|e| format!("无法取得 exe 路径: {e}"))?;
    // Quote the path so installations under "Program Files" still work.
    Ok(wide(&format!("\"{}\" --tray", exe.display())))
}

pub fn enable() -> Result<(), String> {
    let key = open_key(KEY_SET_VALUE)?;
    let name = wide(VALUE_NAME);
    let command = launch_command()?;
    let code: WIN32_ERROR = unsafe {
        RegSetValueExW(
            key,
            name.as_ptr(),
            0,
            REG_SZ,
            command.as_ptr() as *const u8,
            (command.len() * 2) as u32,
        )
    };
    unsafe {
        windows_sys::Win32::System::Registry::RegCloseKey(key);
    }
    if code != ERROR_SUCCESS {
        return Err(format!("写入自启注册表项失败，错误码 {code}"));
    }
    Ok(())
}

pub fn disable() -> Result<(), String> {
    let key = open_key(KEY_SET_VALUE)?;
    let name = wide(VALUE_NAME);
    let code: WIN32_ERROR = unsafe { RegDeleteValueW(key, name.as_ptr()) };
    unsafe {
        windows_sys::Win32::System::Registry::RegCloseKey(key);
    }
    if code != ERROR_SUCCESS {
        // ERROR_FILE_NOT_FOUND simply means autostart was already off.
        const ERROR_FILE_NOT_FOUND: WIN32_ERROR = 2;
        if code != ERROR_FILE_NOT_FOUND {
            return Err(format!("删除自启注册表项失败，错误码 {code}"));
        }
    }
    Ok(())
}

pub fn is_enabled() -> bool {
    let Ok(key) = open_key(KEY_QUERY_VALUE) else {
        return false;
    };
    let name = wide(VALUE_NAME);
    let mut size: u32 = 0;
    let code: WIN32_ERROR = unsafe {
        RegQueryValueExW(
            key,
            name.as_ptr(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut size,
        )
    };
    unsafe {
        windows_sys::Win32::System::Registry::RegCloseKey(key);
    }
    code == ERROR_SUCCESS
}
