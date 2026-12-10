# JARVISFLOW — Deterministic Zero-Token UI, Agent & Subagent Flow

> Single source of truth for internal JARVIS UI actions, departments, agents, subagents, tabs, and module paths across **System Mode** and **Agent Mode**.
> Commands matching these rules execute directly in the local UI router (`src/main.js` -> `tryExecuteJarvisFlow`) with **0 LLM tokens** and **0 screen-checking**.

---

## 1. Format Specification

Each executable rule row uses pipe-delimited columns:

`| <action_id> | <mode> | <target> | <triggers (comma-separated)> | <reply> | <path (optional)> |`

- **action_id**: Internal handler key (`mode`, `dock`, `modal_open`, `modal_close`, `panel`, `token_tab`, `zoom`, `swarm_category`, `swarm_ops`, `swarm_dept`, `swarm_agent`, `swarm_action`, `legal_action`)
- **mode**: `any` | `system` | `agent` (if `system` or `agent`, switches mode first)
- **target**: Exact UI element ID, tab key, department ID, agent code, category key, or action key
- **triggers**: Lowercase phrases / aliases that match directly (with or without leading verbs like `open`, `show`, `go to`, `switch to`, `click`, `tap`, `select`, `run`, `start`, `close`)
- **reply**: Short confirmation spoken/displayed locally
- **path**: End-to-end source/module/UI path for traceability

---

## 2. Mode Switching (System Mode <-> Agent Mode)

| action_id | mode | target | triggers | reply | path |
| :--- | :--- | :--- | :--- | :--- | :--- |
| mode | system | system | system, system mode, blue mode, main mode, jarvis system, open system, open system mode, switch to system, switch to system mode, switch system mode, go to system, go to system mode, navigate to system, navigate to system mode, back to system, back to system mode, exit agent mode, close agent mode | Switching to System Mode, sir. | `src/main.js#setJarvisMode` |
| mode | agent | agent | agent, agent mode, red mode, swarm mode, agent swarm, departments view, open agent, open agent mode, switch to agent, switch to agent mode, switch agent mode, go to agent, go to agent mode, navigate to agent, navigate to agent mode, enter agent mode | Switching to Agent Mode, sir. | `src/modules/agentSwarm.js` |

---

## 3. System Mode Actions

### 3.1 Bottom Dock & Overlays
| action_id | mode | target | triggers | reply | path |
| :--- | :--- | :--- | :--- | :--- | :--- |
| dock | system | btn-dock-call | phone, dialer, open phone, open dialer, call dock, phone dialer | Opening Phone Dialer, sir. | `src/index.html#btn-dock-call` |
| modal_close | system | dialer-close-btn | close phone, close dialer, hide dialer, exit dialer | Closing Phone Dialer, sir. | `src/index.html#dialer-close-btn` |
| modal_open | system | phone-sync-overlay | phone sync, sync phone, pair phone, open phone sync, qr sync | Opening Phone Sync, sir. | `src/index.html#phone-sync-overlay` |
| modal_close | system | sync-close-btn | close phone sync, hide phone sync, close sync | Closing Phone Sync, sir. | `src/index.html#sync-close-btn` |
| dock | system | btn-dock-mail | mail, email, open mail, open email, check mail | Opening Mail, sir. | `src/index.html#btn-dock-mail` |
| dock | system | btn-dock-whatsapp | whatsapp, open whatsapp, messages | Opening WhatsApp, sir. | `src/index.html#btn-dock-whatsapp` |
| dock | system | btn-dock-music | music, open music, play music, spotify | Opening Music, sir. | `src/index.html#btn-dock-music` |
| dock | system | btn-dock-search | web search, browser, open browser, globe | Opening Web Search, sir. | `src/index.html#btn-dock-search` |

