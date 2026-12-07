# Graph Report - Jarvis  (2026-12-07)

## Corpus Check
- 143 files · ~1,235,205 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 16 file(s) not represented in the graph (top: (none) 4, .bat 2, .migrated 2)

## Summary
- 3472 nodes · 7790 edges · 145 communities (105 shown, 40 thin omitted)
- Extraction: 93% EXTRACTED · 7% INFERRED · 0% AMBIGUOUS · INFERRED: 567 edges (avg confidence: 0.87)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `f24d3176`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- vision_wasm_internal.js
- desktop_intel.rs
- main.js
- vision_bundle.js
- lib.rs
- ModuleFactory
- paste_tx.rs
- execute_system_action_unchecked
- refreshSystemTelemetry
- h
- GestureControlEngine
- HighCourtDatabase
- os
- TptyCourtUpdateBackend
- AppState
- silent_command
- TelephoneContact
- Config
- swarm.rs
- ensure_dpi_awareness
- KnowledgeGraphEngine
- restore_external_focus
- BizDevStore
- escapeHtml
- processDirective
- clone
- xi
- model_selector.py
- VoicePipelineController
- U
- permissions.py
- neural_tts_service.py
- permissions.rs
- c_void
- serve_ai_router
- store
- r
- SwarmEngine
- AppHandle
- llm_client.py
- TirupatiCourtCaseAgent
- paste_text
- ur
- win_control.rs
- reliability.py
- record_action_outcome
- HumanParticleSystem
- 🤖 3. Multi-Agent Orchestration Roster
- control_bus.rs
- TptyCourtDatabase
- vision_wasm_module_internal.js
- safety.rs
- playwright_browser.py
- segment
- AudioDeviceBinding
- package.json
- ChittoorCourtClient
- PlaywrightController
- 🧠 2. Core Architectural Pillars
- evaluate
- hotkey_ptt.rs
- 🛠️ 4. Specialized Capability Modules
- LocalFirstRouter
- capture_screen_bgra_gdi
- n
- abort
- ExceptionInfo
- pathlib
- PipelineTelemetry
- get_window_identity
- MemoryManager
- test_security_and_regressions.py
- HybridRAGEngine
- EcapaSpeakerVerifier
- copy-exe.js
- setup-env.js
- notifications.js
- JARVISFLOW — Deterministic Zero-Token UI, Agent & Subagent Flow
- be
- time
- JARVIS Agent Architecture & Multi-Agent Roadmap
- paste_wnd_proc
- tirupati_court_case.py
- FakeCourtSelect
- pump_thread
- entries
- createWasm
- createWasm
- CLAUDE.md
- JarvisNeuralClient
- Tirupati Court Case
- default.json
- desktop_smart_command_inner
- makeEntry
- instantiateArrayBuffer
- makeEntry
- Company Policies
- High Court Case
- JarvisTaskPlanner
- init
- makeBlendState
- makeVertexAttributes
- makeBlendState
- makeVertexAttributes
- JARVIS End-to-End System Logic & Architecture
- agentRing.js
- getFullscreenElement
- run
- makeColorAttachments
- run
- makeColorAttachments
- syncfs
- BindingError
- convertReturnValue
- custom_emscripten_dbgn
- EmscriptenEH
- ExitStatus
- fromWireType
- makeDepthStencilState
- registerType
- convertReturnValue
- custom_emscripten_dbgn
- doCallback
- fullscreenChange
- makeDepthStencilState
- registerType
- navigate_target_sync
- jarvis
- readdir
- tpty_court_update.py
- JARVIS Refactor — Phase 0 Baseline Report
- 🧠 2. Core Architectural Pillars
- PHASE6_CLEANUP_AUDIT.md
- EcapaAndSttProcessor
- PiperTTSFallback
- Mutex
- gesture_snap_cursor
- list_visible_windows

## God Nodes (most connected - your core abstractions)
1. `ModuleFactory()` - 132 edges
2. `execute_system_action_unchecked()` - 86 edges
3. `U()` - 52 edges
4. `serve_ai_router()` - 47 edges
5. `MemoryManager` - 41 edges
6. `dispatch_control_action()` - 38 edges
7. `Config` - 36 edges
8. `SwarmEngine` - 32 edges
9. `desktop_smart_command_inner()` - 32 edges
10. `VoicePipelineController` - 31 edges

