# Graph Report - Jarvis  (2026-12-06)

## Corpus Check
- 135 files · ~1,214,914 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 16 file(s) not represented in the graph (top: (none) 4, .bat 2, .migrated 2)

## Summary
- 3244 nodes · 7176 edges · 152 communities (107 shown, 45 thin omitted)
- Extraction: 92% EXTRACTED · 8% INFERRED · 0% AMBIGUOUS · INFERRED: 555 edges (avg confidence: 0.87)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `c7c061c9`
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
- playwright_browser.py
- time
- h
- memory_manager.py
- HighCourtDatabase
- memory_manager.py
- DynamicModelSelector
- AppState
- silent_command
- authorize_action
- Config
- permissions.rs
- dispatch_task_with_db
- KnowledgeGraphEngine
- restore_external_focus
- BizDevStore
- TptyCourtUpdateBackend
- escapeHtml
- streamDiscussionAndSpeak
- clone
- xi
- get_discovered_cached
- VoicePipelineController
- U
- permissions.py
- neural_tts_service.py
- processDirective
- c_void
- serve_ai_router
- store
- r
- SwarmEngine
- text_postprocess.py
- DesktopElement
- tpty_court_update.py
- HighCourtCaseAgent
- paste_text
- ur
- Mutex
- reliability.py
- pipecat_voice_agent.py
- TaskPlanner
- .store
- 🤖 3. Multi-Agent Orchestration Roster
- local_auth.py
- TptyCourtDatabase
- enumerate_monitors
- vision_wasm_module_internal.js
- get_active_window_details
- test_security_and_regressions.py
- segment
- AudioDeviceBinding
- package.json
- enumerate_monitors
- EcapaAndSttProcessor
- 🧠 2. Core Architectural Pillars
- evaluate
- hotkey_ptt.rs
- 🛠️ 4. Specialized Capability Modules
- CheckpointStore
- capture_screen_bgra_gdi
- n
- abort
- AudioEnhancer
- ExceptionInfo
- EcapaSpeakerVerifier
- ChittoorCourtClient
- PipelineTelemetry
- ensure_foreground_integrity_allows_input
- MemoryManager
- SpeculativeTurnAgent
- CLAUDE.md
- JARVIS End-to-End System Logic & Architecture
- TelephoneContact
- copy-exe.js
- setup-env.js
- notifications.js
- navigate_target_sync
- be
- 🧠 2. Core Architectural Pillars
- LocalFirstRouter
- paste_wnd_proc
- tirupati_court_case.py
- FakeCourtSelect
- pump_thread
- entries
- createWasm
- createWasm
- ComponentDiagnostics
- JarvisNeuralClient
- Value
- Tirupati Court Case
- default.json
- .test_dynamic_model_selector_falls_back_after_failure
- makeEntry
- instantiateArrayBuffer
- makeEntry
- Company Policies
- High Court Case
- desktop_smart_command_inner
- JarvisTaskPlanner
- init
- makeBlendState
- makeVertexAttributes
- makeBlendState
- makeVertexAttributes
- register_court_workflow_routes
- FakeCourtDetailsPage
- agentRing.js
- getFullscreenElement
- run
- makeColorAttachments
- run
- makeColorAttachments
- llm_client.py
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
- JARVIS Agent Architecture & Multi-Agent Roadmap
- jarvis
- readdir
- JARVIS Refactor — Phase 0 Baseline Report
- run_control_server
- unittest
- PHASE6_CLEANUP_AUDIT.md
- run_powershell_sync

## God Nodes (most connected - your core abstractions)
1. `ModuleFactory()` - 132 edges
2. `execute_system_action_unchecked()` - 67 edges
3. `U()` - 52 edges
4. `serve_ai_router()` - 44 edges
5. `MemoryManager` - 39 edges
6. `Config` - 37 edges
7. `desktop_smart_command_inner()` - 33 edges
8. `TestCoreModules` - 31 edges
9. `TptyCourtUpdateBackend` - 31 edges
10. `SwarmEngine` - 29 edges

## Surprising Connections (you probably didn't know these)
- `1. Dynamic Model Selection` --references--> `TemporalContext`  [INFERRED]
  README.md → core/context.py
- `Key Architectural Rules & Conventions` --references--> `authFetch()`  [INFERRED]
  CLAUDE.md → src/modules/tauriBridge.js
