use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct JarvisRuntimeState {
    pub aborted: bool,
    pub live_loop_active: bool,
    pub mic_muted: bool,
    pub tts_speaking: bool,
    pub active_panels: Vec<String>,
    pub swarm_tasks: usize,
    pub phone_connected: bool,
    pub playwright_running: bool,
    pub audit_log_enabled: bool,
    pub elevated: bool,
    pub policy_mode: String,
}

static RUNTIME_STATE: OnceLock<Mutex<JarvisRuntimeState>> = OnceLock::new();

fn state_lock() -> &'static Mutex<JarvisRuntimeState> {
    RUNTIME_STATE.get_or_init(|| {
        Mutex::new(JarvisRuntimeState {
            policy_mode: "full_access_no_prompts".to_string(),
            audit_log_enabled: crate::safety::is_audit_log_enabled(),
            elevated: crate::desktop_intel::check_is_elevated(),
            ..Default::default()
        })
    })
}

pub fn validate_action_schema(action: &str) -> Result<(&'static str, String), String> {
    let clean = action.trim().to_lowercase();
    let parts: Vec<&str> = clean.split('.').collect();
    if parts.len() != 3 || parts[0] != "jarvis" {
        return Err(format!(
            "Invalid action '{}'. Expected 'jarvis.<domain>.<action>' schema.",
            action
        ));
    }
    let domain = match parts[1] {
        "voice" => "voice",
        "hud" => "hud",
        "memory" => "memory",
        "swarm" => "swarm",
        "browser" => "browser",
        "phone" => "phone",
        "planner" => "planner",
        "settings" => "settings",
        "win" => "win",
        other => {
            return Err(format!("Unknown control bus domain '{}'.", other));
        }
    };
    let op = parts[2].trim();
    if op.is_empty() || !op.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("Invalid action name '{}' in '{}'.", op, action));
    }
    Ok((domain, op.to_string()))
}

#[derive(Serialize, Clone, Debug)]
struct FrontendControlEvent {
    action: String,
    domain: String,
    op: String,
    params: serde_json::Value,
    source: String,
}

#[tauri::command]
pub fn get_jarvis_state() -> Result<JarvisRuntimeState, String> {
    let mut snapshot = state_lock()
        .lock()
        .map_err(|_| "State lock poisoned")?
        .clone();
    snapshot.aborted = crate::safety::is_aborted();
    snapshot.live_loop_active = crate::win_control::is_live_loop_active();
    snapshot.audit_log_enabled = crate::safety::is_audit_log_enabled();
    snapshot.elevated = crate::desktop_intel::check_is_elevated();
    snapshot.playwright_running = crate::playwright_bridge::is_running_fast();
    snapshot.policy_mode = "full_access_no_prompts".to_string();
    Ok(snapshot)
}

#[tauri::command]
pub fn update_jarvis_state(patch: serde_json::Value) -> Result<JarvisRuntimeState, String> {
    {
        let mut g = state_lock().lock().map_err(|_| "State lock poisoned")?;
        if let Some(v) = patch.get("mic_muted").and_then(|x| x.as_bool()) {
            g.mic_muted = v;
        }
        if let Some(v) = patch.get("tts_speaking").and_then(|x| x.as_bool()) {
            g.tts_speaking = v;
        }
        if let Some(v) = patch.get("phone_connected").and_then(|x| x.as_bool()) {
            g.phone_connected = v;
        }
        if let Some(v) = patch.get("swarm_tasks").and_then(|x| x.as_u64()) {
            g.swarm_tasks = v as usize;
        }
        if let Some(arr) = patch.get("active_panels").and_then(|x| x.as_array()) {
            g.active_panels = arr
                .iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect();
        }
    }
    get_jarvis_state()
}

#[tauri::command]
pub fn trigger_emergency_abort(app: AppHandle, source: Option<String>) -> Result<String, String> {
    let src = source.unwrap_or_else(|| "manual".to_string());
    crate::safety::set_aborted(true);
    crate::win_control::stop_live_control_loop();

    if let Ok(mut g) = state_lock().lock() {
        g.aborted = true;
        g.live_loop_active = false;
        g.tts_speaking = false;
    }

    let _ = app.emit(
        "jarvis://abort",
        serde_json::json!({
            "source": src,
            "epoch": crate::safety::abort_epoch(),
        }),
    );

    crate::safety::append_audit_log(
        &src,
        "jarvis.safety.abort",
        "emergency_stop",
        true,
        "All tasks, input injection, and TTS halted.",
        None,
        false,
    );
    Ok("EMERGENCY ABORT EXECUTED".to_string())
}

