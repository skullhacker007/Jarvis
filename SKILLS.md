# JARVIS Skills & Capabilities Specification

This document details the complete functional skills, system actions, execution pathways, and expansion protocols supported by the JARVIS runtime. All telemetry, location, device discovery, and skill manifests are resolved dynamically at runtime.

---

## ⚡ 1. Finalized Component Matrix

| Component | Primary (Online) | Fallback (Offline / Failover) | Technical Role |
| :--- | :--- | :--- | :--- |
| **Real-Time Voice Pipeline** | **Voice Mode Router + Deepgram/Kokoro** (`voice/mode_router.py`, `src/modules/voicePipeline.js`) | Local Audio Loop | Manages full-duplex audio streams, barge-in, and deterministic turn handling (`pipecat_voice_agent.py` archived). |
| **Audio Enhancement** | **WebRTC AEC3 (`pyaec`) + RNNoise** (`voice/audio_enhancer.py`) | Direct PCM Pass-Through | Acoustic echo cancellation and noise suppression on 16 kHz mono PCM. |
| **Speaker Verification** | **ECAPA-TDNN** (`voice/ecapa_verifier.py`) | Open Access (Unenrolled) | 192-d SpeechBrain speaker embeddings with anti-spoofing liveness checks. |
| **Speech-to-Text (STT)** | **Deepgram Flux** | **Faster-Whisper / Web Speech** (Local) | Real-time streaming transcription with conversational boundary awareness. |
| **Text-to-Speech (TTS)** | **Cartesia Sonic** | **Kokoro-82M ONNX + Piper TTS** | Primary: ~90ms conversational audio. Fallback: studio-quality local neural synthesis. |
| **Core LLM** | Configured provider catalogs | Other available configured providers | Models are discovered and evaluated at runtime without pinned model IDs. |
| **Database & Vectors** | Local SQLite / FTS | Local JSONL buffer | Local memory and retrieval; optional external database sync requires explicit configuration. |
| **Long-Term Memory** | Central Memory Manager *(SQLite)* | Local JSONL Write-Ahead Log | Stores facts, preferences, conversations, and confirmed actions locally. |
| **RAG & Citations** | Local document retrieval | Local Document Cache | Optional vector retrieval requires configured local embeddings and database credentials. |
| **Live Web Research** | **Tavily Search API** (`tools/web_search.py`) | DuckDuckGo | Real-time news and factual validation with cited URLs and TTL caching. |
| **Browser Automation** | **Playwright Controller** (`tools/playwright_browser.py`) | Default System Browser | Persistent Chromium automation via local HTTP control on port `5006`. |
| **Telemetry & Metrics** | **Custom Pipeline Profiler** (`core/telemetry.py`) | Built-in | Tracks live Time-To-First-Audio (TTFA) and probes local service health. |
| **Security & Secrets** | **Windows DPAPI Vault** (`crypt32.dll`) | `.env.local` / `.env` | Hardware-bound credential encryption at rest without plaintext secrets. |

---

## 🎯 2. Master Action Taxonomy

