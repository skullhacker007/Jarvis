"""Phase 2 reliability tests: Pydantic validation, error classification, retries, timeouts, checkpoints, telemetry."""

import tempfile
import time
import unittest
from pathlib import Path
from pydantic import ValidationError

from core.reliability import (
    CheckpointStore,
    ErrorCategory,
    ReliableTaskRunner,
    TaskPlanModel,
    TaskStepModel,
    classify_error,
)
from core.task_planner import TaskPlanner
from core.telemetry import TelemetryTracker


class TestPhase2Reliability(unittest.TestCase):
    def setUp(self):
        self.tmpdir = tempfile.TemporaryDirectory()
        self.ckpt = CheckpointStore(Path(self.tmpdir.name) / "checkpoints.json")
        self.runner = ReliableTaskRunner(checkpoints=self.ckpt)
        self.telemetry = TelemetryTracker()

    def tearDown(self):
        self.tmpdir.cleanup()

    def test_pydantic_validation_rejects_invalid_step(self):
        with self.assertRaises(ValidationError):
            TaskStepModel(step_id=0, action="open_app")
        with self.assertRaises(ValidationError):
            TaskStepModel(step_id=1, action="   ")
        with self.assertRaises(ValidationError):
            TaskStepModel(step_id=1, action="open_app", timeout_seconds=999.0)

    def test_error_classification(self):
        self.assertEqual(classify_error(TimeoutError("timed out")), ErrorCategory.TIMEOUT)
        self.assertEqual(classify_error(PermissionError("denied")), ErrorCategory.PERMISSION)
        self.assertEqual(classify_error(RuntimeError("429 rate limit")), ErrorCategory.TRANSIENT)
        self.assertEqual(classify_error(RuntimeError("fatal disk error")), ErrorCategory.PERMANENT)

    def test_transient_retries_then_succeeds(self):
        attempts = {"n": 0}
        plan = TaskPlanModel(
            task_id="t-retry",
            steps=[TaskStepModel(step_id=1, action="web_search", target="news", max_retries=2, timeout_seconds=2.0)],
        )

        def exec_fn(_step):
            attempts["n"] += 1
            if attempts["n"] < 3:
                raise RuntimeError("503 temporarily unavailable")
            return "ok-result"

        res = self.runner.execute_plan(plan, exec_fn, telemetry=self.telemetry)
        self.assertTrue(res["ok"])
        self.assertEqual(attempts["n"], 3)
        self.assertGreater(self.telemetry.get_summary()["latencies"]["step:web_search"]["count"], 0)

    def test_permission_error_does_not_retry(self):
        attempts = {"n": 0}
        plan = TaskPlanModel(
            task_id="t-perm",
            steps=[TaskStepModel(step_id=1, action="delete_file", target="x", max_retries=3)],
        )

        def exec_fn(_step):
            attempts["n"] += 1
            raise PermissionError("UNAPPROVED")

        res = self.runner.execute_plan(plan, exec_fn, telemetry=self.telemetry)
        self.assertFalse(res["ok"])
        self.assertEqual(res["error_category"], "permission")
        self.assertEqual(attempts["n"], 1)
        self.assertEqual(self.telemetry.get_summary()["total_errors"], 1)

    def test_timeout_stops_hung_step(self):
        plan = TaskPlanModel(
            task_id="t-timeout",
            steps=[TaskStepModel(step_id=1, action="slow_op", timeout_seconds=0.05, max_retries=0)],
        )

        def exec_fn(_step):
            time.sleep(0.3)
            return "late"

        res = self.runner.execute_plan(plan, exec_fn, telemetry=self.telemetry)
        self.assertFalse(res["ok"])
        self.assertEqual(res["error_category"], "timeout")

    def test_checkpoint_idempotency_and_rollback(self):
        plan = TaskPlanner.to_validated_plan("open notepad and then search weather", task_id="t-ckpt")
        executed = []
        rolled_back = []

        def exec_fail_second(step):
            executed.append(step.step_id)
            if step.step_id == 2:
                raise RuntimeError("permanent failure")
            return f"done-{step.step_id}"

        res1 = self.runner.execute_plan(
            plan,
            exec_fail_second,
            rollback=lambda steps: rolled_back.extend([s.step_id for s in steps]),
        )
        self.assertFalse(res1["ok"])
        self.assertEqual(executed, [1, 2])
        self.assertEqual(rolled_back, [1])

        # Resume: step 1 should be skipped via idempotency checkpoint
        executed.clear()
        res2 = self.runner.execute_plan(plan, lambda s: executed.append(s.step_id) or "ok")
        self.assertTrue(res2["ok"])
        self.assertEqual(executed, [2])

    def test_step_verification_failure_stops_safely(self):
        plan = TaskPlanModel(
            task_id="t-verify",
            steps=[TaskStepModel(step_id=1, action="create_file", target="a.txt", max_retries=0)],
        )
        res = self.runner.execute_plan(
            plan,
            lambda _s: "written",
            verifier=lambda _s, _out: False,
            telemetry=self.telemetry,
        )
        self.assertFalse(res["ok"])
        self.assertIn("verification failed", res["error"].lower())


if __name__ == "__main__":
    unittest.main()
