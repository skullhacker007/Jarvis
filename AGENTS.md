# JARVIS Agent Architecture & Multi-Agent Roadmap

This document outlines the cognitive architecture of JARVIS, its dynamically discovered AI provider catalogs, and the multi-agent orchestration roster. All runtime state—including timezone, geolocation, weather, phone discovery, and contacts—is resolved dynamically.

---

## ⚡ 1. Finalized Component Matrix

| Component | Primary (Online) | Fallback (Offline / Failover) | Technical Role |
| :--- | :--- | :--- | :--- |
| **Real-Time Voice Pipeline** | **Voice Mode Router + Deepgram/Kokoro** (`voice/mode_router.py`, `src/modules/voicePipeline.js`) | Local Audio Loop | Manages full-duplex audio streams, barge-in, and deterministic turn handling (`pipecat_voice_agent.py` archived). |
| **Audio Enhancement** | **WebRTC AEC3 (`pyaec`) + RNNoise** (`voice/audio_enhancer.py`) | Direct PCM Pass-Through | Acoustic echo cancellation and noise suppression on 16 kHz mono PCM. |
| **Speaker Verification** | **ECAPA-TDNN** (`voice/ecapa_verifier.py`) | Open Access (Unenrolled) | 192-d SpeechBrain speaker embeddings with anti-spoofing liveness checks. |
| **Speech-to-Text (STT)** | **Deepgram Flux** | **Faster-Whisper / Web Speech** (Local) | Real-time streaming transcription with conversational boundary awareness. |
| **Text-to-Speech (TTS)** | **Cartesia Sonic** | **Kokoro-82M ONNX + Piper TTS** | Primary: ~90ms conversational audio. Fallback: studio-quality local neural synthesis. |
| **Core LLM** | Configured provider catalogs | Other available configured providers | Runtime discovery, task-aware selection, monitoring, and fallback without pinned model IDs. |
| **Database & Vectors** | Local SQLite / FTS | Local JSONL buffer | Local memory and retrieval; external database sync is optional and inactive unless configured. |
| **Long-Term Memory** | Central Memory Manager *(SQLite)* | Local JSONL Write-Ahead Log | Stores facts, preferences, conversations, and confirmed actions with optional synchronization. |
| **RAG & Citations** | **LlamaIndex** *(Hybrid Engine)* | Local Document Cache | Vector similarity + SQL full-text search with strict page/document citations. |
| **Live Web Research** | **Tavily Search API** (`tools/web_search.py`) | DuckDuckGo | Real-time news and factual validation with cited URLs and TTL caching. |
| **Browser Automation** | **Playwright Controller** (`tools/playwright_browser.py`) | Default System Browser | Persistent Chromium automation via local HTTP control on port `5006`. |
| **Telemetry & Metrics** | **Custom Pipeline Profiler** (`core/telemetry.py`) | Built-in | Tracks live Time-To-First-Audio (TTFA) and probes local service health. |
| **Security & Secrets** | **Windows DPAPI Vault** (`crypt32.dll`) | `.env.local` / `.env` | Hardware-bound credential encryption at rest without plaintext secrets. |

---

## 🧠 2. Cognitive Multi-Tier Brain Hierarchy

JARVIS uses a **Central Dynamic Model Architecture** (`core/llm_client.py`) with prompt-injection sanitization, secret redaction, and sliding-window context compression:

```mermaid
flowchart TD
    User([User Voice / Text]) --> VoiceEngine[Pipecat Voice Engine / Deepgram Flux]
    VoiceEngine --> ContextInjector[Dynamic Local Timezone & Hardware Context]
    ContextInjector --> BrainRouter{Discover and evaluate available providers}
    
    BrainRouter --> Providers[Configured cloud and local provider catalogs]
    Providers --> Evaluator[Availability, capability, context, speed, and task fit]
    Evaluator --> Selector[Select and monitor best suitable candidate]
    Selector --> Fallback[Try next suitable candidate on failure]

    Fallback --> Dispatcher[Multi-Agent Action Dispatcher]

    Dispatcher --> FastPath[Win32 / Desktop Intel Execution]
    Dispatcher --> Subagents[Specialized Subagents]
    Dispatcher --> AudioStream[Cartesia Sonic / Kokoro-82M / Piper]
```

### Dynamic Model Discovery and Selection
The Python model selector discovers catalog IDs from configured OpenAI-compatible provider catalogs: Groq, Google, FreeModel, and optional ExpLabs or CoArena when their API keys and base URLs are configured. It probes candidates, evaluates measured performance and task suitability, selects the highest-scoring available candidate, and retries the next candidate after failures. Model IDs are runtime data and do not determine ranking.

---

## 🤖 3. Multi-Agent Orchestration Roster