### 3.2 System Modals & Center Dock
| action_id | mode | target | triggers | reply | path |
| :--- | :--- | :--- | :--- | :--- | :--- |
| modal_open | system | clipboard-history-modal | clipboard, clipboard history, open clipboard, show clipboard | Opening Clipboard History, sir. | `src/index.html#clipboard-history-modal` |
| modal_close | system | cb-modal-close | close clipboard, hide clipboard | Closing Clipboard History, sir. | `src/index.html#cb-modal-close` |
| modal_open | system | memory-history-modal | memory, memory history, open memory, show memory | Opening Memory History, sir. | `src/index.html#memory-history-modal` |
| modal_close | system | mem-modal-close | close memory, hide memory | Closing Memory History, sir. | `src/index.html#mem-modal-close` |
| modal_open | system | file-search-modal | file search, search files, open file search, find files | Opening File Search, sir. | `src/index.html#file-search-modal` |
| modal_close | system | fs-modal-close | close file search, hide file search | Closing File Search, sir. | `src/index.html#fs-modal-close` |
| panel | system | center-dock-restore-btn | restore panel, restore dock, center dock | Restoring center dock, sir. | `src/index.html#center-dock-restore-btn` |

### 3.3 System Block Tabs & Controls (`SYSTEM`)
| action_id | mode | target | triggers | reply | path |
| :--- | :--- | :--- | :--- | :--- | :--- |
| panel | system | holistic-sys-tab-btn | sys, sys tab, system tab, system block sys, system console, powershell, cmd, open terminal, open powershell, open sys, switch to sys | Switching to SYS tab, sir. | `src/index.html#holistic-sys-tab-btn` |
| panel | system | webcam-obj-toggle-btn | obj, obj tab, object, objects, object detection, system block obj, open obj, switch to obj, toggle object detection, detect objects | Switching to OBJ tab, sir. | `src/index.html#webcam-obj-toggle-btn` |
| panel | system | holistic-mode-tab-btn | holistic, holistic tab, holistic mode, system block holistic, webcam, camera, gesture mode, open camera, open holistic, switch to holistic | Switching to HOLISTIC tab, sir. | `src/index.html#holistic-mode-tab-btn` |
| panel | system | sys-console-clear-btn | clear console, clear terminal, clear powershell | Console cleared, sir. | `src/index.html#sys-console-clear-btn` |
| zoom | system | 1 | 1x, zoom 1x, 1x zoom, one x | Setting zoom to 1X, sir. | `src/index.html#webcam-zoom-1x` |
| zoom | system | 2 | 2x, zoom 2x, 2x zoom, two x | Setting zoom to 2X, sir. | `src/index.html#webcam-zoom-2x` |
| zoom | system | reset | reset zoom, zoom reset | Resetting zoom to 1X, sir. | `src/index.html#webcam-zoom-reset` |

### 3.4 Token Activity Tabs (`Daily` || `Weekly` || `Cumulative`)
| action_id | mode | target | triggers | reply | path |
| :--- | :--- | :--- | :--- | :--- | :--- |
| token_tab | system | daily | daily, daily tab, daily tokens, token daily, tokens daily, token activity daily, daily token activity, open token activity daily, switch to token activity daily, show token activity daily | Switching Token Activity to Daily, sir. | `src/index.html#token-tab-daily` |
| token_tab | system | weekly | weekly, weekly tab, weekly tokens, token weekly, tokens weekly, token activity weekly, weekly token activity, open token activity weekly, switch to token activity weekly, show token activity weekly | Switching Token Activity to Weekly, sir. | `src/index.html#token-tab-weekly` |
| token_tab | system | cumulative | cumulative, cumulative tab, cumulative tokens, token cumulative, tokens cumulative, token activity cumulative, cumulative token activity, open token activity cumulative, switch to token activity cumulative, show token activity cumulative | Switching Token Activity to Cumulative, sir. | `src/index.html#token-tab-cumulative` |

---

## 4. Agent Mode Actions