## Surprising Connections (you probably didn't know these)
- `1. Dynamic Model Selection` --references--> `TemporalContext`  [INFERRED]
  README.md → core/context.py
- `Key Architectural Rules & Conventions` --references--> `authFetch()`  [INFERRED]
  CLAUDE.md → src/modules/tauriBridge.js
- `2. Frontend UI & Client Modules (Vanilla JS / ES Modules / WebView2)` --references--> `invoke()`  [INFERRED]
  LOGIC.md → src/main.js
- `2. Frontend UI & Client Modules (Vanilla JS / ES Modules / WebView2)` --references--> `stopAllSpokenAudio()`  [INFERRED]
  LOGIC.md → src/main.js
- `JARVISFLOW — Deterministic Zero-Token UI, Agent & Subagent Flow` --references--> `tryExecuteJarvisFlow()`  [INFERRED]
  JARVISFLOW.md → src/main.js

## Import Cycles
- 1-file cycle: `src-tauri/src/lib.rs -> src-tauri/src/lib.rs`

## Communities (145 total, 40 thin omitted)

### Community 1 - "desktop_intel.rs"
Cohesion: 0.01
Nodes (9): CdpTabInfo, DesktopFramePayload, EVENT_HOOK_RUNNING, MIRROR_RUNNING, query_browser_cdp(), RECORDING_ACTIVE, SELECTED_MONITOR_INDEX, stop_desktop_mirror() (+1 more)

### Community 2 - "main.js"
Cohesion: 0.02
Nodes (127): appendDialDigit(), audioTimeData, btnAutoDetect, btnDialerCall, btnDialerLink, btnDockCall, btnDockMail, btnDockMusic (+119 more)

### Community 3 - "vision_bundle.js"
Cohesion: 0.03
Nodes (47): addAudioToStream(), addAudioToStreamWithShape(), addStringRecordToStream(), attachAudioListener(), attachBoolListener(), attachBoolVectorListener(), attachDoubleListener(), attachDoubleVectorListener() (+39 more)

### Community 4 - "lib.rs"
Cohesion: 0.03
Nodes (88): ACTIVE_AI_ROUTER_PID, ACTIVE_PLAYWRIGHT_PID, ACTIVE_QR_PID, ACTIVE_TTS_SERVICE_PID, CachedModelCatalog, ChildWindowInfo, clear_memory_items(), CREATE_NO_WINDOW (+80 more)

### Community 6 - "paste_tx.rs"
Cohesion: 0.03
Nodes (9): CLASS_NAME, FAILED_INJECTION_TIMEOUT, IMAGE_BITMAP_TYPE, LR_CREATEDIBSECTION_FLAG, MAX_FORMAT_BYTES, QUIET_PERIOD, RESTORE_TIMEOUT, TIMER_ID (+1 more)

### Community 7 - "execute_system_action_unchecked"
Cohesion: 0.07
Nodes (61): battery_info_op(), check_fast_path(), clear_field(), click_left(), click_right(), close_windows_app_or_process(), copy_dir_recursive(), copy_path_op() (+53 more)

### Community 9 - "refreshSystemTelemetry"
Cohesion: 0.20
Nodes (10): checkProactiveHardwareAlerts(), drawSparkline(), getLocalModelUsageMap(), getTokenSlotInfo(), getTokenStatsForRange(), initTokenMatrix(), refreshSystemTelemetry(), renderAvailableModelsRoster() (+2 more)

### Community 10 - "h"
Cohesion: 0.12
Nodes (44): Ac(), ar(), at(), bc(), Be(), bi(), Bt(), cr() (+36 more)

### Community 11 - "GestureControlEngine"
Cohesion: 0.21
Nodes (3): NaviHolisticGestureTracker, GestureControlEngine, OneEuroFilter1D

### Community 12 - "HighCourtDatabase"
Cohesion: 0.14
Nodes (7): HighCourtDatabase, HighCourtWorkflowMonitor, HighCourtUpdateBackend, ECourtsSearchResult, _create_temp_high_court_db(), StubHighCourtClient, TestHighCourtWorkflow

### Community 13 - "os"
Cohesion: 0.11
Nodes (8): apply_custom_vocabulary(), _find_best_match(), _levenshtein(), load_custom_vocabulary(), _match_key(), postprocess_transcript(), remove_filler_words(), _soundex()

