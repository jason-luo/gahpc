//! Win32 system tray shell: one message-only window, one timer, no GUI toolkit.
//!
//! The window is created with `HWND_MESSAGE`, so it never appears in the
//! taskbar or Alt+Tab. `GetMessageW` blocks with zero CPU while idle; the only
//! periodic work is a 2 s `ahpc_status` poll, matching `ProxyController.swift`.

use crate::{app_log, autostart, bridge, config::ClientConfig};
use std::path::PathBuf;
use std::ptr;
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW,
    DefWindowProcW, DestroyIcon, DestroyMenu, DispatchMessageW, GetCursorPos, GetMessageW,
    KillTimer, PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow, SetTimer,
    TrackPopupMenuEx, TranslateMessage, HICON, HWND_MESSAGE, MF_CHECKED, MF_SEPARATOR, MF_STRING,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_COMMAND, WM_DESTROY, WM_NULL, WM_RBUTTONUP,
    WM_TIMER, WNDCLASSW,
};

const TRAY_UID: u32 = 1;
const WM_TRAYICON: u32 = WM_APP + 1;
const WM_PROXY_RESULT: u32 = WM_APP + 2;
const TIMER_ID: usize = 1;

const ID_TOGGLE: usize = 100;
const ID_CONFIG: usize = 101;
const ID_AUTOSTART: usize = 102;
const ID_EXIT: usize = 103;

static RUNNING_ICO: &[u8] = include_bytes!("../resources/tray_running.ico");
static STOPPED_ICO: &[u8] = include_bytes!("../resources/tray_stopped.ico");

struct AppState {
    hwnd: HWND,
    config_path: PathBuf,
    config: ClientConfig,
    running_icon: HICON,
    stopped_icon: HICON,
    running: bool,
    autostart: bool,
}

// All AppState access happens on the UI thread (the lock is only a guard for
// the rare menu/timer re-entry). Raw Win32 handles are not Send by design.
unsafe impl Send for AppState {}

static STATE: OnceLock<Mutex<AppState>> = OnceLock::new();

fn with_state<T>(f: impl FnOnce(&mut AppState) -> T) -> Option<T> {
    let mut guard = STATE.get()?.lock().ok()?;
    Some(f(&mut *guard))
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// `CreateIconFromResourceEx` takes raw RT_ICON bits: the ICONIMAGE
/// (BITMAPINFOHEADER + XOR + AND masks), NOT the 6-byte ICONDIR followed by
/// the 16-byte ICONDIRENTRY that prefix it in a `.ico` file. Passing the
/// directory made Windows read 0x00001010 as `biSize` and return NULL, so no
/// tray icon was ever displayed.
fn icon_from_ico(bytes: &'static [u8]) -> HICON {
    if bytes.len() < 22 {
        return ptr::null_mut();
    }
    // dwImageOffset is the last field of the first ICONDIRENTRY (bytes 18..22).
    let offset = u32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]) as usize;
    if offset >= bytes.len() {
        return ptr::null_mut();
    }
    let image = &bytes[offset..];

    // The API requires a DWORD-aligned buffer. A `&[u8]` from a static is not
    // guaranteed aligned (and offset 22 is not a multiple of 4), so copy into
    // an aligned Vec<u32> before handing the bits to user32.
    let mut aligned = vec![0u32; (image.len() + 3) / 4];
    unsafe {
        ptr::copy_nonoverlapping(image.as_ptr(), aligned.as_mut_ptr().cast::<u8>(), image.len());
        CreateIconFromResourceEx(
            aligned.as_ptr().cast::<u8>(),
            image.len() as u32,
            1,
            0x0003_0000,
            16,
            16,
            0,
        )
    }
}

fn notify(state: &AppState, message: u32, with_callback: bool) {
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = state.hwnd;
    data.uID = TRAY_UID;
    data.uFlags = NIF_ICON | NIF_TIP;
    if with_callback {
        data.uFlags |= NIF_MESSAGE;
        data.uCallbackMessage = WM_TRAYICON;
    }
    data.hIcon = if state.running {
        state.running_icon
    } else {
        state.stopped_icon
    };
    let tip = wide(if state.running {
        "gahpc - 运行中"
    } else {
        "gahpc - 已停止"
    });
    let count = tip.len().min(data.szTip.len());
    data.szTip[..count].copy_from_slice(&tip[..count]);
    if unsafe { Shell_NotifyIconW(message, &data) } == 0 {
        app_log::error(&format!(
            "托盘图标更新失败 (message={message}, err={})",
            unsafe { GetLastError() }
        ));
    }
}

fn refresh_icon(state: &mut AppState) {
    notify(state, NIM_MODIFY, false);
}

