# JARVIS System Logic & Technology Study Notes

Quick-reference study notes mapping **every pipeline flow**, **HUD surface**, and **every technology** used in JARVIS (**What it is → Why we use it → Where it lives**).

---

## 1. End-to-End Flows

### A. Voice Flow (Mic → AI → Speaker)

```text
Mic (Input) — Web Audio API / sounddevice (16 kHz mono PCM)
   |
   v
Audio Cleanup — pyaec (WebRTC AEC3 echo cancellation)
   |
   v
Speech & Wake Check — Silero VAD (32 ms frames) + openWakeWord ("hey_jarvis" ONNX, 80 ms frames)
   |
   v
Owner Check — SpeechBrain ECAPA-TDNN (192-d speaker verification)
   |
   v
STT (Speech-to-Text) — Faster-Whisper / Moonshine (local) or Web Speech API (browser fallback)
   |
   v
Mode Router — voice/mode_router.py (fast deterministic command vs LLM discussion)
   |
   v
AI Model — Dynamic Model Selector (Groq -> Google Gemini -> FreeModel, or local Ollama)
   |
   v
TTS (Text-to-Speech) — Kokoro-82M ONNX (kokoro-v0_19.onnx on :5000) -> Piper ONNX -> Windows SAPI5
   |
   v
Speaker (Output) — Web Audio API / system audio playback (with set_system_ducking)
```

### B. Vision & Gesture Flow (Camera / Screen → Action)

```text
Webcam (Input — Left Holistic Biometric Panel)
   |--> HOLISTIC Tab: MediaPipe Holistic Landmarker (face mesh + pose + hand skeleton)
   |       --> One-Euro Filter + Clutch/Hysteresis State Machine --> Cursor / Scroll / Snap Control
   |
   |--> OBJ Tab: MediaPipe EfficientDet-Lite0 (objects) + EfficientNet-Lite0 (classification)
   |
   |--> SYS Tab: Embedded Windows PowerShell Console

Screen (Input)
   |--> Windows Graphics Capture (WGC) / GDI fallback
   |--> Win32 UI Automation (EnumChildWindows) + Windows Native OCR (Windows.Media.Ocr)
   |--> Vision-capable LLM (multimodal screen understanding)
```

### C. Memory & Knowledge Flow (Question → Context → Answer)

```text
User Query
   |--> Knowledge Graph (1-hop entity expansion via memory/knowledge_graph.py)
   |--> Graphify AST Graph (graphify-out/graph.json symbol/path queries)
   |--> SQLite FTS5 + 128-d Hash Embeddings (data/jarvis_memory.db across 5 stores)
   |--> BM25 / TF-IDF Reranking --> Cited Context --> AI Model
```

### D. Desktop, Control Bus & Automation Flow (UI → Rust → Python → OS)

```text
Hotkey (handy-keys: ctrl+shift+space) / HUD UI (Vanilla JS + WebView2)
   |
   v
Tauri v2 Rust Shell (Jarvis.exe)
   |-- control_bus.rs (validated jarvis.<domain>.<action> dispatch + state)
   |-- safety.rs (emergency abort, audit log, delete/format/memory-clear blocks)
   |-- permissions.rs (Allow / Ask / Deny policy enforcement)
   |-- desktop_intel.rs & win_control.rs (WGC, UIA, OCR, live-context loop, post-action verify)
   |-- paste_tx.rs (receipt-sequenced delayed-render CF_UNICODETEXT paste)
   |-- DPAPI Vault (crypt32.dll -> data/vault.enc) & ADB/mDNS Phone Sync
   |
   +--> :5008 Python AI, Memory & Swarm Server (aiohttp + local_auth token)
   +--> :5000 Python Neural TTS Server (Kokoro-82M -> Piper -> SAPI5)
   +--> :5006 Playwright Browser Server (persistent Chromium automation)
```

---

## 2. Audio, Voice & Speech Technologies

