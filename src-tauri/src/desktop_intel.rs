//! JARVIS Native Windows Interaction Engine (HOLISTIC)
//! 4-Tier Escalation:
//!   Tier 1: Win32 & Shell (Known Folders, SendInput, Window Focus, WDA_EXCLUDEFROMCAPTURE)
//!   Tier 2: Event-Driven Windows UI Automation (IUIAutomation + SetWinEventHook) & Browser CDP
//!   Tier 3: Windows Native OCR (Windows.Media.Ocr)
//!   Tier 4: AI Vision escalation flag (handled only when Tiers 1-3 cannot resolve)

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use image::{ImageEncoder, codecs::jpeg::JpegEncoder};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use tauri::{AppHandle, Emitter, Manager};

use windows::Win32::Foundation::{BOOL, FILETIME, HANDLE, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device,
    ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, EnumDisplayMonitors, GetDC, GetDIBits,
    GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
    MonitorFromPoint, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_ELEVATION,
    TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenElevation, TokenIntegrityLevel,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, HWINEVENTHOOK, IUIAutomation, IUIAutomationElement,
    IUIAutomationExpandCollapsePattern, IUIAutomationInvokePattern,
    IUIAutomationSelectionItemPattern, IUIAutomationTogglePattern, IUIAutomationTreeWalker,
    SetWinEventHook, TreeScope_Subtree, UIA_ExpandCollapsePatternId, UIA_InvokePatternId,
    UIA_SelectionItemPatternId, UIA_TogglePatternId, UnhookWinEvent,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput,
    VIRTUAL_KEY,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EVENT_OBJECT_FOCUS, EVENT_SYSTEM_FOREGROUND, EnumWindows, GetClassNameW,
    GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, MSG, PM_REMOVE, PeekMessageW,
    PostMessageW, SM_CXSCREEN, SM_CYSCREEN, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOWNORMAL,
    SetCursorPos, SetForegroundWindow, SetWindowDisplayAffinity, ShowWindow, TranslateMessage,
    WDA_EXCLUDEFROMCAPTURE, WINEVENT_OUTOFCONTEXT, WM_CLOSE,
};
use windows::core::{Interface, PCWSTR};

use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem};
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

// ============================================================================
// SHARED DATA TYPES
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CursorPosition {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopElement {
    pub id: usize,
    pub name: String,
    pub control_type: String,
    pub source: String, // "uia" | "ocr" | "cdp"
    pub rect: ScreenRect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automation_id: Option<String>,
    #[serde(default)]
    pub is_password: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveWindowInfo {
    pub title: String,
    pub hwnd: isize,
    pub screen_w: i32,
    pub screen_h: i32,
    pub elevated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub index: usize,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub is_primary: bool,
    #[serde(default = "default_dpi")]
    pub dpi: u32,
    #[serde(default = "default_scale")]
    pub scale_factor: f32,
}

fn default_dpi() -> u32 {
    96
}

fn default_scale() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopFramePayload {
    pub jpeg_b64: String,
    pub width: u32,
    pub height: u32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub screen_w: i32,
    pub screen_h: i32,
    pub monitor_index: usize,
    pub capture_mode: String, // "wgc" | "gdi"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartCommandResult {
    pub handled: bool,
    pub tier: String,
    pub message: String,
    pub elements: Vec<DesktopElement>,
    pub needs_ai_vision: bool,
    pub screen_summary: String,
    pub frame_b64: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CdpTabInfo {
    pub title: String,
    pub url: String,
    pub tab_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerShellResult {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
    pub elevated: bool,
    pub cwd: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerShellInitInfo {
    pub banner: String,
    pub cwd: String,
    pub elevated: bool,
}

// ============================================================================
// GLOBAL STATE
// ============================================================================

static MIRROR_RUNNING: AtomicBool = AtomicBool::new(false);
static EVENT_HOOK_RUNNING: AtomicBool = AtomicBool::new(false);
static SELECTED_MONITOR_INDEX: AtomicUsize = AtomicUsize::new(0);
static LATEST_ELEMENTS: OnceLock<Arc<Mutex<Vec<DesktopElement>>>> = OnceLock::new();
static LATEST_FRAME_B64: OnceLock<Arc<Mutex<Option<String>>>> = OnceLock::new();
static LATEST_FRAME_TS: OnceLock<Mutex<Option<std::time::Instant>>> = OnceLock::new();
static EVENT_APP_HANDLE: OnceLock<Mutex<Option<AppHandle>>> = OnceLock::new();
static PS_CWD: OnceLock<Mutex<String>> = OnceLock::new();

#[derive(Default)]
struct UiaCache {
    hwnd: isize,
    proc_start_time: u64,
    title: String,
    captured_at: Option<std::time::Instant>,
    elements: Vec<DesktopElement>,
}

#[derive(Default)]
struct OcrCache {
    hwnd: isize,
    title: String,
    captured_at: Option<std::time::Instant>,
    full_text: String,
    elements: Vec<DesktopElement>,
}

static UIA_CACHE: OnceLock<Mutex<UiaCache>> = OnceLock::new();
static OCR_CACHE: OnceLock<Mutex<OcrCache>> = OnceLock::new();

fn uia_cache() -> &'static Mutex<UiaCache> {
    UIA_CACHE.get_or_init(|| Mutex::new(UiaCache::default()))
}

fn ocr_cache() -> &'static Mutex<OcrCache> {
    OCR_CACHE.get_or_init(|| Mutex::new(OcrCache::default()))
}

fn frame_ts_store() -> &'static Mutex<Option<std::time::Instant>> {
    LATEST_FRAME_TS.get_or_init(|| Mutex::new(None))
}

pub fn invalidate_ui_caches() {
    if let Ok(mut u) = uia_cache().lock() {
        u.captured_at = None;
    }
    if let Ok(mut o) = ocr_cache().lock() {
        o.captured_at = None;
    }
}

pub fn get_cached_frame_if_fresh(max_age_ms: u64) -> Option<String> {
    let fresh = frame_ts_store()
        .lock()
        .ok()
        .and_then(|g| *g)
        .map(|ts| ts.elapsed().as_millis() <= max_age_ms as u128)
        .unwrap_or(false);
    if !fresh {
        return None;
    }
    frame_store().lock().ok().and_then(|g| g.clone())
}

pub fn get_cached_ui_labels(max_labels: usize) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    if let Ok(guard) = elements_store().lock() {
        for el in guard.iter() {
            let trimmed = el.name.trim();
            if trimmed.is_empty() {
                continue;
            }
            let short: String = trimmed.chars().take(60).collect();
            if seen.insert(short.to_lowercase()) {
                out.push(short);
                if out.len() >= max_labels {
                    break;
                }
            }
        }
    }
    out
}

fn ps_cwd_store() -> &'static Mutex<String> {
    PS_CWD.get_or_init(|| {
        let home = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".to_string());
        Mutex::new(home)
    })
}

fn elements_store() -> &'static Arc<Mutex<Vec<DesktopElement>>> {
    LATEST_ELEMENTS.get_or_init(|| Arc::new(Mutex::new(Vec::new())))
}

fn frame_store() -> &'static Arc<Mutex<Option<String>>> {
    LATEST_FRAME_B64.get_or_init(|| Arc::new(Mutex::new(None)))
}

fn to_wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn get_screen_size() -> (i32, i32) {
    unsafe {
        let w = GetSystemMetrics(SM_CXSCREEN).max(1);
        let h = GetSystemMetrics(SM_CYSCREEN).max(1);
        (w, h)
    }
}

static DPI_INIT: OnceLock<bool> = OnceLock::new();

pub fn ensure_dpi_awareness() -> bool {
    *DPI_INIT.get_or_init(|| unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_ok()
    })
}

fn query_monitor_dpi(hmon: HMONITOR) -> (u32, f32) {
    let mut dpi_x: u32 = 96;
    let mut dpi_y: u32 = 96;
    let ok = unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok() };
    if ok && dpi_x > 0 {
        (dpi_x, (dpi_x as f32 / 96.0 * 100.0).round() / 100.0)
    } else {
        (96, 1.0)
    }
}

pub fn enumerate_monitors() -> Vec<(HMONITOR, MonitorInfo)> {
    ensure_dpi_awareness();
    unsafe extern "system" fn enum_mon_proc(
        hmon: HMONITOR,
        _hdc: HDC,
        _rc: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let vec_ptr = lparam.0 as *mut Vec<(HMONITOR, MonitorInfo)>;
        if let Some(list) = unsafe { vec_ptr.as_mut() } {
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if unsafe { GetMonitorInfoW(hmon, &mut mi).as_bool() } {
                let r = mi.rcMonitor;
                let idx = list.len();
                let (dpi, scale_factor) = query_monitor_dpi(hmon);
                list.push((
                    hmon,
                    MonitorInfo {
                        index: idx,
                        x: r.left,
                        y: r.top,
                        w: (r.right - r.left).max(1),
                        h: (r.bottom - r.top).max(1),
                        is_primary: (mi.dwFlags & 1) != 0,
                        dpi,
                        scale_factor,
                    },
                ));
            }
        }
        BOOL(1)
    }

    let mut list: Vec<(HMONITOR, MonitorInfo)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_mon_proc),
            LPARAM(&mut list as *mut _ as isize),
        );
    }
    if list.is_empty() {
        let (w, h) = get_screen_size();
        let hmon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
        let (dpi, scale_factor) = query_monitor_dpi(hmon);
        list.push((
            hmon,
            MonitorInfo {
                index: 0,
                x: 0,
                y: 0,
                w,
                h,
                is_primary: true,
                dpi,
                scale_factor,
            },
        ));
    }
    list
}

fn get_selected_monitor() -> (HMONITOR, MonitorInfo) {
    let list = enumerate_monitors();
    let idx = SELECTED_MONITOR_INDEX.load(Ordering::Relaxed);
    list.get(idx).cloned().unwrap_or_else(|| list[0].clone())
}

pub fn check_is_elevated() -> bool {
    unsafe {
        let mut token = windows::Win32::Foundation::HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut std::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WindowIdentity {
    hwnd: isize,
    pid: u32,
    proc_start_time: u64,
}

fn get_process_start_time(pid: u32) -> Option<u64> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut created = FILETIME::default();
        let mut exited = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        let ok = GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user).is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(handle);
        if ok {
            Some(((created.dwHighDateTime as u64) << 32) | (created.dwLowDateTime as u64))
        } else {
            None
        }
    }
}

fn get_window_identity(hwnd: HWND) -> Option<WindowIdentity> {
    if hwnd.0.is_null() {
        return None;
    }
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let proc_start_time = get_process_start_time(pid).unwrap_or(0);
        Some(WindowIdentity {
            hwnd: hwnd.0 as isize,
            pid,
            proc_start_time,
        })
    }
}

fn token_integrity_rid(token: HANDLE) -> Option<u32> {
    unsafe {
        let mut needed = 0u32;
        let _ = GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut needed);
        if needed == 0 {
            return None;
        }
        let mut buf = vec![0u8; needed as usize];
        if GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buf.as_mut_ptr() as *mut std::ffi::c_void),
            needed,
            &mut needed,
        )
        .is_err()
        {
            return None;
        }
        let tml = &*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL);
        let sid = tml.Label.Sid;
        if sid.is_invalid() {
            return None;
        }
        let count_ptr = GetSidSubAuthorityCount(sid);
        if count_ptr.is_null() || *count_ptr == 0 {
            return None;
        }
        let sub_auth_ptr = GetSidSubAuthority(sid, (*count_ptr as u32) - 1);
        if sub_auth_ptr.is_null() {
            return None;
        }
        Some(*sub_auth_ptr)
    }
}

fn current_process_integrity_rid() -> Option<u32> {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return None;
        }
        let rid = token_integrity_rid(token);
        let _ = windows::Win32::Foundation::CloseHandle(token);
        rid
    }
}

fn process_integrity_rid(pid: u32) -> Option<u32> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let proc_handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut token = HANDLE::default();
        let rid = if OpenProcessToken(proc_handle, TOKEN_QUERY, &mut token).is_ok() {
            let r = token_integrity_rid(token);
            let _ = windows::Win32::Foundation::CloseHandle(token);
            r
        } else {
            None
        };
        let _ = windows::Win32::Foundation::CloseHandle(proc_handle);
        rid
    }
}

fn integrity_permits_input(caller_rid: Option<u32>, target_rid: Option<u32>) -> bool {
    match (caller_rid, target_rid) {
        (Some(caller), Some(target)) => target <= caller,
        _ => true,
    }
}

fn ensure_foreground_integrity_allows_input() -> Result<(), String> {
    let hwnd = unsafe { GetForegroundWindow() };
    if let Some(ident) = get_window_identity(hwnd) {
        let caller = current_process_integrity_rid();
        let target = process_integrity_rid(ident.pid);
        if !integrity_permits_input(caller, target) {
            return Err(
                "Target window runs at a higher integrity level (UIPI); run JARVIS as administrator or target a non-elevated window.".to_string()
            );
        }
    }
    Ok(())
}

fn is_chromium_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    unsafe {
        let mut buf = [0u16; 128];
        let len = GetClassNameW(hwnd, &mut buf);
        if len <= 0 {
            return false;
        }
        let cls = String::from_utf16_lossy(&buf[..len as usize]);
        cls.starts_with("Chrome_WidgetWin_")
    }
}

fn is_transparent_web_wrapper(
    ct: i32,
    name: &str,
    automation_id: &str,
    focusable: bool,
) -> bool {
    // UIA Group (50026), Custom (50025), Pane (50033)
    matches!(ct, 50025 | 50026 | 50033)
        && name.trim().is_empty()
        && automation_id.trim().is_empty()
        && !focusable
}

// ============================================================================
// TIER 1: WIN32 WINDOW AFFINITY, KNOWN FOLDERS, & INPUT CONTROL
// ============================================================================

pub fn apply_capture_exclusion(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        if let Ok(hwnd) = win.hwnd() {
            unsafe {
                let _ = SetWindowDisplayAffinity(HWND(hwnd.0 as _), WDA_EXCLUDEFROMCAPTURE);
            }
        }
    }
}

pub fn get_known_folder_path(folder: &str) -> Result<String, String> {
    let folder_id = match folder.to_lowercase().as_str() {
        "desktop" => &FOLDERID_Desktop,
        "downloads" => &FOLDERID_Downloads,
        "documents" => &FOLDERID_Documents,
        _ => return Err(format!("Unknown folder: {}", folder)),
    };
    unsafe {
        let pwstr = SHGetKnownFolderPath(folder_id, KF_FLAG_DEFAULT, None)
            .map_err(|e| format!("SHGetKnownFolderPath failed: {}", e))?;
        let len = (0..).take_while(|&i| *pwstr.0.add(i) != 0).count();
        let slice = std::slice::from_raw_parts(pwstr.0, len);
        let path = OsString::from_wide(slice).to_string_lossy().into_owned();
        CoTaskMemFree(Some(pwstr.0 as *const std::ffi::c_void));
        Ok(path)
    }
}

pub fn shell_open(target: &str) -> Result<(), String> {
    unsafe {
        let wide_op = to_wide("open");
        let wide_target = to_wide(target);
        let res = ShellExecuteW(
            None,
            PCWSTR(wide_op.as_ptr()),
            PCWSTR(wide_target.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
        if (res.0 as isize) <= 32 {
            Err(format!("ShellExecuteW failed with code {:?}", res.0))
        } else {
            Ok(())
        }
    }
}

pub fn send_mouse_click_at(x: i32, y: i32, button: &str, double_click: bool) -> Result<(), String> {
    ensure_foreground_integrity_allows_input()?;
    let (sw, sh) = get_screen_size();
    let norm_x = ((x.clamp(0, sw) as i64 * 65535) / sw as i64) as i32;
    let norm_y = ((y.clamp(0, sh) as i64 * 65535) / sh as i64) as i32;

    let (down_flag, up_flag) = if button.eq_ignore_ascii_case("right") {
        (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
    } else {
        (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
    };

    let make_mouse = |flags, dx, dy| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };

    let mut inputs = vec![
        make_mouse(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE, norm_x, norm_y),
        make_mouse(down_flag, 0, 0),
        make_mouse(up_flag, 0, 0),
    ];
    if double_click {
        inputs.push(make_mouse(down_flag, 0, 0));
        inputs.push(make_mouse(up_flag, 0, 0));
    }

    unsafe {
        let _ = SetCursorPos(x, y);
        let sent = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        if sent == 0 {
            return Err("SendInput failed (target window may be elevated)".to_string());
        }
    }
    Ok(())
}

pub fn send_mouse_scroll_at(x: i32, y: i32, delta: i32) -> Result<(), String> {
    let _ = unsafe { SetCursorPos(x, y) };
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: delta as u32,
                dwFlags: MOUSEEVENTF_WHEEL,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
    Ok(())
}

pub fn send_unicode_text(text: &str) -> Result<(), String> {
    ensure_foreground_integrity_allows_input()?;
    let mut inputs = Vec::with_capacity(text.len() * 2);
    for ch in text.encode_utf16() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: Default::default(),
                    wScan: ch,
                    dwFlags: KEYEVENTF_UNICODE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: Default::default(),
                    wScan: ch,
                    dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    unsafe {
        if SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) == 0 && !inputs.is_empty() {
            return Err("SendInput text failed".to_string());
        }
    }
    Ok(())
}

// ============================================================================
// TIER 2: EVENT-DRIVEN WINDOWS UI AUTOMATION (UIA) + FOREGROUND HOOK
// ============================================================================

pub fn get_active_window_details() -> ActiveWindowInfo {
    let (screen_w, screen_h) = get_screen_size();
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut buf = [0u16; 512];
        let len = GetWindowTextW(hwnd, &mut buf);
        let title = if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        };
        ActiveWindowInfo {
            title,
            hwnd: hwnd.0 as isize,
            screen_w,
            screen_h,
            elevated: check_is_elevated(),
        }
    }
}

