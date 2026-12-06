"""
Central Memory Manager for JARVIS.

Single source of truth backed by local SQLite (FTS5 + local 128-d hash embeddings).
Controls five separate stores:
  1. explicit     - User facts, preferences, instructions (categories apply ONLY here)
  2. conversation - Previous conversations and relevant context
  3. project      - NAVI/JARVIS development decisions and progress
  4. action       - User-confirmed successful desktop actions (safe vs destructive)
  5. session      - Ephemeral in-memory context for the active conversation

PostgreSQL sync is optional and off by default; enabling it requires complete credentials in .env.local.
"""

from __future__ import annotations

import hashlib
import json
import logging
import math
import os
import re
import shutil
import sqlite3
import struct
import threading
import time
import uuid

_logger = logging.getLogger("JARVIS_Memory")
from collections import deque
from dataclasses import dataclass, asdict
from pathlib import Path
from typing import Any

from config import Config, LOCAL_ENV

PROJECT_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_DB_PATH = PROJECT_ROOT / "data" / "jarvis_memory.db"
DEFAULT_BACKUP_DIR = PROJECT_ROOT / "data" / "backups"
ONNX_MODEL_PATH = os.getenv("MEMORY_ONNX_MODEL_PATH", "").strip()
DEFAULT_ONNX_MODEL_DIR = Path(ONNX_MODEL_PATH) if ONNX_MODEL_PATH else PROJECT_ROOT / "data" / "models" / "embeddings"
MAX_ROLLING_BACKUPS = 5
HASH_EMBEDDING_DIM = 128
EMBEDDING_DIM = HASH_EMBEDDING_DIM
ONNX_MODEL_NAME = os.getenv("MEMORY_ONNX_MODEL_NAME", "").strip()
ONNX_EMBEDDING_DIM = 384
HASH_MODEL_NAME = "hash-128"

VALID_STORES = ("explicit", "conversation", "project", "action", "session")
PERSISTENT_STORES = ("explicit", "conversation", "project", "action")

_DESTRUCTIVE_KEYWORDS = (
    "delete", "remove", "rm ", "rmdir", "del ", "drop ", "truncate",
    "kill", "terminate", "shutdown", "restart", "reboot", "format",
    "wipe", "erase", "overwrite", "uninstall", "clear_all", "forget_all",
)

# Secret detection patterns (passwords, API keys, card numbers, ID numbers)
_SECRET_PATTERNS = [
    (re.compile(r"(?i)\b(?:password|passwd|pwd|passcode|pin|secret_key|private_key)\s*(?:is|=|:)\s*([^\s,;]+)"), "[REDACTED_SECRET]"),
    (re.compile(r"\b(?:sk-[A-Za-z0-9_\-]{16,}|gsk_[A-Za-z0-9_\-]{16,}|nvapi-[A-Za-z0-9_\-]{16,}|AIza[0-9A-Za-z\-_]{20,}|ghp_[A-Za-z0-9]{20,}|xox[baprs]-[A-Za-z0-9\-]{10,})\b"), "[REDACTED_API_KEY]"),
    (re.compile(r"(?i)\bBearer\s+[A-Za-z0-9\-._~+/]+=*\b"), "Bearer [REDACTED_TOKEN]"),
    (re.compile(r"\b\d{3}-\d{2}-\d{4}\b"), "[REDACTED_ID]"),  # SSN-style ID
    (re.compile(r"\b[A-Z]{5}[0-9]{4}[A-Z]\b"), "[REDACTED_ID]"),  # PAN-style ID
    (re.compile(r"\b\d{4}[\s-]?\d{4}[\s-]?\d{4}\b"), None),  # Potential 12-digit ID / partial card (checked below)
]
_CARD_CANDIDATE_RE = re.compile(r"\b(?:\d[ -]*?){13,19}\b")


def _luhn_valid(digits: str) -> bool:
    if not (13 <= len(digits) <= 19) or not digits.isdigit():
        return False
    total = 0
    reverse = digits[::-1]
    for i, ch in enumerate(reverse):
        n = int(ch)
        if i % 2 == 1:
            n *= 2
            if n > 9:
                n -= 9
        total += n
    return total % 10 == 0


def scrub_secrets(text: str) -> tuple[str, bool]:
    """
    Redact passwords, API keys, card numbers, and ID numbers from text.
    Returns (scrubbed_text, had_secret).
    """
    if not text:
        return "", False
    out = text
    had_secret = False

    # 1. Card numbers (Luhn-validated 13-19 digit sequences)
    def _replace_card(m: re.Match) -> str:
        nonlocal had_secret
        digits = re.sub(r"[^0-9]", "", m.group(0))
        if _luhn_valid(digits):
            had_secret = True
            return "[REDACTED_CARD]"
        return m.group(0)

    out = _CARD_CANDIDATE_RE.sub(_replace_card, out)

    # 2. Explicit secret patterns
    for pat, repl in _SECRET_PATTERNS:
        if repl is None:
            # 12-digit ID pattern (e.g. Aadhaar) when context mentions id/aadhaar/card/number
            if pat.search(out) and re.search(r"(?i)\b(?:id|aadhaar|aadhar|card|license|passport|ssn|account)\b", out):
                out = pat.sub("[REDACTED_ID]", out)
                had_secret = True
        else:
            if pat.search(out):
                out = pat.sub(repl, out)
                had_secret = True

    return out, had_secret


def _estimate_tokens(text: str) -> int:
    """Fast CPU-free token estimator (~1.3 tokens per word)."""
    if not text:
        return 0
    words = len(text.split())
    return max(1, int(math.ceil(words * 1.3)))