### 4.1 Drawer Category Tabs & Operations
| action_id | mode | target | triggers | reply | path |
| :--- | :--- | :--- | :--- | :--- | :--- |
| swarm_category | agent | departments | departments, all departments, open departments, show departments | Opening Departments, sir. | `src/modules/agentSwarm.js` |
| swarm_category | agent | agents | ai agents, agents, all agents, open agents, show agents | Opening AI Agents, sir. | `src/modules/agentSwarm.js` |
| swarm_category | agent | skills | skills, open skills, show skills, agent skills | Opening Skills, sir. | `skills/*.json` |
| swarm_category | agent | integrations | integrations, open integrations, show integrations | Opening Integrations, sir. | `src-tauri/src/swarm.rs#discover_integrations` |
| swarm_category | agent | mcpServers | mcp servers, open mcp servers, show mcp servers | Opening MCP Servers, sir. | `src-tauri/src/swarm.rs#discover_mcp` |
| swarm_category | agent | mcpTools | mcp tools, open mcp tools, show mcp tools | Opening MCP Tools, sir. | `src-tauri/src/swarm.rs#discover_mcp` |
| swarm_category | agent | resources | resources, open resources, show resources | Opening Resources, sir. | `src-tauri/src/swarm.rs#discover_resources` |
| swarm_ops | agent | ops | tasks, ops, tasks and ops, tasks & ops, approvals, activity, open tasks, show tasks | Opening Tasks and Operations, sir. | `src/modules/agentSwarm.js#openOps` |
| swarm_action | agent | close_drawer | close drawer, hide drawer, close panel, close sidebar, close department | Closing Agent Drawer, sir. | `src/modules/agentSwarm.js#closeDrawer` |
| swarm_action | agent | clear_filter | clear filter, reset filter, show all departments, all departments filter | Clearing department filter, sir. | `src/modules/agentSwarm.js#clearFilter` |
| swarm_action | agent | refresh | refresh swarm, reload swarm, refresh agents, sync agents | Refreshing Agent Swarm, sir. | `src/modules/agentSwarm.js#refresh` |
| swarm_action | agent | heartbeat | heartbeat, run heartbeat, trigger heartbeat, agent heartbeat | Triggering Agent Heartbeat, sir. | `src/modules/agentSwarm.js#heartbeat` |

### 4.2 All 11 Departments
| action_id | mode | target | triggers | reply | path |
| :--- | :--- | :--- | :--- | :--- | :--- |
| swarm_dept | agent | engineering | engineering, engineering department, engineering dept, open engineering, open engineering department | Opening Engineering Department, sir. | `src-tauri/src/swarm.rs#engineering` |
| swarm_dept | agent | design | design, design department, design dept, open design, open design department | Opening Design Department, sir. | `src-tauri/src/swarm.rs#design` |
| swarm_dept | agent | devops | devops, devops department, devops dept, open devops, open devops department | Opening DevOps Department, sir. | `src-tauri/src/swarm.rs#devops` |
| swarm_dept | agent | ai_auto | ai, ai department, ai dept, ai & automation, open ai department, open ai | Opening AI Department, sir. | `src-tauri/src/swarm.rs#ai_auto` |
| swarm_dept | agent | security | cybersecurity, security, cybersecurity department, security department, security dept, open cybersecurity, open security | Opening Cybersecurity Department, sir. | `src-tauri/src/swarm.rs#security` |
| swarm_dept | agent | qa | qa, qa department, qa dept, quality assurance, open qa, open qa department | Opening QA Department, sir. | `src-tauri/src/swarm.rs#qa` |
| swarm_dept | agent | research | research, research department, research dept, open research, open research department | Opening Research Department, sir. | `src-tauri/src/swarm.rs#research` |
| swarm_dept | agent | marketing | marketing, marketing department, marketing dept, open marketing, open marketing department | Opening Marketing Department, sir. | `src-tauri/src/swarm.rs#marketing` |
| swarm_dept | agent | sales | bizdev, biz dev, sales, bizdev department, sales department, bizdev dept, open bizdev, open sales | Opening BizDev Department, sir. | `agents/bizdev/` |
| swarm_dept | agent | legal | legal, legal department, legal dept, open legal, open legal department | Opening Legal Department, sir. | `agents/legal/` |
| swarm_dept | agent | finance | finance, finance department, finance dept, open finance, open finance department | Opening Finance Department, sir. | `src-tauri/src/swarm.rs#finance` |

