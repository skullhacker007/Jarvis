# CLAUDE.md

This file provides guidance for AI coding assistants working in the **JARVIS** repository (`C:\Users\Chowdary\Desktop\Project\Jarvis`).

---

## Project Overview

**JARVIS** is a Windows desktop AI assistant built with three tightly integrated layers:
1. **Desktop Shell & Native Runtime (`src-tauri/`)**: Rust + Tauri v2 (`Jarvis.exe`) handling Win32 APIs, Windows Graphics Capture (WGC) + GDI fallback, Win32 UI Automation (`EnumChildWindows`), Windows Native OCR, DPAPI secret vault (`crypt32.dll`), kernel Job Objects (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`), global Push-to-Talk hotkey (`handy-keys`), delayed-render clipboard paste, and native swarm coordination.
2. **Frontend HUD (`src/`)**: Vanilla HTML5/CSS3/ES Modules running inside WebView2 (`src/main.js`, `src/modules/*.js`), including MediaPipe on-device vision (`@mediapipe/tasks-vision` + `src/vendor/mediapipe/models/`), voice pipeline controller, agent ring/swarm UI, dialer, planner, telemetry, and Tirupati court workflow UI.
3. **Python Intelligence, Voice & Memory Backend (`core/`, `voice/`, `memory/`, `agents/`, `tools/`, `scripts/`)**: Python virtual environment (`.venv`) running local HTTP/WebSocket workers:
   - `http://127.0.0.1:5008` — Unified AI Router, Memory Manager, Swarm Engine, and Legal Workflows (`core/llm_client.py --serve 5008`)
   - `http://127.0.0.1:5000` — Kokoro-82M ONNX Neural TTS daemon (`scripts/neural_tts_service.py`)
   - `http://127.0.0.1:5006` — Persistent Chromium Playwright controller (`tools/playwright_browser.py`)

---

## Essential Commands

### Testing
```powershell
# Python test suite (uses .venv)
.\.venv\Scripts\python.exe -m unittest discover -s tests -v

# Rust backend library tests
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
   - `core/model_selector.py` and `core/llm_client.py` discover models dynamically at runtime from configured OpenAI-compatible provider catalogs (`GROQ_API_KEY`, `GOOGLE_API_KEY`, `FREEMODEL_API_KEY`, optional `EXPLABS_API_KEY` / `COARENA_API_KEY`) and rank them by live availability, latency, capability, and task fit.
   - `core/local_router.py` provides local-first routing (Ollama, Faster-Whisper, Kokoro -> Piper) with explicit cloud fallback gating.
2. **Secrets & Environment**:
   - Credentials live in `.env.local` (never commit secrets) and the Windows DPAPI vault (`data/vault.enc`).
   - Local HTTP endpoints on `:5008` use the per-session local token in `data/cache/.local_token` via `core/local_auth.py` and `authFetch` in `src/modules/tauriBridge.js`.
3. **Dynamic Runtime State**:
   - Never hardcode timezone, geolocation, weather, phone IPs, or contact lists. These are resolved dynamically via `core/context.py`, IP geolocation + Open-Meteo, USB/mDNS ADB discovery, and `data/telephone_directory.json`.
4. **Local-First Memory & Databases**:
   - Central SQLite memory lives in `data/jarvis_memory.db` (5 stores + FTS5 + hash-128 / ONNX-384 embeddings).
   - Swarm state lives in `data/swarm_state.db`.
   - Legal workflow SQLite DBs live under `JarvisDB/AgentMode/agents/legal/`.
   - Optional PostgreSQL sync (`memory/db_postgres.py`) is disabled unless explicitly configured.
5. **Windows Build & Verification Gate**:
   - Always update root `Jarvis.exe` via `npm run build:exe` after Rust or frontend changes (stop any running `Jarvis.exe` process before replacing).

---

## Documentation Map

- [`AGENTS.md`](AGENTS.md) — Cognitive brain hierarchy, 10-agent orchestration roster, Legal (`LEG-01`–`LEG-03`) and BizDev (`BIZ-01`–`BIZ-03`) department agents, and build/verification rules.
- [`LOGIC.md`](LOGIC.md) — End-to-end technical architecture map across Rust/Tauri, Frontend JS, Voice, Core AI, Memory/KG, Tools, and Domain Agents.
- [`README.md`](README.md) — Master project overview, component matrix, directory tree, and quickstart guide.
- [`SKILLS.md`](SKILLS.md) — Master action taxonomy, hot-loaded `skills/*.json` macros, and specialized capability modules.
