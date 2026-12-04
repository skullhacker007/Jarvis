# Graph Report - Jarvis  (2026-12-04)

## Corpus Check
- 127 files · ~1,612,029 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 37 file(s) not represented in the graph (top: .exe 8, .db 7, (none) 4)

## Summary
- 3057 nodes · 6730 edges · 141 communities (92 shown, 49 thin omitted)
- Extraction: 93% EXTRACTED · 7% INFERRED · 0% AMBIGUOUS · INFERRED: 473 edges (avg confidence: 0.87)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `25ad4887`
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
- MemoryManager
- json
- h
- llm_client.py
- HighCourtDatabase
- tpty_court_update.py
- DynamicModelSelector
- AppState
- silent_command
- test_security_and_regressions.py
- Config
- permissions.rs
- tirupati_court_case.py
- KnowledgeGraphEngine
- restore_external_focus
- BizDevStore
- TptyCourtUpdateBackend
- escapeHtml
- streamDiscussionAndSpeak
- clone
- xi
- swarm.rs
- VoicePipelineController
- U
- re
- neural_tts_service.py
- processDirective
- c_void
- serve_ai_router
- store
- r
- SwarmEngine
- pipecat_voice_agent.py
- desktop_smart_command_inner
- ChittoorCourtClient
- TirupatiCourtCaseAgent
- paste_text
- ur
- DesktopElement
- AppHandle
- WebSearchTool
- HumanParticleSystem
- 🤖 3. Multi-Agent Orchestration Roster
- HybridRAGEngine
- TptyCourtDatabase
- enumerate_monitors
- vision_wasm_module_internal.js
- Mutex
- SkillsRegistry
- segment
- AudioDeviceBinding
- package.json
- DiscoveryCache
- EcapaAndSttProcessor
- 🧠 2. Core Architectural Pillars
- evaluate
- ensure_foreground_integrity_allows_input
- 🛠️ 4. Specialized Capability Modules
- .test_dynamic_model_selector_falls_back_after_failure
- capture_screen_bgra_gdi
- n
- abort
- AudioEnhancer
- ExceptionInfo
- EcapaSpeakerVerifier
- FakeCourtDetailsPage
- PipelineTelemetry
- DevTools
- SpeculativeTurnAgent
- TaskPlanner
- hotkey_ptt.rs
- TelephoneContact
- copy-exe.js
- setup-env.js
- notifications.js
- Value
- be
- main
- run_powershell_sync
- paste_wnd_proc
- FakeCourtSelect
- pump_thread
- entries
- createWasm
- createWasm
- ComponentDiagnostics
- JarvisNeuralClient
- Tirupati Court Case
- default.json
- authorize_action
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
- AntiSpoofDetector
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
- jarvis
- readdir

## God Nodes (most connected - your core abstractions)
1. `ModuleFactory()` - 132 edges
2. `execute_system_action_unchecked()` - 68 edges
3. `U()` - 52 edges
4. `serve_ai_router()` - 41 edges
5. `Config` - 40 edges
6. `MemoryManager` - 34 edges
7. `desktop_smart_command_inner()` - 33 edges
8. `TestCoreModules` - 31 edges
9. `TptyCourtUpdateBackend` - 31 edges
10. `r()` - 29 edges

## Surprising Connections (you probably didn't know these)
- `1. Dynamic Model Selection` --references--> `TemporalContext`  [INFERRED]
  README.md → core/context.py
- `2. Real-Time Voice Engine, Audio Enhancement & ECAPA-TDNN` --references--> `EcapaSpeakerVerifier`  [INFERRED]
  README.md → voice/ecapa_verifier.py
- `2. Real-Time Voice Engine, Audio Enhancement & ECAPA-TDNN` --references--> `processDirective()`  [INFERRED]
  README.md → src/main.js
- `2. Real-Time Voice Engine, Audio Enhancement & ECAPA-TDNN` --references--> `AudioEnhancer`  [INFERRED]
  README.md → voice/audio_enhancer.py
- `Agent 1: Pipecat Voice Agent, Anti-Collision Arbiter & Speaker Verification` --references--> `processDirective()`  [INFERRED]
  AGENTS.md → src/main.js