- `2. Frontend UI & Client Modules (Vanilla JS / ES Modules / WebView2)` --references--> `invoke()`  [INFERRED]
  LOGIC.md → src/main.js
- `2. Real-Time Voice Engine, Audio Enhancement & ECAPA-TDNN` --references--> `processDirective()`  [INFERRED]
  README.md → src/main.js
- `2. Frontend UI & Client Modules (Vanilla JS / ES Modules / WebView2)` --references--> `VoicePipelineController`  [INFERRED]
  LOGIC.md → src/modules/voicePipeline.js

## Import Cycles
- 1-file cycle: `src-tauri/src/lib.rs -> src-tauri/src/lib.rs`

## Communities (152 total, 45 thin omitted)

### Community 1 - "desktop_intel.rs"
Cohesion: 0.01
Nodes (6): DesktopFramePayload, EVENT_HOOK_RUNNING, MIRROR_RUNNING, SELECTED_MONITOR_INDEX, stop_desktop_mirror(), stop_mirror_loop()

### Community 2 - "main.js"
Cohesion: 0.02
Nodes (123): appendDialDigit(), audioTimeData, btnAutoDetect, btnDialerCall, btnDialerLink, btnDockCall, btnDockMail, btnDockMusic (+115 more)

### Community 3 - "vision_bundle.js"
Cohesion: 0.03
Nodes (47): addAudioToStream(), addAudioToStreamWithShape(), addStringRecordToStream(), attachAudioListener(), attachBoolListener(), attachBoolVectorListener(), attachDoubleListener(), attachDoubleVectorListener() (+39 more)

### Community 4 - "lib.rs"
Cohesion: 0.03
Nodes (80): ACTIVE_AI_ROUTER_PID, ACTIVE_PLAYWRIGHT_PID, ACTIVE_QR_PID, ACTIVE_TTS_SERVICE_PID, CachedModelCatalog, ChildWindowInfo, CREATE_NO_WINDOW, CRYPTPROTECT_UI_FORBIDDEN (+72 more)

### Community 6 - "paste_tx.rs"
Cohesion: 0.03
Nodes (9): CLASS_NAME, FAILED_INJECTION_TIMEOUT, IMAGE_BITMAP_TYPE, LR_CREATEDIBSECTION_FLAG, MAX_FORMAT_BYTES, QUIET_PERIOD, RESTORE_TIMEOUT, TIMER_ID (+1 more)

### Community 7 - "execute_system_action_unchecked"
Cohesion: 0.07
Nodes (64): battery_info_op(), check_fast_path(), clear_field(), click_at_coords(), click_left(), click_right(), close_windows_app_or_process(), copy_dir_recursive() (+56 more)

### Community 8 - "playwright_browser.py"
Cohesion: 0.13
Nodes (11): get_approval_manager(), _is_unsafe_ip(), resolve_and_pin_public_url(), validate_public_http_url(), handle_action(), handle_health(), handle_security(), main() (+3 more)

### Community 9 - "time"
Cohesion: 0.16
Nodes (9): _auth_headers(), benchmark_6_vs_12_threads(), _http_get(), _http_post_json(), test_mode_router(), test_tts_and_fallbacks(), _wait_health(), LocalModeRouter (+1 more)

### Community 10 - "h"
Cohesion: 0.12
Nodes (44): Ac(), ar(), at(), bc(), Be(), bi(), Bt(), cr() (+36 more)

### Community 11 - "memory_manager.py"
Cohesion: 0.12
Nodes (10): _compute_embedding(), _compute_embedding_with_meta(), _compute_hash_embedding(), _cosine_similarity(), _estimate_tokens(), get_memory_manager(), MemoryEntry, _OnnxMemoryEmbedder (+2 more)

### Community 12 - "HighCourtDatabase"
Cohesion: 0.11
Nodes (7): HighCourtDatabase, HighCourtCaseAgent, HighCourtWorkflowMonitor, HighCourtUpdateBackend, _create_temp_high_court_db(), StubHighCourtClient, TestHighCourtWorkflow

### Community 13 - "memory_manager.py"
Cohesion: 0.18
Nodes (6): classify_rust_memory(), format_learned_action(), main(), run_migration(), verify_recalls(), test_all()

### Community 14 - "DynamicModelSelector"
Cohesion: 0.13
Nodes (9): DynamicModelSelector, encode_image_bytes(), _extract_param_size(), _extract_quantization(), _format_context(), _is_chat_candidate(), ModelCandidate, _positive_int() (+1 more)

