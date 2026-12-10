# JARVIS

[![Tauri v2](https://img.shields.io/badge/Tauri-v2.0-blue.svg)](https://tauri.app/)
[![Rust](https://img.shields.io/badge/Rust-1.80+-orange.svg)](https://www.rust-lang.org/)
[![Kokoro-82M](https://img.shields.io/badge/TTS-Kokoro--82M%20ONNX-FF6F00.svg)](https://github.com/hexgrad/kokoro)
[![Windows](https://img.shields.io/badge/OS-Windows%2011%20%2F%2010-0078D6.svg)](https://microsoft.com/windows)

**JARVIS** (Just A Rather Very Intelligent System) is an autonomous, real-time AI desktop assistant for Windows. Its Tauri v2 and Rust application routes AI requests through one centralized Python selector, which discovers models from providers configured in `.env.local` and ranks them using live availability, measured performance, capability, context, and task requirements. It also includes local SQLite memory, Pipecat voice streaming, Faster-Whisper/Web Speech STT, Kokoro-82M/Piper TTS, speaker verification, AEC3 audio enhancement, MediaPipe vision/gesture control, and Playwright browser automation.

---

## ⚡ 1. Finalized Component Matrix

| Component | Primary (Local / Active) | Fallback (Failover) | Technical Role |
| :--- | :--- | :--- | :--- |
| **Real-Time Voice Pipeline** | **Voice Mode Router + Pipecat + Kokoro** (`voice/mode_router.py`, `voice/pipecat_voice_agent.py`, `src/modules/voicePipeline.js`) | Local Audio Loop | Manages full-duplex audio streams, Silero VAD, `openWakeWord` (`hey_jarvis`), barge-in, and deterministic command/discussion turn handling. |
| **Audio Enhancement** | **WebRTC AEC3 (`pyaec`)** (`voice/audio_enhancer.py`) | Direct PCM Pass-Through | Acoustic echo cancellation on 16 kHz mono PCM. |
| **Speaker Verification** | **ECAPA-TDNN** (`voice/ecapa_verifier.py`) | Open Access (Unenrolled) | 192-d SpeechBrain speaker embeddings with anti-spoofing liveness checks. |
| **Speech-to-Text (STT)** | **Faster-Whisper** (Local) | **Web Speech API** (Browser) | Local offline & browser transcription. |
| **Text-to-Speech (TTS)** | **Kokoro-82M ONNX (`kokoro-v0_19.onnx`)** | **Piper ONNX (`en_GB-alan-medium.onnx`) + Windows SAPI5** | Studio-quality local neural synthesis (`kokoro_onnx` -> `piper` -> `pyttsx3`). |
| **Core LLM** | Configured Cloud Catalogs (Groq, Google, FreeModel) | Other available configured providers | Models are discovered and evaluated at runtime; no model ID is pinned in code. |
| **Database & Vectors** | Local SQLite / FTS5 + 128-d Hash Embeddings | Local JSONL buffer | Local memory and document retrieval. |
| **Long-Term Memory** | Central Memory Manager *(SQLite)* | Local JSONL Write-Ahead Log | Stores facts, preferences, conversations, and confirmed actions locally. |
| **RAG & Citations** | **Hybrid RAG Engine** (`memory/rag_engine.py`, `memory/knowledge_graph.py`) | Local Document Cache | BM25/TF-IDF reranking + 1-hop Knowledge Graph expansion with strict citations. |
| **Live Web Research** | **Tavily Search API** (`tools/web_search.py`) | DuckDuckGo | Real-time news and factual validation with cited URLs and TTL caching. |
| **Browser Automation** | **Playwright Controller** (`tools/playwright_browser.py`) | Default System Browser | Persistent Chromium automation via local HTTP control on port `5006`. |
| **Telemetry & Metrics** | **Custom Pipeline Profiler** (`core/telemetry.py`) | Built-in | Tracks live Time-To-First-Audio (TTFA) and probes local service health. |
| **Security & Secrets** | **Windows DPAPI Vault** (`crypt32.dll`) | `.env.local` / `.env` | Hardware-bound credential encryption at rest without plaintext secrets. |

---

## 🧠 2. Core Architectural Pillars

### 1. Dynamic Model Selection
Configured provider catalogs are discovered at runtime. Candidates are probed and evaluated using availability, measured latency and throughput, provider capability metadata, context requirements, and task requirements. Failed candidates are skipped in favor of the next suitable discovered candidate. No model ID is used as a selection preference.
* **Dynamic Temporal & Weather Context**: `TemporalContext` (`core/context.py`) dynamically reads the host's live system timezone and CPU/RAM metrics, while the HUD weather engine (`src/main.js`) resolves coordinates dynamically via IP geolocation (`ipapi.co` / `ipwho.is`) and fetches live Open-Meteo telemetry without hardcoded locations or fabricated offline estimates.

### 2. Real-Time Voice Engine, Audio Enhancement & ECAPA-TDNN
* **Unified Anti-Collision Voice Arbiter**: Prevents overlapping responses by wrapping speech synthesis in a Promise-based lock (`processDirective`), ensuring single-voice natural flow.
* **Background System Audio Ducking**: Automatically pauses or ducks other PC audio sessions via `set_system_ducking` when listening or speaking.
* **Acoustic Echo Cancellation & Voiceprint Verification**: `AudioEnhancer` (`voice/audio_enhancer.py`) cancels far-end TTS playback echoes, while `EcapaSpeakerVerifier` (`voice/ecapa_verifier.py`) authenticates sensitive commands using 192-d speaker embeddings.
* **Kokoro-82M Local Neural Voice**: Local ONNX neural TTS service (`scripts/neural_tts_service.py`) running on `localhost:5000` with `voice/tts_piper.py` fallback.

### 3. Windows DPAPI Key Vault & Kernel Process Lifecycle
* **Windows Credential Manager / DPAPI**: Directly interfaces with `crypt32.dll` (`CryptProtectData` & `CryptUnprotectData`) to encrypt API keys at rest in `data/vault.enc`.
* **Kernel Job Object Binding**: Binds all child worker processes (`neural_tts_service.py`, `playwright_browser.py`, `llm_client.py`) to Windows kernel Job Objects with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, ensuring zero orphan processes on exit.
* **Dynamic Permission Policies**: `src-tauri/src/permissions.rs` enforces configurable `Allow` / `Ask` / `Deny` rules across system actions.

### 4. Local Long-Term Memory & Optional RAG
* **SQLite Memory Manager**: Stores user preferences, conversations, project context, and confirmed actions locally.
* **Local Document Retrieval**: Uses local document indexing and citation data; optional integrations remain inactive unless configured.

### 5. Desktop Intelligence, WGC Capture, Gesture Control & Holographic HUD
* **Desktop Intelligence (`src-tauri/src/desktop_intel.rs`)**: Multi-monitor enumeration, Windows Graphics Capture (WGC) with GDI fallback, Win32 UI Automation (`EnumChildWindows`), and Windows Native OCR.
* **Dynamic Phone Sync Radar & Directory**: Discovers Android devices dynamically via USB ADB and mDNS (`_adb._tcp`, `_adb-tls-connect._tcp`) without static IPs or embedded device configs, paired with a user-managed `data/telephone_directory.json`.
* **Hardware Telemetry & Token Activity Matrix**: Live CPU, RAM, GPU, and network RX/TX counters via `sysinfo` + Win32, plus a 256-slot Token Activity Matrix and Page Visibility frame throttling.
* **Real-Time MediaPipe Vision & Gesture PC Control**: On-device `efficientdet_lite0.tflite`, `efficientnet_lite0.tflite`, and `holistic_landmarker.task` running via WebAssembly/WebGL, paired with `src/modules/gestureControl.js` (One-Euro Filter + clutch/hysteresis state machine) and `src/modules/soundscape.js` (Web Audio synthesizer).

---

## 📁 Project Structure

```text
Jarvis/
├── Jarvis.exe                      # Production Windows executable
├── Run_Jarvis.bat                  # Desktop application launcher
├── package.json                    # Project configuration and Tauri build scripts
├── README.md                       # Master system documentation
├── AGENTS.md                       # Agent architecture & multi-agent orchestration
├── CLAUDE.md                       # AI coding assistant project guide
├── FUTUREPLAN.md                   # Future architecture & roadmap notes
├── JARVISFLOW.md                   # End-to-end runtime data & control flow
├── LOGIC.md                        # Human study notes: pipelines & every technology used
├── SKILLS.md                       # Action taxonomy, skill registry & tool definitions
├── requirements.txt                # Python dependencies for neural voice & memory engines
├── config.py                       # Central configuration, DPAPI vault & env loader
├── .env.example                    # Template for provider credentials and optional integrations
├── check_local_voice.py            # Local voice stack diagnostic script
├── check_oneai_auth.py             # Auth check helper
├── pick_jarvis_voice.py            # Voice selection helper
├── test_voice_apis.py              # Voice API connectivity diagnostic
│
├── agents/                         # Domain & Department Agent Implementations
│   ├── bizdev/                     # BizDev agents (BIZ-01..03: job_scout, project_manager, freelance_scout)
│   └── legal/                      # Legal agents (LEG-01..03), court update scrapers & SQLite DB handlers
│
├── docs/                           # Audit & Baseline Reports (`BASELINE_REPORT.md`, `PHASE6_CLEANUP_AUDIT.md`)
├── graphify-out/                   # Graphify Tree-sitter AST codebase knowledge graph (`graph.json`, `GRAPH_REPORT.md`)
├── JarvisDB/                       # Domain agent SQLite databases (`AgentMode/agents/legal/`)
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
│   ├── swarm_engine.py             # SQLite-backed multi-agent swarm orchestration
│   ├── task_planner.py             # Autonomous multi-step compound action planner
│   ├── telemetry.py                # Millisecond TTFA & component health diagnostics
│   └── url_safety.py               # URL & SSRF validation
│
├── skills/                         # Dynamic user-extensible skill manifests & macros
│   ├── build_jarvis_exe.json       # Rebuild Jarvis Windows executable
│   ├── developer_workspace.json    # Dev layout macro (VS Code + Chrome split)
│   ├── dev_terminal.json           # Open Windows Terminal in project root
│   ├── git_status_check.json       # Inspect git status & diff summary
│   ├── run_tests_suite.json        # Run automated unit tests
│   └── system_diagnostics.json     # Full hardware telemetry report macro
│
├── voice/                          # Real-Time Audio, Routing & Speaker Verification Pipeline
│   ├── audio_device_binding.py     # Windows microphone & speaker hardware capture
│   ├── audio_enhancer.py           # WebRTC AEC3 (pyaec) & RNNoise enhancement
│   ├── ecapa_verifier.py           # SpeechBrain ECAPA-TDNN speaker verification
│   ├── mode_router.py              # Fast deterministic command/discussion voice mode router
│   ├── pipecat_voice_agent.py      # Pipecat full-duplex voice agent
│   ├── text_postprocess.py         # Spoken-text normalization & TTS post-processing
│   └── tts_piper.py                # Local offline Piper / Kokoro TTS failover
│
├── memory/                         # Local SQLite Memory, Knowledge Graph & RAG
│   ├── knowledge_graph.py          # Zero-LLM entity graph & Graphify query engine
│   ├── memory_manager.py           # Central SQLite memory (FTS5 + embeddings) across 5 stores
│   ├── rag_engine.py               # Hybrid RAG retrieval with BM25/TF-IDF & citations
│   └── sync_queue.py               # JSONL write-ahead offline sync queue
│
├── tools/                          # External Integrations & Tooling
│   ├── web_search.py               # Tavily real-time research with DuckDuckGo fallback
│   ├── dev_tools.py                # Git, venv/uv/Node/Cargo doctor, test runner & Graphify tools
│   ├── playwright_browser.py       # Persistent Chromium Playwright controller (port 5006)
│   ├── platform-tools/             # Android ADB binaries (adb.exe, AdbWinApi.dll, etc.)
│   └── pair_qr.bat                 # Wireless ADB pairing script
│
├── models/                         # Local Neural Models
│   ├── kokoro/                     # Kokoro-82M ONNX model weights, voices & tokenizer
│   └── piper/                      # Piper ONNX fallback voice (`en_GB-alan-medium.onnx` + `.json`)
│
├── data/                           # Runtime State, Databases & Cache
│   ├── jarvis_memory.db            # Central SQLite memory database
│   ├── swarm_state.db              # Swarm agents, departments & tasks database
│   ├── telephone_directory.json    # Dynamic user-managed contact directory
│   ├── vault.enc                   # Windows DPAPI encrypted secrets vault
│   └── cache/                      # Write-ahead sync buffers, audio samples & local auth token
│
├── scripts/                        # Automation & Native Workers
│   ├── neural_tts_service.py       # Kokoro-82M ONNX local HTTP synthesis daemon (port 5000)
│   ├── setup-env.js                # Environment setup script
│   ├── copy-exe.js                 # Production binary bundler
│   ├── migrate_memories.py         # Legacy memory migration utility
│   ├── verify_memory_consolidation.py # Memory consolidation verification script
│   └── asset_generators/           # Offline hologram asset generation utilities
│
├── tests/                          # Automated Test Suites (23 suites: Python, Rust, Node.js)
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
│   ├── index.html                  # HUD layout, Visor, Matrix & Stage
│   ├── main.js                     # Master coordinator and lifecycle orchestration
│   ├── styles.css                  # Sci-fi holographic neon styling
│   ├── assets/                     # Visual assets & human_particles_preset.js
│   ├── vendor/mediapipe/           # Local MediaPipe Tasks Vision WASM & TFLite models
│   └── modules/                    # Focused ES Modules (ai, agentRing, agentSwarm, dialer, gestureControl, notifications, planner, soundscape, tauriBridge, telemetry, tirupatiWorkflow, voicePipeline)
│
└── src-tauri/                      # Native Rust Core Backend
    ├── Cargo.toml                  # Rust dependencies (Tauri, Sysinfo, Reqwest, Tokio, Windows, handy-keys)
    ├── tauri.conf.json             # Tauri window, security & capability settings
    └── src/
        ├── main.rs                 # Tauri application entrypoint
        ├── lib.rs                  # Core backend: IPC commands, Win32 API, LLM & ADB
        ├── desktop_intel.rs        # WGC/GDI screen capture, UIA tree & Windows Native OCR
        ├── hotkey_ptt.rs           # Global Push-to-Talk hotkey listener (handy-keys)
        ├── paste_tx.rs             # Receipt-sequenced delayed-render clipboard paste
        ├── permissions.rs          # Dynamic tool & action permission policy manager
        └── swarm.rs                # Native Rust swarm coordinator
```

---

## 🚀 Quickstart Guide

### 1. Python Neural Backend Setup
```powershell
cd C:\Users\Chowdary\Desktop\Project\Jarvis
python -m venv .venv
.\.venv\Scripts\Activate.ps1
pip install -r requirements.txt
```

### 2. Configure Environment
Copy `.env.example` to `.env.local` and add credentials for the providers you intend to use:
* `GROQ_API_KEY` (optional `GROQ_BASE_URL`): discovers Groq's OpenAI-compatible model catalog.
* `GOOGLE_API_KEY` (optional `GOOGLE_BASE_URL`): discovers Google Gemini models.
* `FREEMODEL_API_KEY` (optional `FREEMODEL_BASE_URL`): FreeModel catalog; defaults to `https://freemodel.in/v1`.
* `TAVILY_API_KEY`: Tavily web search API key
* `JARVIS_DEFAULT_LOCAL_TTS`: Local neural TTS (`kokoro` primary, `piper` fallback)

### 3. Run Automated Tests
```powershell
# Python test suite
.\.venv\Scripts\python.exe -m unittest discover -s tests -v

# Rust backend library tests
cargo test --manifest-path src-tauri\Cargo.toml --lib

# Frontend JS controller tests
node tests/test_voice_pipeline_controller.mjs
node tests/test_jarvis_brain.mjs
```

### 4. Build & Run Desktop Application
```powershell
npm run build:exe
.\Run_Jarvis.bat
```
