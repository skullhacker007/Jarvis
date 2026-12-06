"""Phase 2 Reliability: Pydantic validation, timeouts, error classification, retries, idempotency, checkpoints."""

from __future__ import annotations

import json
import threading
import time
from concurrent.futures import ThreadPoolExecutor, TimeoutError as FuturesTimeoutError
from enum import Enum
from pathlib import Path
from typing import Any, Callable, Optional

from pydantic import BaseModel, Field, field_validator


class ErrorCategory(str, Enum):
    TRANSIENT = "transient"
    TIMEOUT = "timeout"
    VALIDATION = "validation"
    PERMISSION = "permission"
    PERMANENT = "permanent"


def classify_error(exc: BaseException) -> ErrorCategory:
    if isinstance(exc, (TimeoutError, FuturesTimeoutError)):
        return ErrorCategory.TIMEOUT
    if isinstance(exc, (PermissionError,)):
        return ErrorCategory.PERMISSION
    if isinstance(exc, (ValueError, TypeError)):
        return ErrorCategory.VALIDATION
    msg = str(exc).lower()
    if any(k in msg for k in ("timeout", "timed out")):
        return ErrorCategory.TIMEOUT
    if any(k in msg for k in ("unapproved", "denied", "blocked", "unauthorized", "permission", "emergency_stop")):
        return ErrorCategory.PERMISSION
    if any(k in msg for k in ("temporarily", "rate limit", "429", "503", "connection reset", "try again")):
        return ErrorCategory.TRANSIENT
    return ErrorCategory.PERMANENT


def is_retryable(category: ErrorCategory) -> bool:
    return category in (ErrorCategory.TRANSIENT, ErrorCategory.TIMEOUT)


class TaskStepModel(BaseModel):
    step_id: int = Field(ge=1)
    action: str = Field(min_length=1, max_length=128)
    target: str = Field(default="", max_length=4096)
    description: str = Field(default="", max_length=1024)
    timeout_seconds: float = Field(default=15.0, ge=0.05, le=300.0)
    max_retries: int = Field(default=2, ge=0, le=5)
    idempotency_key: Optional[str] = Field(default=None, max_length=128)

    @field_validator("action")
    @classmethod
    def _clean_action(cls, v: str) -> str:
        cleaned = v.strip()
        if not cleaned:
            raise ValueError("action must not be blank")
        return cleaned


class TaskPlanModel(BaseModel):
    task_id: str = Field(min_length=1, max_length=128)
    steps: list[TaskStepModel] = Field(default_factory=list)


class CheckpointStore:
    def __init__(self, path: Path | None = None):
        if path is None:
            path = Path(__file__).resolve().parent.parent / "data" / "cache" / "task_checkpoints.json"
        self.path = Path(path)
        self._lock = threading.Lock()

    def _read_all(self) -> dict[str, Any]:
        if not self.path.exists():
            return {}
        try:
            return json.loads(self.path.read_text(encoding="utf-8"))
        except Exception:
            return {}

    def load_task(self, task_id: str) -> dict[str, Any]:
        with self._lock:
            return self._read_all().get(task_id, {"completed_keys": [], "steps": {}, "status": "PENDING"})

    def save_step(self, task_id: str, idempotency_key: str, status: str, output: Any = None, error: str = "") -> None:
        with self._lock:
            data = self._read_all()
            task_state = data.setdefault(task_id, {"completed_keys": [], "steps": {}, "status": "RUNNING"})
            task_state["steps"][idempotency_key] = {
                "status": status,
                "output": output,
                "error": error,
                "ts": time.time(),
            }
            if status == "COMPLETED" and idempotency_key not in task_state["completed_keys"]:
                task_state["completed_keys"].append(idempotency_key)
            self.path.parent.mkdir(parents=True, exist_ok=True)
            self.path.write_text(json.dumps(data, indent=2, default=str), encoding="utf-8")

    def mark_task_status(self, task_id: str, status: str) -> None:
        with self._lock:
            data = self._read_all()
            task_state = data.setdefault(task_id, {"completed_keys": [], "steps": {}, "status": status})
            task_state["status"] = status
            self.path.parent.mkdir(parents=True, exist_ok=True)
            self.path.write_text(json.dumps(data, indent=2, default=str), encoding="utf-8")


