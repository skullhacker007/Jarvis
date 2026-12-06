use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

static LIVE_LOOP_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn is_live_loop_active() -> bool {
    LIVE_LOOP_ACTIVE.load(Ordering::SeqCst)
}

pub fn stop_live_control_loop() {
    LIVE_LOOP_ACTIVE.store(false, Ordering::SeqCst);
}

#[derive(Serialize, Clone, Debug)]
pub struct LiveContextPayload {
    pub timestamp_ms: u64,
    pub window_title: String,
    pub process_name: String,
    pub is_elevated_target: bool,
    pub element_count: usize,
    pub top_elements: Vec<String>,
}

/// Start throttled live context loop (~1.5 FPS or on focus change) while active control is enabled.
pub fn start_live_control_loop(app: AppHandle) {
    if LIVE_LOOP_ACTIVE.swap(true, Ordering::SeqCst) {
        return; // Already running
    }
    let _ = crate::desktop_intel::start_desktop_mirror(app.clone());
    let _ = thread::Builder::new()
        .name("jarvis-live-loop".to_string())
        .spawn(move || {
            let mut last_title = String::new();
            while LIVE_LOOP_ACTIVE.load(Ordering::SeqCst) && !crate::safety::is_aborted() {
                let win = crate::desktop_intel::get_active_window_details();
                let title = win.title;

                let elements = crate::desktop_intel::scan_foreground_uia_cached(15, false).unwrap_or_default();
                let top_elements: Vec<String> = elements
                    .iter()
                    .take(8)
                    .map(|e| format!("{}:{}", e.control_type, e.name))
                    .collect();

                let ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);

                let _ = app.emit(
                    "jarvis://live-context",
                    LiveContextPayload {
                        timestamp_ms: ts,
                        window_title: title.clone(),
                        process_name: format!("hwnd:{}", win.hwnd),
                        is_elevated_target: win.elevated,
                        element_count: elements.len(),
                        top_elements,
                    },
                );

                let sleep_ms = if title != last_title {
                    last_title = title;
                    350
                } else {
                    700
                };
                thread::sleep(Duration::from_millis(sleep_ms));
            }
            LIVE_LOOP_ACTIVE.store(false, Ordering::SeqCst);
        });
}

/// Verify expected post-action state (active window title substring and/or UIA control name).
pub fn verify_action_state(
    expected_window: Option<&str>,
    expected_control: Option<&str>,
) -> Result<String, String> {
    if crate::safety::is_aborted() {
        return Err("ABORTED during verification.".to_string());
    }
    if let Some(exp_win) = expected_window {
        let exp_lower = exp_win.trim().to_lowercase();
        if !exp_lower.is_empty() {
            let win = crate::desktop_intel::get_active_window_details();
            let title_l = win.title.to_lowercase();
            if !title_l.contains(&exp_lower) {
                return Err(format!(
                    "Verification failed: expected window '{}', got '{}'",
                    exp_win, win.title
                ));
            }
        }
    }
    if let Some(exp_ctrl) = expected_control {
        let exp_lower = exp_ctrl.trim().to_lowercase();
        if !exp_lower.is_empty() {
            let elems = crate::desktop_intel::scan_foreground_uia_cached(60, true)?;
            let found = elems
                .iter()
                .any(|e| e.name.to_lowercase().contains(&exp_lower));
            if !found {
                return Err(format!(
                    "Verification failed: control '{}' not found in foreground UIA.",
                    exp_ctrl
                ));
            }
        }
    }
    Ok("Action state verified.".to_string())
}

// =============================================================
// INPUT PRIMITIVES (mouse_down/move/up/drag, key_down/up)
// =============================================================

#[cfg(windows)]
pub fn check_focused_is_password() -> bool {
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(uia): Result<IUIAutomation, _> =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        else {
            return false;
        };
        let Ok(focused) = uia.GetFocusedElement() else {
            return false;
        };
        focused
            .CurrentIsPassword()
            .map(|b| b.as_bool())
            .unwrap_or(false)
    }
}

#[cfg(not(windows))]
pub fn check_focused_is_password() -> bool {
    false
}