## Import Cycles
- 1-file cycle: `src-tauri/src/lib.rs -> src-tauri/src/lib.rs`

## Communities (141 total, 49 thin omitted)

### Community 1 - "desktop_intel.rs"
Cohesion: 0.01
Nodes (6): DesktopFramePayload, EVENT_HOOK_RUNNING, MIRROR_RUNNING, SELECTED_MONITOR_INDEX, stop_desktop_mirror(), stop_mirror_loop()

### Community 2 - "main.js"
Cohesion: 0.02
Nodes (122): appendDialDigit(), audioTimeData, btnAutoDetect, btnDialerCall, btnDialerLink, btnDockCall, btnDockMail, btnDockMusic (+114 more)

### Community 3 - "vision_bundle.js"
Cohesion: 0.03
Nodes (47): addAudioToStream(), addAudioToStreamWithShape(), addStringRecordToStream(), attachAudioListener(), attachBoolListener(), attachBoolVectorListener(), attachDoubleListener(), attachDoubleVectorListener() (+39 more)

### Community 4 - "lib.rs"
Cohesion: 0.03
Nodes (71): ACTIVE_AI_ROUTER_PID, ACTIVE_PLAYWRIGHT_PID, ACTIVE_QR_PID, ACTIVE_TTS_SERVICE_PID, CachedModelCatalog, ChildWindowInfo, CREATE_NO_WINDOW, CRYPTPROTECT_UI_FORBIDDEN (+63 more)

### Community 6 - "paste_tx.rs"
Cohesion: 0.03
Nodes (9): CLASS_NAME, FAILED_INJECTION_TIMEOUT, IMAGE_BITMAP_TYPE, LR_CREATEDIBSECTION_FLAG, MAX_FORMAT_BYTES, QUIET_PERIOD, RESTORE_TIMEOUT, TIMER_ID (+1 more)

### Community 7 - "execute_system_action_unchecked"
Cohesion: 0.07
Nodes (66): battery_info_op(), check_fast_path(), clear_field(), click_at_coords(), click_element_by_name(), click_left(), click_right(), close_windows_app_or_process() (+58 more)

### Community 8 - "MemoryManager"
Cohesion: 0.05
Nodes (22): _compute_embedding(), _compute_embedding_with_meta(), _compute_hash_embedding(), _cosine_similarity(), _estimate_tokens(), get_memory_manager(), _is_destructive_action(), _luhn_valid() (+14 more)

### Community 9 - "json"
Cohesion: 0.10
Nodes (16): main(), sample_particles(), sample_particles(), run_simulation(), sample_image_particles(), render_preview(), sample_particles(), benchmark_6_vs_12_threads() (+8 more)

### Community 10 - "h"
Cohesion: 0.12
Nodes (44): Ac(), ar(), at(), bc(), Be(), bi(), Bt(), cr() (+36 more)

### Community 11 - "llm_client.py"
Cohesion: 0.10
Nodes (6): ContextCompressor, TemporalContext, LLMRouter, build_system_prompt(), TestCoreModules, PiperTTSFallback

### Community 12 - "HighCourtDatabase"
Cohesion: 0.11
Nodes (7): HighCourtDatabase, HighCourtCaseAgent, HighCourtWorkflowMonitor, HighCourtUpdateBackend, _create_temp_high_court_db(), StubHighCourtClient, TestHighCourtWorkflow

### Community 13 - "tpty_court_update.py"
Cohesion: 0.11
Nodes (7): _clean_cell_value(), contains_name_tokens(), contains_whole_name(), ECourtsSearchProtocol, parse_date(), same_hearing_date(), validate_hearing_date()

### Community 14 - "DynamicModelSelector"
Cohesion: 0.12
Nodes (9): DynamicModelSelector, encode_image_bytes(), _extract_param_size(), _extract_quantization(), _format_context(), _is_chat_candidate(), ModelCandidate, _positive_int() (+1 more)

### Community 15 - "AppState"
Cohesion: 0.08
Nodes (48): get_cached_ui_labels(), AppState, ask_jarvis(), AvailableModelInfo, build_filtered_models(), build_jarvis_complete_context(), call_model_router(), check_has_mic() (+40 more)