| Technology | Purpose (What we use it for) | Where it is used |
| :--- | :--- | :--- |
| **Web Audio API (`AudioContext`)** | Mic capture, 16 kHz PCM conversion, TTS playback, micro-fade barge-in | `src/modules/voicePipeline.js` |
| **Web Audio Oscillator Synth** | Pure code-generated sci-fi UI click/confirm/alert sounds (no audio files) | `src/modules/soundscape.js` |
| **`sounddevice` + `numpy`** | Python 16 kHz mono audio stream capture/output | `voice/pipecat_voice_agent.py`, `voice/audio_device_binding.py` |
| **`pyaec` (WebRTC AEC3)** | Acoustic Echo Cancellation (removes JARVIS speaker echo from mic) | `voice/audio_enhancer.py` |
| **Silero VAD (`silero-vad`)** | Neural Voice Activity Detection (512-sample / 32 ms frames @ 16 kHz) | `voice/pipecat_voice_agent.py` |
| **openWakeWord (`hey_jarvis` ONNX)** | Offline neural wake-word detection (1280-sample / 80 ms frames) | `voice/pipecat_voice_agent.py` |
| **ECAPA-TDNN (`SpeechBrain`)** | 192-d neural speaker embedding to verify owner's voice | `voice/ecapa_verifier.py` |
| **Faster-Whisper / Moonshine** | Local offline Speech-to-Text (STT) | `voice/pipecat_voice_agent.py`, `core/local_router.py` |
| **Web Speech API** | Browser-level STT fallback | `src/main.js` |
| **Voice Mode Router** | Deterministic local intent check (`command` vs `discussion`) to skip LLM for simple commands | `voice/mode_router.py` |
| **Kokoro-82M ONNX (`kokoro_onnx`)** | Primary local neural TTS (`models/kokoro/kokoro-v0_19.onnx`) | `scripts/neural_tts_service.py`, `voice/tts_piper.py` |
| **Piper TTS (`piper`)** | Secondary local neural TTS fallback (`models/piper/en_GB-alan-medium.onnx`) | `scripts/neural_tts_service.py`, `voice/tts_piper.py` |
| **Windows SAPI5 (`pyttsx3`)** | Emergency offline OS speech fallback if Kokoro and Piper fail | `scripts/neural_tts_service.py`, `voice/tts_piper.py` |
| **Pipecat** | Frame-based full-duplex voice pipeline framework (VAD -> Wake -> ECAPA -> STT) | `voice/pipecat_voice_agent.py` |

---

## 3. Neural Networks, Vision & Gesture Technologies

| Technology / Model | Purpose (What we use it for) | Where it is used |
| :--- | :--- | :--- |
| **MediaPipe Holistic Landmarker** (`holistic_landmarker.task`) | Tracks face mesh, body pose, and hand skeleton landmarks from webcam | `src/main.js`, `src/vendor/mediapipe/models/` |
| **MediaPipe ObjectDetector** (`efficientdet_lite0.tflite`) | Neural 2D bounding-box object detection in `OBJ` camera mode | `src/main.js`, `src/vendor/mediapipe/models/` |
| **MediaPipe ImageClassifier** (`efficientnet_lite0.tflite`) | Neural image/object classification in `OBJ` camera mode | `src/main.js`, `src/vendor/mediapipe/models/` |
| **`@mediapipe/tasks-vision` + WASM** | Runs MediaPipe neural models locally in WebView2 via GPU/CPU WebAssembly | `src/vendor/mediapipe/`, `package.json` |
| **One-Euro Filter + Clutch State Machine** | Smooths jittery hand landmarks into stable mouse cursor movement & gestures | `src/modules/gestureControl.js` |
| **Windows Graphics Capture (WGC) + GDI** | Fast screen/monitor capture (GDI used as fallback) | `src-tauri/src/desktop_intel.rs` |
| **Windows Native OCR (`Windows.Media.Ocr`)** | Offline text extraction from screen captures | `src-tauri/src/desktop_intel.rs` |
| **Win32 UI Automation (`EnumChildWindows`)** | Coordinate-free desktop button/control inspection and clicking | `src-tauri/src/desktop_intel.rs`, `src-tauri/src/win_control.rs` |
| **Vision-Capable LLMs** | Multimodal screen understanding when visual reasoning is needed | `core/model_selector.py`, `src/main.js` |

