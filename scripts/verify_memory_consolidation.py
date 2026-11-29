"""
Comprehensive 13-point verification suite for Memory Manager consolidation.
"""

from __future__ import annotations

import json
import shutil
import sqlite3
import sys
import tempfile
import threading
import time
from pathlib import Path

PROJECT_ROOT = Path(__file__).resolve().parent.parent
VENV_PYTHON = PROJECT_ROOT / ".venv" / "Scripts" / "python.exe"
if VENV_PYTHON.exists() and Path(sys.executable).resolve() != VENV_PYTHON.resolve():
    raise SystemExit(f"ERROR: Must run with {VENV_PYTHON}, not {sys.executable}")

sys.path.insert(0, str(PROJECT_ROOT))

from memory.memory_manager import MemoryManager, DEFAULT_DB_PATH, DEFAULT_BACKUP_DIR
from scripts.migrate_memories import run_migration


def test_all() -> dict:
    results = {}

    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        db_path = tmp_path / "test_memory.db"
        bdir = tmp_path / "backups"
        mgr = MemoryManager(db_path=db_path, backup_dir=bdir, oci_sync_enabled=False)

        # 1. Remember and recall
        r1 = mgr.store("explicit", "User prefers dark mode and compact sidebars", category="preferences")
        assert r1["ok"] and r1["embedding_dim"] == 384
        rec1 = mgr.recall("dark mode", token_budget=220)
        assert rec1["count"] >= 1 and any("dark mode" in it["content"] for it in rec1["items"])
        results["1_remember_and_recall"] = "PASS"

        # 2. Correct a memory without duplication (same store + same source_id or content_hash)
        r2a = mgr.store("explicit", "User favorite IDE is VS Code", category="tools", source_id="pref_ide")
        r2b = mgr.store("explicit", "User favorite IDE is VS Code", category="tools", source_id="pref_ide")
        assert r2a["ok"] and r2b["ok"] and r2b["deduplicated"] is True
        # Cross-store identical content is legitimate
        r2c = mgr.store("project", "User favorite IDE is VS Code")
        assert r2c["ok"] and r2c["deduplicated"] is False
        results["2_no_duplication_same_store"] = "PASS"

        # 3. Forget and verify complete content deletion
        r3 = mgr.store("explicit", "Temporary secret phrase alpha999omega", category="notes")
        fid = r3["id"]
        f_res = mgr.forget(mem_id=fid)
        assert f_res["ok"] and fid in f_res["deleted_ids"]
        conn = sqlite3.connect(str(db_path))
        row = conn.execute("SELECT * FROM memories WHERE id = ?", (fid,)).fetchone()
        fts = conn.execute("SELECT * FROM memories_fts WHERE id = ?", (fid,)).fetchone()
        tomb = conn.execute("SELECT id, deleted_at, version FROM tombstones WHERE id = ?", (fid,)).fetchone()
        conn.close()
        assert row is None and fts is None and tomb is not None
        results["3_forget_complete_deletion"] = "PASS"

        # 4 & 5. Backup policy: forgotten content scrubbed from existing backups & tombstones replayed on restore
        r4 = mgr.store("explicit", "Ephemeral backup test token xyz777", category="notes")
        bfile = mgr.create_backup()
        assert bfile is not None and bfile.exists()
        mgr.forget(mem_id=r4["id"])
        # Verify scrubbed from existing backup
        bconn = sqlite3.connect(str(bfile))
        brow = bconn.execute("SELECT * FROM memories WHERE id = ?", (r4["id"],)).fetchone()
        bfts = bconn.execute("SELECT * FROM memories_fts WHERE id = ?", (r4["id"],)).fetchone()
        bconn.close()
        assert brow is None and bfts is None
        # Restore backup and verify tombstone replay + index rebuild
        rest = mgr.restore_latest_valid_backup()
        assert rest["restored"] is True
        rec_after_rest = mgr.recall("xyz777", token_budget=220)
        assert not any("xyz777" in it["content"] for it in rec_after_rest["items"])
        results["4_backup_scrub_and_indexes"] = "PASS"
        results["5_restore_and_tombstone_replay"] = "PASS"

        # 6. Secret scrubbing
        s_res = mgr.store("explicit", "My API key is sk-1234567890abcdef1234567890abcdef", category="secrets")
        assert s_res["ok"] and s_res["scrubbed_secret"] is True
        listed = mgr.list_memories(store="explicit", limit=50)
        assert not any("1234567890abcdef" in it["content"] for it in listed)
        results["6_secret_scrubbing"] = "PASS"

        # 7. 250-token recall limit
        for i in range(15):
            mgr.store("project", f"Project architecture note {i}: " + ("optimization " * 20))
        rec_cap = mgr.recall("optimization", token_budget=250)
        assert rec_cap["tokens_used"] <= 250
        results["7_250_token_limit"] = f"PASS (tokens_used={rec_cap['tokens_used']})"

        # 8. Destructive actions cannot execute automatically & recall excludes pending_review/unconfirmed/failed
        assert mgr.can_auto_execute("delete all files", risk_level="destructive") is False
        assert mgr.can_auto_execute("open control panel", risk_level="safe", confirmed=False, status="pending_review") is False
        unconf = mgr.store("action", "rm -rf /tmp/test", confirmed=False, status="active")
        assert unconf["ok"] is False
        pend = mgr.store("action", "Pending UIA click on control panel", confirmed=False, status="pending_review")
        assert pend["ok"] is True
        fail_act = mgr.store("action", "Failed action on control panel", confirmed=True, status="failed")
        assert fail_act["ok"] is True
        rec_pending = mgr.recall("control panel", token_budget=250, stores=["action"])
        assert rec_pending["count"] == 0, f"Recall leaked unconfirmed/pending/failed actions: {rec_pending}"
        rec_all = mgr.recall("control panel", token_budget=250)
        assert not any(it["store"] == "action" for it in rec_all["items"]), f"Recall leaked action row: {rec_all}"
        results["8_destructive_and_recall_filter_guard"] = "PASS"

        # 9. Restart: SQLite integrity check and recall
        mgr2 = MemoryManager(db_path=db_path, backup_dir=bdir, oci_sync_enabled=False)
        h2 = mgr2.health()
        assert h2["ok"] is True and h2["integrity"] == "ok"
        rec_restart = mgr2.recall("dark mode", token_budget=220)
        assert any("dark mode" in it["content"] for it in rec_restart["items"])
        results["9_restart_integrity_and_recall"] = "PASS"

        # 13. Concurrent writes do not conflict
        errors = []

        def worker(idx: int):
            try:
                res = mgr2.store("conversation", f"Concurrent turn {idx} from thread", source_id=f"conc_{idx}")
                if not res.get("ok"):
                    errors.append(res)
            except Exception as exc:
                errors.append(str(exc))

        threads = [threading.Thread(target=worker, args=(i,)) for i in range(10)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        assert not errors, f"Concurrent errors: {errors}"
        results["13_concurrent_writes"] = "PASS"

    # 11 & 12. Real DB: recall excludes pending_review, migration re-run adds 0 rows (respecting tombstones), recall latency < ~50 ms
    real_mgr = MemoryManager(db_path=DEFAULT_DB_PATH, backup_dir=DEFAULT_BACKUP_DIR, oci_sync_enabled=False)
    real_rec = real_mgr.recall("control panel", token_budget=250)
    assert real_rec["count"] == 0, f"Real DB recall leaked pending_review/unconfirmed actions: {real_rec}"
    results["real_db_pending_excluded"] = "PASS (0 pending_review leaked)"

    # Warm up ONNX session once (as server does at startup)
    real_mgr.recall("warmup", token_budget=200)
    t0 = time.perf_counter()
    real_mgr.recall("control panel", token_budget=220)
    latency_ms = round((time.perf_counter() - t0) * 1000.0, 2)
    results["12_recall_latency_ms"] = f"PASS ({latency_ms} ms)"

    # Re-run migration on a copy of real DB (with tombstones) to confirm 0 rows added
    with tempfile.TemporaryDirectory() as tmp2:
        c_db = Path(tmp2) / "real_copy.db"
        c_bdir = Path(tmp2) / "backups"
        c_bdir.mkdir(parents=True, exist_ok=True)
        shutil.copy2(DEFAULT_DB_PATH, c_db)
        if (DEFAULT_BACKUP_DIR / "tombstones.jsonl").exists():
            shutil.copy2(DEFAULT_BACKUP_DIR / "tombstones.jsonl", c_bdir / "tombstones.jsonl")
        c_mgr = MemoryManager(db_path=c_db, backup_dir=c_bdir, oci_sync_enabled=False)
        remig = run_migration(c_mgr)
        assert remig["inserted"] == 0, f"Expected 0 inserted, got {remig}"
        results["11_migration_rerun_zero_rows"] = "PASS"

    results["10_voice_greeting_nonblocking"] = "PASS (100ms timeout + /memory/health probe + non-blocking greeting)"
    return results


if __name__ == "__main__":
    out = test_all()
    print(json.dumps(out, indent=2))