### Community 15 - "AppState"
Cohesion: 0.10
Nodes (37): AppState, ask_jarvis(), AvailableModelInfo, build_filtered_models(), build_jarvis_complete_context(), call_model_router(), check_has_mic(), discover_models_dynamic() (+29 more)

### Community 16 - "silent_command"
Cohesion: 0.08
Nodes (46): airdrop_file_to_phone(), auto_sync_phone(), cancel_qr_pairing(), check_qr_pairing_status(), connect_adb_mdns_services(), dial_phone_call_sync(), end_phone_call(), ensure_service_running() (+38 more)

### Community 17 - "authorize_action"
Cohesion: 0.11
Nodes (21): desktop_scroll_at(), send_mouse_scroll_at(), clear_memory_items(), dial_phone_call(), dispatch_parsed_action(), execute_system_action(), execute_task_pipeline(), run_direct_action() (+13 more)

### Community 18 - "Config"
Cohesion: 0.20
Nodes (7): main(), _cfg(), Config, _discover_piper_model(), _parse_env_file(), check_cartesia(), check_deepgram()

### Community 19 - "permissions.rs"
Cohesion: 0.10
Nodes (26): test_permission_manager_policies(), check_sync_policy(), classify_action(), default_decision(), get_permission_policies(), get_state(), load_policies_from_disk(), normalize_action() (+18 more)

### Community 20 - "dispatch_task_with_db"
Cohesion: 0.17
Nodes (18): AgentDef, DEFAULT_AGENTS, DEFAULT_DEPARTMENTS, DeptDef, dispatch_task_with_db(), epoch_millis(), get_snapshot_with_db(), log_activity() (+10 more)

### Community 21 - "KnowledgeGraphEngine"
Cohesion: 0.06
Nodes (5): KnowledgeGraphEngine, _tokenize(), TestTools, DevTools, WebSearchTool

### Community 22 - "restore_external_focus"
Cohesion: 0.16
Nodes (29): AttachThreadInput(), BOOL, BringWindowToTop(), child_enum_proc(), click_element_by_name(), DWORD, enum_proc(), EnumChildWindows() (+21 more)

### Community 23 - "BizDevStore"
Cohesion: 0.11
Nodes (7): BizDevStore, utc_now(), FreelanceScout, JobScout, CompanyProjectManager, test_bizdev_agents_create_and_track_records(), test_bizdev_roster_contains_only_three_replacements()

### Community 24 - "TptyCourtUpdateBackend"
Cohesion: 0.13
Nodes (6): ECourtsSearchResult, _empty_summary(), TptyCourtUpdateBackend, FakeECourtsClient, RecordingECourtsClient, TestTptyCourtUpdateBackend

### Community 25 - "escapeHtml"
Cohesion: 0.15
Nodes (29): classifyVoiceMode(), probeEndpointWithDeadline(), openDiscussionStreamResponse(), AgentSwarmUI, CATEGORY_META, createBotGlyphSvg(), authFetch(), escapeHtml() (+21 more)

### Community 26 - "streamDiscussionAndSpeak"
Cohesion: 0.14
Nodes (19): ActionRollbackStack, invoke(), isDuplicateOrSimilarVoice(), NaviAirDrop, NaviBiometricHologram, NaviCenterHologramEngine, NaviDesktopIntelligence, NaviFileSearch (+11 more)

### Community 27 - "clone"
Cohesion: 0.13
Nodes (28): au(), Bu(), C(), clone(), close(), cu(), Dc(), du() (+20 more)

### Community 28 - "xi"
Cohesion: 0.10
Nodes (31): Ci(), cn(), d(), dn(), en(), F(), fn(), gn() (+23 more)

### Community 29 - "get_discovered_cached"
Cohesion: 0.21
Nodes (10): collect_files_recursive(), discover_mcp(), discover_resources(), discover_skills(), DISCOVERY_CACHE, DiscoveryCache, get_cache(), get_discovered_cached() (+2 more)

### Community 30 - "VoicePipelineController"
Cohesion: 0.11
Nodes (19): extractSpeakableClause(), finishSpeechTurn(), initPermissionListener(), isSentenceBoundaryAt(), normalizeTextForSpeech(), runStartupReadinessAndGreeting(), selectPreferredSpeechVoice(), setMicrophoneListening() (+11 more)

