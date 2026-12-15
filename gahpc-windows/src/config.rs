//! Client configuration: portable file next to the exe, otherwise
//! `%APPDATA%\ahpc\client.json`, with an optional `--config` override.
//!
//! `auth_key` is never written back to this file. It lives in a DPAPI blob
//! beside it (see `secret.rs`), mirroring the macOS Keychain behaviour.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientConfig {
    #[serde(rename = "proxy_server_address", default)]
    pub proxy_server_address: String,
    #[serde(rename = "proxy_server_port", default = "default_server_port")]
    pub proxy_server_port: u16,
    #[serde(rename = "bind_address", default = "default_bind_address")]
    pub bind_address: String,
    #[serde(rename = "listen_port", default = "default_listen_port")]
    pub listen_port: u16,
    #[serde(rename = "rsa_public_key", default)]
    pub rsa_public_key: String,
    #[serde(default = "default_cipher")]
    pub cipher: String,
    #[serde(default = "default_timeout")]
    pub timeout: u64,
    #[serde(default = "default_workers")]
    pub workers: usize,
    /// UI-only preference; the Rust engine ignores this unknown field.
    #[serde(rename = "auto_start", default)]
    pub auto_start: bool,
    /// Legacy plaintext value, accepted for migration but never serialized.
    #[serde(rename = "auth_key", default, skip_serializing)]
    pub auth_key: String,
}

fn default_server_port() -> u16 {
    443
}
fn default_bind_address() -> String {
    "127.0.0.1".into()
}
fn default_listen_port() -> u16 {
    8089
}
fn default_cipher() -> String {
    "aes-256-ctr".into()
}
fn default_timeout() -> u64 {
    240
}
fn default_workers() -> usize {
    2
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            proxy_server_address: String::new(),
            proxy_server_port: default_server_port(),
            bind_address: default_bind_address(),
            listen_port: default_listen_port(),
            rsa_public_key: String::new(),
            cipher: default_cipher(),
            timeout: default_timeout(),
            workers: default_workers(),
            auto_start: false,
            auth_key: String::new(),
        }
    }
}

impl ClientConfig {
    /// Mirror of `ConfigModel.normalized()` in the macOS app.
    pub fn normalize(&mut self) {
        self.proxy_server_address = self.proxy_server_address.trim().to_string();
        self.bind_address = self.bind_address.trim().to_string();
        // Saved configs sometimes contain a literal `\n` sequence.
        self.rsa_public_key = self
            .rsa_public_key
            .replace("\\n", "\n")
            .trim()
            .to_string();
    }

    /// Same guard the macOS menu uses before starting: never expose a proxy
    /// to the LAN without an explicit settings step (Windows has no settings
    /// window, so we simply refuse and log).
    pub fn is_exposing_to_lan(&self) -> bool {
        let bind = self.bind_address.to_ascii_lowercase();
        bind != "::1" && bind != "localhost" && !bind.starts_with("127.")
    }

    pub fn validation_error(&self) -> Option<&'static str> {
        if self.proxy_server_address.is_empty() {
            return Some("代理服务器地址为空");
        }
        if self.proxy_server_address.contains(char::is_whitespace)
            || self.proxy_server_address.contains("://")
            || self.proxy_server_address.contains('/')
        {
            return Some("代理服务器地址只能是主机名或 IP，不要带协议前缀或路径");
        }
        if self.proxy_server_port == 0 {
            return Some("代理服务器端口必须在 1-65535 之间");
        }
        if self.listen_port == 0 {
            return Some("本地监听端口必须在 1-65535 之间");
        }
        if self.bind_address.is_empty() {
            return Some("本地绑定地址为空");
        }
        if !self.rsa_public_key.contains("-----BEGIN PUBLIC KEY-----")
            && !self.rsa_public_key.contains("-----BEGIN RSA PUBLIC KEY-----")
        {
            return Some("RSA 公钥不是 PEM 格式");
        }
        if !(30..=600).contains(&self.timeout) {
            return Some("超时时间必须在 30-600 秒之间");
        }
        if !(1..=16).contains(&self.workers) {
            return Some("工作线程数必须在 1-16 之间");
        }
        None
    }

    /// Payload handed to `ahpc_start` — auth key is injected in memory only.
    pub fn to_engine_json(&self) -> Result<String, serde_json::Error> {
        #[derive(Serialize)]
        struct EngineView<'a> {
            #[serde(rename = "proxy_server_address")]
            proxy_server_address: &'a str,
            #[serde(rename = "proxy_server_port")]
            proxy_server_port: u16,
            #[serde(rename = "bind_address")]
            bind_address: &'a str,
            #[serde(rename = "listen_port")]
            listen_port: u16,
            #[serde(rename = "rsa_public_key")]
            rsa_public_key: &'a str,
            cipher: &'a str,
            timeout: u64,
            workers: usize,
            #[serde(rename = "auth_key")]
            auth_key: &'a str,
        }
        serde_json::to_string(&EngineView {
            proxy_server_address: &self.proxy_server_address,
            proxy_server_port: self.proxy_server_port,
            bind_address: &self.bind_address,
            listen_port: self.listen_port,
            rsa_public_key: &self.rsa_public_key,
            cipher: &self.cipher,
            timeout: self.timeout,
            workers: self.workers,
            auth_key: &self.auth_key,
        })
    }
}

/// Resolve the config path: explicit flag > portable `exe_dir/client.json` >
/// `%APPDATA%\ahpc\client.json`.
pub fn resolve_config_path(explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(path) = explicit {
        return Ok(path.to_path_buf());
    }
    let exe_dir = std::env::current_exe()
        .map_err(|e| format!("无法取得 exe 路径: {e}"))?
        .parent()
        .ok_or_else(|| "exe 路径没有父目录".to_string())?
        .to_path_buf();
    let portable = exe_dir.join("client.json");
    if portable.is_file() {
        return Ok(portable);
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| exe_dir.join("portable-data"));
    Ok(base.join("ahpc").join("client.json"))
}

pub fn secret_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name("auth_key.bin")
}

pub fn load(path: &Path) -> Result<ClientConfig, String> {
    if !path.is_file() {
        return Ok(ClientConfig::default());
    }
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("读取配置失败 {}: {e}", path.display()))?;
    let mut config: ClientConfig = serde_json::from_str(&raw)
        .map_err(|e| format!("解析配置失败 {}: {e}", path.display()))?;
    config.normalize();
    Ok(config)
}

pub fn save(path: &Path, config: &ClientConfig) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("创建配置目录失败 {}: {e}", dir.display()))?;
    }
    let json = serde_json::to_string_pretty(config)
        .map_err(|e| format!("序列化配置失败: {e}"))?;
    std::fs::write(path, json)
        .map_err(|e| format!("写入配置失败 {}: {e}", path.display()))
}
