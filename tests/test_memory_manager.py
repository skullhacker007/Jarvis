import json
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path

PROJECT_ROOT = Path(__file__).resolve().parent.parent
if str(PROJECT_ROOT) not in sys.path:
    sys.path.insert(0, str(PROJECT_ROOT))

from memory.memory_manager import MemoryManager, scrub_secrets


class TestFinalMemoryArchitecture(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.db_path = self.root / "jarvis_memory.db"
        self.backup_dir = self.root / "backups"
        self.mgr = MemoryManager(db_path=self.db_path, backup_dir=self.backup_dir)

    def tearDown(self):
        import gc
        self.mgr = None
        gc.collect()
        self.tmp.cleanup()

    def test_five_stores_and_explicit_only_categories(self):
        r1 = self.mgr.store("explicit", "User prefers dark mode and concise replies", category="preferences")
        r2 = self.mgr.store("conversation", "Discussed voice latency optimization", category="should_ignore")
        r3 = self.mgr.store("project", "JARVIS uses SQLite FTS5 as single source of truth", category="should_ignore")
        r4 = self.mgr.store("action", "Opened Notepad for user", category="should_ignore", confirmed=True)
        r5 = self.mgr.store("session", "Current topic is memory architecture", category="should_ignore")

        self.assertTrue(r1["ok"] and r1["category"] == "preferences")
        self.assertTrue(r2["ok"] and r2["category"] is None)
        self.assertTrue(r3["ok"] and r3["category"] is None)
        self.assertTrue(r4["ok"] and r4["category"] is None)
        self.assertTrue(r5["ok"])

        health = self.mgr.health()
        self.assertEqual(health["store_counts"]["explicit"], 1)
        self.assertEqual(health["store_counts"]["conversation"], 1)
        self.assertEqual(health["store_counts"]["project"], 1)
        self.assertEqual(health["store_counts"]["action"], 1)
        self.assertEqual(health["store_counts"]["session"], 1)
        self.assertFalse(health["oci_sync_enabled"])
        self.assertFalse(health["mem0_hot_path"])

    def test_secret_scrubbing_all_stores(self):
        res_pw = self.mgr.store("explicit", "My password is SuperSecret99! and my favorite color is cyan")
        self.assertTrue(res_pw["ok"])
        self.assertTrue(res_pw["scrubbed_secret"])
        items = self.mgr.list_memories(store="explicit")
        self.assertNotIn("SuperSecret99!", items[0]["content"])
        self.assertIn("[REDACTED_SECRET]", items[0]["content"])

        res_key = self.mgr.store("conversation", "sk-1234567890abcdef1234567890abcdef")
        self.assertFalse(res_key["ok"])  # Pure secret refused

        scrubbed_id, had = scrub_secrets("SSN 123-45-6789")
        self.assertTrue(had)
        self.assertNotIn("123-45-6789", scrubbed_id)

    def test_action_memory_and_destructive_guard(self):
        unconfirmed = self.mgr.store("action", "Launched Calculator", confirmed=False)
        self.assertFalse(unconfirmed["ok"])

        confirmed_del = self.mgr.store("action", "delete old temp files", confirmed=True)
        self.assertTrue(confirmed_del["ok"])
        self.assertEqual(confirmed_del["risk_level"], "destructive")
        self.assertFalse(self.mgr.can_auto_execute("delete old temp files", confirmed_del["risk_level"]))
        self.assertTrue(self.mgr.can_auto_execute("open notepad", "safe"))

    def test_recall_token_budget_150_to_250(self):
        for i in range(15):
            self.mgr.store(
                "explicit",
                f"Fact number {i}: JARVIS architecture uses local SQLite FTS5 hybrid recall and Kokoro voice synthesis.",
            )
        res = self.mgr.recall("JARVIS architecture local SQLite Kokoro", token_budget=200)
        self.assertTrue(res["ok"])
        self.assertLessEqual(res["tokens_used"], 200)
        self.assertGreater(res["count"], 0)

    def test_zero_content_tombstone_and_backup_restore_no_zombies(self):
        # 1. Store two memories and take a rolling backup
        keep_res = self.mgr.store("explicit", "User lives in Hyderabad", category="profile")
        del_res = self.mgr.store("explicit", "User temporary note alpha bravo charlie", category="notes")
        backup_path = self.mgr.create_backup()
        self.assertIsNotNone(backup_path)

        # 2. Forget the second memory -> zero-content tombstone
        f_res = self.mgr.forget(mem_id=del_res["id"])
        self.assertEqual(f_res["deleted_count"], 1)

        # Verify tombstone table & log contain NO content
        conn = sqlite3.connect(str(self.db_path))
        cols = [r[1] for r in conn.execute("PRAGMA table_info(tombstones)").fetchall()]
        self.assertEqual(cols, ["id", "deleted_at", "version", "source_id", "content_hash"])
        conn.close()

        log_lines = self.mgr.tombstone_log_path.read_text(encoding="utf-8").strip().splitlines()
        last_log = json.loads(log_lines[-1])
        self.assertEqual(set(last_log.keys()), {"id", "deleted_at", "version", "source_id", "content_hash"})

        # 3. Corrupt primary DB and trigger startup recovery (restores older backup that still had del_res!)
        self.db_path.write_bytes(b"corrupted sqlite header bytes")
        mgr2 = MemoryManager(db_path=self.db_path, backup_dir=self.backup_dir)

        # 4. Verify keep_res survived, and del_res did NOT resurrect (no zombie!)
        recalled_keep = mgr2.recall("Hyderabad", token_budget=180)
        self.assertTrue(any("Hyderabad" in it["content"] for it in recalled_keep["items"]))

        recalled_del = mgr2.recall("alpha bravo charlie", token_budget=180)
        self.assertFalse(any("alpha bravo charlie" in it["content"] for it in recalled_del["items"]))
        del mgr2


if __name__ == "__main__":
    unittest.main(verbosity=2)
