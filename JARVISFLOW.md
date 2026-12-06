# JARVISFLOW — Deterministic Zero-Token UI & Navigation Flow

> Single source of truth for internal JARVIS UI actions across **System Mode** and **Agent Mode**.
> Commands matching these rules execute directly in the local UI router with **0 LLM tokens** and **0 screen-checking**.

---

## 1. Format Specification

Each rule row uses pipe-delimited columns:

`| <action_id> | <mode> | <target> | <triggers (comma-separated)> | <reply> |`

- **action_id**: Internal handler key (`mode`, `dock`, `modal`, `panel`, `swarm_category`, `swarm_ops`, `swarm_dept`, `swarm_agent`, `swarm_action`, `voice`)
- **mode**: `any` | `system` | `agent` (if `system` or `agent`, switches mode first)
- **target**: Exact UI element ID, department ID, agent code, category key, or action key
- **triggers**: Lowercase phrases / aliases that match directly (exact or `open/show/go to/switch to/close <trigger>`)
- **reply**: Short confirmation spoken/displayed locally

---

## 2. Mode Switching (System Mode <-> Agent Mode)

| action_id | mode | target | triggers | reply |
| :--- | :--- | :--- | :--- | :--- |
| mode | system | system | system, system mode, blue mode, main mode, jarvis system, open system, open system mode, switch to system, switch to system mode, switch system mode, go to system, go to system mode, navigate to system, navigate to system mode, back to system, back to system mode, exit agent mode, close agent mode | Switching to System Mode, sir. |
| mode | agent | agent | agent, agent mode, red mode, swarm mode, agent swarm, departments view, open agent, open agent mode, switch to agent, switch to agent mode, switch agent mode, go to agent, go to agent mode, navigate to agent, navigate to agent mode, enter agent mode | Switching to Agent Mode, sir. |

---

## 3. System Mode Actions

### 3.1 Bottom Dock & Overlays
| action_id | mode | target | triggers | reply |
| :--- | :--- | :--- | :--- | :--- |
| dock | system | btn-dock-call | phone, dialer, open phone, open dialer, call dock, phone dialer | Opening Phone Dialer, sir. |
| modal_close | system | dialer-close-btn | close phone, close dialer, hide dialer, exit dialer | Closing Phone Dialer, sir. |
| modal_open | system | phone-sync-overlay | phone sync, sync phone, pair phone, open phone sync, qr sync | Opening Phone Sync, sir. |
| modal_close | system | sync-close-btn | close phone sync, hide phone sync, close sync | Closing Phone Sync, sir. |
| dock | system | btn-dock-mail | mail, email, open mail, open email, check mail | Opening Mail, sir. |
| dock | system | btn-dock-whatsapp | whatsapp, open whatsapp, messages | Opening WhatsApp, sir. |
| dock | system | btn-dock-music | music, open music, play music, spotify | Opening Music, sir. |
| dock | system | btn-dock-search | web search, browser, open browser, globe | Opening Web Search, sir. |

### 3.2 System Modals & Panels
| action_id | mode | target | triggers | reply |
| :--- | :--- | :--- | :--- | :--- |
| modal_open | system | clipboard-history-modal | clipboard, clipboard history, open clipboard, show clipboard | Opening Clipboard History, sir. |
| modal_close | system | cb-modal-close | close clipboard, hide clipboard | Closing Clipboard History, sir. |
| modal_open | system | memory-history-modal | memory, memory history, open memory, show memory | Opening Memory History, sir. |
| modal_close | system | mem-modal-close | close memory, hide memory | Closing Memory History, sir. |
| modal_open | system | file-search-modal | file search, search files, open file search, find files | Opening File Search, sir. |
| modal_close | system | fs-modal-close | close file search, hide file search | Closing File Search, sir. |
| panel | system | holistic-sys-tab-btn | system console, powershell, cmd, open terminal, open powershell, sys tab | Switching to System Console, sir. |
| panel | system | holistic-mode-tab-btn | holistic, webcam, camera, gesture mode, open camera, holistic mode | Switching to Holistic Vision, sir. |
| panel | system | webcam-obj-toggle-btn | object detection, toggle object detection, detect objects | Toggling Object Detection, sir. |
| panel | system | sys-console-clear-btn | clear console, clear terminal, clear powershell | Console cleared, sir. |
| panel | system | center-dock-restore-btn | restore panel, restore dock, center dock | Restoring center dock, sir. |