### Community 31 - "U"
Cohesion: 0.14
Nodes (30): ao(), baseOptions(), br(), _e(), ec(), eh(), eu(), Fc() (+22 more)

### Community 32 - "permissions.py"
Cohesion: 0.10
Nodes (10): ApprovalManager, ApprovalRecord, _binding_hash(), classify_action(), normalize_action(), redact_audit_obj(), redact_audit_text(), ResourceLimits (+2 more)

### Community 33 - "neural_tts_service.py"
Cohesion: 0.06
Nodes (16): HumanParticleSystem, main(), Particle3D, _build_audio_response(), _ensure_and_preload_ack_clips(), _ensure_and_preload_greeting_clips(), generate_kokoro_sync(), generate_piper_sync() (+8 more)

### Community 34 - "processDirective"
Cohesion: 0.13
Nodes (23): Agent 1: Pipecat Voice Agent, Anti-Collision Arbiter & Speaker Verification, 2. Frontend UI & Client Modules (Vanilla JS / ES Modules / WebView2), 3. Unified Anti-Collision Voice Matrix & Audio Enhancement, checkProactiveHardwareAlerts(), drawSparkline(), formatCleanModelName(), getLocalModelUsageMap(), getTokenSlotInfo() (+15 more)

### Community 35 - "c_void"
Cohesion: 0.13
Nodes (20): assign_child(), AssignProcessToJobObject(), CreateJobObjectA(), CryptProtectData(), CryptUnprotectData(), DataBlob, get_vault_file_path(), load_vault_map() (+12 more)

### Community 36 - "serve_ai_router"
Cohesion: 0.08
Nodes (15): _normalize_text_for_speech(), serve_ai_router(), handle_chat(), handle_chat_stream(), handle_chat_tool(), handle_memory_forget(), handle_memory_recall(), handle_memory_store() (+7 more)

### Community 37 - "store"
Cohesion: 0.15
Nodes (25): append_outbox(), build_context_snippet(), clear(), ConversationTurn, cosine_similarity(), flush_outbox(), get_conversation_file_path(), get_memory_file_path() (+17 more)

### Community 38 - "r"
Cohesion: 0.17
Nodes (23): A(), Ch(), constructor(), dh(), dt(), fh(), flush(), Ih (+15 more)

### Community 39 - "SwarmEngine"
Cohesion: 0.16
Nodes (4): _probe_http(), _probe_tcp(), SwarmEngine, _utc_now()

### Community 40 - "text_postprocess.py"
Cohesion: 0.33
Nodes (8): apply_custom_vocabulary(), _find_best_match(), _levenshtein(), load_custom_vocabulary(), _match_key(), postprocess_transcript(), remove_filler_words(), _soundex()

### Community 41 - "DesktopElement"
Cohesion: 0.14
Nodes (21): click_element_by_query(), collect_uia_element(), control_type_label(), desktop_scan_elements(), DesktopElement, elements_store(), get_cached_ui_labels(), get_process_start_time() (+13 more)

### Community 42 - "tpty_court_update.py"
Cohesion: 0.12
Nodes (7): _clean_cell_value(), contains_name_tokens(), contains_whole_name(), ECourtsSearchProtocol, parse_date(), same_hearing_date(), validate_hearing_date()

### Community 43 - "HighCourtCaseAgent"
Cohesion: 0.09
Nodes (9): LegalAgent, LegalAgentResult, CompanyPoliciesAgent, TirupatiCourtCaseAgent, StubRAG, StubRouter, TestLegalAgents, UnconfiguredSheetsClient (+1 more)

### Community 44 - "paste_text"
Cohesion: 0.25
Nodes (21): CF_UNICODETEXT, CloseClipboard(), EmptyClipboard(), get_clipboard_text(), GetClipboardData(), GlobalAlloc(), GlobalFree(), GlobalLock() (+13 more)

### Community 45 - "ur"
Cohesion: 0.17
Nodes (21): ae(), B(), ce(), de(), ee(), fe(), get(), he() (+13 more)

### Community 46 - "Mutex"
Cohesion: 0.27
Nodes (10): EVENT_APP_HANDLE, frame_store(), frame_ts_store(), get_cached_frame_if_fresh(), LATEST_ELEMENTS, LATEST_FRAME_B64, LATEST_FRAME_TS, OCR_CACHE (+2 more)