### Community 14 - "TptyCourtUpdateBackend"
Cohesion: 0.13
Nodes (5): _empty_summary(), TptyCourtUpdateBackend, FakeECourtsClient, RecordingECourtsClient, TestTptyCourtUpdateBackend

### Community 15 - "AppState"
Cohesion: 0.07
Nodes (49): AppState, ask_jarvis(), AvailableModelInfo, build_filtered_models(), build_jarvis_complete_context(), call_model_router(), check_has_mic(), discover_models_dynamic() (+41 more)

### Community 16 - "silent_command"
Cohesion: 0.07
Nodes (48): airdrop_file_to_phone(), auto_sync_phone(), cancel_qr_pairing(), check_qr_pairing_status(), connect_adb_mdns_services(), dial_phone_call(), dial_phone_call_sync(), end_phone_call() (+40 more)

### Community 17 - "TelephoneContact"
Cohesion: 0.33
Nodes (10): add_telephone_contact(), find_contact_by_query(), get_telephone_directory(), get_telephone_directory_path(), load_telephone_contacts(), lookup_telephone_contact(), normalize_contact_query(), parse_telephone_directory_json() (+2 more)

### Community 18 - "Config"
Cohesion: 0.08
Nodes (10): main(), _cfg(), Config, _discover_piper_model(), _parse_env_file(), PostgresManager, OfflineSyncQueue, check_cartesia() (+2 more)

### Community 19 - "swarm.rs"
Cohesion: 0.09
Nodes (40): get_high_court_cases(), get_swarm_db_path(), get_tpty_court_cases(), read_court_cases_from_db(), scan_skills_registry(), swarm_dispatch_task(), swarm_get_state(), swarm_heartbeat() (+32 more)

### Community 20 - "ensure_dpi_awareness"
Cohesion: 0.13
Nodes (22): AdminStatusInfo, capture_screen_bgra(), capture_screen_bgra_wgc_once(), CaptureScanResult, desktop_capture_scan_control(), desktop_capture_screen(), desktop_get_admin_status(), desktop_list_monitors() (+14 more)

### Community 21 - "KnowledgeGraphEngine"
Cohesion: 0.06
Nodes (6): KnowledgeGraphEngine, _tokenize(), TestTools, DevTools, WebSearchTool, redirect_request()

### Community 22 - "restore_external_focus"
Cohesion: 0.12
Nodes (45): desktop_focus_window(), desktop_window_state(), AttachThreadInput(), BOOL, BringWindowToTop(), child_enum_proc(), click_at_coords(), click_element_by_name() (+37 more)

### Community 23 - "BizDevStore"
Cohesion: 0.13
Nodes (7): BizDevStore, utc_now(), FreelanceScout, JobScout, CompanyProjectManager, test_bizdev_agents_create_and_track_records(), test_bizdev_roster_contains_only_three_replacements()

### Community 25 - "escapeHtml"
Cohesion: 0.17
Nodes (28): 2. Frontend UI & Client Modules (Vanilla JS / ES Modules / WebView2), classifyVoiceMode(), AgentSwarmUI, CATEGORY_META, createBotGlyphSvg(), authFetch(), escapeHtml(), getLocalAuthToken() (+20 more)

### Community 26 - "processDirective"
Cohesion: 0.09
Nodes (48): Agent 1: Pipecat Voice Agent, Anti-Collision Arbiter & Speaker Verification, 3. Unified Anti-Collision Voice Matrix & Audio Enhancement, ActionRollbackStack, extractSpeakableClause(), finishSpeechTurn(), formatCleanModelName(), initPermissionListener(), invoke() (+40 more)

### Community 27 - "clone"
Cohesion: 0.13
Nodes (28): au(), Bu(), C(), clone(), close(), cu(), Dc(), du() (+20 more)

### Community 28 - "xi"
Cohesion: 0.10
Nodes (31): Ci(), cn(), d(), dn(), en(), F(), fn(), gn() (+23 more)

### Community 29 - "model_selector.py"
Cohesion: 0.11
Nodes (12): encode_image_bytes(), _extract_param_size(), _extract_quantization(), main(), sample_particles(), get_page_pngs(), sample_particles(), find_pngs() (+4 more)

### Community 30 - "VoicePipelineController"
Cohesion: 0.15
Nodes (6): float32ToPcm16(), isDuplicateTranscript(), VOICE_STATES, VoicePipelineController, installMockBrowserEnv(), runTests()