#[cfg(windows)]
fn send_mouse_flags(flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEINPUT,
    };
    unsafe {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn mouse_move(x: i32, y: i32) -> Result<String, String> {
    if crate::safety::is_aborted() {
        return Err("ABORTED".to_string());
    }
    let _guard = crate::safety::input_lock()
        .lock()
        .map_err(|_| "Input lock poisoned")?;
    #[cfg(windows)]
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::SetCursorPos(x, y);
    }
    Ok(format!("Moved cursor to ({}, {})", x, y))
}

pub fn mouse_down(button: &str) -> Result<String, String> {
    if crate::safety::is_aborted() {
        return Err("ABORTED".to_string());
    }
    let _guard = crate::safety::input_lock()
        .lock()
        .map_err(|_| "Input lock poisoned")?;
    #[cfg(windows)]
    {
        use windows::Win32::UI::Input::KeyboardAndMouse::{MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_RIGHTDOWN};
        let flag = if button.eq_ignore_ascii_case("right") {
            MOUSEEVENTF_RIGHTDOWN
        } else {
            MOUSEEVENTF_LEFTDOWN
        };
        send_mouse_flags(flag);
    }
    Ok(format!("Mouse {} down", button))
}

pub fn mouse_up(button: &str) -> Result<String, String> {
    let _guard = crate::safety::input_lock()
        .lock()
        .map_err(|_| "Input lock poisoned")?;
    #[cfg(windows)]
    {
        use windows::Win32::UI::Input::KeyboardAndMouse::{MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTUP};
        let flag = if button.eq_ignore_ascii_case("right") {
            MOUSEEVENTF_RIGHTUP
        } else {
            MOUSEEVENTF_LEFTUP
        };
        send_mouse_flags(flag);
    }
    Ok(format!("Mouse {} up", button))
}

pub fn drag_and_drop(x1: i32, y1: i32, x2: i32, y2: i32) -> Result<String, String> {
    if crate::safety::is_aborted() {
        return Err("ABORTED".to_string());
    }
    let _guard = crate::safety::input_lock()
        .lock()
        .map_err(|_| "Input lock poisoned")?;
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::{MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP};
        use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;
        let _ = SetCursorPos(x1, y1);
        thread::sleep(Duration::from_millis(40));
        send_mouse_flags(MOUSEEVENTF_LEFTDOWN);
        let steps = 12;
        for i in 1..=steps {
            if crate::safety::is_aborted() {
                send_mouse_flags(MOUSEEVENTF_LEFTUP);
                return Err("ABORTED during drag".to_string());
            }
            let nx = x1 + ((x2 - x1) * i) / steps;
            let ny = y1 + ((y2 - y1) * i) / steps;
            let _ = SetCursorPos(nx, ny);
            thread::sleep(Duration::from_millis(16));
        }
        send_mouse_flags(MOUSEEVENTF_LEFTUP);
    }
    Ok(format!("Dragged ({}, {}) -> ({}, {})", x1, y1, x2, y2))
}

pub fn parse_vk_name(name: &str) -> Option<u16> {
    match name.trim().to_lowercase().as_str() {
        "ctrl" | "control" => Some(0x11),
        "shift" => Some(0x10),
        "alt" | "menu" => Some(0x12),
        "win" | "lwin" => Some(0x5B),
        "enter" | "return" => Some(0x0D),
        "esc" | "escape" => Some(0x1B),
        "tab" => Some(0x09),
        "space" => Some(0x20),
        "backspace" => Some(0x08),
        "left" => Some(0x25),
        "up" => Some(0x26),
        "right" => Some(0x27),
        "down" => Some(0x28),
        s if s.len() == 1 => {
            let ch = s.chars().next()?.to_ascii_uppercase();
            if ch.is_ascii_alphanumeric() {
                Some(ch as u16)
            } else {
                None
            }
        }
        _ => name.trim().parse::<u16>().ok(),
    }
}

pub fn key_down(vk: u16) -> Result<String, String> {
    if crate::safety::is_aborted() {
        return Err("ABORTED".to_string());
    }
    let _guard = crate::safety::input_lock()
        .lock()
        .map_err(|_| "Input lock poisoned")?;
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, VIRTUAL_KEY,
        };
        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: 0,
                    dwFlags: KEYBD_EVENT_FLAGS(0),
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
    Ok(format!("Key down VK {}", vk))
}