### Community 16 - "silent_command"
Cohesion: 0.09
Nodes (39): airdrop_file_to_phone(), assign_child(), AssignProcessToJobObject(), auto_sync_phone(), cancel_qr_pairing(), check_qr_pairing_status(), dial_phone_call_sync(), end_phone_call() (+31 more)

### Community 17 - "test_security_and_regressions.py"
Cohesion: 0.09
Nodes (16): build_aiohttp_security_middleware(), security_middleware(), extract_token_from_headers_and_query(), get_local_auth_token(), is_allowed_origin(), verify_token(), _is_unsafe_ip(), validate_public_http_url() (+8 more)

### Community 18 - "Config"
Cohesion: 0.08
Nodes (9): main(), _cfg(), Config, _discover_piper_model(), _parse_env_file(), PostgresManager, OfflineSyncQueue, check_cartesia() (+1 more)

### Community 19 - "permissions.rs"
Cohesion: 0.10
Nodes (26): test_permission_manager_policies(), check_sync_policy(), classify_action(), default_decision(), get_permission_policies(), get_state(), load_policies_from_disk(), normalize_action() (+18 more)

### Community 20 - "tirupati_court_case.py"
Cohesion: 0.06
Nodes (23): GoogleSheetsAccessError, GoogleSheetsAPIError, GoogleSheetsAuthenticationError, GoogleSheetsClient, GoogleSheetsConfigurationError, GoogleSheetsError, GoogleSheetsHeaderError, GoogleSheetsProtectedColumnError (+15 more)

### Community 22 - "restore_external_focus"
Cohesion: 0.18
Nodes (26): AttachThreadInput(), BOOL, BringWindowToTop(), child_enum_proc(), DWORD, enum_proc(), EnumChildWindows(), EnumWindows() (+18 more)

### Community 23 - "BizDevStore"
Cohesion: 0.13
Nodes (7): BizDevStore, utc_now(), FreelanceScout, JobScout, CompanyProjectManager, test_bizdev_agents_create_and_track_records(), test_bizdev_roster_contains_only_three_replacements()

### Community 24 - "TptyCourtUpdateBackend"
Cohesion: 0.13
Nodes (6): ECourtsSearchResult, _empty_summary(), TptyCourtUpdateBackend, FakeECourtsClient, RecordingECourtsClient, TestTptyCourtUpdateBackend

### Community 25 - "escapeHtml"
Cohesion: 0.16
Nodes (29): NaviFileSearch, NaviPanelCenterDock, PersistentMemoryManager, AgentSwarmUI, CATEGORY_META, createBotGlyphSvg(), authFetch(), escapeHtml() (+21 more)

### Community 26 - "streamDiscussionAndSpeak"
Cohesion: 0.12
Nodes (29): ActionRollbackStack, extractSpeakableClause(), finishSpeechTurn(), initPermissionListener(), invoke(), isDuplicateOrSimilarVoice(), isSentenceBoundaryAt(), NaviAirDrop (+21 more)

### Community 27 - "clone"
Cohesion: 0.13
Nodes (28): au(), Bu(), C(), clone(), close(), cu(), Dc(), du() (+20 more)

### Community 28 - "xi"
Cohesion: 0.10
Nodes (31): Ci(), cn(), d(), dn(), en(), F(), fn(), gn() (+23 more)

### Community 29 - "swarm.rs"
Cohesion: 0.13
Nodes (26): AgentDef, collect_files_recursive(), DEFAULT_AGENTS, DEFAULT_DEPARTMENTS, DeptDef, discover_integrations(), discover_mcp(), discover_resources() (+18 more)

### Community 30 - "VoicePipelineController"
Cohesion: 0.15
Nodes (7): setMicrophoneListening(), float32ToPcm16(), isDuplicateTranscript(), VOICE_STATES, VoicePipelineController, installMockBrowserEnv(), runTests()

### Community 31 - "U"
Cohesion: 0.14
Nodes (30): ao(), baseOptions(), br(), _e(), ec(), eh(), eu(), Fc() (+22 more)

### Community 32 - "re"
Cohesion: 0.24
Nodes (3): _probe_tcp(), get_page_pngs(), find_pngs()

