# Graph Report - Jarvis  (2026-12-07)

## Corpus Check
- 142 files · ~1,231,857 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 16 file(s) not represented in the graph (top: (none) 4, .bat 2, .migrated 2)

## Summary
- 3446 nodes · 7723 edges · 165 communities (107 shown, 58 thin omitted)
- Extraction: 93% EXTRACTED · 7% INFERRED · 0% AMBIGUOUS · INFERRED: 562 edges (avg confidence: 0.87)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `5c4d02ae`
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
- SwarmEngine
- streamDiscussionAndSpeak
- h
- test_phase4_orchestrator.py
- HighCourtDatabase
- text_postprocess.py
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
- TestCoreModules
- escapeHtml
- processDirective
- clone
- xi
- numpy
- VoicePipelineController
- U
- permissions.py
- neural_tts_service.py
- permissions.rs
- load_vault_map
- serve_ai_router
- store
- r
- DynamicModelSelector
- TestMemoryEngine
- AppHandle
- llm_client.py
- HighCourtCaseAgent
- paste_text
- ur
- win_control.rs
- TestPhase2Reliability
- AppHandle
- desktop_smart_command_inner
- HumanParticleSystem
- 🤖 3. Multi-Agent Orchestration Roster
- control_bus.rs
- TptyCourtDatabase
- DevTools
- vision_wasm_module_internal.js
- safety.rs
- playwright_browser.py
- segment
- AudioDeviceBinding
- package.json
- AndhraPradeshHighCourtClient
- _parse_json_body
- 🧠 2. Core Architectural Pillars
- evaluate
- hotkey_ptt.rs
- 🛠️ 4. Specialized Capability Modules
- LocalFirstRouter
- capture_screen_bgra_gdi
- n
- abort
- .blocked
- ExceptionInfo
- AudioEnhancer
- pathlib
- PipelineTelemetry
- get_window_identity
- MemoryManager
- SkillsRegistry
- WebSearchTool
- HybridRAGEngine
- EcapaSpeakerVerifier
- copy-exe.js
- setup-env.js
- notifications.js
- JARVISFLOW — Deterministic Zero-Token UI, Agent & Subagent Flow
- be
- LocalModeRouter
- normalize_action
- paste_wnd_proc
- tirupati_court_case.py
- FakeCourtSelect
- pump_thread
- entries
- createWasm
- createWasm
- _OnnxMemoryEmbedder
- JarvisNeuralClient
- needs_web_search
- Tirupati Court Case
- default.json
- get_active_window_details
- makeEntry
- instantiateArrayBuffer
- makeEntry
- Company Policies
- High Court Case
- start_mirror_loop
- JarvisTaskPlanner
- init
- makeBlendState
- makeVertexAttributes
- makeBlendState
- makeVertexAttributes
- ModelCandidate
- CheckpointStore
- agentRing.js
- getFullscreenElement
- run
- makeColorAttachments
- run
- makeColorAttachments
- SpeculativeTurnAgent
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
- TestSecurityAndRegressions
- swarm_engine.py
- JARVIS Refactor — Phase 0 Baseline Report
- tryExecuteJarvisFlow
- ChittoorCourtClient
- register_court_workflow_routes
- PHASE6_CLEANUP_AUDIT.md
- ._transcribe
- handle_tts_stream
- handle_stt_ws
- main
- Mutex
- ComponentDiagnostics
- run_control_server
- ResourceLimits
- WindowSummary

## God Nodes (most connected - your core abstractions)
1. `ModuleFactory()` - 132 edges
2. `execute_system_action_unchecked()` - 86 edges
3. `U()` - 52 edges
4. `serve_ai_router()` - 47 edges
5. `MemoryManager` - 41 edges
6. `dispatch_control_action()` - 38 edges
7. `Config` - 36 edges
8. `desktop_smart_command_inner()` - 32 edges
9. `SwarmEngine` - 32 edges
10. `TptyCourtUpdateBackend` - 31 edges

## Surprising Connections (you probably didn't know these)
- `1. Dynamic Model Selection` --references--> `TemporalContext`  [INFERRED]
  README.md → core/context.py
- `Key Architectural Rules & Conventions` --references--> `authFetch()`  [INFERRED]
  CLAUDE.md → src/modules/tauriBridge.js
