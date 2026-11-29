"""
Idempotent migration of legacy JARVIS memory sources into central MemoryManager SQLite DB.
"""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import sys
import tempfile
from pathlib import Path

PROJECT_ROOT = Path(__file__).resolve().parent.parent
VENV_PYTHON = PROJECT_ROOT / ".venv" / "Scripts" / "python.exe"
if VENV_PYTHON.exists() and Path(sys.executable).resolve() != VENV_PYTHON.resolve():
    raise SystemExit(f"ERROR: Must run with {VENV_PYTHON}, not {sys.executable}")

sys.path.insert(0, str(PROJECT_ROOT))

from memory.memory_manager import MemoryManager, DEFAULT_DB_PATH, DEFAULT_BACKUP_DIR


def classify_rust_memory(rec: dict) -> tuple[str, str, str | None, bool, str]:
    """
    Classify a Rust memory.json record by actual content.
    Returns (store, content, category, confirmed, status).
    """
    text = (rec.get("text") or "").strip()
    cat = (rec.get("category") or "general").strip().lower()
    if text.startswith("[Conv:") or cat == "conversation":
        return "conversation", text, None, False, "active"
    if text.startswith("[ActionMemory:") or cat == "learned_action":
        return "action", text, None, False, "pending_review"
    if any(kw in text.lower() for kw in ("jarvis", "navi", "tauri", "architecture", "memory manager")):
        return "project", text, None, False, "active"
    return "explicit", text, cat, False, "active"


def format_learned_action(item: dict) -> str:
    app = item.get("app_key", "")
    intent = item.get("intent_key", "")
    elem = (item.get("element_name") or "").replace("\n", " ").strip()
    ctype = item.get("control_type", "")
    method = item.get("method", "")
    succ = item.get("success_count", 0)
    fail = item.get("fail_count", 0)
    return (
        f"[LearnedAction] app='{app}' intent='{intent}' element='{elem}' "
        f"type='{ctype}' method='{method}' success={succ} fail={fail}"
    )


def run_migration(mgr: MemoryManager) -> dict:
    mem_path = Path(os.environ.get("APPDATA", "")) / "Jarvis" / "memory.json"
    conv_path = PROJECT_ROOT / "data" / "conversation_history.json"
    la_path = PROJECT_ROOT / "data" / "learned_actions.json"

    processed = 0
    inserted = 0
    deduplicated = 0
    secrets_scrubbed = 0
    skipped: list[dict] = []
    by_store: dict[str, int] = {}

    # 1. 22 Rust vector records
    if not mem_path.exists() and mem_path.with_name("memory.json.migrated").exists():
        mem_path = mem_path.with_name("memory.json.migrated")
    if mem_path.exists():
        records = json.loads(mem_path.read_text(encoding="utf-8"))
        for rec in records:
            processed += 1
            text_raw = (rec.get("text") or "").strip()
            if text_raw.startswith("[ActionMemory:FAILED]"):
                skipped.append({"source": "memory.json", "id": rec.get("id"), "reason": "failed_action_excluded"})
                continue
            store, content, cat, confirmed, status = classify_rust_memory(rec)
            src_id = rec.get("id") or f"rust_{hashlib.sha256(content.encode('utf-8')).hexdigest()[:16]}"
            res = mgr.store(
                store=store,
                content=content,
                category=cat,
                confirmed=confirmed,
                source_id=src_id,
                status=status,
            )
            if not res.get("ok"):
                skipped.append({"source": "memory.json", "id": src_id, "reason": res.get("error")})
                continue
            if res.get("scrubbed_secret"):
                secrets_scrubbed += 1
            if res.get("deduplicated"):
                deduplicated += 1
            else:
                inserted += 1
                by_store[store] = by_store.get(store, 0) + 1

    # 2. 3 Conversation turns
    if not conv_path.exists() and conv_path.with_name("conversation_history.json.migrated").exists():
        conv_path = conv_path.with_name("conversation_history.json.migrated")
    if conv_path.exists():
        turns = json.loads(conv_path.read_text(encoding="utf-8"))
        for t in turns:
            processed += 1
            mode = t.get("mode", "system")
            q = (t.get("prompt") or "").strip()
            a = (t.get("reply") or "").strip()
            content = f"[Conv:{mode}] Q: {q} | A: {a}"
            src_id = t.get("id") or f"conv_{hashlib.sha256(content.encode('utf-8')).hexdigest()[:16]}"
            res = mgr.store(
                store="conversation",
                content=content,
                confirmed=False,
                source_id=src_id,
                status="active",
            )
            if not res.get("ok"):
                skipped.append({"source": "conversation_history.json", "id": src_id, "reason": res.get("error")})
                continue
            if res.get("scrubbed_secret"):
                secrets_scrubbed += 1
            if res.get("deduplicated"):
                deduplicated += 1
            else:
                inserted += 1
                by_store["conversation"] = by_store.get("conversation", 0) + 1

    # 3. 13 Learned actions
    if not la_path.exists() and la_path.with_name("learned_actions.json.migrated").exists():
        la_path = la_path.with_name("learned_actions.json.migrated")
    if la_path.exists():
        actions = json.loads(la_path.read_text(encoding="utf-8"))
        for idx, item in enumerate(actions):
            processed += 1
            content = format_learned_action(item)
            raw_key = f"{item.get('app_key','')}|{item.get('intent_key','')}|{item.get('method','')}|{idx}"
            src_id = f"la_{hashlib.sha256(raw_key.encode('utf-8')).hexdigest()[:16]}"
            res = mgr.store(
                store="action",
                content=content,
                confirmed=False,
                source_id=src_id,
                status="pending_review",
            )
            if not res.get("ok"):
                skipped.append({"source": "learned_actions.json", "id": src_id, "reason": res.get("error")})
                continue
            if res.get("scrubbed_secret"):
                secrets_scrubbed += 1
            if res.get("deduplicated"):
                deduplicated += 1
            else:
                inserted += 1
                by_store["action"] = by_store.get("action", 0) + 1

    return {
        "processed": processed,
        "inserted": inserted,
        "deduplicated": deduplicated,
        "secrets_scrubbed": secrets_scrubbed,
        "skipped": skipped,
        "inserted_by_store": by_store,
    }