unsafe extern "system" fn win_event_proc(
    _h_win_event_hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    if let Some(lock) = EVENT_APP_HANDLE.get() {
        if let Ok(guard) = lock.lock() {
            if let Some(app) = guard.as_ref() {
                let mut buf = [0u16; 256];
                let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
                let title = if len > 0 {
                    String::from_utf16_lossy(&buf[..len as usize])
                } else {
                    String::new()
                };
                if !title.is_empty() && !title.eq_ignore_ascii_case("JARVIS") {
                    let (sw, sh) = get_screen_size();
                    let _ = app.emit(
                        "desktop-window-changed",
                        ActiveWindowInfo {
                            title,
                            hwnd: hwnd.0 as isize,
                            screen_w: sw,
                            screen_h: sh,
                            elevated: check_is_elevated(),
                        },
                    );
                }
            }
        }
    }
}

pub fn start_event_driven_monitor(app: AppHandle) {
    if EVENT_HOOK_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let cell = EVENT_APP_HANDLE.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = cell.lock() {
        *guard = Some(app);
    }

    std::thread::spawn(|| unsafe {
        let hook_fg = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        let hook_focus = SetWinEventHook(
            EVENT_OBJECT_FOCUS,
            EVENT_OBJECT_FOCUS,
            None,
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );

        let mut msg = MSG::default();
        while EVENT_HOOK_RUNNING.load(Ordering::Relaxed) {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }

        if !hook_fg.is_invalid() {
            let _ = UnhookWinEvent(hook_fg);
        }
        if !hook_focus.is_invalid() {
            let _ = UnhookWinEvent(hook_focus);
        }
    });
}

fn control_type_label(ct: i32) -> &'static str {
    match ct {
        50000 => "Button",
        50002 => "CheckBox",
        50003 => "ComboBox",
        50004 => "Edit",
        50005 => "Hyperlink",
        50007 => "ListItem",
        50008 => "List",
        50009 => "Menu",
        50011 => "MenuItem",
        50013 => "RadioButton",
        50019 => "TabItem",
        50020 => "Text",
        50024 => "TreeItem",
        50025 => "Custom",
        50029 => "DataItem",
        50031 => "SplitButton",
        50032 => "Window",
        _ => "Element",
    }
}

// ============================================================================
// LEARNED ACTION MEMORY & SELF-HEALING STORE (NO FIXED COORDINATES)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LearnedAction {
    pub app_key: String,
    pub intent_key: String,
    pub element_name: String,
    pub control_type: String,
    pub method: String, // "uia_invoke" | "uia_select" | "uia_expand" | "uia_toggle" | "uia_click" | "ocr_click"
    pub success_count: u32,
    pub fail_count: u32,
    pub last_used_ms: u64,
}

fn learned_actions_path() -> std::path::PathBuf {
    if let Some(p) = crate::find_file_in_candidates("data/learned_actions.json") {
        return p;
    }
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    let mut p = std::path::PathBuf::from(appdata);
    p.push("Jarvis");
    let _ = std::fs::create_dir_all(&p);
    p.push("learned_actions.json");
    p
}

pub fn normalize_app_key(window_title: &str) -> String {
    let lower = window_title.trim().to_lowercase();
    if lower.is_empty() {
        return "desktop".to_string();
    }
    if lower.contains("outlook") {
        return "outlook".to_string();
    }
    if lower.contains("control panel") || lower.contains("all control panel items") {
        return "control panel".to_string();
    }
    if lower == "settings" || lower.ends_with(" - settings") {
        return "settings".to_string();
    }
    if lower.contains("visual studio code") {
        return "vscode".to_string();
    }
    if lower.contains("google chrome") || lower.ends_with(" - chrome") {
        return "chrome".to_string();
    }
    if lower.contains("microsoft edge") || lower.ends_with(" - edge") {
        return "edge".to_string();
    }
    if lower.contains("file explorer") {
        return "explorer".to_string();
    }
    if let Some(last) = lower.rsplit(" - ").next() {
        let t = last.trim();
        if !t.is_empty() && t.len() <= 40 {
            return t.to_string();
        }
    }
    lower.chars().take(40).collect()
}

fn normalize_intent_key(target: &str) -> String {
    target
        .trim()
        .trim_matches(|c: char| c == '"' || c == '\'' || c == '.' || c == ',' || c == '!' || c == '?')
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn now_epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn load_learned_actions() -> Vec<LearnedAction> {
    let path = learned_actions_path();
    if let Ok(raw) = std::fs::read_to_string(&path) {
        serde_json::from_str(&raw).unwrap_or_default()
    } else {
        Vec::new()
    }
}

fn save_learned_actions(actions: &[LearnedAction]) {
    let path = learned_actions_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(actions) {
        let _ = std::fs::write(path, json);
    }
}

fn find_learned_action(app_key: &str, intent_key: &str) -> Option<LearnedAction> {
    let actions = load_learned_actions();
    actions
        .into_iter()
        .filter(|a| a.app_key == app_key && a.intent_key == intent_key)
        .filter(|a| a.success_count > 0 && a.success_count + 1 >= a.fail_count)
        .max_by_key(|a| (a.success_count as i64 - a.fail_count as i64, a.last_used_ms))
}

pub fn record_action_outcome(
    app_title: &str,
    intent: &str,
    element_name: &str,
    control_type: &str,
    method: &str,
    succeeded: bool,
) {
    let app_key = normalize_app_key(app_title);
    let intent_key = normalize_intent_key(intent);
    if intent_key.is_empty() {
        return;
    }

    let mut actions = load_learned_actions();
    let ts = now_epoch_ms();

    if let Some(existing) = actions
        .iter_mut()
        .find(|a| a.app_key == app_key && a.intent_key == intent_key)
    {
        if succeeded {
            existing.element_name = element_name.to_string();
            existing.control_type = control_type.to_string();
            existing.method = method.to_string();
            existing.success_count = existing.success_count.saturating_add(1);
        } else {
            existing.fail_count = existing.fail_count.saturating_add(1);
        }
        existing.last_used_ms = ts;
    } else {
        actions.push(LearnedAction {
            app_key: app_key.clone(),
            intent_key: intent_key.clone(),
            element_name: element_name.to_string(),
            control_type: control_type.to_string(),
            method: method.to_string(),
            success_count: if succeeded { 1 } else { 0 },
            fail_count: if succeeded { 0 } else { 1 },
            last_used_ms: ts,
        });
    }

    save_learned_actions(&actions);

    let status_word = if succeeded { "SUCCEEDED" } else { "FAILED" };
    let mem_text = format!(
        "[ActionMemory:{}] app='{}' intent='{}' element='{}' type='{}' method='{}'",
        status_word, app_key, intent_key, element_name, control_type, method
    );
    let _ = crate::jarvis_memory::store(&mem_text, "learned_action");
}

/// Ensure an external Windows application (not JARVIS) has foreground focus before UIA/OCR.
pub fn ensure_external_target_window() -> ActiveWindowInfo {
    let mut info = get_active_window_details();
    if info.hwnd == 0 || info.title.eq_ignore_ascii_case("JARVIS") || info.title.to_lowercase().contains("navi holographic") {
        let _ = crate::win32_system_agent::restore_external_focus(None);
        std::thread::sleep(std::time::Duration::from_millis(120));
        info = get_active_window_details();
    }
    info
}

fn collect_uia_element(
    el: &IUIAutomationElement,
    next_id: &mut usize,
    items: &mut Vec<DesktopElement>,
) -> Option<(i32, String, String, bool)> {
    unsafe {
        let ct = el.CurrentControlType().map(|c| c.0).unwrap_or(0);
        let raw_name = el
            .CurrentName()
            .map(|b| b.to_string())
            .unwrap_or_default()
            .trim()
            .to_string();
        let auto_id = el
            .CurrentAutomationId()
            .map(|b| b.to_string())
            .unwrap_or_default()
            .trim()
            .to_string();
        let focusable = el
            .CurrentIsKeyboardFocusable()
            .map(|b| b.as_bool())
            .unwrap_or(false);

        let offscreen = el.CurrentIsOffscreen().map(|b| b.as_bool()).unwrap_or(true);
        if offscreen {
            return Some((ct, raw_name, auto_id, focusable));
        }
        let Ok(rect) = el.CurrentBoundingRectangle() else {
            return Some((ct, raw_name, auto_id, focusable));
        };
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w < 8 || h < 8 || rect.left < -10 || rect.top < -10 {
            return Some((ct, raw_name, auto_id, focusable));
        }

        // Focus on interactive / meaningful elements (including TreeItem, RadioButton, Menu, DataItem, SplitButton, Custom)
        let interesting = matches!(
            ct,
            50000 | 50002 | 50003 | 50004 | 50005 | 50007 | 50009 | 50011 | 50013 | 50019 | 50020 | 50024 | 50025 | 50029 | 50031
        );
        if !interesting {
            return Some((ct, raw_name, auto_id, focusable));
        }

        let is_password = el.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(false);
        let display_name = if !raw_name.is_empty() {
            raw_name.clone()
        } else if is_password {
            "Password Field".to_string()
        } else if !auto_id.is_empty() {
            auto_id.clone()
        } else {
            return Some((ct, raw_name, auto_id, focusable));
        };

        items.push(DesktopElement {
            id: *next_id,
            name: display_name,
            control_type: control_type_label(ct).to_string(),
            source: "uia".to_string(),
            rect: ScreenRect {
                x: rect.left,
                y: rect.top,
                w,
                h,
            },
            automation_id: if auto_id.is_empty() {
                None
            } else {
                Some(auto_id.clone())
            },
            is_password,
        });
        *next_id += 1;
        Some((ct, raw_name, auto_id, focusable))
    }
}

fn walk_uia_subtree(
    walker: &IUIAutomationTreeWalker,
    node: &IUIAutomationElement,
    logical_depth: usize,
    max_depth: usize,
    is_chromium: bool,
    raw_visited: &mut usize,
    max_raw: usize,
    max_elements: usize,
    next_id: &mut usize,
    items: &mut Vec<DesktopElement>,
) {
    if *raw_visited >= max_raw || items.len() >= max_elements || logical_depth > max_depth {
        return;
    }
    *raw_visited += 1;

    let info = collect_uia_element(node, next_id, items);
    if items.len() >= max_elements {
        return;
    }

    let child_depth = match info {
        Some((ct, ref name, ref auto_id, focusable))
            if is_chromium && is_transparent_web_wrapper(ct, name, auto_id, focusable) =>
        {
            logical_depth
        }
        _ => logical_depth + 1,
    };

    if child_depth > max_depth {
        return;
    }

    if let Ok(mut child) = unsafe { walker.GetFirstChildElement(node) } {
        loop {
            walk_uia_subtree(
                walker,
                &child,
                child_depth,
                max_depth,
                is_chromium,
                raw_visited,
                max_raw,
                max_elements,
                next_id,
                items,
            );
            if *raw_visited >= max_raw || items.len() >= max_elements {
                break;
            }
            match unsafe { walker.GetNextSiblingElement(&child) } {
                Ok(next) => child = next,
                Err(_) => break,
            }
        }
    }
}

/// Event-driven UIA scan of the current foreground window (never called per-frame).
pub fn scan_foreground_uia(max_elements: usize) -> Result<Vec<DesktopElement>, String> {
    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let mut scanned_ident: Option<WindowIdentity> = None;
        let result = (|| -> Result<Vec<DesktopElement>, String> {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL)
                .map_err(|e| format!("CoCreateInstance CUIAutomation failed: {}", e))?;

            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return Ok(Vec::new());
            }
            scanned_ident = get_window_identity(hwnd);
            let root: IUIAutomationElement = uia
                .ElementFromHandle(hwnd)
                .map_err(|e| format!("ElementFromHandle failed: {}", e))?;

            let mut items = Vec::new();
            let mut next_id = 1usize;
            let is_chromium = is_chromium_window(hwnd);

            if let Ok(walker) = uia.ControlViewWalker() {
                let mut raw_visited = 0usize;
                walk_uia_subtree(
                    &walker,
                    &root,
                    0,
                    24,
                    is_chromium,
                    &mut raw_visited,
                    6000,
                    max_elements,
                    &mut next_id,
                    &mut items,
                );
                return Ok(items);
            }

            let true_cond = uia
                .CreateTrueCondition()
                .map_err(|e| format!("CreateTrueCondition failed: {}", e))?;

            let arr = root
                .FindAll(TreeScope_Subtree, &true_cond)
                .map_err(|e| format!("FindAll failed: {}", e))?;

            let count = arr.Length().unwrap_or(0).min(4000);
            for i in 0..count {
                if items.len() >= max_elements {
                    break;
                }
                let Ok(el) = arr.GetElement(i) else { continue };
                let _ = collect_uia_element(&el, &mut next_id, &mut items);
            }
            Ok(items)
        })();
        if com_ok {
            CoUninitialize();
        }

        if let Ok(ref list) = result {
            let win = get_active_window_details();
            let proc_start = scanned_ident.map(|i| i.proc_start_time).unwrap_or(0);
            if let Ok(mut guard) = elements_store().lock() {
                *guard = list.clone();
            }
            if let Ok(mut cache) = uia_cache().lock() {
                cache.hwnd = win.hwnd;
                cache.proc_start_time = proc_start;
                cache.title = win.title;
                cache.captured_at = Some(std::time::Instant::now());
                cache.elements = list.clone();
            }
        }
        result
    }
}

/// Cached UIA scan: reuses recent UIA elements if the foreground window & process generation haven't changed within 2.5s.
pub fn scan_foreground_uia_cached(max_elements: usize, force_refresh: bool) -> Result<Vec<DesktopElement>, String> {
    if !force_refresh {
        let hwnd = unsafe { GetForegroundWindow() };
        let win = get_active_window_details();
        let proc_start = get_window_identity(hwnd).map(|i| i.proc_start_time).unwrap_or(0);
        if win.hwnd != 0 {
            if let Ok(cache) = uia_cache().lock() {
                if cache.hwnd == win.hwnd
                    && cache.proc_start_time == proc_start
                    && cache.title == win.title
                    && !cache.elements.is_empty()
                    && cache
                        .captured_at
                        .map(|t| t.elapsed().as_millis() < 2500)
                        .unwrap_or(false)
                {
                    return Ok(cache.elements.iter().take(max_elements).cloned().collect());
                }
            }
        }
    }
    scan_foreground_uia(max_elements)
}

fn normalize_uia_label(raw: &str) -> String {
    raw.replace('&', "")
        .trim()
        .trim_end_matches(|c: char| matches!(c, '>' | '<' | '.' | ':' | '…'))
        .trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn score_element_match(el: &DesktopElement, q_lower: &str) -> i32 {
    let name_lower = normalize_uia_label(&el.name);
    let auto_lower = el
        .automation_id
        .as_deref()
        .map(normalize_uia_label)
        .unwrap_or_default();
    if name_lower.is_empty() && auto_lower.is_empty() {
        return 0;
    }

    let score_text = |candidate: &str| -> i32 {
        if candidate.is_empty() {
            return 0;
        }
        if candidate == q_lower {
            100
        } else if candidate.starts_with(q_lower) {
            80
        } else if candidate
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w == q_lower)
            || candidate.contains(&format!(" {} ", q_lower))
        {
            70
        } else if candidate.contains(q_lower) {
            55
        } else {
            let q_words: Vec<&str> = q_lower.split_whitespace().collect();
            if q_words.len() > 1 && q_words.iter().all(|w| candidate.contains(w)) {
                50
            } else {
                0
            }
        }
    };

    let text_score = score_text(&name_lower).max(score_text(&auto_lower));
    if text_score == 0 {
        return 0;
    }

    let type_bonus = match el.control_type.as_str() {
        "Hyperlink" | "TreeItem" | "Button" | "MenuItem" | "TabItem" | "ListItem" | "DataItem" | "SplitButton" | "RadioButton" => 25,
        "CheckBox" | "ComboBox" | "Edit" | "Menu" => 15,
        "Custom" => 10,
        _ => 0,
    };
    text_score + type_bonus
}

