# Changelog

## 2026-12-10
- Removed unused Speculative Turn Agent hooks (`src/main.js`, `src-tauri/src/lib.rs`, `core/llm_client.py`, `JARVISFLOW.md`) and dead LlamaIndex branch (`memory/rag_engine.py`).
- Hardened `voice/ecapa_verifier.py` with `require_enrolled` / `JARVIS_ECAPA_STRICT` fail-closed support and `0.0` unenrolled confidence.
- Synced `requirements.txt`, `requirements-core.txt`, `requirements-voice.txt`, and `requirements.lock` with `.venv`.
- Consolidated markdown documentation, fixed relative paths and `package.json` name (`jarvis-desktop`), standardized legal agent specs, added `docs/adr/`, `LICENSE`, `SECURITY.md`, and `CONTRIBUTING.md`.
