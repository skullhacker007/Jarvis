# JARVIS End-to-End System Logic & Architecture

This document maps every runtime layer of **JARVIS** from the native Windows Tauri shell down to the Python AI, voice, memory, tooling, and domain-agent backends.

---

## 1. Desktop Shell & Native Windows Runtime (Rust / Tauri v2)

* **Tauri v2 App Shell** (`src-tauri/src/lib.rs`, `src-tauri/src/main.rs`) — Native Windows WebView2 host (`Jarvis.exe`) managing IPC commands, Tokio async runtime, `reqwest` HTTP, DPAPI vault (`crypt32.dll`), ADB/mDNS phone discovery, and Windows kernel Job Objects (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`).
* **Desktop Intelligence & UIA** (`src-tauri/src/desktop_intel.rs`) — Multi-monitor enumeration, Windows Graphics Capture (WGC) with GDI fallback, Win32 UI Automation (`EnumChildWindows`) coordinate-free control targeting, and Windows Native OCR.
* **Permissions Policy Engine** (`src-tauri/src/permissions.rs`) — Evaluates `Allow` / `Ask` / `Deny` policy rules for desktop/system actions before execution.
* **Global Push-to-Talk Hotkey** (`src-tauri/src/hotkey_ptt.rs`) — Dedicated `handy-keys` listener thread registering `ctrl+shift+space` (overridable via `JARVIS_PTT_HOTKEY`) and emitting `jarvis://ptt-hotkey` for Hold-to-Talk and Tap-to-Toggle.
* **Receipt-Sequenced Clipboard Paste** (`src-tauri/src/paste_tx.rs`) — Delayed-render `CF_UNICODETEXT` clipboard transfer via a hidden `HWND_MESSAGE` window, `Ctrl+V` injection, `WM_RENDERFORMAT` read-receipt waiting, and original clipboard restoration guarded by `GetClipboardSequenceNumber`.
* **Native Swarm Coordinator** (`src-tauri/src/swarm.rs`) — Rust-side SQLite-backed multi-agent task dispatch, department/agent seeding, health probing, and coordination.

---

## 2. Frontend UI & Client Modules (Vanilla JS / ES Modules / WebView2)

* **Main HUD & Controller** (`src/index.html`, `src/main.js`, `src/styles.css`) — Central holographic HUD, Promise-locked `processDirective`, `stopAllSpokenAudio()` instant barge-in, IP-based weather/telemetry, and Page Visibility frame throttling.
* **Tauri IPC & Auth Bridge** (`src/modules/tauriBridge.js`) — Wraps Tauri `invoke` calls, `authFetch`, `withWsAuth`, and `escapeHtml` between the HUD and Rust/Python backends.
* **AI & Voice Pipeline Controllers** (`src/modules/ai.js`, `src/modules/voicePipeline.js`) — Manages streaming LLM turns, `VoicePipelineController` state machine, WebSocket audio/control on `:5008`, and local Kokoro TTS playback on `:5000`.
* **Agent Ring & Swarm UI** (`src/modules/agentRing.js`, `src/modules/agentSwarm.js`) — Visualizes active subagents, department rosters, and swarm execution state.
* **Planner, Dialer, Notifications, Telemetry, Soundscape, Legal Workflow UI** (`src/modules/planner.js`, `src/modules/dialer.js`, `src/modules/notifications.js`, `src/modules/telemetry.js`, `src/modules/soundscape.js`, `src/modules/tirupatiWorkflow.js`) — Chained task UI, ADB phone dialer/QR sync, mirrored alerts, live CPU/RAM/GPU/network stats, audio cues, and Tirupati court update workflow controls.
* **On-Device Vision (MediaPipe)** (`@mediapipe/tasks-vision`, `src/vendor/mediapipe/models/`) — Local `efficientdet_lite0.tflite`, `efficientnet_lite0.tflite`, and `holistic_landmarker.task` object/pose detection.

---

## 3. Voice Pipeline, STT & TTS

* **Pipecat Full-Duplex Voice Agent** (`voice/pipecat_voice_agent.py`) — Bidirectional streaming audio, VAD, interruption handling, and system audio ducking (`set_system_ducking`).
* **Audio Enhancement & Device Binding** (`voice/audio_enhancer.py`, `voice/audio_device_binding.py`) — WebRTC AEC3 (`pyaec`) echo cancellation + RNNoise suppression on 16 kHz mono PCM, bound to Windows audio devices.
* **Speaker Verification** (`voice/ecapa_verifier.py`) — 192-d SpeechBrain ECAPA-TDNN speaker embeddings with anti-spoofing liveness checks.
* **Speech-to-Text (STT)** — Primary: Deepgram Flux streaming STT; Fallback: Faster-Whisper / Web Speech local transcription.
* **Text-to-Speech (TTS)** (`scripts/neural_tts_service.py`, `voice/tts_piper.py`, `voice/text_postprocess.py`) — Primary: Cartesia Sonic (~90 ms); Fallback: local Kokoro-82M ONNX HTTP service (`http://127.0.0.1:5000`) and Piper TTS with spoken-text normalization.
* **Voice Mode Router** (`voice/mode_router.py`) — Fast deterministic local router (`command` vs `discussion` modes, defaulting to `discussion`), handling greetings/stop/time/simple launches without LLM calls and logging to `data/logs/voice_mode_router.jsonl`.

---

## 4. Core AI, Routing, Planning & Security Logic (Python)

* **Unified AI Router & Dynamic Model Selector** (`core/llm_client.py`, `core/model_selector.py`) — HTTP/WS server on `http://127.0.0.1:5008` providing `/health`, `/probe`, `/models`, `/route_mode`, `/chat`, `/chat/stream`, `/memory/*`, and `/swarm/*`. Discovers and probes OpenAI-compatible provider catalogs (Groq, Google, FreeModel, optional ExpLabs/CoArena) with automatic P1–P10 failover.
* **Local-First Router** (`core/local_router.py`) — Routes LLM (Ollama), STT (Faster-Whisper), and TTS (Kokoro -> Piper) locally by default when `LOCAL_FIRST_MODE` is active, gating cloud fallback behind explicit flags.
* **Speculative Preemptive Engine** (`core/speculative.py`) — Drafts responses on >350 ms interim speech pauses and promotes or discards prefixes to cut 200–450 ms from TTFA.
* **Autonomous Task Planner** (`core/task_planner.py`) — Decomposes compound requests into dependency-sequenced steps with compensatory rollback on failure.
* **Swarm Engine** (`core/swarm_engine.py`) — SQLite-backed (`data/swarm_state.db`) multi-agent orchestration, department/agent management, and parallel subtask execution.
* **Context, Persona & Telemetry** (`core/context.py`, `core/persona.py`, `core/telemetry.py`, `core/reliability.py`) — Dynamic timezone/hardware context injection, Socratic persona rules, TTFA/service health profiling, and reliability/circuit-breaker helpers.
* **Security, Auth & Permissions** (`core/local_auth.py`, `core/url_safety.py`, `core/permissions.py`) — Per-session local API token (`data/cache/.local_token`), SSRF/URL validation, and Python-side permission checks alongside Windows DPAPI (`data/vault.enc`).

---

## 5. Memory, RAG & Knowledge Graph

* **Central Memory Manager** (`memory/memory_manager.py`) — SQLite (`data/jarvis_memory.db` with FTS5 + 128-d hash / 384-d ONNX embeddings) across 5 stores (`explicit`, `conversation`, `project`, `action`, `session`) with secret scrubbing and rolling backups in `data/backups/`.
* **Hybrid RAG Engine** (`memory/rag_engine.py`) — LlamaIndex + PostgreSQL `pgvector` (when configured) with local BM25/TF-IDF saturation reranking and strict citations.
* **Local Knowledge Graph Engine** (`memory/knowledge_graph.py`) — Zero-LLM entity/section extraction (`EXTRACTED` / `INFERRED`), 1-hop RAG query expansion, and Graphify `graphify-out/graph.json` symbol/path queries.
* **Offline Sync Queue & Postgres Adapter** (`memory/sync_queue.py`, `memory/db_postgres.py`) — JSONL write-ahead log (`data/cache/offline_sync_queue.jsonl`, `memory_outbox.jsonl`) and optional PostgreSQL synchronization.

---

## 6. Tools, Automation & Code Intelligence

* **Web Research Tool** (`tools/web_search.py`) — Tavily Search API with URL citations and TTL caching, failing over to DuckDuckGo.
* **Playwright Browser Controller** (`tools/playwright_browser.py`) — Persistent Chromium automation exposed over local HTTP on `http://127.0.0.1:5006`.
* **Developer & Graphify Toolkit** (`tools/dev_tools.py`) — Git status/diff, `.venv`/uv/Node/Cargo health checks, port probes, test runner, and `graph_stats` / `graph_explain` / `graph_path` / `graph_update`.
* **Phone Sync & ADB** (`tools/platform-tools/`, `tools/pair_qr.bat`) — 37×37 QR pairing, mDNS (`_adb._tcp`, `_adb-tls-connect._tcp`) wireless/USB discovery, calls, and mirrored notifications.
* **Graphify Codebase Graph** (`graphify-out/`) — Tree-sitter AST graph of the repository (3,219 nodes, 7,119 edges, 151 communities across 139 indexed files) + `.agents/rules/graphify.md` & `.agents/workflows/graphify.md`.

---

## 7. Domain Agents & Dynamic Skills

* **Skills Registry** (`core/skills_registry.py`) — Hot-loads JSON trigger macros from `skills/` without recompiling `Jarvis.exe`.
* **Installed JSON Skills** (`skills/`) — `build_jarvis_exe.json`, `developer_workspace.json`, `dev_terminal.json`, `git_status_check.json`, `run_tests_suite.json`, `system_diagnostics.json`.
* **Legal Department Agents** (`agents/legal/`) — High Court Case (`LEG-01`, `high_court_case.py`), Tirupati Court Case (`LEG-02`, `tirupati_court_case.py`), Company Policies (`LEG-03`, `company_policies.py`), plus Playwright court scrapers (`high_court_update.py`, `tpty_court_update.py`) and SQLite DB handlers (`high_court_case_db.py`, `tpty_court_update_db.py`) backed by `JarvisDB/AgentMode/agents/legal/`.
* **BizDev Department Agents** (`agents/bizdev/`) — Job Scout (`BIZ-01`, `job_scout.py`), Company Project Manager (`BIZ-02`, `project_manager.py`), and Freelance Scout (`BIZ-03`, `freelance_scout.py`) inheriting from `agents/bizdev/base.py`.
