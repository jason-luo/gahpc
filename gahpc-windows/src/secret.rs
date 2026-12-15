//! DPAPI protection for `auth_key`.
//!
//! The blob is bound to the current Windows user, so another account on the
//! same machine cannot decrypt it. This is the Windows counterpart of the
//! macOS Keychain entry; no third-party crypto dependency is pulled in.

use std::path::Path;
use std::ptr;
use windows_sys::Win32::Foundation::{GetLastError, LocalFree};
use windows_sys::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};

fn last_error(operation: &str) -> String {
    format!("{operation} 失败，Windows 错误码 {}", unsafe { GetLastError() })
}

fn encrypt(plain: &[u8]) -> Result<Vec<u8>, String> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: plain.len() as u32,
        pbData: plain.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &input,
            ptr::null(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(last_error("DPAPI 加密"));
    }
    let bytes =
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    unsafe {
        LocalFree(output.pbData as *mut std::ffi::c_void);
    }
    Ok(bytes)
}

fn decrypt(blob: &[u8]) -> Result<Vec<u8>, String> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: blob.len() as u32,
        pbData: blob.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(last_error("DPAPI 解密"));
    }
    let bytes =
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    unsafe {
        LocalFree(output.pbData as *mut std::ffi::c_void);
    }
    Ok(bytes)
}

/// Load the DPAPI blob next to `config_path`. `None` means "not stored yet".
pub fn load_key(config_path: &Path) -> Result<Option<String>, String> {
    let path = crate::config::secret_path(config_path);
    if !path.is_file() {
        return Ok(None);
    }
    let blob = std::fs::read(&path)
        .map_err(|e| format!("读取 auth_key 密文失败 {}: {e}", path.display()))?;
    let plain = decrypt(&blob)?;
    String::from_utf8(plain).map(Some).map_err(|_| "auth_key 密文内容无效".to_string())
}

/// Persist the key as a DPAPI blob. An empty key removes any stale blob.
pub fn store_key(config_path: &Path, key: &str) -> Result<(), String> {
    let path = crate::config::secret_path(config_path);
    if key.is_empty() {
        if path.is_file() {
            let _ = std::fs::remove_file(&path);
        }
        return Ok(());
    }
    let blob = encrypt(key.as_bytes())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("创建密钥目录失败 {}: {e}", dir.display()))?;
    }
    std::fs::write(&path, blob)
        .map_err(|e| format!("写入 auth_key 密文失败 {}: {e}", path.display()))
}