### 4.3 All 33 AI Agents & Subagents (by Name, Code, or Path)
| action_id | mode | target | triggers | reply | path |
| :--- | :--- | :--- | :--- | :--- | :--- |
| swarm_agent | agent | ENG-01 | eng-01, eng 01, desktop uia engineer, desktop uia, uia engineer | Opening Desktop UIA Engineer, sir. | `src-tauri/src/desktop_intel.rs` |
| swarm_agent | agent | ENG-02 | eng-02, eng 02, full-stack builder, full stack builder | Opening Full-Stack Builder, sir. | `src-tauri/src/lib.rs` |
| swarm_agent | agent | ENG-03 | eng-03, eng 03, dev tools engineer, dev tools | Opening Dev Tools Engineer, sir. | `tools/dev_tools.py` |
| swarm_agent | agent | DES-01 | des-01, des 01, ui/ux architect, ui ux architect | Opening UI/UX Architect, sir. | `src/modules/agentSwarm.js` |
| swarm_agent | agent | DES-02 | des-02, des 02, motion and ring fx, motion & ring fx, motion ring fx | Opening Motion & Ring FX, sir. | `src/modules/agentRing.js` |
| swarm_agent | agent | DES-03 | des-03, des 03, audio and hud stylist, audio & hud stylist, audio hud stylist | Opening Audio & HUD Stylist, sir. | `src/modules/soundscape.js` |
| swarm_agent | agent | OPS-01 | ops-01, ops 01, service supervisor | Opening Service Supervisor, sir. | `core/telemetry.py` |
| swarm_agent | agent | OPS-02 | ops-02, ops 02, phone and device radar, phone & device radar, device radar | Opening Phone & Device Radar, sir. | `src-tauri/src/lib.rs` |
| swarm_agent | agent | OPS-03 | ops-03, ops 03, wal sync and infra, wal sync & infra, wal sync | Opening WAL Sync & Infra, sir. | `memory/sync_queue.py` |
| swarm_agent | agent | AIA-01 | aia-01, aia 01, llm router, multi-tier router, llm & multi-tier router, llm and multi-tier router | Opening LLM & Multi-Tier Router, sir. | `core/llm_client.py` |
| swarm_agent | agent | AIA-02 | aia-02, aia 02, workflow and skills bot, workflow & skills bot, skills bot | Opening Workflow & Skills Bot, sir. | `core/skills_registry.py` |
| swarm_agent | agent | AIA-03 | aia-03, aia 03, voice mode router, mode router | Opening Voice Mode Router, sir. | `voice/mode_router.py` |
| swarm_agent | agent | SEC-01 | sec-01, sec 01, permissions guard | Opening Permissions Guard, sir. | `src-tauri/src/permissions.rs` |
| swarm_agent | agent | SEC-02 | sec-02, sec 02, speaker and liveness, speaker & liveness, speaker verification | Opening Speaker & Liveness, sir. | `voice/ecapa_verifier.py` |
| swarm_agent | agent | SEC-03 | sec-03, sec 03, injection and vault audit, injection & vault audit, vault audit | Opening Injection & Vault Audit, sir. | `core/llm_client.py` |
| swarm_agent | agent | QAT-01 | qat-01, qat 01, regression and suite qa, regression & suite qa, suite qa | Opening Regression & Suite QA, sir. | `tests` |
| swarm_agent | agent | QAT-02 | qat-02, qat 02, playwright verifier | Opening Playwright Verifier, sir. | `tools/playwright_browser.py` |
| swarm_agent | agent | QAT-03 | qat-03, qat 03, approval gate qa, approval gate | Opening Approval Gate QA, sir. | `src-tauri/src/swarm.rs` |
| swarm_agent | agent | RES-01 | res-01, res 01, web and market scout, web & market scout, market scout | Opening Web & Market Scout, sir. | `tools/web_search.py` |
| swarm_agent | agent | RES-02 | res-02, res 02, rag and citation analyst, rag & citation analyst, citation analyst | Opening RAG & Citation Analyst, sir. | `memory/rag_engine.py` |
| swarm_agent | agent | RES-03 | res-03, res 03, memory and context lead, memory & context lead, context lead | Opening Memory & Context Lead, sir. | `memory/memory_manager.py` |
| swarm_agent | agent | MKT-01 | mkt-01, mkt 01, seo and growth strategist, seo & growth strategist, growth strategist | Opening SEO & Growth Strategist, sir. | `core/persona.py` |
| swarm_agent | agent | MKT-02 | mkt-02, mkt 02, content and copy lead, content & copy lead, copy lead | Opening Content & Copy Lead, sir. | `src/modules/ai.js` |
| swarm_agent | agent | MKT-03 | mkt-03, mkt 03, social and video producer, social & video producer, video producer | Opening Social & Video Producer, sir. | `scripts/neural_tts_service.py` |
| swarm_agent | agent | BIZ-01 | biz-01, biz 01, job scout, job scout agent | Opening Job Scout, sir. | `agents/bizdev/job_scout.py` |
| swarm_agent | agent | BIZ-02 | biz-02, biz 02, company project manager, project manager | Opening Company Project Manager, sir. | `agents/bizdev/project_manager.py` |
| swarm_agent | agent | BIZ-03 | biz-03, biz 03, freelance scout, freelance scout agent | Opening Freelance Scout, sir. | `agents/bizdev/freelance_scout.py` |
| swarm_agent | agent | LEG-01 | leg-01, leg 01, high court, high court case, high court cases, high court agent, high court subagent | Opening High Court Case, sir. | `agents/legal/high_court_case.py` |
| swarm_agent | agent | LEG-02 | leg-02, leg 02, tirupati, tirupati court, tirupati court case, tirupati court cases, tirupati case, tirupati cases, tirupati agent, tirupati subagent, tirupati court agent, tirupati court workflow | Opening Tirupati Court Case, sir. | `agents/legal/tirupati_court_case.py` |
| swarm_agent | agent | LEG-03 | leg-03, leg 03, company policies, company policy, company policies agent | Opening Company Policies, sir. | `agents/legal/company_policies.py` |
| swarm_agent | agent | FIN-01 | fin-01, fin 01, budget and cost controller, budget & cost controller, cost controller | Opening Budget & Cost Controller, sir. | `src-tauri/src/swarm.rs` |
| swarm_agent | agent | FIN-02 | fin-02, fin 02, billing and invoice ops, billing & invoice ops, invoice ops | Opening Billing & Invoice Ops, sir. | `core/task_planner.py` |
| swarm_agent | agent | FIN-03 | fin-03, fin 03, token spend analyst, spend analyst | Opening Token Spend Analyst, sir. | `core/telemetry.py` |