def _compute_hash_embedding(text: str, dim: int = HASH_EMBEDDING_DIM) -> list[float]:
    """Deterministic local 128-d n-gram hash embedding (zero LLM calls)."""
    vec = [0.0] * dim
    tokens = re.findall(r"[a-z0-9]+", (text or "").lower())
    if not tokens:
        return vec
    for tok in tokens:
        h = int.from_bytes(hashlib.blake2b(tok.encode("utf-8"), digest_size=8).digest(), "little")
        idx = h % dim
        sign = 1.0 if ((h >> 8) & 1) == 0 else -1.0
        vec[idx] += sign
        # Bigram character hashes for fuzzy morphological recall
        if len(tok) >= 4:
            for i in range(len(tok) - 2):
                tri = tok[i:i + 3]
                th = int.from_bytes(hashlib.blake2b(tri.encode("utf-8"), digest_size=4).digest(), "little")
                vec[th % dim] += 0.35 if ((th >> 4) & 1) == 0 else -0.35
    norm = math.sqrt(sum(v * v for v in vec))
    if norm > 0:
        vec = [v / norm for v in vec]
    return vec


class _OnnxMemoryEmbedder:
    """Optional configured ONNX embedder with lazy singleton loading."""

    def __init__(self, model_dir: Path = DEFAULT_ONNX_MODEL_DIR):
        self.model_dir = Path(model_dir)
        self._lock = threading.Lock()
        self._session = None
        self._tokenizer = None
        self._np = None
        self._init_attempted = False
        self._available = False

    def _ensure_loaded(self) -> bool:
        if self._init_attempted:
            return self._available
        with self._lock:
            if self._init_attempted:
                return self._available
            self._init_attempted = True
            if not ONNX_MODEL_PATH or not ONNX_MODEL_NAME:
                return False
            model_path = self.model_dir / "model.onnx"
            tok_path = self.model_dir / "tokenizer.json"
            if not (model_path.exists() and tok_path.exists()):
                return False
            try:
                import numpy as np
                import onnxruntime as ort
                from tokenizers import Tokenizer

                tok = Tokenizer.from_file(str(tok_path))
                tok.enable_truncation(max_length=128)
                tok.enable_padding(pad_id=0, pad_token="[PAD]", length=128)

                opts = ort.SessionOptions()
                opts.inter_op_num_threads = 1
                opts.intra_op_num_threads = 2
                sess = ort.InferenceSession(str(model_path), sess_options=opts, providers=["CPUExecutionProvider"])

                self._np = np
                self._tokenizer = tok
                self._session = sess
                self._available = True
            except Exception:
                self._available = False
            return self._available

    @property
    def available(self) -> bool:
        return self._ensure_loaded()

    def embed(self, text: str) -> tuple[list[float], str, int]:
        if not self._ensure_loaded():
            if not getattr(self, "_warned_fallback", False):
                _logger.warning("Configured ONNX memory embedder unavailable; falling back to hash-128 embeddings.")
                self._warned_fallback = True
            return _compute_hash_embedding(text), HASH_MODEL_NAME, HASH_EMBEDDING_DIM
        try:
            np = self._np
            enc = self._tokenizer.encode(text or "")
            ids = np.array([enc.ids], dtype=np.int64)
            mask = np.array([enc.attention_mask], dtype=np.int64)
            input_names = {inp.name for inp in self._session.get_inputs()}
            feed = {"input_ids": ids, "attention_mask": mask}
            if "token_type_ids" in input_names:
                feed["token_type_ids"] = np.zeros_like(ids, dtype=np.int64)
            outputs = self._session.run(None, feed)
            token_embs = outputs[0]  # (1, seq_len, 384)
            mask_exp = mask[:, :, None].astype(np.float32)
            pooled = (token_embs * mask_exp).sum(axis=1) / np.clip(mask_exp.sum(axis=1), 1e-9, None)
            vec = pooled[0]
            norm = float(np.linalg.norm(vec))
            if norm > 0.0:
                vec = vec / norm
            return vec.astype(float).tolist(), ONNX_MODEL_NAME, ONNX_EMBEDDING_DIM
        except Exception as exc:
            _logger.warning("ONNX embedding failed (%s); falling back to hash-128 embeddings.", exc)
            return _compute_hash_embedding(text), HASH_MODEL_NAME, HASH_EMBEDDING_DIM


_EMBEDDER = _OnnxMemoryEmbedder()


def _compute_embedding(text: str, dim: int | None = None) -> list[float]:
    """Compute an optional configured ONNX embedding or use the 128-d hash fallback."""
    if dim == HASH_EMBEDDING_DIM:
        return _compute_hash_embedding(text, dim=HASH_EMBEDDING_DIM)
    vec, _, _ = _EMBEDDER.embed(text)
    return vec


def _compute_embedding_with_meta(text: str) -> tuple[list[float], str, int]:
    return _EMBEDDER.embed(text)


def _pack_embedding(vec: list[float]) -> bytes:
    return struct.pack(f"<{len(vec)}f", *vec)


def _unpack_embedding(blob: bytes | None) -> list[float] | None:
    if not blob:
        return None
    n = len(blob) // 4
    if n <= 0:
        return None
    return list(struct.unpack(f"<{n}f", blob))


def _cosine_similarity(a: list[float], b: list[float]) -> float:
    if not a or not b or len(a) != len(b):
        return 0.0
    return sum(x * y for x, y in zip(a, b))


def _is_destructive_action(text: str) -> bool:
    lower = (text or "").lower()
    return any(kw in lower for kw in _DESTRUCTIVE_KEYWORDS)


@dataclass
class MemoryEntry:
    id: str
    store: str
    content: str
    category: str | None = None
    risk_level: str = "safe"
    confirmed: bool = False
    status: str = "active"
    source_id: str | None = None
    embedding_model: str = HASH_MODEL_NAME
    embedding_dim: int = HASH_EMBEDDING_DIM
    version: int = 1
    created_at: float = 0.0
    updated_at: float = 0.0
    score: float = 0.0