- `JARVISFLOW — Deterministic Zero-Token UI, Agent & Subagent Flow` --references--> `tryExecuteJarvisFlow()`  [INFERRED]
  JARVISFLOW.md → src/main.js
- `2. Real-Time Voice Engine, Audio Enhancement & ECAPA-TDNN` --references--> `processDirective()`  [INFERRED]
  README.md → src/main.js
- `2. Frontend UI & Client Modules (Vanilla JS / ES Modules / WebView2)` --references--> `VoicePipelineController`  [INFERRED]
  LOGIC.md → src/modules/voicePipeline.js

## Import Cycles
- 1-file cycle: `src-tauri/src/lib.rs -> src-tauri/src/lib.rs`

## Communities (165 total, 58 thin omitted)

### Community 1 - "desktop_intel.rs"
Cohesion: 0.01
Nodes (7): DesktopFramePayload, EVENT_HOOK_RUNNING, MIRROR_RUNNING, RECORDING_ACTIVE, SELECTED_MONITOR_INDEX, stop_desktop_mirror(), stop_mirror_loop()

### Community 2 - "main.js"
Cohesion: 0.02
Nodes (123): appendDialDigit(), audioTimeData, btnAutoDetect, btnDialerCall, btnDialerLink, btnDockCall, btnDockMail, btnDockMusic (+115 more)

### Community 3 - "vision_bundle.js"
Cohesion: 0.03
Nodes (47): addAudioToStream(), addAudioToStreamWithShape(), addStringRecordToStream(), attachAudioListener(), attachBoolListener(), attachBoolVectorListener(), attachDoubleListener(), attachDoubleVectorListener() (+39 more)

### Community 4 - "lib.rs"
Cohesion: 0.03
Nodes (93): ACTIVE_AI_ROUTER_PID, ACTIVE_PLAYWRIGHT_PID, ACTIVE_QR_PID, ACTIVE_TTS_SERVICE_PID, CachedModelCatalog, ChildWindowInfo, CREATE_NO_WINDOW, CRYPTPROTECT_UI_FORBIDDEN (+85 more)

### Community 6 - "paste_tx.rs"
Cohesion: 0.03
Nodes (9): CLASS_NAME, FAILED_INJECTION_TIMEOUT, IMAGE_BITMAP_TYPE, LR_CREATEDIBSECTION_FLAG, MAX_FORMAT_BYTES, QUIET_PERIOD, RESTORE_TIMEOUT, TIMER_ID (+1 more)

### Community 7 - "execute_system_action_unchecked"
Cohesion: 0.07
Nodes (69): move_mouse_sync(), battery_info_op(), check_fast_path(), clear_field(), click_at_coords(), click_element_by_name(), click_left(), click_right() (+61 more)

### Community 8 - "SwarmEngine"
Cohesion: 0.21
Nodes (3): _probe_http(), SwarmEngine, _utc_now()

### Community 9 - "streamDiscussionAndSpeak"
Cohesion: 0.12
Nodes (21): checkProactiveHardwareAlerts(), drawSparkline(), extractSpeakableClause(), formatCleanModelName(), getLocalModelUsageMap(), getTokenSlotInfo(), getTokenStatsForRange(), initTokenMatrix() (+13 more)

### Community 10 - "h"
Cohesion: 0.12
Nodes (44): Ac(), ar(), at(), bc(), Be(), bi(), Bt(), cr() (+36 more)

### Community 11 - "test_phase4_orchestrator.py"
Cohesion: 0.17
Nodes (4): RedactedAuditLogger, ReliableTaskRunner, TelemetryTracker, TestPhase4Orchestrator

### Community 12 - "HighCourtDatabase"
Cohesion: 0.11
Nodes (7): HighCourtDatabase, HighCourtWorkflowMonitor, HighCourtUpdateBackend, ECourtsSearchProtocol, _create_temp_high_court_db(), StubHighCourtClient, TestHighCourtWorkflow

### Community 13 - "text_postprocess.py"
Cohesion: 0.33
Nodes (8): apply_custom_vocabulary(), _find_best_match(), _levenshtein(), load_custom_vocabulary(), _match_key(), postprocess_transcript(), remove_filler_words(), _soundex()