### Community 31 - "U"
Cohesion: 0.14
Nodes (30): ao(), baseOptions(), br(), _e(), ec(), eh(), eu(), Fc() (+22 more)

### Community 32 - "permissions.py"
Cohesion: 0.10
Nodes (11): ApprovalManager, ApprovalRecord, _binding_hash(), classify_action(), normalize_action(), redact_audit_obj(), redact_audit_text(), ResourceLimits (+3 more)

### Community 33 - "neural_tts_service.py"
Cohesion: 0.13
Nodes (13): _build_audio_response(), _ensure_and_preload_ack_clips(), _ensure_and_preload_greeting_clips(), generate_kokoro_sync(), generate_piper_sync(), generate_sapi_sync(), handle_ack(), handle_greeting() (+5 more)

### Community 34 - "permissions.rs"
Cohesion: 0.12
Nodes (24): authorize_action(), check_sync_policy(), classify_action(), default_decision(), get_permission_policies(), get_state(), load_policies_from_disk(), normalize_action() (+16 more)

### Community 35 - "c_void"
Cohesion: 0.13
Nodes (20): assign_child(), AssignProcessToJobObject(), CreateJobObjectA(), CryptProtectData(), CryptUnprotectData(), DataBlob, get_vault_file_path(), load_vault_map() (+12 more)

### Community 36 - "serve_ai_router"
Cohesion: 0.06
Nodes (18): needs_web_search(), _normalize_text_for_speech(), serve_ai_router(), handle_chat(), handle_chat_stream(), handle_chat_tool(), handle_memory_forget(), handle_memory_recall() (+10 more)

### Community 37 - "store"
Cohesion: 0.15
Nodes (25): append_outbox(), build_context_snippet(), clear(), ConversationTurn, cosine_similarity(), flush_outbox(), get_conversation_file_path(), get_memory_file_path() (+17 more)

### Community 38 - "r"
Cohesion: 0.17
Nodes (23): A(), Ch(), constructor(), dh(), dt(), fh(), flush(), Ih (+15 more)

### Community 39 - "SwarmEngine"
Cohesion: 0.06
Nodes (12): _apply_failure_cooldown(), DynamicModelSelector, _format_context(), _is_chat_candidate(), ModelCandidate, _positive_int(), _provider_priority(), _voice_suitability_bonus() (+4 more)

### Community 41 - "AppHandle"
Cohesion: 0.14
Nodes (16): apply_capture_exclusion(), desktop_drag(), desktop_mouse_move(), desktop_press_keys(), desktop_run_powershell(), desktop_scroll_at(), frame_store(), frame_ts_store() (+8 more)

### Community 42 - "llm_client.py"
Cohesion: 0.07
Nodes (7): ContextCompressor, TemporalContext, LLMRouter, build_system_prompt(), SpeculativeTurnAgent, get_memory_manager(), TestCoreModules

### Community 43 - "TirupatiCourtCaseAgent"
Cohesion: 0.09
Nodes (10): LegalAgent, LegalAgentResult, CompanyPoliciesAgent, HighCourtCaseAgent, TirupatiCourtCaseAgent, StubRAG, StubRouter, TestLegalAgents (+2 more)

### Community 44 - "paste_text"
Cohesion: 0.25
Nodes (21): CF_UNICODETEXT, CloseClipboard(), EmptyClipboard(), get_clipboard_text(), GetClipboardData(), GlobalAlloc(), GlobalFree(), GlobalLock() (+13 more)

### Community 45 - "ur"
Cohesion: 0.17
Nodes (21): ae(), B(), ce(), de(), ee(), fe(), get(), he() (+13 more)

### Community 46 - "win_control.rs"
Cohesion: 0.14
Nodes (30): dispatch_control_action(), run_powershell_sync(), test_powershell_execution(), input_lock(), is_aborted(), batch_move_or_rename(), BatchMoveRecord, BatchRollbackManifest (+22 more)

### Community 47 - "reliability.py"
Cohesion: 0.05
Nodes (16): RedactedAuditLogger, CheckpointStore, classify_error(), ErrorCategory, is_retryable(), ReliableTaskRunner, run_with_timeout_and_retry(), TaskPlanModel (+8 more)

### Community 49 - "record_action_outcome"
Cohesion: 0.27
Nodes (10): find_learned_action(), learned_actions_path(), LearnedAction, load_learned_actions(), normalize_app_key(), normalize_intent_key(), now_epoch_ms(), record_action_outcome() (+2 more)