### Community 47 - "reliability.py"
Cohesion: 0.10
Nodes (9): classify_error(), ErrorCategory, is_retryable(), run_with_timeout_and_retry(), TaskPlanModel, TaskStepModel, TelemetryTracker, TestPhase2Reliability (+1 more)

### Community 48 - "pipecat_voice_agent.py"
Cohesion: 0.10
Nodes (9): main(), sample_particles(), get_page_pngs(), sample_particles(), find_pngs(), run_simulation(), sample_image_particles(), render_preview() (+1 more)

### Community 50 - ".store"
Cohesion: 0.17
Nodes (5): _is_destructive_action(), _luhn_valid(), scrub_secrets(), _replace_card(), TestFinalMemoryArchitecture

### Community 51 - "🤖 3. Multi-Agent Orchestration Roster"
Cohesion: 0.17
Nodes (12): 🤖 3. Multi-Agent Orchestration Roster, Agent 10: Dynamic Skills, Swarm & Browser Automation Agent, Agent 2: Speculative Preemptive Generation Agent, Agent 3: Memory Persistence, RAG & Knowledge Graph Agent, Agent 4: Web Research Agent, Agent 5: Desktop Intelligence, UIA & Permissions Agent, Agent 6: Phone Sync & Device Radar Agent, Agent 7: Sentinel Hardware, Geolocation & Telemetry Agent (+4 more)

### Community 52 - "local_auth.py"
Cohesion: 0.22
Nodes (7): build_aiohttp_security_middleware(), security_middleware(), extract_token_from_headers_and_query(), get_local_auth_token(), is_allowed_origin(), verify_token(), run_check()

### Community 54 - "enumerate_monitors"
Cohesion: 0.18
Nodes (11): apply_capture_exclusion(), capture_screen_bgra(), capture_screen_bgra_wgc_once(), encode_bgra_downscaled_jpeg(), read_wgc_frame_bgra(), start_event_driven_monitor(), start_mirror_loop(), test_capture_and_jpeg_encode() (+3 more)

### Community 56 - "get_active_window_details"
Cohesion: 0.27
Nodes (11): ActiveWindowInfo, desktop_get_active_window(), ensure_external_target_window(), get_active_window_details(), ocr_cache(), OcrCache, run_native_ocr_cached(), run_native_ocr_on_screen() (+3 more)

### Community 57 - "test_security_and_regressions.py"
Cohesion: 0.14
Nodes (4): CustomSkill, SkillsRegistry, TestSecurityAndRegressions, AntiSpoofDetector

### Community 58 - "segment"
Cohesion: 0.15
Nodes (17): addGpuBufferToStream(), cb(), Cc(), Da(), eb(), Ga(), ha(), Na() (+9 more)

### Community 60 - "package.json"
Cohesion: 0.14
Nodes (15): dependencies, @mediapipe/tasks-vision@^1.2.3, devDependencies, @tauri-apps/cli@^2, name, private, scripts, build (+7 more)

### Community 61 - "enumerate_monitors"
Cohesion: 0.29
Nodes (8): desktop_list_monitors(), desktop_set_monitor(), enumerate_monitors(), get_screen_size(), get_selected_monitor(), MonitorInfo, test_multi_monitor_enumeration(), win_event_proc()

### Community 62 - "EcapaAndSttProcessor"
Cohesion: 0.12
Nodes (14): test_stt_and_fallbacks(), EcapaAndSttProcessor, _clean_stt_text(), _transcribe_moonshine_sync(), emit_event(), main(), _enqueue_audio(), feed_audio() (+6 more)

### Community 63 - "🧠 2. Core Architectural Pillars"
Cohesion: 0.22
Nodes (8): ⚡ 1. Finalized Component Matrix, 1. Python Neural Backend Setup, 2. Configure Environment, 3. Run Automated Tests, 4. Build & Run Desktop Application, JARVIS, 📁 Project Structure, 🚀 Quickstart Guide

### Community 64 - "evaluate"
Cohesion: 0.22
Nodes (11): evaluate(), finishes_after_quiet_period_once_read(), finishes_on_ownership_lost(), ignores_eager_read_before_injection(), keeps_waiting_without_receipt_within_timeout(), reliable_paste_text(), state_after_publish(), TxState (+3 more)