fn find_best_matching_element(list: &[DesktopElement], query: &str) -> Option<DesktopElement> {
    let q_lower = normalize_intent_key(query);
    if let Some(id) = q_lower.trim_start_matches('#').parse::<usize>().ok() {
        return list.iter().find(|e| e.id == id).cloned();
    }
    list.iter()
        .filter_map(|e| {
            let sc = score_element_match(e, &q_lower);
            if sc > 0 { Some((sc, e)) } else { None }
        })
        .max_by_key(|(sc, _)| *sc)
        .map(|(_, e)| e.clone())
}

/// Try native UIA patterns (Invoke, SelectionItem, ExpandCollapse, Toggle), returning the method used.
fn try_uia_interact_element(target_name: &str, preferred_method: Option<&str>) -> Result<Option<String>, String> {
    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let ok = (|| -> Result<Option<String>, String> {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL)
                .map_err(|e| e.to_string())?;
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return Ok(None);
            }
            let root = uia.ElementFromHandle(hwnd).map_err(|e| e.to_string())?;
            let cond = uia.CreateTrueCondition().map_err(|e| e.to_string())?;
            let arr = root
                .FindAll(TreeScope_Subtree, &cond)
                .map_err(|e| e.to_string())?;
            let count = arr.Length().unwrap_or(0).min(4000);
            for i in 0..count {
                if let Ok(el) = arr.GetElement(i) {
                    let offscreen = el.CurrentIsOffscreen().map(|b| b.as_bool()).unwrap_or(false);
                    let enabled = el.CurrentIsEnabled().map(|b| b.as_bool()).unwrap_or(true);
                    if offscreen || !enabled {
                        continue;
                    }
                    let name = el.CurrentName().map(|b| b.to_string()).unwrap_or_default();
                    let auto_id = el.CurrentAutomationId().map(|b| b.to_string()).unwrap_or_default();
                    let t_trim = target_name.trim();
                    if name.trim().eq_ignore_ascii_case(t_trim)
                        || (!auto_id.trim().is_empty() && auto_id.trim().eq_ignore_ascii_case(t_trim))
                    {
                        let try_select = || -> Option<String> {
                            if let Ok(pat) = el.GetCurrentPattern(UIA_SelectionItemPatternId) {
                                if let Ok(sel) = pat.cast::<IUIAutomationSelectionItemPattern>() {
                                    if sel.Select().is_ok() {
                                        return Some("uia_select".to_string());
                                    }
                                }
                            }
                            None
                        };
                        let try_invoke = || -> Option<String> {
                            if let Ok(pat) = el.GetCurrentPattern(UIA_InvokePatternId) {
                                if let Ok(invoke) = pat.cast::<IUIAutomationInvokePattern>() {
                                    if invoke.Invoke().is_ok() {
                                        return Some("uia_invoke".to_string());
                                    }
                                }
                            }
                            None
                        };
                        let try_expand = || -> Option<String> {
                            if let Ok(pat) = el.GetCurrentPattern(UIA_ExpandCollapsePatternId) {
                                if let Ok(exp) = pat.cast::<IUIAutomationExpandCollapsePattern>() {
                                    if exp.Expand().is_ok() {
                                        return Some("uia_expand".to_string());
                                    }
                                }
                            }
                            None
                        };
                        let try_toggle = || -> Option<String> {
                            if let Ok(pat) = el.GetCurrentPattern(UIA_TogglePatternId) {
                                if let Ok(tog) = pat.cast::<IUIAutomationTogglePattern>() {
                                    if tog.Toggle().is_ok() {
                                        return Some("uia_toggle".to_string());
                                    }
                                }
                            }
                            None
                        };

                        if preferred_method == Some("uia_select") {
                            if let Some(m) = try_select().or_else(try_invoke).or_else(try_expand).or_else(try_toggle) {
                                return Ok(Some(m));
                            }
                        } else if let Some(m) = try_invoke().or_else(try_select).or_else(try_expand).or_else(try_toggle) {
                            return Ok(Some(m));
                        }
                    }
                }
            }
            Ok(None)
        })();
        if com_ok {
            CoUninitialize();
        }
        ok
    }
}

/// Try native UIA InvokePattern/SelectionItemPattern by name/AutomationId, otherwise click live bounding rect center.
#[tauri::command]
pub fn click_element_by_query(query: &str, double_click: bool) -> Result<String, String> {
    let fg_hwnd = unsafe { GetForegroundWindow() };
    let expected_ident = get_window_identity(fg_hwnd);

    let cached = elements_store()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    let mut matched = if !cached.is_empty() {
        find_best_matching_element(&cached, query)
    } else {
        None
    };

    // Bounded auto-wait poll (up to ~450ms) when element isn't in cache yet (e.g., newly opened dialog/menu).
    if matched.is_none() {
        for attempt in 0..4 {
            let fresh = scan_foreground_uia(250).unwrap_or_default();
            if let Some(found) = find_best_matching_element(&fresh, query) {
                matched = Some(found);
                break;
            }
            if attempt < 3 {
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
        }
    }

    // Fallback to Windows Native OCR on the active screen when UIA does not expose the target.
    if matched.is_none() {
        if let Ok((_, ocr_els)) = run_native_ocr_on_screen() {
            if let Some(found) = find_best_matching_element(&ocr_els, query) {
                matched = Some(found);
            }
        }
    }

    if let Some(el) = matched {
        let cx = el.rect.x + el.rect.w / 2;
        let cy = el.rect.y + el.rect.h / 2;

        if !double_click && el.source == "uia" {
            let lookup_key = el.automation_id.as_deref().unwrap_or(&el.name);
            if let Ok(Some(method)) = try_uia_interact_element(lookup_key, None)
                .or_else(|_| try_uia_interact_element(&el.name, None))
            {
                return Ok(format!("Activated '{}' (#{}) via {}.", el.name, el.id, method));
            }
        }

        // Corroborate window identity before physical coordinate fallback.
        let now_hwnd = unsafe { GetForegroundWindow() };
        let now_ident = get_window_identity(now_hwnd);
        if let (Some(exp), Some(cur)) = (expected_ident, now_ident) {
            if exp != cur || !unsafe { IsWindowVisible(now_hwnd).as_bool() } {
                return Err(format!(
                    "Target window changed or closed before clicking '{}' (stale window identity).",
                    el.name
                ));
            }
        }

        send_mouse_click_at(cx, cy, "left", double_click)?;
        return Ok(format!(
            "{} '{}' (#{}) at ({}, {}).",
            if double_click { "Opened" } else { "Clicked" },
            el.name,
            el.id,
            cx,
            cy
        ));
    }

    Err(format!("No matching UIA/OCR element found for '{}'.", query))
}

// ============================================================================
// TIER 2B: BROWSER DOM / CDP BRIDGE (PORT 9222)
// ============================================================================

pub async fn query_browser_cdp() -> Result<Vec<CdpTabInfo>, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(600))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get("http://127.0.0.1:9222/json/list")
        .send()
        .await
        .map_err(|_| "CDP not active on port 9222".to_string())?;

    let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let mut tabs = Vec::new();
    if let Some(arr) = json.as_array() {
        for item in arr {
            let tab_type = item
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if tab_type == "page" {
                tabs.push(CdpTabInfo {
                    title: item
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    url: item
                        .get("url")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    tab_type,
                });
            }
        }
    }
    Ok(tabs)
}

// ============================================================================
// TIER 3: WINDOWS NATIVE OCR (Windows.Media.Ocr)
// ============================================================================

fn capture_screen_bgra_gdi() -> Result<(Vec<u8>, i32, i32), String> {
    unsafe {
        let (w, h) = get_screen_size();
        let hdc_screen = GetDC(None);
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let hbm = CreateCompatibleBitmap(hdc_screen, w, h);
        let old = SelectObject(hdc_mem, hbm);

        let blt_ok = BitBlt(hdc_mem, 0, 0, w, h, hdc_screen, 0, 0, SRCCOPY).is_ok();

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [Default::default()],
        };

        let mut buf = vec![0u8; (w * h * 4) as usize];
        if blt_ok {
            GetDIBits(
                hdc_mem,
                hbm,
                0,
                h as u32,
                Some(buf.as_mut_ptr() as *mut std::ffi::c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            );
        }

        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbm);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_screen);

        if !blt_ok {
            return Err("GDI BitBlt screen capture failed".to_string());
        }
        Ok((buf, w, h))
    }
}

fn capture_screen_bgra_wgc_once() -> Result<(Vec<u8>, i32, i32), String> {
    let (dev, ctx, pool, session, _w, _h) = try_create_wgc_session()?;
    let mut staging: Option<ID3D11Texture2D> = None;
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
    let mut captured = None;
    while std::time::Instant::now() < deadline {
        if let Ok(frame) = pool.TryGetNextFrame() {
            if let Some((buf, fw, fh)) = read_wgc_frame_bgra(&dev, &ctx, &frame, &mut staging) {
                captured = Some((buf, fw as i32, fh as i32));
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    let _ = session.Close();
    let _ = pool.Close();
    captured.ok_or_else(|| "WGC single-frame timeout".to_string())
}

fn capture_screen_bgra() -> Result<(Vec<u8>, i32, i32), String> {
    if let Ok(wgc) = capture_screen_bgra_wgc_once() {
        return Ok(wgc);
    }
    capture_screen_bgra_gdi()
}

pub fn run_native_ocr_on_screen() -> Result<(String, Vec<DesktopElement>), String> {
    let (_, mon) = get_selected_monitor();
    let (bgra, w, h) = capture_screen_bgra()?;

    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .map_err(|e| format!("OcrEngine init failed: {}", e))?;

    let writer = DataWriter::new().map_err(|e| e.to_string())?;
    writer.WriteBytes(&bgra).map_err(|e| e.to_string())?;
    let ibuf = writer.DetachBuffer().map_err(|e| e.to_string())?;

    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &ibuf,
        BitmapPixelFormat::Bgra8,
        w,
        h,
    )
    .map_err(|e| format!("SoftwareBitmap failed: {}", e))?;

    let ocr_res = engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| e.to_string())?
        .get()
        .map_err(|e| e.to_string())?;

    let full_text = ocr_res.Text().map(|t| t.to_string()).unwrap_or_default();
    let mut elements = Vec::new();
    let mut next_id = 1usize;

    if let Ok(lines) = ocr_res.Lines() {
        let line_count = lines.Size().unwrap_or(0).min(80);
        for i in 0..line_count {
            if let Ok(line) = lines.GetAt(i) {
                let text = line.Text().map(|t| t.to_string()).unwrap_or_default();
                if text.trim().is_empty() {
                    continue;
                }
                // Compute line bounding rect from words
                let mut min_x = i32::MAX;
                let mut min_y = i32::MAX;
                let mut max_x = 0i32;
                let mut max_y = 0i32;
                if let Ok(words) = line.Words() {
                    let wc = words.Size().unwrap_or(0);
                    for wi in 0..wc {
                        if let Ok(word) = words.GetAt(wi) {
                            if let Ok(r) = word.BoundingRect() {
                                min_x = min_x.min(r.X as i32);
                                min_y = min_y.min(r.Y as i32);
                                max_x = max_x.max((r.X + r.Width) as i32);
                                max_y = max_y.max((r.Y + r.Height) as i32);
                            }
                        }
                    }
                }
                if min_x < max_x && min_y < max_y {
                    elements.push(DesktopElement {
                        id: next_id,
                        name: text.trim().to_string(),
                        control_type: "OCRText".to_string(),
                        source: "ocr".to_string(),
                        rect: ScreenRect {
                            x: mon.x + min_x,
                            y: mon.y + min_y,
                            w: max_x - min_x,
                            h: max_y - min_y,
                        },
                        automation_id: None,
                        is_password: false,
                    });
                    next_id += 1;
                }
            }
        }
    }

    let win = get_active_window_details();
    if let Ok(mut cache) = ocr_cache().lock() {
        cache.hwnd = win.hwnd;
        cache.title = win.title;
        cache.captured_at = Some(std::time::Instant::now());
        cache.full_text = full_text.clone();
        cache.elements = elements.clone();
    }

    Ok((full_text, elements))
}

/// Cached Windows Native OCR: avoids redundant full-screen captures when the active window is unchanged within 2.5s.
pub fn run_native_ocr_cached(force_refresh: bool) -> Result<(String, Vec<DesktopElement>), String> {
    if !force_refresh {
        let win = get_active_window_details();
        if win.hwnd != 0 {
            if let Ok(cache) = ocr_cache().lock() {
                if cache.hwnd == win.hwnd
                    && cache.title == win.title
                    && !cache.full_text.is_empty()
                    && cache
                        .captured_at
                        .map(|t| t.elapsed().as_millis() < 2500)
                        .unwrap_or(false)
                {
                    return Ok((cache.full_text.clone(), cache.elements.clone()));
                }
            }
        }
    }
    run_native_ocr_on_screen()
}

// ============================================================================
// WINDOWS GRAPHICS CAPTURE (WGC) LIVE DESKTOP MIRRORING + GDI FALLBACK
// ============================================================================

fn encode_bgra_downscaled_jpeg(
    bgra: &[u8],
    src_w: u32,
    src_h: u32,
    max_w: u32,
    quality: u8,
) -> Option<(String, u32, u32)> {
    if src_w == 0 || src_h == 0 || bgra.len() < (src_w * src_h * 4) as usize {
        return None;
    }
    let scale = if src_w > max_w {
        max_w as f32 / src_w as f32
    } else {
        1.0
    };
    let dst_w = ((src_w as f32 * scale) as u32).max(1);
    let dst_h = ((src_h as f32 * scale) as u32).max(1);

    let mut rgb = Vec::with_capacity((dst_w * dst_h * 3) as usize);
    for dy in 0..dst_h {
        let sy = ((dy as f32 / scale) as u32).min(src_h - 1);
        let row_off = (sy * src_w * 4) as usize;
        for dx in 0..dst_w {
            let sx = ((dx as f32 / scale) as u32).min(src_w - 1);
            let idx = row_off + (sx * 4) as usize;
            // BGRA -> RGB
            rgb.push(bgra[idx + 2]);
            rgb.push(bgra[idx + 1]);
            rgb.push(bgra[idx]);
        }
    }

    let mut jpeg_bytes = Vec::with_capacity(32 * 1024);
    let encoder = JpegEncoder::new_with_quality(&mut jpeg_bytes, quality);
    if encoder
        .write_image(&rgb, dst_w, dst_h, image::ExtendedColorType::Rgb8)
        .is_ok()
    {
        Some((BASE64.encode(&jpeg_bytes), dst_w, dst_h))
    } else {
        None
    }
}

fn try_create_wgc_session_for_monitor(hmon: HMONITOR) -> Result<
    (
        ID3D11Device,
        ID3D11DeviceContext,
        Direct3D11CaptureFramePool,
        windows::Graphics::Capture::GraphicsCaptureSession,
        i32,
        i32,
    ),
    String,
> {
    unsafe {
        let mut d3d_device: Option<ID3D11Device> = None;
        let mut d3d_ctx: Option<ID3D11DeviceContext> = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            None,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut d3d_device),
            None,
            Some(&mut d3d_ctx),
        )
        .map_err(|e| format!("D3D11CreateDevice failed: {}", e))?;

        let d3d_device = d3d_device.ok_or("No D3D11 device")?;
        let d3d_ctx = d3d_ctx.ok_or("No D3D11 context")?;
        let dxgi_device: IDXGIDevice = d3d_device.cast().map_err(|e| e.to_string())?;
        let inspectable = CreateDirect3D11DeviceFromDXGIDevice(&dxgi_device)
            .map_err(|e| format!("CreateDirect3D11DeviceFromDXGIDevice failed: {}", e))?;
        let winrt_device: IDirect3DDevice = inspectable.cast().map_err(|e| e.to_string())?;

        let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
            .map_err(|e| format!("IGraphicsCaptureItemInterop failed: {}", e))?;
        let item: GraphicsCaptureItem = interop
            .CreateForMonitor(hmon)
            .map_err(|e| format!("CreateForMonitor failed: {}", e))?;

        let size = item.Size().map_err(|e| e.to_string())?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt_device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            size,
        )
        .map_err(|e| format!("CreateFreeThreaded failed: {}", e))?;

        let session = pool
            .CreateCaptureSession(&item)
            .map_err(|e| format!("CreateCaptureSession failed: {}", e))?;
        let _ = session.SetIsBorderRequired(false);
        session
            .StartCapture()
            .map_err(|e| format!("StartCapture failed: {}", e))?;

        Ok((d3d_device, d3d_ctx, pool, session, size.Width, size.Height))
    }
}

