# JARVIS Agent Architecture & Multi-Agent Roadmap

This document outlines the cognitive architecture of JARVIS, its dynamically discovered AI provider catalogs, the core subsystem agents, and the 11-Department / 33-Agent Swarm roster. All runtime state—including timezone, geolocation, weather, phone discovery, and contacts—is resolved dynamically.

---

## ⚡ 1. Finalized Component Matrix

| Component | Primary (Local / Active) | Fallback (Failover) | Technical Role |
| :--- | :--- | :--- | :--- |
| **Real-Time Voice Pipeline** | **Voice Mode Router + Pipecat + Kokoro** (`voice/mode_router.py`, `voice/pipecat_voice_agent.py`, `src/modules/voicePipeline.js`) | Local Audio Loop | Manages full-duplex audio streams, Silero VAD, `openWakeWord` (`hey_jarvis`), barge-in, and deterministic turn handling. |
| **Audio Enhancement** | **WebRTC AEC3 (`pyaec`)** (`voice/audio_enhancer.py`) | Direct PCM Pass-Through | Acoustic echo cancellation on 16 kHz mono PCM. |
| **Speaker Verification** | **ECAPA-TDNN** (`voice/ecapa_verifier.py`) | Open Access (Unenrolled) | 192-d SpeechBrain speaker embeddings with anti-spoofing liveness checks. |
| **Speech-to-Text (STT)** | **Faster-Whisper / Moonshine** (Local) | **Web Speech API** (Browser) | Local offline & browser transcription. |
| **Text-to-Speech (TTS)** | **Kokoro-82M ONNX (`kokoro-v0_19.onnx`)** | **Piper ONNX (`en_GB-alan-medium.onnx`) + Windows SAPI5** | Studio-quality local neural synthesis (`kokoro_onnx` -> `piper` -> `pyttsx3`). |
| **Core LLM** | Configured Cloud Catalogs (Groq, Google, FreeModel) | Other available configured providers | Runtime discovery, task-aware selection, monitoring, and fallback without pinned model IDs. |
| **Database & Vectors** | Local SQLite / FTS5 + 128-d Hash Embeddings | Local JSONL buffer | Local memory and retrieval. |
| **Long-Term Memory** | Central Memory Manager *(SQLite)* | Local JSONL Write-Ahead Log | Stores facts, preferences, conversations, and confirmed actions locally. |
| **RAG & Citations** | **Hybrid RAG Engine** (`memory/rag_engine.py`, `memory/knowledge_graph.py`) | Local Document Cache | BM25/TF-IDF reranking + 1-hop Knowledge Graph expansion with strict page/document citations. |
| **Live Web Research** | **Tavily Search API** (`tools/web_search.py`) | DuckDuckGo | Real-time news and factual validation with cited URLs and TTL caching. |
| **Browser Automation** | **Playwright Controller** (`tools/playwright_browser.py`) | Default System Browser | Persistent Chromium automation via local HTTP control on port `5006`. |
| **Telemetry & Metrics** | **Custom Pipeline Profiler** (`core/telemetry.py`) | Built-in | Tracks live Time-To-First-Audio (TTFA) and probes local service health. |
| **Security & Safety** | **Windows DPAPI Vault + Safety/Control Bus** (`crypt32.dll`, `safety.rs`, `control_bus.rs`, `local_auth.py`) | `.env.local` / `.env` | Hardware-bound credential encryption, `:5008` token auth, emergency abort, and destructive command guards. |

---

## 🧠 2. Cognitive Multi-Tier Brain Hierarchy

JARVIS uses a **Central Dynamic Model Architecture** (`core/llm_client.py`) with prompt-injection sanitization, secret redaction, circuit-breaker reliability (`core/reliability.py`), and sliding-window context compression:

```mermaid
flowchart TD
    User([User Voice / Text]) --> VoiceEngine[Pipecat Voice Engine / Faster-Whisper]
    VoiceEngine --> ContextInjector[Dynamic Local Timezone & Hardware Context]
    ContextInjector --> BrainRouter{Discover and evaluate available providers}
    
    BrainRouter --> Providers[Configured cloud and local provider catalogs]
    Providers --> Evaluator[Availability, capability, context, speed, and task fit]
    Evaluator --> Selector[Select and monitor best suitable candidate]
    Selector --> Fallback[Try next suitable candidate on failure]

    Fallback --> Dispatcher[Multi-Agent Action Dispatcher]

    Dispatcher --> FastPath[Win32 / Desktop Intel & Control Bus]
    Dispatcher --> Subagents[Specialized Subagents & Swarm]
    Dispatcher --> AudioStream[Kokoro-82M / Piper / Windows SAPI5]
```

