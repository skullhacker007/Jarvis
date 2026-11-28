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

import json
import os
import re
import socket
import sqlite3
import time
import urllib.request
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Dict, List, Optional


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
    ("ENG-01", "Desktop UIA Engineer", "engineering", "src-tauri/src/desktop_intel.rs", "ollama:qwen3.6:35b-a3b"),
    ("ENG-02", "Full-Stack Builder", "engineering", "src-tauri/src/lib.rs", "ollama:qwen3.6:35b-a3b"),
    ("ENG-03", "Dev Tools Engineer", "engineering", "tools/dev_tools.py", "ollama:gemma4:26b"),
    # Design (3)
    ("DES-01", "UI/UX Architect", "design", "src/modules/agentSwarm.js", "ollama:gemma4:26b"),
    ("DES-02", "Motion & Ring FX", "design", "src/modules/agentRing.js", "ollama:gemma4:26b"),
    ("DES-03", "Audio & HUD Stylist", "design", "src/modules/soundscape.js", "ollama:llama3.2:3b"),
    # DevOps (3)
    ("OPS-01", "Service Supervisor", "devops", "core/telemetry.py", "local-profiler"),
    ("OPS-02", "Phone & Device Radar", "devops", "src-tauri/src/lib.rs", "adb-mdns"),
    ("OPS-03", "WAL Sync & Infra", "devops", "memory/sync_queue.py", "local-wal"),
    # AI (3)
    ("AIA-01", "LLM & Multi-Tier Router", "ai_auto", "core/llm_client.py", "ollama:qwen3.6:35b-a3b"),
    ("AIA-02", "Workflow & Skills Bot", "ai_auto", "core/skills_registry.py", "ollama:gemma4:26b"),
    ("AIA-03", "Voice & Vision Agent", "ai_auto", "voice/pipecat_voice_agent.py", "deepgram+cartesia"),
    # Cybersecurity (3)
    ("SEC-01", "Permissions Guard", "security", "src-tauri/src/permissions.rs", "ollama:qwen3.6:35b-a3b"),
    ("SEC-02", "Speaker & Liveness", "security", "voice/ecapa_verifier.py", "ecapa-tdnn"),
    ("SEC-03", "Injection & Vault Audit", "security", "core/llm_client.py", "ollama:gemma4:26b"),
    # QA (3)
    ("QAT-01", "Regression & Suite QA", "qa", "tests", "ollama:gemma4:26b"),
    ("QAT-02", "Playwright Verifier", "qa", "tools/playwright_browser.py", "ollama:llama3.2:3b"),
    ("QAT-03", "Approval Gate QA", "qa", "core/swarm_engine.py", "ollama:gemma4:26b"),
    # Research (3)
    ("RES-01", "Web & Market Scout", "research", "tools/web_search.py", "ollama:llama3.2:3b"),
    ("RES-02", "RAG & Citation Analyst", "research", "memory/rag_engine.py", "ollama:qwen3.6:35b-a3b"),
    ("RES-03", "Memory & Context Lead", "research", "memory/mem0_store.py", "ollama:gemma4:26b"),
    # Marketing (3)
    ("MKT-01", "SEO & Growth Strategist", "marketing", "core/persona.py", "ollama:llama3.2:3b"),
    ("MKT-02", "Content & Copy Lead", "marketing", "src/modules/ai.js", "ollama:gemma4:26b"),
    ("MKT-03", "Social & Video Producer", "marketing", "scripts/neural_tts_service.py", "kokoro-82m-onnx"),
    # BizDev (3)
    ("BIZ-01", "Lead & Outreach Scout", "sales", "tools/web_search.py", "ollama:llama3.2:3b"),
    ("BIZ-02", "Proposal & Pitch Lead", "sales", "core/task_planner.py", "ollama:gemma4:26b"),
    ("BIZ-03", "Client & Partner CRM", "sales", "core/context.py", "ollama:llama3.2:3b"),
    # Legal (3)
    ("LEG-01", "Contract & NDA Counsel", "legal", "core/llm_client.py", "ollama:qwen3.6:35b-a3b"),
    ("LEG-02", "Compliance & Policy Audit", "legal", "src-tauri/src/permissions.rs", "ollama:gemma4:26b"),
    ("LEG-03", "IP & Licensing Steward", "legal", "core/skills_registry.py", "ollama:llama3.2:3b"),
    # Finance (3)
    ("FIN-01", "Budget & Cost Controller", "finance", "core/swarm_engine.py", "ollama:gemma4:26b"),
    ("FIN-02", "Billing & Invoice Ops", "finance", "core/task_planner.py", "ollama:llama3.2:3b"),
    ("FIN-03", "Token Spend Analyst", "finance", "core/telemetry.py", "local-profiler"),
]