fn try_create_wgc_session() -> Result<
    (
        ID3D11Device,
        ID3D11DeviceContext,
        Direct3D11CaptureFramePool,
        windows::Graphics::Capture::GraphicsCaptureSession,
        i32,
        i32,
    ),
    String,
> {
    let (hmon, _) = get_selected_monitor();
    try_create_wgc_session_for_monitor(hmon)
}

fn read_wgc_frame_bgra(
    d3d_device: &ID3D11Device,
    d3d_ctx: &ID3D11DeviceContext,
    frame: &windows::Graphics::Capture::Direct3D11CaptureFrame,
    staging: &mut Option<ID3D11Texture2D>,
) -> Option<(Vec<u8>, u32, u32)> {
    unsafe {
        let surface = frame.Surface().ok()?;
        let access: IDirect3DDxgiInterfaceAccess = surface.cast().ok()?;
        let tex: ID3D11Texture2D = access.GetInterface().ok()?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        tex.GetDesc(&mut desc);

        let needs_new = match staging {
            Some(s) => {
                let mut sdesc = D3D11_TEXTURE2D_DESC::default();
                s.GetDesc(&mut sdesc);
                sdesc.Width != desc.Width || sdesc.Height != desc.Height
            }
            None => true,
        };
        if needs_new {
            let mut st_desc = desc;
            st_desc.Usage = D3D11_USAGE_STAGING;
            st_desc.BindFlags = 0;
            st_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            st_desc.MiscFlags = 0;
            let mut new_st: Option<ID3D11Texture2D> = None;
            d3d_device
                .CreateTexture2D(&st_desc, None, Some(&mut new_st))
                .ok()?;
            *staging = new_st;
        }

        let st = staging.as_ref()?;
        d3d_ctx.CopyResource(st, &tex);

        let mut mapped = Default::default();
        d3d_ctx
            .Map(st, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .ok()?;

        let w = desc.Width;
        let h = desc.Height;
        let row_bytes = (w * 4) as usize;
        let src_ptr = mapped.pData as *const u8;
        if src_ptr.is_null() {
            d3d_ctx.Unmap(st, 0);
            return None;
        }
        let mut out = vec![0u8; row_bytes * h as usize];
        let pitch = mapped.RowPitch as usize;

        for y in 0..h as usize {
            std::ptr::copy_nonoverlapping(
                src_ptr.add(y * pitch),
                out.as_mut_ptr().add(y * row_bytes),
                row_bytes,
            );
        }
        d3d_ctx.Unmap(st, 0);
        Some((out, w, h))
    }
}

pub fn start_mirror_loop(app: AppHandle) {
    if MIRROR_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    apply_capture_exclusion(&app);
    start_event_driven_monitor(app.clone());

    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }

        let mut active_mon_idx = SELECTED_MONITOR_INDEX.load(Ordering::Relaxed);
        let (init_hmon, mut mon_info) = get_selected_monitor();
        let mut wgc_setup = try_create_wgc_session_for_monitor(init_hmon);
        let mut staging: Option<ID3D11Texture2D> = None;
        let target_interval = std::time::Duration::from_millis(45); // ~22 FPS smooth, low CPU

        while MIRROR_RUNNING.load(Ordering::Relaxed) {
            let t0 = std::time::Instant::now();
            let wanted_idx = SELECTED_MONITOR_INDEX.load(Ordering::Relaxed);
            if wanted_idx != active_mon_idx {
                if let Ok((_, _, old_pool, old_session, _, _)) = wgc_setup {
                    let _ = old_session.Close();
                    let _ = old_pool.Close();
                }
                active_mon_idx = wanted_idx;
                let (new_hmon, new_info) = get_selected_monitor();
                mon_info = new_info;
                staging = None;
                wgc_setup = try_create_wgc_session_for_monitor(new_hmon);
            }

            let frame_opt = if let Ok((_, _, ref pool, _, _, _)) = wgc_setup {
                // Drain pool to keep only the latest frame (drop-old-frame queue)
                let mut latest = None;
                while let Ok(f) = pool.TryGetNextFrame() {
                    latest = Some(f);
                }
                if let (Some(f), Ok((dev, ctx, _, _, _, _))) = (latest, &wgc_setup) {
                    read_wgc_frame_bgra(dev, ctx, &f, &mut staging)
                        .map(|(buf, w, h)| (buf, w, h, "wgc"))
                } else {
                    None
                }
            } else {
                capture_screen_bgra_gdi()
                    .ok()
                    .map(|(buf, w, h)| (buf, w as u32, h as u32, "gdi"))
            };

            if let Some((bgra, w, h, mode)) = frame_opt {
                if let Some((jpeg_b64, enc_w, enc_h)) =
                    encode_bgra_downscaled_jpeg(&bgra, w, h, 960, 68)
                {
                    if let Ok(mut guard) = frame_store().lock() {
                        *guard = Some(jpeg_b64.clone());
                    }
                    if let Ok(mut ts) = frame_ts_store().lock() {
                        *ts = Some(std::time::Instant::now());
                    }
                    let _ = app.emit(
                        "desktop-frame",
                        DesktopFramePayload {
                            jpeg_b64,
                            width: enc_w,
                            height: enc_h,
                            origin_x: mon_info.x,
                            origin_y: mon_info.y,
                            screen_w: mon_info.w,
                            screen_h: mon_info.h,
                            monitor_index: mon_info.index,
                            capture_mode: mode.to_string(),
                        },
                    );
                }
            }

            let elapsed = t0.elapsed();
            if elapsed < target_interval {
                std::thread::sleep(target_interval - elapsed);
            }
        }

        if let Ok((_, _, pool, session, _, _)) = wgc_setup {
            let _ = session.Close();
            let _ = pool.Close();
        }
        unsafe {
            CoUninitialize();
        }
    });
}

pub fn stop_mirror_loop() {
    MIRROR_RUNNING.store(false, Ordering::SeqCst);
}

// ============================================================================
// TAURI COMMANDS EXPOSED TO FRONTEND
// ============================================================================

#[tauri::command]
pub fn desktop_init_powershell() -> PowerShellInitInfo {
    let cwd = ps_cwd_store()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| "C:\\".to_string());
    PowerShellInitInfo {
        banner: "Windows PowerShell\nCopyright (C) Microsoft Corporation. All rights reserved.".to_string(),
        cwd,
        elevated: check_is_elevated(),
    }
}

fn strip_prefix_ascii_ci<'a>(input: &'a str, prefix: &str) -> Option<&'a str> {
    let bytes = input.as_bytes();
    let pbytes = prefix.as_bytes();
    if bytes.len() < pbytes.len() {
        return None;
    }
    if bytes[..pbytes.len()].eq_ignore_ascii_case(pbytes) && input.is_char_boundary(pbytes.len()) {
        Some(&input[pbytes.len()..])
    } else {
        None
    }
}

pub fn run_powershell_sync(script: String) -> Result<PowerShellResult, String> {
    if crate::safety::is_aborted() {
        return Err("ABORTED: Emergency abort is active.".to_string());
    }
    crate::safety::check_blocked_command("desktop_run_powershell", &script)?;
    crate::safety::scan_script_for_deletion_or_format(&script)?;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let current_cwd = ps_cwd_store()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| "C:\\".to_string());

    let trimmed_cmd = script.trim();
    if trimmed_cmd.eq_ignore_ascii_case("cls")
        || trimmed_cmd.eq_ignore_ascii_case("clear")
        || trimmed_cmd.eq_ignore_ascii_case("clear-host")
    {
        return Ok(PowerShellResult {
            ok: true,
            stdout: "__JARVIS_CLS__".to_string(),
            stderr: String::new(),
            exit_code: 0,
            elevated: check_is_elevated(),
            cwd: current_cwd,
        });
    }

    let wrapped = format!(
        "$ProgressPreference = 'SilentlyContinue'; [Console]::OutputEncoding = [System.Text.Encoding]::UTF8;\n{}\nWrite-Output \"__JARVIS_CWD__=$((Get-Location).Path)\"",
        script
    );

    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &wrapped,
    ])
    .creation_flags(CREATE_NO_WINDOW);

    if std::path::Path::new(&current_cwd).exists() {
        cmd.current_dir(&current_cwd);
    }

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to spawn PowerShell: {}", e))?;

    let raw_stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let mut new_cwd = current_cwd.clone();
    let mut kept_lines = Vec::new();
    for line in raw_stdout.lines() {
        if let Some(rest) = line.strip_prefix("__JARVIS_CWD__=") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() {
                new_cwd = trimmed.to_string();
            }
        } else {
            kept_lines.push(line);
        }
    }
    if let Ok(mut guard) = ps_cwd_store().lock() {
        *guard = new_cwd.clone();
    }

    let stdout = kept_lines.join("\n").trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let exit_code = output.status.code().unwrap_or(-1);
    Ok(PowerShellResult {
        ok: output.status.success(),
        stdout,
        stderr,
        exit_code,
        elevated: check_is_elevated(),
        cwd: new_cwd,
    })
}

#[tauri::command]
pub async fn desktop_run_powershell(app: tauri::AppHandle, script: String) -> Result<PowerShellResult, String> {
    crate::permissions::authorize_action(&app, "desktop_run_powershell", &script).await?;
    tokio::task::spawn_blocking(move || run_powershell_sync(script))
        .await
        .map_err(|e| format!("PowerShell task failed: {}", e))?
}

#[tauri::command]
pub fn desktop_list_monitors() -> Vec<MonitorInfo> {
    enumerate_monitors().into_iter().map(|(_, m)| m).collect()
}

#[tauri::command]
pub fn desktop_set_monitor(index: usize) -> MonitorInfo {
    let list = enumerate_monitors();
    let clamped = index.min(list.len().saturating_sub(1));
    SELECTED_MONITOR_INDEX.store(clamped, Ordering::Relaxed);
    list[clamped].1.clone()
}

#[tauri::command]
pub fn start_desktop_mirror(app: AppHandle) -> Result<ActiveWindowInfo, String> {
    start_mirror_loop(app);
    Ok(get_active_window_details())
}

#[tauri::command]
pub fn stop_desktop_mirror() -> Result<(), String> {
    stop_mirror_loop();
    Ok(())
}

#[tauri::command]
pub fn desktop_get_active_window() -> ActiveWindowInfo {
    get_active_window_details()
}

#[tauri::command]
pub fn desktop_scan_elements() -> Result<Vec<DesktopElement>, String> {
    scan_foreground_uia(60)
}

#[tauri::command]
pub async fn desktop_click_at(
    app: tauri::AppHandle,
    x: i32,
    y: i32,
    button: Option<String>,
    double_click: Option<bool>,
) -> Result<(), String> {
    crate::permissions::authorize_action(&app, "browser_click", &format!("({}, {})", x, y)).await?;
    tokio::task::spawn_blocking(move || {
        let _guard = crate::safety::input_lock().lock().map_err(|_| "Input lock poisoned")?;
        send_mouse_click_at(
            x,
            y,
            button.as_deref().unwrap_or("left"),
            double_click.unwrap_or(false),
        )
    })
    .await
    .map_err(|e| format!("Click task failed: {}", e))?
}

#[tauri::command]
pub async fn desktop_scroll_at(app: tauri::AppHandle, x: i32, y: i32, delta: i32) -> Result<(), String> {
    crate::permissions::authorize_action(&app, "desktop_scroll_at", &format!("({}, {})", x, y)).await?;
    tokio::task::spawn_blocking(move || {
        let _guard = crate::safety::input_lock().lock().map_err(|_| "Input lock poisoned")?;
        send_mouse_scroll_at(x, y, delta)
    })
        .await
        .map_err(|e| format!("Scroll task failed: {}", e))?
}

#[tauri::command]
pub async fn desktop_type_text(app: tauri::AppHandle, text: String) -> Result<(), String> {
    crate::permissions::authorize_action(&app, "browser_type", &text).await?;
    tokio::task::spawn_blocking(move || {
        let _guard = crate::safety::input_lock().lock().map_err(|_| "Input lock poisoned")?;
        send_unicode_text(&text)
    })
        .await
        .map_err(|e| format!("Type task failed: {}", e))?
}

pub fn navigate_target_sync(target: String) -> Result<String, String> {
    let lower = target.trim().to_lowercase();
    if lower.contains("desktop") {
        let path = get_known_folder_path("desktop")?;
        shell_open(&path)?;
        return Ok(format!("Opened Desktop ({})", path));
    }
    if lower.contains("downloads") || lower.contains("download") {
        let path = get_known_folder_path("downloads")?;
        shell_open(&path)?;
        return Ok(format!("Opened Downloads ({})", path));
    }
    if lower.contains("documents") || lower.contains("document") {
        let path = get_known_folder_path("documents")?;
        shell_open(&path)?;
        return Ok(format!("Opened Documents ({})", path));
    }
    if lower.contains("browser") || lower.contains("chrome") || lower.contains("edge") {
        // Prefer msedge or default https://
        if shell_open("msedge.exe").is_err() {
            shell_open("https://www.google.com")?;
        }
        return Ok("Launched browser.".to_string());
    }
    shell_open(&target)?;
    Ok(format!("Opened {}", target))
}

#[tauri::command]
pub async fn desktop_navigate_target(app: tauri::AppHandle, target: String) -> Result<String, String> {
    crate::permissions::authorize_action(&app, "desktop_navigate_target", &target).await?;
    tokio::task::spawn_blocking(move || navigate_target_sync(target))
        .await
        .map_err(|e| format!("Navigate task failed: {}", e))?
}

#[tauri::command]
pub async fn desktop_smart_command(
    app: tauri::AppHandle,
    command: String,
    cursor_x: Option<i32>,
    cursor_y: Option<i32>,
) -> Result<SmartCommandResult, String> {
    desktop_smart_command_inner(Some(&app), command, cursor_x, cursor_y).await
}

