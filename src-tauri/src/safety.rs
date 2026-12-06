use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

static ABORT_SIGNAL: AtomicBool = AtomicBool::new(false);
static ABORT_EPOCH: AtomicU64 = AtomicU64::new(0);
static AUDIT_ENABLED: AtomicBool = AtomicBool::new(true);
static INPUT_MUTEX: OnceLock<Mutex<()>> = OnceLock::new();
static AUDIT_MUTEX: OnceLock<Mutex<()>> = OnceLock::new();

pub fn input_lock() -> &'static Mutex<()> {
    INPUT_MUTEX.get_or_init(|| Mutex::new(()))
}

pub fn is_aborted() -> bool {
    ABORT_SIGNAL.load(Ordering::SeqCst)
}

pub fn abort_epoch() -> u64 {
    ABORT_EPOCH.load(Ordering::SeqCst)
}

pub fn set_aborted(val: bool) {
    if val {
        ABORT_EPOCH.fetch_add(1, Ordering::SeqCst);
    }
    ABORT_SIGNAL.store(val, Ordering::SeqCst);
}

pub fn clear_abort() {
    ABORT_SIGNAL.store(false, Ordering::SeqCst);
}

pub fn is_audit_log_enabled() -> bool {
    AUDIT_ENABLED.load(Ordering::SeqCst)
}

pub fn set_audit_log_enabled(enabled: bool) {
    AUDIT_ENABLED.store(enabled, Ordering::SeqCst);
}

/// Matches standalone word "abort" (case-insensitive), ignoring words like "aborted" or "aboriginal".
pub fn is_standalone_abort_text(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower
        .split(|c: char| !c.is_alphanumeric())
        .any(|tok| tok == "abort")
}

/// Check if an action + target is hard-blocked by the Delete / Format / Memory-Clear policy.
pub fn check_blocked_command(action: &str, target: &str) -> Result<(), String> {
    let norm_act = action.trim().to_lowercase();
    let blocked_actions = [
        "delete_file",
        "delete_folder",
        "rmdir",
        "del",
        "erase",
        "memory_clear",
        "memory.clear",
        "clear_memory",
        "clear_memory_items",
        "format",
        "format_disk",
        "format_volume",
        "clear_disk",
        "diskpart",
        "bcdedit",
    ];
    if blocked_actions.contains(&norm_act.as_str()) {
        return Err(format!(
            "BLOCKED: '{}' is permanently disabled by JARVIS Delete/Format/Memory-Protection policy.",
            action
        ));
    }

    let is_shell_or_script = matches!(
        norm_act.as_str(),
        "run_cmd"
            | "cmd"
            | "run_as_admin"
            | "elevated_cmd"
            | "desktop_run_powershell"
            | "desktop_smart_command"
            | "self_heal_code"
            | "write_code"
            | "win.run_cmd"
            | "win.powershell"
            | "powershell"
            | "exec"
            | "shell"
    );

    if is_shell_or_script || !target.trim().is_empty() {
        let lower = target.to_lowercase();

        // Hard-blocked obfuscation / encoded shell execution
        if is_shell_or_script
            && (lower.contains("-encodedcommand")
                || lower.contains(" -enc ")
                || lower.contains("invoke-expression")
                || lower.contains("iex("))
        {
            return Err("BLOCKED: Encoded or dynamic Invoke-Expression shell commands are blocked.".to_string());
        }

        // Tokenize command-like separators and check exact command tokens
        if is_shell_or_script {
            let blocked_tokens = [
                "format",
                "format-volume",
                "clear-disk",
                "diskpart",
                "bcdedit",
                "del",
                "erase",
                "rd",
                "rmdir",
                "remove-item",
                "clear-recyclebin",
                "rm",
            ];
            for segment in lower.split(|c| c == ';' || c == '|' || c == '&' || c == '\n' || c == '\r') {
                let words: Vec<&str> = segment
                    .split_whitespace()
                    .map(|w| w.trim_matches(|ch: char| ch == '"' || ch == '\'' || ch == '(' || ch == ')'))
                    .filter(|w| !w.is_empty())
                    .collect();
                for (idx, word) in words.iter().enumerate() {
                    let base = word.rsplit(['\\', '/']).next().unwrap_or(word);
                    let base_no_ext = base.strip_suffix(".exe").unwrap_or(base);
                    // Also catch cmd /c del ... or powershell -Command Remove-Item ...
                    let is_cmd_pos = idx == 0
                        || matches!(
                            words.get(idx.saturating_sub(1)).copied(),
                            Some("/c" | "/k" | "-c" | "-command" | "sudo" | "cmd" | "powershell" | "pwsh")
                        );
                    if is_cmd_pos && blocked_tokens.contains(&base_no_ext) {
                        return Err(format!(
                            "BLOCKED: Command '{}' is prohibited by JARVIS Delete/Format policy.",
                            base_no_ext
                        ));
                    }
                    // Even outside idx==0, block unambiguous destructive PowerShell/disk/boot cmdlets anywhere
                    if matches!(
                        base_no_ext,
                        "format-volume" | "clear-disk" | "diskpart" | "bcdedit" | "remove-item" | "clear-recyclebin"
                    ) {
                        return Err(format!(
                            "BLOCKED: '{}' is prohibited by JARVIS Delete/Format policy.",
                            base_no_ext
                        ));
                    }
                }
            }
        }
    }

    Ok(())
}

