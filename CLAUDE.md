# CLAUDE.md

Guidance for AI coding assistants working in the **JARVIS** repository. For full architecture and pipeline details, see [`LOGIC.md`](LOGIC.md).

---

## Project Overview

**JARVIS** is a Windows desktop AI assistant built with three tightly integrated layers:

1. **Desktop Shell & Native Runtime (`src-tauri/`)**: Rust (edition 2024) + Tauri v2 (`Jarvis.exe`) handling:
   - **Desktop Intelligence (`desktop_intel.rs`)**: Multi-monitor enumeration, Windows Graphics Capture (WGC) with GDI fallback, Win32 UI Automation (`EnumChildWindows`), Windows Native OCR (`Media_Ocr`), and live desktop mirroring.
   - **Window & Live Control (`win_control.rs`, `control_bus.rs`, `safety.rs`)**: Throttled live-context loop (`jarvis://live-context`), post-action window/UIA verification, validated `jarvis.<domain>.<action>` control bus, emergency abort (`ABORT_SIGNAL` + `abort_epoch`), audit logging, and permanent delete/format/memory-clear blocks.
   - **System Integration (`lib.rs`, `permissions.rs`, `paste_tx.rs`, `hotkey_ptt.rs`, `swarm.rs`)**: Windows DPAPI secret vault (`crypt32.dll`), kernel Job Objects (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`), global Push-to-Talk hotkey (`handy-keys`), receipt-sequenced delayed-render clipboard paste, dynamic `Allow`/`Ask`/`Deny` permission policies, ADB USB/mDNS phone sync, and native swarm bridge.
2. **Frontend Holographic HUD (`src/`)**: Vanilla HTML5/CSS3/ES Modules running inside WebView2 (`src/index.html`, `src/main.js`, `src/styles.css`, `src/modules/*.js`) with:
   - **Dual Modes**: System Mode (Blue Arc Reactor stage + expanded center dock) and Agent Mode (Red Voice Ring + 11-Department / 33-Agent Radial Swarm HUD).
   - **Left & Right Telemetry Decks**: Live IP-geo/Open-Meteo weather, Holistic Biometric Panel (`SYS` PowerShell / `OBJ` MediaPipe object detection / `HOLISTIC` gesture PC control), CPU/RAM/Network/GPU gauges, Neural Network canvas, 256-slot Token Activity Matrix, and live AI Failover Roster.
   - **Overlays & Modals**: Phone Dialer, QR Phone Sync, Clipboard History, Vector Memory, Semantic Local File Search, P2P AirDrop Dropzone, Visual Grounding Reticle, Notification Toasts, and Legal Court Workflow tables.
3. **Python Intelligence, Voice, Memory & Automation Backend (`core/`, `voice/`, `memory/`, `agents/`, `tools/`, `scripts/`)**: Python virtual environment (`.venv`) running local HTTP/WebSocket workers:
   - `http://127.0.0.1:5008` — Unified AI Router, Memory Manager, Swarm Engine, Voice Mode Router, and Legal Workflows (`core/llm_client.py --serve 5008`)
   - `http://127.0.0.1:5000` — Kokoro-82M ONNX Neural TTS daemon (`scripts/neural_tts_service.py`)
   - `http://127.0.0.1:5006` — Persistent Chromium Playwright controller (`tools/playwright_browser.py`)

---

## Essential Commands

### Testing
```powershell
# Python test suite (uses .venv)
.\.venv\Scripts\python.exe -m unittest discover -s tests -v

# Rust backend library tests (compiles cleanly; runtime currently fails on Windows with 0xc0000139 if DLLs are missing from PATH)
cargo test --manifest-path src-tauri\Cargo.toml --lib

# Frontend JS unit/controller tests
node tests/test_voice_pipeline_controller.mjs
node tests/test_jarvis_brain.mjs
```

### Building & Running
```powershell
# Rebuild Jarvis.exe (syncs .venv, runs tauri build --no-bundle, copies binary to root Jarvis.exe)
npm run build:exe

# Full Tauri bundle build
npm run build

# Launch Jarvis desktop app
.\Run_Jarvis.bat
```

### Knowledge Graph (Graphify)
```powershell
# Query codebase architecture/symbols before broad greps
graphify query "<question>"

# Update AST knowledge graph after modifying code files (zero API cost)
graphify update .
```

---

## Key Architectural Rules & Conventions

1. **Dynamic Model Discovery (No Hardcoded Model IDs)**:
   - `core/model_selector.py` and `core/llm_client.py` discover models dynamically at runtime from configured OpenAI-compatible provider catalogs (`GROQ_API_KEY`, `GOOGLE_API_KEY`, `FREEMODEL_API_KEY`) and rank them by live availability, latency, capability, and task fit (with provider priority order `GROQ` -> `GOOGLE` -> others).
   - `core/local_router.py` provides local-first routing (Ollama, Faster-Whisper, Kokoro -> Piper) with explicit cloud fallback gating.
2. **Secrets & Environment**:
   - Credentials live in `.env.local` (never commit secrets) and the Windows DPAPI vault (`data/vault.enc`, loaded first by `config.py`).
   - Local HTTP/WS endpoints on `:5008` use the per-session local token in `data/cache/.local_token` via `core/local_auth.py` and `authFetch` / `withWsAuth` in `src/modules/tauriBridge.js`.
3. **Safety & Control Bus**:
   - Destructive commands (`delete_file`, `rmdir`, `format`, `diskpart`, `clear_memory_items`, obfuscated shell payloads) are hard-blocked in `src-tauri/src/safety.rs`.
   - Frontend/backend control actions route through `control_bus.rs` (`jarvis.<domain>.<action>`) with emergency abort support.
4. **Dynamic Runtime State**:
   - Never hardcode timezone, geolocation, weather, phone IPs, or contact lists. These are resolved dynamically via `core/context.py`, IP geolocation (`ipapi.co` / `ipwho.is` / `get.geojs.io`) + Open-Meteo, USB/mDNS ADB discovery, and `data/telephone_directory.json`.
5. **Local-First Memory & Databases**:
   - Central SQLite memory lives in `data/jarvis_memory.db` (5 stores + FTS5 + 128-d lightweight hashed vectors).
   - Swarm state (11 departments, 33 agents, tasks, approvals, activity log) lives in `data/swarm_state.db`.
   - Legal workflow SQLite DBs live under `JarvisDB/AgentMode/agents/legal/`.
6. **Windows Build & Verification Gate**:
   - Always update root `Jarvis.exe` via `npm run build:exe` after Rust or frontend changes (stop any running `Jarvis.exe` process before replacing).

---

## Documentation Map

- [`AGENTS.md`](AGENTS.md) — Cognitive brain hierarchy, 9-agent orchestration roster, Legal (`LEG-01`–`LEG-03`) and BizDev (`BIZ-01`–`BIZ-03`) department agents, and build/verification rules.
- [`LOGIC.md`](LOGIC.md) — End-to-end technical architecture map across Rust/Tauri, Frontend JS, Voice, Core AI, Memory/KG, Tools, and Domain Agents.
- [`JARVISFLOW.md`](JARVISFLOW.md) — End-to-end runtime data & control flow.
- [`README.md`](README.md) — Master project overview, component matrix, HUD pages/panels, technology stack, directory tree, and quickstart guide.
- [`SKILLS.md`](SKILLS.md) — Master action taxonomy, hot-loaded `skills/*.json` macros, and specialized capability modules.