### Community 33 - "neural_tts_service.py"
Cohesion: 0.13
Nodes (13): _build_audio_response(), _ensure_and_preload_ack_clips(), _ensure_and_preload_greeting_clips(), generate_kokoro_sync(), generate_piper_sync(), generate_sapi_sync(), handle_ack(), handle_greeting() (+5 more)

### Community 34 - "processDirective"
Cohesion: 0.11
Nodes (25): Agent 1: Pipecat Voice Agent, Anti-Collision Arbiter & Speaker Verification, 3. Unified Anti-Collision Voice Matrix & Audio Enhancement, checkProactiveHardwareAlerts(), classifyVoiceMode(), drawSparkline(), formatCleanModelName(), getLocalModelUsageMap(), getTokenSlotInfo() (+17 more)

### Community 35 - "c_void"
Cohesion: 0.11
Nodes (24): CreateJobObjectA(), CryptProtectData(), CryptUnprotectData(), DataBlob, get_cached_tunnel_status(), get_candidate_paths(), get_env_or_file_key(), get_local_env_key() (+16 more)

### Community 36 - "serve_ai_router"
Cohesion: 0.06
Nodes (16): needs_web_search(), _normalize_text_for_speech(), serve_ai_router(), handle_chat(), handle_chat_stream(), handle_chat_tool(), handle_memory_forget(), handle_memory_recall() (+8 more)

### Community 37 - "store"
Cohesion: 0.15
Nodes (25): append_outbox(), build_context_snippet(), clear(), ConversationTurn, cosine_similarity(), flush_outbox(), get_conversation_file_path(), get_memory_file_path() (+17 more)

### Community 38 - "r"
Cohesion: 0.17
Nodes (23): A(), Ch(), constructor(), dh(), dt(), fh(), flush(), Ih (+15 more)

### Community 39 - "SwarmEngine"
Cohesion: 0.19
Nodes (3): _probe_http(), SwarmEngine, _utc_now()

### Community 40 - "pipecat_voice_agent.py"
Cohesion: 0.09
Nodes (10): run_control_server(), handle_enroll(), apply_custom_vocabulary(), _find_best_match(), _levenshtein(), load_custom_vocabulary(), _match_key(), postprocess_transcript() (+2 more)

### Community 41 - "desktop_smart_command_inner"
Cohesion: 0.11
Nodes (29): ActiveWindowInfo, CdpTabInfo, desktop_get_active_window(), desktop_smart_command(), desktop_smart_command_inner(), ensure_external_target_window(), find_best_matching_element(), find_learned_action() (+21 more)

### Community 42 - "ChittoorCourtClient"
Cohesion: 0.11
Nodes (6): AndhraPradeshHighCourtClient, single(), CaseVerificationError, ChittoorCourtClient, single(), normalize_text()

### Community 43 - "TirupatiCourtCaseAgent"
Cohesion: 0.09
Nodes (9): LegalAgent, LegalAgentResult, CompanyPoliciesAgent, TirupatiCourtCaseAgent, StubRAG, StubRouter, TestLegalAgents, UnconfiguredSheetsClient (+1 more)

### Community 44 - "paste_text"
Cohesion: 0.25
Nodes (21): CF_UNICODETEXT, CloseClipboard(), EmptyClipboard(), get_clipboard_text(), GetClipboardData(), GlobalAlloc(), GlobalFree(), GlobalLock() (+13 more)

### Community 45 - "ur"
Cohesion: 0.17
Nodes (21): ae(), B(), ce(), de(), ee(), fe(), get(), he() (+13 more)

### Community 46 - "DesktopElement"
Cohesion: 0.13
Nodes (22): click_element_by_query(), collect_uia_element(), control_type_label(), desktop_scan_elements(), DesktopElement, elements_store(), get_process_start_time(), get_window_identity() (+14 more)

### Community 48 - "AppHandle"
Cohesion: 0.12
Nodes (17): start_ptt_hotkey_listener(), clear_memory_items(), dial_phone_call(), execute_task_pipeline(), get_service_health_status(), recover_failed_component(), recover_http_service(), run() (+9 more)

### Community 50 - "HumanParticleSystem"
Cohesion: 0.13
Nodes (3): HumanParticleSystem, main(), Particle3D