| Action ID | Description | Target Syntax | Example Directives |
| :--- | :--- | :--- | :--- |
| `open_app` | Launches a Windows application or executable. | Application slug, URI, or executable name. | *"open notepad"*, *"launch vs code"*, *"start chrome"* |
| `close_app` | Gracefully closes or terminates an active process. | Application name or process image name. | *"close notepad"*, *"terminate chrome"*, *"kill calculator"* |
| `focus_app` | Restores and brings an active taskbar window to the foreground. | Window title or process name substring. | *"focus code"*, *"switch to spotify"*, *"bring up terminal"* |
| `run_cmd` | Executes a shell command or opens a URL. | Shell command string or URL. | *"open youtube"*, *"run ipconfig"*, *"open downloads"* |
| `system_ctrl` | Modifies Windows workstation state or audio levels. | Specific system control verbs. | *"lock pc"*, *"mute audio"*, *"volume up"*, *"screenshot"* |
| `click_element` | Coordinate-free control click via UI Automation. | Control text, button label, or accessibility name. | *"click submit"*, *"click save button"*, *"press ok"* |
| `web_search` | Real-time web research with verified URL citations. | Search query. | *"search latest tech news"*, *"what is the stock price of NVDA"* |
| `memory_store` | Stores a fact in the local SQLite memory manager. | Text note or fact statement. | *"remember that my phone is pixel 9"*, *"store note"* |
| `memory_recall` | Searches local memory for relevant facts and context. | Search topic or query. | *"recall phone model"*, *"what did I say about..."* |
| `rag_query` | Queries local documents via LlamaIndex with page citations. | Question or research topic. | *"search knowledge base for quarterly report"* |
| `debate_mode` | Engages Socratic critical thinking, counter-arguments, and logic critique. | Topic or assertion. | *"let's debate AI consciousness"*, *"critique this startup idea"* |
| `airdrop_file` | Beams local file to Android device `/sdcard/Download/`. | Local file path. | *"airdrop invoice.pdf"*, drag-and-drop overlay |
| `file_search` | High-speed semantic local drive file search. | File name or search keywords. | *"find file report.docx"*, *"search documents"* |
| `select_avatar` | Switches holographic character matrix in nAvI Labs. | Character key (`ultron`, `optimus`, `bumblebee`, `spiderman`, `mecha`). | *"optimus prime"*, *"switch to bumblebee"*, *"mecha robo"*, *"spider-man"* |
| `toggle_hologram` | Activates or powers down the holographic projector. | State (`true` / `false` / `toggle`). | *"turn on projection"*, *"turn off humanoid"*, *"navi labs on"* |
| `audio_test` | Initiates full-duplex mic and speaker loopback diagnostic. | Empty (`""`). | *"test microphone"*, *"audio diagnostic"* |
| `inspect_screen` | Multimodal visual inspection of active display and UI elements. | Query or instruction. | *"inspect screen"*, *"what is on my screen"*, *"debug this code"* |
| `task_pipeline` | Decomposes compound requests into ordered atomic execution steps. | Multi-action statement. | *"open notepad and then search for AI news"*, *"code mode"* |
| `scan_skills` | Discovers and reloads user-defined custom skills from `skills/`. | Empty (`""`). | *"scan skills"*, *"reload plugins"* |
| `phone_pair_qr` | Generates standard 37x37 QR code on HUD canvas for Android Wi-Fi pairing. | Empty (`""`). | *"pair phone"*, *"show pairing qr"*, *"scan device"* |
| `phone_auto_detect` | Scans USB, mDNS (`_adb._tcp`), and TCP 5555 for connected Android phones. | Empty (`""`). | *"find devices"*, *"auto detect phone"*, *"scan wireless devices"* |
| `dial_phone_call` | Places a call via connected ADB Android device or `data/telephone_directory.json`. | Phone number or contact name. | *"call Alice"*, *"dial 5550101010"* |
| `none` | Pure conversational or factual response; no action executed. | Empty (`""`). | *"what is your status"*, *"who made you"*, *"tell me a joke"* |

---

## 🧩 3. Installed Dynamic Skills (`skills/*.json`)

Hot-loaded by `core/skills_registry.py` without binary recompilation:

| Skill ID | Name | Description |
| :--- | :--- | :--- |
| `build_jarvis_exe` | Rebuild Jarvis Executable | Rebuilds `Jarvis.exe` via `npm run build:exe`. |
| `developer_workspace` | Developer Workspace Layout | Launches VS Code and Chrome developer layout. |
| `dev_terminal` | Developer Terminal | Opens Windows Terminal in the project root. |
| `git_status_check` | Git Repository Status | Checks git status and diff summary. |
| `run_tests_suite` | Run Project Test Suite | Executes the automated Python/Rust test suites. |
| `system_diagnostics` | Full Hardware Diagnostics | Runs a full CPU, RAM, GPU, and network telemetry report. |

---

## 🛠️ 4. Specialized Capability Modules

### 1. Dynamic Temporal & Geolocation Anchoring
* **Modules:** [`core/context.py`](core/context.py), [`src/main.js`](src/main.js)
* **Capability:** Dynamically injects the host's live local timezone, date, clock, and CPU/RAM metrics into every prompt. Weather telemetry resolves coordinates dynamically via IP geolocation (`ipapi.co` / `ipwho.is`) and queries Open-Meteo live—returning `--°C` when offline rather than fabricating estimates.

### 2. Socratic Debate & Persona Logic
* **Module:** [`core/persona.py`](core/persona.py)
* **Capability:** Enforces critical thinking, logic flaw detection, and counter-argument generation without generic robotic boilerplate, keeping voice replies concise (1 to 3 sentences).

### 3. Unified Anti-Collision Voice Matrix & Audio Enhancement
* **Modules:** [`src/main.js`](src/main.js), [`voice/pipecat_voice_agent.py`](voice/pipecat_voice_agent.py), [`voice/audio_enhancer.py`](voice/audio_enhancer.py), [`voice/ecapa_verifier.py`](voice/ecapa_verifier.py)
* **Capability:** Promise-wrapped turn execution (`processDirective`), `stopAllSpokenAudio()`, system audio ducking (`set_system_ducking`), WebRTC AEC3 (`pyaec`) echo cancellation, and ECAPA-TDNN speaker verification.

