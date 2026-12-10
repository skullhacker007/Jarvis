# Phase 6 Cleanup Audit & Decision Log

**Last Reviewed:** 2026-12-10

| Component | Current Usage | Action Taken | Decision | Decided By | Date |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Speculative Engine (`core/speculative.py`)** | Module absent; legacy hooks in `src/main.js`, `lib.rs`, `llm_client.py`, `JARVISFLOW.md`. | Removed legacy hooks & doc references. | **Removed** | User | 2026-12-10 |
| **pgvector (`memory/db_postgres.py`)** | Module absent; local SQLite is the sole store. | Removed doc references & excluded from `requirements*.txt`. | **Removed** | User | 2026-12-10 |
| **LlamaIndex (`memory/rag_engine.py`)** | Dead cloud branch in `rag_engine.py`; local BM25/FTS5 + KG used instead. | Removed dead branch & excluded from `requirements*.txt`. | **Removed** | User | 2026-12-10 |
| **ExpLabs / CoArena** | Not present in `core/model_selector.py` or `core/swarm_engine.py`. | Removed stale audit reference. | **Removed** | User | 2026-12-10 |
| **MediaPipe (`src/vendor/mediapipe`, `src/main.js`)** | Actively used by `initMediaPipe()` & `GestureControlEngine` (`ENABLE_MEDIAPIPE = true`). | Kept enabled as active webcam vision/gesture feature. | **Kept Active** | User | 2026-12-10 |