### 4.4 Legal Subagent Workflow Actions
| action_id | mode | target | triggers | reply | path |
| :--- | :--- | :--- | :--- | :--- | :--- |
| legal_action | agent | run_tirupati_case | run tirupati case, start tirupati workflow, run case | Running Tirupati Court case workflow, sir. | `src/modules/tirupatiWorkflow.js#tirupati-start-btn` |
| legal_action | agent | run_high_court_case | run high court case, start high court workflow | Running High Court case workflow, sir. | `src/modules/tirupatiWorkflow.js#high-court-start-btn` |

---

## 5. End-to-End Subagents, Paths & Inventory Reference

### 5.1 Legal Department Subagents & Workflows (`agents/legal/`)
| Code | Agent / Subagent | Primary Module Path | Supporting Scraper / DB / Spec / UI Paths |
| :--- | :--- | :--- | :--- |
| `LEG-01` | High Court Case | `agents/legal/high_court_case.py` | `agents/legal/high_court_update.py`, `agents/legal/high_court_case_db.py`, `agents/legal/high-court-case.md`, `src/modules/tirupatiWorkflow.js` |
| `LEG-02` | Tirupati Court Case | `agents/legal/tirupati_court_case.py` | `agents/legal/tpty_court_update.py`, `agents/legal/tpty_court_update_db.py`, `agents/legal/tirupati-court-case.md`, `src/modules/tirupatiWorkflow.js` |
| `LEG-03` | Company Policies | `agents/legal/company_policies.py` | `agents/legal/company-policies.md`, `agents/legal/base.py` |