### Community 14 - "TptyCourtUpdateBackend"
Cohesion: 0.11
Nodes (6): ECourtsSearchResult, _empty_summary(), TptyCourtUpdateBackend, FakeECourtsClient, RecordingECourtsClient, TestTptyCourtUpdateBackend

### Community 15 - "AppState"
Cohesion: 0.11
Nodes (32): AppState, ask_jarvis(), AvailableModelInfo, build_filtered_models(), build_jarvis_complete_context(), call_model_router(), check_has_mic(), fetch_web_intelligence() (+24 more)

### Community 16 - "silent_command"
Cohesion: 0.09
Nodes (43): airdrop_file_to_phone(), auto_sync_phone(), cancel_qr_pairing(), check_qr_pairing_status(), connect_adb_mdns_services(), dial_phone_call_sync(), end_phone_call(), ensure_service_running() (+35 more)

### Community 17 - "TelephoneContact"
Cohesion: 0.33
Nodes (10): add_telephone_contact(), find_contact_by_query(), get_telephone_directory(), get_telephone_directory_path(), load_telephone_contacts(), lookup_telephone_contact(), normalize_contact_query(), parse_telephone_directory_json() (+2 more)

### Community 18 - "Config"
Cohesion: 0.08
Nodes (8): main(), _cfg(), Config, _discover_piper_model(), _parse_env_file(), check_cartesia(), check_deepgram(), PiperTTSFallback

### Community 19 - "swarm.rs"
Cohesion: 0.08
Nodes (40): get_high_court_cases(), get_swarm_db_path(), get_tpty_court_cases(), read_court_cases_from_db(), scan_skills_registry(), swarm_dispatch_task(), swarm_get_state(), swarm_heartbeat() (+32 more)

### Community 20 - "ensure_dpi_awareness"
Cohesion: 0.16
Nodes (21): AdminStatusInfo, capture_screen_bgra(), capture_screen_bgra_wgc_once(), CaptureScanResult, CursorPosition, desktop_capture_scan_control(), desktop_capture_screen(), desktop_get_admin_status() (+13 more)

### Community 22 - "restore_external_focus"
Cohesion: 0.13
Nodes (37): desktop_focus_window(), desktop_window_state(), is_chromium_window(), list_visible_windows(), AttachThreadInput(), BOOL, BringWindowToTop(), child_enum_proc() (+29 more)

### Community 23 - "BizDevStore"
Cohesion: 0.13
Nodes (7): BizDevStore, utc_now(), FreelanceScout, JobScout, CompanyProjectManager, test_bizdev_agents_create_and_track_records(), test_bizdev_roster_contains_only_three_replacements()

### Community 25 - "escapeHtml"
Cohesion: 0.14
Nodes (29): NaviFileSearch, PersistentMemoryManager, showPermissionPromptModal(), SmartClipboard, AgentSwarmUI, CATEGORY_META, createBotGlyphSvg(), escapeHtml() (+21 more)

### Community 26 - "processDirective"
Cohesion: 0.12
Nodes (36): Agent 1: Pipecat Voice Agent, Anti-Collision Arbiter & Speaker Verification, 2. Frontend UI & Client Modules (Vanilla JS / ES Modules / WebView2), 3. Unified Anti-Collision Voice Matrix & Audio Enhancement, ActionRollbackStack, classifyVoiceMode(), finishSpeechTurn(), initPermissionListener(), invoke() (+28 more)

### Community 27 - "clone"
Cohesion: 0.13
Nodes (28): au(), Bu(), C(), clone(), close(), cu(), Dc(), du() (+20 more)

### Community 28 - "xi"
Cohesion: 0.10
Nodes (31): Ci(), cn(), d(), dn(), en(), F(), fn(), gn() (+23 more)

### Community 29 - "numpy"
Cohesion: 0.10
Nodes (14): main(), sample_particles(), sample_particles(), run_simulation(), sample_image_particles(), render_preview(), sample_particles(), _auth_headers() (+6 more)

### Community 30 - "VoicePipelineController"
Cohesion: 0.16
Nodes (6): float32ToPcm16(), isDuplicateTranscript(), VOICE_STATES, VoicePipelineController, installMockBrowserEnv(), runTests()

### Community 31 - "U"
Cohesion: 0.14
Nodes (30): ao(), baseOptions(), br(), _e(), ec(), eh(), eu(), Fc() (+22 more)