/// Show the context menu and return the selected command id (0 = dismissed).
///
/// Uses `TPM_RETURNCMD` so the selection is returned synchronously instead of
/// being dispatched as `WM_COMMAND` from inside `TrackPopupMenuEx`'s nested
/// message loop. Combined with calling this WITHOUT the STATE lock held, that
/// avoids the re-entrant mutex deadlock that froze the UI on right-click.
fn show_menu(hwnd: HWND, running: bool, autostart_enabled: bool) -> usize {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return 0;
        }
        let status = wide(if running {
            "状态：运行中"
        } else {
            "状态：已停止"
        });
        let toggle = wide(if running { "停止代理" } else { "启动代理" });
        let autostart = wide(if autostart_enabled {
            "开机自启（已启用）"
        } else {
            "开机自启"
        });
        AppendMenuW(menu, MF_STRING, 0, status.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        AppendMenuW(menu, MF_STRING, ID_TOGGLE, toggle.as_ptr());
        let config_label = wide("打开配置文件");
        AppendMenuW(menu, MF_STRING, ID_CONFIG, config_label.as_ptr());
        AppendMenuW(
            menu,
            MF_STRING | if autostart_enabled { MF_CHECKED } else { 0 },
            ID_AUTOSTART,
            autostart.as_ptr(),
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        let exit_label = wide("退出");
        AppendMenuW(menu, MF_STRING, ID_EXIT, exit_label.as_ptr());

        let mut point: POINT = std::mem::zeroed();
        GetCursorPos(&mut point);
        // Set the owner foreground so the menu closes on an outside click.
        SetForegroundWindow(hwnd);
        let selected = TrackPopupMenuEx(
            menu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD,
            point.x,
            point.y,
            hwnd,
            ptr::null(),
        );
        DestroyMenu(menu);
        // Classic tray-menu fix: a queued WM_NULL lets the menu actually lose
        // focus and disappear instead of lingering on top of the desktop.
        PostMessageW(hwnd, WM_NULL, 0, 0);
        selected as usize
    }
}

fn spawn_start(hwnd: HWND, config: ClientConfig) {
    // Raw HWND is deliberately !Send; pass its bits across the thread boundary.
    let hwnd_bits = hwnd as usize;
    std::thread::spawn(move || {
        let hwnd = hwnd_bits as HWND;
        let code = if let Some(message) = config.validation_error() {
            app_log::error(message);
            -9
        } else if config.is_exposing_to_lan() {
            let message = "绑定地址允许局域网访问，已拒绝启动";
            app_log::error(message);
            -9
        } else {
            match config.to_engine_json() {
                Ok(json) => match bridge::start(&json) {
                    Ok(()) => {
                        app_log::info("代理已启动");
                        0
                    }
                    Err(bridge::StartError::AlreadyRunning) => {
                        app_log::info("代理已在运行");
                        -2
                    }
                    Err(bridge::StartError::Config) => {
                        app_log::error("代理启动失败：配置校验或端口绑定失败");
                        -1
                    }
                },
                Err(e) => {
                    app_log::error(&format!("配置序列化失败: {e}"));
                    -1
                }
            }
        };
        unsafe {
            PostMessageW(hwnd, WM_PROXY_RESULT, 0, code as LPARAM);
        }
    });
}

fn spawn_stop(hwnd: HWND) {
    let hwnd_bits = hwnd as usize;
    std::thread::spawn(move || {
        let hwnd = hwnd_bits as HWND;
        let ok = bridge::stop();
        if ok {
            app_log::info("代理已停止");
        } else {
            app_log::error("代理停止失败");
        }
        unsafe {
            PostMessageW(hwnd, WM_PROXY_RESULT, 1, i32::from(!ok) as LPARAM);
        }
    });
}