### 4. Neural Local Voice Synthesis (Kokoro-82M & Piper)
* **Modules:** [`scripts/neural_tts_service.py`](scripts/neural_tts_service.py), [`voice/tts_piper.py`](voice/tts_piper.py)
* **Capability:** Local HTTP neural TTS daemon serving Kokoro-82M ONNX models on `localhost:5000`, with Piper TTS and in-process Kokoro fallbacks.

### 5. Windows DPAPI Key Vault & Permission Policies
* **Modules:** [`src-tauri/src/lib.rs`](src-tauri/src/lib.rs), [`src-tauri/src/permissions.rs`](src-tauri/src/permissions.rs), [`config.py`](config.py)
* **Capability:** Encrypts API keys using `CryptProtectData` (`crypt32.dll`) into `data/vault.enc` and enforces `Allow` / `Ask` / `Deny` permissions on sensitive actions.

### 6. Local Memory & Optional Document Retrieval
* **Modules:** [`memory/memory_manager.py`](memory/memory_manager.py), [`memory/rag_engine.py`](memory/rag_engine.py), [`memory/db_postgres.py`](memory/db_postgres.py), [`memory/sync_queue.py`](memory/sync_queue.py)
* **Capability:** SQLite-backed memory by default. Optional PostgreSQL retrieval/sync is disabled unless complete credentials and explicit enablement are provided in `.env.local`.

### 7. Desktop Intelligence, WGC Capture & Native OCR
* **Module:** [`src-tauri/src/desktop_intel.rs`](src-tauri/src/desktop_intel.rs)
* **Capability:** Multi-monitor enumeration, Windows Graphics Capture (WGC) with GDI fallback, Win32 UIA element inspection, and Windows Native OCR.

### 8. Dynamic Phone Sync Radar & Directory
* **Modules:** [`src-tauri/src/lib.rs`](src-tauri/src/lib.rs), [`src/main.js`](src/main.js), [`data/telephone_directory.json`](data/telephone_directory.json)
* **Capability:** Generates 37x37 QR pairing codes, discovers Android devices via USB ADB and mDNS (`_adb._tcp`, `_adb-tls-connect._tcp`) without static device/IP fallbacks, and manages contacts dynamically.

### 9. Playwright Browser, Developer & Graphify Diagnostics
* **Modules:** [`tools/playwright_browser.py`](tools/playwright_browser.py), [`tools/dev_tools.py`](tools/dev_tools.py), [`tools/web_search.py`](tools/web_search.py), [`memory/knowledge_graph.py`](memory/knowledge_graph.py)
* **Capability:** Persistent Chromium automation on port `5006`, environment health diagnostics, Tavily + DuckDuckGo live web search with TTL caching, and Graphify AST knowledge graph queries (`graph_stats`, `graph_explain`, `graph_path`, `graph_update`).

### 10. Speculative Generation, Task Planner & Kernel Job Objects
* **Modules:** [`core/speculative.py`](core/speculative.py), [`core/task_planner.py`](core/task_planner.py), [`src/modules/planner.js`](src/modules/planner.js), [`src-tauri/src/lib.rs`](src-tauri/src/lib.rs)
* **Capability:** Preemptive speculative turn drafting, compound directive decomposition with rollback tracking, and kernel `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` lifecycle management.

### 11. Voice Mode Router, Global Push-to-Talk & Delayed-Render Clipboard
* **Modules:** [`voice/mode_router.py`](voice/mode_router.py), [`voice/text_postprocess.py`](voice/text_postprocess.py), [`src-tauri/src/hotkey_ptt.rs`](src-tauri/src/hotkey_ptt.rs), [`src-tauri/src/paste_tx.rs`](src-tauri/src/paste_tx.rs)
* **Capability:** Fast deterministic `command` vs. `discussion` voice routing without LLM calls, global Push-to-Talk (`ctrl+shift+space` / `JARVIS_PTT_HOTKEY` via `handy-keys`), and receipt-sequenced delayed-render clipboard paste with automatic clipboard restoration.

### 12. Department & Swarm Agents (Legal & BizDev)
* **Modules:** [`core/swarm_engine.py`](core/swarm_engine.py), [`src-tauri/src/swarm.rs`](src-tauri/src/swarm.rs), [`agents/legal/`](agents/legal/), [`agents/bizdev/`](agents/bizdev/), [`src/modules/tirupatiWorkflow.js`](src/modules/tirupatiWorkflow.js)
* **Capability:** Multi-agent swarm task dispatch (`data/swarm_state.db` + `http://127.0.0.1:5008`), Legal department workflows (`LEG-01` High Court Case, `LEG-02` Tirupati Court Case, `LEG-03` Company Policies + Playwright court scrapers), and BizDev agents (`BIZ-01` Job Scout, `BIZ-02` Company Project Manager, `BIZ-03` Freelance Scout).
