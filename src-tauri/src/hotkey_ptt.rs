//! Global Push-to-Talk / Tap-to-Toggle hotkey listener powered by `handy-keys`.
//!
//! Runs a dedicated manager thread that registers a global shortcut (default:
//! `ctrl+shift+space`, overridable via `JARVIS_PTT_HOTKEY`) and emits
//! `jarvis://ptt-hotkey` events on key-down and key-up so Jarvis's existing
//! voice pipeline can support both Hold-to-Talk and Tap-to-Toggle from any app.

use handy_keys::{Hotkey, HotkeyManager, HotkeyState};
use serde::Serialize;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

#[derive(Clone, Serialize)]
struct PttHotkeyPayload {
    pressed: bool,
    hotkey: String,
}

pub fn start_ptt_hotkey_listener(app: AppHandle) {
    let hotkey_str = std::env::var("JARVIS_PTT_HOTKEY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "ctrl+shift+space".to_string());

    let Ok(hotkey) = hotkey_str.parse::<Hotkey>() else {
        eprintln!("[PTT] Invalid JARVIS_PTT_HOTKEY '{}', skipping global hotkey.", hotkey_str);
        return;
    };

    let Ok(manager) = HotkeyManager::new_with_blocking() else {
        eprintln!("[PTT] Failed to initialize handy-keys HotkeyManager.");
        return;
    };

    let Ok(hotkey_id) = manager.register(hotkey) else {
        eprintln!("[PTT] Failed to register global hotkey '{}'.", hotkey_str);
        return;
    };

    let abort_hotkey_str = std::env::var("JARVIS_ABORT_HOTKEY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "ctrl+alt+x".to_string());
    let abort_hotkey_id = abort_hotkey_str
        .parse::<Hotkey>()
        .ok()
        .and_then(|hk| manager.register(hk).ok());

    let _ = thread::Builder::new()
        .name("jarvis-ptt-hotkey".to_string())
        .spawn(move || {
            loop {
                while let Some(event) = manager.try_recv() {
                    if event.id == hotkey_id {
                        let pressed = event.state == HotkeyState::Pressed;
                        let _ = app.emit(
                            "jarvis://ptt-hotkey",
                            PttHotkeyPayload {
                                pressed,
                                hotkey: hotkey_str.clone(),
                            },
                        );
                    } else if Some(event.id) == abort_hotkey_id && event.state == HotkeyState::Pressed {
                        let _ = crate::control_bus::trigger_emergency_abort(
                            app.clone(),
                            Some(format!("hotkey:{}", abort_hotkey_str)),
                        );
                    }
                }
                thread::sleep(Duration::from_millis(12));
            }
        });
}