async fn desktop_smart_command_inner(
    app: Option<&tauri::AppHandle>,
    command: String,
    cursor_x: Option<i32>,
    cursor_y: Option<i32>,
) -> Result<SmartCommandResult, String> {
    let cmd = command.trim().to_string();
    let lower = cmd.to_lowercase();

    // TIER 1: Direct Admin PowerShell Execution
    if let Some(script_raw) = strip_prefix_ascii_ci(&cmd, "run powershell ")
        .or_else(|| strip_prefix_ascii_ci(&cmd, "powershell "))
        .or_else(|| strip_prefix_ascii_ci(&cmd, "ps "))
    {
        let script = script_raw.trim().to_string();
        if let Some(handle) = app {
            crate::permissions::authorize_action(handle, "desktop_run_powershell", &script).await?;
        } else {
            crate::permissions::check_sync_policy("desktop_run_powershell", &script)?;
        }
        let res = tokio::task::spawn_blocking(move || run_powershell_sync(script))
            .await
            .map_err(|e| format!("PowerShell task failed: {}", e))??;
        let msg = if res.ok {
            if res.stdout.is_empty() {
                "PowerShell command executed successfully.".to_string()
            } else {
                res.stdout.chars().take(400).collect()
            }
        } else {
            format!("PowerShell error (exit {}): {}", res.exit_code, res.stderr)
        };
        return Ok(SmartCommandResult {
            handled: res.ok,
            tier: if res.elevated {
                "Tier 1 (Admin PowerShell)".to_string()
            } else {
                "Tier 1 (PowerShell)".to_string()
            },
            message: msg,
            elements: Vec::new(),
            needs_ai_vision: false,
            screen_summary: res.stdout,
            frame_b64: None,
        });
    }

    // TIER 1: Direct Win32 / Shell Navigation
    if lower.contains("go to desktop") || lower == "desktop" || lower == "open desktop" {
        let msg = navigate_target_sync("desktop".to_string())?;
        return Ok(SmartCommandResult {
            handled: true,
            tier: "Tier 1 (Win32 Shell)".to_string(),
            message: msg,
            elements: Vec::new(),
            needs_ai_vision: false,
            screen_summary: String::new(),
            frame_b64: None,
        });
    }

    if lower.contains("go to downloads") || lower.contains("open downloads") || lower == "downloads" {
        let msg = navigate_target_sync("downloads".to_string())?;
        return Ok(SmartCommandResult {
            handled: true,
            tier: "Tier 1 (Win32 Shell)".to_string(),
            message: msg,
            elements: Vec::new(),
            needs_ai_vision: false,
            screen_summary: String::new(),
            frame_b64: None,
        });
    }

    if lower.contains("go to documents") || lower.contains("open documents") {
        let msg = navigate_target_sync("documents".to_string())?;
        return Ok(SmartCommandResult {
            handled: true,
            tier: "Tier 1 (Win32 Shell)".to_string(),
            message: msg,
            elements: Vec::new(),
            needs_ai_vision: false,
            screen_summary: String::new(),
            frame_b64: None,
        });
    }

    if lower.contains("open browser") || lower.contains("launch browser") {
        let msg = navigate_target_sync("browser".to_string())?;
        return Ok(SmartCommandResult {
            handled: true,
            tier: "Tier 1 (Win32 Shell)".to_string(),
            message: msg,
            elements: Vec::new(),
            needs_ai_vision: false,
            screen_summary: String::new(),
            frame_b64: None,
        });
    }

    // Tier 1: Window Management ("Switch window", "Maximize this window", "Close this application")
    if lower.contains("switch window") || lower.contains("next window") {
        let windows_list = crate::win32_apps::get_taskbar_windows();
        let active = get_active_window_details();
        let next_win = windows_list
            .iter()
            .find(|(_, title)| !title.eq_ignore_ascii_case(&active.title) && !title.eq_ignore_ascii_case("JARVIS"));
        if let Some((_, target_title)) = next_win {
            let ok = crate::win32_apps::focus_window(target_title);
            return Ok(SmartCommandResult {
                handled: ok,
                tier: "Tier 1 (Win32 Window)".to_string(),
                message: if ok {
                    format!("Switched focus to '{}'.", target_title)
                } else {
                    format!("Could not focus '{}' (window may be elevated).", target_title)
                },
                elements: Vec::new(),
                needs_ai_vision: false,
                screen_summary: String::new(),
                frame_b64: None,
            });
        }
        return Ok(SmartCommandResult {
            handled: false,
            tier: "Tier 1 (Win32 Window)".to_string(),
            message: "No other open windows found to switch to.".to_string(),
            elements: Vec::new(),
            needs_ai_vision: false,
            screen_summary: String::new(),
            frame_b64: None,
        });
    }

    if lower.contains("maximize this window") || lower == "maximize window" || lower == "maximize" {
        let mut info = get_active_window_details();
        if info.title.eq_ignore_ascii_case("JARVIS") || info.hwnd == 0 {
            let _ = crate::win32_system_agent::restore_external_focus(None);
            std::thread::sleep(std::time::Duration::from_millis(80));
            info = get_active_window_details();
        }
        if info.hwnd != 0 && !info.title.eq_ignore_ascii_case("JARVIS") {
            let hwnd = HWND(info.hwnd as _);
            unsafe {
                let _ = ShowWindow(hwnd, SW_MAXIMIZE);
            }
            let verified = unsafe { IsZoomed(hwnd).as_bool() };
            return Ok(SmartCommandResult {
                handled: true,
                tier: "Tier 1 (Win32 Window)".to_string(),
                message: if verified {
                    format!("Maximized '{}'.", info.title)
                } else {
                    format!("Sent maximize to '{}'.", info.title)
                },
                elements: Vec::new(),
                needs_ai_vision: false,
                screen_summary: String::new(),
                frame_b64: None,
            });
        }
        return Ok(SmartCommandResult {
            handled: false,
            tier: "Tier 1 (Win32 Window)".to_string(),
            message: "No external window active to maximize.".to_string(),
            elements: Vec::new(),
            needs_ai_vision: false,
            screen_summary: String::new(),
            frame_b64: None,
        });
    }

    if lower.contains("minimize this window") || lower == "minimize window" || lower == "minimize" {
        let mut info = get_active_window_details();
        if info.title.eq_ignore_ascii_case("JARVIS") || info.hwnd == 0 {
            let _ = crate::win32_system_agent::restore_external_focus(None);
            std::thread::sleep(std::time::Duration::from_millis(60));
            info = get_active_window_details();
        }
        if info.hwnd != 0 && !info.title.eq_ignore_ascii_case("JARVIS") {
            let hwnd = HWND(info.hwnd as _);
            unsafe {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            }
            invalidate_ui_caches();
            return Ok(SmartCommandResult {
                handled: true,
                tier: "Tier 1 (Win32 Window)".to_string(),
                message: format!("Minimized '{}'.", info.title),
                elements: Vec::new(),
                needs_ai_vision: false,
                screen_summary: String::new(),
                frame_b64: None,
            });
        }
        return Ok(SmartCommandResult {
            handled: false,
            tier: "Tier 1 (Win32 Window)".to_string(),
            message: "No external window active to minimize.".to_string(),
            elements: Vec::new(),
            needs_ai_vision: false,
            screen_summary: String::new(),
            frame_b64: None,
        });
    }

    if lower == "scroll down" || lower == "scroll up" {
        let _ = ensure_external_target_window();
        let (sw, sh) = get_screen_size();
        let delta = if lower == "scroll up" { 360 } else { -360 };
        send_mouse_scroll_at(sw / 2, sh / 2, delta)?;
        invalidate_ui_caches();
        return Ok(SmartCommandResult {
            handled: true,
            tier: "Tier 1 (Win32 Scroll)".to_string(),
            message: format!("Scrolled {}.", if delta > 0 { "up" } else { "down" }),
            elements: Vec::new(),
            needs_ai_vision: false,
            screen_summary: String::new(),
            frame_b64: None,
        });
    }

    if lower.contains("close this application") || lower.contains("close this window") || lower == "close app" {
        let mut info = get_active_window_details();
        if info.title.eq_ignore_ascii_case("JARVIS") || info.hwnd == 0 {
            let _ = crate::win32_system_agent::restore_external_focus(None);
            std::thread::sleep(std::time::Duration::from_millis(80));
            info = get_active_window_details();
        }
        if info.hwnd != 0 && !info.title.eq_ignore_ascii_case("JARVIS") {
            let hwnd = HWND(info.hwnd as _);
            let posted = unsafe { PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() };
            return Ok(SmartCommandResult {
                handled: posted,
                tier: "Tier 1 (Win32 Window)".to_string(),
                message: if posted {
                    format!("Closed '{}'.", info.title)
                } else {
                    format!("Failed to close '{}' (may require elevation).", info.title)
                },
                elements: Vec::new(),
                needs_ai_vision: false,
                screen_summary: String::new(),
                frame_b64: None,
            });
        }
        return Ok(SmartCommandResult {
            handled: false,
            tier: "Tier 1 (Win32 Window)".to_string(),
            message: "No external application active to close.".to_string(),
            elements: Vec::new(),
            needs_ai_vision: false,
            screen_summary: String::new(),
            frame_b64: None,
        });
    }

    // "Click that" with HOLISTIC cursor coordinates
    if (lower == "click that" || lower == "click here" || lower == "tap that")
        && cursor_x.is_some()
        && cursor_y.is_some()
    {
        let x = cursor_x.unwrap();
        let y = cursor_y.unwrap();
        send_mouse_click_at(x, y, "left", false)?;
        return Ok(SmartCommandResult {
            handled: true,
            tier: "Tier 1 (Win32 Cursor)".to_string(),
            message: format!("Clicked at screen ({}, {}).", x, y),
            elements: Vec::new(),
            needs_ai_vision: false,
            screen_summary: String::new(),
            frame_b64: None,
        });
    }

    // TIER 2: Smart-routed Browser DOM (Playwright) / UIA Element Scan + CDP Check for "read my screen"
    if lower.contains("read my screen") || lower.contains("what is on my screen") || lower.contains("read screen") {
        let win = ensure_external_target_window();
        let win_lower = win.title.to_lowercase();
        if (win_lower.contains("chromium") || win_lower.contains("chrome"))
            && crate::playwright_bridge::is_running_fast()
        {
            if let Ok(dom_summary) = crate::playwright_bridge::execute_action("browser_read", "") {
                return Ok(SmartCommandResult {
                    handled: true,
                    tier: "Tier 2 (Playwright DOM)".to_string(),
                    message: dom_summary.chars().take(500).collect(),
                    elements: Vec::new(),
                    needs_ai_vision: false,
                    screen_summary: dom_summary,
                    frame_b64: None,
                });
            }
        }
        let uia_els = scan_foreground_uia_cached(80, false).unwrap_or_default();
        let cdp_tabs = query_browser_cdp().await.unwrap_or_default();

        if !uia_els.is_empty() || !cdp_tabs.is_empty() {
            let mut summary_parts = Vec::new();
            if !win.title.is_empty() {
                summary_parts.push(format!("Active Window: {}", win.title));
            }
            if !cdp_tabs.is_empty() {
                let tab_titles: Vec<String> = cdp_tabs
                    .iter()
                    .take(3)
                    .map(|t| format!("{} ({})", t.title, t.url))
                    .collect();
                summary_parts.push(format!("Browser Tabs: {}", tab_titles.join("; ")));
            }
            if !uia_els.is_empty() {
                let names: Vec<String> = uia_els
                    .iter()
                    .take(12)
                    .map(|e| format!("[#{}] {}", e.id, e.name))
                    .collect();
                summary_parts.push(format!("Visible Elements: {}", names.join(", ")));
            }
            return Ok(SmartCommandResult {
                handled: true,
                tier: if !cdp_tabs.is_empty() {
                    "Tier 2 (UIA + CDP)".to_string()
                } else {
                    "Tier 2 (Windows UIA)".to_string()
                },
                message: summary_parts.join(" | "),
                elements: uia_els,
                needs_ai_vision: false,
                screen_summary: summary_parts.join("\n"),
                frame_b64: None,
            });
        }

        // TIER 3: Fallback to Windows Native OCR (cached)
        if let Ok((ocr_text, ocr_els)) = run_native_ocr_cached(false) {
            if !ocr_text.trim().is_empty() {
                let snippet: String = ocr_text.chars().take(360).collect();
                if let Ok(mut guard) = elements_store().lock() {
                    *guard = ocr_els.clone();
                }
                return Ok(SmartCommandResult {
                    handled: true,
                    tier: "Tier 3 (Windows OCR)".to_string(),
                    message: format!("Screen text (OCR): {}", snippet),
                    elements: ocr_els,
                    needs_ai_vision: false,
                    screen_summary: ocr_text,
                    frame_b64: None,
                });
            }
        }

        // TIER 4: Escalate to AI Vision
        let frame_b64 = frame_store().lock().ok().and_then(|g| g.clone());
        return Ok(SmartCommandResult {
            handled: false,
            tier: "Tier 4 (AI Vision Escalation)".to_string(),
            message: "Escalating to AI Vision for complex visual analysis.".to_string(),
            elements: Vec::new(),
            needs_ai_vision: true,
            screen_summary: String::new(),
            frame_b64,
        });
    }

    // Universal Item + Toolbar Action: "Uninstall <item>", "Remove <item>", "Change <item>", "Repair <item>"
    let item_action_verb = if lower.starts_with("uninstall ") {
        Some(("Uninstall", cmd[10..].trim().to_string()))
    } else if lower.starts_with("remove ") {
        Some(("Remove", cmd[7..].trim().to_string()))
    } else if lower.starts_with("change ") {
        Some(("Change", cmd[7..].trim().to_string()))
    } else if lower.starts_with("repair ") {
        Some(("Repair", cmd[7..].trim().to_string()))
    } else {
        None
    };

    if let Some((verb, item_target)) = item_action_verb {
        if !item_target.is_empty() {
            let win_before = ensure_external_target_window();
            let els = scan_foreground_uia(500).unwrap_or_default();
            let pre_sig: Vec<String> = els.iter().take(15).map(|e| e.name.clone()).collect();

            let matched_item = find_best_matching_element(&els, &item_target).or_else(|| {
                run_native_ocr_on_screen()
                    .ok()
                    .and_then(|(_, ocr_els)| find_best_matching_element(&ocr_els, &item_target))
            });

            if let Some(el) = matched_item {
                let cx = el.rect.x + el.rect.w / 2;
                let cy = el.rect.y + el.rect.h / 2;
                let mut selected = false;
                if el.source == "uia" {
                    if try_uia_interact_element(&el.name, Some("uia_select")).unwrap_or(None).is_some() {
                        selected = true;
                    }
                }
                if !selected {
                    send_mouse_click_at(cx, cy, "left", false)?;
                }
                std::thread::sleep(std::time::Duration::from_millis(300));

                // Re-scan to find the contextual action button ("Uninstall", "Uninstall/Change", "Remove", etc.)
                let post_select_els = scan_foreground_uia(500).unwrap_or_default();
                let btn_candidates: Vec<&str> = match verb {
                    "Uninstall" => vec!["uninstall/change", "uninstall", "remove"],
                    "Remove" => vec!["remove", "uninstall", "delete"],
                    "Change" => vec!["uninstall/change", "change", "modify"],
                    "Repair" => vec!["repair", "uninstall/change", "change"],
                    _ => vec!["uninstall"],
                };

                let mut action_btn: Option<DesktopElement> = None;
                for q in &btn_candidates {
                    if let Some(b) = find_best_matching_element(&post_select_els, q) {
                        if b.name.to_lowercase() != el.name.to_lowercase() {
                            action_btn = Some(b);
                            break;
                        }
                    }
                }

                if let Some(btn) = action_btn {
                    let bx = btn.rect.x + btn.rect.w / 2;
                    let by = btn.rect.y + btn.rect.h / 2;
                    let mut used_method = "uia_click".to_string();
                    let mut pat_ok = false;
                    if let Ok(Some(m)) = try_uia_interact_element(&btn.name, None) {
                        used_method = m;
                        pat_ok = true;
                    } else {
                        send_mouse_click_at(bx, by, "left", false)?;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    let win_after = get_active_window_details();
                    let after_els = scan_foreground_uia(40).unwrap_or_default();
                    let after_sig: Vec<String> = after_els.iter().take(15).map(|e| e.name.clone()).collect();
                    let verified = win_after.title != win_before.title || after_sig != pre_sig || pat_ok;
                    record_action_outcome(&win_before.title, &cmd, &format!("{} -> {}", el.name, btn.name), &btn.control_type, &used_method, verified);
                    return Ok(SmartCommandResult {
                        handled: true,
                        tier: "Tier 2 (Universal UIA Action + Verified)".to_string(),
                        message: format!("Selected '{}' and activated '{}' ({}).", el.name, btn.name, used_method),
                        elements: post_select_els,
                        needs_ai_vision: false,
                        screen_summary: win_after.title,
                        frame_b64: None,
                    });
                }

                // If no toolbar button appeared, try right-click context menu or double-click on the item
                send_mouse_click_at(cx, cy, "right", false)?;
                std::thread::sleep(std::time::Duration::from_millis(250));
                let ctx_els = scan_foreground_uia(120).unwrap_or_default();
                for q in &btn_candidates {
                    if let Some(b) = find_best_matching_element(&ctx_els, q) {
                        let bx = b.rect.x + b.rect.w / 2;
                        let by = b.rect.y + b.rect.h / 2;
                        send_mouse_click_at(bx, by, "left", false)?;
                        record_action_outcome(&win_before.title, &cmd, &format!("{} -> {}", el.name, b.name), &b.control_type, "context_menu", true);
                        return Ok(SmartCommandResult {
                            handled: true,
                            tier: "Tier 2 (Context Menu + Verified)".to_string(),
                            message: format!("Selected '{}' and clicked '{}' from context menu.", el.name, b.name),
                            elements: ctx_els,
                            needs_ai_vision: false,
                            screen_summary: win_before.title,
                            frame_b64: None,
                        });
                    }
                }

                record_action_outcome(&win_before.title, &cmd, &el.name, &el.control_type, "select_only", false);
                return Ok(SmartCommandResult {
                    handled: true,
                    tier: "Tier 2 (Selected Item)".to_string(),
                    message: format!("Selected '{}', but could not find a '{}' button automatically.", el.name, verb),
                    elements: post_select_els,
                    needs_ai_vision: false,
                    screen_summary: win_before.title,
                    frame_b64: None,
                });
            }
        }
    }

    // Keyboard & Text Input: "Press <key>" / "Type <text>"
    if lower.starts_with("press ") {
        let key_name = lower[6..].trim();
        let _ = ensure_external_target_window();
        let vk = match key_name {
            "enter" | "return" => Some(0x0Du16),
            "escape" | "esc" => Some(0x1Bu16),
            "tab" => Some(0x09u16),
            "space" | "spacebar" => Some(0x20u16),
            "backspace" => Some(0x08u16),
            "delete" | "del" => Some(0x2Eu16),
            "up" | "up arrow" => Some(0x26u16),
            "down" | "down arrow" => Some(0x28u16),
            "left" | "left arrow" => Some(0x25u16),
            "right" | "right arrow" => Some(0x27u16),
            _ => None,
        };
        if let Some(code) = vk {
            unsafe {
                let inputs = [
                    INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 {
                            ki: KEYBDINPUT {
                                wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(code),
                                wScan: 0,
                                dwFlags: Default::default(),
                                time: 0,
                                dwExtraInfo: 0,
                            },
                        },
                    },
                    INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 {
                            ki: KEYBDINPUT {
                                wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(code),
                                wScan: 0,
                                dwFlags: KEYEVENTF_KEYUP,
                                time: 0,
                                dwExtraInfo: 0,
                            },
                        },
                    },
                ];
                let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
            }
            return Ok(SmartCommandResult {
                handled: true,
                tier: "Tier 1 (Win32 Keyboard)".to_string(),
                message: format!("Pressed '{}' on active window.", key_name),
                elements: Vec::new(),
                needs_ai_vision: false,
                screen_summary: String::new(),
                frame_b64: None,
            });
        }
    }

    if let Some(rest) = strip_prefix_ascii_ci(&cmd, "type ") {
        let text_to_type = rest.trim();
        if !text_to_type.is_empty() {
            let win = ensure_external_target_window();
            let win_lower = win.title.to_lowercase();
            if (win_lower.contains("chromium") || win_lower.contains("chrome"))
                && crate::playwright_bridge::is_running_fast()
            {
                if let Ok(msg) = crate::playwright_bridge::execute_action("browser_type", text_to_type) {
                    return Ok(SmartCommandResult {
                        handled: true,
                        tier: "Tier 2 (Playwright DOM)".to_string(),
                        message: msg,
                        elements: Vec::new(),
                        needs_ai_vision: false,
                        screen_summary: String::new(),
                        frame_b64: None,
                    });
                }
            }
            send_unicode_text(text_to_type)?;
            invalidate_ui_caches();
            return Ok(SmartCommandResult {
                handled: true,
                tier: "Tier 1 (Win32 Text Input)".to_string(),
                message: format!("Typed '{}' into active window.", text_to_type),
                elements: Vec::new(),
                needs_ai_vision: false,
                screen_summary: String::new(),
                frame_b64: None,
            });
        }
    }

    // Universal UI Navigation: "Click <target>", "Double click <target>", "Right click <target>", "Open <target>", "Go to <target>", "Navigate to <target>", "Select <target>", "Check <target>"
    let is_open_file = lower.starts_with("open that file") || lower.starts_with("open file ");
    let is_double_click = lower.starts_with("double click ") || lower.starts_with("double-click ");
    let is_right_click = lower.starts_with("right click ") || lower.starts_with("right-click ");
    let is_nav_cmd = lower.starts_with("click ")
        || is_double_click
        || is_right_click
        || lower.starts_with("open ")
        || lower.starts_with("go to ")
        || lower.starts_with("navigate to ")
        || lower.starts_with("select ")
        || lower.starts_with("check ")
        || lower.starts_with("uncheck ");

    if is_nav_cmd || is_open_file {
        let raw_target = if let Some(rest) = strip_prefix_ascii_ci(&cmd, "click ") {
            rest.trim().to_string()
        } else if let Some(rest) = strip_prefix_ascii_ci(&cmd, "double click ")
            .or_else(|| strip_prefix_ascii_ci(&cmd, "double-click "))
        {
            rest.trim().to_string()
        } else if let Some(rest) = strip_prefix_ascii_ci(&cmd, "right click ")
            .or_else(|| strip_prefix_ascii_ci(&cmd, "right-click "))
        {
            rest.trim().to_string()
        } else if lower.starts_with("open that file") {
            if let (Some(x), Some(y)) = (cursor_x, cursor_y) {
                send_mouse_click_at(x, y, "left", true)?;
                return Ok(SmartCommandResult {
                    handled: true,
                    tier: "Tier 1 (Win32 Double-Click)".to_string(),
                    message: format!("Opened item at ({}, {}).", x, y),
                    elements: Vec::new(),
                    needs_ai_vision: false,
                    screen_summary: String::new(),
                    frame_b64: None,
                });
            }
            "1".to_string()
        } else if let Some(rest) = strip_prefix_ascii_ci(&cmd, "open file ") {
            rest.trim().to_string()
        } else if let Some(rest) = strip_prefix_ascii_ci(&cmd, "open ") {
            rest.trim().to_string()
        } else if let Some(rest) = strip_prefix_ascii_ci(&cmd, "go to ") {
            rest.trim().to_string()
        } else if let Some(rest) = strip_prefix_ascii_ci(&cmd, "navigate to ") {
            rest.trim().to_string()
        } else if let Some(rest) = strip_prefix_ascii_ci(&cmd, "check ") {
            rest.trim().to_string()
        } else if let Some(rest) = strip_prefix_ascii_ci(&cmd, "uncheck ") {
            rest.trim().to_string()
        } else if let Some(rest) = strip_prefix_ascii_ci(&cmd, "select ") {
            rest.trim().to_string()
        } else {
            cmd.clone()
        };

        // Optional "<target> in <app>" scoping (e.g., "Sent Items in Outlook")
        let mut target = raw_target.clone();
        if let Some(in_idx) = raw_target.to_lowercase().rfind(" in ") {
            if raw_target.is_char_boundary(in_idx) && raw_target.is_char_boundary(in_idx + 4) {
                let candidate_target = raw_target[..in_idx].trim();
                let candidate_app = raw_target[in_idx + 4..].trim();
                if !candidate_target.is_empty() && !candidate_app.is_empty() {
                    if crate::win32_apps::focus_window(candidate_app) {
                        std::thread::sleep(std::time::Duration::from_millis(160));
                        target = candidate_target.to_string();
                    } else if crate::execute_system_action("open_app", candidate_app).is_ok() {
                        for _ in 0..16 {
                            std::thread::sleep(std::time::Duration::from_millis(200));
                            if crate::win32_apps::focus_window(candidate_app) {
                                break;
                            }
                        }
                        std::thread::sleep(std::time::Duration::from_millis(250));
                        target = candidate_target.to_string();
                    }
                }
            }
        }

        let win_before = ensure_external_target_window();
        let win_lower = win_before.title.to_lowercase();
        let click_btn = if is_right_click { "right" } else { "left" };
        let use_double_click = is_open_file || is_double_click;

        // Smart Routing: If Playwright Chromium is active in foreground, try DOM click first for click/select
        if !use_double_click
            && !is_right_click
            && (lower.starts_with("click ") || lower.starts_with("select "))
            && (win_lower.contains("chromium") || win_lower.contains("chrome"))
            && crate::playwright_bridge::is_running_fast()
        {
            if let Ok(msg) = crate::playwright_bridge::execute_action("browser_click", &target) {
                invalidate_ui_caches();
                return Ok(SmartCommandResult {
                    handled: true,
                    tier: "Tier 2 (Playwright DOM)".to_string(),
                    message: msg,
                    elements: Vec::new(),
                    needs_ai_vision: false,
                    screen_summary: win_before.title,
                    frame_b64: None,
                });
            }
        }

        let app_key = normalize_app_key(&win_before.title);
        let intent_key = normalize_intent_key(&target);
        let pre_els = scan_foreground_uia_cached(500, false).unwrap_or_default();
        let pre_sig: Vec<String> = pre_els.iter().take(15).map(|e| e.name.clone()).collect();

        // Helper closure to execute and verify an element interaction efficiently
        let verify_post_action = |pattern_ok: bool| -> (bool, String) {
            invalidate_ui_caches();
            if pattern_ok {
                let win_after = get_active_window_details();
                return (true, win_after.title);
            }
            std::thread::sleep(std::time::Duration::from_millis(80));
            let win_after = get_active_window_details();
            if !win_after.title.is_empty() && win_after.title != win_before.title {
                return (true, win_after.title);
            }
            let post_els = scan_foreground_uia(25).unwrap_or_default();
            let post_sig: Vec<String> = post_els.iter().take(15).map(|e| e.name.clone()).collect();
            let ui_changed = post_sig != pre_sig;
            (ui_changed, win_after.title)
        };

        // Tier 1: Learned Action Memory (dynamic element lookup, never fixed coordinates)
        if let Some(learned) = find_learned_action(&app_key, &intent_key) {
            if let Some(el) = find_best_matching_element(&pre_els, &learned.element_name) {
                let cx = el.rect.x + el.rect.w / 2;
                let cy = el.rect.y + el.rect.h / 2;
                let used_method: String;
                let mut pattern_ok = false;

                if !use_double_click && !is_right_click && el.source == "uia" {
                    if let Ok(Some(m)) = try_uia_interact_element(&el.name, Some(&learned.method)) {
                        used_method = m;
                        pattern_ok = true;
                    } else {
                        let _ = send_mouse_click_at(cx, cy, click_btn, false);
                        used_method = if is_right_click { "uia_right_click".to_string() } else { "uia_click".to_string() };
                    }
                } else {
                    let _ = send_mouse_click_at(cx, cy, click_btn, use_double_click);
                    used_method = if is_right_click { "uia_right_click".to_string() } else { "uia_click".to_string() };
                }

                let (verified, after_title) = verify_post_action(pattern_ok);
                if verified {
                    record_action_outcome(&win_before.title, &target, &el.name, &el.control_type, &used_method, true);
                    return Ok(SmartCommandResult {
                        handled: true,
                        tier: "Tier 1 (Learned Memory + Verified)".to_string(),
                        message: format!("Navigated to '{}' via {} (verified in '{}').", el.name, used_method, after_title),
                        elements: pre_els,
                        needs_ai_vision: false,
                        screen_summary: after_title,
                        frame_b64: None,
                    });
                } else {
                    // Self-healing: learned method didn't verify, record failure and rediscover below
                    record_action_outcome(&win_before.title, &target, &learned.element_name, &learned.control_type, &learned.method, false);
                }
            } else {
                // Element renamed/moved in updated UI: record failure and self-heal via live scan
                record_action_outcome(&win_before.title, &target, &learned.element_name, &learned.control_type, &learned.method, false);
            }
        }

        // Tier 2: Deep Live UIA Discovery + Verification
        if let Some(el) = find_best_matching_element(&pre_els, &target) {
            let cx = el.rect.x + el.rect.w / 2;
            let cy = el.rect.y + el.rect.h / 2;
            let mut used_method = if is_right_click { "uia_right_click".to_string() } else { "uia_click".to_string() };
            let mut pattern_ok = false;

            if !use_double_click && !is_right_click && el.source == "uia" {
                if let Ok(Some(m)) = try_uia_interact_element(&el.name, None) {
                    used_method = m;
                    pattern_ok = true;
                } else {
                    send_mouse_click_at(cx, cy, click_btn, false)?;
                }
            } else {
                send_mouse_click_at(cx, cy, click_btn, use_double_click)?;
            }

            let (verified, after_title) = verify_post_action(pattern_ok);
            record_action_outcome(&win_before.title, &target, &el.name, &el.control_type, &used_method, verified);

            if verified {
                return Ok(SmartCommandResult {
                    handled: true,
                    tier: "Tier 2 (Deep UIA + Verified)".to_string(),
                    message: format!("Opened '{}' via {} (verified in '{}').", el.name, used_method, after_title),
                    elements: pre_els,
                    needs_ai_vision: false,
                    screen_summary: after_title,
                    frame_b64: None,
                });
            }
        }

        // Tier 3: Windows Native OCR Fallback (cached) + Verification
        if let Ok((_, ocr_els)) = run_native_ocr_cached(false) {
            if let Ok(mut guard) = elements_store().lock() {
                *guard = ocr_els.clone();
            }
            if let Some(el) = find_best_matching_element(&ocr_els, &target) {
                let cx = el.rect.x + el.rect.w / 2;
                let cy = el.rect.y + el.rect.h / 2;
                send_mouse_click_at(cx, cy, click_btn, use_double_click)?;
                let (verified, after_title) = verify_post_action(false);
                record_action_outcome(&win_before.title, &target, &el.name, "OCR", "ocr_click", verified);
                return Ok(SmartCommandResult {
                    handled: true,
                    tier: if verified { "Tier 3 (Windows OCR + Verified)" } else { "Tier 3 (Windows OCR)" }.to_string(),
                    message: format!("Clicked '{}' via OCR.", el.name),
                    elements: ocr_els,
                    needs_ai_vision: false,
                    screen_summary: after_title,
                    frame_b64: None,
                });
            }
        }

        // Standalone App Fallback (only for "open ..." / "launch ..." / "start ..." when not found in active app UI)
        if lower.starts_with("open ") && !is_open_file {
            if let Ok(app_msg) = crate::execute_system_action("open_app", &target) {
                // Bring the launched application window on top of JARVIS
                let focus_query = target.trim().to_string();
                let mut focused = crate::win32_apps::focus_window(&focus_query);
                if !focused {
                    for _ in 0..12 {
                        std::thread::sleep(std::time::Duration::from_millis(160));
                        if crate::win32_apps::focus_window(&focus_query) {
                            focused = true;
                            break;
                        }
                    }
                }
                if !focused && focus_query.replace(' ', "") == "controlpanel" {
                    let _ = crate::win32_apps::focus_window("control panel");
                }
                record_action_outcome(&win_before.title, &target, &target, "StandaloneApp", "open_app", true);
                return Ok(SmartCommandResult {
                    handled: true,
                    tier: "Tier 1 (Standalone App)".to_string(),
                    message: app_msg,
                    elements: Vec::new(),
                    needs_ai_vision: false,
                    screen_summary: String::new(),
                    frame_b64: None,
                });
            }
        }

        record_action_outcome(&win_before.title, &target, &target, "Unknown", "not_found", false);

        // Tier 4: Escalate to AI Vision
        let frame_b64 = frame_store().lock().ok().and_then(|g| g.clone());
        return Ok(SmartCommandResult {
            handled: false,
            tier: "Tier 4 (AI Vision Escalation)".to_string(),
            message: format!("Could not find '{}' via UIA/OCR; escalating to AI Vision.", target),
            elements: Vec::new(),
            needs_ai_vision: true,
            screen_summary: String::new(),
            frame_b64,
        });
    }

    // Default: return current context without AI Vision
    let win = get_active_window_details();
    Ok(SmartCommandResult {
        handled: false,
        tier: "Tier 2 (Context)".to_string(),
        message: format!("Active window: {}", win.title),
        elements: Vec::new(),
        needs_ai_vision: false,
        screen_summary: win.title,
        frame_b64: None,
    })
}

