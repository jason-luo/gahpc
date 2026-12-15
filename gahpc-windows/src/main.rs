//! Windows tray shell for the shared AHP proxy engine.
//!
//! GUI subsystem: no console window is created. Diagnostics go to a small
//! log file next to the config instead.

#![windows_subsystem = "windows"]

mod app_log;
mod autostart;
mod bridge;
mod config;
mod secret;
mod tray;

use std::path::{Path, PathBuf};

struct Args {
    config: Option<PathBuf>,
    install_autostart: bool,
    uninstall_autostart: bool,
}

fn parse_args() -> Args {
    let mut args = Args {
        config: None,
        install_autostart: false,
        uninstall_autostart: false,
    };
    let mut iter = std::env::args().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-c" | "--config" => {
                if let Some(value) = iter.next() {
                    args.config = Some(PathBuf::from(value));
                }
            }
            "--install-autostart" => args.install_autostart = true,
            "--uninstall-autostart" => args.uninstall_autostart = true,
            // Passed by the HKCU Run entry; the tray is always shown anyway.
            "--tray" => {}
            _ => {}
        }
    }
    args
}

/// Load config and attach the DPAPI-protected auth key in memory only.
/// A legacy plaintext `auth_key` in client.json is migrated once and scrubbed
/// from every subsequent save (serde skips it on serialization).
fn load_config(path: &Path) -> config::ClientConfig {
    let mut config = match config::load(path) {
        Ok(config) => config,
        Err(e) => {
            eprintln!("[ERROR] {e}");
            app_log::error(&e);
            config::ClientConfig::default()
        }
    };

    match secret::load_key(path) {
        Ok(Some(key)) => config.auth_key = key,
        Ok(None) => {
            if !config.auth_key.is_empty() {
                if let Err(e) = secret::store_key(path, &config.auth_key) {
                    app_log::error(&format!("迁移 auth_key 到 DPAPI 失败: {e}"));
                } else if let Err(e) = config::save(path, &config) {
                    // Rewrites client.json with auth_key omitted so the
                    // plaintext copy does not survive the migration.
                    app_log::error(&format!("清除配置中的明文 auth_key 失败: {e}"));
                } else {
                    app_log::info("已将 auth_key 从明文迁移到 DPAPI 并清除配置中的副本");
                }
            }
        }
        Err(e) => app_log::error(&e),
    }
    config
}

fn main() {
    let args = parse_args();

    if args.install_autostart {
        match autostart::enable() {
            Ok(()) => eprintln!("autostart enabled"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if args.uninstall_autostart {
        match autostart::disable() {
            Ok(()) => eprintln!("autostart disabled"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }

    let config_path = match config::resolve_config_path(args.config.as_deref()) {
        Ok(path) => path,
        Err(e) => {
            eprintln!("[ERROR] {e}");
            std::process::exit(1);
        }
    };
    app_log::init(&config_path);
    let config = load_config(&config_path);
    let autostart_enabled = autostart::is_enabled();

    if let Err(e) = tray::run(config_path, config, autostart_enabled) {
        app_log::error(&e);
        eprintln!("[ERROR] {e}");
        std::process::exit(1);
    }
}