---

## 4. AI Models, Routing & Planning Technologies

| Technology | Purpose (What we use it for) | Where it is used |
| :--- | :--- | :--- |
| **Groq / Google Gemini / FreeModel** | Configured cloud LLM providers (OpenAI-compatible APIs, priority `GROQ` -> `GOOGLE` -> others) | `core/model_selector.py`, `core/llm_client.py` |
| **Dynamic Model Selector** | Probes providers, ranks P1–P10 by speed/latency/capability/fit, auto-fails over | `core/model_selector.py` |
| **Local-First Audio Router** | Routes STT (Faster-Whisper) and TTS (Kokoro -> Piper) locally with optional Ollama & cloud fallback | `core/local_router.py` |
| **Reliability & Circuit Breakers** | Retry, backoff, and fault-isolation wrappers for external calls | `core/reliability.py` |
| **Autonomous Task Planner** | Splits multi-step requests into ordered steps with rollback on failure | `core/task_planner.py`, `src/modules/planner.js` |
| **Multi-Agent Swarm Engine** | Coordinates 11 departments / 33 agents, tasks, budgets & approval gates via SQLite (`data/swarm_state.db`) | `core/swarm_engine.py`, `src-tauri/src/swarm.rs`, `src/modules/agentSwarm.js` |
| **Context Compressor & Persona** | Sliding-window context trimming + dynamic timezone/weather/hardware injection | `core/context.py`, `core/persona.py` |

---

## 5. Memory, RAG, Databases & Graphs

| Technology | Purpose (What we use it for) | Where it is used |
| :--- | :--- | :--- |
| **SQLite + FTS5** | Local primary database (`data/jarvis_memory.db`) with full-text search across 5 stores (`explicit`, `conversation`, `project`, `action`, `session`) | `memory/memory_manager.py`, `src-tauri/src/swarm.rs` (`rusqlite`) |
| **128-d Lightweight Hashed Vectors** | Local lexical/bag-of-features similarity inside SQLite memory | `memory/memory_manager.py` |
| **BM25 / TF-IDF Reranker** | Reranks retrieved document chunks with exact file/page citations | `memory/rag_engine.py` |
| **Local Knowledge Graph** | Zero-LLM entity/concept graph (`data/knowledge_graph.json`) for 1-hop query expansion | `memory/knowledge_graph.py` |
| **Graphify (Tree-sitter AST)** | Codebase knowledge graph (`graphify-out/graph.json`) for symbol/path/architecture queries | `memory/knowledge_graph.py`, `tools/dev_tools.py` |
| **JSONL Write-Ahead Log** | Offline sync outbox (`data/cache/offline_sync_queue.jsonl`, `memory_outbox.jsonl`) | `memory/sync_queue.py` |

---

## 6. Desktop Shell, Frontend & Windows Native Tech