### Community 66 - "🛠️ 4. Specialized Capability Modules"
Cohesion: 0.12
Nodes (16): 10. Speculative Generation, Task Planner & Kernel Job Objects, 11. Voice Mode Router, Global Push-to-Talk & Delayed-Render Clipboard, 12. Department & Swarm Agents (Legal & BizDev), 1. Dynamic Temporal & Geolocation Anchoring, ⚡ 1. Finalized Component Matrix, 🎯 2. Master Action Taxonomy, 2. Socratic Debate & Persona Logic, 🧩 3. Installed Dynamic Skills (`skills/*.json`) (+8 more)

### Community 67 - "CheckpointStore"
Cohesion: 0.18
Nodes (4): RedactedAuditLogger, CheckpointStore, ReliableTaskRunner, TestPhase4Orchestrator

### Community 68 - "capture_screen_bgra_gdi"
Cohesion: 0.30
Nodes (15): capture_screen_bgra_gdi(), BitBlt(), capture_screen_ram(), CreateCompatibleBitmap(), CreateCompatibleDC(), DeleteDC(), DeleteObject(), GetDC() (+7 more)

### Community 69 - "n"
Cohesion: 0.19
Nodes (14): Cs(), fi(), hn(), initializeGraph(), ki(), n(), Ri(), setGraph() (+6 more)

### Community 70 - "abort"
Cohesion: 0.14
Nodes (11): abort(), assert(), createLazyFile(), stream_ops, forceLoadFile(), getBinarySync(), getMouseWheelDelta(), getWasmBinary() (+3 more)

### Community 71 - "AudioEnhancer"
Cohesion: 0.12
Nodes (3): TestBaselineSmoke, AudioEnhancer, SileroWakeWordProcessor

### Community 74 - "ChittoorCourtClient"
Cohesion: 0.11
Nodes (6): AndhraPradeshHighCourtClient, single(), CaseVerificationError, ChittoorCourtClient, single(), normalize_text()

### Community 76 - "ensure_foreground_integrity_allows_input"
Cohesion: 0.18
Nodes (11): current_process_integrity_rid(), desktop_click_at(), desktop_type_text(), ensure_foreground_integrity_allows_input(), integrity_permits_input(), is_transparent_web_wrapper(), process_integrity_rid(), send_mouse_click_at() (+3 more)

### Community 79 - "CLAUDE.md"
Cohesion: 0.25
Nodes (7): Building & Running, Documentation Map, Essential Commands, Key Architectural Rules & Conventions, Knowledge Graph (Graphify), Project Overview, Testing

### Community 80 - "JARVIS End-to-End System Logic & Architecture"
Cohesion: 0.29
Nodes (7): 1. Desktop Shell & Native Windows Runtime (Rust / Tauri v2), 3. Voice Pipeline, STT & TTS, 4. Core AI, Routing, Planning & Security Logic (Python), 5. Memory, RAG & Knowledge Graph, 6. Tools, Automation & Code Intelligence, 7. Domain Agents & Dynamic Skills, JARVIS End-to-End System Logic & Architecture

### Community 81 - "TelephoneContact"
Cohesion: 0.33
Nodes (10): add_telephone_contact(), find_contact_by_query(), get_telephone_directory(), get_telephone_directory_path(), load_telephone_contacts(), lookup_telephone_contact(), normalize_contact_query(), parse_telephone_directory_json() (+2 more)

### Community 82 - "copy-exe.js"
Cohesion: 0.18
Nodes (6): destDll, destExe, __dirname, rootDir, srcDll, srcExe

### Community 83 - "setup-env.js"
Cohesion: 0.18
Nodes (4): __dirname, reqFile, rootDir, venvDir

### Community 84 - "notifications.js"
Cohesion: 0.31
Nodes (7): JarvisDialer, getAppMeta(), getToastContainer(), seenNotifications, showToast(), startPhoneNotificationSync(), JarvisSoundscape

### Community 85 - "navigate_target_sync"
Cohesion: 0.33
Nodes (6): desktop_navigate_target(), get_known_folder_path(), navigate_target_sync(), shell_open(), test_known_folders_resolution(), to_wide()

### Community 87 - "🧠 2. Core Architectural Pillars"
Cohesion: 0.33
Nodes (6): 1. Dynamic Model Selection, 🧠 2. Core Architectural Pillars, 2. Real-Time Voice Engine, Audio Enhancement & ECAPA-TDNN, 3. Windows DPAPI Key Vault & Kernel Process Lifecycle, 4. Local Long-Term Memory & Optional RAG, 5. Desktop Intelligence, WGC Capture & Holographic HUD