### Dynamic Model Discovery and Selection
`core/model_selector.py` discovers catalog IDs from configured OpenAI-compatible provider catalogs (`GROQ`, `GOOGLE`, `FREEMODEL`), and `core/local_router.py` supports local-first routing (Ollama, Faster-Whisper, Kokoro -> Piper). It probes candidates, evaluates measured performance and task suitability, selects the highest-scoring available candidate (`GROQ` -> `GOOGLE` -> others), and retries the next candidate after failures. Model IDs are runtime data and do not determine ranking.

---

## 🤖 3. Core Subsystem Orchestration Roster

```mermaid
flowchart LR
    Dispatcher[JARVIS Dispatcher] --> Agent1[Voice & Audio Agent\nPipecat + Anti-Collision + ECAPA]
    Dispatcher --> Agent2[Memory, RAG & KG Agent\nCentral Memory Manager + Graphify]
    Dispatcher --> Agent3[Web Research Agent\nTavily + DuckDuckGo]
    Dispatcher --> Agent4[Desktop Intel, Safety & Control Bus\nWGC + UIA + OCR + control_bus.rs]
    Dispatcher --> Agent5[Phone Sync Radar Agent\nADB QR & mDNS Auto-Detect]
    Dispatcher --> Agent6[Sentinel Telemetry Agent\nHardware, Geo & Latency Profiler]
    Dispatcher --> Agent7[Vision & Gesture Agent\nVision LLM + MediaPipe WASM]
    Dispatcher --> Agent8[Task Planner Agent\nChained Execution & Rollback]
    Dispatcher --> Agent9[Skills, Swarm & Browser Agent\n11-Dept Swarm + Playwright]
```

### 1. Pipecat Voice Agent, Anti-Collision Arbiter & Speaker Verification
* **Locations:** [`voice/pipecat_voice_agent.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/voice/pipecat_voice_agent.py), [`voice/audio_device_binding.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/voice/audio_device_binding.py), [`voice/audio_enhancer.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/voice/audio_enhancer.py), [`voice/ecapa_verifier.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/voice/ecapa_verifier.py), [`voice/mode_router.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/voice/mode_router.py), [`voice/text_postprocess.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/voice/text_postprocess.py), [`voice/tts_piper.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/voice/tts_piper.py), [`scripts/neural_tts_service.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/scripts/neural_tts_service.py), [`src/modules/voicePipeline.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/modules/voicePipeline.js), [`src/modules/soundscape.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/modules/soundscape.js), [`src-tauri/src/hotkey_ptt.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/hotkey_ptt.rs), [`src/main.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/main.js)
* **Responsibility:** Full-duplex audio pipeline, Silero VAD + `openWakeWord` (`hey_jarvis`), WebRTC AEC3 (`pyaec`) echo cancellation, ECAPA-TDNN speaker verification, fast deterministic command/discussion mode routing, streaming Kokoro-82M (`:5000`) / Piper / SAPI5 TTS, Web Audio UI soundscape synthesizer, global Push-to-Talk hotkey (`ctrl+shift+space` via `handy-keys`), system audio ducking (`set_system_ducking`), Promise-locked `processDirective`, and `stopAllSpokenAudio()` instant barge-in.

### 2. Memory Persistence, RAG & Knowledge Graph Agent
* **Locations:** [`memory/memory_manager.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/memory/memory_manager.py), [`memory/rag_engine.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/memory/rag_engine.py), [`memory/knowledge_graph.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/memory/knowledge_graph.py), [`memory/sync_queue.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/memory/sync_queue.py), [`src-tauri/src/lib.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/lib.rs)
* **Responsibility:** Manages central SQLite memory (`data/jarvis_memory.db` across 5 stores with FTS5 + 128-d hash embeddings), zero-LLM knowledge graph extraction & Graphify `graphify-out/graph.json` symbol/path queries, and local BM25/TF-IDF retrieval.

### 3. Web Research Agent
* **Locations:** [`tools/web_search.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/tools/web_search.py), [`core/url_safety.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/core/url_safety.py), [`src-tauri/src/lib.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/lib.rs)
* **Responsibility:** Executes real-time web searches via Tavily API with source URLs, webpage extraction, SSRF validation, and TTL caching, failing over to DuckDuckGo when offline or unconfigured.