### Community 51 - "🤖 3. Multi-Agent Orchestration Roster"
Cohesion: 0.11
Nodes (17): ⚡ 1. Finalized Component Matrix, 🧠 2. Cognitive Multi-Tier Brain Hierarchy, 🤖 3. Multi-Agent Orchestration Roster, 🎯 4. Optional Local Provider Ranking, 📜 5. Build, Deployment & Verification Rules, Agent 10: Dynamic Skills & Browser Automation Agent, Agent 2: Speculative Preemptive Generation Agent, Agent 3: Memory Persistence & RAG Agent (+9 more)

### Community 54 - "enumerate_monitors"
Cohesion: 0.15
Nodes (14): capture_screen_bgra(), capture_screen_bgra_wgc_once(), desktop_list_monitors(), desktop_set_monitor(), encode_bgra_downscaled_jpeg(), enumerate_monitors(), get_selected_monitor(), MonitorInfo (+6 more)

### Community 56 - "Mutex"
Cohesion: 0.27
Nodes (10): EVENT_APP_HANDLE, frame_store(), frame_ts_store(), get_cached_frame_if_fresh(), LATEST_ELEMENTS, LATEST_FRAME_B64, LATEST_FRAME_TS, OCR_CACHE (+2 more)

### Community 58 - "segment"
Cohesion: 0.15
Nodes (17): addGpuBufferToStream(), cb(), Cc(), Da(), eb(), Ga(), ha(), Na() (+9 more)

### Community 60 - "package.json"
Cohesion: 0.14
Nodes (15): dependencies, @mediapipe/tasks-vision@^1.2.3, devDependencies, @tauri-apps/cli@^2, name, private, scripts, build (+7 more)

### Community 61 - "DiscoveryCache"
Cohesion: 0.47
Nodes (4): DISCOVERY_CACHE, DiscoveryCache, get_cache(), SWARM_DB_INIT

### Community 62 - "EcapaAndSttProcessor"
Cohesion: 0.21
Nodes (4): EcapaAndSttProcessor, _clean_stt_text(), _transcribe_moonshine_sync(), emit_event()

### Community 63 - "🧠 2. Core Architectural Pillars"
Cohesion: 0.14
Nodes (13): 1. Dynamic Model Selection, ⚡ 1. Finalized Component Matrix, 1. Python Neural Backend Setup, 2. Configure Environment, 🧠 2. Core Architectural Pillars, 3. Run Automated Tests, 3. Windows DPAPI Key Vault & Kernel Process Lifecycle, 4. Build & Run Desktop Application (+5 more)

### Community 64 - "evaluate"
Cohesion: 0.22
Nodes (11): evaluate(), finishes_after_quiet_period_once_read(), finishes_on_ownership_lost(), ignores_eager_read_before_injection(), keeps_waiting_without_receipt_within_timeout(), reliable_paste_text(), state_after_publish(), TxState (+3 more)

### Community 65 - "ensure_foreground_integrity_allows_input"
Cohesion: 0.29
Nodes (7): current_process_integrity_rid(), ensure_foreground_integrity_allows_input(), integrity_permits_input(), is_transparent_web_wrapper(), process_integrity_rid(), test_option_a_uia_safeguards(), token_integrity_rid()

### Community 66 - "🛠️ 4. Specialized Capability Modules"
Cohesion: 0.14
Nodes (14): 10. Speculative Generation, Task Planner & Kernel Job Objects, 1. Dynamic Temporal & Geolocation Anchoring, ⚡ 1. Finalized Component Matrix, 🎯 2. Master Action Taxonomy, 2. Socratic Debate & Persona Logic, 🧩 3. Installed Dynamic Skills (`skills/*.json`), 4. Neural Local Voice Synthesis (Kokoro-82M & Piper), 🛠️ 4. Specialized Capability Modules (+6 more)

### Community 68 - "capture_screen_bgra_gdi"
Cohesion: 0.28
Nodes (16): capture_screen_bgra_gdi(), get_screen_size(), BitBlt(), capture_screen_ram(), CreateCompatibleBitmap(), CreateCompatibleDC(), DeleteDC(), DeleteObject() (+8 more)

