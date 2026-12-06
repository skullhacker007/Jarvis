"""Phase 1 Security: Risk levels, single-use expiring approvals, limits, audit log, and emergency stop."""

from __future__ import annotations

import hashlib
import json
import os
import re
import secrets
import threading
import time
from dataclasses import dataclass, field
from enum import Enum
from pathlib import Path
from typing import Any


class RiskLevel(str, Enum):
    SAFE = "safe"
    MODERATE = "moderate"
    HIGH = "high"
    BLOCKED = "blocked"


_DANGEROUS_SHELL_PATTERNS = (
    "format ",
    "rm -rf /",
    "del /s /q c:\\",
    "rd /s /q c:\\",
    "rmdir /s /q c:\\",
    "cipher /w",
    "bcdedit",
    "diskpart",
    "reg delete hklm",
    "-encodedcommand",
    " -enc ",
    "invoke-expression",
    "iex(",
)

_HIGH_RISK_ACTIONS = frozenset({
    "run_cmd", "cmd", "run_as_admin", "elevated_cmd", "self_heal_code",
    "desktop_run_powershell", "desktop_smart_command", "desktop_navigate_target",
    "close_app", "delete_file", "delete_folder",
    "start_service", "stop_service", "restart_service",
    "registry_write", "env_set", "env_get",
    "headless_scrape", "headless_download", "write_code",
    "memory_clear", "lock_pc", "sleep_pc", "sleep", "hibernate",
    "shutdown", "shutdown_pc", "restart", "restart_pc", "logoff",
    "airdrop_file", "dial_phone_call", "set_auto_startup",
    "browser_click", "browser_type",
})

_MODERATE_RISK_ACTIONS = frozenset({
    "open_app", "close_tab", "paste_clipboard", "open_file",
    "create_file", "modify_file", "move_file", "copy_file", "create_folder",
})

_SECRET_PATTERNS = (
    (re.compile(r"(Bearer\s+)[A-Za-z0-9\-._~+/]+=*", re.IGNORECASE), r"\1[REDACTED]"),
    (re.compile(r"\b(sk-[A-Za-z0-9]{10,}|gsk_[A-Za-z0-9]{10,}|tvly-[A-Za-z0-9\-_]{10,}|AIza[0-9A-Za-z\-_]{15,})\b"), "[REDACTED_KEY]"),
    (re.compile(r"((?:password|passwd|secret|token|api_key|apikey)\s*[=:]\s*)([^\s,;\"']+)", re.IGNORECASE), r"\1[REDACTED]"),
)


def redact_audit_text(text: str) -> str:
    """Redact tokens, API keys, passwords, and sensitive values from audit strings."""
    if not text:
        return ""
    out = str(text)
    for pattern, repl in _SECRET_PATTERNS:
        out = pattern.sub(repl, out)
    return out


def redact_audit_obj(obj: Any) -> Any:
    """Recursively redact sensitive keys and secret patterns in audit payloads."""
    sensitive_keys = {"token", "password", "passwd", "secret", "api_key", "apikey", "authorization", "transcript"}
    if isinstance(obj, dict):
        cleaned = {}
        for k, v in obj.items():
            if str(k).lower() in sensitive_keys:
                cleaned[k] = "[REDACTED]"
            else:
                cleaned[k] = redact_audit_obj(v)
        return cleaned
    if isinstance(obj, list):
        return [redact_audit_obj(item) for item in obj]
    if isinstance(obj, str):
        return redact_audit_text(obj)
    return obj


def normalize_action(action: str) -> str:
    act = (action or "").strip().lower()
    aliases = {
        "open": "open_app", "launch": "open_app", "launch_app": "open_app", "start": "open_app",
        "close": "close_app", "kill": "close_app", "kill_app": "close_app",
        "kill_process": "close_app", "terminate": "close_app",
        "run": "run_cmd", "shell": "run_cmd", "powershell": "run_cmd", "exec": "run_cmd",
        "mkdir": "create_folder", "rmdir": "delete_folder",
        "write_file": "create_file", "create": "create_file",
        "append_file": "modify_file", "modify": "modify_file", "edit": "modify_file",
        "delete": "delete_file", "remove": "delete_file",
    }
    return aliases.get(act, act)