fn open_config(path: &PathBuf) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let verb = wide("open");
    let file = wide(&path.to_string_lossy());
    unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            ptr::null(),
            ptr::null(),
            1, // SW_SHOWNORMAL
        );
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_TRAYICON if lparam as u32 == WM_RBUTTONUP => {
            // Snapshot only the fields the menu needs, then DROP the guard
            // before entering TrackPopupMenuEx's nested message loop.
            let snapshot = with_state(|s| (s.running, s.autostart));
            if let Some((running, autostart_enabled)) = snapshot {
                let selected = show_menu(hwnd, running, autostart_enabled);
                if selected != 0 {
                    handle_command(hwnd, selected);
                }
            }
            0
        }
        WM_COMMAND => {
            handle_command(hwnd, wparam & 0xffff);
            0
        }
        WM_TIMER if wparam == TIMER_ID => {
            let running = bridge::status();
            if let Some(state) = STATE.get().and_then(|s| s.lock().ok()) {
                let mut state = state;
                if state.running != running {
                    state.running = running;
                    refresh_icon(&mut state);
                }
            }
            0
        }
        WM_PROXY_RESULT => {
            // wparam 0 = start (lparam 0 means success -> running),
            // wparam 1 = stop  (lparam 0 means success -> stopped).
            let running = if wparam == 0 { lparam == 0 } else { lparam != 0 };
            if let Some(state) = STATE.get().and_then(|s| s.lock().ok()) {
                let mut state = state;
                state.running = running;
                refresh_icon(&mut state);
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

/// Execute a menu command. Called only after `show_menu` has returned (no
/// nested menu loop active) or from a genuine WM_COMMAND, so taking the STATE
/// lock here can never re-enter itself.
fn handle_command(hwnd: HWND, id: usize) {
    unsafe {
        match id {
            ID_TOGGLE => {
                let (running, config) = with_state(|s| (s.running, s.config.clone()))
                    .unwrap_or((false, ClientConfig::default()));
                if running {
                    spawn_stop(hwnd);
                } else {
                    spawn_start(hwnd, config);
                }
            }
            ID_CONFIG => {
                if let Some(path) = with_state(|s| s.config_path.clone()) {
                    open_config(&path);
                }
            }
            ID_AUTOSTART => {
                let currently = with_state(|s| s.autostart).unwrap_or(false);
                let result = if currently {
                    autostart::disable()
                } else {
                    autostart::enable()
                };
                match result {
                    Ok(()) => {
                        let next = !currently;
                        with_state(|s| s.autostart = next);
                        app_log::info(if next { "已启用开机自启" } else { "已关闭开机自启" });
                    }
                    Err(e) => app_log::error(&e),
                }
            }
            ID_EXIT => {
                // Termination path: a blocking stop is acceptable and
                // guarantees the listening port is released.
                bridge::stop();
                if let Some(state) = STATE.get().and_then(|s| s.lock().ok()) {
                    notify(&state, NIM_DELETE, false);
                    DestroyIcon(state.running_icon);
                    DestroyIcon(state.stopped_icon);
                }
                KillTimer(hwnd, TIMER_ID);
                PostQuitMessage(0);
            }
            _ => {}
        }
    }
}

/// Run the tray message loop. Returns only on quit or on a fatal setup error.
pub fn run(config_path: PathBuf, config: ClientConfig, autostart_enabled: bool) -> Result<(), String> {
    // Single instance: a second launch just exits, so double-clicking is safe.
    let mutex_name = wide(r"Local\gahpc-windows-single-instance");
    let mutex = unsafe { CreateMutexW(ptr::null(), 1, mutex_name.as_ptr()) };
    if mutex.is_null() || unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return Err("gahpc-windows 已在运行".to_string());
    }
    // Keep `mutex` alive until the message loop returns.

    let instance: HINSTANCE = unsafe { GetModuleHandleW(ptr::null()) };
    let class_name = wide("gahpc-windows-tray");
    let window_class: WNDCLASSW = unsafe { std::mem::zeroed() };
    let mut window_class = window_class;
    window_class.lpfnWndProc = Some(wnd_proc);
    window_class.hInstance = instance;
    window_class.lpszClassName = class_name.as_ptr();
    if unsafe { RegisterClassW(&window_class) } == 0 {
        return Err(format!("注册窗口类失败，错误码 {}", unsafe { GetLastError() }));
    }

    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            wide("gahpc").as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            ptr::null_mut(),
            instance,
            ptr::null(),
        )
    };
    if hwnd.is_null() {
        return Err(format!("创建隐藏窗口失败，错误码 {}", unsafe { GetLastError() }));
    }

    let running_icon = icon_from_ico(RUNNING_ICO);
    let stopped_icon = icon_from_ico(STOPPED_ICO);
    if running_icon.is_null() || stopped_icon.is_null() {
        return Err(format!(
            "托盘图标创建失败 (running={}, stopped={}, err={})",
            running_icon.is_null(),
            stopped_icon.is_null(),
            unsafe { GetLastError() }
        ));
    }

    let state = AppState {
        hwnd,
        config_path,
        config: config.clone(),
        running_icon,
        stopped_icon,
        running: false,
        autostart: autostart_enabled,
    };
    notify(&state, NIM_ADD, true);
    let _ = STATE.set(Mutex::new(state));

    if unsafe { SetTimer(hwnd, TIMER_ID, 2000, None) } == 0 {
        app_log::error("状态轮询定时器创建失败");
    }

    // `auto_start` on the Windows shell means: connect as soon as we appear.
    if config.auto_start {
        spawn_start(hwnd, config);
    }

    app_log::info("托盘已就绪");
    let mut message = unsafe { std::mem::zeroed() };
    loop {
        let result = unsafe { GetMessageW(&mut message, ptr::null_mut(), 0, 0) };
        if result <= 0 {
            break;
        }
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    // Silence the unused-handle warning while keeping the mutex alive.
    let _ = mutex;
    Ok(())
}