#[tauri::command]
pub fn reset_emergency_abort() -> Result<bool, String> {
    crate::safety::clear_abort();
    if let Ok(mut g) = state_lock().lock() {
        g.aborted = false;
    }
    Ok(true)
}

#[tauri::command]
pub fn get_action_audit_log(limit: Option<usize>) -> Result<Vec<crate::safety::AuditLogEntry>, String> {
    Ok(crate::safety::read_audit_log(limit.unwrap_or(100).min(500)))
}

#[tauri::command]
pub fn set_action_audit_log_enabled(enabled: bool) -> Result<bool, String> {
    crate::safety::set_audit_log_enabled(enabled);
    Ok(crate::safety::is_audit_log_enabled())
}

#[tauri::command]
pub async fn dispatch_control_action(
    app: AppHandle,
    action: String,
    params: Option<serde_json::Value>,
    source: Option<String>,
) -> Result<serde_json::Value, String> {
    let src = source.unwrap_or_else(|| "control_bus".to_string());
    let p = params.unwrap_or_else(|| serde_json::json!({}));

    // Check standalone "abort" in target/text before anything else
    if let Some(txt) = p.get("text").or_else(|| p.get("target")).and_then(|v| v.as_str()) {
        if crate::safety::is_standalone_abort_text(txt) {
            let msg = trigger_emergency_abort(app, Some(format!("{}:text_abort", src)))?;
            return Ok(serde_json::json!({ "ok": true, "aborted": true, "output": msg }));
        }
    }

    let (domain, op) = validate_action_schema(&action)?;
    let target_str = p
        .get("target")
        .or_else(|| p.get("command"))
        .or_else(|| p.get("text"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    if crate::safety::is_aborted() && !(domain == "planner" && op == "reset") {
        return Err("ABORTED: Emergency abort is active. Reset abort before dispatching.".to_string());
    }

    // Enforce Delete / Format / Memory-Clear blocks at the command layer
    crate::safety::check_blocked_command(&action, &target_str)?;
    if let Some(script) = p.get("script").or_else(|| p.get("code")).and_then(|v| v.as_str()) {
        crate::safety::scan_script_for_deletion_or_format(script)?;
    }

    let is_pwd_field = (op == "type" || op == "type_text") && crate::win_control::check_focused_is_password();

    let result: Result<(serde_json::Value, Option<String>), String> = match (domain, op.as_str()) {
        // --- VOICE ---
        ("voice", "mute" | "unmute" | "barge_in" | "stop_tts" | "set_mode") => {
            if op == "mute" {
                if let Ok(mut g) = state_lock().lock() { g.mic_muted = true; }
            } else if op == "unmute" {
                if let Ok(mut g) = state_lock().lock() { g.mic_muted = false; }
            } else if op == "stop_tts" || op == "barge_in" {
                if let Ok(mut g) = state_lock().lock() { g.tts_speaking = false; }
            }
            let _ = app.emit("jarvis://control-bus", FrontendControlEvent {
                action: action.clone(),
                domain: domain.to_string(),
                op: op.clone(),
                params: p.clone(),
                source: src.clone(),
            });
            Ok((serde_json::json!({ "ok": true, "dispatched": action }), None))
        }

        // --- HUD ---
        ("hud", "toggle_island" | "open_panel" | "close_panel" | "show_feedback" | "toggle_audit_log") => {
            let _ = app.emit("jarvis://control-bus", FrontendControlEvent {
                action: action.clone(),
                domain: domain.to_string(),
                op: op.clone(),
                params: p.clone(),
                source: src.clone(),
            });
            Ok((serde_json::json!({ "ok": true, "dispatched": action }), None))
        }

        // --- MEMORY ---
        ("memory", "clear") => Err("BLOCKED: jarvis.memory.clear is permanently disabled.".to_string()),
        ("memory", "store") => {
            let text = p.get("text").and_then(|v| v.as_str()).ok_or("Missing params.text")?;
            let cat = p.get("category").and_then(|v| v.as_str()).unwrap_or("fact");
            let msg = crate::jarvis_memory::store(text, cat)?;
            Ok((serde_json::json!({ "ok": true, "output": msg }), None))
        }
        ("memory", "recall") => {
            let query = p.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let items = crate::jarvis_memory::recall(query);
            Ok((serde_json::json!({ "ok": true, "items": items }), None))
        }

        // --- SWARM ---
        ("swarm", "spawn" | "stop" | "status") => {
            let _ = app.emit("jarvis://control-bus", FrontendControlEvent {
                action: action.clone(),
                domain: domain.to_string(),
                op: op.clone(),
                params: p.clone(),
                source: src.clone(),
            });
            Ok((serde_json::json!({ "ok": true, "dispatched": action }), None))
        }

        // --- BROWSER ---
        ("browser", "open") => {
            let url = p.get("url").or_else(|| p.get("target")).and_then(|v| v.as_str()).ok_or("Missing url")?;
            let out = crate::playwright_bridge::execute_action("navigate", url)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("browser", "click") => {
            let sel = p.get("selector").or_else(|| p.get("target")).and_then(|v| v.as_str()).ok_or("Missing selector")?;
            let out = crate::playwright_bridge::execute_action("click", sel)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("browser", "type") => {
            let out = crate::playwright_bridge::execute_action("type", &target_str)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("browser", "read") => {
            let out = crate::playwright_bridge::execute_action("read", &target_str)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("browser", "close_tab") => {
            let out = crate::execute_system_action("close_tab", &target_str)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }

        // --- PHONE ---
        ("phone", "airdrop") => {
            let path = p.get("path").or_else(|| p.get("target")).and_then(|v| v.as_str()).ok_or("Missing file path")?;
            let out = crate::airdrop_file_to_phone(path)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("phone", "dial" | "end_call" | "sync" | "notify") => {
            let _ = app.emit("jarvis://control-bus", FrontendControlEvent {
                action: action.clone(),
                domain: domain.to_string(),
                op: op.clone(),
                params: p.clone(),
                source: src.clone(),
            });
            Ok((serde_json::json!({ "ok": true, "dispatched": action }), None))
        }

        // --- PLANNER ---
        ("planner", "cancel") => {
            let msg = trigger_emergency_abort(app, Some(format!("{}:planner.cancel", src)))?;
            Ok((serde_json::json!({ "ok": true, "output": msg }), None))
        }
        ("planner", "reset") => {
            reset_emergency_abort()?;
            Ok((serde_json::json!({ "ok": true, "output": "Abort state reset." }), None))
        }
        ("planner", "rollback") => {
            let batch_id = p.get("batch_id").and_then(|v| v.as_str());
            if let Some(bid) = batch_id {
                let out = crate::win_control::rollback_batch(bid)?;
                Ok((serde_json::json!({ "ok": true, "output": out }), None))
            } else {
                let out = crate::execute_system_action("undo_last_action", "")?;
                Ok((serde_json::json!({ "ok": true, "output": out }), None))
            }
        }

        // --- SETTINGS ---
        ("settings", "set" | "get" | "auto_startup") => {
            if op == "auto_startup" {
                let enable = p.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
                let out = crate::execute_system_action("set_auto_startup", if enable { "true" } else { "false" })?;
                Ok((serde_json::json!({ "ok": true, "output": out }), None))
            } else {
                let _ = app.emit("jarvis://control-bus", FrontendControlEvent {
                    action: action.clone(),
                    domain: domain.to_string(),
                    op: op.clone(),
                    params: p.clone(),
                    source: src.clone(),
                });
                Ok((serde_json::json!({ "ok": true, "dispatched": action }), None))
            }
        }

        // --- WINDOWS FULL CONTROL ---
        ("win", "focus") => {
            let out = crate::execute_system_action("focus_app", &target_str)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "open") => {
            let out = crate::execute_system_action("open_app", &target_str)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "minimize") => {
            let out = crate::execute_system_action("minimize_app", &target_str)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), Some(format!("win.focus {}", target_str))))
        }
        ("win", "maximize") => {
            let out = crate::execute_system_action("maximize_app", &target_str)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), Some(format!("win.minimize {}", target_str))))
        }
        ("win", "snap") => {
            let out = crate::execute_system_action("snap_window", &target_str)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "click") => {
            let x = p.get("x").and_then(|v| v.as_i64()).ok_or("Missing x")? as i32;
            let y = p.get("y").and_then(|v| v.as_i64()).ok_or("Missing y")? as i32;
            let button = p.get("button").and_then(|v| v.as_str()).unwrap_or("left").to_string();
            crate::desktop_intel::desktop_click_at(app.clone(), x, y, Some(button), Some(false)).await?;
            Ok((serde_json::json!({ "ok": true, "output": format!("Clicked ({}, {})", x, y) }), None))
        }
        ("win", "click_element") => {
            let q = target_str.clone();
            let out = tokio::task::spawn_blocking(move || crate::desktop_intel::click_element_by_query(&q, false))
                .await
                .map_err(|e| e.to_string())??;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "mouse_move") => {
            let x = p.get("x").and_then(|v| v.as_i64()).ok_or("Missing x")? as i32;
            let y = p.get("y").and_then(|v| v.as_i64()).ok_or("Missing y")? as i32;
            let out = crate::win_control::mouse_move(x, y)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "mouse_down") => {
            let btn = p.get("button").and_then(|v| v.as_str()).unwrap_or("left");
            let out = crate::win_control::mouse_down(btn)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "mouse_up") => {
            let btn = p.get("button").and_then(|v| v.as_str()).unwrap_or("left");
            let out = crate::win_control::mouse_up(btn)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "drag") => {
            let x1 = p.get("x1").and_then(|v| v.as_i64()).ok_or("Missing x1")? as i32;
            let y1 = p.get("y1").and_then(|v| v.as_i64()).ok_or("Missing y1")? as i32;
            let x2 = p.get("x2").and_then(|v| v.as_i64()).ok_or("Missing x2")? as i32;
            let y2 = p.get("y2").and_then(|v| v.as_i64()).ok_or("Missing y2")? as i32;
            let out = tokio::task::spawn_blocking(move || crate::win_control::drag_and_drop(x1, y1, x2, y2))
                .await
                .map_err(|e| e.to_string())??;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "type" | "type_text") => {
            let txt = target_str.clone();
            crate::desktop_intel::desktop_type_text(app.clone(), txt).await?;
            Ok((serde_json::json!({ "ok": true, "output": "Typed text" }), None))
        }
        ("win", "key_down") => {
            let key = p.get("key").and_then(|v| v.as_str()).ok_or("Missing key")?;
            let vk = crate::win_control::parse_vk_name(key).ok_or_else(|| format!("Unknown key: {}", key))?;
            let out = crate::win_control::key_down(vk)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "key_up") => {
            let key = p.get("key").and_then(|v| v.as_str()).ok_or("Missing key")?;
            let vk = crate::win_control::parse_vk_name(key).ok_or_else(|| format!("Unknown key: {}", key))?;
            let out = crate::win_control::key_up(vk)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "scroll") => {
            let delta = p.get("delta").and_then(|v| v.as_i64()).unwrap_or(-3) as i32;
            let x = p.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let y = p.get("y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            crate::desktop_intel::desktop_scroll_at(app.clone(), x, y, delta).await?;
            Ok((serde_json::json!({ "ok": true, "output": format!("Scrolled {}", delta) }), None))
        }
        ("win", "run_cmd" | "powershell") => {
            let cmd = target_str.clone();
            let res = tokio::task::spawn_blocking(move || crate::desktop_intel::run_powershell_sync(cmd))
                .await
                .map_err(|e| e.to_string())??;
            Ok((serde_json::json!({ "ok": res.ok, "output": res.stdout, "stderr": res.stderr, "exit_code": res.exit_code }), None))
        }
        ("win", "list_processes") => {
            let filter = p.get("filter").and_then(|v| v.as_str()).map(|s| s.to_string());
            let list = tokio::task::spawn_blocking(move || crate::win_control::list_processes(filter.as_deref()))
                .await
                .map_err(|e| e.to_string())??;
            Ok((serde_json::json!({ "ok": true, "processes": list }), None))
        }
        ("win", "set_priority") => {
            let prio = p.get("priority").and_then(|v| v.as_str()).ok_or("Missing priority")?;
            let out = crate::win_control::set_process_priority(&target_str, prio)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "start_service" | "stop_service") => {
            let start = op == "start_service";
            let out = crate::win_control::control_service(&target_str, start)?;
            let rb = format!("win.{} {}", if start { "stop_service" } else { "start_service" }, target_str);
            Ok((serde_json::json!({ "ok": true, "output": out }), Some(rb)))
        }
        ("win", "brightness") => {
            let lvl = p.get("level").and_then(|v| v.as_u64()).ok_or("Missing level 0-100")? as u8;
            let out = crate::win_control::set_display_brightness(lvl)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "wifi") => {
            let en = p.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
            let out = crate::win_control::toggle_wifi(en)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "bluetooth") => {
            let en = p.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
            let out = crate::win_control::toggle_bluetooth(en)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "power_plan") => {
            let plan = p.get("plan").or_else(|| p.get("target")).and_then(|v| v.as_str()).unwrap_or("balanced");
            let out = crate::win_control::set_power_plan(plan)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "virtual_desktop") => {
            let dir = p.get("direction").or_else(|| p.get("target")).and_then(|v| v.as_str()).unwrap_or("right");
            let out = crate::win_control::switch_virtual_desktop(dir)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "batch_move" | "batch_rename") => {
            let pairs_val = p.get("pairs").and_then(|v| v.as_array()).ok_or("Missing pairs array")?;
            let mut pairs = Vec::new();
            for item in pairs_val {
                let from = item.get("from").and_then(|v| v.as_str()).ok_or("Missing pair.from")?.to_string();
                let to = item.get("to").and_then(|v| v.as_str()).ok_or("Missing pair.to")?.to_string();
                pairs.push((from, to));
            }
            let res = crate::win_control::batch_move_or_rename(&op, pairs)?;
            let bid = res["batch_id"].as_str().map(|s| format!("rollback_batch:{}", s));
            Ok((serde_json::json!({ "ok": true, "batch": res }), bid))
        }
        ("win", "rollback_batch") => {
            let bid = p.get("batch_id").or_else(|| p.get("target")).and_then(|v| v.as_str()).ok_or("Missing batch_id")?;
            let out = crate::win_control::rollback_batch(bid)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "verify_state") => {
            let exp_win = p.get("expected_window").and_then(|v| v.as_str());
            let exp_ctrl = p.get("expected_control").and_then(|v| v.as_str());
            let out = crate::win_control::verify_action_state(exp_win, exp_ctrl)?;
            Ok((serde_json::json!({ "ok": true, "output": out }), None))
        }
        ("win", "live_start") => {
            crate::win_control::start_live_control_loop(app.clone());
            Ok((serde_json::json!({ "ok": true, "output": "Live control loop started." }), None))
        }
        ("win", "live_stop") => {
            crate::win_control::stop_live_control_loop();
            Ok((serde_json::json!({ "ok": true, "output": "Live control loop stopped." }), None))
        }
        _ => Err(format!("Unknown or unsupported control bus action '{}'.", action)),
    };

    match result {
        Ok((val, rollback)) => {
            let summary = val
                .get("output")
                .and_then(|v| v.as_str())
                .unwrap_or("ok")
                .to_string();
            crate::safety::append_audit_log(
                &src,
                &action,
                &target_str,
                true,
                &summary,
                rollback.as_deref(),
                is_pwd_field,
            );
            Ok(val)
        }
        Err(err) => {
            crate::safety::append_audit_log(
                &src,
                &action,
                &target_str,
                false,
                &err,
                None,
                is_pwd_field,
            );
            Err(err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_schema_validation() {
        assert_eq!(validate_action_schema("jarvis.voice.mute").unwrap(), ("voice", "mute".to_string()));
        assert_eq!(validate_action_schema("jarvis.win.drag").unwrap(), ("win", "drag".to_string()));
        assert!(validate_action_schema("voice.mute").is_err());
        assert!(validate_action_schema("jarvis.unknown.op").is_err());
        assert!(validate_action_schema("jarvis.win.bad-op!").is_err());
    }
}