### 4. Desktop Intelligence, Safety, Control Bus & Permissions Agent
* **Locations:** [`src-tauri/src/desktop_intel.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/desktop_intel.rs), [`src-tauri/src/win_control.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/win_control.rs), [`src-tauri/src/control_bus.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/control_bus.rs), [`src-tauri/src/safety.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/safety.rs), [`src-tauri/src/permissions.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/permissions.rs), [`src-tauri/src/paste_tx.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/paste_tx.rs), [`src-tauri/src/lib.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/lib.rs)
* **Responsibility:** Multi-monitor enumeration, Windows Graphics Capture (WGC) with GDI fallback, Win32 UIA (`EnumChildWindows`) coordinate-free control targeting, live-context loop (`jarvis://live-context`) & post-action verification, Windows Native OCR, receipt-sequenced delayed-render clipboard paste, validated `jarvis.<domain>.<action>` control bus, emergency abort, destructive command blocking, permission policy enforcement, and kernel Job Object lifecycle management.

### 5. Phone Sync & Device Radar Agent
* **Locations:** [`src-tauri/src/lib.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/lib.rs), [`src/modules/dialer.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/modules/dialer.js), [`src/modules/notifications.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/modules/notifications.js), [`src/main.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/main.js), [`data/telephone_directory.json`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/data/telephone_directory.json)
* **Responsibility:** Generates high-contrast 37x37 QR pairing codes, polls ADB USB/wireless targets via mDNS (`_adb._tcp` and `_adb-tls-connect._tcp`) without static IP or device fallbacks, and manages dynamic phone calls and mirrored notifications.

### 6. Sentinel Hardware, Geolocation & Telemetry Agent
* **Locations:** [`core/telemetry.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/core/telemetry.py), [`core/context.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/core/context.py), [`src/modules/telemetry.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/modules/telemetry.js), [`src/main.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/main.js), [`src-tauri/src/lib.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/lib.rs)
* **Responsibility:** Samples live CPU, RAM, GPU, and network RX/TX counters, probes active local services, injects dynamic host timezone, resolves live IP geolocation (`ipapi.co` / `ipwho.is` / `get.geojs.io`) + Open-Meteo weather, and applies Page Visibility frame throttling.

### 7. Multimodal Vision, Gesture Control & Optical Object Detection Agent
* **Locations:** [`src-tauri/src/lib.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/lib.rs), [`src/main.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/main.js), [`src/modules/gestureControl.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/modules/gestureControl.js), [`src/vendor/mediapipe/models/`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/vendor/mediapipe/models/), [`src/vendor/mediapipe/wasm/`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/vendor/mediapipe/wasm/)
* **Responsibility:** In-memory screen capture sent to a dynamically selected vision-capable configured model with UI Automation context, on-device MediaPipe WASM object detection/classification/holistic tracking (`efficientdet_lite0.tflite`, `efficientnet_lite0.tflite`, `holistic_landmarker.task`), and CPU-only webcam gesture PC control (`OneEuroFilter1D` + clutch/hysteresis state machine).

### 8. Autonomous Task Planner & Chained Execution Agent
* **Locations:** [`core/task_planner.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/core/task_planner.py), [`src/modules/planner.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/modules/planner.js), [`src-tauri/src/lib.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/lib.rs)
* **Responsibility:** Decomposes compound multi-action requests into dependency-sequenced atomic steps (`execute_task_pipeline`) with permission filtering and compensatory rollback on failure.

### 9. Dynamic Skills, Swarm & Browser Automation Agent
* **Locations:** [`core/skills_registry.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/core/skills_registry.py), [`skills/`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/skills/), [`core/swarm_engine.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/core/swarm_engine.py), [`src-tauri/src/swarm.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/swarm.rs), [`src/modules/agentRing.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/modules/agentRing.js), [`src/modules/agentSwarm.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/modules/agentSwarm.js), [`tools/playwright_browser.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/tools/playwright_browser.py), [`tools/dev_tools.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/tools/dev_tools.py)
* **Responsibility:** Hot-loads custom JSON macros from `skills/`, coordinates the 11-department / 33-agent swarm (`data/swarm_state.db` + `:5008`), exposes persistent Chromium Playwright automation on port `5006`, and runs developer/Graphify environment diagnostics.

---

## 🌐 4. 11-Department / 33-Agent Swarm Roster (`core/swarm_engine.py`)

Persisted in `data/swarm_state.db` and rendered in the Agent Mode Radial Swarm HUD (`src/modules/agentSwarm.js`):

| Department | Lead | Agent IDs | Focus |
| :--- | :--- | :--- | :--- |
| **Engineering** | `Forge-E1` | `ENG-01`, `ENG-02`, `ENG-03` | Desktop UIA (`desktop_intel.rs`), Full-Stack Builder (`lib.rs`), Dev Tools (`dev_tools.py`) |
| **Design** | `Aether-D2` | `DES-01`, `DES-02`, `DES-03` | UI/UX (`agentSwarm.js`), Motion & Ring FX (`agentRing.js`), Audio & HUD (`soundscape.js`) |
| **DevOps** | `Atlas-O3` | `OPS-01`, `OPS-02`, `OPS-03` | Service Supervisor (`telemetry.py`), Phone Radar (`lib.rs`), WAL Sync (`sync_queue.py`) |
| **AI** | `Nexus-A4` | `AIA-01`, `AIA-02`, `AIA-03` | LLM & Multi-Tier Router (`llm_client.py`), Skills Bot (`skills_registry.py`), Voice Mode (`mode_router.py`) |
| **Cybersecurity** | `Aegis-S5` | `SEC-01`, `SEC-02`, `SEC-03` | Permissions Guard (`permissions.rs`), Speaker & Liveness (`ecapa_verifier.py`), Injection & Vault Audit (`llm_client.py`) |
| **QA** | `Sentinel-Q6` | `QAT-01`, `QAT-02`, `QAT-03` | Regression & Suite QA (`tests/`), Playwright Verifier (`playwright_browser.py`), Approval Gate QA (`swarm_engine.py`) |
| **Research** | `Vanguard-R7` | `RES-01`, `RES-02`, `RES-03` | Web & Market Scout (`web_search.py`), RAG & Citation Analyst (`rag_engine.py`), Memory Lead (`memory_manager.py`) |
| **Marketing** | `Prism-M8` | `MKT-01`, `MKT-02`, `MKT-03` | SEO & Growth (`persona.py`), Content & Copy (`ai.js`), Social & Video (`neural_tts_service.py`) |
| **BizDev** | `Lexis-B9` | `BIZ-01`, `BIZ-02`, `BIZ-03` | Job Scout (`job_scout.py`), Company Project Manager (`project_manager.py`), Freelance Scout (`freelance_scout.py`) |
| **Legal** | `Lex-L10` | `LEG-01`, `LEG-02`, `LEG-03` | High Court Case (`high_court_case.py`), Tirupati Court Case (`tirupati_court_case.py`), Company Policies (`company_policies.py`) |
| **Finance** | `Steward-F11` | `FIN-01`, `FIN-02`, `FIN-03` | Budget & Cost (`swarm_engine.py`), Billing & Invoice (`task_planner.py`), Token Spend (`telemetry.py`) |

### Legal Department Agent Definitions
Backed by Playwright court update scrapers, SQLite databases in `JarvisDB/AgentMode/agents/legal/`, and the HUD workflow module [`src/modules/tirupatiWorkflow.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/modules/tirupatiWorkflow.js):
* [`High Court Case`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/high-court-case.md) (`LEG-01` — [`high_court_case.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/high_court_case.py), [`high_court_update.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/high_court_update.py), [`high_court_case_db.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/high_court_case_db.py))
* [`Tirupati Court Case`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/tirupati-court-case.md) (`LEG-02` — [`tirupati_court_case.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/tirupati_court_case.py), [`tpty_court_update.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/tpty_court_update.py), [`tpty_court_update_db.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/tpty_court_update_db.py))
* [`Company Policies`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/company-policies.md) (`LEG-03` — [`company_policies.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/company_policies.py))