/// Scan Python / Node / PowerShell / Batch script content before execution for file deletion or disk formatting.
pub fn scan_script_for_deletion_or_format(script: &str) -> Result<(), String> {
    let lower = script.to_lowercase();
    let forbidden_patterns = [
        ("os.remove(", "Python os.remove()"),
        ("os.unlink(", "Python os.unlink()"),
        ("os.rmdir(", "Python os.rmdir()"),
        ("os.removedirs(", "Python os.removedirs()"),
        ("shutil.rmtree(", "Python shutil.rmtree()"),
        (".unlink(", "Path.unlink()"),
        ("fs.unlink(", "Node fs.unlink()"),
        ("fs.unlinksync(", "Node fs.unlinkSync()"),
        ("fs.rm(", "Node fs.rm()"),
        ("fs.rmsync(", "Node fs.rmSync()"),
        ("fs.rmdir(", "Node fs.rmdir()"),
        ("fs.rmdirsync(", "Node fs.rmdirSync()"),
        ("rimraf(", "Node rimraf()"),
        ("remove-item", "PowerShell Remove-Item"),
        ("clear-recyclebin", "PowerShell Clear-RecycleBin"),
        ("format-volume", "PowerShell Format-Volume"),
        ("clear-disk", "PowerShell Clear-Disk"),
        ("diskpart", "diskpart"),
        ("bcdedit", "bcdedit"),
        ("system.io.file]::delete", ".NET File.Delete"),
        ("system.io.directory]::delete", ".NET Directory.Delete"),
    ];

    for (pat, label) in forbidden_patterns {
        if lower.contains(pat) {
            return Err(format!(
                "BLOCKED: Script contains prohibited delete/format operation ({}).",
                label
            ));
        }
    }
    Ok(())
}