```mermaid
flowchart LR
    Dispatcher[JARVIS Dispatcher] --> Agent1[Voice Agent\nPipecat + Anti-Collision + ECAPA]
    Dispatcher --> Agent2[Speculative Turn Agent\nDraft & Discard Engine]
    Dispatcher --> Agent3[Memory & RAG Agent\nCentral Memory Manager + Sync Queue]
    Dispatcher --> Agent4[Web Research Agent\nTavily + DuckDuckGo]
    Dispatcher --> Agent5[Desktop Intel & UIA Agent\nWGC + UIA + Native OCR]
    Dispatcher --> Agent6[Phone Sync Radar Agent\nADB QR & mDNS Auto-Detect]
    Dispatcher --> Agent7[Sentinel Agent\nHardware & Latency Profiler]
    Dispatcher --> Agent8[Vision Agent\nConfigured vision model + MediaPipe]
    Dispatcher --> Agent9[Task Planner Agent\nChained Execution & Rollback]
    Dispatcher --> Agent10[Skills & Browser Agent\nDynamic Registry + Playwright]
```

### Agent 1: Pipecat Voice Agent, Anti-Collision Arbiter & Speaker Verification
* **Locations:** [`voice/pipecat_voice_agent.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/voice/pipecat_voice_agent.py), [`voice/audio_device_binding.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/voice/audio_device_binding.py), [`voice/audio_enhancer.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/voice/audio_enhancer.py), [`voice/ecapa_verifier.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/voice/ecapa_verifier.py), [`voice/mode_router.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/voice/mode_router.py), [`voice/text_postprocess.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/voice/text_postprocess.py), [`scripts/neural_tts_service.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/scripts/neural_tts_service.py), [`src/modules/voicePipeline.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/modules/voicePipeline.js), [`src-tauri/src/hotkey_ptt.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/hotkey_ptt.rs), [`src/main.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/main.js)
* **Responsibility:** Full-duplex audio pipeline, WebRTC AEC3 (`pyaec`) echo cancellation, ECAPA-TDNN speaker verification, fast deterministic command/discussion mode routing, streaming Kokoro-82M (`:5000`) / Piper TTS, global Push-to-Talk hotkey (`ctrl+shift+space` via `handy-keys`), system audio ducking (`set_system_ducking`), Promise-locked `processDirective`, and `stopAllSpokenAudio()` instant barge-in.

### Agent 2: Speculative Preemptive Generation Agent
* **Locations:** [`core/speculative.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/core/speculative.py), [`src-tauri/src/lib.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/lib.rs)
* **Responsibility:** Observes interim speech tokens and begins speculative draft generation during conversational pauses (>350ms), discarding on intent change or promoting matching prefixes to shave 200–450ms from TTFA.

### Agent 3: Memory Persistence, RAG & Knowledge Graph Agent
* **Locations:** [`memory/memory_manager.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/memory/memory_manager.py), [`memory/rag_engine.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/memory/rag_engine.py), [`memory/knowledge_graph.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/memory/knowledge_graph.py), [`memory/sync_queue.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/memory/sync_queue.py), [`memory/db_postgres.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/memory/db_postgres.py), [`src-tauri/src/lib.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/lib.rs)
* **Responsibility:** Manages central SQLite memory (`data/jarvis_memory.db` across 5 stores with FTS5 + embeddings), zero-LLM knowledge graph extraction & Graphify `graphify-out/graph.json` symbol/path queries, and local retrieval with optional PostgreSQL synchronization behind explicit configuration.

### Agent 4: Web Research Agent
* **Locations:** [`tools/web_search.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/tools/web_search.py), [`src-tauri/src/lib.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/lib.rs)
* **Responsibility:** Executes real-time web searches via Tavily API with source URLs, relevance ranking, webpage extraction, and TTL caching, failing over to DuckDuckGo when offline or unconfigured.

### Agent 5: Desktop Intelligence, UIA & Permissions Agent
* **Locations:** [`src-tauri/src/desktop_intel.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/desktop_intel.rs), [`src-tauri/src/permissions.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/permissions.rs), [`src-tauri/src/paste_tx.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/paste_tx.rs), [`src-tauri/src/lib.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/lib.rs)
* **Responsibility:** Multi-monitor enumeration, Windows Graphics Capture (WGC) with GDI fallback, Win32 UIA (`EnumChildWindows`) coordinate-free control targeting, Windows Native OCR, receipt-sequenced delayed-render clipboard paste, permission policy enforcement, and kernel Job Object lifecycle management.

### Agent 6: Phone Sync & Device Radar Agent
* **Locations:** [`src-tauri/src/lib.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/lib.rs), [`src/main.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/main.js), [`data/telephone_directory.json`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/data/telephone_directory.json)
* **Responsibility:** Generates high-contrast 37x37 QR pairing codes, polls ADB USB/wireless targets via mDNS (`_adb._tcp` and `_adb-tls-connect._tcp`) without static IP or device fallbacks, and manages dynamic phone calls and mirrored notifications.