### Community 32 - "permissions.py"
Cohesion: 0.17
Nodes (5): ApprovalManager, ApprovalRecord, classify_action(), RiskLevel, TestPhase1Security

### Community 33 - "neural_tts_service.py"
Cohesion: 0.13
Nodes (13): _build_audio_response(), _ensure_and_preload_ack_clips(), _ensure_and_preload_greeting_clips(), generate_kokoro_sync(), generate_piper_sync(), generate_sapi_sync(), handle_ack(), handle_greeting() (+5 more)

### Community 34 - "permissions.rs"
Cohesion: 0.11
Nodes (24): authorize_action(), check_sync_policy(), classify_action(), default_decision(), get_permission_policies(), get_state(), load_policies_from_disk(), normalize_action() (+16 more)

### Community 35 - "load_vault_map"
Cohesion: 0.29
Nodes (10): get_vault_file_path(), load_vault_map(), merge_env_file_into_vault(), save_vault_map(), sync_env_to_dpapi_vault(), test_dpapi_vault_encryption_roundtrip(), test_env_file_sync_updates_values_and_local_env_takes_precedence(), vault_get_secret() (+2 more)

### Community 37 - "store"
Cohesion: 0.15
Nodes (25): append_outbox(), build_context_snippet(), clear(), ConversationTurn, cosine_similarity(), flush_outbox(), get_conversation_file_path(), get_memory_file_path() (+17 more)

### Community 38 - "r"
Cohesion: 0.17
Nodes (23): A(), Ch(), constructor(), dh(), dt(), fh(), flush(), Ih (+15 more)

### Community 39 - "DynamicModelSelector"
Cohesion: 0.16
Nodes (5): DynamicModelSelector, _is_chat_candidate(), _positive_int(), _provider_priority(), _voice_suitability_bonus()

### Community 40 - "TestMemoryEngine"
Cohesion: 0.13
Nodes (3): PostgresManager, OfflineSyncQueue, TestMemoryEngine

### Community 41 - "AppHandle"
Cohesion: 0.14
Nodes (16): apply_capture_exclusion(), desktop_click_at(), desktop_drag(), desktop_mouse_move(), desktop_press_keys(), desktop_run_powershell(), desktop_scroll_at(), frame_store() (+8 more)

### Community 42 - "llm_client.py"
Cohesion: 0.13
Nodes (6): LegalAgent, CompanyPoliciesAgent, ContextCompressor, TemporalContext, LLMRouter, build_system_prompt()

### Community 43 - "HighCourtCaseAgent"
Cohesion: 0.11
Nodes (6): HighCourtCaseAgent, TirupatiCourtCaseAgent, StubRAG, StubRouter, TestLegalAgents, call_inside_loop()

### Community 44 - "paste_text"
Cohesion: 0.23
Nodes (23): CF_UNICODETEXT, CloseClipboard(), EmptyClipboard(), get_clipboard_text(), GetClipboardData(), GlobalAlloc(), GlobalFree(), GlobalLock() (+15 more)

### Community 45 - "ur"
Cohesion: 0.17
Nodes (21): ae(), B(), ce(), de(), ee(), fe(), get(), he() (+13 more)

### Community 46 - "win_control.rs"
Cohesion: 0.14
Nodes (30): dispatch_control_action(), run_powershell_sync(), test_powershell_execution(), input_lock(), is_aborted(), batch_move_or_rename(), BatchMoveRecord, BatchRollbackManifest (+22 more)

### Community 47 - "TestPhase2Reliability"
Cohesion: 0.20
Nodes (4): TaskPlanModel, TaskStepModel, TestPhase2Reliability, exec_fn()

### Community 48 - "AppHandle"
Cohesion: 0.11
Nodes (19): clear_memory_items(), dial_phone_call(), dispatch_parsed_action(), execute_action(), execute_payload(), execute_system_action(), execute_task_pipeline(), playwright_execute() (+11 more)

### Community 49 - "desktop_smart_command_inner"
Cohesion: 0.10
Nodes (30): CdpTabInfo, click_element_by_query(), desktop_click_element_id(), desktop_click_ui(), desktop_smart_command(), desktop_smart_command_inner(), elements_store(), find_best_matching_element() (+22 more)

