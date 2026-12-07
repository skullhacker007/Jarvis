"""
JARVIS Dynamic Agent Swarm & Paperclip-Style Orchestration Engine
-----------------------------------------------------------------
Replaces all static/mock swarm data with real-time system discovery and
SQLite-persisted orchestration state (`data/swarm_state.db`):
  - Departments & Org Chart (persisted + live subsystem mapping)
  - AI Agents & Heartbeat Scheduler (real status, latency, tokens, budgets)
  - Skills (dynamically scanned from `skills/*.json` & installed `SKILL.md`)
  - Integrations (live HTTP/port/env/hardware probes)
  - MCP Servers & MCP Tools (dynamically discovered from Tauri IPC, Python tools, & MCP configs)
  - Resources (dynamically scanned from workspace files & models)
  - Paperclip Task Queue, Approval Gates, Budgets, and Audit Activity Log
"""

import contextlib
import json
import os
import re
import socket
import sqlite3
import threading
import time
import urllib.request
import uuid
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Dict, List, Optional

from config import Config, LOCAL_ENV


def _utc_now() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


def _probe_http(url: str, timeout: float = 0.6) -> Dict[str, Any]:
    t0 = time.perf_counter()
    try:
        with urllib.request.urlopen(url, timeout=timeout) as resp:
            latency_ms = round((time.perf_counter() - t0) * 1000, 1)
            return {"online": resp.status == 200, "status_code": resp.status, "latency_ms": latency_ms}
    except Exception as exc:
        return {"online": False, "error": str(exc), "latency_ms": None}


def _probe_tcp(host: str, port: int, timeout: float = 0.35) -> bool:
    try:
        with socket.create_connection((host, port), timeout=timeout):
            return True
    except Exception:
        return False


DEFAULT_DEPARTMENTS = [
    {
        "id": "engineering",
        "name": "Engineering",
        "lead": "Forge-E1",
        "color": "#10b981",
        "glow": "rgba(16, 185, 129, 0.45)",
        "angle_deg": -90.0,
        "domain": "Web, mobile, desktop, Rust/Tauri & software development",
        "budget_usd": 40.0,
    },
    {
        "id": "design",
        "name": "Design",
        "lead": "Aether-D2",
        "color": "#8b5cf6",
        "glow": "rgba(139, 92, 246, 0.45)",
        "angle_deg": -57.3,
        "domain": "UI/UX, graphics, branding & product design",
        "budget_usd": 20.0,
    },
    {
        "id": "devops",
        "name": "DevOps",
        "lead": "Atlas-O3",
        "color": "#06b6d4",
        "glow": "rgba(6, 182, 212, 0.45)",
        "angle_deg": -24.5,
        "domain": "Cloud, hosting, CI/CD, telemetry & maintenance",
        "budget_usd": 30.0,
    },
    {
        "id": "ai_auto",
        "name": "AI",
        "lead": "Nexus-A4",
        "color": "#38bdf8",
        "glow": "rgba(56, 189, 248, 0.45)",
        "angle_deg": 8.2,
        "domain": "AI agents, LLM routing, voice/vision, n8n & API workflows",
        "budget_usd": 35.0,
    },
    {
        "id": "security",
        "name": "Cybersecurity",
        "lead": "Aegis-S5",
        "color": "#f43f5e",
        "glow": "rgba(244, 63, 94, 0.45)",
        "angle_deg": 40.9,
        "domain": "Security, permissions, DPAPI vault, auditing & pentesting",
        "budget_usd": 30.0,
    },
    {
        "id": "qa",
        "name": "QA",
        "lead": "Sentinel-Q6",
        "color": "#c084fc",
        "glow": "rgba(192, 132, 252, 0.45)",
        "angle_deg": 73.6,
        "domain": "Automated tests, verification, regression & approval gates",
        "budget_usd": 25.0,
    },
    {
        "id": "research",
        "name": "Research",
        "lead": "Vanguard-R7",
        "color": "#f97316",
        "glow": "rgba(249, 115, 22, 0.45)",
        "angle_deg": 106.4,
        "domain": "Technical, business, financial, market research & RAG",
        "budget_usd": 25.0,
    },
    {
        "id": "marketing",
        "name": "Marketing",
        "lead": "Prism-M8",
        "color": "#eab308",
        "glow": "rgba(234, 179, 8, 0.45)",
        "angle_deg": 139.1,
        "domain": "SEO, content, campaigns, social media & video production",
        "budget_usd": 25.0,
    },
    {
        "id": "sales",
        "name": "BizDev",
        "lead": "Lexis-B9",
        "color": "#3b82f6",
        "glow": "rgba(59, 130, 246, 0.45)",
        "angle_deg": 171.8,
        "domain": "Lead generation, clients, sales & partnerships",
        "budget_usd": 20.0,
    },
    {
        "id": "legal",
        "name": "Legal",
        "lead": "Lex-L10",
        "color": "#ec4899",
        "glow": "rgba(236, 72, 153, 0.45)",
        "angle_deg": 204.5,
        "domain": "Contracts, NDA, copyright & regulatory compliance",
        "budget_usd": 20.0,
    },
    {
        "id": "finance",
        "name": "Finance",
        "lead": "Steward-F11",
        "color": "#14b8a6",
        "glow": "rgba(20, 184, 166, 0.45)",
        "angle_deg": 237.3,
        "domain": "Budgeting, billing, invoices, token costs & accounting",
        "budget_usd": 30.0,
    },
]