// ============================================================================
// EXTENDED DESKTOP, SCREEN RECORDING, UI CLICK, WINDOW SCAN & CAPTURE TOOLS
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminStatusInfo {
    pub elevated: bool,
    pub dpi_aware: bool,
    pub monitor_count: usize,
    pub active_monitor: MonitorInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowSummary {
    pub hwnd: isize,
    pub title: String,
    pub pid: u32,
    pub rect: ScreenRect,
    pub is_minimized: bool,
    pub is_maximized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenCaptureResult {
    pub frame_b64: String,
    pub width: u32,
    pub height: u32,
    pub monitor: MonitorInfo,
    pub saved_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordingStatus {
    pub recording: bool,
    pub session_id: String,
    pub output_path: String,
    pub fps: u32,
    pub frames_captured: u64,
    pub elapsed_secs: f64,
    pub encoder: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveWindowScanResult {
    pub window: ActiveWindowInfo,
    pub elements: Vec<DesktopElement>,
    pub element_count: usize,
    pub extracted_text: String,
    pub ocr_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureScanResult {
    pub window: ActiveWindowInfo,
    pub monitor: MonitorInfo,
    pub frame_b64: String,
    pub width: u32,
    pub height: u32,
    pub uia_elements: Vec<DesktopElement>,
    pub ocr_text: String,
    pub ocr_elements: Vec<DesktopElement>,
}

static RECORDING_ACTIVE: AtomicBool = AtomicBool::new(false);
static RECORDING_STATUS: OnceLock<Mutex<RecordingStatus>> = OnceLock::new();
static RECORDING_HANDLE: OnceLock<Mutex<Option<std::thread::JoinHandle<()>>>> = OnceLock::new();

fn recording_status_store() -> &'static Mutex<RecordingStatus> {
    RECORDING_STATUS.get_or_init(|| {
        Mutex::new(RecordingStatus {
            recording: false,
            session_id: String::new(),
            output_path: String::new(),
            fps: 10,
            frames_captured: 0,
            elapsed_secs: 0.0,
            encoder: "jpeg_sequence".to_string(),
        })
    })
}

fn recording_handle_store() -> &'static Mutex<Option<std::thread::JoinHandle<()>>> {
    RECORDING_HANDLE.get_or_init(|| Mutex::new(None))
}

#[tauri::command]
pub fn desktop_get_admin_status() -> AdminStatusInfo {
    let dpi_aware = ensure_dpi_awareness();
    let mons = enumerate_monitors();
    let (_, active_monitor) = get_selected_monitor();
    AdminStatusInfo {
        elevated: check_is_elevated(),
        dpi_aware,
        monitor_count: mons.len(),
        active_monitor,
    }
}

fn parse_virtual_key(token: &str) -> Option<u16> {
    match token.trim().to_lowercase().as_str() {
        "ctrl" | "control" => Some(0x11),
        "shift" => Some(0x10),
        "alt" | "menu" => Some(0x12),
        "win" | "windows" | "super" | "cmd" => Some(0x5B),
        "enter" | "return" => Some(0x0D),
        "esc" | "escape" => Some(0x1B),
        "tab" => Some(0x09),
        "space" => Some(0x20),
        "backspace" | "bksp" => Some(0x08),
        "del" | "delete" => Some(0x2E),
        "insert" | "ins" => Some(0x2D),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pageup" | "pgup" => Some(0x21),
        "pagedown" | "pgdn" => Some(0x22),
        "up" => Some(0x26),
        "down" => Some(0x28),
        "left" => Some(0x25),
        "right" => Some(0x27),
        "prtsc" | "printscreen" => Some(0x2C),
        "f1" => Some(0x70),
        "f2" => Some(0x71),
        "f3" => Some(0x72),
        "f4" => Some(0x73),
        "f5" => Some(0x74),
        "f6" => Some(0x75),
        "f7" => Some(0x76),
        "f8" => Some(0x77),
        "f9" => Some(0x78),
        "f10" => Some(0x79),
        "f11" => Some(0x7A),
        "f12" => Some(0x7B),
        s if s.len() == 1 => {
            let ch = s.chars().next().unwrap().to_ascii_uppercase();
            if ch.is_ascii_alphanumeric() {
                Some(ch as u16)
            } else {
                None
            }
        }
        _ => None,
    }
}

pub fn send_key_chord_sync(keys: &str) -> Result<String, String> {
    let vks: Vec<u16> = keys
        .split('+')
        .filter(|s| !s.trim().is_empty())
        .map(|s| parse_virtual_key(s).ok_or_else(|| format!("Unknown key token: {}", s.trim())))
        .collect::<Result<Vec<_>, _>>()?;
    if vks.is_empty() {
        return Err("No keys provided".to_string());
    }

    let mut inputs: Vec<INPUT> = Vec::with_capacity(vks.len() * 2);
    for &vk in &vks {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: 0,
                    dwFlags: Default::default(),
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    for &vk in vks.iter().rev() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
    Ok(format!("Pressed {}", keys))
}

#[tauri::command]
pub async fn desktop_press_keys(app: tauri::AppHandle, keys: String) -> Result<String, String> {
    crate::permissions::authorize_action(&app, "desktop_press_keys", &keys).await?;
    tokio::task::spawn_blocking(move || {
        let _guard = crate::safety::input_lock().lock().map_err(|_| "Input lock poisoned")?;
        send_key_chord_sync(&keys)
    })
    .await
    .map_err(|e| format!("Key press task failed: {}", e))?
}

pub fn get_cursor_pos_sync() -> Result<CursorPosition, String> {
    ensure_dpi_awareness();
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt) }.map_err(|e| format!("GetCursorPos failed: {}", e))?;
    Ok(CursorPosition { x: pt.x, y: pt.y })
}

#[tauri::command]
pub async fn desktop_get_cursor_pos() -> Result<CursorPosition, String> {
    tokio::task::spawn_blocking(get_cursor_pos_sync)
        .await
        .map_err(|e| format!("Cursor position query failed: {}", e))?
}

pub fn move_mouse_sync(x: i32, y: i32) -> Result<String, String> {
    ensure_dpi_awareness();
    let _guard = crate::safety::input_lock().lock().map_err(|_| "Input lock poisoned")?;
    unsafe {
        let _ = SetCursorPos(x, y);
    }
    Ok(format!("Moved cursor to ({}, {})", x, y))
}

#[tauri::command]
pub async fn desktop_mouse_move(app: tauri::AppHandle, x: i32, y: i32) -> Result<(), String> {
    crate::permissions::authorize_action(&app, "desktop_mouse_move", &format!("({}, {})", x, y)).await?;
    tokio::task::spawn_blocking(move || move_mouse_sync(x, y).map(|_| ()))
        .await
        .map_err(|e| format!("Mouse move failed: {}", e))?
}

#[tauri::command]
pub async fn desktop_drag(
    app: tauri::AppHandle,
    from_x: i32,
    from_y: i32,
    to_x: i32,
    to_y: i32,
    button: Option<String>,
) -> Result<(), String> {
    crate::permissions::authorize_action(
        &app,
        "desktop_drag",
        &format!("({}, {}) -> ({}, {})", from_x, from_y, to_x, to_y),
    )
    .await?;
    ensure_dpi_awareness();
    tokio::task::spawn_blocking(move || {
        let _guard = crate::safety::input_lock().lock().map_err(|_| "Input lock poisoned")?;
        let is_right = button.as_deref().unwrap_or("left").eq_ignore_ascii_case("right");
        let (down_flag, up_flag) = if is_right {
            (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
        } else {
            (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
        };
        unsafe {
            let _ = SetCursorPos(from_x, from_y);
            std::thread::sleep(std::time::Duration::from_millis(25));
            let down = [INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: 0,
                        dwFlags: down_flag,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }];
            SendInput(&down, std::mem::size_of::<INPUT>() as i32);
            let steps = 10;
            for i in 1..=steps {
                let ix = from_x + ((to_x - from_x) * i) / steps;
                let iy = from_y + ((to_y - from_y) * i) / steps;
                let _ = SetCursorPos(ix, iy);
                std::thread::sleep(std::time::Duration::from_millis(12));
            }
            let up = [INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: 0,
                        dwFlags: up_flag,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }];
            SendInput(&up, std::mem::size_of::<INPUT>() as i32);
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Drag task failed: {}", e))?
}

pub fn list_visible_windows() -> Vec<WindowSummary> {
    ensure_dpi_awareness();
    unsafe extern "system" fn enum_win_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if !unsafe { IsWindowVisible(hwnd).as_bool() } {
            return BOOL(1);
        }
        let mut title_buf = [0u16; 256];
        let len = unsafe { GetWindowTextW(hwnd, &mut title_buf) };
        if len <= 0 {
            return BOOL(1);
        }
        let title = String::from_utf16_lossy(&title_buf[..len as usize]).trim().to_string();
        if title.is_empty() {
            return BOOL(1);
        }
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut rect).is_err() } {
            return BOOL(1);
        }
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w <= 0 || h <= 0 {
            return BOOL(1);
        }
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        let is_minimized = unsafe { IsIconic(hwnd).as_bool() };
        let is_maximized = unsafe { IsZoomed(hwnd).as_bool() };
        let vec_ptr = lparam.0 as *mut Vec<WindowSummary>;
        if let Some(list) = unsafe { vec_ptr.as_mut() } {
            list.push(WindowSummary {
                hwnd: hwnd.0 as isize,
                title,
                pid,
                rect: ScreenRect {
                    x: rect.left,
                    y: rect.top,
                    w,
                    h,
                },
                is_minimized,
                is_maximized,
            });
        }
        BOOL(1)
    }

    let mut list: Vec<WindowSummary> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(enum_win_proc), LPARAM(&mut list as *mut _ as isize));
    }
    list
}