| Technology | Purpose (What we use it for) | Where it is used |
| :--- | :--- | :--- |
| **Tauri v2 (Rust Edition 2024 + WebView2)** | Compiles `Jarvis.exe`, hosts the web HUD, bridges JS <-> Rust <-> OS | `src-tauri/src/lib.rs`, `src-tauri/src/main.rs` |
| **Tokio + `reqwest` + `serde`** | Rust async runtime, HTTP client, and JSON serialization | `src-tauri/Cargo.toml` |
| **Vanilla JS (ES Modules) + HTML5/CSS3** | Dual System/Agent Mode HUD, Arc Reactor stage, Swarm ring, dialer, telemetry, modals | `src/index.html`, `src/main.js`, `src/modules/*.js` |
| **`aiohttp` (Python)** | Async HTTP & WebSocket servers (`:5008` core, `:5000` TTS, `:5006` browser) | `core/llm_client.py`, `scripts/neural_tts_service.py`, `tools/playwright_browser.py` |
| **`handy-keys` (Rust)** | Global Push-to-Talk hotkey listener (`ctrl+shift+space`) | `src-tauri/src/hotkey_ptt.rs` |
| **Delayed-Render Clipboard (`CF_UNICODETEXT`)** | Safe `Ctrl+V` paste transaction with read-receipt wait and clipboard restore | `src-tauri/src/paste_tx.rs` |
| **Windows Kernel Job Objects** | Auto-kills all child Python/tool processes when `Jarvis.exe` closes | `src-tauri/src/lib.rs` |
| **`sysinfo` (Rust) + `psutil` (Python)** | Live CPU, RAM, GPU, and network RX/TX hardware telemetry | `src-tauri/src/lib.rs`, `core/telemetry.py` |

---

## 7. Security, Auth & Safety

| Technology | Purpose (What we use it for) | Where it is used |
| :--- | :--- | :--- |
| **Windows DPAPI (`crypt32.dll`)** | Windows DPAPI (user/machine-scoped) encryption at rest for API keys (`data/vault.enc`) | `src-tauri/src/lib.rs`, `config.py` |
| **Local Session Bearer Token** | Secures localhost HTTP/WS endpoints on `:5008` (`data/cache/.local_token`) | `core/local_auth.py`, `src/modules/tauriBridge.js` |
| **Safety & Control Bus** | Validated `jarvis.<domain>.<action>` routing, emergency abort (`ABORT_SIGNAL`), audit log, permanent delete/format/memory-clear blocks | `src-tauri/src/control_bus.rs`, `src-tauri/src/safety.rs` |
| **Permissions Policy Engine** | Enforces `Allow` / `Ask` / `Deny` rules before system/desktop actions | `src-tauri/src/permissions.rs`, `core/permissions.py` |
| **SSRF / URL Validator** | Blocks unsafe internal/private network URLs before fetching | `core/url_safety.py` |
| **Prompt Sanitizer & Secret Scrubber** | Neutralizes prompt-injection attempts and strips passwords/keys before saving memory | `core/llm_client.py`, `memory/memory_manager.py` |

---

## 8. Tools, Phone Sync, Web & Domain Agents

| Technology | Purpose (What we use it for) | Where it is used |
| :--- | :--- | :--- |
| **Playwright (Chromium)** | Persistent headless/headed browser automation on `:5006` + court scrapers | `tools/playwright_browser.py`, `agents/legal/` |
| **Tavily Search API + DuckDuckGo** | Live web search with URL citations & TTL cache (DuckDuckGo offline/free fallback) | `tools/web_search.py` |
| **ADB + mDNS + 37×37 QR** | Wireless/USB Android phone discovery (`_adb._tcp`, `_adb-tls-connect._tcp`), calls, notifications | `tools/platform-tools/adb.exe`, `src-tauri/src/lib.rs`, `src/modules/dialer.js` |
| **JSON Dynamic Skills** | Hot-loaded macro triggers (`build_jarvis_exe`, `git_status_check`, etc.) without recompiling | `skills/*.json`, `core/skills_registry.py` |
| **Legal Department Agents (`LEG-01..03`)** | High Court case tracker, Tirupati Court tracker, Company Policies + SQLite DBs + Google Sheets sync | `agents/legal/`, `src/modules/tirupatiWorkflow.js` |
| **BizDev Department Agents (`BIZ-01..03`)** | Job Scout, Company Project Manager, Freelance Scout | `agents/bizdev/` |

---

## 9. Technology Used and Not Used

### A. Technologies We ARE Using (Active Stack)

