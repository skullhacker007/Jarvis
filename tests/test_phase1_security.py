"""Phase 1 security tests: approvals, limits, audit redaction, SSRF/DNS rebinding, emergency stop."""

import json
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import patch

from core.permissions import (
    ApprovalManager,
    RedactedAuditLogger,
    ResourceLimits,
    RiskLevel,
    classify_action,
    redact_audit_text,
)
from core.url_safety import resolve_and_pin_public_url, validate_public_http_url


class TestPhase1Security(unittest.TestCase):
    def setUp(self):
        self.tmpdir = tempfile.TemporaryDirectory()
        self.audit_path = Path(self.tmpdir.name) / "audit.jsonl"
        self.mgr = ApprovalManager(
            default_ttl_seconds=5.0,
            duplicate_window_seconds=2.0,
            limits=ResourceLimits(max_file_bytes=1024, max_command_length=64, max_active_processes=2),
            audit=RedactedAuditLogger(self.audit_path),
        )

    def tearDown(self):
        self.tmpdir.cleanup()

    def test_risk_classification(self):
        self.assertEqual(classify_action("delete_file", "notes.txt")[0], RiskLevel.HIGH)
        self.assertEqual(classify_action("run_cmd", "format c:")[0], RiskLevel.BLOCKED)
        self.assertEqual(classify_action("open_app", "notepad")[0], RiskLevel.MODERATE)
        self.assertEqual(classify_action("get_time", "")[0], RiskLevel.SAFE)

    def test_unapproved_high_risk_blocked(self):
        ok, msg = self.mgr.authorize_and_consume("delete_file", {"path": "a.txt"})
        self.assertFalse(ok)
        self.assertIn("UNAPPROVED", msg)

    def test_expired_approval_blocked(self):
        rec = self.mgr.create_approval("delete_file", {"path": "a.txt"}, ttl_seconds=0.02)
        time.sleep(0.05)
        ok, msg = self.mgr.authorize_and_consume("delete_file", {"path": "a.txt"}, approval_id=rec.approval_id)
        self.assertFalse(ok)
        self.assertIn("EXPIRED_APPROVAL", msg)

    def test_reused_approval_blocked(self):
        rec = self.mgr.create_approval("delete_file", {"path": "a.txt"})
        ok1, _ = self.mgr.authorize_and_consume("delete_file", {"path": "a.txt"}, approval_id=rec.approval_id)
        self.assertTrue(ok1)
        # Clear duplicate window by using a fresh manager state? No: even before duplicate check or after it,
        # let's test both: wait past duplicate window and verify REUSED_APPROVAL is returned.
        self.mgr.duplicate_window_seconds = 0.0
        ok2, msg2 = self.mgr.authorize_and_consume("delete_file", {"path": "a.txt"}, approval_id=rec.approval_id)
        self.assertFalse(ok2)
        self.assertIn("REUSED_APPROVAL", msg2)

    def test_parameter_mismatch_blocked(self):
        rec = self.mgr.create_approval("delete_file", {"path": "a.txt"})
        ok, msg = self.mgr.authorize_and_consume("delete_file", {"path": "b.txt"}, approval_id=rec.approval_id)
        self.assertFalse(ok)
        self.assertIn("APPROVAL_MISMATCH", msg)

    def test_duplicate_action_blocked(self):
        ok1, _ = self.mgr.authorize_and_consume("open_app", {"target": "notepad"})
        self.assertTrue(ok1)
        ok2, msg2 = self.mgr.authorize_and_consume("open_app", {"target": "notepad"})
        self.assertFalse(ok2)
        self.assertIn("DUPLICATE_ACTION", msg2)

    def test_emergency_stop_blocks_everything(self):
        rec = self.mgr.create_approval("delete_file", {"path": "a.txt"})
        self.mgr.trigger_emergency_stop("panic button")
        self.assertTrue(self.mgr.is_emergency_stopped())
        ok, msg = self.mgr.authorize_and_consume("delete_file", {"path": "a.txt"}, approval_id=rec.approval_id)
        self.assertFalse(ok)
        self.assertIn("EMERGENCY_STOP", msg)
        self.mgr.clear_emergency_stop()
        # Cleared emergency stop also invalidated prior approvals
        ok2, _ = self.mgr.authorize_and_consume("delete_file", {"path": "a.txt"}, approval_id=rec.approval_id)
        self.assertFalse(ok2)

    def test_resource_limits(self):
        ok_cmd, _ = self.mgr.authorize_and_consume("run_cmd", {"command": "x" * 100})
        self.assertFalse(ok_cmd)
        ok_proc, _ = self.mgr.authorize_and_consume("open_app", {"active_processes": 2})
        self.assertFalse(ok_proc)
        ok_path, _ = self.mgr.authorize_and_consume("create_file", {"path": r"C:\Windows\System32\evil.dll", "size_bytes": 10})
        self.assertFalse(ok_path)
        ok_size, _ = self.mgr.authorize_and_consume("create_file", {"path": "ok.txt", "size_bytes": 4096})
        self.assertFalse(ok_size)

    def test_audit_log_redacts_secrets(self):
        raw = "Bearer supersecret123 sk-abcdefghijklmnop password=hunter2"
        red = redact_audit_text(raw)
        self.assertNotIn("supersecret123", red)
        self.assertNotIn("sk-abcdefghijklmnop", red)
        self.assertNotIn("hunter2", red)

        self.mgr.authorize_and_consume("open_app", {"target": "app", "token": "my-secret-token"})
        lines = self.audit_path.read_text(encoding="utf-8").strip().splitlines()
        self.assertTrue(lines)
        entry = json.loads(lines[-1])
        self.assertEqual(entry["details"]["params"]["token"], "[REDACTED]")

    def test_ssrf_and_dns_rebinding_protection(self):
        self.assertFalse(validate_public_http_url("http://100.64.0.1/")[0])
        self.assertFalse(validate_public_http_url("http://[::ffff:127.0.0.1]/")[0])
        self.assertFalse(validate_public_http_url("https://user:pass@example.com/")[0])

        # Simulated DNS rebinding: first resolution returns public IP, second returns loopback
        seq = [
            [(2, 1, 6, "", ("93.184.216.34", 0))],
            [(2, 1, 6, "", ("127.0.0.1", 0))],
        ]
        with patch("core.url_safety.socket.getaddrinfo", side_effect=seq):
            ok1, _, ips1 = resolve_and_pin_public_url("https://rebind.example.com")
            self.assertTrue(ok1)
            self.assertEqual(ips1, ["93.184.216.34"])
            ok2, _, _ = resolve_and_pin_public_url("https://rebind.example.com")
            self.assertFalse(ok2)


if __name__ == "__main__":
    unittest.main()