#[tauri::command]
pub fn desktop_list_windows() -> Vec<WindowSummary> {
    list_visible_windows()
}

#[tauri::command]
pub fn desktop_focus_window(target: String) -> Result<WindowSummary, String> {
    let windows = list_visible_windows();
    let trimmed = target.trim();
    let matched = if let Ok(hwnd_val) = trimmed.parse::<isize>() {
        windows.into_iter().find(|w| w.hwnd == hwnd_val)
    } else {
        let q = trimmed.to_lowercase();
        windows
            .into_iter()
            .find(|w| w.title.to_lowercase().contains(&q))
    }
    .ok_or_else(|| format!("No visible window matching '{}'", target))?;

    let hwnd = HWND(matched.hwnd as *mut std::ffi::c_void);
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
    Ok(matched)
}

#[tauri::command]
pub async fn desktop_window_state(
    app: tauri::AppHandle,
    action: String,
    target: Option<String>,
) -> Result<String, String> {
    crate::permissions::authorize_action(&app, "desktop_window_state", &action).await?;
    let hwnd = if let Some(ref tgt) = target {
        if !tgt.trim().is_empty() {
            let win = desktop_focus_window(tgt.clone())?;
            HWND(win.hwnd as *mut std::ffi::c_void)
        } else {
            unsafe { GetForegroundWindow() }
        }
    } else {
        unsafe { GetForegroundWindow() }
    };
    if hwnd.0.is_null() {
        return Err("No target window found".to_string());
    }
    match action.trim().to_lowercase().as_str() {
        "minimize" => unsafe {
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
        },
        "maximize" => unsafe {
            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
        },
        "restore" => unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        },
        "close" => unsafe {
            let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        },
        "snap_left" => {
            unsafe { let _ = SetForegroundWindow(hwnd); }
            send_key_chord_sync("win+left")?;
        }
        "snap_right" => {
            unsafe { let _ = SetForegroundWindow(hwnd); }
            send_key_chord_sync("win+right")?;
        }
        other => return Err(format!("Unsupported window state action: {}", other)),
    }
    Ok(format!("Window action '{}' applied.", action))
}

#[tauri::command]
pub fn desktop_capture_screen(
    monitor_index: Option<usize>,
    save_path: Option<String>,
    max_width: Option<u32>,
) -> Result<ScreenCaptureResult, String> {
    ensure_dpi_awareness();
    if let Some(idx) = monitor_index {
        let _ = desktop_set_monitor(idx);
    }
    let (_, monitor) = get_selected_monitor();
    let (bgra, w, h) = capture_screen_bgra()?;
    let target_w = max_width.unwrap_or(1920).clamp(320, 3840);
    let (frame_b64, enc_w, enc_h) = encode_bgra_downscaled_jpeg(&bgra, w as u32, h as u32, target_w, 82)
        .ok_or_else(|| "Failed to encode captured screen frame".to_string())?;

    let saved_path = if let Some(ref sp) = save_path {
        let trimmed = sp.trim();
        if !trimmed.is_empty() {
            let out_path = if trimmed.eq_ignore_ascii_case("auto") {
                let ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let dir = std::path::PathBuf::from("data").join("captures");
                let _ = std::fs::create_dir_all(&dir);
                dir.join(format!("capture_{}.jpg", ts))
            } else {
                let p = std::path::PathBuf::from(trimmed);
                if let Some(parent) = p.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                p
            };
            let raw_bytes = BASE64
                .decode(&frame_b64)
                .map_err(|e| format!("Base64 decode failed: {}", e))?;
            std::fs::write(&out_path, raw_bytes)
                .map_err(|e| format!("Failed to save screenshot: {}", e))?;
            Some(out_path.to_string_lossy().to_string())
        } else {
            None
        }
    } else {
        None
    };

    Ok(ScreenCaptureResult {
        frame_b64,
        width: enc_w,
        height: enc_h,
        monitor,
        saved_path,
    })
}

#[tauri::command]
pub async fn desktop_start_recording(
    app: tauri::AppHandle,
    monitor_index: Option<usize>,
    fps: Option<u32>,
    output_path: Option<String>,
) -> Result<RecordingStatus, String> {
    crate::permissions::authorize_action(&app, "desktop_start_recording", "screen").await?;
    ensure_dpi_awareness();
    if RECORDING_ACTIVE.swap(true, Ordering::SeqCst) {
        return Ok(desktop_recording_status());
    }
    if let Some(idx) = monitor_index {
        let _ = desktop_set_monitor(idx);
    }

    let target_fps = fps.unwrap_or(10).clamp(1, 30);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let session_id = format!("rec_{}", ts);
    let rec_dir = if let Some(ref p) = output_path {
        let pb = std::path::PathBuf::from(p.trim());
        if pb.extension().is_some() {
            pb.parent().unwrap_or_else(|| std::path::Path::new("data/recordings")).to_path_buf()
        } else {
            pb
        }
    } else {
        std::path::PathBuf::from("data").join("recordings").join(&session_id)
    };
    std::fs::create_dir_all(&rec_dir).map_err(|e| format!("Failed to create recording dir: {}", e))?;

    let status_init = RecordingStatus {
        recording: true,
        session_id: session_id.clone(),
        output_path: rec_dir.to_string_lossy().to_string(),
        fps: target_fps,
        frames_captured: 0,
        elapsed_secs: 0.0,
        encoder: "jpeg_sequence".to_string(),
    };
    if let Ok(mut g) = recording_status_store().lock() {
        *g = status_init.clone();
    }

    let rec_dir_clone = rec_dir.clone();
    let handle = std::thread::spawn(move || {
        let start = std::time::Instant::now();
        let interval = std::time::Duration::from_millis((1000 / target_fps.max(1)) as u64);
        let mut frame_idx: u64 = 0;

        while RECORDING_ACTIVE.load(Ordering::SeqCst) {
            let t0 = std::time::Instant::now();
            if let Ok((bgra, w, h)) = capture_screen_bgra() {
                if let Some((b64, _, _)) = encode_bgra_downscaled_jpeg(&bgra, w as u32, h as u32, 1280, 75) {
                    if let Ok(bytes) = BASE64.decode(&b64) {
                        frame_idx += 1;
                        let frame_file = rec_dir_clone.join(format!("frame_{:05}.jpg", frame_idx));
                        let _ = std::fs::write(frame_file, bytes);
                    }
                }
            }
            if let Ok(mut g) = recording_status_store().lock() {
                g.frames_captured = frame_idx;
                g.elapsed_secs = (start.elapsed().as_secs_f64() * 100.0).round() / 100.0;
            }
            let elapsed = t0.elapsed();
            if elapsed < interval {
                std::thread::sleep(interval - elapsed);
            }
        }
    });

    if let Ok(mut h_guard) = recording_handle_store().lock() {
        *h_guard = Some(handle);
    }

    Ok(status_init)
}

#[tauri::command]
pub fn desktop_stop_recording() -> Result<RecordingStatus, String> {
    RECORDING_ACTIVE.store(false, Ordering::SeqCst);
    if let Ok(mut h_guard) = recording_handle_store().lock() {
        if let Some(handle) = h_guard.take() {
            let _ = handle.join();
        }
    }

    let mut final_status = desktop_recording_status();
    final_status.recording = false;

    // If ffmpeg is available on PATH, mux JPEG sequence into MP4 automatically
    let dir = std::path::PathBuf::from(&final_status.output_path);
    let mp4_path = dir.join("recording.mp4");
    let pattern = dir.join("frame_%05d.jpg");
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-y",
        "-framerate",
        &final_status.fps.to_string(),
        "-i",
        &pattern.to_string_lossy(),
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        &mp4_path.to_string_lossy(),
    ]);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    if let Ok(out) = cmd.output() {
        if out.status.success() && mp4_path.exists() {
            final_status.output_path = mp4_path.to_string_lossy().to_string();
            final_status.encoder = "ffmpeg_mp4".to_string();
        }
    }

    if let Ok(mut g) = recording_status_store().lock() {
        *g = final_status.clone();
    }
    Ok(final_status)
}

#[tauri::command]
pub fn desktop_recording_status() -> RecordingStatus {
    recording_status_store()
        .lock()
        .map(|g| g.clone())
        .unwrap_or(RecordingStatus {
            recording: false,
            session_id: String::new(),
            output_path: String::new(),
            fps: 10,
            frames_captured: 0,
            elapsed_secs: 0.0,
            encoder: "jpeg_sequence".to_string(),
        })
}

#[tauri::command]
pub async fn desktop_click_ui(
    app: tauri::AppHandle,
    query: String,
    control_type: Option<String>,
    button: Option<String>,
    double_click: Option<bool>,
) -> Result<String, String> {
    crate::permissions::authorize_action(&app, "browser_click", &query).await?;
    ensure_dpi_awareness();
    tokio::task::spawn_blocking(move || {
        let elements = scan_foreground_uia(150).unwrap_or_default();
        let filtered: Vec<DesktopElement> = if let Some(ref ct) = control_type {
            let ct_low = ct.trim().to_lowercase();
            let sub: Vec<DesktopElement> = elements
                .iter()
                .filter(|e| e.control_type.to_lowercase().contains(&ct_low))
                .cloned()
                .collect();
            if sub.is_empty() { elements } else { sub }
        } else {
            elements
        };

        let is_right = button.as_deref().unwrap_or("left").eq_ignore_ascii_case("right");
        let dbl = double_click.unwrap_or(false);

        if let Some(el) = find_best_matching_element(&filtered, &query) {
            if !is_right && !dbl {
                if let Ok(msg) = click_element_by_query(&query, false) {
                    return Ok(msg);
                }
            }
            let cx = el.rect.x + el.rect.w / 2;
            let cy = el.rect.y + el.rect.h / 2;
            let _guard = crate::safety::input_lock().lock().map_err(|_| "Input lock poisoned")?;
            send_mouse_click_at(cx, cy, if is_right { "right" } else { "left" }, dbl)?;
            return Ok(format!("Clicked {} '{}' at ({}, {})", el.control_type, el.name, cx, cy));
        }

        // Fallback to Windows Native OCR
        if let Ok((_, ocr_els)) = run_native_ocr_on_screen() {
            if let Some(el) = find_best_matching_element(&ocr_els, &query) {
                let cx = el.rect.x + el.rect.w / 2;
                let cy = el.rect.y + el.rect.h / 2;
                let _guard = crate::safety::input_lock().lock().map_err(|_| "Input lock poisoned")?;
                send_mouse_click_at(cx, cy, if is_right { "right" } else { "left" }, dbl)?;
                return Ok(format!("Clicked OCR '{}' at ({}, {})", el.name, cx, cy));
            }
        }
        Err(format!("UI element '{}' not found in active window", query))
    })
    .await
    .map_err(|e| format!("UI click task failed: {}", e))?
}