### Community 50 - "HumanParticleSystem"
Cohesion: 0.13
Nodes (3): HumanParticleSystem, main(), Particle3D

### Community 51 - "🤖 3. Multi-Agent Orchestration Roster"
Cohesion: 0.06
Nodes (32): ⚡ 1. Finalized Component Matrix, 🧠 2. Cognitive Multi-Tier Brain Hierarchy, 🤖 3. Multi-Agent Orchestration Roster, 🎯 4. Optional Local Provider Ranking, 📜 5. Build, Deployment & Verification Rules, Agent 10: Dynamic Skills, Swarm & Browser Automation Agent, Agent 2: Speculative Preemptive Generation Agent, Agent 3: Memory Persistence, RAG & Knowledge Graph Agent (+24 more)

### Community 52 - "control_bus.rs"
Cohesion: 0.18
Nodes (16): FrontendControlEvent, get_jarvis_state(), JarvisRuntimeState, reset_emergency_abort(), RUNTIME_STATE, set_action_audit_log_enabled(), state_lock(), test_schema_validation() (+8 more)

### Community 56 - "safety.rs"
Cohesion: 0.11
Nodes (20): get_action_audit_log(), ABORT_EPOCH, ABORT_SIGNAL, append_audit_log(), AUDIT_ENABLED, audit_log_path(), AUDIT_MUTEX, AuditLogEntry (+12 more)

### Community 57 - "playwright_browser.py"
Cohesion: 0.14
Nodes (14): build_aiohttp_security_middleware(), security_middleware(), extract_token_from_headers_and_query(), get_local_auth_token(), is_allowed_origin(), verify_token(), get_approval_manager(), run_check() (+6 more)

### Community 58 - "segment"
Cohesion: 0.15
Nodes (17): addGpuBufferToStream(), cb(), Cc(), Da(), eb(), Ga(), ha(), Na() (+9 more)

### Community 60 - "package.json"
Cohesion: 0.14
Nodes (15): dependencies, @mediapipe/tasks-vision@^1.2.3, devDependencies, @tauri-apps/cli@^2, name, private, scripts, build (+7 more)

### Community 61 - "AndhraPradeshHighCourtClient"
Cohesion: 0.17
Nodes (4): AndhraPradeshHighCourtClient, single(), CaseVerificationError, single()

### Community 62 - "_parse_json_body"
Cohesion: 0.18
Nodes (11): handle_chat(), handle_chat_tool(), handle_memory_forget(), handle_memory_recall(), handle_memory_store(), handle_route_mode(), handle_routines_create(), handle_speculative_draft() (+3 more)

### Community 63 - "🧠 2. Core Architectural Pillars"
Cohesion: 0.13
Nodes (14): 1. Dynamic Model Selection, ⚡ 1. Finalized Component Matrix, 1. Python Neural Backend Setup, 2. Configure Environment, 🧠 2. Core Architectural Pillars, 2. Real-Time Voice Engine, Audio Enhancement & ECAPA-TDNN, 3. Run Automated Tests, 3. Windows DPAPI Key Vault & Kernel Process Lifecycle (+6 more)

### Community 64 - "evaluate"
Cohesion: 0.24
Nodes (10): evaluate(), finishes_after_quiet_period_once_read(), finishes_on_ownership_lost(), ignores_eager_read_before_injection(), keeps_waiting_without_receipt_within_timeout(), state_after_publish(), TxState, WaitDecision (+2 more)

### Community 66 - "🛠️ 4. Specialized Capability Modules"
Cohesion: 0.12
Nodes (16): 10. Speculative Generation, Task Planner & Kernel Job Objects, 11. Voice Mode Router, Global Push-to-Talk & Delayed-Render Clipboard, 12. Department & Swarm Agents (Legal & BizDev), 1. Dynamic Temporal & Geolocation Anchoring, ⚡ 1. Finalized Component Matrix, 🎯 2. Master Action Taxonomy, 2. Socratic Debate & Persona Logic, 🧩 3. Installed Dynamic Skills (`skills/*.json`) (+8 more)

### Community 67 - "LocalFirstRouter"
Cohesion: 0.21
Nodes (3): LocalFirstRouter, RouteDecision, TestPhase3LocalAI

