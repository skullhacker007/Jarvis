1. Desktop Shell & Native Windows Runtime (Rust / Tauri v2)
Tauri v2 App Shell (lib.rs, main.rs) — Native Windows WebView2 host (Jarvis.exe) managing IPC commands, Tokio async runtime, reqwest HTTP, and kernel Job Objects.
Desktop Intelligence & UIA (desktop_intel.rs) — Multi-monitor enumeration, Windows Graphics Capture (WGC) with GDI fallback, Win32 UI Automation (EnumChildWindows), and Windows Native OCR.
Permissions Policy Engine (permissions.rs) — Filters and enforces safe vs. destructive desktop/system actions before execution.
Global Push-to-Talk Hotkey (hotkey_ptt.rs) — Low-latency global keyboard shortcut listener via handy-keys.
Clipboard / Paste Automation (paste_tx.rs) — Win32 clipboard and keystroke injection for text transfer into active windows.
Native Swarm Coordinator (swarm.rs) — Rust-side multi-agent task dispatch and coordination.
2. Frontend UI & Client Modules (Vanilla JS / ES Modules / WebView2)
Main HUD & Controller (index.html, main.js, styles.css) — Central UI, Promise-locked processDirective, stopAllSpokenAudio() barge-in, and Page Visibility frame throttling.
Tauri IPC Bridge (tauriBridge.js) — Wraps invoke calls between the frontend HUD and Rust backend.
AI & Voice Pipeline Controllers (ai.js, voicePipeline.js) — Manages streaming LLM turns, voice state machine, and audio playback/interruption.
Agent Ring & Swarm UI (agentRing.js, agentSwarm.js) — Visualizes active subagents and swarm execution state.
Planner, Dialer, Notifications, Telemetry, Soundscape (planner.js, dialer.js, notifications.js, telemetry.js, soundscape.js) — Chained task UI, ADB phone dialer/QR sync, mirrored alerts, live CPU/RAM/GPU/network stats, and audio cues.
On-Device Vision (MediaPipe) (@mediapipe/tasks-vision, src/vendor/mediapipe/models/) — Local efficientdet_lite0.tflite, efficientnet_lite0.tflite, and holistic_landmarker.task object/pose detection.
3. Voice Pipeline, STT & TTS
Pipecat Full-Duplex Voice Agent (pipecat_voice_agent.py) — Bidirectional streaming audio, VAD, interruption handling, and system audio ducking.
Audio Enhancement & Device Binding (audio_enhancer.py, audio_device_binding.py) — WebRTC AEC3 (pyaec) echo cancellation + RNNoise suppression on 16 kHz mono PCM.
Speaker Verification (ecapa_verifier.py) — 192-d SpeechBrain ECAPA-TDNN speaker embeddings with liveness anti-spoofing.
Speech-to-Text (STT) — Primary: Deepgram Flux streaming STT; Fallback: Faster-Whisper / Web Speech local transcription.
Text-to-Speech (TTS) (neural_tts_service.py, tts_piper.py, text_postprocess.py) — Primary: Cartesia Sonic (~90 ms); Fallback: local Kokoro-82M ONNX and Piper TTS.
Voice Mode Router (mode_router.py) — Routes between online cloud voice and offline local loop.
4. Core AI, Routing, Planning & Security Logic (Python)
Dynamic LLM Client & Model Selector (llm_client.py, model_selector.py) — Runtime discovery/probing across OpenAI-compatible catalogs (Groq, FreeModel, optional ExpLabs/CoArena) with automatic P1–P5 failover.
Speculative Preemptive Engine (speculative.py) — Drafts responses on >350 ms interim speech pauses and promotes/discards to cut 200–450 ms TTFA.
Autonomous Task Planner (task_planner.py) — Decomposes compound requests into dependency-sequenced steps with rollback on failure.
Swarm Engine (swarm_engine.py) — Multi-agent orchestration and parallel subtask execution.
Context, Persona & Telemetry (context.py, persona.py, telemetry.py) — Dynamic timezone/geolocation/weather injection, persona rules, and live TTFA + service health profiling.
Security & Auth (local_auth.py, url_safety.py) — Windows DPAPI (crypt32.dll) secret vault, .env.local fallback, and URL/SSRF validation.
5. Memory, RAG & Knowledge Graph
Central Memory Manager (memory_manager.py) — SQLite (FTS5 + 128-d hash / 384-d ONNX embeddings) across 5 stores (explicit, conversation, project, action, session) with secret scrubbing and rolling backups.
Hybrid RAG Engine (rag_engine.py) — LlamaIndex + PostgreSQL pgvector (when configured) with local BM25/TF-IDF saturation reranking and citations.
Local Knowledge Graph Engine (knowledge_graph.py) — Zero-LLM entity/section extraction (EXTRACTED / INFERRED), 1-hop RAG query expansion, and Graphify graphify-out/graph.json symbol/path queries.
Offline Sync Queue & Postgres Adapter (sync_queue.py, db_postgres.py) — JSONL write-ahead log and optional PostgreSQL synchronization.
6. Tools, Automation & Code Intelligence
Web Research Tool (web_search.py) — Tavily Search API with URL citations and TTL caching, failing over to DuckDuckGo.
Playwright Browser Controller (playwright_browser.py) — Persistent Chromium automation exposed over local HTTP on port 5006.
Developer & Graphify Toolkit (dev_tools.py) — Git status/diff, .venv/uv/Node/Cargo health checks, port probes, test runner, and graph_stats / graph_explain / graph_path / graph_update.
Phone Sync & ADB (tools/platform-tools, pair_qr.bat) — 37×37 QR pairing, mDNS (_adb._tcp, _adb-tls-connect._tcp) wireless/USB discovery, calls, and notifications.
Graphify Codebase Graph (graphifyy[mcp], graphify-out/) — Tree-sitter AST graph of the entire repo (3,057 nodes, 6,730 edges, 141 communities) + Antigravity rules/workflows.
7. Domain Agents & Dynamic Skills
Skills Registry (skills_registry.py) — Hot-loads JSON trigger macros from skills/ without recompiling Jarvis.exe.
Installed JSON Skills (skills/) — build_jarvis_exe.json, developer_workspace.json, dev_terminal.json, git_status_check.json, run_tests_suite.json, system_diagnostics.json.
Legal Department Agents (agents/legal/) — High Court Case (LEG-01, high_court_case.py), Tirupati Court Case (LEG-02, tirupati_court_case.py), Company Policies (LEG-03, company_policies.py), plus SQLite update/DB handlers.
BizDev Department Agents (agents/bizdev/) — freelance_scout.py, job_scout.py, project_manager.py (with base.py).