#[tauri::command]
pub async fn desktop_click_element_id(
    app: tauri::AppHandle,
    id: usize,
    button: Option<String>,
    double_click: Option<bool>,
) -> Result<String, String> {
    crate::permissions::authorize_action(&app, "browser_click", &format!("element_id:{}", id)).await?;
    ensure_dpi_awareness();
    let el = elements_store()
        .lock()
        .ok()
        .and_then(|list| list.iter().find(|e| e.id == id).cloned())
        .ok_or_else(|| format!("Element ID {} not found in recent scan", id))?;

    let cx = el.rect.x + el.rect.w / 2;
    let cy = el.rect.y + el.rect.h / 2;
    let btn = button.unwrap_or_else(|| "left".to_string());
    let dbl = double_click.unwrap_or(false);
    tokio::task::spawn_blocking(move || {
        let _guard = crate::safety::input_lock().lock().map_err(|_| "Input lock poisoned")?;
        send_mouse_click_at(cx, cy, &btn, dbl)?;
        Ok(format!("Clicked element #{} ({}) at ({}, {})", id, el.name, cx, cy))
    })
    .await
    .map_err(|e| format!("Element click failed: {}", e))?
}

#[tauri::command]
pub fn desktop_scan_active_window(
    max_elements: Option<usize>,
    include_ocr: Option<bool>,
) -> Result<ActiveWindowScanResult, String> {
    ensure_dpi_awareness();
    let window = get_active_window_details();
    let limit = max_elements.unwrap_or(150).clamp(10, 400);
    let elements = scan_foreground_uia(limit).unwrap_or_default();
    let extracted_text = elements
        .iter()
        .filter(|e| !e.name.trim().is_empty() && !e.is_password)
        .map(|e| format!("[{}] {}", e.control_type, e.name.trim()))
        .collect::<Vec<_>>()
        .join("\n");

    let ocr_text = if include_ocr.unwrap_or(false) {
        run_native_ocr_on_screen().ok().map(|(txt, _)| txt)
    } else {
        None
    };

    Ok(ActiveWindowScanResult {
        window,
        element_count: elements.len(),
        elements,
        extracted_text,
        ocr_text,
    })
}

#[tauri::command]
pub fn desktop_capture_scan_control(
    monitor_index: Option<usize>,
    include_ocr: Option<bool>,
    include_uia: Option<bool>,
) -> Result<CaptureScanResult, String> {
    ensure_dpi_awareness();
    if let Some(idx) = monitor_index {
        let _ = desktop_set_monitor(idx);
    }
    let window = get_active_window_details();
    let (_, monitor) = get_selected_monitor();
    let (bgra, w, h) = capture_screen_bgra()?;
    let (frame_b64, enc_w, enc_h) = encode_bgra_downscaled_jpeg(&bgra, w as u32, h as u32, 1600, 80)
        .ok_or_else(|| "Failed to encode capture frame".to_string())?;

    let uia_elements = if include_uia.unwrap_or(true) {
        scan_foreground_uia(150).unwrap_or_default()
    } else {
        Vec::new()
    };

    let (ocr_text, ocr_elements) = if include_ocr.unwrap_or(true) {
        run_native_ocr_on_screen().unwrap_or_default()
    } else {
        (String::new(), Vec::new())
    };

    Ok(CaptureScanResult {
        window,
        monitor,
        frame_b64,
        width: enc_w,
        height: enc_h,
        uia_elements,
        ocr_text,
        ocr_elements,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GestureSnapResult {
    pub snapped: bool,
    pub x: i32,
    pub y: i32,
    pub label: Option<String>,
    pub control_type: Option<String>,
}

fn make_mouse_input(flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS, mouse_data: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: mouse_data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// High-frequency relative pointer, drag, click, and wheel execution for webcam gesture PC control.
#[tauri::command]
pub async fn gesture_pointer_event(
    _app: tauri::AppHandle,
    action: String,
    dx: Option<i32>,
    dy: Option<i32>,
) -> Result<(), String> {
    if crate::safety::is_aborted() {
        return Err("ABORTED: Emergency abort is active.".to_string());
    }
    ensure_dpi_awareness();
    let dx = dx.unwrap_or(0);
    let dy = dy.unwrap_or(0);

    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let _guard = crate::safety::input_lock()
            .lock()
            .map_err(|_| "Input lock poisoned")?;

        match action.as_str() {
            "move_rel" => {
                if dx == 0 && dy == 0 {
                    return Ok(());
                }
                let mut pt = POINT::default();
                unsafe { GetCursorPos(&mut pt) }
                    .map_err(|e| format!("GetCursorPos failed: {}", e))?;
                unsafe {
                    let _ = SetCursorPos(pt.x.saturating_add(dx), pt.y.saturating_add(dy));
                }
                Ok(())
            }
            "left_down" => {
                ensure_foreground_integrity_allows_input()?;
                let inp = [make_mouse_input(MOUSEEVENTF_LEFTDOWN, 0)];
                unsafe {
                    if SendInput(&inp, std::mem::size_of::<INPUT>() as i32) == 0 {
                        return Err("SendInput left_down failed".to_string());
                    }
                }
                Ok(())
            }
            "left_up" => {
                let inp = [make_mouse_input(MOUSEEVENTF_LEFTUP, 0)];
                unsafe {
                    if SendInput(&inp, std::mem::size_of::<INPUT>() as i32) == 0 {
                        return Err("SendInput left_up failed".to_string());
                    }
                }
                Ok(())
            }
            "left_click" => {
                ensure_foreground_integrity_allows_input()?;
                let inp = [
                    make_mouse_input(MOUSEEVENTF_LEFTDOWN, 0),
                    make_mouse_input(MOUSEEVENTF_LEFTUP, 0),
                ];
                unsafe {
                    if SendInput(&inp, std::mem::size_of::<INPUT>() as i32) == 0 {
                        return Err("SendInput left_click failed".to_string());
                    }
                }
                Ok(())
            }
            "double_click" => {
                ensure_foreground_integrity_allows_input()?;
                let inp = [
                    make_mouse_input(MOUSEEVENTF_LEFTDOWN, 0),
                    make_mouse_input(MOUSEEVENTF_LEFTUP, 0),
                    make_mouse_input(MOUSEEVENTF_LEFTDOWN, 0),
                    make_mouse_input(MOUSEEVENTF_LEFTUP, 0),
                ];
                unsafe {
                    if SendInput(&inp, std::mem::size_of::<INPUT>() as i32) == 0 {
                        return Err("SendInput double_click failed".to_string());
                    }
                }
                Ok(())
            }
            "right_click" => {
                ensure_foreground_integrity_allows_input()?;
                let inp = [
                    make_mouse_input(MOUSEEVENTF_RIGHTDOWN, 0),
                    make_mouse_input(MOUSEEVENTF_RIGHTUP, 0),
                ];
                unsafe {
                    if SendInput(&inp, std::mem::size_of::<INPUT>() as i32) == 0 {
                        return Err("SendInput right_click failed".to_string());
                    }
                }
                Ok(())
            }
            "scroll" => {
                if dy == 0 {
                    return Ok(());
                }
                let inp = [make_mouse_input(MOUSEEVENTF_WHEEL, dy as u32)];
                unsafe {
                    SendInput(&inp, std::mem::size_of::<INPUT>() as i32);
                }
                Ok(())
            }
            other => Err(format!("Unsupported gesture_pointer_event action: {}", other)),
        }
    })
    .await
    .map_err(|e| format!("Gesture pointer task failed: {}", e))?
}

/// Magnetic UIA target snap for webcam hover precision without GPU.
#[tauri::command]
pub async fn gesture_snap_cursor(radius: Option<i32>) -> Result<GestureSnapResult, String> {
    if crate::safety::is_aborted() {
        return Err("ABORTED: Emergency abort is active.".to_string());
    }
    let radius = radius.unwrap_or(28).clamp(8, 96);
    tokio::task::spawn_blocking(move || -> Result<GestureSnapResult, String> {
        let pt = get_cursor_pos_sync()?;
        let elements = scan_foreground_uia_cached(80, false).unwrap_or_default();
        let mut best: Option<(f64, i32, i32, String, String)> = None;
        let max_dist_sq = (radius as f64) * (radius as f64);

        for el in elements {
            let r = &el.rect;
            if r.w <= 2 || r.h <= 2 || r.w > 480 || r.h > 140 {
                continue;
            }
            let ct = el.control_type.as_str();
            let is_interactive = matches!(
                ct,
                "Button"
                    | "MenuItem"
                    | "TabItem"
                    | "Hyperlink"
                    | "CheckBox"
                    | "RadioButton"
                    | "ComboBox"
                    | "ListItem"
                    | "TreeItem"
                    | "Edit"
                    | "SplitButton"
            );
            if !is_interactive {
                continue;
            }
            let cx = r.x + r.w / 2;
            let cy = r.y + r.h / 2;
            let ddx = (cx - pt.x) as f64;
            let ddy = (cy - pt.y) as f64;
            let dist_sq = ddx * ddx + ddy * ddy;
            if dist_sq <= max_dist_sq {
                if best.as_ref().map_or(true, |b| dist_sq < b.0) {
                    best = Some((dist_sq, cx, cy, el.name.clone(), el.control_type.clone()));
                }
            }
        }

        if let Some((_, cx, cy, label, control_type)) = best {
            let _guard = crate::safety::input_lock()
                .lock()
                .map_err(|_| "Input lock poisoned")?;
            unsafe {
                let _ = SetCursorPos(cx, cy);
            }
            Ok(GestureSnapResult {
                snapped: true,
                x: cx,
                y: cy,
                label: if label.is_empty() { None } else { Some(label) },
                control_type: Some(control_type),
            })
        } else {
            Ok(GestureSnapResult {
                snapped: false,
                x: pt.x,
                y: pt.y,
                label: None,
                control_type: None,
            })
        }
    })
    .await
    .map_err(|e| format!("Gesture snap task failed: {}", e))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_known_folders_resolution() {
        for name in ["desktop", "downloads", "documents"] {
            let path = get_known_folder_path(name).expect("Failed to resolve known folder");
            assert!(!path.is_empty(), "Empty path for {}", name);
            assert!(std::path::Path::new(&path).exists(), "Path does not exist: {}", path);
        }
    }

    #[test]
    fn test_active_window_details() {
        let info = get_active_window_details();
        assert!(info.screen_w > 0 && info.screen_h > 0, "Invalid screen size: {:?}", info);
    }

    #[test]
    fn test_capture_and_jpeg_encode() {
        let (bgra, w, h) = capture_screen_bgra().expect("Screen capture failed");
        assert!(w > 0 && h > 0);
        let (b64, ew, eh) = encode_bgra_downscaled_jpeg(&bgra, w as u32, h as u32, 640, 65)
            .expect("JPEG encode failed");
        assert!(!b64.is_empty() && ew > 0 && eh > 0);
    }

    #[test]
    fn test_uia_scan_foreground() {
        let res = scan_foreground_uia(30);
        assert!(res.is_ok(), "UIA scan failed: {:?}", res);
    }

    #[test]
    fn test_native_ocr_on_screen() {
        let res = run_native_ocr_on_screen();
        assert!(res.is_ok(), "Windows Native OCR failed: {:?}", res);
    }

    #[test]
    fn test_wgc_session_init() {
        let res = try_create_wgc_session();
        assert!(res.is_ok(), "WGC session init failed: {:?}", res);
        if let Ok((_, _, pool, session, w, h)) = res {
            assert!(w > 0 && h > 0);
            let _ = session.Close();
            let _ = pool.Close();
        }
    }

    #[test]
    fn test_multi_monitor_enumeration() {
        let mons = enumerate_monitors();
        assert!(!mons.is_empty(), "Expected at least 1 monitor");
        assert!(mons[0].1.w > 0 && mons[0].1.h > 0);
    }

    #[test]
    fn test_powershell_execution() {
        let res = run_powershell_sync("Write-Output 'JARVIS_PS_OK'".to_string())
            .expect("PowerShell execution failed");
        assert!(res.ok, "PowerShell exited with {}: {}", res.exit_code, res.stderr);
        assert!(res.stdout.contains("JARVIS_PS_OK"), "Unexpected stdout: {}", res.stdout);

        let cls_res = run_powershell_sync("cls".to_string()).expect("cls failed");
        assert!(cls_res.ok);
        assert_eq!(cls_res.stdout, "__JARVIS_CLS__");
    }

    #[tokio::test]
    async fn test_smart_command_read_screen() {
        let res = desktop_smart_command_inner(None, "read my screen".to_string(), None, None)
            .await
            .expect("desktop_smart_command failed");
        assert!(
            res.handled || res.needs_ai_vision,
            "Unexpected smart command result: {:?}",
            res
        );
    }

    #[test]
    fn test_normalize_app_key_and_element_scoring() {
        assert_eq!(normalize_app_key("Inbox - info@dotphoenixsolutions.com - Outlook"), "outlook");
        assert_eq!(normalize_app_key("Control Panel"), "control panel");
        assert_eq!(normalize_app_key("All Control Panel Items"), "control panel");
        assert_eq!(normalize_app_key("Settings"), "settings");

        let elements = vec![
            DesktopElement {
                id: 1,
                name: "Sent Items".to_string(),
                control_type: "Text".to_string(),
                source: "uia".to_string(),
                rect: ScreenRect { x: 10, y: 10, w: 50, h: 20 },
                automation_id: None,
                is_password: false,
            },
            DesktopElement {
                id: 2,
                name: "Sent Items".to_string(),
                control_type: "TreeItem".to_string(),
                source: "uia".to_string(),
                rect: ScreenRect { x: 10, y: 40, w: 120, h: 24 },
                automation_id: None,
                is_password: false,
            },
        ];
        let best = find_best_matching_element(&elements, "sent items").expect("Should match Sent Items");
        assert_eq!(best.id, 2, "Interactive TreeItem must outrank static Text");

        let wizard_btns = vec![
            DesktopElement {
                id: 1,
                name: "&Next >".to_string(),
                control_type: "Button".to_string(),
                source: "uia".to_string(),
                rect: ScreenRect { x: 10, y: 10, w: 80, h: 28 },
                automation_id: None,
                is_password: false,
            },
            DesktopElement {
                id: 2,
                name: "&Finish".to_string(),
                control_type: "Button".to_string(),
                source: "uia".to_string(),
                rect: ScreenRect { x: 100, y: 10, w: 80, h: 28 },
                automation_id: None,
                is_password: false,
            },
        ];
        assert_eq!(find_best_matching_element(&wizard_btns, "next").unwrap().id, 1);
        assert_eq!(find_best_matching_element(&wizard_btns, "finish").unwrap().id, 2);
    }

    #[test]
    fn test_option_a_uia_safeguards() {
        assert!(is_transparent_web_wrapper(50026, "", "", false));
        assert!(is_transparent_web_wrapper(50033, "   ", "", false));
        assert!(!is_transparent_web_wrapper(50026, "Toolbar", "", false));
        assert!(!is_transparent_web_wrapper(50026, "", "nav-pane", false));
        assert!(!is_transparent_web_wrapper(50026, "", "", true));
        assert!(!is_transparent_web_wrapper(50000, "", "", false));

        assert!(integrity_permits_input(Some(0x2000), Some(0x2000)));
        assert!(integrity_permits_input(Some(0x3000), Some(0x2000)));
        assert!(!integrity_permits_input(Some(0x2000), Some(0x3000)));
        assert!(integrity_permits_input(None, Some(0x3000)));

        let auto_id_el = vec![DesktopElement {
            id: 7,
            name: String::new(),
            control_type: "Button".to_string(),
            source: "uia".to_string(),
            rect: ScreenRect { x: 0, y: 0, w: 40, h: 20 },
            automation_id: Some("submit-order-btn".to_string()),
            is_password: false,
        }];
        let matched = find_best_matching_element(&auto_id_el, "submit-order-btn")
            .expect("Should match by AutomationId");
        assert_eq!(matched.id, 7);
    }
}