### Community 50 - "HumanParticleSystem"
Cohesion: 0.13
Nodes (3): HumanParticleSystem, main(), Particle3D

### Community 51 - "🤖 3. Multi-Agent Orchestration Roster"
Cohesion: 0.17
Nodes (12): 🤖 3. Multi-Agent Orchestration Roster, Agent 10: Dynamic Skills, Swarm & Browser Automation Agent, Agent 2: Speculative Preemptive Generation Agent, Agent 3: Memory Persistence, RAG & Knowledge Graph Agent, Agent 4: Web Research Agent, Agent 5: Desktop Intelligence, UIA & Permissions Agent, Agent 6: Phone Sync & Device Radar Agent, Agent 7: Sentinel Hardware, Geolocation & Telemetry Agent (+4 more)

### Community 52 - "control_bus.rs"
Cohesion: 0.15
Nodes (18): FrontendControlEvent, get_jarvis_state(), JarvisRuntimeState, reset_emergency_abort(), RUNTIME_STATE, set_action_audit_log_enabled(), state_lock(), test_schema_validation() (+10 more)

### Community 56 - "safety.rs"
Cohesion: 0.11
Nodes (18): get_action_audit_log(), ABORT_EPOCH, ABORT_SIGNAL, append_audit_log(), AUDIT_ENABLED, audit_log_path(), AUDIT_MUTEX, AuditLogEntry (+10 more)

### Community 57 - "playwright_browser.py"
Cohesion: 0.16
Nodes (11): get_approval_manager(), _probe_tcp(), _is_unsafe_ip(), resolve_and_pin_public_url(), validate_public_http_url(), handle_action(), handle_health(), handle_security() (+3 more)

### Community 58 - "segment"
Cohesion: 0.15
Nodes (17): addGpuBufferToStream(), cb(), Cc(), Da(), eb(), Ga(), ha(), Na() (+9 more)

### Community 60 - "package.json"
Cohesion: 0.14
Nodes (15): dependencies, @mediapipe/tasks-vision@^1.2.3, devDependencies, @tauri-apps/cli@^2, name, private, scripts, build (+7 more)

### Community 61 - "ChittoorCourtClient"
Cohesion: 0.11
Nodes (6): AndhraPradeshHighCourtClient, single(), CaseVerificationError, ChittoorCourtClient, single(), normalize_text()

### Community 62 - "PlaywrightController"
Cohesion: 0.25
Nodes (3): TestPlaywrightControllerExtended, _normalize_url(), PlaywrightController

### Community 63 - "🧠 2. Core Architectural Pillars"
Cohesion: 0.22
Nodes (8): ⚡ 1. Finalized Component Matrix, 1. Python Neural Backend Setup, 2. Configure Environment, 3. Run Automated Tests, 4. Build & Run Desktop Application, JARVIS, 📁 Project Structure, 🚀 Quickstart Guide

### Community 64 - "evaluate"
Cohesion: 0.22
Nodes (11): evaluate(), finishes_after_quiet_period_once_read(), finishes_on_ownership_lost(), ignores_eager_read_before_injection(), keeps_waiting_without_receipt_within_timeout(), reliable_paste_text(), state_after_publish(), TxState (+3 more)

### Community 66 - "🛠️ 4. Specialized Capability Modules"
Cohesion: 0.12
Nodes (16): 10. Speculative Generation, Task Planner & Kernel Job Objects, 11. Voice Mode Router, Global Push-to-Talk & Delayed-Render Clipboard, 12. Department & Swarm Agents (Legal & BizDev), 1. Dynamic Temporal & Geolocation Anchoring, ⚡ 1. Finalized Component Matrix, 🎯 2. Master Action Taxonomy, 2. Socratic Debate & Persona Logic, 🧩 3. Installed Dynamic Skills (`skills/*.json`) (+8 more)

### Community 67 - "LocalFirstRouter"
Cohesion: 0.17
Nodes (3): LocalFirstRouter, RouteDecision, TestPhase3LocalAI

### Community 68 - "capture_screen_bgra_gdi"
Cohesion: 0.33
Nodes (14): capture_screen_bgra_gdi(), BitBlt(), capture_screen_ram(), CreateCompatibleBitmap(), CreateCompatibleDC(), DeleteDC(), DeleteObject(), GetDC() (+6 more)

