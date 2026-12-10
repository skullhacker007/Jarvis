# JARVIS Skills & Capabilities Specification

This document details the complete functional skills, system actions, control-bus domains, execution pathways, and expansion protocols supported by the JARVIS runtime. All telemetry, location, device discovery, and skill manifests are resolved dynamically at runtime.

---

## ⚡ 1. Finalized Component Matrix

| Component | Primary (Local / Active) | Fallback (Failover) | Technical Role |
| :--- | :--- | :--- | :--- |
| **Real-Time Voice Pipeline** | **Voice Mode Router + Pipecat + Kokoro** (`voice/mode_router.py`, `voice/pipecat_voice_agent.py`, `src/modules/voicePipeline.js`) | Local Audio Loop | Manages full-duplex audio streams, Silero VAD, `openWakeWord` (`hey_jarvis`), barge-in, and deterministic turn handling. |
| **Audio Enhancement** | **WebRTC AEC3 (`pyaec`)** (`voice/audio_enhancer.py`) | Direct PCM Pass-Through | Acoustic echo cancellation on 16 kHz mono PCM. |
| **Speaker Verification** | **ECAPA-TDNN** (`voice/ecapa_verifier.py`) | Open Access (Unenrolled) | 192-d SpeechBrain speaker embeddings with anti-spoofing liveness checks. |
| **Speech-to-Text (STT)** | **Faster-Whisper / Moonshine** (Local) | **Web Speech API** (Browser) | Local offline & browser transcription. |
| **Text-to-Speech (TTS)** | **Kokoro-82M ONNX (`kokoro-v0_19.onnx`)** | **Piper ONNX (`en_GB-alan-medium.onnx`) + Windows SAPI5** | Studio-quality local neural synthesis (`kokoro_onnx` -> `piper` -> `pyttsx3`). |
| **Core LLM** | Configured Cloud Catalogs (Groq, Google, FreeModel) | Other available configured providers | Models are discovered and evaluated at runtime without pinned model IDs. |
| **Database & Vectors** | Local SQLite / FTS5 + 128-d Hash Embeddings | Local JSONL buffer | Local memory and document retrieval. |
| **Long-Term Memory** | Central Memory Manager *(SQLite)* | Local JSONL Write-Ahead Log | Stores facts, preferences, conversations, and confirmed actions locally across 5 stores. |
| **RAG & Citations** | **Hybrid RAG Engine** (`memory/rag_engine.py`, `memory/knowledge_graph.py`) | Local Document Cache + BM25/TF-IDF | BM25/TF-IDF reranking and 1-hop Knowledge Graph expansion with strict citations. |
| **Vision & Gestures** | **MediaPipe Tasks Vision** (`src/vendor/mediapipe/`) + **WGC / UIA / Native OCR** | CPU Delegate / GDI Fallback | On-device `holistic_landmarker.task`, `efficientdet_lite0.tflite`, `efficientnet_lite0.tflite`, One-Euro Filter PC control, and Win32 screen intelligence. |
| **Live Web Research** | **Tavily Search API** (`tools/web_search.py`) | DuckDuckGo | Real-time news and factual validation with cited URLs and TTL caching. |
| **Browser Automation** | **Playwright Controller** (`tools/playwright_browser.py`) | Default System Browser | Persistent Chromium automation via local HTTP control on port `5006`. |
| **Telemetry & Metrics** | **Custom Pipeline Profiler** (`core/telemetry.py`) | Built-in | Tracks live Time-To-First-Audio (TTFA) and probes local service health. |
| **Security & Safety** | **Windows DPAPI Vault + Safety & Control Bus** (`crypt32.dll`, `safety.rs`, `control_bus.rs`, `local_auth.py`) | `.env.local` / `.env` | Hardware-bound credential encryption, `:5008` token auth, emergency abort, and destructive command guards. |

---

## 🎯 2. Master Action Taxonomy