---

## 4. Agent Mode Actions

### 4.1 Drawer Category Tabs & Operations
| action_id | mode | target | triggers | reply |
| :--- | :--- | :--- | :--- | :--- |
| swarm_category | agent | departments | departments, all departments, open departments, show departments | Opening Departments, sir. |
| swarm_category | agent | agents | ai agents, agents, all agents, open agents, show agents | Opening AI Agents, sir. |
| swarm_category | agent | skills | skills, open skills, show skills, agent skills | Opening Skills, sir. |
| swarm_category | agent | integrations | integrations, open integrations, show integrations | Opening Integrations, sir. |
| swarm_category | agent | mcpServers | mcp servers, open mcp servers, show mcp servers | Opening MCP Servers, sir. |
| swarm_category | agent | mcpTools | mcp tools, open mcp tools, show mcp tools | Opening MCP Tools, sir. |
| swarm_category | agent | resources | resources, open resources, show resources | Opening Resources, sir. |
| swarm_ops | agent | ops | tasks, ops, tasks and ops, tasks & ops, approvals, activity, open tasks, show tasks | Opening Tasks and Operations, sir. |
| swarm_action | agent | close_drawer | close drawer, hide drawer, close panel, close sidebar, close department | Closing Agent Drawer, sir. |
| swarm_action | agent | clear_filter | clear filter, reset filter, show all departments, all departments filter | Clearing department filter, sir. |
| swarm_action | agent | refresh | refresh swarm, reload swarm, refresh agents, sync agents | Refreshing Agent Swarm, sir. |
| swarm_action | agent | heartbeat | heartbeat, run heartbeat, trigger heartbeat, agent heartbeat | Triggering Agent Heartbeat, sir. |

### 4.2 All 11 Departments
| action_id | mode | target | triggers | reply |
| :--- | :--- | :--- | :--- | :--- |
| swarm_dept | agent | engineering | engineering, engineering department, open engineering, open engineering department | Opening Engineering Department, sir. |
| swarm_dept | agent | design | design, design department, open design, open design department | Opening Design Department, sir. |
| swarm_dept | agent | devops | devops, devops department, open devops, open devops department | Opening DevOps Department, sir. |
| swarm_dept | agent | ai_auto | ai, ai department, open ai department, open ai | Opening AI Department, sir. |
| swarm_dept | agent | security | cybersecurity, security, cybersecurity department, security department, open cybersecurity, open security | Opening Cybersecurity Department, sir. |
| swarm_dept | agent | qa | qa, qa department, quality assurance, open qa, open qa department | Opening QA Department, sir. |
| swarm_dept | agent | research | research, research department, open research, open research department | Opening Research Department, sir. |
| swarm_dept | agent | marketing | marketing, marketing department, open marketing, open marketing department | Opening Marketing Department, sir. |
| swarm_dept | agent | sales | bizdev, biz dev, sales, bizdev department, sales department, open bizdev, open sales | Opening BizDev Department, sir. |
| swarm_dept | agent | legal | legal, legal department, open legal, open legal department | Opening Legal Department, sir. |
| swarm_dept | agent | finance | finance, finance department, open finance, open finance department | Opening Finance Department, sir. |