class MemoryManager:
    """
    Central Memory Manager controlling Explicit, Conversation, Project, Action, and Session stores.
    """

    def __init__(
        self,
        db_path: Path | str = DEFAULT_DB_PATH,
        backup_dir: Path | str = DEFAULT_BACKUP_DIR,
        oci_sync_enabled: bool | None = None,
    ):
        self.db_path = Path(db_path)
        self.backup_dir = Path(backup_dir)
        self.tombstone_log_path = self.backup_dir / "tombstones.jsonl"
        self._lock = threading.RLock()

        # PostgreSQL sync is opt-in and requires complete credentials.
        postgres_configured = all((
            Config.PG_HOST,
            Config.PG_DATABASE,
            Config.PG_USER,
            Config.PG_PASSWORD,
        ))
        if oci_sync_enabled is None:
            requested_sync = (os.getenv("JARVIS_OCI_MEMORY_SYNC") or LOCAL_ENV.get("JARVIS_OCI_MEMORY_SYNC", "0")) == "1"
            self.oci_sync_enabled = requested_sync and postgres_configured
            if requested_sync and not postgres_configured:
                _logger.warning("PostgreSQL sync requested but credentials are incomplete.")
        else:
            self.oci_sync_enabled = bool(oci_sync_enabled) and postgres_configured
            if oci_sync_enabled and not postgres_configured:
                _logger.warning("PostgreSQL sync requested but credentials are incomplete; keeping disabled.")

        # Store 5: Session Memory (ephemeral in-RAM only)
        self._session_memory: deque[MemoryEntry] = deque(maxlen=40)

        self.db_path.parent.mkdir(parents=True, exist_ok=True)
        self.backup_dir.mkdir(parents=True, exist_ok=True)

        self.startup_verify_and_recover()

    def _connect(self) -> sqlite3.Connection:
        conn = sqlite3.connect(str(self.db_path), timeout=5.0, check_same_thread=False)
        conn.row_factory = sqlite3.Row
        conn.execute("PRAGMA journal_mode=WAL;")
        conn.execute("PRAGMA synchronous=NORMAL;")
        conn.execute("PRAGMA busy_timeout=5000;")
        return conn

    def _init_schema(self, conn: sqlite3.Connection) -> None:
        conn.executescript(
            """
            CREATE TABLE IF NOT EXISTS memories (
                id TEXT PRIMARY KEY,
                store TEXT NOT NULL,
                category TEXT,
                content TEXT NOT NULL,
                embedding BLOB,
                embedding_model TEXT DEFAULT 'hash-128',
                embedding_dim INTEGER DEFAULT 128,
                source_id TEXT,
                content_hash TEXT,
                status TEXT DEFAULT 'active',
                risk_level TEXT DEFAULT 'safe',
                confirmed INTEGER DEFAULT 0,
                version INTEGER NOT NULL DEFAULT 1,
                created_at REAL NOT NULL,
                updated_at REAL NOT NULL,
                deleted_at REAL
            );
            CREATE INDEX IF NOT EXISTS idx_memories_store ON memories(store);
            CREATE INDEX IF NOT EXISTS idx_memories_deleted ON memories(deleted_at);

            CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(
                id UNINDEXED,
                store UNINDEXED,
                category UNINDEXED,
                content,
                tokenize='porter unicode61'
            );

            -- Zero-content tombstones: only id, deleted_at, version (no content!)
            CREATE TABLE IF NOT EXISTS tombstones (
                id TEXT PRIMARY KEY,
                deleted_at REAL NOT NULL,
                version INTEGER NOT NULL
            );

            -- Phase 7 key index so model/recall can locate stored facts by key
            CREATE TABLE IF NOT EXISTS memory_keys (
                key TEXT NOT NULL,
                memory_id TEXT NOT NULL,
                store TEXT NOT NULL,
                PRIMARY KEY (key, memory_id)
            );
            CREATE INDEX IF NOT EXISTS idx_memory_keys_key ON memory_keys(key);
            """
        )
        # Safe schema migration for pre-existing databases
        existing_cols = {
            row[1] for row in conn.execute("PRAGMA table_info(memories)").fetchall()
        }
        migrations = [
            ("embedding_model", "TEXT DEFAULT 'hash-128'"),
            ("embedding_dim", "INTEGER DEFAULT 128"),
            ("source_id", "TEXT"),
            ("content_hash", "TEXT"),
            ("status", "TEXT DEFAULT 'active'"),
            ("expires_at", "REAL"),
        ]
        for col, col_def in migrations:
            if col not in existing_cols:
                conn.execute(f"ALTER TABLE memories ADD COLUMN {col} {col_def};")
        tomb_cols = {
            row[1] for row in conn.execute("PRAGMA table_info(tombstones)").fetchall()
        }
        for col, col_def in [("source_id", "TEXT"), ("content_hash", "TEXT")]:
            if col not in tomb_cols:
                conn.execute(f"ALTER TABLE tombstones ADD COLUMN {col} {col_def};")
        conn.execute("CREATE INDEX IF NOT EXISTS idx_memories_store_source ON memories(store, source_id);")
        conn.execute("CREATE INDEX IF NOT EXISTS idx_memories_store_hash ON memories(store, content_hash);")
        conn.execute("CREATE INDEX IF NOT EXISTS idx_tombstones_source ON tombstones(source_id);")
        conn.execute("CREATE INDEX IF NOT EXISTS idx_tombstones_hash ON tombstones(content_hash);")
        conn.commit()

    def _check_db_integrity(self, path: Path) -> bool:
        if not path.exists() or path.stat().st_size == 0:
            return False
        conn = None
        try:
            conn = sqlite3.connect(str(path), timeout=5.0)
            row = conn.execute("PRAGMA integrity_check;").fetchone()
            return bool(row and str(row[0]).lower() == "ok")
        except Exception:
            return False
        finally:
            if conn is not None:
                conn.close()

    def _load_tombstone_log(self) -> list[dict[str, Any]]:
        if not self.tombstone_log_path.exists():
            return []
        entries: dict[str, dict[str, Any]] = {}
        try:
            with open(self.tombstone_log_path, "r", encoding="utf-8") as f:
                for line in f:
                    line = line.strip()
                    if not line:
                        continue
                    try:
                        item = json.loads(line)
                        tid = str(item.get("id", "")).strip()
                        if tid:
                            entries[tid] = {
                                "id": tid,
                                "deleted_at": float(item.get("deleted_at", 0.0)),
                                "version": int(item.get("version", 1)),
                                "source_id": item.get("source_id"),
                                "content_hash": item.get("content_hash"),
                            }
                    except Exception:
                        continue
        except Exception:
            pass
        return list(entries.values())

    def _append_tombstone_log(
        self,
        mem_id: str,
        deleted_at: float,
        version: int,
        source_id: str | None = None,
        content_hash: str | None = None,
    ) -> None:
        """Persist zero-content tombstone (id, deleted_at, version + optional source_id/content_hash) to external log."""
        self.backup_dir.mkdir(parents=True, exist_ok=True)
        record: dict[str, Any] = {"id": mem_id, "deleted_at": deleted_at, "version": version}
        if source_id:
            record["source_id"] = source_id
        if content_hash:
            record["content_hash"] = content_hash
        with open(self.tombstone_log_path, "a", encoding="utf-8") as f:
            f.write(json.dumps(record, ensure_ascii=False) + "\n")

    def _replay_tombstones(self, conn: sqlite3.Connection) -> int:
        """
        Replay all tombstones after a backup restore (or startup) BEFORE rebuilding FTS/vector index.
        Prevents zombie memories from coming back from older backups.
        """
        log_tombstones = self._load_tombstone_log()
        db_tombstones = conn.execute("SELECT id, deleted_at, version, source_id, content_hash FROM tombstones").fetchall()
        merged: dict[str, tuple[float, int, str | None, str | None]] = {}
        for row in db_tombstones:
            merged[str(row["id"])] = (
                float(row["deleted_at"]),
                int(row["version"]),
                row["source_id"],
                row["content_hash"],
            )
        for item in log_tombstones:
            tid = item["id"]
            prev = merged.get(tid)
            if prev is None or item["version"] >= prev[1]:
                merged[tid] = (
                    item["deleted_at"],
                    item["version"],
                    item.get("source_id") or (prev[2] if prev else None),
                    item.get("content_hash") or (prev[3] if prev else None),
                )

        replayed = 0
        for tid, (del_ts, ver, src_id, chash) in merged.items():
            # Wipe any resurrected content immediately, then delete row & FTS entry
            conn.execute(
                "UPDATE memories SET content = '', embedding = NULL, category = NULL, deleted_at = ?, version = ? WHERE id = ?",
                (del_ts, ver, tid),
            )
            cur = conn.execute("DELETE FROM memories WHERE id = ?", (tid,))
            conn.execute("DELETE FROM memories_fts WHERE id = ?", (tid,))
            conn.execute(
                "INSERT OR REPLACE INTO tombstones(id, deleted_at, version, source_id, content_hash) VALUES (?, ?, ?, ?, ?)",
                (tid, del_ts, ver, src_id, chash),
            )
            if cur.rowcount > 0:
                replayed += 1
        conn.commit()
        return replayed

    def rebuild_index(self, conn: sqlite3.Connection | None = None) -> int:
        """Rebuild FTS5 and local vector embeddings from the authoritative memories table."""
        with self._lock:
            own_conn = conn is None
            c = conn or self._connect()
            try:
                c.execute("DELETE FROM memories_fts;")
                rows = c.execute(
                    "SELECT id, store, category, content FROM memories WHERE deleted_at IS NULL AND content != ''"
                ).fetchall()
                count = 0
                for row in rows:
                    vec, emb_model, emb_dim = _compute_embedding_with_meta(row["content"])
                    c.execute(
                        "UPDATE memories SET embedding = ?, embedding_model = ?, embedding_dim = ? WHERE id = ?",
                        (_pack_embedding(vec), emb_model, emb_dim, row["id"]),
                    )
                    c.execute(
                        "INSERT INTO memories_fts(id, store, category, content) VALUES (?, ?, ?, ?)",
                        (row["id"], row["store"], row["category"] or "", row["content"]),
                    )
                    count += 1
                c.commit()
                return count
            finally:
                if own_conn:
                    c.close()

    def reembed_all(self) -> dict[str, Any]:
        """Re-embed all active records using the active embedding model (ONNX 384-d or fallback)."""
        with self._lock:
            conn = self._connect()
            try:
                rows = conn.execute(
                    "SELECT id, content FROM memories WHERE deleted_at IS NULL AND content != ''"
                ).fetchall()
                updated = 0
                model_used = HASH_MODEL_NAME
                dim_used = HASH_EMBEDDING_DIM
                for r in rows:
                    vec, emb_model, emb_dim = _compute_embedding_with_meta(r["content"])
                    model_used = emb_model
                    dim_used = emb_dim
                    conn.execute(
                        "UPDATE memories SET embedding = ?, embedding_model = ?, embedding_dim = ?, updated_at = ? WHERE id = ?",
                        (_pack_embedding(vec), emb_model, emb_dim, time.time(), r["id"]),
                    )
                    updated += 1
                conn.commit()
                return {"ok": True, "reembedded": updated, "embedding_model": model_used, "embedding_dim": dim_used}
            finally:
                conn.close()

    def _scrub_backups(self, deleted_ids: list[str], deleted_ts: float) -> int:
        """Scrub forgotten memory content and embeddings from all existing rolling backups."""
        if not deleted_ids:
            return 0
        scrubbed_files = 0
        for bpath in self._list_backups():
            bconn = None
            try:
                bconn = sqlite3.connect(str(bpath), timeout=5.0)
                bcols = {r[1] for r in bconn.execute("PRAGMA table_info(memories)").fetchall()}
                if not bcols:
                    continue
                for tid in deleted_ids:
                    bconn.execute(
                        "UPDATE memories SET content = '', embedding = NULL, category = NULL, deleted_at = ? WHERE id = ?",
                        (deleted_ts, tid),
                    )
                    bconn.execute("DELETE FROM memories WHERE id = ?", (tid,))
                    bconn.execute("DELETE FROM memories_fts WHERE id = ?", (tid,))
                    bconn.execute(
                        "INSERT OR REPLACE INTO tombstones(id, deleted_at, version) VALUES (?, ?, COALESCE((SELECT version + 1 FROM tombstones WHERE id = ?), 1))",
                        (tid, deleted_ts, tid),
                    )
                bconn.commit()
                scrubbed_files += 1
            except Exception:
                continue
            finally:
                if bconn is not None:
                    bconn.close()
        return scrubbed_files

    def _list_backups(self) -> list[Path]:
        if not self.backup_dir.exists():
            return []
        files = sorted(
            self.backup_dir.glob("jarvis_memory_*.db"),
            key=lambda p: p.stat().st_mtime,
            reverse=True,
        )
        return files

    def create_backup(self) -> Path | None:
        """Create a verified rolling backup (retaining the latest MAX_ROLLING_BACKUPS)."""
        with self._lock:
            if not self._check_db_integrity(self.db_path):
                return None
            ts = time.strftime("%Y%m%d_%H%M%S")
            dest = self.backup_dir / f"jarvis_memory_{ts}_{int(time.time() * 1000) % 1000:03d}.db"
            src_conn = self._connect()
            dst_conn = None
            try:
                dst_conn = sqlite3.connect(str(dest))
                src_conn.backup(dst_conn)
            finally:
                if dst_conn is not None:
                    dst_conn.close()
                src_conn.close()

            if not self._check_db_integrity(dest):
                dest.unlink(missing_ok=True)
                return None

            backups = self._list_backups()
            for stale in backups[MAX_ROLLING_BACKUPS:]:
                stale.unlink(missing_ok=True)
            return dest

    def restore_latest_valid_backup(self) -> dict[str, Any]:
        """Restore from the latest valid rolling backup, replay tombstones, and rebuild index."""
        with self._lock:
            for cand in self._list_backups():
                if self._check_db_integrity(cand):
                    shutil.copy2(cand, self.db_path)
                    conn = self._connect()
                    try:
                        self._init_schema(conn)
                        replayed = self._replay_tombstones(conn)
                        rebuilt = self.rebuild_index(conn)
                        return {
                            "restored": True,
                            "backup": str(cand),
                            "tombstones_replayed": replayed,
                            "index_rebuilt": rebuilt,
                        }
                    finally:
                        conn.close()
            return {"restored": False, "error": "No valid backup found"}

    def startup_verify_and_recover(self) -> dict[str, Any]:
        """Verify DB integrity on startup; restore + replay tombstones + rebuild index if corrupt."""
        with self._lock:
            restored_info = None
            if self.db_path.exists() and not self._check_db_integrity(self.db_path):
                restored_info = self.restore_latest_valid_backup()
                if not restored_info.get("restored"):
                    # Corrupt with no valid backup: recreate clean DB and replay tombstones
                    self.db_path.unlink(missing_ok=True)

            conn = self._connect()
            try:
                self._init_schema(conn)
                replayed = self._replay_tombstones(conn)
                mem_count = conn.execute(
                    "SELECT COUNT(*) FROM memories WHERE deleted_at IS NULL"
                ).fetchone()[0]
                fts_count = conn.execute("SELECT COUNT(*) FROM memories_fts").fetchone()[0]
                rebuilt = 0
                if restored_info or mem_count != fts_count:
                    rebuilt = self.rebuild_index(conn)
                return {
                    "ok": True,
                    "restored": bool(restored_info and restored_info.get("restored")),
                    "tombstones_replayed": replayed,
                    "index_rebuilt": rebuilt,
                    "memories_count": mem_count,
                }
            finally:
                conn.close()

    def store(
        self,
        store: str,
        content: str,
        category: str | None = None,
        confirmed: bool = False,
        risk_level: str | None = None,
        source_id: str | None = None,
        status: str = "active",
        ttl_seconds: float | None = None,
    ) -> dict[str, Any]:
        """
        Store an entry in one of the 5 stores with mandatory safeguards.
        Idempotent via source_id or content_hash within the same store.
        """
        store_norm = (store or "").strip().lower()
        if store_norm not in VALID_STORES:
            return {"ok": False, "error": f"Invalid store '{store}'. Must be one of {VALID_STORES}."}

        # 1. Scrub secrets at ingress across ALL 5 stores
        scrubbed, had_secret = scrub_secrets((content or "").strip())
        if not scrubbed:
            return {"ok": False, "error": "Empty content."}
        # If the entire content was just a secret placeholder, refuse storage
        if had_secret and re.fullmatch(r"(\[REDACTED_[A-Z_]+\]|Bearer\s+\[REDACTED_TOKEN\]|\s)+", scrubbed):
            return {"ok": False, "error": "Refused to store sensitive credentials, card, or ID numbers."}

        # 2. Categories apply ONLY inside Explicit Memory
        effective_category = (category.strip().lower() if category else "general") if store_norm == "explicit" else None

        # 3. Action Memory safeguard: only user-confirmed successful actions;
        #    imported legacy actions use status="pending_review" with confirmed=False and are never auto-executed.
        effective_status = (status or "active").strip().lower()
        effective_risk = risk_level or ("destructive" if _is_destructive_action(scrubbed) else "safe")
        if store_norm == "action" and not confirmed and effective_status != "pending_review":
            return {"ok": False, "error": "Action memory requires confirmed=True."}

        now = time.time()
        content_hash = hashlib.sha256(scrubbed.encode("utf-8")).hexdigest()[:32]
        effective_source_id = (source_id or "").strip() or f"hash:{content_hash}"

        # 4. Session Memory stays ephemeral in RAM
        if store_norm == "session":
            with self._lock:
                entry_id = f"{store_norm[:3]}_{uuid.uuid4().hex[:12]}"
                entry = MemoryEntry(
                    id=entry_id,
                    store="session",
                    content=scrubbed,
                    category=None,
                    risk_level="safe",
                    confirmed=False,
                    status="active",
                    source_id=effective_source_id,
                    version=1,
                    created_at=now,
                    updated_at=now,
                )
                self._session_memory.append(entry)
            return {"ok": True, "id": entry_id, "store": "session", "scrubbed_secret": had_secret, "deduplicated": False}

        # 5. Persistent SQLite + FTS5 + vector embedding (store-scoped idempotency, dedup & tombstone guard)
        vec, emb_model, emb_dim = _compute_embedding_with_meta(scrubbed)
        with self._lock:
            conn = self._connect()
            try:
                tomb = conn.execute(
                    "SELECT id FROM tombstones WHERE source_id = ? OR content_hash = ? LIMIT 1",
                    (effective_source_id, content_hash),
                ).fetchone()
                if tomb:
                    return {
                        "ok": True,
                        "id": str(tomb["id"]),
                        "store": store_norm,
                        "tombstoned": True,
                        "deduplicated": True,
                        "scrubbed_secret": had_secret,
                    }

                existing = conn.execute(
                    """
                    SELECT id, category, risk_level, confirmed, status, version
                    FROM memories
                    WHERE deleted_at IS NULL AND store = ? AND (source_id = ? OR content_hash = ?)
                    LIMIT 1
                    """,
                    (store_norm, effective_source_id, content_hash),
                ).fetchone()
                if existing:
                    return {
                        "ok": True,
                        "id": str(existing["id"]),
                        "store": store_norm,
                        "category": existing["category"],
                        "risk_level": str(existing["risk_level"] or effective_risk),
                        "status": str(existing["status"] or effective_status),
                        "scrubbed_secret": had_secret,
                        "deduplicated": True,
                    }

                entry_id = f"{store_norm[:3]}_{uuid.uuid4().hex[:12]}"
                protected_cat = (effective_category or "").strip().lower() in {"explicit_fact", "project_decision", "decision"}
                expires_at = (
                    (now + float(ttl_seconds))
                    if (ttl_seconds is not None and store_norm not in {"explicit", "project"} and not protected_cat)
                    else None
                )
                conn.execute(
                    """
                    INSERT INTO memories(
                        id, store, category, content, embedding, embedding_model, embedding_dim,
                        source_id, content_hash, status, risk_level, confirmed, version, created_at, updated_at, deleted_at, expires_at
                    )
                    VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?, NULL, ?)
                    """,
                    (
                        entry_id,
                        store_norm,
                        effective_category,
                        scrubbed,
                        _pack_embedding(vec),
                        emb_model,
                        emb_dim,
                        effective_source_id,
                        content_hash,
                        effective_status,
                        effective_risk,
                        1 if confirmed else 0,
                        now,
                        now,
                        expires_at,
                    ),
                )
                conn.execute(
                    "INSERT INTO memories_fts(id, store, category, content) VALUES (?, ?, ?, ?)",
                    (entry_id, store_norm, effective_category or "", scrubbed),
                )
                # Index extracted keys for fast exact-key fact lookup
                key_tokens = {
                    t for t in re.findall(r"[a-z0-9_]{3,}", scrubbed.lower())
                    if t not in {"the", "and", "that", "this", "with", "from", "your", "have", "user", "assistant"}
                }
                if effective_category:
                    key_tokens.add(effective_category.lower())
                for k_tok in list(key_tokens)[:16]:
                    conn.execute(
                        "INSERT OR IGNORE INTO memory_keys(key, memory_id, store) VALUES (?, ?, ?)",
                        (k_tok, entry_id, store_norm),
                    )
                conn.commit()
            finally:
                conn.close()

        return {
            "ok": True,
            "id": entry_id,
            "store": store_norm,
            "category": effective_category,
            "risk_level": effective_risk,
            "status": effective_status,
            "embedding_model": emb_model,
            "embedding_dim": emb_dim,
            "scrubbed_secret": had_secret,
            "deduplicated": False,
        }

    def can_auto_execute(self, action_text: str, risk_level: str | None = None, confirmed: bool = True, status: str = "active") -> bool:
        """Destructive or unconfirmed/pending_review actions are NEVER automatically executed."""
        if not confirmed or (status or "").lower() == "pending_review":
            return False
        if (risk_level or "").lower() == "destructive":
            return False
        return not _is_destructive_action(action_text)

    def forget(self, mem_id: str | None = None, query: str | None = None, store: str | None = None) -> dict[str, Any]:
        """
        Zero-content tombstone deletion:
        - Wipes memory text & embedding immediately.
        - Keeps ONLY (id, deleted_at, version) in tombstones table & tombstones.jsonl.
        - Propagates deletion to DB, FTS5/vector index, and session memory.
        """
        now = time.time()
        target_ids: list[tuple[str, int]] = []

        # Also remove from ephemeral session memory if matching
        with self._lock:
            if mem_id or query:
                kept = deque(maxlen=40)
                q_low = (query or "").strip().lower()
                for item in self._session_memory:
                    if (mem_id and item.id == mem_id) or (q_low and q_low in item.content.lower()):
                        continue
                    kept.append(item)
                self._session_memory = kept

            conn = self._connect()
            try:
                if mem_id:
                    row = conn.execute("SELECT id, version, source_id, content_hash FROM memories WHERE id = ?", (mem_id,)).fetchone()
                    if row:
                        target_ids.append((str(row["id"]), int(row["version"]) + 1, row["source_id"], row["content_hash"]))
                elif query:
                    q_clean = re.sub(r"[^\w\s]", " ", query).strip()
                    if q_clean:
                        sql = "SELECT m.id, m.version, m.source_id, m.content_hash FROM memories m JOIN memories_fts f ON m.id = f.id WHERE memories_fts MATCH ?"
                        params: list[Any] = [" OR ".join(q_clean.split())]
                        if store and store.lower() in PERSISTENT_STORES:
                            sql += " AND m.store = ?"
                            params.append(store.lower())
                        rows = conn.execute(sql, params).fetchall()
                        for r in rows:
                            target_ids.append((str(r["id"]), int(r["version"]) + 1, r["source_id"], r["content_hash"]))

                deleted_ids = []
                pending_tombstones = []
                for tid, next_ver, src_id, chash in target_ids:
                    # 1. Wipe content & embedding immediately before deleting row
                    conn.execute(
                        "UPDATE memories SET content = '', embedding = NULL, category = NULL, deleted_at = ?, version = ? WHERE id = ?",
                        (now, next_ver, tid),
                    )
                    # 2. Remove from primary table & FTS5/vector index
                    conn.execute("DELETE FROM memories WHERE id = ?", (tid,))
                    conn.execute("DELETE FROM memories_fts WHERE id = ?", (tid,))
                    # 3. Record zero-content tombstone (id, deleted_at, version + optional source_id/content_hash)
                    conn.execute(
                        "INSERT OR REPLACE INTO tombstones(id, deleted_at, version, source_id, content_hash) VALUES (?, ?, ?, ?, ?)",
                        (tid, now, next_ver, src_id, chash),
                    )
                    pending_tombstones.append((tid, now, next_ver, src_id, chash))
                    deleted_ids.append(tid)

                conn.commit()
            finally:
                conn.close()

            for tid, ts_val, ver_val, s_id, ch_val in pending_tombstones:
                self._append_tombstone_log(tid, ts_val, ver_val, s_id, ch_val)

            backups_scrubbed = self._scrub_backups(deleted_ids, now)

        return {"ok": True, "deleted_count": len(deleted_ids), "deleted_ids": deleted_ids, "backups_scrubbed": backups_scrubbed}

    def recall(
        self,
        query: str,
        token_budget: int = 220,
        stores: list[str] | None = None,
    ) -> dict[str, Any]:
        """
        Hybrid recall (FTS5 + local 128-d cosine similarity + recency) across all 5 stores,
        strictly bounded within ~150-250 tokens.
        """
        budget = max(150, min(250, int(token_budget)))
        q = (query or "").strip()
        target_stores = [s.lower() for s in (stores or VALID_STORES) if s.lower() in VALID_STORES]
        q_vec_primary, q_model, q_dim = _compute_embedding_with_meta(q)
        q_vec_hash = q_vec_primary if q_dim == HASH_EMBEDDING_DIM else _compute_hash_embedding(q)
        q_terms = set(re.findall(r"[a-z0-9]+", q.lower()))

        candidates: list[MemoryEntry] = []

        # 1. Session Memory (ephemeral RAM)
        if "session" in target_stores:
            with self._lock:
                for item in self._session_memory:
                    if not q_terms:
                        sc = 0.5
                    else:
                        overlap = sum(1 for t in q_terms if t in item.content.lower())
                        item_vec = _compute_embedding(item.content, dim=q_dim)
                        sc = overlap * 1.5 + _cosine_similarity(q_vec_primary, item_vec) * 2.0
                    if sc > 0.1 or not q_terms:
                        candidates.append(MemoryEntry(**{**asdict(item), "score": round(sc, 4)}))

        # 2. Persistent SQLite stores (FTS5 + vector cosine)
        persistent_targets = [s for s in target_stores if s in PERSISTENT_STORES]
        if persistent_targets:
            with self._lock:
                conn = self._connect()
                try:
                    fts_scores: dict[str, float] = {}
                    if q_terms:
                        fts_query = " OR ".join(sorted(q_terms))
                        try:
                            fts_rows = conn.execute(
                                """
                                SELECT f.id, bm25(memories_fts) AS rank
                                FROM memories_fts f
                                JOIN memories m ON m.id = f.id
                                WHERE memories_fts MATCH ?
                                  AND m.deleted_at IS NULL
                                  AND COALESCE(m.status, 'active') NOT IN ('pending_review', 'failed', 'rejected')
                                  AND (m.store != 'action' OR m.confirmed = 1)
                                LIMIT 40
                                """,
                                (fts_query,),
                            ).fetchall()
                            for r in fts_rows:
                                # bm25 is negative (more negative = better match)
                                fts_scores[str(r["id"])] = max(0.1, -float(r["rank"]))
                        except Exception:
                            pass

                    placeholders = ",".join("?" for _ in persistent_targets)
                    rows = conn.execute(
                        f"""
                        SELECT id, store, category, content, embedding, embedding_model, embedding_dim,
                               source_id, status, risk_level, confirmed, version, created_at, updated_at
                        FROM memories
                        WHERE deleted_at IS NULL
                          AND store IN ({placeholders})
                          AND COALESCE(status, 'active') NOT IN ('pending_review', 'failed', 'rejected')
                          AND (store != 'action' OR confirmed = 1)
                        ORDER BY updated_at DESC
                        LIMIT 200
                        """,
                        persistent_targets,
                    ).fetchall()

                    key_hits: dict[str, int] = {}
                    if q_terms:
                        k_placeholders = ",".join("?" for _ in q_terms)
                        for kr in conn.execute(
                            f"SELECT memory_id, COUNT(*) AS hits FROM memory_keys WHERE key IN ({k_placeholders}) GROUP BY memory_id",
                            sorted(q_terms),
                        ).fetchall():
                            key_hits[str(kr["memory_id"])] = int(kr["hits"])

                    now = time.time()
                    for r in rows:
                        mid = str(r["id"])
                        vec = _unpack_embedding(r["embedding"])
                        row_model = str(r["embedding_model"] or HASH_MODEL_NAME)
                        row_dim = int(r["embedding_dim"] or (len(vec) if vec else HASH_EMBEDDING_DIM))
                        # Never compare 128-d hash vectors against 384-d ONNX vectors
                        if vec and row_model == q_model and row_dim == q_dim and len(vec) == q_dim:
                            cos = _cosine_similarity(q_vec_primary, vec)
                        else:
                            cos = 0.0
                        fts_boost = fts_scores.get(mid, 0.0) + (0.6 * key_hits.get(mid, 0))
                        age_hours = max(0.0, (now - float(r["updated_at"])) / 3600.0)
                        recency = 0.25 / (1.0 + age_hours / 24.0)
                        store_weight = 0.35 if r["store"] == "explicit" else (0.25 if r["store"] == "project" else 0.15)
                        total_score = (cos * 3.0) + (fts_boost * 1.5) + recency + store_weight
                        if not q_terms or total_score > 0.45:
                            candidates.append(
                                MemoryEntry(
                                    id=mid,
                                    store=str(r["store"]),
                                    content=str(r["content"]),
                                    category=r["category"],
                                    risk_level=str(r["risk_level"] or "safe"),
                                    confirmed=bool(r["confirmed"]),
                                    status=str(r["status"] or "active"),
                                    source_id=r["source_id"],
                                    embedding_model=str(r["embedding_model"] or HASH_MODEL_NAME),
                                    embedding_dim=row_dim,
                                    version=int(r["version"]),
                                    created_at=float(r["created_at"]),
                                    updated_at=float(r["updated_at"]),
                                    score=round(total_score, 4),
                                )
                            )
                finally:
                    conn.close()

        # Sort by relevance score descending
        candidates.sort(key=lambda e: e.score, reverse=True)

        # Pack strictly within the 150-250 token budget
        selected: list[dict[str, Any]] = []
        used_tokens = 0
        for item in candidates:
            tok = _estimate_tokens(item.content)
            if used_tokens + tok <= budget:
                selected.append(asdict(item))
                used_tokens += tok
            elif used_tokens == 0:
                # Truncate single oversized item so recall never returns empty if something matched
                max_words = max(12, int(budget / 1.3))
                clipped = " ".join(item.content.split()[:max_words])
                d = asdict(item)
                d["content"] = clipped
                selected.append(d)
                used_tokens += _estimate_tokens(clipped)
                break
            if used_tokens >= budget:
                break

        return {
            "ok": True,
            "query": q,
            "token_budget": budget,
            "tokens_used": used_tokens,
            "count": len(selected),
            "items": selected,
        }

    def list_memories(self, store: str | None = None, limit: int = 100) -> list[dict[str, Any]]:
        with self._lock:
            if store == "session":
                return [asdict(e) for e in list(self._session_memory)[:limit]]
            conn = self._connect()
            try:
                if store and store in PERSISTENT_STORES:
                    rows = conn.execute(
                        "SELECT id, store, category, content, status, risk_level, confirmed, version, created_at, updated_at, expires_at FROM memories WHERE deleted_at IS NULL AND store = ? ORDER BY updated_at DESC LIMIT ?",
                        (store, limit),
                    ).fetchall()
                else:
                    rows = conn.execute(
                        "SELECT id, store, category, content, status, risk_level, confirmed, version, created_at, updated_at, expires_at FROM memories WHERE deleted_at IS NULL ORDER BY updated_at DESC LIMIT ?",
                        (limit,),
                    ).fetchall()
                return [dict(r) for r in rows]
            finally:
                conn.close()

    def expire_temporary_memories(self, now: float | None = None) -> int:
        """Expire temporary items whose TTL elapsed; never expire explicit facts or project decisions."""
        ts = time.time() if now is None else float(now)
        with self._lock:
            conn = self._connect()
            try:
                rows = conn.execute(
                    """
                    SELECT id FROM memories
                    WHERE deleted_at IS NULL
                      AND expires_at IS NOT NULL
                      AND expires_at <= ?
                      AND store NOT IN ('explicit', 'project')
                      AND LOWER(COALESCE(category, '')) NOT IN ('explicit_fact', 'project_decision', 'decision')
                    """,
                    (ts,),
                ).fetchall()
                ids = [str(r["id"]) for r in rows]
                if not ids:
                    return 0
                placeholders = ",".join("?" for _ in ids)
                conn.execute(f"UPDATE memories SET deleted_at = ?, updated_at = ? WHERE id IN ({placeholders})", [ts, ts, *ids])
                conn.execute(f"DELETE FROM memories_fts WHERE id IN ({placeholders})", ids)
                conn.commit()
                return len(ids)
            finally:
                conn.close()

    def supersede_memory(self, old_id: str, new_content: str, category: str | None = None) -> dict[str, Any]:
        """Resolve conflicting memory by superseding old_id and storing the updated active entry."""
        with self._lock:
            conn = self._connect()
            try:
                row = conn.execute(
                    "SELECT store, category, risk_level, confirmed FROM memories WHERE id = ? AND deleted_at IS NULL",
                    (old_id,),
                ).fetchone()
                if not row:
                    return {"ok": False, "error": "Original memory not found"}
                now = time.time()
                conn.execute(
                    "UPDATE memories SET status = 'superseded', updated_at = ? WHERE id = ?",
                    (now, old_id),
                )
                conn.execute("DELETE FROM memories_fts WHERE id = ?", (old_id,))
                conn.commit()
            finally:
                conn.close()
        return self.store(
            store=row["store"],
            content=new_content,
            category=category or row["category"],
            confirmed=bool(row["confirmed"]),
            risk_level=row["risk_level"],
        )

    def summarize_memories(self, store: str | None = None, limit: int = 10) -> dict[str, Any]:
        """Return a concise summary of active (non-superseded) memories."""
        items = [
            m for m in self.list_memories(store=store, limit=limit)
            if str(m.get("status", "active")) == "active"
        ]
        summary_lines = [f"- [{m['store']}] {m['content'][:120]}" for m in items]
        return {
            "count": len(items),
            "summary": "\n".join(summary_lines),
            "items": items,
        }

    def health(self) -> dict[str, Any]:
        with self._lock:
            integrity_ok = self._check_db_integrity(self.db_path)
            conn = self._connect()
            try:
                counts = {}
                for s in PERSISTENT_STORES:
                    counts[s] = conn.execute(
                        "SELECT COUNT(*) FROM memories WHERE deleted_at IS NULL AND store = ?",
                        (s,),
                    ).fetchone()[0]
                counts["session"] = len(self._session_memory)
                tombstone_count = conn.execute("SELECT COUNT(*) FROM tombstones").fetchone()[0]
                fts_count = conn.execute("SELECT COUNT(*) FROM memories_fts").fetchone()[0]
            finally:
                conn.close()
            return {
                "ok": integrity_ok,
                "db_path": str(self.db_path),
                "integrity": "ok" if integrity_ok else "corrupt",
                "store_counts": counts,
                "fts_count": fts_count,
                "tombstone_count": tombstone_count,
                "backup_count": len(self._list_backups()),
                "embedding_model": ONNX_MODEL_NAME if _EMBEDDER.available else HASH_MODEL_NAME,
                "embedding_dim": ONNX_EMBEDDING_DIM if _EMBEDDER.available else HASH_EMBEDDING_DIM,
                "oci_sync_enabled": self.oci_sync_enabled,
                "mem0_hot_path": False,
            }


_SHARED_MANAGER: MemoryManager | None = None
_SHARED_LOCK = threading.Lock()


def get_memory_manager() -> MemoryManager:
    global _SHARED_MANAGER
    with _SHARED_LOCK:
        if _SHARED_MANAGER is None:
            _SHARED_MANAGER = MemoryManager()
        return _SHARED_MANAGER