### Community 68 - "capture_screen_bgra_gdi"
Cohesion: 0.14
Nodes (24): capture_screen_bgra_gdi(), assign_child(), AssignProcessToJobObject(), BitBlt(), capture_screen_ram(), CreateCompatibleBitmap(), CreateCompatibleDC(), CreateJobObjectA() (+16 more)

### Community 69 - "n"
Cohesion: 0.19
Nodes (14): Cs(), fi(), hn(), initializeGraph(), ki(), n(), Ri(), setGraph() (+6 more)

### Community 70 - "abort"
Cohesion: 0.14
Nodes (11): abort(), assert(), createLazyFile(), stream_ops, forceLoadFile(), getBinarySync(), getMouseWheelDelta(), getWasmBinary() (+3 more)

### Community 73 - "AudioEnhancer"
Cohesion: 0.13
Nodes (3): TestBaselineSmoke, AudioEnhancer, SileroWakeWordProcessor

### Community 74 - "pathlib"
Cohesion: 0.10
Nodes (5): classify_error(), ErrorCategory, is_retryable(), run_with_timeout_and_retry(), TestV2Phases

### Community 76 - "get_window_identity"
Cohesion: 0.17
Nodes (12): current_process_integrity_rid(), desktop_type_text(), ensure_foreground_integrity_allows_input(), get_process_start_time(), get_window_identity(), integrity_permits_input(), is_transparent_web_wrapper(), process_integrity_rid() (+4 more)

### Community 77 - "MemoryManager"
Cohesion: 0.05
Nodes (22): _compute_embedding(), _compute_embedding_with_meta(), _compute_hash_embedding(), _cosine_similarity(), _estimate_tokens(), get_memory_manager(), _is_destructive_action(), _luhn_valid() (+14 more)

### Community 79 - "WebSearchTool"
Cohesion: 0.07
Nodes (9): _probe_tcp(), _is_unsafe_ip(), resolve_and_pin_public_url(), validate_public_http_url(), TestPlaywrightControllerExtended, _normalize_url(), PlaywrightController, WebSearchTool (+1 more)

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

### Community 87 - "LocalModeRouter"
Cohesion: 0.31
Nodes (4): TestToolAccuracy, test_mode_router(), LocalModeRouter, ModeDecision

### Community 88 - "normalize_action"
Cohesion: 0.28
Nodes (4): _binding_hash(), normalize_action(), redact_audit_obj(), redact_audit_text()

### Community 89 - "paste_wnd_proc"
Cohesion: 0.24
Nodes (7): destroy_window_and_shared(), on_timer(), paste_wnd_proc(), PENDING, SavedFormat, shared_ptr(), WinTxShared

### Community 90 - "tirupati_court_case.py"
Cohesion: 0.06
Nodes (24): GoogleSheetsAccessError, GoogleSheetsAPIError, GoogleSheetsAuthenticationError, GoogleSheetsClient, GoogleSheetsConfigurationError, GoogleSheetsError, GoogleSheetsHeaderError, GoogleSheetsProtectedColumnError (+16 more)

### Community 92 - "pump_thread"
Cohesion: 0.40
Nodes (4): ensure_window_class(), flush_pending(), pump_thread(), reliable_paste_text()

### Community 93 - "entries"
Cohesion: 0.25
Nodes (5): entries(), fa(), ft, [Symbol.iterator](), values()

### Community 94 - "createWasm"
Cohesion: 0.25
Nodes (9): assignWasmExports(), createWasm(), receiveInstance(), receiveInstantiationResult(), findWasmBinary(), getMemoryBuffer(), getWasmImports(), locateFile() (+1 more)

### Community 95 - "createWasm"
Cohesion: 0.25
Nodes (9): assignWasmExports(), createWasm(), receiveInstance(), receiveInstantiationResult(), findWasmBinary(), getMemoryBuffer(), getWasmImports(), locateFile() (+1 more)

### Community 99 - "Tirupati Court Case"
Cohesion: 0.33
Nodes (5): Capabilities, Primary Module, Responsibility, Tirupati Court Case, Workflow Monitor

### Community 100 - "default.json"
Cohesion: 0.33
Nodes (5): description, identifier, permissions, $schema, windows