### Community 69 - "n"
Cohesion: 0.19
Nodes (14): Cs(), fi(), hn(), initializeGraph(), ki(), n(), Ri(), setGraph() (+6 more)

### Community 70 - "abort"
Cohesion: 0.14
Nodes (11): abort(), assert(), createLazyFile(), stream_ops, forceLoadFile(), getBinarySync(), getMouseWheelDelta(), getWasmBinary() (+3 more)

### Community 74 - "pathlib"
Cohesion: 0.11
Nodes (5): classify_rust_memory(), format_learned_action(), main(), run_migration(), verify_recalls()

### Community 76 - "get_window_identity"
Cohesion: 0.15
Nodes (11): current_process_integrity_rid(), desktop_type_text(), ensure_foreground_integrity_allows_input(), gesture_pointer_event(), integrity_permits_input(), is_transparent_web_wrapper(), make_mouse_input(), process_integrity_rid() (+3 more)

### Community 77 - "MemoryManager"
Cohesion: 0.05
Nodes (17): _compute_embedding(), _compute_embedding_with_meta(), _compute_hash_embedding(), _cosine_similarity(), _estimate_tokens(), _is_destructive_action(), _luhn_valid(), MemoryEntry (+9 more)

### Community 78 - "test_security_and_regressions.py"
Cohesion: 0.12
Nodes (10): build_aiohttp_security_middleware(), security_middleware(), extract_token_from_headers_and_query(), get_local_auth_token(), is_allowed_origin(), verify_token(), CustomSkill, SkillsRegistry (+2 more)

### Community 82 - "copy-exe.js"
Cohesion: 0.18
Nodes (6): destDll, destExe, __dirname, rootDir, srcDll, srcExe

### Community 83 - "setup-env.js"
Cohesion: 0.18
Nodes (4): __dirname, reqFile, rootDir, venvDir

### Community 84 - "notifications.js"
Cohesion: 0.31
Nodes (7): JarvisDialer, getAppMeta(), getToastContainer(), seenNotifications, showToast(), startPhoneNotificationSync(), JarvisSoundscape

### Community 85 - "JARVISFLOW — Deterministic Zero-Token UI, Agent & Subagent Flow"
Cohesion: 0.11
Nodes (18): 1. Format Specification, 2. Mode Switching (System Mode <-> Agent Mode), 3.1 Bottom Dock & Overlays, 3.2 System Modals & Center Dock, 3.3 System Block Tabs & Controls (`SYSTEM`), 3.4 Token Activity Tabs (`Daily` || `Weekly` || `Cumulative`), 3. System Mode Actions, 4.1 Drawer Category Tabs & Operations (+10 more)

### Community 87 - "time"
Cohesion: 0.15
Nodes (11): TestToolAccuracy, _auth_headers(), benchmark_6_vs_12_threads(), _http_get(), _http_post_json(), test_mode_router(), test_stt_and_fallbacks(), test_tts_and_fallbacks() (+3 more)

### Community 88 - "JARVIS Agent Architecture & Multi-Agent Roadmap"
Cohesion: 0.22
Nodes (6): ⚡ 1. Finalized Component Matrix, 🧠 2. Cognitive Multi-Tier Brain Hierarchy, 🎯 4. Optional Local Provider Ranking, 📜 5. Build, Deployment & Verification Rules, Dynamic Model Discovery and Selection, JARVIS Agent Architecture & Multi-Agent Roadmap

### Community 89 - "paste_wnd_proc"
Cohesion: 0.29
Nodes (6): destroy_window_and_shared(), on_timer(), open_clipboard_with_retry(), paste_wnd_proc(), publish(), shared_ptr()

### Community 90 - "tirupati_court_case.py"
Cohesion: 0.06
Nodes (23): GoogleSheetsAccessError, GoogleSheetsAPIError, GoogleSheetsAuthenticationError, GoogleSheetsClient, GoogleSheetsConfigurationError, GoogleSheetsError, GoogleSheetsHeaderError, GoogleSheetsProtectedColumnError (+15 more)

### Community 92 - "pump_thread"
Cohesion: 0.28
Nodes (6): ensure_window_class(), flush_pending(), PENDING, pump_thread(), SavedFormat, WinTxShared

### Community 93 - "entries"
Cohesion: 0.25
Nodes (5): entries(), fa(), ft, [Symbol.iterator](), values()