### BizDev Department Agent Definitions
Specialized agents in [`agents/bizdev/`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/bizdev/) inheriting from [`base.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/bizdev/base.py):
* [`Job Scout`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/bizdev/job_scout.py) (`BIZ-01`) — Finds and tracks relevant job opportunities, requirements, and next actions.
* [`Company Project Manager`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/bizdev/project_manager.py) (`BIZ-02`) — Creates, prioritizes, and tracks company projects, milestones, owners, and deadlines.
* [`Freelance Scout`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/bizdev/freelance_scout.py) (`BIZ-03`) — Evaluates freelance projects/clients, prepares bid angles, and tracks proposals.

---

## 🎯 5. Dynamic Provider Ranking

| Model | Size / Context | Priority | Where & When Allotted | Purpose |
| :--- | :--- | :--- | :--- | :--- |
| **Live ranked P1** | **Dynamic** | **System + Agent** | Both modes and swarm agents | Automatically selected from measured speed, latency, availability, and quality. |
| **Ranked P2-P10** | **Dynamic** | **Automatic fallback** | Both modes and swarm agents | Used in priority order when the primary fails or becomes unavailable. |

---

## 📜 6. Build, Deployment & Verification Rules

1. **Always Update `Jarvis.exe`:** Always update `C:\Users\Chowdary\Desktop\Project\Jarvis\Jarvis.exe` after builds; when `Jarvis.exe` is running, stop the running process and replace it with the newly built binary (`npm run build:exe`).
2. **Full Update, Rebuild & Verification Gate:** Proceed with all updates, rebuild the `.exe`, and thoroughly test every task and feature. Verify that everything is working correctly before closing the tasks, then update the user with the final status.