### 4.3 All 33 AI Agents (by Name or Code)
| action_id | mode | target | triggers | reply |
| :--- | :--- | :--- | :--- | :--- |
| swarm_agent | agent | ENG-01 | eng-01, desktop uia engineer, open desktop uia engineer | Opening Desktop UIA Engineer, sir. |
| swarm_agent | agent | ENG-02 | eng-02, full-stack builder, full stack builder, open full stack builder | Opening Full-Stack Builder, sir. |
| swarm_agent | agent | ENG-03 | eng-03, dev tools engineer, open dev tools engineer | Opening Dev Tools Engineer, sir. |
| swarm_agent | agent | DES-01 | des-01, ui/ux architect, ui ux architect, open ui ux architect | Opening UI/UX Architect, sir. |
| swarm_agent | agent | DES-02 | des-02, motion and ring fx, motion & ring fx, open motion ring fx | Opening Motion & Ring FX, sir. |
| swarm_agent | agent | DES-03 | des-03, audio and hud stylist, audio & hud stylist | Opening Audio & HUD Stylist, sir. |
| swarm_agent | agent | OPS-01 | ops-01, service supervisor, open service supervisor | Opening Service Supervisor, sir. |
| swarm_agent | agent | OPS-02 | ops-02, phone and device radar, phone & device radar | Opening Phone & Device Radar, sir. |
| swarm_agent | agent | OPS-03 | ops-03, wal sync and infra, wal sync & infra | Opening WAL Sync & Infra, sir. |
| swarm_agent | agent | AIA-01 | aia-01, llm router, multi-tier router, llm & multi-tier router | Opening LLM & Multi-Tier Router, sir. |
| swarm_agent | agent | AIA-02 | aia-02, workflow and skills bot, workflow & skills bot | Opening Workflow & Skills Bot, sir. |
| swarm_agent | agent | AIA-03 | aia-03, voice mode router, open voice mode router | Opening Voice Mode Router, sir. |
| swarm_agent | agent | SEC-01 | sec-01, permissions guard, open permissions guard | Opening Permissions Guard, sir. |
| swarm_agent | agent | SEC-02 | sec-02, speaker and liveness, speaker & liveness | Opening Speaker & Liveness, sir. |
| swarm_agent | agent | SEC-03 | sec-03, injection and vault audit, injection & vault audit | Opening Injection & Vault Audit, sir. |
| swarm_agent | agent | QAT-01 | qat-01, regression and suite qa, regression & suite qa | Opening Regression & Suite QA, sir. |
| swarm_agent | agent | QAT-02 | qat-02, playwright verifier, open playwright verifier | Opening Playwright Verifier, sir. |
| swarm_agent | agent | QAT-03 | qat-03, approval gate qa, open approval gate qa | Opening Approval Gate QA, sir. |
| swarm_agent | agent | RES-01 | res-01, web and market scout, web & market scout | Opening Web & Market Scout, sir. |
| swarm_agent | agent | RES-02 | res-02, rag and citation analyst, rag & citation analyst | Opening RAG & Citation Analyst, sir. |
| swarm_agent | agent | RES-03 | res-03, memory and context lead, memory & context lead | Opening Memory & Context Lead, sir. |
| swarm_agent | agent | MKT-01 | mkt-01, seo and growth strategist, seo & growth strategist | Opening SEO & Growth Strategist, sir. |
| swarm_agent | agent | MKT-02 | mkt-02, content and copy lead, content & copy lead | Opening Content & Copy Lead, sir. |
| swarm_agent | agent | MKT-03 | mkt-03, social and video producer, social & video producer | Opening Social & Video Producer, sir. |
| swarm_agent | agent | BIZ-01 | biz-01, job scout, open job scout | Opening Job Scout, sir. |
| swarm_agent | agent | BIZ-02 | biz-02, company project manager, project manager, open project manager | Opening Company Project Manager, sir. |
| swarm_agent | agent | BIZ-03 | biz-03, freelance scout, open freelance scout | Opening Freelance Scout, sir. |
| swarm_agent | agent | LEG-01 | leg-01, high court, high court case, open high court, open high court case | Opening High Court Case, sir. |
| swarm_agent | agent | LEG-02 | leg-02, tirupati court, tirupati court case, open tirupati court, open tirupati court case | Opening Tirupati Court Case, sir. |
| swarm_agent | agent | LEG-03 | leg-03, company policies, open company policies | Opening Company Policies, sir. |
| swarm_agent | agent | FIN-01 | fin-01, budget and cost controller, budget & cost controller | Opening Budget & Cost Controller, sir. |
| swarm_agent | agent | FIN-02 | fin-02, billing and invoice ops, billing & invoice ops | Opening Billing & Invoice Ops, sir. |
| swarm_agent | agent | FIN-03 | fin-03, token spend analyst, open token spend analyst | Opening Token Spend Analyst, sir. |
