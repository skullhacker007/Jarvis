import asyncio
import tempfile
import time
import unittest
from pathlib import Path

from core.model_selector import ModelCandidate, _apply_failure_cooldown
from core.permissions import ApprovalManager
from core.swarm_engine import SwarmEngine
from memory.memory_manager import MemoryManager


class TestV2Phases(unittest.TestCase):
    def test_phase4_failure_cooldowns(self):
        c429 = ModelCandidate("m1", "GROQ", "openai", "http://x", "k")
        _apply_failure_cooldown(c429, RuntimeError("HTTP 429 rate limit"))
        self.assertTrue(c429.in_cooldown())
        self.assertFalse(c429.available)

        c503 = ModelCandidate("m2", "GROQ", "openai", "http://x", "k")
        _apply_failure_cooldown(c503, RuntimeError("HTTP 503 unavailable"))
        self.assertGreater(c503.cooldown_until - time.monotonic(), 1700.0)

        c404 = ModelCandidate("m3", "GROQ", "openai", "http://x", "k")
        _apply_failure_cooldown(c404, RuntimeError("HTTP 404 not found"))
        self.assertGreater(c404.cooldown_until - time.monotonic(), 21000.0)

    def test_phase7_memory_key_index(self):
        with tempfile.TemporaryDirectory() as td:
            mm = MemoryManager(db_path=Path(td) / "mem.db")
            res = mm.store("explicit", "My workstation gpu is RTX 4090", category="hardware", confirmed=True)
            self.assertTrue(res["ok"])
            recalled = mm.recall("workstation gpu")
            self.assertTrue(any("RTX 4090" in it["content"] for it in recalled["items"]))

    def test_phase8a_model_cannot_self_confirm(self):
        pm = ApprovalManager()
        with self.assertRaises(PermissionError):
            pm.create_approval("close_app", {"target": "notepad"}, issued_by_ui=False)
        rec = pm.create_approval("close_app", {"target": "notepad"}, issued_by_ui=True)
        self.assertTrue(rec.approval_id.startswith("apr_"))

    def test_phase9_routines_fire_on_schedule(self):
        import gc
        with tempfile.TemporaryDirectory() as td:
            eng = SwarmEngine(project_root=Path(td), db_path=Path(td) / "swarm.db")
            rtn = eng.schedule_routine("Check system health", interval_sec=0.05, one_shot=True)
            self.assertTrue(rtn["ok"])
            time.sleep(0.08)
            fired = asyncio.run(eng.run_due_routines())
            self.assertEqual(len(fired), 1)
            self.assertEqual(fired[0]["title"], "Check system health")
            del eng
            gc.collect()


if __name__ == "__main__":
    unittest.main()