| Action ID | Description | Target Syntax | Example Directives |
| :--- | :--- | :--- | :--- |
| `open_app` | Launches a Windows application or executable. | Application slug, URI, or executable name. | *"open notepad"*, *"launch vs code"*, *"start chrome"* |
| `close_app` | Gracefully closes or terminates an active process. | Application name or process image name. | *"close notepad"*, *"terminate chrome"*, *"kill calculator"* |
| `focus_app` | Restores and brings an active taskbar window to the foreground. | Window title or process name substring. | *"focus code"*, *"switch to spotify"*, *"bring up terminal"* |
| `run_cmd` | Executes a shell command or opens a URL (subject to `safety.rs` guards). | Shell command string or URL. | *"open youtube"*, *"run ipconfig"*, *"open downloads"* |
| `system_ctrl` | Modifies Windows workstation state or audio levels. | Specific system control verbs. | *"lock pc"*, *"mute audio"*, *"volume up"*, *"screenshot"* |
| `click_element` | Coordinate-free control click via UI Automation. | Control text, button label, or accessibility name. | *"click submit"*, *"click save button"*, *"press ok"* |
| `web_search` | Real-time web research with verified URL citations. | Search query. | *"search latest tech news"*, *"what is the stock price of NVDA"* |
| `memory_store` | Stores a fact in the local SQLite memory manager. | Text note or fact statement. | *"remember that my phone is pixel 9"*, *"store note"* |
| `memory_recall` | Searches local memory for relevant facts and context. | Search topic or query. | *"recall phone model"*, *"what did I say about..."* |
| `rag_query` | Queries local documents via Hybrid RAG (BM25/TF-IDF + Knowledge Graph) with citations. | Question or research topic. | *"search knowledge base for quarterly report"* |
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
* **Capability:** Dynamically injects the host's live local timezone, date, clock, and CPU/RAM metrics into every prompt. Weather telemetry resolves coordinates dynamically via IP geolocation (`ipapi.co` / `ipwho.is` / `get.geojs.io`) and queries Open-Meteo live—returning `--°C` when offline rather than fabricating estimates.

### 2. Socratic Debate, Persona & Reliability
* **Modules:** [`core/persona.py`](core/persona.py), [`core/reliability.py`](core/reliability.py)
* **Capability:** Enforces critical thinking, logic flaw detection, and counter-argument generation without generic robotic boilerplate, keeping voice replies concise (1 to 3 sentences), backed by circuit-breaker and retry wrappers.

### 3. Unified Anti-Collision Voice Matrix & Audio Enhancement
* **Modules:** [`src/main.js`](src/main.js), [`voice/pipecat_voice_agent.py`](voice/pipecat_voice_agent.py), [`voice/audio_enhancer.py`](voice/audio_enhancer.py), [`voice/ecapa_verifier.py`](voice/ecapa_verifier.py)
* **Capability:** Promise-wrapped turn execution (`processDirective`), `stopAllSpokenAudio()`, system audio ducking (`set_system_ducking`), WebRTC AEC3 (`pyaec`) echo cancellation, and ECAPA-TDNN speaker verification.

### 4. Neural Local Voice Synthesis (Kokoro-82M & Piper)
* **Modules:** [`scripts/neural_tts_service.py`](scripts/neural_tts_service.py), [`voice/tts_piper.py`](voice/tts_piper.py)
* **Capability:** Local HTTP neural TTS daemon serving Kokoro-82M ONNX (`kokoro-v0_19.onnx`) on `localhost:5000`, with Piper TTS and Windows SAPI5 fallbacks.

### 5. Windows DPAPI Vault, Safety Guards, Control Bus & Permissions
* **Modules:** [`src-tauri/src/lib.rs`](src-tauri/src/lib.rs), [`src-tauri/src/control_bus.rs`](src-tauri/src/control_bus.rs), [`src-tauri/src/safety.rs`](src-tauri/src/safety.rs), [`src-tauri/src/permissions.rs`](src-tauri/src/permissions.rs), [`core/local_auth.py`](core/local_auth.py), [`config.py`](config.py)
* **Capability:** Encrypts API keys via `CryptProtectData` (`crypt32.dll`) into `data/vault.enc`, enforces `:5008` bearer token auth, routes actions over the validated `jarvis.<domain>.<action>` control bus (`voice`, `hud`, `memory`, `swarm`, `browser`, `phone`, `planner`, `settings`, `win`), supports instant emergency abort (`trigger_emergency_abort` / `reset_emergency_abort`), permanently blocks destructive delete/format/memory-clear commands, and enforces `Allow` / `Ask` / `Deny` permissions.

### 6. Local Memory & Document Retrieval
* **Modules:** [`memory/memory_manager.py`](memory/memory_manager.py), [`memory/rag_engine.py`](memory/rag_engine.py), [`memory/knowledge_graph.py`](memory/knowledge_graph.py), [`memory/sync_queue.py`](memory/sync_queue.py)
* **Capability:** SQLite-backed memory (`data/jarvis_memory.db` with FTS5 + 128-d hash embeddings across 5 stores) paired with local BM25/TF-IDF and Knowledge Graph document retrieval.