/// Redact common API keys, bearer tokens, and secrets from audit log strings.
pub fn redact_secrets(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for word in input.split_inclusive(char::is_whitespace) {
        let trimmed = word.trim();
        let is_secret = trimmed.starts_with("sk-")
            || trimmed.starts_with("gsk_")
            || trimmed.starts_with("AIza")
            || trimmed.starts_with("tvly-")
            || trimmed.starts_with("ghp_")
            || trimmed.starts_with("Bearer ")
            || (trimmed.len() >= 32
                && trimmed.chars().all(|c| c.is_ascii_hexdigit())
                && !trimmed.chars().all(|c| c.is_ascii_digit()));
        if is_secret {
            let ws = &word[trimmed.len()..];
            out.push_str("[REDACTED]");
            out.push_str(ws);
        } else {
            out.push_str(word);
        }
    }
    out
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AuditLogEntry {
    pub timestamp_ms: u64,
    pub source: String,
    pub action: String,
    pub target: String,
    pub success: bool,
    pub result: String,
    pub rollback: Option<String>,
}

fn audit_log_path() -> PathBuf {
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    let mut path = PathBuf::from(appdata);
    path.push("Jarvis");
    let _ = fs::create_dir_all(&path);
    path.push("action_audit.jsonl");
    path
}

pub fn append_audit_log(
    source: &str,
    action: &str,
    target: &str,
    success: bool,
    result: &str,
    rollback: Option<&str>,
    is_password_field: bool,
) {
    if !is_audit_log_enabled() {
        return;
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);

    let safe_target = if is_password_field {
        "[PASSWORD_FIELD_REDACTED]".to_string()
    } else {
        redact_secrets(target)
    };

    let entry = AuditLogEntry {
        timestamp_ms: ts,
        source: source.to_string(),
        action: action.to_string(),
        target: safe_target,
        success,
        result: redact_secrets(result),
        rollback: rollback.map(redact_secrets),
    };

    let lock = AUDIT_MUTEX.get_or_init(|| Mutex::new(()));
    if let Ok(_g) = lock.lock() {
        if let Ok(line) = serde_json::to_string(&entry) {
            if let Ok(mut file) = OpenOptions::new()
                .create(true)
                .append(true)
                .open(audit_log_path())
            {
                let _ = writeln!(file, "{}", line);
            }
        }
    }
}

pub fn read_audit_log(limit: usize) -> Vec<AuditLogEntry> {
    let lock = AUDIT_MUTEX.get_or_init(|| Mutex::new(()));
    let _g = lock.lock().ok();
    let Ok(content) = fs::read_to_string(audit_log_path()) else {
        return Vec::new();
    };
    let mut entries: Vec<AuditLogEntry> = content
        .lines()
        .filter_map(|line| serde_json::from_str::<AuditLogEntry>(line).ok())
        .collect();
    if entries.len() > limit {
        entries.drain(0..(entries.len() - limit));
    }
    entries.reverse();
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_standalone_abort_matching() {
        assert!(is_standalone_abort_text("abort"));
        assert!(is_standalone_abort_text("ABORT!"));
        assert!(is_standalone_abort_text("Jarvis, abort now"));
        assert!(!is_standalone_abort_text("aborted the mission"));
        assert!(!is_standalone_abort_text("aboriginal"));
    }

    #[test]
    fn test_delete_and_format_blocks() {
        assert!(check_blocked_command("delete_file", "C:\\temp\\a.txt").is_err());
        assert!(check_blocked_command("memory_clear", "").is_err());
        assert!(check_blocked_command("run_cmd", "del C:\\temp\\a.txt").is_err());
        assert!(check_blocked_command("run_cmd", "Remove-Item C:\\temp\\a.txt").is_err());
        assert!(check_blocked_command("run_cmd", "Format-Volume -DriveLetter D").is_err());
        assert!(check_blocked_command("run_cmd", "bcdedit /set").is_err());
        assert!(check_blocked_command("run_cmd", "diskpart").is_err());
        assert!(check_blocked_command("run_cmd", "rm -rf /tmp/test").is_err());
        assert!(check_blocked_command("run_cmd", "git status").is_ok());
        assert!(check_blocked_command("open_app", "notepad").is_ok());
    }

    #[test]
    fn test_script_scanner() {
        assert!(scan_script_for_deletion_or_format("import os\nos.remove('x.txt')").is_err());
        assert!(scan_script_for_deletion_or_format("fs.rmSync('x')").is_err());
        assert!(scan_script_for_deletion_or_format("print('hello world')").is_ok());
    }

    #[test]
    fn test_secret_redaction() {
        let s = "token sk-proj-1234567890abcdef and gsk_abcdef123456";
        let r = redact_secrets(s);
        assert!(!r.contains("sk-proj-"));
        assert!(!r.contains("gsk_"));
        assert!(r.contains("[REDACTED]"));
    }
}