### 5.2 BizDev Department Subagents (`agents/bizdev/`)
| Code | Agent / Subagent | Primary Module Path | Base / Shared Path |
| :--- | :--- | :--- | :--- |
| `BIZ-01` | Job Scout | `agents/bizdev/job_scout.py` | `agents/bizdev/base.py` |
| `BIZ-02` | Company Project Manager | `agents/bizdev/project_manager.py` | `agents/bizdev/base.py` |
| `BIZ-03` | Freelance Scout | `agents/bizdev/freelance_scout.py` | `agents/bizdev/base.py` |

### 5.3 Core Multi-Agent Orchestration Roster (9 Subsystem Agents)
| Tier | Agent | Key Paths |
| :--- | :--- | :--- |
| Agent 1 | Voice & Anti-Collision Arbiter | `voice/mode_router.py`, `voice/audio_enhancer.py`, `voice/ecapa_verifier.py`, `voice/text_postprocess.py`, `scripts/neural_tts_service.py`, `src/modules/voicePipeline.js`, `src-tauri/src/hotkey_ptt.rs` |
| Agent 2 | Memory, RAG & Knowledge Graph | `memory/memory_manager.py`, `memory/rag_engine.py`, `memory/knowledge_graph.py`, `memory/sync_queue.py` |
| Agent 3 | Web Research Agent | `tools/web_search.py`, `src-tauri/src/lib.rs` |
| Agent 4 | Desktop Intel, UIA & Permissions | `src-tauri/src/desktop_intel.rs`, `src-tauri/src/permissions.rs`, `src-tauri/src/paste_tx.rs`, `src-tauri/src/lib.rs` |
| Agent 5 | Phone Sync & Device Radar | `src-tauri/src/lib.rs`, `tools/pair_qr.bat`, `data/telephone_directory.json` |
| Agent 6 | Sentinel Hardware & Telemetry | `core/telemetry.py`, `core/context.py`, `src/main.js`, `src-tauri/src/lib.rs` |
| Agent 7 | Multimodal Vision & MediaPipe | `src-tauri/src/lib.rs`, `src/vendor/mediapipe/models/` |
| Agent 8 | Autonomous Task Planner | `core/task_planner.py`, `src/modules/planner.js`, `src-tauri/src/lib.rs` |
| Agent 9 | Dynamic Skills, Swarm & Browser | `core/skills_registry.py`, `skills/`, `core/swarm_engine.py`, `src-tauri/src/swarm.rs`, `src/modules/agentRing.js`, `src/modules/agentSwarm.js`, `tools/playwright_browser.py`, `tools/dev_tools.py` |

### 5.4 Registered Skills (`skills/`) & MCP Discovery
- **Skills (`skills/*.json`)**: `build_jarvis_exe.json`, `developer_workspace.json`, `dev_terminal.json`, `git_status_check.json`, `run_tests_suite.json`, `system_diagnostics.json`
- **MCP Discovery (`src-tauri/src/swarm.rs#discover_mcp`)**: Enumerates internal capability surfaces (`jarvis-tauri-ipc`, `jarvis-playwright` on `:5006`, `jarvis-web-research` via `tools/web_search.py`, `jarvis-skills-registry` via `core/skills_registry.py`, `jarvis-memory-rag` via `memory/memory_manager.py` + `memory/rag_engine.py`) for the Agent Mode HUD.