pub fn key_up(vk: u16) -> Result<String, String> {
    let _guard = crate::safety::input_lock()
        .lock()
        .map_err(|_| "Input lock poisoned")?;
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
        };
        let input = INPUT {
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
        };
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
    Ok(format!("Key up VK {}", vk))
}

// =============================================================
// PROCESS, SERVICE & SYSTEM SETTINGS CONTROL
// =============================================================

pub fn list_processes(filter: Option<&str>) -> Result<Vec<serde_json::Value>, String> {
    let mut sys = sysinfo::System::new_all();
    sys.refresh_all();
    let f = filter.unwrap_or("").trim().to_lowercase();
    let mut out = Vec::new();
    for (pid, proc_) in sys.processes() {
        let name = proc_.name().to_string_lossy().to_string();
        if !f.is_empty() && !name.to_lowercase().contains(&f) {
            continue;
        }
        out.push(serde_json::json!({
            "pid": pid.as_u32(),
            "name": name,
            "cpu_usage": proc_.cpu_usage(),
            "memory_mb": proc_.memory() / (1024 * 1024),
        }));
    }
    out.sort_by(|a, b| {
        b["memory_mb"]
            .as_u64()
            .unwrap_or(0)
            .cmp(&a["memory_mb"].as_u64().unwrap_or(0))
    });
    out.truncate(60);
    Ok(out)
}

pub fn set_process_priority(target: &str, priority: &str) -> Result<String, String> {
    let prio = match priority.trim().to_lowercase().as_str() {
        "idle" | "low" => "Idle",
        "below_normal" => "BelowNormal",
        "normal" => "Normal",
        "above_normal" => "AboveNormal",
        "high" => "High",
        "realtime" => "RealTime",
        _ => return Err(format!("Unsupported priority: {}", priority)),
    };
    let clean = target.trim().replace('\'', "''");
    let script = if clean.chars().all(|c| c.is_ascii_digit()) {
        format!(
            "(Get-Process -Id {clean}).PriorityClass = '{prio}'; 'OK'"
        )
    } else {
        format!(
            "Get-Process -Name '{clean}' -ErrorAction Stop | ForEach-Object {{ $_.PriorityClass = '{prio}' }}; 'OK'"
        )
    };
    crate::desktop_intel::run_powershell_sync(script).map(|r| r.stdout)
}

pub fn control_service(name: &str, start: bool) -> Result<String, String> {
    let clean = name.trim().replace('\'', "''");
    if clean.is_empty() {
        return Err("Service name required.".to_string());
    }
    let cmd = if start { "Start-Service" } else { "Stop-Service" };
    let script = format!("{cmd} -Name '{clean}' -ErrorAction Stop; (Get-Service -Name '{clean}').Status");
    crate::desktop_intel::run_powershell_sync(script).map(|r| r.stdout)
}

pub fn set_display_brightness(level: u8) -> Result<String, String> {
    let clamped = level.min(100);
    let script = format!(
        "(Get-WmiObject -Namespace root/WMI -Class WmiMonitorBrightnessMethods).WmiSetBrightness(1, {clamped}); 'Brightness set to {clamped}%'"
    );
    crate::desktop_intel::run_powershell_sync(script).map(|r| r.stdout)
}

pub fn toggle_wifi(enable: bool) -> Result<String, String> {
    let state = if enable { "enable" } else { "disable" };
    let script = format!(
        "Get-NetAdapter | Where-Object {{ $_.Name -like '*Wi-Fi*' -or $_.InterfaceDescription -like '*Wireless*' }} | {}-NetAdapter -Confirm:$false; 'Wi-Fi {state}d'",
        if enable { "Enable" } else { "Disable" }
    );
    crate::desktop_intel::run_powershell_sync(script).map(|r| r.stdout)
}

pub fn toggle_bluetooth(enable: bool) -> Result<String, String> {
    let state = if enable { "On" } else { "Off" };
    let script = format!(
        "Get-PnpDevice -Class Bluetooth | Where-Object {{ $_.FriendlyName -notlike '*Enumerator*' }} | {}-PnpDevice -Confirm:$false -ErrorAction SilentlyContinue; 'Bluetooth {state}'",
        if enable { "Enable" } else { "Disable" }
    );
    crate::desktop_intel::run_powershell_sync(script).map(|r| r.stdout)
}