def classify_action(action: str, target: str = "") -> tuple[RiskLevel, str]:
    norm = normalize_action(action)
    t_lower = " ".join((target or "").lower().split())
    if norm in {"run_cmd", "cmd", "run_as_admin", "elevated_cmd", "desktop_run_powershell", "desktop_smart_command", "self_heal_code"}:
        if any(p in t_lower for p in _DANGEROUS_SHELL_PATTERNS):
            return RiskLevel.BLOCKED, "Destructive system command blocked by JARVIS Safety Policy."
    if norm in _HIGH_RISK_ACTIONS:
        return RiskLevel.HIGH, f"High-risk action '{norm}' requires explicit human approval."
    if norm in _MODERATE_RISK_ACTIONS:
        return RiskLevel.MODERATE, f"Moderate-risk action '{norm}'."
    return RiskLevel.SAFE, "Read-only or low-risk control."


def _binding_hash(action: str, params: dict[str, Any] | None) -> str:
    payload = {
        "action": normalize_action(action),
        "params": params or {},
    }
    canonical = json.dumps(payload, sort_keys=True, separators=(",", ":"), default=str)
    return hashlib.sha256(canonical.encode("utf-8")).hexdigest()


@dataclass
class ResourceLimits:
    max_file_bytes: int = 10 * 1024 * 1024  # 10 MB
    max_command_length: int = 2048
    max_active_processes: int = 8
    blocked_path_prefixes: tuple[str, ...] = (
        "c:\\windows",
        "c:\\program files",
        "c:\\program files (x86)",
        "/etc",
        "/usr",
        "/bin",
        "/sbin",
    )

    def validate_command(self, command: str) -> tuple[bool, str]:
        if not command or not command.strip():
            return False, "Empty command"
        if len(command) > self.max_command_length:
            return False, f"Command exceeds max length ({self.max_command_length} chars)"
        return True, ""

    def validate_file_operation(self, path_str: str, size_bytes: int = 0, write: bool = False) -> tuple[bool, str]:
        if not path_str or not path_str.strip():
            return False, "Empty file path"
        if size_bytes > self.max_file_bytes:
            return False, f"File size {size_bytes} exceeds limit ({self.max_file_bytes} bytes)"
        if write:
            norm_path = os.path.abspath(path_str).lower()
            for prefix in self.blocked_path_prefixes:
                if norm_path.startswith(prefix):
                    return False, f"Write to protected system path '{prefix}' is blocked"
        return True, ""

    def validate_process_count(self, active_count: int) -> tuple[bool, str]:
        if active_count >= self.max_active_processes:
            return False, f"Process limit reached ({active_count}/{self.max_active_processes})"
        return True, ""


@dataclass
class ApprovalRecord:
    approval_id: str
    action: str
    binding_hash: str
    expires_at: float
    used: bool = False


class RedactedAuditLogger:
    def __init__(self, log_path: Path | None = None):
        if log_path is None:
            log_path = Path(__file__).resolve().parent.parent / "data" / "logs" / "security_audit.jsonl"
        self.log_path = Path(log_path)
        self._lock = threading.Lock()

    def log(self, event: str, action: str, outcome: str, details: dict[str, Any] | None = None) -> None:
        entry = {
            "ts": time.time(),
            "event": event,
            "action": normalize_action(action),
            "outcome": outcome,
            "details": redact_audit_obj(details or {}),
        }
        line = json.dumps(entry, separators=(",", ":"), default=str)
        with self._lock:
            self.log_path.parent.mkdir(parents=True, exist_ok=True)
            with open(self.log_path, "a", encoding="utf-8") as fh:
                fh.write(line + "\n")