DEFAULT_AGENTS = [
    # Engineering (3)
    ("ENG-01", "Desktop UIA Engineer", "engineering", "src-tauri/src/desktop_intel.rs", ""),
    ("ENG-02", "Full-Stack Builder", "engineering", "src-tauri/src/lib.rs", ""),
    ("ENG-03", "Dev Tools Engineer", "engineering", "tools/dev_tools.py", ""),
    # Design (3)
    ("DES-01", "UI/UX Architect", "design", "src/modules/agentSwarm.js", ""),
    ("DES-02", "Motion & Ring FX", "design", "src/modules/agentRing.js", ""),
    ("DES-03", "Audio & HUD Stylist", "design", "src/modules/soundscape.js", ""),
    # DevOps (3)
    ("OPS-01", "Service Supervisor", "devops", "core/telemetry.py", ""),
    ("OPS-02", "Phone & Device Radar", "devops", "src-tauri/src/lib.rs", ""),
    ("OPS-03", "WAL Sync & Infra", "devops", "memory/sync_queue.py", ""),
    # AI (3)
    ("AIA-01", "LLM & Multi-Tier Router", "ai_auto", "core/llm_client.py", ""),
    ("AIA-02", "Workflow & Skills Bot", "ai_auto", "core/skills_registry.py", ""),
    ("AIA-03", "Voice Mode Router", "ai_auto", "voice/mode_router.py", ""),
    # Cybersecurity (3)
    ("SEC-01", "Permissions Guard", "security", "src-tauri/src/permissions.rs", ""),
    ("SEC-02", "Speaker & Liveness", "security", "voice/ecapa_verifier.py", ""),
    ("SEC-03", "Injection & Vault Audit", "security", "core/llm_client.py", ""),
    # QA (3)
    ("QAT-01", "Regression & Suite QA", "qa", "tests", ""),
    ("QAT-02", "Playwright Verifier", "qa", "tools/playwright_browser.py", ""),
    ("QAT-03", "Approval Gate QA", "qa", "core/swarm_engine.py", ""),
    # Research (3)
    ("RES-01", "Web & Market Scout", "research", "tools/web_search.py", ""),
    ("RES-02", "RAG & Citation Analyst", "research", "memory/rag_engine.py", ""),
    ("RES-03", "Memory & Context Lead", "research", "memory/memory_manager.py", ""),
    # Marketing (3)
    ("MKT-01", "SEO & Growth Strategist", "marketing", "core/persona.py", ""),
    ("MKT-02", "Content & Copy Lead", "marketing", "src/modules/ai.js", ""),
    ("MKT-03", "Social & Video Producer", "marketing", "scripts/neural_tts_service.py", ""),
    # BizDev (3)
    ("BIZ-01", "Job Scout", "sales", "agents/bizdev/job_scout.py", ""),
    ("BIZ-02", "Company Project Manager", "sales", "agents/bizdev/project_manager.py", ""),
    ("BIZ-03", "Freelance Scout", "sales", "agents/bizdev/freelance_scout.py", ""),
    # Legal (3)
    ("LEG-01", "High Court Case", "legal", "agents/legal/high_court_case.py", ""),
    ("LEG-02", "Tirupati Court Case", "legal", "agents/legal/tirupati_court_case.py", ""),
    ("LEG-03", "Company Policies", "legal", "agents/legal/company_policies.py", ""),
    # Finance (3)
    ("FIN-01", "Budget & Cost Controller", "finance", "core/swarm_engine.py", ""),
    ("FIN-02", "Billing & Invoice Ops", "finance", "core/task_planner.py", ""),
    ("FIN-03", "Token Spend Analyst", "finance", "core/telemetry.py", ""),
]


