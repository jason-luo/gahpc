//! Minimal file logger. No third-party logging framework: a few events per
//! session, so a small append-only file is enough and costs nothing at idle.

use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

static LOG_PATH: Mutex<Option<std::path::PathBuf>> = Mutex::new(None);

pub fn init(config_path: &Path) {
    let path = config_path.with_file_name("gahpc-windows.log");
    if let Ok(mut slot) = LOG_PATH.lock() {
        *slot = Some(path);
    }
}

pub fn info(message: &str) {
    write("INFO", message);
}

pub fn error(message: &str) {
    // Also mirror to stderr for `--config` runs from a terminal.
    eprintln!("[ERROR] {message}");
    write("ERROR", message);
}

fn write(level: &str, message: &str) {
    let guard = match LOG_PATH.lock() {
        Ok(guard) => guard,
        Err(_) => return,
    };
    let Some(path) = guard.as_ref() else { return };

    // Keep the file bounded; one rotating backup is enough for diagnostics.
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() > 256 * 1024 {
            let _ = std::fs::rename(path, path.with_extension("log.1"));
        }
    }

    let mut time: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut time) };

    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(
            file,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02} [{}] {}",
            time.wYear,
            time.wMonth,
            time.wDay,
            time.wHour,
            time.wMinute,
            time.wSecond,
            level,
            message
        );
    }
}