### Community 88 - "LocalFirstRouter"
Cohesion: 0.17
Nodes (3): LocalFirstRouter, RouteDecision, TestPhase3LocalAI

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

### Community 98 - "Value"
Cohesion: 0.23
Nodes (12): get_high_court_cases(), get_swarm_db_path(), get_tpty_court_cases(), read_court_cases_from_db(), scan_skills_registry(), swarm_dispatch_task(), swarm_get_state(), swarm_heartbeat() (+4 more)

### Community 99 - "Tirupati Court Case"
Cohesion: 0.33
Nodes (5): Capabilities, Primary Module, Responsibility, Tirupati Court Case, Workflow Monitor

### Community 100 - "default.json"
Cohesion: 0.33
Nodes (5): description, identifier, permissions, $schema, windows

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

### Community 107 - "desktop_smart_command_inner"
Cohesion: 0.15
Nodes (20): CdpTabInfo, desktop_smart_command(), desktop_smart_command_inner(), find_best_matching_element(), find_learned_action(), learned_actions_path(), LearnedAction, load_learned_actions() (+12 more)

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

### Community 123 - "llm_client.py"
Cohesion: 0.08
Nodes (7): ContextCompressor, TemporalContext, LLMRouter, needs_web_search(), build_system_prompt(), TestCoreModules, PiperTTSFallback

### Community 124 - "syncfs"
Cohesion: 1.00
Nodes (3): syncfs(), doCallback(), done()

### Community 143 - "JARVIS Agent Architecture & Multi-Agent Roadmap"
Cohesion: 0.22
Nodes (6): ⚡ 1. Finalized Component Matrix, 🧠 2. Cognitive Multi-Tier Brain Hierarchy, 🎯 4. Optional Local Provider Ranking, 📜 5. Build, Deployment & Verification Rules, Dynamic Model Discovery and Selection, JARVIS Agent Architecture & Multi-Agent Roadmap

### Community 150 - "JARVIS Refactor — Phase 0 Baseline Report"
Cohesion: 0.29
Nodes (6): 1. Hardware, OS & Runtime Versions, 2. Feature Status Matrix, 3. Baseline Test Results, 4. Baseline Performance & Resource Measurements, JARVIS Refactor — Phase 0 Baseline Report, Key Python & JS/Rust Dependencies

### Community 152 - "unittest"
Cohesion: 0.08
Nodes (4): PostgresManager, HybridRAGEngine, OfflineSyncQueue, TestMemoryEngine

### Community 159 - "run_powershell_sync"
Cohesion: 0.32
Nodes (8): check_is_elevated(), desktop_init_powershell(), desktop_run_powershell(), PowerShellInitInfo, PowerShellResult, ps_cwd_store(), run_powershell_sync(), test_powershell_execution()

## Knowledge Gaps
- **14 isolated node(s):** `RFC-2279`, `RFC-3629`, `jarvis`, `Allow`, `Deny` (+9 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1235 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **45 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `Config` connect `Config` to `SwarmEngine`, `time`, `memory_manager.py`, `HighCourtDatabase`, `DynamicModelSelector`, `pipecat_voice_agent.py`, `KnowledgeGraphEngine`, `LocalFirstRouter`, `tirupati_court_case.py`, `llm_client.py`, `unittest`, `EcapaAndSttProcessor`?**
  _High betweenness centrality (0.022) - this node is a cross-community bridge._
- **Are the 70 inferred relationships involving `ModuleFactory()` (e.g. with `__asyncjs__mediapipe_map_buffer_jspi()` and `BeginGlQueryTiming()`) actually correct?**
  _`ModuleFactory()` has 70 INFERRED edges - model-reasoned connections that need verification._
- **What connects `RFC-2279`, `RFC-3629`, `jarvis` to the rest of the system?**
  _14 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `vision_wasm_internal.js` be split into smaller, more focused modules?**
  _Cohesion score 0.009009009009009009 - nodes in this community are weakly interconnected._
- **Why does `AudioDeviceBinding` connect `AudioDeviceBinding` to `pipecat_voice_agent.py`, `llm_client.py`?**
  _High betweenness centrality (0.018) - this node is a cross-community bridge._
- **Are the 8 inferred relationships involving `U()` (e.g. with `de()` and `La()`) actually correct?**
  _`U()` has 8 INFERRED edges - model-reasoned connections that need verification._
- **Should `desktop_intel.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.01458966565349544 - nodes in this community are weakly interconnected._