### Agent 7: Sentinel Hardware, Geolocation & Telemetry Agent
* **Locations:** [`core/telemetry.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/core/telemetry.py), [`core/context.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/core/context.py), [`src/main.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/main.js), [`src-tauri/src/lib.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/lib.rs)
* **Responsibility:** Samples live CPU, RAM, GPU, and network RX/TX counters, probes active local services, injects dynamic host timezone, resolves live IP geolocation + Open-Meteo weather, and applies Page Visibility frame throttling.

### Agent 8: Multimodal Vision & Optical Object Detection Agent
* **Locations:** [`src-tauri/src/lib.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/lib.rs), [`src/main.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/main.js), [`src/vendor/mediapipe/models/`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/vendor/mediapipe/models/)
* **Responsibility:** In-memory screen capture sent to a dynamically selected vision-capable configured model with UI Automation context, plus on-device MediaPipe object detection (`efficientdet_lite0.tflite`, `efficientnet_lite0.tflite`, `holistic_landmarker.task`).

### Agent 9: Autonomous Task Planner & Chained Execution Agent
* **Locations:** [`core/task_planner.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/core/task_planner.py), [`src/modules/planner.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/modules/planner.js), [`src-tauri/src/lib.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/lib.rs)
* **Responsibility:** Decomposes compound multi-action requests into dependency-sequenced atomic steps (`execute_task_pipeline`) with permission filtering and compensatory rollback on failure.

### Agent 10: Dynamic Skills, Swarm & Browser Automation Agent
* **Locations:** [`core/skills_registry.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/core/skills_registry.py), [`skills/`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/skills/), [`core/swarm_engine.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/core/swarm_engine.py), [`src-tauri/src/swarm.rs`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src-tauri/src/swarm.rs), [`src/modules/agentRing.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/modules/agentRing.js), [`src/modules/agentSwarm.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/modules/agentSwarm.js), [`tools/playwright_browser.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/tools/playwright_browser.py), [`tools/dev_tools.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/tools/dev_tools.py)
* **Responsibility:** Hot-loads custom JSON macros from `skills/`, coordinates multi-agent swarm tasks (`data/swarm_state.db` + `:5008`), exposes persistent Chromium Playwright automation on port `5006`, and runs developer/Graphify environment diagnostics.

### Legal Department Agent Definitions

The Legal department has three dedicated agent definitions in [`agents/legal/`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/), backed by Playwright court update scrapers, SQLite databases in `JarvisDB/AgentMode/agents/legal/`, and the HUD workflow module [`src/modules/tirupatiWorkflow.js`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/src/modules/tirupatiWorkflow.js):

* [`High Court Case`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/high-court-case.md) (`LEG-01` — [`high_court_case.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/high_court_case.py), [`high_court_update.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/high_court_update.py), [`high_court_case_db.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/high_court_case_db.py))
* [`Tirupati Court Case`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/tirupati-court-case.md) (`LEG-02` — [`tirupati_court_case.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/tirupati_court_case.py), [`tpty_court_update.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/tpty_court_update.py), [`tpty_court_update_db.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/tpty_court_update_db.py))
* [`Company Policies`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/company-policies.md) (`LEG-03` — [`company_policies.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/legal/company_policies.py))

### BizDev Department Agent Definitions

The BizDev department has three specialized agents in [`agents/bizdev/`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/bizdev/) inheriting from [`base.py`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/bizdev/base.py):

* [`Job Scout`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/bizdev/job_scout.py) (`BIZ-01`) — Finds and tracks relevant job opportunities, requirements, and next actions.
* [`Company Project Manager`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/bizdev/project_manager.py) (`BIZ-02`) — Creates, prioritizes, and tracks company projects, milestones, owners, and deadlines.
* [`Freelance Scout`](file:///C:/Users/Chowdary/Desktop/Project/Jarvis/agents/bizdev/freelance_scout.py) (`BIZ-03`) — Evaluates freelance projects/clients, prepares bid angles, and tracks proposals.

---

## 🎯 4. Optional Local Provider Ranking

| Model | Size / Context | Priority | Where & When Allotted | Purpose |
| :--- | :--- | :--- | :--- | :--- |
| **Live ranked P1** | **Dynamic** | **System + Agent** | Both modes and swarm agents | Automatically selected from measured speed, latency, availability, and quality. |
| **Ranked P2-P10** | **Dynamic** | **Automatic fallback** | Both modes and swarm agents | Used in priority order when the primary fails or becomes unavailable. |

---

## 📜 5. Build, Deployment & Verification Rules

1. **Always Update `Jarvis.exe`:** Always update `C:\Users\Chowdary\Desktop\Project\Jarvis\Jarvis.exe` after builds; when `Jarvis.exe` is running, stop the running process and replace it with the newly built binary (`npm run build:exe`).
2. **Full Update, Rebuild & Verification Gate:** Proceed with all updates, rebuild the `.exe`, and thoroughly test every task and feature. Verify that everything is working correctly before closing the tasks, then update the user with the final status.