pub fn set_power_plan(plan: &str) -> Result<String, String> {
    let guid = match plan.trim().to_lowercase().as_str() {
        "balanced" => "381b4222-f694-41f0-9685-ff5bb260df2e",
        "high" | "high_performance" | "performance" => "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c",
        "saver" | "power_saver" | "low" => "a1841308-3541-4fab-bc81-f71556f20b4a",
        _ => return Err("Use balanced, high_performance, or power_saver.".to_string()),
    };
    crate::desktop_intel::run_powershell_sync(format!("powercfg /setactive {guid}; 'Power plan updated'")).map(|r| r.stdout)
}

pub fn switch_virtual_desktop(direction: &str) -> Result<String, String> {
    let arrow = match direction.trim().to_lowercase().as_str() {
        "left" | "prev" | "previous" => 0x25u8,
        "right" | "next" => 0x27u8,
        _ => return Err("Use left or right.".to_string()),
    };
    let _guard = crate::safety::input_lock()
        .lock()
        .map_err(|_| "Input lock poisoned")?;
    crate::win32_system_agent::send_key_combo_3(0x5B, 0x11, arrow);
    Ok(format!("Switched virtual desktop {}", direction))
}

// =============================================================
// BATCH FILE OPS (MOVE / RENAME / ARCHIVE — NO DELETE) + ROLLBACK
// =============================================================

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BatchMoveRecord {
    pub from: String,
    pub to: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BatchRollbackManifest {
    pub batch_id: String,
    pub op: String,
    pub moves: Vec<BatchMoveRecord>,
}

fn rollback_dir() -> PathBuf {
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    let mut p = PathBuf::from(appdata);
    p.push("Jarvis");
    p.push("batch_rollbacks");
    let _ = fs::create_dir_all(&p);
    p
}

pub fn batch_move_or_rename(op: &str, pairs: Vec<(String, String)>) -> Result<serde_json::Value, String> {
    if pairs.is_empty() {
        return Err("No file pairs provided.".to_string());
    }
    let batch_id = format!(
        "batch-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    );
    let mut completed = Vec::new();
    for (src, dst) in &pairs {
        let src_p = Path::new(src);
        let dst_p = Path::new(dst);
        if !src_p.exists() {
            return Err(format!("Source does not exist: {}", src));
        }
        if let Some(parent) = dst_p.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::rename(src_p, dst_p).map_err(|e| format!("Failed {} -> {}: {}", src, dst, e))?;
        completed.push(BatchMoveRecord {
            from: src.clone(),
            to: dst.clone(),
        });
    }

    let manifest = BatchRollbackManifest {
        batch_id: batch_id.clone(),
        op: op.to_string(),
        moves: completed,
    };
    let manifest_path = rollback_dir().join(format!("{}.json", batch_id));
    if let Ok(json) = serde_json::to_string_pretty(&manifest) {
        let _ = fs::write(&manifest_path, json);
    }

    Ok(serde_json::json!({
        "batch_id": batch_id,
        "count": manifest.moves.len(),
        "rollback_manifest": manifest_path.to_string_lossy()
    }))
}

pub fn rollback_batch(batch_id: &str) -> Result<String, String> {
    let manifest_path = rollback_dir().join(format!("{}.json", batch_id.trim()));
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("Rollback manifest not found: {}", e))?;
    let manifest: BatchRollbackManifest =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid manifest: {}", e))?;
    let mut restored = 0usize;
    for rec in manifest.moves.iter().rev() {
        let cur = Path::new(&rec.to);
        let orig = Path::new(&rec.from);
        if cur.exists() {
            if let Some(parent) = orig.parent() {
                let _ = fs::create_dir_all(parent);
            }
            fs::rename(cur, orig).map_err(|e| format!("Rollback failed {} -> {}: {}", rec.to, rec.from, e))?;
            restored += 1;
        }
    }
    Ok(format!("Rolled back {} item(s) from {}", restored, batch_id))
}