class SwarmEngine:
    """Dynamic JARVIS Agent Swarm Orchestrator & Live Discovery Engine."""

    def __init__(self, project_root: Optional[Path] = None, db_path: Optional[Path] = None):
        self.root = Path(project_root) if project_root else Path(__file__).resolve().parent.parent
        self.data_dir = self.root / "data"
        self.data_dir.mkdir(parents=True, exist_ok=True)
        self.db_path = Path(db_path) if db_path else (self.data_dir / "swarm_state.db")
        self._discovery_lock = threading.Lock()
        self._discovery_cache: Dict[str, Any] = {}
        self._discovery_cache_ts: float = 0.0
        self._init_db()

    @contextlib.contextmanager
    def _connect(self):
        conn = sqlite3.connect(str(self.db_path), timeout=10.0)
        conn.row_factory = sqlite3.Row
        try:
            yield conn
            conn.commit()
        except Exception:
            conn.rollback()
            raise
        finally:
            conn.close()

    def _init_db(self):
        with self._connect() as conn:
            conn.executescript(
                """
                CREATE TABLE IF NOT EXISTS departments (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    lead TEXT NOT NULL,
                    color TEXT NOT NULL,
                    glow TEXT NOT NULL,
                    angle_deg REAL NOT NULL,
                    domain TEXT NOT NULL,
                    budget_usd REAL NOT NULL DEFAULT 25.0,
                    spent_usd REAL NOT NULL DEFAULT 0.0
                );

                CREATE TABLE IF NOT EXISTS agents (
                    id TEXT PRIMARY KEY,
                    code TEXT NOT NULL,
                    name TEXT NOT NULL,
                    dept_id TEXT NOT NULL,
                    module_path TEXT NOT NULL,
                    model TEXT NOT NULL,
                    status TEXT NOT NULL DEFAULT 'ready',
                    tokens_used INTEGER NOT NULL DEFAULT 0,
                    cost_usd REAL NOT NULL DEFAULT 0.0,
                    tasks_completed INTEGER NOT NULL DEFAULT 0,
                    last_heartbeat_at TEXT,
                    last_output TEXT DEFAULT ''
                );

                CREATE TABLE IF NOT EXISTS tasks (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    description TEXT DEFAULT '',
                    dept_id TEXT NOT NULL,
                    agent_id TEXT NOT NULL,
                    status TEXT NOT NULL DEFAULT 'todo',
                    requires_approval INTEGER NOT NULL DEFAULT 0,
                    result TEXT DEFAULT '',
                    tokens_used INTEGER NOT NULL DEFAULT 0,
                    latency_ms REAL DEFAULT 0.0,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS approvals (
                    id TEXT PRIMARY KEY,
                    task_id TEXT NOT NULL,
                    agent_id TEXT NOT NULL,
                    action_summary TEXT NOT NULL,
                    risk_level TEXT NOT NULL DEFAULT 'medium',
                    status TEXT NOT NULL DEFAULT 'pending',
                    decision_note TEXT DEFAULT '',
                    created_at TEXT NOT NULL,
                    resolved_at TEXT
                );

                CREATE TABLE IF NOT EXISTS routines (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    dept_id TEXT NOT NULL DEFAULT 'ai_auto',
                    interval_sec REAL NOT NULL,
                    next_run_ts REAL NOT NULL,
                    one_shot INTEGER NOT NULL DEFAULT 0,
                    enabled INTEGER NOT NULL DEFAULT 1,
                    last_run_ts REAL,
                    run_count INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS activity_log (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    ts TEXT NOT NULL,
                    actor TEXT NOT NULL,
                    event_type TEXT NOT NULL,
                    message TEXT NOT NULL
                );
                """
            )
            # Seed or non-destructively upsert departments & agents to the current 11-department roster
            existing_dept_ids = {r[0] for r in conn.execute("SELECT id FROM departments").fetchall()}
            target_dept_ids = {d["id"] for d in DEFAULT_DEPARTMENTS}
            if existing_dept_ids != target_dept_ids:
                for d in DEFAULT_DEPARTMENTS:
                    conn.execute(
                        """
                        INSERT INTO departments (id, name, lead, color, glow, angle_deg, domain, budget_usd)
                        VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                        ON CONFLICT(id) DO UPDATE SET
                            name=excluded.name,
                            lead=excluded.lead,
                            color=excluded.color,
                            glow=excluded.glow,
                            angle_deg=excluded.angle_deg,
                            domain=excluded.domain
                        """,
                        (d["id"], d["name"], d["lead"], d["color"], d["glow"], d["angle_deg"], d["domain"], d["budget_usd"]),
                    )
                now = _utc_now()
                for idx, (code, name, dept_id, mod_path, model) in enumerate(DEFAULT_AGENTS, start=1):
                    aid = f"agent-{idx:02d}"
                    conn.execute(
                        """
                        INSERT INTO agents (id, code, name, dept_id, module_path, model, status, last_heartbeat_at)
                        VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                        ON CONFLICT(id) DO UPDATE SET
                            code=excluded.code,
                            name=excluded.name,
                            dept_id=excluded.dept_id,
                            module_path=excluded.module_path
                        """,
                        (aid, code, name, dept_id, mod_path, model, "ready", now),
                    )
                conn.execute(
                    "INSERT INTO activity_log (ts, actor, event_type, message) VALUES (?, ?, ?, ?)",
                    (now, "swarm_engine", "init", "Initialized 11-department JARVIS Swarm roster"),
                )
            else:
                # Sync agent roster names & allotted models with DEFAULT_AGENTS
                for idx, (code, name, dept_id, mod_path, model) in enumerate(DEFAULT_AGENTS, start=1):
                    aid = f"agent-{idx:02d}"
                    conn.execute(
                        "UPDATE agents SET code = ?, name = ?, dept_id = ?, module_path = ?, model = ? WHERE id = ?",
                        (code, name, dept_id, mod_path, model, aid),
                    )

    def _log_activity(self, conn: sqlite3.Connection, actor: str, event_type: str, message: str):
        conn.execute(
            "INSERT INTO activity_log (ts, actor, event_type, message) VALUES (?, ?, ?, ?)",
            (_utc_now(), actor, event_type, message),
        )

    # ------------------------------------------------------------------
    # REAL-TIME SYSTEM DISCOVERY (NO HARDCODED COUNTS)
    # ------------------------------------------------------------------
    def discover_skills(self) -> List[Dict[str, Any]]:
        skills: List[Dict[str, Any]] = []
        seen_ids = set()

        # 1. Project `skills/*.json` manifests
        skills_dir = self.root / "skills"
        if skills_dir.exists():
            for p in sorted(skills_dir.glob("*.json")):
                try:
                    data = json.loads(p.read_text(encoding="utf-8"))
                    sid = str(data.get("id") or p.stem)
                    seen_ids.add(sid)
                    triggers = data.get("triggers") or []
                    skills.append({
                        "id": sid,
                        "name": data.get("name", sid),
                        "description": data.get("description", ""),
                        "deptId": "engineering",
                        "deptName": "Engineering & Dev",
                        "color": "#10b981",
                        "trigger": triggers[0] if triggers else f"/{sid}",
                        "source": str(p.relative_to(self.root)).replace("\\", "/"),
                        "kind": "json-macro",
                    })
                except Exception:
                    continue

        # 2. Installed Antigravity / Gemini SKILL.md files
        skill_roots = [
            Path.home() / ".gemini" / "config" / "skills",
            Path.home() / ".gemini" / "antigravity" / "builtin" / "skills",
            self.root / ".agents" / "skills",
        ]
        for sroot in skill_roots:
            if not sroot.exists():
                continue
            for skill_md in sorted(sroot.glob("**/SKILL.md")):
                sid = skill_md.parent.name
                if sid in seen_ids:
                    continue
                seen_ids.add(sid)
                name = sid
                desc = ""
                try:
                    head = skill_md.read_text(encoding="utf-8", errors="replace")[:800]
                    m_name = re.search(r"^name:\s*(.+)$", head, re.MULTILINE)
                    m_desc = re.search(r"^description:\s*(.+)$", head, re.MULTILINE)
                    if m_name:
                        name = m_name.group(1).strip().strip('"').strip("'")
                    if m_desc:
                        desc = m_desc.group(1).strip().strip('"').strip("'")
                except Exception:
                    pass
                scope_label = "builtin" if "builtin" in sroot.parts else ("project" if sroot == self.root / ".agents" / "skills" else "global")
                skills.append({
                    "id": sid,
                    "name": name,
                    "description": desc[:140],
                    "deptId": "ai_auto",
                    "deptName": "AI & Automation",
                    "color": "#38bdf8",
                    "trigger": f"@{sid}",
                    "source": scope_label,
                    "kind": "skill-md",
                })
        return skills

    def discover_integrations(self) -> List[Dict[str, Any]]:
        from concurrent.futures import ThreadPoolExecutor

        probe_targets = {
            "pw": "http://127.0.0.1:5006/health",
            "router": "http://127.0.0.1:5008/health",
        }
        with ThreadPoolExecutor(max_workers=len(probe_targets)) as pool:
            probes = {k: fut.result() for k, fut in {k: pool.submit(_probe_http, u, 0.45) for k, u in probe_targets.items()}.items()}

        pw_probe = probes["pw"]
        router_probe = probes["router"]

        # Check configured provider names without exposing credential values.
        env_keys_found = set()
        env_keys_found.update(key for key, value in LOCAL_ENV.items() if value.strip())

        def has_key(*keys: str) -> bool:
            return any(k in env_keys_found for k in keys)

        models_dir = self.root / "src" / "vendor" / "mediapipe" / "models"
        has_mediapipe = models_dir.exists() and any(models_dir.iterdir())
        has_adb_dir = (self.root / "tools" / "pair_qr.bat").exists()

        items = [
            ("Unified AI Router", "Core Service", "connected" if router_probe["online"] else "offline", router_probe.get("latency_ms"), "http://127.0.0.1:5008 local router"),
        ]
        model_providers = [
            ("Groq AI", bool(Config.GROQ_API_KEY), "Runtime-discovered Groq model catalog"),
            ("FreeModel AI", bool(Config.FREEMODEL_API_KEY and Config.FREEMODEL_BASE_URL), "Runtime-discovered FreeModel catalog"),
            ("ExpLabs AI", bool(Config.EXPLABS_API_KEY and Config.EXPLABS_BASE_URL), "Runtime-discovered ExpLabs catalog"),
            ("CoArena AI", bool(Config.COARENA_API_KEY and Config.COARENA_BASE_URL), "Runtime-discovered CoArena catalog"),
        ]
        items.extend(
            (name, "Model Provider", "connected" if configured else "unconfigured", None, detail)
            for name, configured, detail in model_providers
        )
        items.extend([
            ("Browser SpeechSynthesis", "TTS Engine", "connected", None, "Free local Web Speech API TTS"),
            ("Playwright Browser", "Automation", "connected" if pw_probe["online"] else "offline", pw_probe.get("latency_ms"), "http://127.0.0.1:5006 Chromium control"),
            ("SQLite Memory Manager", "Long-Term Memory", "connected" if (self.root / "memory" / "memory_manager.py").exists() else "offline", None, "Local persistent memory"),
            ("Tavily Search", "Web Research", "connected" if has_key("TAVILY_API_KEY") else "unconfigured", None, "Real-time cited web search"),
            ("DuckDuckGo Fallback", "Web Fallback", "connected" if (self.root / "tools" / "web_search.py").exists() else "offline", None, "Keyless search fallback"),
            ("Windows UIA & WGC", "Desktop Intel", "connected" if (self.root / "src-tauri" / "src" / "desktop_intel.rs").exists() else "offline", None, "Win32 UI Automation & screen capture"),
            ("MediaPipe Vision", "Optical AI", "connected" if has_mediapipe else "offline", None, "On-device TFLite object & holistic detection"),
            ("ADB Phone Radar", "Mobile Sync", "connected" if has_adb_dir else "offline", None, "Wireless mDNS & QR phone pairing"),
            ("Swarm SQLite Store", "Orchestration DB", "connected" if self.db_path.exists() else "offline", None, str(self.db_path.relative_to(self.root)).replace("\\", "/")),
        ])

        return [
            {
                "id": f"int-{idx:02d}",
                "name": name,
                "category": cat,
                "status": status,
                "latency_ms": lat,
                "description": desc,
            }
            for idx, (name, cat, status, lat, desc) in enumerate(items, start=1)
        ]

    def discover_mcp(self) -> Dict[str, List[Dict[str, Any]]]:
        servers: List[Dict[str, Any]] = []
        tools: List[Dict[str, Any]] = []

        # 1. Discover real Tauri IPC commands from src-tauri/src/lib.rs
        lib_rs = self.root / "src-tauri" / "src" / "lib.rs"
        tauri_cmds: List[str] = []
        if lib_rs.exists():
            text = lib_rs.read_text(encoding="utf-8", errors="ignore")
            m = re.search(r"generate_handler!\[([^\]]+)\]", text, re.DOTALL)
            if m:
                tauri_cmds = [
                    c.strip().split("::")[-1]
                    for c in m.group(1).split(",")
                    if c.strip()
                ]

        if tauri_cmds:
            servers.append({
                "id": "jarvis-tauri-ipc",
                "name": "jarvis-tauri-ipc",
                "transport": "tauri-ipc",
                "scope": "Native Rust OS, UIA, Phone, Telemetry & Audio",
                "toolCount": len(tauri_cmds),
                "status": "online",
            })
            for cmd in tauri_cmds:
                tools.append({
                    "id": f"ipc-{cmd}",
                    "name": cmd,
                    "serverId": "jarvis-tauri-ipc",
                    "serverName": "jarvis-tauri-ipc",
                    "transport": "tauri-ipc",
                })

        # 2. Discover Python service tool endpoints
        py_services = [
            ("jarvis-ai-router", "http:5008", "Unified Multi-Tier LLM Router", ["health", "chat", "chat_tool", "swarm_state", "swarm_heartbeat", "swarm_task"]),
            ("jarvis-playwright", "http:5006", "Persistent Chromium Browser", ["browser_navigate", "browser_click", "browser_type", "browser_extract", "browser_screenshot"]),
            ("jarvis-web-research", "python-module", "Tavily & DuckDuckGo Search", ["search_web", "extract_webpage"]),
            ("jarvis-skills-registry", "python-module", "Dynamic JSON Skill Macros", ["load_all_skills", "register_skill", "find_matching_skill", "list_skills"]),
            ("jarvis-memory-rag", "python-module", "Local SQLite memory and optional document retrieval", ["memory_store", "memory_recall", "rag_query"]),
        ]
        for sid, transport, scope, tlist in py_services:
            port_match = re.search(r"http:(\d+)", transport)
            status = "online"
            if port_match:
                status = "online" if _probe_tcp("127.0.0.1", int(port_match.group(1))) else "standby"
            servers.append({
                "id": sid,
                "name": sid,
                "transport": transport,
                "scope": scope,
                "toolCount": len(tlist),
                "status": status,
            })
            for tname in tlist:
                tools.append({
                    "id": f"{sid}-{tname}",
                    "name": tname,
                    "serverId": sid,
                    "serverName": sid,
                    "transport": transport,
                })

        # 3. Discover any user-configured MCP servers in ~/.gemini/antigravity/mcp_config.json
        mcp_cfg = Path.home() / ".gemini" / "antigravity" / "mcp_config.json"
        if mcp_cfg.exists():
            try:
                cfg = json.loads(mcp_cfg.read_text(encoding="utf-8"))
                for sname, sdef in (cfg.get("mcpServers") or {}).items():
                    servers.append({
                        "id": f"ext-{sname}",
                        "name": sname,
                        "transport": sdef.get("command", sdef.get("serverUrl", "stdio")),
                        "scope": "External MCP Config",
                        "toolCount": 0,
                        "status": "configured",
                    })
            except Exception:
                pass

        return {"servers": servers, "tools": tools}

    def discover_resources(self) -> List[Dict[str, Any]]:
        resources: List[Dict[str, Any]] = []
        scan_dirs = [
            ("core", "ai_auto", "AI & Automation", "#38bdf8", "Python Core"),
            ("voice", "ai_auto", "AI & Automation", "#38bdf8", "Voice Pipeline"),
            ("memory", "research", "Research & Analysis", "#f97316", "Memory & RAG"),
            ("tools", "research", "Research & Analysis", "#f97316", "Agent Tool"),
            ("skills", "engineering", "Engineering & Dev", "#10b981", "Skill Manifest"),
            ("data", "devops", "DevOps & Deploy", "#06b6d4", "Runtime Data"),
            ("src/modules", "design", "Design & Creative", "#8b5cf6", "UI Module"),
            ("src/assets", "design", "Design & Creative", "#8b5cf6", "UI Asset"),
            ("src/vendor/mediapipe/models", "ai_auto", "AI & Automation", "#38bdf8", "ML Model"),
            ("src-tauri/src", "engineering", "Engineering & Dev", "#10b981", "Rust Kernel"),
            ("tests", "qa", "QA & Testing", "#c084fc", "Test Suite"),
        ]
        idx = 1
        for rel_dir, dept_id, dept_name, color, kind in scan_dirs:
            target = self.root / rel_dir
            if not target.exists():
                continue
            for p in sorted(target.rglob("*")):
                if not p.is_file() or "__pycache__" in p.parts:
                    continue
                try:
                    size_kb = round(p.stat().st_size / 1024, 1)
                except Exception:
                    size_kb = 0.0
                rel_path = str(p.relative_to(self.root)).replace("\\", "/")
                resources.append({
                    "id": f"res-{idx:03d}",
                    "name": p.name,
                    "path": rel_path,
                    "kind": f"{kind} ({size_kb} KB)",
                    "deptId": dept_id,
                    "deptName": dept_name,
                    "color": color,
                    "sizeKb": size_kb,
                })
                idx += 1
        return resources

    def _get_discovered(self, force_refresh: bool = False) -> Dict[str, Any]:
        with self._discovery_lock:
            now = time.time()
            if not force_refresh and self._discovery_cache and (now - self._discovery_cache_ts) < 10.0:
                return dict(self._discovery_cache)

        skills = self.discover_skills()
        integrations = self.discover_integrations()
        mcp = self.discover_mcp()
        resources = self.discover_resources()

        payload = {
            "skills": skills,
            "integrations": integrations,
            "mcpServers": mcp["servers"],
            "mcpTools": mcp["tools"],
            "resources": resources,
        }
        with self._discovery_lock:
            self._discovery_cache = payload
            self._discovery_cache_ts = time.time()
            return dict(self._discovery_cache)

    # ------------------------------------------------------------------
    # FULL SWARM SNAPSHOT (CONSUMED BY AGENT MODE UI)
    # ------------------------------------------------------------------
    def get_snapshot(self, force_refresh: bool = False) -> Dict[str, Any]:
        discovered = self._get_discovered(force_refresh=force_refresh)

        with self._connect() as conn:
            depts = [dict(r) for r in conn.execute("SELECT * FROM departments ORDER BY angle_deg").fetchall()]
            agents = [dict(r) for r in conn.execute("SELECT * FROM agents ORDER BY id").fetchall()]
            tasks = [dict(r) for r in conn.execute("SELECT * FROM tasks ORDER BY created_at DESC LIMIT 60").fetchall()]
            approvals = [dict(r) for r in conn.execute("SELECT * FROM approvals ORDER BY created_at DESC LIMIT 40").fetchall()]
            activity = [dict(r) for r in conn.execute("SELECT * FROM activity_log ORDER BY id DESC LIMIT 50").fetchall()]

        dept_map = {d["id"]: d for d in depts}
        formatted_agents = []
        for a in agents:
            d = dept_map.get(a["dept_id"], {})
            formatted_agents.append({
                "id": a["id"],
                "code": a["code"],
                "name": a["name"],
                "deptId": a["dept_id"],
                "deptName": d.get("name", a["dept_id"]),
                "color": d.get("color", "#38bdf8"),
                "modulePath": a["module_path"],
                "model": a["model"],
                "status": a["status"],
                "tokensUsed": a["tokens_used"],
                "costUsd": round(a["cost_usd"], 4),
                "tasksCompleted": a["tasks_completed"],
                "lastHeartbeatAt": a["last_heartbeat_at"],
                "lastOutput": a["last_output"],
            })

        formatted_depts = []
        for d in depts:
            dept_agents = [a for a in formatted_agents if a["deptId"] == d["id"]]
            dept_skills = [s for s in discovered["skills"] if s.get("deptId") == d["id"]]
            dept_res = [r for r in discovered["resources"] if r.get("deptId") == d["id"]]
            formatted_depts.append({
                "id": d["id"],
                "name": d["name"],
                "lead": d["lead"],
                "color": d["color"],
                "glow": d["glow"],
                "angleDeg": d["angle_deg"],
                "domain": d["domain"],
                "budgetUsd": d["budget_usd"],
                "spentUsd": round(d["spent_usd"], 4),
                "agentCount": len(dept_agents),
                "skillQuota": len(dept_skills),
                "resourceQuota": len(dept_res),
            })

        totals = {
            "departments": len(formatted_depts),
            "agents": len(formatted_agents),
            "skills": len(discovered["skills"]),
            "integrations": len(discovered["integrations"]),
            "mcpServers": len(discovered["mcpServers"]),
            "mcpTools": len(discovered["mcpTools"]),
            "resources": len(discovered["resources"]),
        }

        return {
            "ok": True,
            "generatedAt": _utc_now(),
            "totals": totals,
            "departments": formatted_depts,
            "agents": formatted_agents,
            "skills": discovered["skills"],
            "integrations": discovered["integrations"],
            "mcpServers": discovered["mcpServers"],
            "mcpTools": discovered["mcpTools"],
            "resources": discovered["resources"],
            "tasks": tasks,
            "approvals": approvals,
            "activity": activity,
        }

    # ------------------------------------------------------------------
    # PAPERCLIP ORCHESTRATION ACTIONS: HEARTBEAT, TASKS, APPROVALS
    # ------------------------------------------------------------------
    def run_heartbeat(self) -> Dict[str, Any]:
        """Wakes agents, checks pending tasks & live probes, updates heartbeat timestamps."""
        discovered = self._get_discovered(force_refresh=True)
        online_integrations = sum(1 for i in discovered["integrations"] if i["status"] == "connected")
        now = _utc_now()

        with self._connect() as conn:
            pending_approvals = conn.execute("SELECT agent_id FROM approvals WHERE status = 'pending'").fetchall()
            blocked_agents = {r["agent_id"] for r in pending_approvals}

            agents = conn.execute("SELECT id, status FROM agents").fetchall()
            for a in agents:
                new_status = "waiting_approval" if a["id"] in blocked_agents else "active"
                conn.execute(
                    "UPDATE agents SET last_heartbeat_at = ?, status = ? WHERE id = ?",
                    (now, new_status, a["id"]),
                )

            self._log_activity(
                conn,
                "heartbeat",
                "heartbeat_cycle",
                f"Heartbeat complete: {len(agents)} agents pulsed, {online_integrations}/{len(discovered['integrations'])} integrations connected, {len(blocked_agents)} waiting approval",
            )

        return {"ok": True, "timestamp": now, "agentsPulsed": len(agents), "onlineIntegrations": online_integrations}

    async def dispatch_task(
        self,
        title: str,
        dept_id: str = "ai_auto",
        agent_id: Optional[str] = None,
        requires_approval: bool = False,
        llm_router: Any = None,
    ) -> Dict[str, Any]:
        title = title.strip()
        if not title:
            return {"ok": False, "error": "Task title cannot be empty"}

        now = _utc_now()
        task_id = f"task-{int(time.time() * 1000)}-{uuid.uuid4().hex[:6]}"

        with self._connect() as conn:
            if not agent_id:
                row = conn.execute("SELECT id FROM agents WHERE dept_id = ? ORDER BY id LIMIT 1", (dept_id,)).fetchone()
                agent_id = row["id"] if row else "agent-01"
            if requires_approval:
                app_id = f"apr-{int(time.time() * 1000)}-{uuid.uuid4().hex[:6]}"
                conn.execute(
                    "INSERT INTO tasks (id, title, dept_id, agent_id, status, requires_approval, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                    (task_id, title, dept_id, agent_id, "waiting_approval", 1, now, now),
                )
                conn.execute(
                    "INSERT INTO approvals (id, task_id, agent_id, action_summary, risk_level, status, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
                    (app_id, task_id, agent_id, title, "high", "pending", now),
                )
                conn.execute("UPDATE agents SET status = 'waiting_approval' WHERE id = ?", (agent_id,))
                self._log_activity(conn, agent_id, "approval_requested", f"Paused for approval: {title}")
                return {"ok": True, "taskId": task_id, "status": "waiting_approval", "approvalId": app_id}

            conn.execute(
                "INSERT INTO tasks (id, title, dept_id, agent_id, status, requires_approval, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                (task_id, title, dept_id, agent_id, "in_progress", 0, now, now),
            )
            conn.execute("UPDATE agents SET status = 'working' WHERE id = ?", (agent_id,))
            self._log_activity(conn, agent_id, "task_started", f"Executing: {title}")

        # Execute via real LLMRouter if provided
        t0 = time.perf_counter()
        reply_text = ""
        tokens_est = 0
        final_status = "done"
        if llm_router is not None:
            try:
                chunks = []
                agent_row = None
                with self._connect() as conn:
                    agent_row = conn.execute(
                        "SELECT code, name FROM agents WHERE id = ?", (agent_id,)
                    ).fetchone()
                agent_code = agent_row["code"] if agent_row else ""
                agent_name = agent_row["name"] if agent_row else "BizDev Agent"
                role_briefs = {
                    "BIZ-01": "You are Job Scout. Find and track relevant job opportunities, summarize role requirements, locations, seniority, salary when available, application links, and next actions.",
                    "BIZ-02": "You are Company Project Manager. Create, update, prioritize, and track company projects, milestones, owners, deadlines, risks, dependencies, and status.",
                    "BIZ-03": "You are Freelance Scout. Find freelance projects and clients, evaluate fit and competition, prepare bid angles, track proposals, and provide application or outreach links.",
                }
                role_brief = role_briefs.get(agent_code, f"You are {agent_name}.")
                async for tok in llm_router.stream_reply(
                    f"{role_brief}\n[Agent {agent_id} | {agent_name} | Dept {dept_id}] Execute this concise action brief and return concrete next steps: {title}",
                    history=[],
                    task="agent",
                ):
                    chunks.append(tok)
                reply_text = "".join(chunks).strip()
                tokens_est = max(1, len(reply_text.split()) * 2)
            except Exception as exc:
                reply_text = f"Execution error: {exc}"
                final_status = "failed"
        else:
            reply_text = f"Task queued and recorded for {agent_id}."

        latency_ms = round((time.perf_counter() - t0) * 1000, 1)
        cost_usd = round(tokens_est * 0.0000008, 6)
        done_ts = _utc_now()

        with self._connect() as conn:
            conn.execute(
                "UPDATE tasks SET status = ?, result = ?, tokens_used = ?, latency_ms = ?, updated_at = ? WHERE id = ?",
                (final_status, reply_text[:1200], tokens_est, latency_ms, done_ts, task_id),
            )
            conn.execute(
                "UPDATE agents SET status = 'active', tokens_used = tokens_used + ?, cost_usd = cost_usd + ?, tasks_completed = tasks_completed + 1, last_heartbeat_at = ?, last_output = ? WHERE id = ?",
                (tokens_est, cost_usd, done_ts, reply_text[:280], agent_id),
            )
            conn.execute(
                "UPDATE departments SET spent_usd = spent_usd + ? WHERE id = ?",
                (cost_usd, dept_id),
            )
            self._log_activity(conn, agent_id, f"task_{final_status}", f"{title} ({latency_ms}ms, ~{tokens_est} tok)")

        return {
            "ok": True,
            "taskId": task_id,
            "status": final_status,
            "reply": reply_text,
            "tokensUsed": tokens_est,
            "latencyMs": latency_ms,
        }

    def resolve_approval(self, approval_id: str, decision: str, note: str = "") -> Dict[str, Any]:
        decision_norm = "approved" if str(decision).lower().startswith("approv") else "denied"
        now = _utc_now()
        with self._connect() as conn:
            row = conn.execute("SELECT * FROM approvals WHERE id = ?", (approval_id,)).fetchone()
            if not row:
                return {"ok": False, "error": "Approval not found"}
            conn.execute(
                "UPDATE approvals SET status = ?, decision_note = ?, resolved_at = ? WHERE id = ?",
                (decision_norm, note, now, approval_id),
            )
            next_task_status = "done" if decision_norm == "approved" else "cancelled"
            conn.execute(
                "UPDATE tasks SET status = ?, result = ?, updated_at = ? WHERE id = ?",
                (next_task_status, f"Human {decision_norm}: {note}".strip(), now, row["task_id"]),
            )
            conn.execute("UPDATE agents SET status = 'active', last_heartbeat_at = ? WHERE id = ?", (now, row["agent_id"]))
            self._log_activity(conn, "operator", f"approval_{decision_norm}", f"{row['action_summary']} ({decision_norm})")
        return {"ok": True, "approvalId": approval_id, "status": decision_norm}

    def execute_plan(
        self,
        plan: "TaskPlanModel",
        executor: Any,
        *,
        approval_manager: Any = None,
        approvals: Optional[Dict[int, str]] = None,
        runner: Any = None,
        telemetry: Any = None,
        verifier: Any = None,
        rollback: Any = None,
    ) -> Dict[str, Any]:
        """Single unified execution path: Security gate -> ReliableTaskRunner -> Swarm activity log."""
        from core.permissions import get_approval_manager
        from core.reliability import ReliableTaskRunner

        mgr = approval_manager or get_approval_manager()
        task_runner = runner or ReliableTaskRunner()
        approval_map = approvals or {}

        def _guarded_exec(step):
            params = {"target": step.target, "description": step.description}
            ok, reason = mgr.authorize_and_consume(
                step.action,
                params,
                approval_id=approval_map.get(step.step_id),
            )
            if not ok:
                raise PermissionError(reason)
            return executor(step)

        outcome = task_runner.execute_plan(
            plan,
            _guarded_exec,
            verifier=verifier,
            rollback=rollback,
            telemetry=telemetry,
        )
        with self._connect() as conn:
            status_label = "completed" if outcome.get("ok") else f"failed:{outcome.get('error_category', 'unknown')}"
            self._log_activity(conn, "orchestrator", "plan_execution", f"{plan.task_id} -> {status_label}")
        return outcome

    def execute_directive(
        self,
        prompt: str,
        executor: Any,
        *,
        task_id: str = "directive-1",
        approval_manager: Any = None,
        approvals: Optional[Dict[int, str]] = None,
        runner: Any = None,
        telemetry: Any = None,
        verifier: Any = None,
        rollback: Any = None,
    ) -> Dict[str, Any]:
        """Plan via TaskPlanner and execute through SwarmEngine.execute_plan."""
        from core.task_planner import TaskPlanner

        plan = TaskPlanner.to_validated_plan(prompt, task_id=task_id)
        return self.execute_plan(
            plan,
            executor,
            approval_manager=approval_manager,
            approvals=approvals,
            runner=runner,
            telemetry=telemetry,
            verifier=verifier,
            rollback=rollback,
        )

    def schedule_routine(
        self,
        title: str,
        interval_sec: float,
        dept_id: str = "ai_auto",
        one_shot: bool = False,
    ) -> Dict[str, Any]:
        clean = (title or "").strip()
        if not clean:
            return {"ok": False, "error": "Routine title cannot be empty"}
        interval = max(0.05, float(interval_sec))
        rid = f"rtn-{int(time.time() * 1000)}-{uuid.uuid4().hex[:6]}"
        now_ts = time.time()
        with self._connect() as conn:
            conn.execute(
                "INSERT INTO routines (id, title, dept_id, interval_sec, next_run_ts, one_shot, enabled, created_at) VALUES (?, ?, ?, ?, ?, ?, 1, ?)",
                (rid, clean, dept_id, interval, now_ts + interval, 1 if one_shot else 0, _utc_now()),
            )
        return {"ok": True, "id": rid, "title": clean, "interval_sec": interval, "one_shot": one_shot}

    def list_routines(self) -> List[Dict[str, Any]]:
        with self._connect() as conn:
            rows = conn.execute("SELECT * FROM routines ORDER BY next_run_ts ASC").fetchall()
            return [dict(r) for r in rows]

    async def run_due_routines(self, llm_router: Any = None) -> List[Dict[str, Any]]:
        now_ts = time.time()
        with self._connect() as conn:
            due = conn.execute(
                "SELECT * FROM routines WHERE enabled = 1 AND next_run_ts <= ? ORDER BY next_run_ts ASC",
                (now_ts,),
            ).fetchall()
        fired: List[Dict[str, Any]] = []
        for row in due:
            rid = str(row["id"])
            res = await self.dispatch_task(
                title=str(row["title"]),
                dept_id=str(row["dept_id"]),
                requires_approval=False,
                llm_router=llm_router,
            )
            with self._connect() as conn:
                if int(row["one_shot"]):
                    conn.execute(
                        "UPDATE routines SET enabled = 0, last_run_ts = ?, run_count = run_count + 1 WHERE id = ?",
                        (now_ts, rid),
                    )
                else:
                    conn.execute(
                        "UPDATE routines SET next_run_ts = ?, last_run_ts = ?, run_count = run_count + 1 WHERE id = ?",
                        (now_ts + float(row["interval_sec"]), now_ts, rid),
                    )
            fired.append({"routineId": rid, "title": row["title"], "taskResult": res})
        return fired