class SwarmEngine:
    """Dynamic JARVIS Agent Swarm Orchestrator & Live Discovery Engine."""

    def __init__(self, project_root: Optional[Path] = None, db_path: Optional[Path] = None):
        self.root = Path(project_root) if project_root else Path(__file__).resolve().parent.parent
        self.data_dir = self.root / "data"
        self.data_dir.mkdir(parents=True, exist_ok=True)
        self.db_path = Path(db_path) if db_path else (self.data_dir / "swarm_state.db")
        self._init_db()
        self._discovery_cache: Dict[str, Any] = {}
        self._discovery_cache_ts: float = 0.0

    def _connect(self) -> sqlite3.Connection:
        conn = sqlite3.connect(str(self.db_path), timeout=10.0)
        conn.row_factory = sqlite3.Row
        return conn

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

                CREATE TABLE IF NOT EXISTS activity_log (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    ts TEXT NOT NULL,
                    actor TEXT NOT NULL,
                    event_type TEXT NOT NULL,
                    message TEXT NOT NULL
                );
                """
            )
            # Seed or migrate departments & agents to the current 10-department roster
            existing_dept_ids = {r[0] for r in conn.execute("SELECT id FROM departments").fetchall()}
            target_dept_ids = {d["id"] for d in DEFAULT_DEPARTMENTS}
            if existing_dept_ids != target_dept_ids:
                conn.execute("DELETE FROM departments")
                conn.execute("DELETE FROM agents")
                for d in DEFAULT_DEPARTMENTS:
                    conn.execute(
                        "INSERT INTO departments (id, name, lead, color, glow, angle_deg, domain, budget_usd) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                        (d["id"], d["name"], d["lead"], d["color"], d["glow"], d["angle_deg"], d["domain"], d["budget_usd"]),
                    )
                now = _utc_now()
                for idx, (code, name, dept_id, mod_path, model) in enumerate(DEFAULT_AGENTS, start=1):
                    aid = f"agent-{idx:02d}"
                    conn.execute(
                        "INSERT INTO agents (id, code, name, dept_id, module_path, model, status, last_heartbeat_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                        (aid, code, name, dept_id, mod_path, model, "ready", now),
                    )
                conn.execute(
                    "INSERT INTO activity_log (ts, actor, event_type, message) VALUES (?, ?, ?, ?)",
                    (now, "swarm_engine", "init", "Initialized 10-department JARVIS Swarm roster"),
                )
            else:
                # Sync agent roster names & allotted models with DEFAULT_AGENTS
                for idx, (_code, name, _dept_id, _mod_path, model) in enumerate(DEFAULT_AGENTS, start=1):
                    aid = f"agent-{idx:02d}"
                    conn.execute(
                        "UPDATE agents SET name = ?, model = ? WHERE id = ?",
                        (name, model, aid),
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
                skills.append({
                    "id": sid,
                    "name": name,
                    "description": desc[:140],
                    "deptId": "ai_auto",
                    "deptName": "AI & Automation",
                    "color": "#38bdf8",
                    "trigger": f"@{sid}",
                    "source": str(skill_md),
                    "kind": "skill-md",
                })
        return skills

    def discover_integrations(self) -> List[Dict[str, Any]]:
        from concurrent.futures import ThreadPoolExecutor

        probe_targets = {
            "tts": "http://127.0.0.1:5000/health",
            "pw": "http://127.0.0.1:5006/health",
            "voice": "http://127.0.0.1:5007/health",
            "router": "http://127.0.0.1:5008/health",
            "ollama": "http://127.0.0.1:11434/api/tags",
        }
        with ThreadPoolExecutor(max_workers=5) as pool:
            probes = {k: fut.result() for k, fut in {k: pool.submit(_probe_http, u, 0.45) for k, u in probe_targets.items()}.items()}

        tts_probe = probes["tts"]
        pw_probe = probes["pw"]
        voice_probe = probes["voice"]
        router_probe = probes["router"]
        ollama_probe = probes["ollama"]

        def env_set(*keys: str) -> bool:
            return any(bool(os.environ.get(k, "").strip()) for k in keys)

        # Also check .env / .env.local without exposing values
        env_keys_found = set()
        for env_file in (self.root / ".env", self.root / ".env.local"):
            if env_file.exists():
                try:
                    for line in env_file.read_text(encoding="utf-8", errors="ignore").splitlines():
                        line = line.strip()
                        if line and not line.startswith("#") and "=" in line:
                            k, v = line.split("=", 1)
                            if v.strip():
                                env_keys_found.add(k.strip())
                except Exception:
                    pass

        def has_key(*keys: str) -> bool:
            return env_set(*keys) or any(k in env_keys_found for k in keys)

        models_dir = self.root / "src" / "vendor" / "mediapipe" / "models"
        has_mediapipe = models_dir.exists() and any(models_dir.iterdir())
        has_adb_dir = (self.root / "tools" / "pair_qr.bat").exists()

        items = [
            ("Ollama Local", "Local LLM Engine", "connected" if ollama_probe["online"] else "offline", ollama_probe.get("latency_ms"), "http://127.0.0.1:11434 local inference"),
        ]

        # Dynamically list every installed local Ollama model (e.g. qwen3.6:35b-a3b, gemma4:26b, llama3.2:3b)
        if ollama_probe["online"]:
            try:
                with urllib.request.urlopen("http://127.0.0.1:11434/api/tags", timeout=0.6) as resp:
                    tags_data = json.loads(resp.read().decode("utf-8"))
                for m in tags_data.get("models", []):
                    mname = m.get("name") or m.get("model")
                    if mname:
                        psize = m.get("details", {}).get("parameter_size", "")
                        quant = m.get("details", {}).get("quantization_level", "")
                        items.append((
                            f"Model: {mname}",
                            "Local Ollama Model",
                            "connected",
                            ollama_probe.get("latency_ms"),
                            f"Local model {psize} {quant}".strip(),
                        ))
            except Exception:
                pass

        items.extend([
            ("Unified AI Router", "Core Service", "connected" if router_probe["online"] else "offline", router_probe.get("latency_ms"), "http://127.0.0.1:5008 local router"),
            ("Pipecat Voice Agent", "Voice Pipeline", "connected" if voice_probe["online"] else "offline", voice_probe.get("latency_ms"), "http://127.0.0.1:5007 full-duplex audio"),
            ("Neural TTS (Kokoro/Piper)", "TTS Engine", "connected" if tts_probe["online"] else "offline", tts_probe.get("latency_ms"), "http://127.0.0.1:5000 speech synthesis"),
            ("Playwright Browser", "Automation", "connected" if pw_probe["online"] else "offline", pw_probe.get("latency_ms"), "http://127.0.0.1:5006 Chromium control"),
            ("Deepgram Flux", "Streaming STT", "connected" if has_key("DEEPGRAM_API_KEY") else "unconfigured", None, "Conversational speech-to-text"),
            ("Cartesia Sonic", "Cloud TTS", "connected" if has_key("CARTESIA_API_KEY") else "unconfigured", None, "Low-latency neural voice"),
            ("PostgreSQL + pgvector", "Vector DB", "connected" if has_key("DATABASE_URL", "PGHOST", "POSTGRES_DSN") else "unconfigured", None, "OCI relational & vector storage"),
            ("Mem0 Memory", "Long-Term Memory", "connected" if (self.root / "memory" / "mem0_store.py").exists() else "offline", None, "Cross-session preference memory"),
            ("LlamaIndex RAG", "Knowledge Engine", "connected" if (self.root / "memory" / "rag_engine.py").exists() else "offline", None, "Hybrid SQL + vector citations"),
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
            ("jarvis-memory-rag", "python-module", "PostgreSQL pgvector + Mem0 + LlamaIndex", ["mem_add", "mem_search", "rag_query", "sync_queue_flush"]),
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
        now = time.time()
        if not force_refresh and self._discovery_cache and (now - self._discovery_cache_ts) < 10.0:
            return self._discovery_cache

        skills = self.discover_skills()
        integrations = self.discover_integrations()
        mcp = self.discover_mcp()
        resources = self.discover_resources()

        self._discovery_cache = {
            "skills": skills,
            "integrations": integrations,
            "mcpServers": mcp["servers"],
            "mcpTools": mcp["tools"],
            "resources": resources,
        }
        self._discovery_cache_ts = now
        return self._discovery_cache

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
        task_id = f"task-{int(time.time() * 1000)}"

        with self._connect() as conn:
            if not agent_id:
                row = conn.execute("SELECT id FROM agents WHERE dept_id = ? ORDER BY id LIMIT 1", (dept_id,)).fetchone()
                agent_id = row["id"] if row else "agent-01"
            agent_row = conn.execute("SELECT model FROM agents WHERE id = ?", (agent_id,)).fetchone()
            assigned_model = agent_row["model"] if agent_row else ""
            model_override = assigned_model[len("ollama:"):] if assigned_model.startswith("ollama:") else None

            if requires_approval:
                app_id = f"apr-{int(time.time() * 1000)}"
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
                async for tok in llm_router.stream_reply(
                    f"[Agent {agent_id} | Dept {dept_id}] Execute concise action brief: {title}",
                    history=[],
                    model_override=model_override,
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
