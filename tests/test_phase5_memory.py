"""Phase 5 Memory tests: backup/restore, deduplication, summaries, conflict handling, temporary-only expiry."""

import gc
import tempfile
import time
import unittest
from pathlib import Path

from memory.memory_manager import MemoryManager


class TestPhase5Memory(unittest.TestCase):
    def setUp(self):
        self.tmpdir = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        root = Path(self.tmpdir.name)
        self.mm = MemoryManager(
            db_path=root / "jarvis_memory.db",
            backup_dir=root / "backups",
            oci_sync_enabled=False,
        )

    def tearDown(self):
        self.mm = None
        gc.collect()
        self.tmpdir.cleanup()

    def test_backup_restore_and_deleted_stays_deleted(self):
        r1 = self.mm.store("explicit", "User prefers dark mode", category="explicit_fact", confirmed=True)
        r2 = self.mm.store("conversation", "Temporary session note alpha")
        self.assertTrue(r1["ok"] and r2["ok"])
        backup = self.mm.create_backup()
        self.assertIsNotNone(backup)

        # Delete r2, then restore from backup -> r2 must stay deleted via tombstones/scrub
        self.mm.forget(mem_id=r2["id"])
        restored = self.mm.restore_latest_valid_backup()
        self.assertTrue(restored.get("restored") or restored.get("ok"))
        ids = {m["id"] for m in self.mm.list_memories()}
        self.assertIn(r1["id"], ids)
        self.assertNotIn(r2["id"], ids)

    def test_deduplication_and_summaries(self):
        a = self.mm.store("project", "Project uses SQLite locally")
        b = self.mm.store("project", "Project uses SQLite locally")
        self.assertFalse(a["deduplicated"])
        self.assertTrue(b["deduplicated"])
        self.assertEqual(a["id"], b["id"])

        summary = self.mm.summarize_memories(store="project")
        self.assertEqual(summary["count"], 1)
        self.assertIn("SQLite", summary["summary"])

    def test_conflict_supersedes_old_memory(self):
        old = self.mm.store("project", "Default port is 5005")
        new = self.mm.supersede_memory(old["id"], "Default port is 5006")
        self.assertTrue(new["ok"])
        active = [m for m in self.mm.list_memories("project") if m["status"] == "active"]
        self.assertEqual(len(active), 1)
        self.assertIn("5006", active[0]["content"])

    def test_expire_temporary_only_never_facts_or_decisions(self):
        fact = self.mm.store("explicit", "Explicit user fact", category="explicit_fact", ttl_seconds=0.01)
        decision = self.mm.store("project", "Local-first architecture", category="project_decision", ttl_seconds=0.01)
        temp = self.mm.store("conversation", "Scratchpad reminder", category="temporary", ttl_seconds=0.01)

        expired_count = self.mm.expire_temporary_memories(now=time.time() + 10.0)
        self.assertEqual(expired_count, 1)

        ids = {m["id"] for m in self.mm.list_memories()}
        self.assertIn(fact["id"], ids)
        self.assertIn(decision["id"], ids)
        self.assertNotIn(temp["id"], ids)


if __name__ == "__main__":
    unittest.main()