### 7. Desktop Intelligence, Live Loop, WGC Capture & Native OCR
* **Modules:** [`src-tauri/src/desktop_intel.rs`](src-tauri/src/desktop_intel.rs), [`src-tauri/src/win_control.rs`](src-tauri/src/win_control.rs)
* **Capability:** Multi-monitor enumeration, Windows Graphics Capture (WGC) with GDI fallback, Win32 UIA element inspection, Windows Native OCR, throttled `jarvis://live-context` focus tracking, and post-action window/UIA verification.

### 8. Dynamic Phone Sync Radar & Directory
* **Modules:** [`src-tauri/src/lib.rs`](src-tauri/src/lib.rs), [`src/modules/dialer.js`](src/modules/dialer.js), [`src/main.js`](src/main.js), [`data/telephone_directory.json`](data/telephone_directory.json)
* **Capability:** Generates 37x37 QR pairing codes, discovers Android devices via USB ADB and mDNS (`_adb._tcp`, `_adb-tls-connect._tcp`) without static device/IP fallbacks, and manages contacts dynamically.

### 9. Playwright Browser, Developer & Graphify Diagnostics
* **Modules:** [`tools/playwright_browser.py`](tools/playwright_browser.py), [`tools/dev_tools.py`](tools/dev_tools.py), [`tools/web_search.py`](tools/web_search.py), [`memory/knowledge_graph.py`](memory/knowledge_graph.py)
* **Capability:** Persistent Chromium automation on port `5006`, environment health diagnostics, Tavily + DuckDuckGo live web search with TTL caching, and Graphify AST knowledge graph queries (`graph_stats`, `graph_explain`, `graph_path`, `graph_update`).

### 10. Task Planner & Kernel Job Objects
* **Modules:** [`core/task_planner.py`](core/task_planner.py), [`src/modules/planner.js`](src/modules/planner.js), [`src-tauri/src/lib.rs`](src-tauri/src/lib.rs)
* **Capability:** Compound directive decomposition with rollback tracking, and kernel `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` lifecycle management.

### 11. Voice Mode Router, Global Push-to-Talk & Delayed-Render Clipboard
* **Modules:** [`voice/mode_router.py`](voice/mode_router.py), [`voice/text_postprocess.py`](voice/text_postprocess.py), [`src-tauri/src/hotkey_ptt.rs`](src-tauri/src/hotkey_ptt.rs), [`src-tauri/src/paste_tx.rs`](src-tauri/src/paste_tx.rs)
* **Capability:** Fast deterministic `command` vs. `discussion` voice routing without LLM calls, global Push-to-Talk (`ctrl+shift+space` / `JARVIS_PTT_HOTKEY` via `handy-keys`), and receipt-sequenced delayed-render clipboard paste with automatic clipboard restoration.

### 12. Department & Swarm Agents (11 Departments / 33 Agents, Legal & BizDev)
* **Modules:** [`core/swarm_engine.py`](core/swarm_engine.py), [`src-tauri/src/swarm.rs`](src-tauri/src/swarm.rs), [`src/modules/agentSwarm.js`](src/modules/agentSwarm.js), [`agents/legal/`](agents/legal/), [`agents/bizdev/`](agents/bizdev/), [`src/modules/tirupatiWorkflow.js`](src/modules/tirupatiWorkflow.js)
* **Capability:** Multi-agent swarm task dispatch (`data/swarm_state.db` + `http://127.0.0.1:5008`) across 11 departments and 33 agents, Legal department workflows (`LEG-01` High Court Case, `LEG-02` Tirupati Court Case, `LEG-03` Company Policies + Playwright court scrapers), and BizDev agents (`BIZ-01` Job Scout, `BIZ-02` Company Project Manager, `BIZ-03` Freelance Scout).

### 13. On-Device MediaPipe Vision, Webcam Gesture PC Control & Soundscape
* **Modules:** [`src/modules/gestureControl.js`](src/modules/gestureControl.js), [`src/modules/soundscape.js`](src/modules/soundscape.js), [`src/main.js`](src/main.js), [`src/vendor/mediapipe/models/`](src/vendor/mediapipe/models/)
* **Capability:** Runs local MediaPipe WASM models (`holistic_landmarker.task` for face/pose/hand landmarks, `efficientdet_lite0.tflite` for 2D object detection, `efficientnet_lite0.tflite` for image classification), smooths hand coordinates via a One-Euro Filter + clutch/hysteresis state machine for hands-free cursor/scroll control, and synthesizes sci-fi HUD audio cues purely via Web Audio API oscillators.
