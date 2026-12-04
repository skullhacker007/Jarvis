# Phase 6 Cleanup Audit (Disabled First — Removal Requires Approval)

| Component | Current Usage | Action Taken | Removal Candidate? |
| :--- | :--- | :--- | :--- |
| **Speculative Engine (`core/speculative.py`)** | Not imported in production runtime (`core/`, `voice/`, `tools/`); only tested in `tests/test_core.py`. | Disabled by default (`Config.ENABLE_SPECULATIVE = False`). | Yes — safe to remove after approval & updating `test_core.py`. |
| **pgvector (`memory/db_postgres.py`)** | Opt-in remote PostgreSQL sync; inactive unless `PG_HOST` + `JARVIS_OCI_MEMORY_SYNC=1`. | Disabled by default (`Config.ENABLE_PGVECTOR = False`). | Yes — if local SQLite remains sole store. |
| **LlamaIndex (`memory/rag_engine.py`)** | Optional `PGVectorStore` / `SimpleDirectoryReader` path in `rag_engine.py`. | Disabled by default (`Config.ENABLE_LLAMAINDEX = False`). | Yes — local BM25/FTS5 + hash/ONNX embeddings work offline. |
| **MediaPipe (`src/vendor/mediapipe`, `src/main.js`)** | Called in `src/main.js` (`initMediaPipe()`) for webcam holistic/object overlay. | Disabled by default (`Config.ENABLE_MEDIAPIPE = False`). | Only if webcam vision overlay is not needed. |
| **ExpLabs / CoArena (`core/model_selector.py`, `core/swarm_engine.py`)** | Omitted unless API keys are configured. | Disabled by default (`Config.ENABLE_EXPLABS_COARENA = False`). | Yes — if only local Ollama + Groq/FreeModel are used. |