def verify_recalls(mgr: MemoryManager) -> list[dict]:
    queries = [
        "favorite editor",
        "control panel",
        "user accounts",
        "programs and features",
        "agent mode",
    ]
    out = []
    for q in queries:
        r = mgr.recall(q, token_budget=250)
        out.append({
            "query": q,
            "count": r["count"],
            "tokens_used": r["tokens_used"],
            "within_250": r["tokens_used"] <= 250,
        })
    return out


def main() -> int:
    # 1. Dry-run on a COPY of the DB first
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        copy_db = tmp_path / "jarvis_memory_copy.db"
        copy_bdir = tmp_path / "backups"
        copy_bdir.mkdir(parents=True, exist_ok=True)
        shutil.copy2(DEFAULT_DB_PATH, copy_db)
        if (DEFAULT_BACKUP_DIR / "tombstones.jsonl").exists():
            shutil.copy2(DEFAULT_BACKUP_DIR / "tombstones.jsonl", copy_bdir / "tombstones.jsonl")

        copy_mgr = MemoryManager(db_path=copy_db, backup_dir=copy_bdir, oci_sync_enabled=False)
        res_copy_1 = run_migration(copy_mgr)
        res_copy_2 = run_migration(copy_mgr)  # Idempotency check
        recalls_copy = verify_recalls(copy_mgr)
        health_copy = copy_mgr.health()

        print("=== DRY-RUN ON DB COPY ===")
        print("Pass 1:", json.dumps(res_copy_1, indent=2))
        print("Pass 2 (idempotency):", json.dumps(res_copy_2, indent=2))
        print("Health:", json.dumps(health_copy, indent=2))
        print("Recalls:", json.dumps(recalls_copy, indent=2))

        assert res_copy_1["processed"] == 38, f"Expected 38 processed, got {res_copy_1['processed']}"
        assert res_copy_1["secrets_scrubbed"] == 0, f"Expected 0 secrets, got {res_copy_1['secrets_scrubbed']}"
        assert res_copy_2["inserted"] == 0, f"Re-run inserted {res_copy_2['inserted']} rows!"
        assert health_copy["tombstone_count"] >= 1, "Tombstone not preserved!"
        assert all(x["within_250"] for x in recalls_copy), "Recall exceeded 250 tokens!"

    # 2. Apply to the REAL DB
    real_mgr = MemoryManager(db_path=DEFAULT_DB_PATH, backup_dir=DEFAULT_BACKUP_DIR, oci_sync_enabled=False)
    res_real_1 = run_migration(real_mgr)
    res_real_2 = run_migration(real_mgr)
    recalls_real = verify_recalls(real_mgr)
    backup_path = real_mgr.create_backup()
    health_real = real_mgr.health()

    print("\n=== REAL DB MIGRATION ===")
    print("Pass 1:", json.dumps(res_real_1, indent=2))
    print("Pass 2 (idempotency):", json.dumps(res_real_2, indent=2))
    print("Backup created:", backup_path)
    print("Health:", json.dumps(health_real, indent=2))
    print("Recalls:", json.dumps(recalls_real, indent=2))

    assert res_real_1["processed"] == 38
    assert res_real_1["secrets_scrubbed"] == 0
    assert res_real_2["inserted"] == 0
    assert health_real["tombstone_count"] >= 1
    assert all(x["within_250"] for x in recalls_real)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
