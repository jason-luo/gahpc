//! Thin wrapper over the C ABI exported by `ahpc-rs`.
//!
//! The engine owns a single global proxy handle, exactly like the Swift
//! `RustBridge`: `ahpc_start` binds the listener synchronously and returns an
//! error code, `ahpc_status` only reports whether that handle is alive.

pub enum StartError {
    Config,
    AlreadyRunning,
}

impl From<i32> for StartError {
    fn from(code: i32) -> Self {
        match code {
            -2 => StartError::AlreadyRunning,
            _ => StartError::Config,
        }
    }
}

pub fn start(config_json: &str) -> Result<(), StartError> {
    // serde_json output is UTF-8 and cannot contain an interior NUL.
    let json = std::ffi::CString::new(config_json).expect("config JSON has no NUL");
    match ahpc::ahpc_start(json.as_ptr()) {
        0 => Ok(()),
        code => Err(StartError::from(code)),
    }
}

pub fn stop() -> bool {
    // -3 means "not running", which is still the desired end state.
    matches!(ahpc::ahpc_stop(), 0 | -3)
}

pub fn status() -> bool {
    ahpc::ahpc_status() == 1
}
