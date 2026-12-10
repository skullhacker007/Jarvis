# ADR-002: Removal of Unused Speculative, pgvector, LlamaIndex, and ExpLabs Paths

- **Date:** 2026-12-10
- **Status:** Accepted

## Context
`core/speculative.py` and `memory/db_postgres.py` were absent from the repository, `memory/rag_engine.py` contained an unreachable LlamaIndex cloud branch, and ExpLabs/CoArena was not present in `core/`.

## Decision
Remove all legacy Speculative hooks (`src/main.js`, `src-tauri/src/lib.rs`, `core/llm_client.py`, `JARVISFLOW.md`), remove the dead LlamaIndex branch in `memory/rag_engine.py`, exclude `llama-index-*` and `pgvector` from `requirements*.txt` / `requirements.lock`, and standardize on local SQLite + FTS5 + BM25/TF-IDF + Knowledge Graph.