### Community 69 - "n"
Cohesion: 0.19
Nodes (14): Cs(), fi(), hn(), initializeGraph(), ki(), n(), Ri(), setGraph() (+6 more)

### Community 70 - "abort"
Cohesion: 0.14
Nodes (11): abort(), assert(), createLazyFile(), stream_ops, forceLoadFile(), getBinarySync(), getMouseWheelDelta(), getWasmBinary() (+3 more)

### Community 71 - "AudioEnhancer"
Cohesion: 0.19
Nodes (3): 2. Real-Time Voice Engine, Audio Enhancement & ECAPA-TDNN, AudioEnhancer, SileroWakeWordProcessor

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

### Community 85 - "Value"
Cohesion: 0.36
Nodes (10): get_high_court_cases(), get_swarm_db_path(), get_tpty_court_cases(), read_court_cases_from_db(), scan_skills_registry(), swarm_dispatch_task(), swarm_get_state(), swarm_heartbeat() (+2 more)

### Community 87 - "main"
Cohesion: 0.29
Nodes (9): main(), _enqueue_audio(), feed_audio(), mic_callback(), run_all_probes(), run_mic_probe(), _run_pipeline_loop(), run_stt_probe() (+1 more)

### Community 88 - "run_powershell_sync"
Cohesion: 0.24
Nodes (9): check_is_elevated(), desktop_init_powershell(), desktop_run_powershell(), PowerShellInitInfo, PowerShellResult, ps_cwd_store(), run_powershell_sync(), test_powershell_execution() (+1 more)

### Community 89 - "paste_wnd_proc"
Cohesion: 0.29
Nodes (6): destroy_window_and_shared(), on_timer(), open_clipboard_with_retry(), paste_wnd_proc(), publish(), shared_ptr()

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

### Community 99 - "Tirupati Court Case"
Cohesion: 0.33
Nodes (5): Capabilities, Primary Module, Responsibility, Tirupati Court Case, Workflow Monitor

### Community 100 - "default.json"
Cohesion: 0.33
Nodes (5): description, identifier, permissions, $schema, windows

### Community 101 - "authorize_action"
Cohesion: 0.13
Nodes (18): apply_capture_exclusion(), desktop_click_at(), desktop_navigate_target(), desktop_scroll_at(), desktop_type_text(), get_known_folder_path(), navigate_target_sync(), send_mouse_click_at() (+10 more)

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

## Knowledge Gaps
- **14 isolated node(s):** `RFC-2279`, `RFC-3629`, `jarvis`, `Allow`, `Deny` (+9 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1167 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **49 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `Config` connect `Config` to `re`, `serve_ai_router`, `SwarmEngine`, `MemoryManager`, `json`, `pipecat_voice_agent.py`, `llm_client.py`, `HighCourtDatabase`, `DynamicModelSelector`, `WebSearchTool`, `tirupati_court_case.py`, `EcapaAndSttProcessor`?**
  _High betweenness centrality (0.049) - this node is a cross-community bridge._
- **Are the 70 inferred relationships involving `ModuleFactory()` (e.g. with `__asyncjs__mediapipe_map_buffer_jspi()` and `BeginGlQueryTiming()`) actually correct?**
  _`ModuleFactory()` has 70 INFERRED edges - model-reasoned connections that need verification._
- **What connects `RFC-2279`, `RFC-3629`, `jarvis` to the rest of the system?**
  _14 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `vision_wasm_internal.js` be split into smaller, more focused modules?**
  _Cohesion score 0.009009009009009009 - nodes in this community are weakly interconnected._
- **Why does `serve_ai_router()` connect `serve_ai_router` to `SwarmEngine`, `MemoryManager`, `json`, `llm_client.py`, `HighCourtDatabase`, `test_security_and_regressions.py`, `Config`, `WebSearchTool`, `tirupati_court_case.py`, `TptyCourtDatabase`?**
  _High betweenness centrality (0.031) - this node is a cross-community bridge._
- **Are the 8 inferred relationships involving `U()` (e.g. with `de()` and `La()`) actually correct?**
  _`U()` has 8 INFERRED edges - model-reasoned connections that need verification._
- **Should `desktop_intel.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.01458966565349544 - nodes in this community are weakly interconnected._