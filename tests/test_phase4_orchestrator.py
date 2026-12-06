"""Phase 4 Orchestrator tests: single execution path through SwarmEngine."""

import tempfile
import unittest
from pathlib import Path

from core.permissions import ApprovalManager, RedactedAuditLogger
from core.reliability import CheckpointStore, ReliableTaskRunner
from core.swarm_engine import SwarmEngine
from core.telemetry import TelemetryTracker


class TestPhase4Orchestrator(unittest.TestCase):
    def setUp(self):
        self.tmpdir = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        root = Path(self.tmpdir.name)
        self.engine = SwarmEngine(project_root=Path(__file__).resolve().parent.parent, db_path=root / "swarm.db")
        self.mgr = ApprovalManager(
            duplicate_window_seconds=0.0,
            audit=RedactedAuditLogger(root / "audit.jsonl"),
        )
        self.runner = ReliableTaskRunner(CheckpointStore(root / "ckpt.json"))
        self.telemetry = TelemetryTracker()

    def tearDown(self):
        self.tmpdir.cleanup()

    def test_execute_directive_unified_path_runs_and_logs(self):
        seen = []
        res = self.engine.execute_directive(
            "open notepad and then search weather",
            lambda step: seen.append((step.step_id, step.action)) or f"ran-{step.action}",
            task_id="orch-1",
            approval_manager=self.mgr,
            runner=self.runner,
            telemetry=self.telemetry,
        )
        self.assertTrue(res["ok"])
        self.assertEqual(seen, [(1, "open_app"), (2, "web_search")])
        with self.engine._connect() as conn:
            rows = conn.execute("SELECT event_type, message FROM activity_log WHERE actor = 'orchestrator'").fetchall()
        self.assertTrue(any("orch-1 -> completed" in r["message"] for r in rows))

    def test_execute_directive_blocks_unapproved_high_risk_step(self):
        res = self.engine.execute_directive(
            "close notepad",
            lambda _step: "should-not-run",
            task_id="orch-2",
            approval_manager=self.mgr,
            runner=self.runner,
            telemetry=self.telemetry,
        )
        self.assertFalse(res["ok"])
        self.assertEqual(res["error_category"], "permission")

        # Now provide an explicit single-use approval for step 1
        from core.task_planner import TaskPlanner
        plan = TaskPlanner.to_validated_plan("close notepad", task_id="orch-3")
        step1 = plan.steps[0]
        rec = self.mgr.create_approval(step1.action, {"target": step1.target, "description": step1.description})
        res2 = self.engine.execute_plan(
            plan,
            lambda _step: "closed",
            approval_manager=self.mgr,
            approvals={1: rec.approval_id},
            runner=self.runner,
            telemetry=self.telemetry,
        )
        self.assertTrue(res2["ok"])


if __name__ == "__main__":
    unittest.main()