@dataclass
class ApprovalManager:
    default_ttl_seconds: float = 60.0
    duplicate_window_seconds: float = 5.0
    limits: ResourceLimits = field(default_factory=ResourceLimits)
    audit: RedactedAuditLogger = field(default_factory=RedactedAuditLogger)
    _lock: threading.Lock = field(default_factory=threading.Lock, init=False)
    _approvals: dict[str, ApprovalRecord] = field(default_factory=dict, init=False)
    _recent_executions: dict[str, float] = field(default_factory=dict, init=False)
    _emergency_stopped: bool = field(default=False, init=False)
    _emergency_reason: str = field(default="", init=False)

    def trigger_emergency_stop(self, reason: str = "Manual emergency stop") -> None:
        with self._lock:
            self._emergency_stopped = True
            self._emergency_reason = reason
            self._approvals.clear()
        self.audit.log("emergency_stop", "system", "triggered", {"reason": reason})

    def clear_emergency_stop(self) -> None:
        with self._lock:
            self._emergency_stopped = False
            self._emergency_reason = ""
        self.audit.log("emergency_stop", "system", "cleared", {})

    def is_emergency_stopped(self) -> bool:
        with self._lock:
            return self._emergency_stopped

    def create_approval(
        self,
        action: str,
        params: dict[str, Any] | None = None,
        ttl_seconds: float | None = None,
        *,
        issued_by_ui: bool = True,
    ) -> ApprovalRecord:
        if not issued_by_ui:
            raise PermissionError("Model cannot self-issue UI confirmation tokens.")
        norm = normalize_action(action)
        risk, reason = classify_action(norm, str((params or {}).get("target", "")))
        if risk == RiskLevel.BLOCKED:
            self.audit.log("approval_create", norm, "blocked", {"reason": reason})
            raise PermissionError(reason)
        ttl = self.default_ttl_seconds if ttl_seconds is None else max(0.01, float(ttl_seconds))
        rec = ApprovalRecord(
            approval_id=f"apr_{secrets.token_urlsafe(16)}",
            action=norm,
            binding_hash=_binding_hash(norm, params),
            expires_at=time.monotonic() + ttl,
        )
        with self._lock:
            self._approvals[rec.approval_id] = rec
        self.audit.log("approval_create", norm, "issued", {"approval_id": rec.approval_id, "ttl_s": ttl})
        return rec

    def authorize_and_consume(
        self,
        action: str,
        params: dict[str, Any] | None = None,
        approval_id: str | None = None,
    ) -> tuple[bool, str]:
        norm = normalize_action(action)
        params = params or {}
        target = str(params.get("target", ""))

        with self._lock:
            if self._emergency_stopped:
                reason = f"EMERGENCY_STOP: {self._emergency_reason}"
                self.audit.log("authorize", norm, "blocked_emergency_stop", {"reason": self._emergency_reason})
                return False, reason

        risk, reason = classify_action(norm, target)
        if risk == RiskLevel.BLOCKED:
            self.audit.log("authorize", norm, "blocked", {"reason": reason})
            return False, f"BLOCKED: {reason}"

        # Resource limit checks
        if "command" in params:
            ok, msg = self.limits.validate_command(str(params["command"]))
            if not ok:
                self.audit.log("authorize", norm, "blocked_limit", {"reason": msg})
                return False, msg
        if "path" in params:
            ok, msg = self.limits.validate_file_operation(
                str(params["path"]),
                int(params.get("size_bytes", 0)),
                write=norm in {"create_file", "modify_file", "delete_file", "delete_folder", "move_file", "copy_file"},
            )
            if not ok:
                self.audit.log("authorize", norm, "blocked_limit", {"reason": msg})
                return False, msg
        if "active_processes" in params:
            ok, msg = self.limits.validate_process_count(int(params["active_processes"]))
            if not ok:
                self.audit.log("authorize", norm, "blocked_limit", {"reason": msg})
                return False, msg

        b_hash = _binding_hash(norm, params)
        now = time.monotonic()

        with self._lock:
            # Duplicate-action protection for non-safe actions
            if risk != RiskLevel.SAFE and self.duplicate_window_seconds > 0:
                last_ts = self._recent_executions.get(b_hash)
                if last_ts is not None and (now - last_ts) < self.duplicate_window_seconds:
                    self.audit.log("authorize", norm, "blocked_duplicate", {"window_s": self.duplicate_window_seconds})
                    return False, "DUPLICATE_ACTION: Identical action was just executed."

            if risk == RiskLevel.HIGH:
                if not approval_id:
                    self.audit.log("authorize", norm, "blocked_unapproved", {})
                    return False, "UNAPPROVED: High-risk action requires a valid approval_id."
                rec = self._approvals.get(approval_id)
                if rec is None:
                    self.audit.log("authorize", norm, "blocked_unknown_approval", {"approval_id": approval_id})
                    return False, "INVALID_APPROVAL: Unknown approval_id."
                if rec.used:
                    self.audit.log("authorize", norm, "blocked_reused_approval", {"approval_id": approval_id})
                    return False, "REUSED_APPROVAL: approval_id has already been consumed."
                if now > rec.expires_at:
                    self.audit.log("authorize", norm, "blocked_expired_approval", {"approval_id": approval_id})
                    return False, "EXPIRED_APPROVAL: approval_id has expired."
                if rec.binding_hash != b_hash:
                    self.audit.log("authorize", norm, "blocked_mismatch_approval", {"approval_id": approval_id})
                    return False, "APPROVAL_MISMATCH: approval_id does not match command or parameters."
                rec.used = True

            if risk != RiskLevel.SAFE:
                self._recent_executions[b_hash] = now

        self.audit.log("authorize", norm, "allowed", {"risk": risk.value, "params": params})
        return True, "ALLOWED"


_DEFAULT_MANAGER: ApprovalManager | None = None


def get_approval_manager() -> ApprovalManager:
    global _DEFAULT_MANAGER
    if _DEFAULT_MANAGER is None:
        _DEFAULT_MANAGER = ApprovalManager()
    return _DEFAULT_MANAGER
