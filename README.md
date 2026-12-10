# JARVIS

[![Tauri v2](https://img.shields.io/badge/Tauri-v2.0-blue.svg)](https://tauri.app/)
[![Rust](https://img.shields.io/badge/Rust-Edition%202024-orange.svg)](https://www.rust-lang.org/)
[![Kokoro-82M](https://img.shields.io/badge/TTS-Kokoro--82M%20ONNX-FF6F00.svg)](https://github.com/hexgrad/kokoro)
[![Windows](https://img.shields.io/badge/OS-Windows%2011%20%2F%2010-0078D6.svg)](https://microsoft.com/windows)

**JARVIS** (Just A Rather Very Intelligent System) is an autonomous, real-time AI desktop assistant for Windows. Built on a **Tauri v2 + Rust** native shell, a **WebView2 holographic HUD**, and a **Python AI/Voice/Memory backend**, it discovers and ranks AI models dynamically from configured provider catalogs, runs full-duplex local neural voice pipelines, persists long-term SQLite memory and knowledge graphs, and automates desktop UIs, browsers, and domain workflows.

---

## ⚡ 1. Architecture Overview

For the full component matrix, pipeline flows, and active/fallback stack details, see [`LOGIC.md`](LOGIC.md). Key layers:

- **Desktop Shell & Safety (`src-tauri/`)**: Tauri v2 + Rust (Edition 2024), WGC/GDI capture, Win32 UIA, Native OCR, `control_bus.rs`, `safety.rs` (delete/format/memory-clear guards), `permissions.rs` (`Allow`/`Ask`/`Deny`), and Windows DPAPI (user/machine-scoped) vault (`data/vault.enc`).
- **Holographic HUD (`src/`)**: Vanilla HTML5/CSS3/ES Modules in WebView2, dual System/Agent Mode, MediaPipe Tasks Vision (`src/vendor/mediapipe/`), and Web Audio soundscape.
- **Voice, AI, Memory & Tools (`core/`, `voice/`, `memory/`, `tools/`, `agents/`)**: Pipecat + Silero VAD + `openWakeWord` (`hey_jarvis`), `pyaec` AEC3, ECAPA-TDNN speaker verification (fail-closed for sensitive actions when `require_enrolled=True`), Faster-Whisper/Moonshine STT (local STT requires cached `base.en` weights), Kokoro-82M (`kokoro-v0_19.onnx` on `:5000`) with Piper/SAPI5 fallbacks, dynamic LLM discovery (Groq, Google, FreeModel) + local Ollama (`core/local_router.py`), SQLite FTS5 + 128-d lightweight hashed vectors, Playwright (`:5006`), Tavily/DuckDuckGo, and 11-department / 33-agent swarm (`:5008`).

---

## 🖥️ 2. HUD Pages, Panels & Overlays (`src/index.html`)

The WebView2 HUD is organized into two primary modes, persistent telemetry decks, and interactive modals:

* **Top-Center Mode Switcher**: Toggles between **System Mode** (Blue holographic theme) and **Agent Mode** (Red orbital theme).
* **System Mode Stage (`#ironman-stage-container`)**: 16:9 Arc Reactor centerpiece with rotating rotor, 10 copper coils, plasma core, holographic projection, invisible center drop-zone, and **Expanded Center Panel Dock (`#center-panel-dock`)** for dragging any side panel into focus.
* **Agent Mode Stage (`#agent-mode-stage`)**: Voice Assistant Ring (`agentRing.js`) + **Radial Swarm Topology (`#agent-swarm-hud`, `agentSwarm.js`)** visualizing all 11 departments, 33 AI agents, live skills, integrations, MCP servers/tools, and workspace resources.
* **Left Master Deck**:
  * **Date/Time & Weather HUD**: Live host timezone (`core/context.py`) + dynamic IP geolocation (`ipapi.co` / `ipwho.is` / `get.geojs.io`) and Open-Meteo weather.
  * **Holistic Biometric Sensor Panel (`#holistic-gesture-panel`)**: 3-tab viewport (`SYS` Windows PowerShell Console, `OBJ` MediaPipe object detection/classification, `HOLISTIC` MediaPipe Holistic Landmarker & webcam gesture PC control) with `1X` / `2X` / `RESET` zoom and `ON`/`OFF` toggle.
  * **Hardware Telemetry Cluster**: Live CPU, RAM, Network I/O, and GPU gauges (`telemetry.js` + `sysinfo`).
* **Right Side Deck**:
  * **Neural Network Canvas & AI Telemetry Grid**: Live model activity and architecture metrics.
  * **Token Activity Panel**: 8×32 (256-slot) live token matrix with `Cumulative` / `Daily` / `Weekly` tabs and 4-column KV & decoding telemetry.
  * **Available AI Models & Auto-Failover Roster**: Live ranked P1–P10 model list with latency and status.
* **Floating Visor Input Pill & App Dock**: Compact STT mic / text command bar (`#visor-command-form`) + bottom launchers for **Phone** (Wi-Fi ADB), **Mail** (Outlook), **Message** (WhatsApp), **Music** (Spotify), and **Unified Globe** (Web Search, Screen Vision, System Actions).
* **Modals & Overlays**:
  * **Holographic Phone Dialer (`#phone-dialer-overlay`)** & **Universal Phone Uplink / QR Sync (`#phone-sync-overlay`)**
  * **Smart AI Clipboard History (`#clipboard-history-modal`)**
  * **Persistent Vector Memory (`#memory-history-modal`)**
  * **Semantic Local File Search (`#file-search-modal`)**
  * **P2P Local AirDrop Dropzone** & **Visual Element Grounding Reticle**
  * **HUD Notification Toasts (`#hud-toast-container`)** & **Legal Court Workflow Tables** (`TptyCourtTableUI`, `HighCourtTableUI` in `src/modules/tirupatiWorkflow.js`)

---

## 🧠 3. Core Architectural Pillars

### 1. Dynamic Model Selection & Temporal Context
Configured provider catalogs (`GROQ`, `GOOGLE`, `FREEMODEL`) are discovered at runtime by `core/model_selector.py`. Candidates are probed and evaluated using availability, measured latency/throughput, capability metadata, and task fit—no model ID is pinned in code. `TemporalContext` (`core/context.py`) injects live host timezone and hardware metrics on every turn.

### 2. Real-Time Voice Engine, Audio Enhancement & ECAPA-TDNN
* **Anti-Collision Arbiter & Ducking**: Promise-locked `processDirective` (`src/main.js`) prevents overlapping speech, `stopAllSpokenAudio()` enables instant barge-in, and `set_system_ducking` ducks background PC audio during listening/speaking.
* **Acoustic Echo Cancellation & Speaker ID**: `AudioEnhancer` (`voice/audio_enhancer.py`) cancels far-end TTS playback echoes via `pyaec`, while `EcapaSpeakerVerifier` (`voice/ecapa_verifier.py`) authenticates sensitive commands with 192-d SpeechBrain embeddings.
* **Local Neural TTS & STT**: Kokoro-82M (`scripts/neural_tts_service.py` on `:5000`) with Piper ONNX (`voice/tts_piper.py`) and Windows SAPI5 fallback; Faster-Whisper / Moonshine / Web Speech API for STT.

### 3. Windows DPAPI Vault, Safety Guards & Kernel Process Lifecycle
* **DPAPI Key Vault**: Interfaces with `crypt32.dll` (`CryptProtectData` / `CryptUnprotectData`) to encrypt secrets at rest in `data/vault.enc`.
* **Kernel Job Object Binding**: Binds child workers (`neural_tts_service.py`, `playwright_browser.py`, `llm_client.py`) to Windows kernel Job Objects (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) for zero orphan processes on exit.
* **Safety & Permissions**: `src-tauri/src/safety.rs` permanently blocks destructive delete/format/memory-clear commands and obfuscated shell payloads, while `permissions.rs` enforces `Allow` / `Ask` / `Deny` rules.

### 4. Local Long-Term Memory, Hybrid RAG & Knowledge Graph
* **SQLite Memory Manager (`memory/memory_manager.py`)**: 5-store SQLite database (`data/jarvis_memory.db`) with FTS5 full-text search and 128-d hash embeddings, backed by a JSONL write-ahead log (`memory/sync_queue.py`).
* **Hybrid RAG & Graphify**: `memory/rag_engine.py` and `memory/knowledge_graph.py` combine BM25/TF-IDF reranking with 1-hop entity expansion and `graphify-out/graph.json` codebase queries.

### 5. Desktop Intelligence, Phone Radar & Gesture Control
* **Desktop Intel (`src-tauri/src/desktop_intel.rs`)**: Multi-monitor WGC/GDI screen capture, Win32 UIA (`EnumChildWindows`), Windows Native OCR, and receipt-sequenced delayed-render clipboard paste (`paste_tx.rs`).
* **Dynamic Phone Sync Radar**: Discovers Android devices dynamically via USB ADB (`tools/platform-tools/adb.exe`) and mDNS (`_adb._tcp`, `_adb-tls-connect._tcp`) with 37×37 QR pairing and user-managed `data/telephone_directory.json`.

---

## 📁 Project Structure

```text
Jarvis/
├── Jarvis.exe                      # Production Windows executable
├── Run_Jarvis.bat                  # Desktop application launcher
├── package.json                    # Project config, MediaPipe dep & Tauri build scripts
├── requirements.txt                # Python dependencies
├── config.py                       # Central config, DPAPI vault & .env.local loader
├── .env.example                    # Template for provider keys & optional integrations
├── README.md                       # Master system documentation
├── CLAUDE.md                       # AI coding assistant project guide
├── AGENTS.md                       # Multi-agent orchestration & build/verification rules
├── LOGIC.md                        # Technical architecture & pipeline notes
├── JARVISFLOW.md                   # End-to-end runtime data & control flow
├── SKILLS.md                       # Action taxonomy, skill registry & tool definitions
├── FUTUREPLAN.md                   # Future architecture & roadmap notes
├── check_local_voice.py            # Local voice stack diagnostic script
├── check_oneai_auth.py             # Auth check helper
├── pick_jarvis_voice.py            # Voice selection helper
├── test_voice_apis.py              # Voice API connectivity diagnostic
│
├── agents/                         # Domain & Department Agent Implementations
│   ├── bizdev/                     # BizDev agents (BIZ-01..03: job_scout, project_manager, freelance_scout)
│   └── legal/                      # Legal agents (LEG-01..03), court update scrapers & SQLite DB handlers
│
├── core/                           # Python Intelligence, Routing & Security Engines
│   ├── context.py                  # Dynamic live timezone & hardware context injector
│   ├── llm_client.py               # Unified AI router HTTP/WS server (port 5008) & provider discovery
│   ├── local_auth.py               # Per-session local HTTP/WS token authentication
│   ├── local_router.py             # Local-first router (Ollama, Faster-Whisper, Kokoro -> Piper)
│   ├── model_selector.py           # Dynamic runtime model probing & P1-P10 ranking
│   ├── permissions.py              # Python-side tool & action permission checks
│   ├── persona.py                  # Socratic debate & conversational persona
│   ├── reliability.py              # Reliability & circuit-breaker helpers
│   ├── skills_registry.py          # Dynamic skill loader & macro registry
│   ├── swarm_engine.py             # SQLite-backed 11-dept / 33-agent swarm orchestration
│   ├── task_planner.py             # Autonomous multi-step compound action planner
│   ├── telemetry.py                # Millisecond TTFA & component health diagnostics
│   └── url_safety.py               # URL & SSRF validation
│
├── voice/                          # Real-Time Audio, Routing & Speaker Verification Pipeline
│   ├── audio_device_binding.py     # Windows microphone & speaker hardware capture
│   ├── audio_enhancer.py           # WebRTC AEC3 (pyaec) & RNNoise enhancement
│   ├── ecapa_verifier.py           # SpeechBrain ECAPA-TDNN speaker verification
│   ├── mode_router.py              # Fast deterministic command/discussion voice mode router
│   ├── pipecat_voice_agent.py      # Pipecat full-duplex voice agent (Silero VAD + openWakeWord)
│   ├── text_postprocess.py         # Spoken-text normalization & TTS post-processing
│   └── tts_piper.py                # Local offline Piper / Kokoro TTS failover
│
├── memory/                         # Local SQLite Memory, Knowledge Graph & RAG
│   ├── knowledge_graph.py          # Zero-LLM entity graph & Graphify query engine
│   ├── memory_manager.py           # Central SQLite memory (FTS5 + 128-d embeddings) across 5 stores
│   ├── rag_engine.py               # Hybrid RAG retrieval with BM25/TF-IDF & citations
│   └── sync_queue.py               # JSONL write-ahead offline sync queue
│
├── tools/                          # External Integrations & Tooling
│   ├── web_search.py               # Tavily real-time research with DuckDuckGo fallback
│   ├── dev_tools.py                # Git, venv/uv/Node/Cargo doctor, test runner & Graphify tools
│   ├── playwright_browser.py       # Persistent Chromium Playwright controller (port 5006)
│   ├── platform-tools/             # Android ADB binaries (gitignored; download locally)
│   └── pair_qr.bat                 # Wireless ADB pairing script
│
├── skills/                         # Dynamic user-extensible JSON skill macros
│   ├── build_jarvis_exe.json       # Rebuild Jarvis Windows executable
│   ├── developer_workspace.json    # Dev layout macro (VS Code + Chrome split)
│   ├── dev_terminal.json           # Open Windows Terminal in project root
│   ├── git_status_check.json       # Inspect git status & diff summary
│   ├── run_tests_suite.json        # Run automated unit tests
│   └── system_diagnostics.json     # Full hardware telemetry report macro
│
├── models/                         # Local Neural Models (gitignored; download locally)
│   ├── kokoro/                     # Kokoro-82M ONNX (`kokoro-v0_19.onnx`, `voices.bin`, `voices.json`)
│   └── piper/                      # Piper ONNX fallback voice (`en_GB-alan-medium.onnx` + `.json`)
│
├── data/                           # Runtime State, Databases & Cache
│   ├── jarvis_memory.db            # Central SQLite memory database
│   ├── swarm_state.db              # Swarm departments, agents, tasks & activity database
│   ├── telephone_directory.json    # Dynamic user-managed contact directory
│   ├── vault.enc                   # Windows DPAPI (user/machine-scoped) encrypted secrets vault
│   ├── ack_clips/                  # Instant acknowledgment WAV clips
│   ├── backups/                    # Automated memory backups & tombstones
│   ├── browser_profile/            # Persistent Playwright Chromium profile
│   └── cache/                      # Write-ahead sync buffers, audio samples & local auth token
│
├── docs/                           # Audit, ADR & Baseline Reports (`adr/`, `BASELINE_REPORT.md`, `PHASE6_CLEANUP_AUDIT.md`)
├── graphify-out/                   # Graphify Tree-sitter AST knowledge graph (gitignored; generated via `graphify update .`)
├── JarvisDB/AgentMode/agents/legal/ # Legal agent SQLite databases (gitignored; generated at runtime)
│
├── scripts/                        # Automation & Native Workers
│   ├── neural_tts_service.py       # Kokoro-82M ONNX local HTTP synthesis daemon (port 5000)
│   ├── setup-env.js                # Environment setup script
│   ├── copy-exe.js                 # Production binary bundler
│   ├── migrate_memories.py         # Legacy memory migration utility
│   ├── verify_memory_consolidation.py # Memory consolidation verification script
│   └── _archive/asset_generators/  # Offline hologram asset generation utilities
│
├── tests/                          # Automated Test Suites (23 suites: 21 Python + 2 Node.js)
│   ├── test_core.py                # Core context, LLM router, planner & skills tests
│   ├── test_memory.py              # Offline sync queue & BM25 RAG tests
│   ├── test_memory_manager.py      # Central 5-store MemoryManager tests
│   ├── test_tools.py               # Web search, DevTools & skills loading tests
│   ├── test_tool_accuracy.py       # Tool accuracy & dispatch tests
│   ├── test_legal_agents.py        # Legal department & court workflow tests
│   ├── test_high_court_workflow.py # High Court scraper & workflow tests
│   ├── test_tirupati_workflow.py   # Tirupati Court workflow tests
│   ├── test_tpty_court_update.py   # Tirupati court update scraper tests
│   ├── test_tpty_court_update_db.py # Tirupati court SQLite DB tests
│   ├── test_bizdev_agents.py       # BizDev department agent tests
│   ├── test_playwright_controller.py # Playwright browser controller tests
│   ├── test_phase1_security.py     # Phase 1 security, DPAPI, SSRF & auth tests
│   ├── test_phase2_reliability.py  # Phase 2 reliability & circuit-breaker tests
│   ├── test_phase3_local_ai.py     # Phase 3 local-first router tests
│   ├── test_phase4_orchestrator.py # Phase 4 orchestrator tests
│   ├── test_phase5_memory.py       # Phase 5 memory & knowledge graph tests
│   ├── test_security_and_regressions.py # Security & regression tests
│   ├── test_smoke_baseline.py      # Baseline smoke tests
│   ├── test_v2_phases.py           # V2 phased integration tests
│   ├── test_voice_pipeline_e2e.py  # End-to-end Python voice pipeline tests
│   ├── test_voice_pipeline_controller.mjs # Frontend VoicePipelineController tests
│   └── test_jarvis_brain.mjs       # End-to-end JS brain & action dispatch test
│
├── src/                            # Frontend Holographic UI (HTML5, CSS3, ES Modules)
│   ├── index.html                  # HUD layout, System/Agent stages, decks & modals
│   ├── main.js                     # Master coordinator and lifecycle orchestration
│   ├── styles.css                  # Sci-fi holographic neon styling
│   ├── assets/                     # Visual assets & human_particles_preset.js
│   ├── vendor/mediapipe/           # Local MediaPipe Tasks Vision WASM & TFLite models (models gitignored)
│   └── modules/                    # Focused ES Modules:
│       ├── agentRing.js            # Agent Mode voice ring visualizer
│       ├── agentSwarm.js           # 11-dept / 33-agent orbital swarm UI
│       ├── ai.js                   # JarvisNeuralClient (:5008 AI/chat/stream client)
│       ├── dialer.js               # Holographic phone dialer & keypad matrix
│       ├── gestureControl.js       # One-Euro Filter + webcam gesture PC controller
│       ├── notifications.js        # HUD toasts & Android notification sync
│       ├── planner.js              # Multi-step task planner UI bridge
│       ├── soundscape.js           # Web Audio API HUD sound synthesizer
│       ├── tauriBridge.js          # Tauri invoke wrapper & authFetch/withWsAuth
│       ├── telemetry.js            # System & phone telemetry polling
│       ├── tirupatiWorkflow.js     # Tirupati & High Court case workflow tables
│       └── voicePipeline.js        # VoicePipelineController (STT/TTS/barge-in)
│
└── src-tauri/                      # Native Rust Core Backend
    ├── Cargo.toml                  # Rust dependencies (Tauri v2, sysinfo, reqwest, tokio, windows, rusqlite, handy-keys)
    ├── tauri.conf.json             # Tauri window, CSP & capability settings
    └── src/
        ├── main.rs                 # Tauri application entrypoint
        ├── lib.rs                  # Core IPC commands, Win32 APIs, DPAPI, LLM & ADB
        ├── control_bus.rs          # Validated `jarvis.<domain>.<action>` control bus & runtime state
        ├── desktop_intel.rs        # WGC/GDI screen capture, UIA tree & Windows Native OCR
        ├── hotkey_ptt.rs           # Global Push-to-Talk hotkey listener (handy-keys)
        ├── paste_tx.rs             # Receipt-sequenced delayed-render clipboard paste
        ├── permissions.rs          # Dynamic tool & action permission policy manager
        ├── safety.rs               # Emergency abort, audit log & delete/format/memory-clear guards
        ├── swarm.rs                # Native Rust swarm coordinator
        └── win_control.rs          # Throttled live-context loop & post-action UIA verification
```

---

## 🚀 Quickstart Guide

### Prerequisites (Tested Versions)
- **Windows 10 / 11**
- **Python 3.14+** (baseline tested with `3.14.2` in `.venv`)
- **Node.js 24.x** (baseline tested with `v24.22.0` / npm `11.19.1`)
- **Rust 1.96+** (Edition 2024; baseline tested with `1.96.1`)
- **Ollama 0.40+** (optional for local LLM routing via `core/local_router.py`, e.g., `llama3.2:3b`, `qwen3.6:35b-a3b`)

### 1. Python Neural Backend Setup
```powershell
cd Jarvis
python -m venv .venv
.\.venv\Scripts\Activate.ps1
pip install -r requirements.txt
# Or for core-only without voice/ML stack:
# pip install -r requirements-core.txt
```

### 2. Model File Placement (Not Committed)
Place local neural TTS models (gitignored) in:
- `models/kokoro/kokoro-v0_19.onnx` (plus `voices.bin` and `voices.json`) — primary Kokoro-82M TTS
- `models/piper/en_GB-alan-medium.onnx` (plus `.onnx.json`) — Piper fallback TTS

### 3. Configure Environment & Google Sheets
Copy `.env.example` to `.env.local` and add credentials for the providers you intend to use:
* `GROQ_API_KEY` (optional `GROQ_BASE_URL`): discovers Groq's OpenAI-compatible model catalog.
* `GOOGLE_API_KEY` (optional `GOOGLE_BASE_URL`): discovers Google Gemini models.
* `FREEMODEL_API_KEY` (optional `FREEMODEL_BASE_URL`): FreeModel catalog; defaults to `https://freemodel.in/v1`.
* `TAVILY_API_KEY`: Tavily web search API key.
* `JARVIS_DEFAULT_LOCAL_TTS`: Local neural TTS (`kokoro` primary, `piper` fallback).
* **Google Sheets (Legal Agents `LEG-01`, `LEG-02`)**: Create a Google Cloud service account, download the JSON key into `credentials/` (gitignored), and share the target Google Sheet with the service account email.

### 4. Automated Test Status (23 Suites: 21 Python + 2 Node.js)
```powershell
# Python test suite (119 tests; 118 passed, 1 skipped unless GOOGLE_SHEETS_TEST_ID is set)
.\.venv\Scripts\python.exe -m unittest discover -s tests -v

# Frontend JS controller tests (2/2 passing)
node tests/test_voice_pipeline_controller.mjs
node tests/test_jarvis_brain.mjs

# Rust backend library tests (compiles cleanly; runtime may fail with 0xc0000139 if DLLs are missing from PATH)
cargo test --manifest-path src-tauri\Cargo.toml --lib
```

### 5. Build & Run Desktop Application
```powershell
npm run build:exe
.\Run_Jarvis.bat
```

---

## ⚠️ Known Issues & Troubleshooting
- **Rust `cargo test` (`0xc0000139 STATUS_ENTRYPOINT_NOT_FOUND`)**: `cargo test --no-run` compiles cleanly, while test execution can fail on Windows if WebView2/runtime DLLs are not on `PATH`.
- **Voice E2E Test (`tests/test_voice_pipeline_e2e.py`)**: Standalone E2E calls `127.0.0.1:5091/v1/audio/ack` and requires a valid `:5008`/audio auth token (returns HTTP 401 without one).
- **Local STT (`Faster-Whisper`)**: Requires `base.en` cached locally before `local_files_only=True` succeeds.
- **Missing `.onnx` Models**: If Kokoro/Piper `.onnx` files are absent, TTS falls back to Windows SAPI5 (`pyttsx3`).
- **Rebuilding `Jarvis.exe`**: Stop any running `Jarvis.exe` process before running `npm run build:exe`.