### Community 94 - "createWasm"
Cohesion: 0.25
Nodes (9): assignWasmExports(), createWasm(), receiveInstance(), receiveInstantiationResult(), findWasmBinary(), getMemoryBuffer(), getWasmImports(), locateFile() (+1 more)

### Community 95 - "createWasm"
Cohesion: 0.25
Nodes (9): assignWasmExports(), createWasm(), receiveInstance(), receiveInstantiationResult(), findWasmBinary(), getMemoryBuffer(), getWasmImports(), locateFile() (+1 more)

### Community 96 - "CLAUDE.md"
Cohesion: 0.25
Nodes (7): Building & Running, Documentation Map, Essential Commands, Key Architectural Rules & Conventions, Knowledge Graph (Graphify), Project Overview, Testing

### Community 99 - "Tirupati Court Case"
Cohesion: 0.33
Nodes (5): Capabilities, Primary Module, Responsibility, Tirupati Court Case, Workflow Monitor

### Community 100 - "default.json"
Cohesion: 0.33
Nodes (5): description, identifier, permissions, $schema, windows

### Community 101 - "desktop_smart_command_inner"
Cohesion: 0.08
Nodes (47): ActiveWindowInfo, ActiveWindowScanResult, click_element_by_query(), collect_uia_element(), control_type_label(), desktop_click_at(), desktop_click_element_id(), desktop_click_ui() (+39 more)

### Community 102 - "makeEntry"
Cohesion: 0.33
Nodes (6): makeBufferEntry(), makeEntries(), makeEntry(), makeSamplerEntry(), makeStorageTextureEntry(), makeTextureEntry()

### Community 103 - "instantiateArrayBuffer"
Cohesion: 0.33
Nodes (6): abort(), assert(), getBinarySync(), getWasmBinary(), instantiateArrayBuffer(), instantiateAsync()

### Community 104 - "makeEntry"
Cohesion: 0.33
Nodes (6): makeBufferEntry(), makeEntries(), makeEntry(), makeSamplerEntry(), makeStorageTextureEntry(), makeTextureEntry()

### Community 105 - "Company Policies"
Cohesion: 0.40
Nodes (4): Capabilities, Company Policies, Primary Module, Responsibility

### Community 106 - "High Court Case"
Cohesion: 0.40
Nodes (4): Capabilities, High Court Case, Primary Module, Responsibility

### Community 110 - "makeBlendState"
Cohesion: 0.40
Nodes (5): makeBlendComponent(), makeBlendState(), makeColorState(), makeColorStates(), makeFragmentState()

### Community 111 - "makeVertexAttributes"
Cohesion: 0.40
Nodes (5): makeVertexAttribute(), makeVertexAttributes(), makeVertexBuffer(), makeVertexBuffers(), makeVertexState()

### Community 112 - "makeBlendState"
Cohesion: 0.40
Nodes (5): makeBlendComponent(), makeBlendState(), makeColorState(), makeColorStates(), makeFragmentState()

### Community 113 - "makeVertexAttributes"
Cohesion: 0.40
Nodes (5): makeVertexAttribute(), makeVertexAttributes(), makeVertexBuffer(), makeVertexBuffers(), makeVertexState()

### Community 115 - "JARVIS End-to-End System Logic & Architecture"
Cohesion: 0.29
Nodes (7): 1. Desktop Shell & Native Windows Runtime (Rust / Tauri v2), 3. Voice Pipeline, STT & TTS, 4. Core AI, Routing, Planning & Security Logic (Python), 5. Memory, RAG & Knowledge Graph, 6. Tools, Automation & Code Intelligence, 7. Domain Agents & Dynamic Skills, JARVIS End-to-End System Logic & Architecture

### Community 116 - "agentRing.js"
Cohesion: 0.50
Nodes (3): AgentVoiceRing, VALID_STATES, WAVE_LAYERS

### Community 117 - "getFullscreenElement"
Cohesion: 0.50
Nodes (4): getFullscreenElement(), requestFullscreen(), fullscreenChange(), updateCanvasDimensions()

### Community 118 - "run"
Cohesion: 0.50
Nodes (4): initRuntime(), postRun(), preRun(), run()

### Community 119 - "makeColorAttachments"
Cohesion: 0.50
Nodes (4): makeColorAttachment(), makeColorAttachments(), makeDepthStencilAttachment(), makeRenderPassDescriptor()

### Community 120 - "run"
Cohesion: 0.50
Nodes (4): initRuntime(), postRun(), preRun(), run()

