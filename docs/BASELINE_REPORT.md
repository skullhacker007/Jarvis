# JARVIS Refactor — Phase 0 Baseline Report (Snapshot as of 2026-12-04)

> **Historical Snapshot:** Captured on `2026-12-04`. For current cleanup decisions, see [`docs/PHASE6_CLEANUP_AUDIT.md`](PHASE6_CLEANUP_AUDIT.md).

**Date:** 2026-12-04  
**Git Backup Branch:** `backup/pre-refactor` @ `0b2dd56` (`master`)  
**Phase 0 Branch:** `refactor/phase-0-baseline`

---

## 1. Hardware, OS & Runtime Versions

| Item | Value |
| :--- | :--- |
| **OS** | Microsoft Windows 10 Pro (`10.0.19045`) |
| **CPU** | Intel Core i7-8700B @ 3.20GHz (6 cores / 12 threads) |
| **RAM** | 63.85 GB |
| **GPU** | Intel UHD Graphics 630 (no discrete CUDA GPU) |
| **Python (`.venv`)** | `3.14.2` (global `3.15.0`) |
| **Rust / Cargo** | `rustc 1.96.1`, `cargo 1.96.1` |
| **Node / npm** | `v24.22.0` / `11.19.1` |
| **Ollama** | `0.40.21` (models: `llama3.2:3b`, `qwen3.6:35b-a3b`) |

### Key Python & JS/Rust Dependencies
- **Python (`.venv`):** `pydantic 2.14.4`, `pipecat-ai 1.17.0`, `kokoro-onnx 0.6.1`, `piper-tts 1.8.0`, `faster-whisper 1.2.1`, `torch 2.15.0`, `onnxruntime 1.32.0`, `llama-index 0.14.26`, `pgvector 0.5.1`, `playwright 1.65.2`, `tavily-python 0.8.5`, `psutil 7.2.2`, `speechbrain 1.1.2`, `sounddevice 0.5.6`, `pyaec 1.0.1`, `httpx 0.28.1`, `openai 3.60.0`
- **Node (`package.json`):** `@tauri-apps/cli ^2`, `@mediapipe/tasks-vision ^1.2.3`
- **Rust (`src-tauri/Cargo.toml`):** `tauri 2`, `reqwest 0.12`, `tokio 1`, `sysinfo 0.33`, `rusqlite 0.32` (bundled), `windows 0.58`

---

## 2. Feature Status Matrix

| Feature / Component | Status | Notes / Evidence |
| :--- | :--- | :--- |
| **Core LLM Router & Context (`core/llm_client.py`, `model_selector.py`, `context.py`)** | `working` | Covered by `tests/test_core.py` (all passing). |
| **Memory Manager & SQLite (`memory/memory_manager.py`)** | `working` | Covered by `tests/test_memory.py`, `tests/test_memory_manager.py` (all passing). |
| **Security Helpers (`core/local_auth.py`, `core/url_safety.py`, `skills_registry.py`)** | `partial` | Unit tests pass in `tests/test_security_and_regressions.py`; Rust `permissions.rs` & full approval lifecycle still need Phase 1 hardening. |
| **Browser Automation (`tools/playwright_browser.py`, port 5006)** | `partial` | Imports `core.local_auth`, but parses `PORT = int(sys.argv[1])` at import time (crashes if imported under another runner's `argv`). |
| **Voice Pipeline Controller (`src/modules/` JS)** | `working` | `tests/test_voice_pipeline_controller.mjs` (10 scenarios) & `test_jarvis_brain.mjs` pass. |
| **Voice Pipeline E2E (`tests/test_voice_pipeline_e2e.py`)** | `broken` | Fails on `http://127.0.0.1:5091/v1/audio/ack` with `HTTP Error 401: Unauthorized` (test lacks auth token). |
| **Local TTS (Piper & Kokoro)** | `working` | Both `models/piper/en_GB-alan-medium.onnx` and Kokoro (`models/kokoro/kokoro-v0_19.onnx` in active runtime; `kokoro-v1.0.int8.onnx` tested in snapshot) load & synthesize locally. |
| **Local STT (Faster-Whisper)** | `untested` | Package installed (`1.2.1`), but `base.en` model is not cached locally (`local_files_only=True` failed). |
| **Local LLM (Ollama)** | `working` | `ollama 0.40.21` running with `llama3.2:3b` and `qwen3.6:35b-a3b`. |
| **Rust / Tauri Backend (`src-tauri/`)** | `partial` | `cargo test --no-run` compiles cleanly (0.70s), but `cargo test` fails at runtime (`0xc0000139 STATUS_ENTRYPOINT_NOT_FOUND`). `Jarvis.exe` exists. |
| **Legal & BizDev Workflows** | `working` | `test_legal_agents.py`, `test_high_court_workflow.py`, `test_tpty_court_update*.py`, `test_bizdev_agents.py` pass (1 live Sheets test skipped). |
| **Speculative Engine / pgvector / LlamaIndex / MediaPipe** | `untested` | Present in repo; usage & necessity to be audited in Phase 6. |

---

## 3. Baseline Test Results

- **Python `unittest` (`.\.venv\Scripts\python.exe -m unittest discover -s tests -v`):**  
  **86 tests run: 85 passed, 1 skipped** (`test_live_sheets_round_trip_uses_separate_test_spreadsheet`, requires `GOOGLE_SHEETS_TEST_ID`). Includes new `tests/test_smoke_baseline.py` (3 smoke tests).
- **Node tests (`node --test tests/test_jarvis_brain.mjs tests/test_voice_pipeline_controller.mjs`):**  
  **2/2 passed** (362 ms).
- **Standalone E2E (`.\.venv\Scripts\python.exe tests/test_voice_pipeline_e2e.py`):**  
  **Failed** (`HTTP Error 401: Unauthorized` on `127.0.0.1:5091/v1/audio/ack`).
- **Rust (`cd src-tauri && cargo test`):**  
  **Compiles cleanly**, runtime **failed** (`exit code 0xc0000139`, `STATUS_ENTRYPOINT_NOT_FOUND`).

---

## 4. Baseline Performance & Resource Measurements

| Metric | Measured Value | Notes |
| :--- | :--- | :--- |
| **System RAM (idle)** | `16.09 GB / 63.85 GB` (`25.2%`) | Measured via `psutil.virtual_memory()` |
| **System CPU (idle)** | `14.0%` | 0.5s sample via `psutil.cpu_percent()` |
| **Local LLM (`ollama llama3.2:3b`)** | `5449.5 ms` | Single non-streaming `api/generate` call (includes cold load) |
| **Local TTS (Piper `en_GB-alan-medium`)** | Load `643.9 ms` / Synth `122.0 ms` | Short sentence synthesis |
| **Local TTS (Kokoro `v1.0.int8`)** | Load `1333.2 ms` / Synth `4863.8 ms` | Short sentence synthesis on CPU |
| **Local STT (Faster-Whisper `base.en`)** | `N/A (not cached)` | Needs local model cache in Phase 3 |