def run_with_timeout_and_retry(
    fn: Callable[[], Any],
    timeout_seconds: float,
    max_retries: int,
    backoff_base: float = 0.02,
) -> tuple[bool, Any, Optional[ErrorCategory], int]:
    """Execute fn with per-attempt timeout and bounded retries for retryable errors."""
    attempts = 0
    last_err: Optional[BaseException] = None
    last_cat: Optional[ErrorCategory] = None

    while attempts <= max_retries:
        attempts += 1
        with ThreadPoolExecutor(max_workers=1) as pool:
            fut = pool.submit(fn)
            try:
                res = fut.result(timeout=timeout_seconds)
                return True, res, None, attempts
            except BaseException as exc:
                last_err = exc
                last_cat = classify_error(exc)
                if not is_retryable(last_cat) or attempts > max_retries:
                    return False, str(last_err), last_cat, attempts
                time.sleep(backoff_base * attempts)

    return False, str(last_err or "Unknown error"), last_cat or ErrorCategory.PERMANENT, attempts


class ReliableTaskRunner:
    """Executes a validated TaskPlanModel with checkpoints, idempotency, verification, and rollback."""

    def __init__(self, checkpoints: CheckpointStore | None = None):
        self.checkpoints = checkpoints or CheckpointStore()

    def execute_plan(
        self,
        plan: TaskPlanModel,
        executor: Callable[[TaskStepModel], Any],
        verifier: Optional[Callable[[TaskStepModel, Any], bool]] = None,
        rollback: Optional[Callable[[list[TaskStepModel]], None]] = None,
        telemetry: Any = None,
    ) -> dict[str, Any]:
        state = self.checkpoints.load_task(plan.task_id)
        completed_keys = set(state.get("completed_keys", []))
        executed_steps: list[TaskStepModel] = []
        results: list[dict[str, Any]] = []

        self.checkpoints.mark_task_status(plan.task_id, "RUNNING")

        for step in plan.steps:
            idem_key = step.idempotency_key or f"{plan.task_id}:step:{step.step_id}:{step.action}"
            if idem_key in completed_keys:
                results.append({"step_id": step.step_id, "status": "SKIPPED_IDEMPOTENT", "idempotency_key": idem_key})
                continue

            t0 = time.perf_counter()
            ok, payload, err_cat, attempts = run_with_timeout_and_retry(
                lambda s=step: executor(s),
                timeout_seconds=step.timeout_seconds,
                max_retries=step.max_retries,
            )
            elapsed_ms = round((time.perf_counter() - t0) * 1000, 1)
            if telemetry is not None and hasattr(telemetry, "record_latency"):
                telemetry.record_latency(f"step:{step.action}", elapsed_ms)

            if ok and verifier is not None:
                try:
                    if not verifier(step, payload):
                        ok = False
                        payload = "Step verification failed"
                        err_cat = ErrorCategory.PERMANENT
                except Exception as exc:
                    ok = False
                    payload = f"Step verification error: {exc}"
                    err_cat = classify_error(exc)

            if not ok:
                err_name = err_cat.value if err_cat else "permanent"
                if telemetry is not None and hasattr(telemetry, "record_error"):
                    telemetry.record_error(f"step:{step.action}", err_name, str(payload))
                self.checkpoints.save_step(plan.task_id, idem_key, "FAILED", error=str(payload))
                self.checkpoints.mark_task_status(plan.task_id, "FAILED")
                if rollback is not None and executed_steps:
                    rollback(executed_steps)
                return {
                    "ok": False,
                    "status": "FAILED",
                    "failed_step": step.step_id,
                    "error_category": err_name,
                    "error": str(payload),
                    "attempts": attempts,
                    "results": results,
                }

            self.checkpoints.save_step(plan.task_id, idem_key, "COMPLETED", output=payload)
            executed_steps.append(step)
            results.append({
                "step_id": step.step_id,
                "status": "COMPLETED",
                "attempts": attempts,
                "latency_ms": elapsed_ms,
                "output": payload,
            })

        self.checkpoints.mark_task_status(plan.task_id, "COMPLETED")
        return {"ok": True, "status": "COMPLETED", "results": results}