### Community 101 - "get_active_window_details"
Cohesion: 0.13
Nodes (25): ActiveWindowInfo, ActiveWindowScanResult, collect_uia_element(), control_type_label(), desktop_get_active_window(), desktop_scan_active_window(), desktop_scan_elements(), DesktopElement (+17 more)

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

### Community 107 - "start_mirror_loop"
Cohesion: 0.31
Nodes (4): read_wgc_frame_bgra(), test_wgc_session_init(), try_create_wgc_session(), try_create_wgc_session_for_monitor()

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

### Community 114 - "ModelCandidate"
Cohesion: 0.32
Nodes (3): _apply_failure_cooldown(), _format_context(), ModelCandidate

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

### Community 149 - "swarm_engine.py"
Cohesion: 0.09
Nodes (13): _clean_cell_value(), contains_name_tokens(), contains_whole_name(), normalize_text(), parse_date(), same_hearing_date(), validate_hearing_date(), encode_image_bytes() (+5 more)

### Community 150 - "JARVIS Refactor — Phase 0 Baseline Report"
Cohesion: 0.29
Nodes (6): 1. Hardware, OS & Runtime Versions, 2. Feature Status Matrix, 3. Baseline Test Results, 4. Baseline Performance & Resource Measurements, JARVIS Refactor — Phase 0 Baseline Report, Key Python & JS/Rust Dependencies

### Community 151 - "tryExecuteJarvisFlow"
Cohesion: 0.40
Nodes (5): getJarvisFlowRules(), matchJarvisFlowRule(), normalizeFlowCommand(), parseJarvisFlowMarkdown(), tryExecuteJarvisFlow()

### Community 155 - "._transcribe"
Cohesion: 0.19
Nodes (4): EcapaAndSttProcessor, _clean_stt_text(), _transcribe_moonshine_sync(), emit_event()

### Community 158 - "main"
Cohesion: 0.29
Nodes (9): main(), _enqueue_audio(), feed_audio(), mic_callback(), run_all_probes(), run_mic_probe(), _run_pipeline_loop(), run_stt_probe() (+1 more)

### Community 159 - "Mutex"
Cohesion: 0.16
Nodes (19): desktop_init_powershell(), desktop_recording_status(), desktop_start_recording(), desktop_stop_recording(), DPI_INIT, EVENT_APP_HANDLE, LATEST_ELEMENTS, LATEST_FRAME_B64 (+11 more)

### Community 164 - "WindowSummary"
Cohesion: 0.67
Nodes (3): desktop_list_windows(), ScreenRect, WindowSummary

## Knowledge Gaps
- **14 isolated node(s):** `RFC-2279`, `RFC-3629`, `jarvis`, `Allow`, `Deny` (+9 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1277 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **58 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `Config` connect `Config` to `DynamicModelSelector`, `TestMemoryEngine`, `llm_client.py`, `HighCourtDatabase`, `MemoryManager`, `WebSearchTool`, `swarm_engine.py`, `tirupati_court_case.py`, `._transcribe`, `numpy`?**
  _High betweenness centrality (0.024) - this node is a cross-community bridge._
- **Are the 70 inferred relationships involving `ModuleFactory()` (e.g. with `__asyncjs__mediapipe_map_buffer_jspi()` and `BeginGlQueryTiming()`) actually correct?**
  _`ModuleFactory()` has 70 INFERRED edges - model-reasoned connections that need verification._
- **What connects `RFC-2279`, `RFC-3629`, `jarvis` to the rest of the system?**
  _14 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `vision_wasm_internal.js` be split into smaller, more focused modules?**
  _Cohesion score 0.009009009009009009 - nodes in this community are weakly interconnected._
- **Why does `SwarmEngine` connect `SwarmEngine` to `.execute_plan`, `serve_ai_router`, `llm_client.py`, `pathlib`, `test_phase4_orchestrator.py`, `TestSecurityAndRegressions`, `swarm_engine.py`, `TestCoreModules`, `playwright_browser.py`?**
  _High betweenness centrality (0.019) - this node is a cross-community bridge._
- **Are the 8 inferred relationships involving `U()` (e.g. with `de()` and `La()`) actually correct?**
  _`U()` has 8 INFERRED edges - model-reasoned connections that need verification._
- **Should `desktop_intel.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.013322161709258484 - nodes in this community are weakly interconnected._