### Community 121 - "makeColorAttachments"
Cohesion: 0.50
Nodes (4): makeColorAttachment(), makeColorAttachments(), makeDepthStencilAttachment(), makeRenderPassDescriptor()

### Community 124 - "syncfs"
Cohesion: 1.00
Nodes (3): syncfs(), doCallback(), done()

### Community 143 - "navigate_target_sync"
Cohesion: 0.33
Nodes (6): desktop_navigate_target(), get_known_folder_path(), navigate_target_sync(), shell_open(), test_known_folders_resolution(), to_wide()

### Community 149 - "tpty_court_update.py"
Cohesion: 0.09
Nodes (8): _clean_cell_value(), contains_name_tokens(), contains_whole_name(), ECourtsSearchProtocol, parse_date(), same_hearing_date(), validate_hearing_date(), FakeCourtDetailsPage

### Community 150 - "JARVIS Refactor — Phase 0 Baseline Report"
Cohesion: 0.29
Nodes (6): 1. Hardware, OS & Runtime Versions, 2. Feature Status Matrix, 3. Baseline Test Results, 4. Baseline Performance & Resource Measurements, JARVIS Refactor — Phase 0 Baseline Report, Key Python & JS/Rust Dependencies

### Community 151 - "🧠 2. Core Architectural Pillars"
Cohesion: 0.33
Nodes (6): 1. Dynamic Model Selection, 🧠 2. Core Architectural Pillars, 2. Real-Time Voice Engine, Audio Enhancement & ECAPA-TDNN, 3. Windows DPAPI Key Vault & Kernel Process Lifecycle, 4. Local Long-Term Memory & Optional RAG, 5. Desktop Intelligence, WGC Capture & Holographic HUD

### Community 155 - "EcapaAndSttProcessor"
Cohesion: 0.06
Nodes (18): TestBaselineSmoke, AudioEnhancer, EcapaAndSttProcessor, _clean_stt_text(), _transcribe_moonshine_sync(), emit_event(), main(), _enqueue_audio() (+10 more)

### Community 159 - "Mutex"
Cohesion: 0.16
Nodes (19): desktop_init_powershell(), desktop_recording_status(), desktop_start_recording(), desktop_stop_recording(), DPI_INIT, EVENT_APP_HANDLE, LATEST_ELEMENTS, LATEST_FRAME_B64 (+11 more)

### Community 160 - "gesture_snap_cursor"
Cohesion: 0.40
Nodes (5): CursorPosition, desktop_get_cursor_pos(), gesture_snap_cursor(), GestureSnapResult, get_cursor_pos_sync()

### Community 164 - "list_visible_windows"
Cohesion: 0.67
Nodes (4): desktop_list_windows(), list_visible_windows(), ScreenRect, WindowSummary

## Knowledge Gaps
- **14 isolated node(s):** `RFC-2279`, `RFC-3629`, `jarvis`, `Allow`, `Deny` (+9 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1277 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **40 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `serve_ai_router()` connect `serve_ai_router` to `SwarmEngine`, `llm_client.py`, `HighCourtDatabase`, `os`, `test_security_and_regressions.py`, `TptyCourtDatabase`, `KnowledgeGraphEngine`, `time`, `tirupati_court_case.py`?**
  _High betweenness centrality (0.024) - this node is a cross-community bridge._
- **Are the 70 inferred relationships involving `ModuleFactory()` (e.g. with `__asyncjs__mediapipe_map_buffer_jspi()` and `BeginGlQueryTiming()`) actually correct?**
  _`ModuleFactory()` has 70 INFERRED edges - model-reasoned connections that need verification._
- **What connects `RFC-2279`, `RFC-3629`, `jarvis` to the rest of the system?**
  _14 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `vision_wasm_internal.js` be split into smaller, more focused modules?**
  _Cohesion score 0.009009009009009009 - nodes in this community are weakly interconnected._
- **Why does `MemoryManager` connect `MemoryManager` to `pathlib`, `llm_client.py`?**
  _High betweenness centrality (0.017) - this node is a cross-community bridge._
- **Are the 8 inferred relationships involving `U()` (e.g. with `de()` and `La()`) actually correct?**
  _`U()` has 8 INFERRED edges - model-reasoned connections that need verification._
- **Should `desktop_intel.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.013316790736145575 - nodes in this community are weakly interconnected._