| Technology | Purpose |
| :--- | :--- |
| **Tauri v2 + Rust (Edition 2024) + WebView2** | Native Windows desktop app (`Jarvis.exe`), IPC bridge, safety/control bus, and web UI host |
| **Vanilla JS (ES Modules) + HTML5/CSS3** | Dual-mode holographic HUD, controls, particle canvas, swarm ring, and modular client logic |
| **Python 3 + `aiohttp`** | Async local HTTP & WebSocket backend servers (`:5008`, `:5000`, `:5006`) |
| **Groq / Google Gemini / FreeModel / Ollama** | Active cloud & local LLM providers (`core/local_router.py` routes to Ollama `llama3.2:3b` / `qwen3.6:35b-a3b`) |
| **Faster-Whisper / Moonshine / Web Speech API** | Local/browser Speech-to-Text (STT) |
| **Kokoro-82M ONNX (`kokoro-v0_19.onnx`)** | Primary local neural Text-to-Speech (TTS) |
| **Web Audio API (`AudioContext`) + `sounddevice`** | Mic capture, 16 kHz PCM audio, TTS playback, and synthesized UI sound effects |
| **`pyaec` (WebRTC AEC3)** | Acoustic Echo Cancellation (removes speaker echo from mic input) |
| **Silero VAD + openWakeWord (`hey_jarvis` ONNX)** | Neural Voice Activity Detection and offline wake-word detection |
| **SpeechBrain ECAPA-TDNN** | 192-d speaker verification to authenticate the owner's voice |
| **Pipecat** | Full-duplex frame-based voice pipeline orchestration |
| **SQLite + FTS5 + `rusqlite`** | Primary local database (`jarvis_memory.db`, `swarm_state.db`, legal DBs) with full-text search |
| **128-d Hashed Vectors + BM25 / TF-IDF** | Local lexical similarity, document search, and citation ranking |
| **Local Knowledge Graph + Graphify (Tree-sitter AST)** | Zero-LLM entity graph (`knowledge_graph.json`) and codebase AST graph (`graphify-out/graph.json`) |
| **Playwright (Chromium)** | Browser automation (`:5006`) and legal court update scrapers |
| **Tavily API + DuckDuckGo** | Live web search with URL citations and offline/free fallback |
| **Windows Graphics Capture (WGC) + GDI + Native OCR + UIA** | Screen capture, offline OCR, and coordinate-free desktop control |
| **`handy-keys` (Rust)** | Global Push-to-Talk hotkey (`ctrl+shift+space`) |
| **Windows DPAPI (`crypt32.dll`)** | Windows DPAPI (user/machine-scoped) secret encryption (`data/vault.enc`) |
| **ADB + mDNS + 37×37 QR** | Wireless/USB Android phone discovery, calls, and notifications |
| **MediaPipe (`HolisticLandmarker`, `EfficientDet-Lite0`, `EfficientNet-Lite0`) + One-Euro Filter** | Active on-device webcam face/pose/hand tracking, object detection, classification, and gesture PC control |
| **`google-auth` (Google Sheets API v4)** | Active service-account auth for Legal court case Google Sheets sync (`agents/legal/tirupati_court_case.py`) |

---

### B. Technologies We Are NOT Using (Idle / Fallback)

| Technology / File | Where it sits in project | Status |
| :--- | :--- | :--- |
| **Piper TTS (`en_GB-alan-medium.onnx`)** | `models/piper/`, `voice/tts_piper.py` | **Tested working, not default** — runs as fallback if Kokoro-82M (`kokoro-v0_19.onnx`) fails or is disabled |
| **Windows SAPI5 (`pyttsx3`)** | `scripts/neural_tts_service.py`, `voice/tts_piper.py` | **Tested working, not default** — emergency fallback if both Kokoro and Piper fail |
| **Archived Asset Generators** | `scripts/_archive/asset_generators/` | **Archived** — one-off offline scripts moved out of active runtime scripts |
