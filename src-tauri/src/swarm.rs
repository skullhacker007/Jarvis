use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct DeptDef {
    id: &'static str,
    name: &'static str,
    lead: &'static str,
    color: &'static str,
    glow: &'static str,
    angle_deg: f64,
    domain: &'static str,
    budget_usd: f64,
}

const DEFAULT_DEPARTMENTS: &[DeptDef] = &[
    DeptDef { id: "engineering", name: "Engineering", lead: "Forge-E1", color: "#10b981", glow: "rgba(16, 185, 129, 0.45)", angle_deg: -90.0, domain: "Web, mobile, desktop, Rust/Tauri & software development", budget_usd: 40.0 },
    DeptDef { id: "design", name: "Design", lead: "Aether-D2", color: "#8b5cf6", glow: "rgba(139, 92, 246, 0.45)", angle_deg: -57.3, domain: "UI/UX, graphics, branding & product design", budget_usd: 20.0 },
    DeptDef { id: "devops", name: "DevOps", lead: "Atlas-O3", color: "#06b6d4", glow: "rgba(6, 182, 212, 0.45)", angle_deg: -24.5, domain: "Cloud, hosting, CI/CD, telemetry & maintenance", budget_usd: 30.0 },
    DeptDef { id: "ai_auto", name: "AI", lead: "Nexus-A4", color: "#38bdf8", glow: "rgba(56, 189, 248, 0.45)", angle_deg: 8.2, domain: "AI agents, LLM routing, voice/vision, n8n & API workflows", budget_usd: 35.0 },
    DeptDef { id: "security", name: "Cybersecurity", lead: "Aegis-S5", color: "#f43f5e", glow: "rgba(244, 63, 94, 0.45)", angle_deg: 40.9, domain: "Security, permissions, DPAPI vault, auditing & pentesting", budget_usd: 30.0 },
    DeptDef { id: "qa", name: "QA", lead: "Sentinel-Q6", color: "#c084fc", glow: "rgba(192, 132, 252, 0.45)", angle_deg: 73.6, domain: "Automated tests, verification, regression & approval gates", budget_usd: 25.0 },
    DeptDef { id: "research", name: "Research", lead: "Vanguard-R7", color: "#f97316", glow: "rgba(249, 115, 22, 0.45)", angle_deg: 106.4, domain: "Technical, business, financial, market research & RAG", budget_usd: 25.0 },
    DeptDef { id: "marketing", name: "Marketing", lead: "Prism-M8", color: "#eab308", glow: "rgba(234, 179, 8, 0.45)", angle_deg: 139.1, domain: "SEO, content, campaigns, social media & video production", budget_usd: 25.0 },
    DeptDef { id: "sales", name: "BizDev", lead: "Lexis-B9", color: "#3b82f6", glow: "rgba(59, 130, 246, 0.45)", angle_deg: 171.8, domain: "Lead generation, clients, sales & partnerships", budget_usd: 20.0 },
    DeptDef { id: "legal", name: "Legal", lead: "Lex-L10", color: "#ec4899", glow: "rgba(236, 72, 153, 0.45)", angle_deg: 204.5, domain: "Contracts, NDA, copyright & regulatory compliance", budget_usd: 20.0 },
    DeptDef { id: "finance", name: "Finance", lead: "Steward-F11", color: "#14b8a6", glow: "rgba(20, 184, 166, 0.45)", angle_deg: 237.3, domain: "Budgeting, billing, invoices, token costs & accounting", budget_usd: 30.0 },
];

struct AgentDef {
    code: &'static str,
    name: &'static str,
    dept_id: &'static str,
    module_path: &'static str,
    model: &'static str,
}

const DEFAULT_AGENTS: &[AgentDef] = &[
    // Engineering (3)
    AgentDef { code: "ENG-01", name: "Desktop UIA Engineer", dept_id: "engineering", module_path: "src-tauri/src/desktop_intel.rs", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "ENG-02", name: "Full-Stack Builder", dept_id: "engineering", module_path: "src-tauri/src/lib.rs", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "ENG-03", name: "Dev Tools Engineer", dept_id: "engineering", module_path: "tools/dev_tools.py", model: "ollama:qwen3.6:35b-a3b" },
    // Design (3)
    AgentDef { code: "DES-01", name: "UI/UX Architect", dept_id: "design", module_path: "src/modules/agentSwarm.js", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "DES-02", name: "Motion & Ring FX", dept_id: "design", module_path: "src/modules/agentRing.js", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "DES-03", name: "Audio & HUD Stylist", dept_id: "design", module_path: "src/modules/soundscape.js", model: "ollama:qwen3.6:35b-a3b" },
    // DevOps (3)
    AgentDef { code: "OPS-01", name: "Service Supervisor", dept_id: "devops", module_path: "core/telemetry.py", model: "local-profiler" },
    AgentDef { code: "OPS-02", name: "Phone & Device Radar", dept_id: "devops", module_path: "src-tauri/src/lib.rs", model: "adb-mdns" },
    AgentDef { code: "OPS-03", name: "WAL Sync & Infra", dept_id: "devops", module_path: "memory/sync_queue.py", model: "local-wal" },
    // AI (3)
    AgentDef { code: "AIA-01", name: "LLM & Multi-Tier Router", dept_id: "ai_auto", module_path: "core/llm_client.py", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "AIA-02", name: "Workflow & Skills Bot", dept_id: "ai_auto", module_path: "core/skills_registry.py", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "AIA-03", name: "Voice & Vision Agent", dept_id: "ai_auto", module_path: "voice/pipecat_voice_agent.py", model: "ollama:llama3.2:3b" },
    // Cybersecurity (3)
    AgentDef { code: "SEC-01", name: "Permissions Guard", dept_id: "security", module_path: "src-tauri/src/permissions.rs", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "SEC-02", name: "Speaker & Liveness", dept_id: "security", module_path: "voice/ecapa_verifier.py", model: "ecapa-tdnn" },
    AgentDef { code: "SEC-03", name: "Injection & Vault Audit", dept_id: "security", module_path: "core/llm_client.py", model: "ollama:qwen3.6:35b-a3b" },
    // QA (3)
    AgentDef { code: "QAT-01", name: "Regression & Suite QA", dept_id: "qa", module_path: "tests", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "QAT-02", name: "Playwright Verifier", dept_id: "qa", module_path: "tools/playwright_browser.py", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "QAT-03", name: "Approval Gate QA", dept_id: "qa", module_path: "src-tauri/src/swarm.rs", model: "ollama:qwen3.6:35b-a3b" },
    // Research (3)
    AgentDef { code: "RES-01", name: "Web & Market Scout", dept_id: "research", module_path: "tools/web_search.py", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "RES-02", name: "RAG & Citation Analyst", dept_id: "research", module_path: "memory/rag_engine.py", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "RES-03", name: "Memory & Context Lead", dept_id: "research", module_path: "memory/mem0_store.py", model: "ollama:qwen3.6:35b-a3b" },
    // Marketing (3)
    AgentDef { code: "MKT-01", name: "SEO & Growth Strategist", dept_id: "marketing", module_path: "core/persona.py", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "MKT-02", name: "Content & Copy Lead", dept_id: "marketing", module_path: "src/modules/ai.js", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "MKT-03", name: "Social & Video Producer", dept_id: "marketing", module_path: "scripts/neural_tts_service.py", model: "kokoro-82m-onnx" },
    // BizDev (3)
    AgentDef { code: "BIZ-01", name: "Lead & Outreach Scout", dept_id: "sales", module_path: "tools/web_search.py", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "BIZ-02", name: "Proposal & Pitch Lead", dept_id: "sales", module_path: "core/task_planner.py", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "BIZ-03", name: "Client & Partner CRM", dept_id: "sales", module_path: "core/context.py", model: "ollama:qwen3.6:35b-a3b" },
    // Legal (3)
    AgentDef { code: "LEG-01", name: "Contract & NDA Counsel", dept_id: "legal", module_path: "core/llm_client.py", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "LEG-02", name: "Compliance & Policy Audit", dept_id: "legal", module_path: "src-tauri/src/permissions.rs", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "LEG-03", name: "IP & Licensing Steward", dept_id: "legal", module_path: "core/skills_registry.py", model: "ollama:qwen3.6:35b-a3b" },
    // Finance (3)
    AgentDef { code: "FIN-01", name: "Budget & Cost Controller", dept_id: "finance", module_path: "src-tauri/src/swarm.rs", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "FIN-02", name: "Billing & Invoice Ops", dept_id: "finance", module_path: "core/task_planner.py", model: "ollama:qwen3.6:35b-a3b" },
    AgentDef { code: "FIN-03", name: "Token Spend Analyst", dept_id: "finance", module_path: "core/telemetry.py", model: "local-profiler" },
];

#[derive(Clone)]
struct DiscoveryCache {
    skills: Vec<Value>,
    integrations: Vec<Value>,
    mcp_servers: Vec<Value>,
    mcp_tools: Vec<Value>,
    resources: Vec<Value>,
    fetched_at: Option<Instant>,
}

static DISCOVERY_CACHE: OnceLock<Mutex<DiscoveryCache>> = OnceLock::new();
static SWARM_DB_INIT: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();

fn get_cache() -> &'static Mutex<DiscoveryCache> {
    DISCOVERY_CACHE.get_or_init(|| {
        Mutex::new(DiscoveryCache {
            skills: Vec::new(),
            integrations: Vec::new(),
            mcp_servers: Vec::new(),
            mcp_tools: Vec::new(),
            resources: Vec::new(),
            fetched_at: None,
        })
    })
}

fn utc_now_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    // Format as YYYY-MM-DDTHH:MM:SSZ using civil-from-days
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;

    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };

    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", year, m, d, hh, mm, ss)
}

fn epoch_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

pub fn resolve_project_root() -> PathBuf {
    let mut candidates = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.clone());
        if let Some(p) = cwd.parent() {
            candidates.push(p.to_path_buf());
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p1) = exe.parent() {
            candidates.push(p1.to_path_buf());
            if let Some(p2) = p1.parent() {
                candidates.push(p2.to_path_buf());
                if let Some(p3) = p2.parent() {
                    candidates.push(p3.to_path_buf());
                    if let Some(p4) = p3.parent() {
                        candidates.push(p4.to_path_buf());
                    }
                }
            }
        }
    }
    for c in candidates {
        if c.join("skills").exists() && c.join("src").exists() {
            return c;
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn open_and_init_db(db_path: &Path) -> Result<Connection, String> {
    if let Some(parent) = db_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let conn = Connection::open(db_path).map_err(|e| format!("SQLite open failed: {}", e))?;
    let _ = conn.busy_timeout(Duration::from_millis(3000));

    let init_lock = SWARM_DB_INIT.get_or_init(|| Mutex::new(HashSet::new()));
    let mut initialized = init_lock.lock().map_err(|e| e.to_string())?;
    let db_key = db_path.to_path_buf();
    if !initialized.contains(&db_key) {
        conn.execute_batch(
            "
            PRAGMA journal_mode=WAL;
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
            ",
        )
        .map_err(|e| format!("SQLite schema init failed: {}", e))?;

        seed_or_sync_roster(&conn)?;
        initialized.insert(db_key);
    }
    Ok(conn)
}

fn seed_or_sync_roster(conn: &Connection) -> Result<(), String> {
    let mut existing_depts = HashSet::new();
    {
        let mut stmt = conn
            .prepare("SELECT id FROM departments")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        for r in rows.flatten() {
            existing_depts.insert(r);
        }
    }

    let expected_depts: HashSet<&str> = DEFAULT_DEPARTMENTS.iter().map(|d| d.id).collect();
    let expected_set: HashSet<String> = expected_depts.iter().map(|s| s.to_string()).collect();

    if existing_depts != expected_set {
        conn.execute("DELETE FROM departments", []).map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM agents", []).map_err(|e| e.to_string())?;
        for d in DEFAULT_DEPARTMENTS {
            conn.execute(
                "INSERT INTO departments (id, name, lead, color, glow, angle_deg, domain, budget_usd) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![d.id, d.name, d.lead, d.color, d.glow, d.angle_deg, d.domain, d.budget_usd],
            )
            .map_err(|e| e.to_string())?;
        }
        let now = utc_now_iso();
        for (idx, a) in DEFAULT_AGENTS.iter().enumerate() {
            let aid = format!("agent-{:02}", idx + 1);
            conn.execute(
                "INSERT INTO agents (id, code, name, dept_id, module_path, model, status, last_heartbeat_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'ready', ?7)",
                params![aid, a.code, a.name, a.dept_id, a.module_path, a.model, now],
            )
            .map_err(|e| e.to_string())?;
        }
        log_activity(conn, "swarm_engine", "init", "Initialized 11-department JARVIS Native Rust Swarm roster")?;
    } else {
        for (idx, a) in DEFAULT_AGENTS.iter().enumerate() {
            let aid = format!("agent-{:02}", idx + 1);
            let _ = conn.execute(
                "UPDATE agents SET name = ?1, model = ?2, module_path = ?3 WHERE id = ?4",
                params![a.name, a.model, a.module_path, aid],
            );
        }
    }
    Ok(())
}

fn log_activity(conn: &Connection, actor: &str, event_type: &str, message: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO activity_log (ts, actor, event_type, message) VALUES (?1, ?2, ?3, ?4)",
        params![utc_now_iso(), actor, event_type, message],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn probe_tcp(host: &str, port: u16) -> bool {
    let addr = format!("{}:{}", host, port);
    if let Ok(sock) = addr.parse() {
        TcpStream::connect_timeout(&sock, Duration::from_millis(250)).is_ok()
    } else {
        false
    }
}

fn probe_http(url: &str, timeout_ms: u64) -> (bool, Option<u64>, Option<Value>) {
    let t0 = Instant::now();
    let Ok(client) = reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .build()
    else {
        return (false, None, None);
    };
    match client.get(url).send() {
        Ok(resp) if resp.status().is_success() => {
            let ms = t0.elapsed().as_millis() as u64;
            let body = resp.json::<Value>().ok();
            (true, Some(ms), body)
        }
        _ => (false, None, None),
    }
}

fn discover_skills(root: &Path) -> Vec<Value> {
    let mut skills = Vec::new();
    let skills_dir = root.join("skills");
    if let Ok(entries) = std::fs::read_dir(&skills_dir) {
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
            .collect();
        files.sort();
        for f in files {
            if let Ok(raw) = std::fs::read_to_string(&f) {
                if let Ok(data) = serde_json::from_str::<Value>(&raw) {
                    let triggers: Vec<String> = data["triggers"]
                        .as_array()
                        .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                        .unwrap_or_default();
                    let trigger_str = triggers.first().cloned().unwrap_or_else(|| "manual".to_string());
                    let sid = data["id"].as_str().unwrap_or_else(|| f.file_stem().and_then(|s| s.to_str()).unwrap_or("skill"));
                    let name = data["name"].as_str().unwrap_or(sid);
                    let desc = data["description"].as_str().unwrap_or("");
                    skills.push(json!({
                        "id": sid,
                        "name": name,
                        "description": desc,
                        "deptId": "engineering",
                        "deptName": "Engineering & Dev",
                        "color": "#10b981",
                        "trigger": trigger_str,
                        "source": f.to_string_lossy().to_string(),
                        "kind": "json-macro",
                    }));
                }
            }
        }
    }

    for folder in [".agents/skills", ".gemini/skills"] {
        let dir = root.join(folder);
        if let Ok(entries) = std::fs::read_dir(&dir) {
            let mut subdirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            subdirs.sort();
            for sd in subdirs {
                let skill_md = sd.join("SKILL.md");
                if !skill_md.exists() {
                    continue;
                }
                let sid = sd.file_name().and_then(|s| s.to_str()).unwrap_or("skill").to_string();
                let mut name = sid.replace(['-', '_'], " ");
                let mut desc = String::new();
                if let Ok(text) = std::fs::read_to_string(&skill_md) {
                    if let Some(rest) = text.strip_prefix("---") {
                        if let Some(end_idx) = rest.find("---") {
                            for line in rest[..end_idx].lines() {
                                if let Some(v) = line.trim().strip_prefix("name:") {
                                    name = v.trim().trim_matches('"').trim_matches('\'').to_string();
                                } else if let Some(v) = line.trim().strip_prefix("description:") {
                                    desc = v.trim().trim_matches('"').trim_matches('\'').chars().take(140).collect();
                                }
                            }
                        }
                    }
                }
                skills.push(json!({
                    "id": sid,
                    "name": name,
                    "description": desc,
                    "deptId": "ai_auto",
                    "deptName": "AI & Automation",
                    "color": "#38bdf8",
                    "trigger": format!("@{}", sid),
                    "source": skill_md.to_string_lossy().to_string(),
                    "kind": "skill-md",
                }));
            }
        }
    }
    skills
}

fn load_env_keys(root: &Path) -> HashSet<String> {
    let mut keys = HashSet::new();
    for (k, v) in std::env::vars() {
        if !v.trim().is_empty() {
            keys.insert(k);
        }
    }
    for fname in [".env", ".env.local"] {
        if let Ok(text) = std::fs::read_to_string(root.join(fname)) {
            for line in text.lines() {
                let t = line.trim();
                if t.is_empty() || t.starts_with('#') {
                    continue;
                }
                if let Some((k, v)) = t.split_once('=') {
                    if !v.trim().is_empty() {
                        keys.insert(k.trim().to_string());
                    }
                }
            }
        }
    }
    keys
}

fn discover_integrations(root: &Path, ollama_base: &str) -> Vec<Value> {
    let ollama_url = format!("{}/api/tags", ollama_base.trim_end_matches('/'));
    let (
        (tts_ok, tts_ms, _),
        (pw_ok, pw_ms, _),
        (voice_ok, voice_ms, _),
        (oll_ok, oll_ms, oll_json),
    ) = std::thread::scope(|s| {
        let h1 = s.spawn(|| probe_http("http://127.0.0.1:5000/health", 350));
        let h2 = s.spawn(|| probe_http("http://127.0.0.1:5006/health", 350));
        let h3 = s.spawn(|| probe_http("http://127.0.0.1:5007/health", 350));
        let h4 = s.spawn(|| probe_http(&ollama_url, 600));
        (
            h1.join().unwrap_or((false, None, None)),
            h2.join().unwrap_or((false, None, None)),
            h3.join().unwrap_or((false, None, None)),
            h4.join().unwrap_or((false, None, None)),
        )
    });

    let env_keys = load_env_keys(root);
    let has_key = |candidates: &[&str]| candidates.iter().any(|k| env_keys.contains(*k));

    let models_dir = root.join("src").join("vendor").join("mediapipe").join("models");
    let has_mediapipe = models_dir
        .read_dir()
        .map(|mut d| d.next().is_some())
        .unwrap_or(false);
    let has_adb_qr = root.join("tools").join("pair_qr.bat").exists();

    let mut items = Vec::new();
    items.push(json!({
        "id": "int-01",
        "name": "Ollama Local",
        "kind": "Local LLM Engine",
        "status": if oll_ok { "connected" } else { "offline" },
        "latencyMs": oll_ms,
        "detail": format!("{} local inference", ollama_base),
    }));

    if oll_ok {
        if let Some(arr) = oll_json.as_ref().and_then(|j| j["models"].as_array()) {
            for m in arr {
                let mname = m["name"].as_str().or_else(|| m["model"].as_str()).unwrap_or("");
                if mname.is_empty() {
                    continue;
                }
                let psize = m["details"]["parameter_size"].as_str().unwrap_or("");
                let quant = m["details"]["quantization_level"].as_str().unwrap_or("");
                let idx = items.len() + 1;
                items.push(json!({
                    "id": format!("int-{:02}", idx),
                    "name": format!("Model: {}", mname),
                    "kind": "Local Ollama Model",
                    "status": "connected",
                    "latencyMs": oll_ms,
                    "detail": format!("Local model {} {}", psize, quant).trim(),
                }));
            }
        }
    }

    let static_specs = [
        ("Native Swarm Engine", "Rust Kernel", true, Some(0u64), "Tauri IPC + SQLite + Ollama"),
        ("Pipecat Voice Agent", "Voice Pipeline", voice_ok, voice_ms, "http://127.0.0.1:5007 full-duplex audio"),
        ("Neural TTS (Kokoro/Piper)", "TTS Engine", tts_ok, tts_ms, "http://127.0.0.1:5000 speech synthesis"),
        ("Playwright Browser", "Automation", pw_ok, pw_ms, "http://127.0.0.1:5006 Chromium control"),
        ("Deepgram Flux", "Streaming STT", has_key(&["DEEPGRAM_API_KEY"]), None, "Conversational speech-to-text"),
        ("Cartesia Sonic", "Cloud TTS", has_key(&["CARTESIA_API_KEY"]), None, "Low-latency neural voice"),
        ("PostgreSQL + pgvector", "Vector DB", has_key(&["DATABASE_URL", "PGHOST", "POSTGRES_DSN"]), None, "OCI relational & vector storage"),
        ("Mem0 Memory", "Long-Term Memory", root.join("memory/mem0_store.py").exists(), None, "Cross-session preference memory"),
        ("LlamaIndex RAG", "Knowledge Engine", root.join("memory/rag_engine.py").exists(), None, "Hybrid SQL + vector citations"),
        ("Tavily Web Search", "Live Research", has_key(&["TAVILY_API_KEY"]), None, "Real-time cited web search"),
        ("MediaPipe Vision", "On-Device ML", has_mediapipe, None, "Local object & holistic detection"),
        ("Win32 UIA & WGC", "Desktop Intel", true, Some(0u64), "Native Rust screen & UIA engine"),
        ("ADB & QR Phone Radar", "Mobile Sync", has_adb_qr, None, "Wireless mDNS & QR pairing"),
        ("Windows DPAPI Vault", "Security", root.join("data/vault.enc").exists(), Some(0u64), "Hardware-bound credential encryption"),
    ];

    for (name, kind, ok, lat, detail) in static_specs {
        let idx = items.len() + 1;
        let status = if ok {
            "connected"
        } else if detail.contains("speech-to-text") || detail.contains("neural voice") || detail.contains("vector storage") || detail.contains("web search") {
            "unconfigured"
        } else {
            "offline"
        };
        items.push(json!({
            "id": format!("int-{:02}", idx),
            "name": name,
            "kind": kind,
            "status": status,
            "latencyMs": lat,
            "detail": detail,
        }));
    }

    items
}

fn discover_mcp(root: &Path) -> (Vec<Value>, Vec<Value>) {
    let mut servers = Vec::new();
    let mut tools = Vec::new();

    let tauri_cmds = [
        "ask_jarvis", "switch_ai_model", "refresh_ai_models", "run_direct_action",
        "execute_task_pipeline", "get_system_telemetry", "capture_screen_context",
        "scan_active_window_ui", "click_ui_control", "type_ui_control",
        "list_monitors", "get_phone_sync_qr", "discover_phone_devices",
        "swarm_get_state", "swarm_heartbeat", "swarm_dispatch_task", "swarm_resolve_approval",
        "get_service_health", "run_component_auto_diagnostics",
    ];
    servers.push(json!({
        "id": "jarvis-tauri-ipc",
        "name": "jarvis-tauri-ipc",
        "transport": "tauri-ipc",
        "scope": "Native Rust Desktop & Swarm Kernel",
        "toolCount": tauri_cmds.len(),
        "status": "online",
    }));
    for cmd in tauri_cmds {
        tools.push(json!({
            "id": format!("ipc-{}", cmd),
            "name": cmd,
            "serverId": "jarvis-tauri-ipc",
            "serverName": "jarvis-tauri-ipc",
            "transport": "tauri-ipc",
        }));
    }

    let services: [(&str, &str, Option<u16>, &str, &[&str]); 4] = [
        ("jarvis-playwright", "http:5006", Some(5006), "Persistent Chromium Browser", &["browser_navigate", "browser_click", "browser_type", "browser_extract", "browser_screenshot"]),
        ("jarvis-web-research", "python-module", None, "Tavily & DuckDuckGo Search", &["search_web", "extract_webpage"]),
        ("jarvis-skills-registry", "python-module", None, "Dynamic JSON Skill Macros", &["load_all_skills", "register_skill", "find_matching_skill", "list_skills"]),
        ("jarvis-memory-rag", "python-module", None, "PostgreSQL pgvector + Mem0 + LlamaIndex", &["mem_add", "mem_search", "rag_query", "sync_queue_flush"]),
    ];

    for (sid, transport, port, scope, tlist) in services {
        let status = match port {
            Some(p) => if probe_tcp("127.0.0.1", p) { "online" } else { "standby" },
            None => "online",
        };
        servers.push(json!({
            "id": sid,
            "name": sid,
            "transport": transport,
            "scope": scope,
            "toolCount": tlist.len(),
            "status": status,
        }));
        for tname in tlist {
            tools.push(json!({
                "id": format!("{}-{}", sid, tname),
                "name": tname,
                "serverId": sid,
                "serverName": sid,
                "transport": transport,
            }));
        }
    }

    if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        let mcp_cfg = PathBuf::from(home).join(".gemini").join("antigravity").join("mcp_config.json");
        if let Ok(raw) = std::fs::read_to_string(&mcp_cfg) {
            if let Ok(cfg) = serde_json::from_str::<Value>(&raw) {
                if let Some(map) = cfg["mcpServers"].as_object() {
                    for (sname, sdef) in map {
                        let transport = sdef["command"]
                            .as_str()
                            .or_else(|| sdef["serverUrl"].as_str())
                            .unwrap_or("stdio");
                        servers.push(json!({
                            "id": format!("ext-{}", sname),
                            "name": sname,
                            "transport": transport,
                            "scope": "External MCP Config",
                            "toolCount": 0,
                            "status": "configured",
                        }));
                    }
                }
            }
        }
    }

    let _ = root;
    (servers, tools)
}

fn collect_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.file_name().and_then(|n| n.to_str()) == Some("__pycache__") {
            continue;
        }
        if p.is_dir() {
            collect_files_recursive(&p, out);
        } else if p.is_file() {
            out.push(p);
        }
    }
}

fn discover_resources(root: &Path) -> Vec<Value> {
    let scan_dirs = [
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
    ];

    let mut resources = Vec::new();
    let mut idx = 1usize;
    for (rel_dir, dept_id, dept_name, color, kind) in scan_dirs {
        let target = root.join(rel_dir);
        if !target.exists() {
            continue;
        }
        let mut files = Vec::new();
        collect_files_recursive(&target, &mut files);
        for p in files {
            let size_kb = p
                .metadata()
                .map(|m| ((m.len() as f64 / 1024.0) * 10.0).round() / 10.0)
                .unwrap_or(0.0);
            let rel_path = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("file");
            resources.push(json!({
                "id": format!("res-{:03}", idx),
                "name": fname,
                "path": rel_path,
                "kind": format!("{} ({} KB)", kind, size_kb),
                "deptId": dept_id,
                "deptName": dept_name,
                "color": color,
                "sizeKb": size_kb,
            }));
            idx += 1;
        }
    }
    resources
}

fn get_discovered_cached(root: &Path, ollama_base: &str, force_refresh: bool) -> DiscoveryCache {
    let cache_mutex = get_cache();
    if !force_refresh {
        if let Ok(guard) = cache_mutex.lock() {
            if let Some(ts) = guard.fetched_at {
                if ts.elapsed() < Duration::from_secs(30) && !guard.integrations.is_empty() {
                    return guard.clone();
                }
            }
        }
    }

    let skills = discover_skills(root);
    let integrations = discover_integrations(root, ollama_base);
    let (mcp_servers, mcp_tools) = discover_mcp(root);
    let resources = discover_resources(root);

    let fresh = DiscoveryCache {
        skills,
        integrations,
        mcp_servers,
        mcp_tools,
        resources,
        fetched_at: Some(Instant::now()),
    };
    if let Ok(mut guard) = cache_mutex.lock() {
        *guard = fresh.clone();
    }
    fresh
}

pub fn get_snapshot_with_db(db_path: &Path, root: &Path, ollama_base: &str, force_refresh: bool) -> Result<Value, String> {
    let discovered = get_discovered_cached(root, ollama_base, force_refresh);
    let conn = open_and_init_db(db_path)?;

    let mut depts = Vec::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, name, lead, color, glow, angle_deg, domain, budget_usd, spent_usd FROM departments ORDER BY angle_deg")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, f64>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, f64>(7)?,
                    r.get::<_, f64>(8)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for r in rows.flatten() {
            depts.push(r);
        }
    }

    let dept_lookup: HashMap<String, (String, String)> = depts
        .iter()
        .map(|d| (d.0.clone(), (d.1.clone(), d.3.clone())))
        .collect();

    let mut formatted_agents = Vec::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, code, name, dept_id, module_path, model, status, tokens_used, cost_usd, tasks_completed, last_heartbeat_at, last_output FROM agents ORDER BY id")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, f64>(8)?,
                    r.get::<_, i64>(9)?,
                    r.get::<_, Option<String>>(10)?,
                    r.get::<_, Option<String>>(11)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for a in rows.flatten() {
            let (dname, dcolor) = dept_lookup
                .get(&a.3)
                .cloned()
                .unwrap_or_else(|| (a.3.clone(), "#38bdf8".to_string()));
            formatted_agents.push(json!({
                "id": a.0,
                "code": a.1,
                "name": a.2,
                "deptId": a.3,
                "deptName": dname,
                "color": dcolor,
                "modulePath": a.4,
                "model": a.5,
                "status": a.6,
                "tokensUsed": a.7,
                "costUsd": (a.8 * 10000.0).round() / 10000.0,
                "tasksCompleted": a.9,
                "lastHeartbeatAt": a.10,
                "lastOutput": a.11.unwrap_or_default(),
            }));
        }
    }

    let formatted_depts: Vec<Value> = depts
        .iter()
        .map(|d| {
            let agent_count = formatted_agents.iter().filter(|a| a["deptId"].as_str() == Some(&d.0)).count();
            let skill_quota = discovered.skills.iter().filter(|s| s["deptId"].as_str() == Some(&d.0)).count();
            let resource_quota = discovered.resources.iter().filter(|r| r["deptId"].as_str() == Some(&d.0)).count();
            json!({
                "id": d.0,
                "name": d.1,
                "lead": d.2,
                "color": d.3,
                "glow": d.4,
                "angleDeg": d.5,
                "domain": d.6,
                "budgetUsd": d.7,
                "spentUsd": (d.8 * 10000.0).round() / 10000.0,
                "agentCount": agent_count,
                "skillQuota": skill_quota,
                "resourceQuota": resource_quota,
            })
        })
        .collect();

    let mut tasks = Vec::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, title, dept_id, agent_id, status, requires_approval, result, tokens_used, latency_ms, created_at, updated_at FROM tasks ORDER BY created_at DESC LIMIT 60")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(json!({
                    "id": r.get::<_, String>(0)?,
                    "title": r.get::<_, String>(1)?,
                    "dept_id": r.get::<_, String>(2)?,
                    "agent_id": r.get::<_, String>(3)?,
                    "status": r.get::<_, String>(4)?,
                    "requires_approval": r.get::<_, i64>(5)?,
                    "result": r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                    "tokens_used": r.get::<_, i64>(7)?,
                    "latency_ms": r.get::<_, f64>(8)?,
                    "created_at": r.get::<_, String>(9)?,
                    "updated_at": r.get::<_, String>(10)?,
                }))
            })
            .map_err(|e| e.to_string())?;
        for r in rows.flatten() {
            tasks.push(r);
        }
    }

    let mut approvals = Vec::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, task_id, agent_id, action_summary, risk_level, status, decision_note, created_at, resolved_at FROM approvals ORDER BY created_at DESC LIMIT 40")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(json!({
                    "id": r.get::<_, String>(0)?,
                    "task_id": r.get::<_, String>(1)?,
                    "agent_id": r.get::<_, String>(2)?,
                    "action_summary": r.get::<_, String>(3)?,
                    "risk_level": r.get::<_, String>(4)?,
                    "status": r.get::<_, String>(5)?,
                    "decision_note": r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                    "created_at": r.get::<_, String>(7)?,
                    "resolved_at": r.get::<_, Option<String>>(8)?,
                }))
            })
            .map_err(|e| e.to_string())?;
        for r in rows.flatten() {
            approvals.push(r);
        }
    }

    let mut activity = Vec::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, ts, actor, event_type, message FROM activity_log ORDER BY id DESC LIMIT 50")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(json!({
                    "id": r.get::<_, i64>(0)?,
                    "ts": r.get::<_, String>(1)?,
                    "actor": r.get::<_, String>(2)?,
                    "event_type": r.get::<_, String>(3)?,
                    "message": r.get::<_, String>(4)?,
                }))
            })
            .map_err(|e| e.to_string())?;
        for r in rows.flatten() {
            activity.push(r);
        }
    }

    Ok(json!({
        "ok": true,
        "generatedAt": utc_now_iso(),
        "totals": {
            "departments": formatted_depts.len(),
            "agents": formatted_agents.len(),
            "skills": discovered.skills.len(),
            "integrations": discovered.integrations.len(),
            "mcpServers": discovered.mcp_servers.len(),
            "mcpTools": discovered.mcp_tools.len(),
            "resources": discovered.resources.len(),
        },
        "departments": formatted_depts,
        "agents": formatted_agents,
        "skills": discovered.skills,
        "integrations": discovered.integrations,
        "mcpServers": discovered.mcp_servers,
        "mcpTools": discovered.mcp_tools,
        "resources": discovered.resources,
        "tasks": tasks,
        "approvals": approvals,
        "activity": activity,
    }))
}

pub fn run_heartbeat_with_db(db_path: &Path, root: &Path, ollama_base: &str) -> Result<Value, String> {
    let discovered = get_discovered_cached(root, ollama_base, true);
    let online_integrations = discovered
        .integrations
        .iter()
        .filter(|i| i["status"].as_str() == Some("connected"))
        .count();
    let now = utc_now_iso();
    let conn = open_and_init_db(db_path)?;

    let mut blocked = HashSet::new();
    {
        let mut stmt = conn
            .prepare("SELECT agent_id FROM approvals WHERE status = 'pending'")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        for r in rows.flatten() {
            blocked.insert(r);
        }
    }

    let mut agent_ids = Vec::new();
    {
        let mut stmt = conn.prepare("SELECT id FROM agents").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        for r in rows.flatten() {
            agent_ids.push(r);
        }
    }

    for aid in &agent_ids {
        let new_status = if blocked.contains(aid) { "waiting_approval" } else { "active" };
        conn.execute(
            "UPDATE agents SET last_heartbeat_at = ?1, status = ?2 WHERE id = ?3",
            params![now, new_status, aid],
        )
        .map_err(|e| e.to_string())?;
    }

    log_activity(
        &conn,
        "heartbeat",
        "heartbeat_cycle",
        &format!(
            "Heartbeat complete: {} agents pulsed, {}/{} integrations connected, {} waiting approval",
            agent_ids.len(),
            online_integrations,
            discovered.integrations.len(),
            blocked.len()
        ),
    )?;

    Ok(json!({
        "ok": true,
        "timestamp": now,
        "agentsPulsed": agent_ids.len(),
        "onlineIntegrations": online_integrations,
    }))
}

pub async fn dispatch_task_with_db(
    db_path: &Path,
    ollama_base: &str,
    default_model: &str,
    title: &str,
    dept_id: &str,
    agent_id: Option<&str>,
    requires_approval: bool,
) -> Result<Value, String> {
    let clean_title = title.trim();
    if clean_title.is_empty() {
        return Ok(json!({ "ok": false, "error": "Task title required" }));
    }

    let now = utc_now_iso();
    let task_id = format!("task-{}", epoch_millis());

    let (resolved_agent_id, target_model) = {
        let conn = open_and_init_db(db_path)?;
        let aid = match agent_id.filter(|s| !s.trim().is_empty()) {
            Some(a) => a.to_string(),
            None => conn
                .query_row(
                    "SELECT id FROM agents WHERE dept_id = ?1 ORDER BY id LIMIT 1",
                    params![dept_id],
                    |r| r.get::<_, String>(0),
                )
                .unwrap_or_else(|_| "agent-01".to_string()),
        };

        if requires_approval {
            let app_id = format!("apr-{}", epoch_millis());
            conn.execute(
                "INSERT INTO tasks (id, title, dept_id, agent_id, status, requires_approval, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, 'waiting_approval', 1, ?5, ?6)",
                params![task_id, clean_title, dept_id, aid, now, now],
            )
            .map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO approvals (id, task_id, agent_id, action_summary, risk_level, status, created_at) VALUES (?1, ?2, ?3, ?4, 'high', 'pending', ?5)",
                params![app_id, task_id, aid, clean_title, now],
            )
            .map_err(|e| e.to_string())?;
            conn.execute("UPDATE agents SET status = 'waiting_approval' WHERE id = ?1", params![aid])
                .map_err(|e| e.to_string())?;
            log_activity(&conn, &aid, "approval_requested", &format!("Paused for approval: {}", clean_title))?;
            return Ok(json!({
                "ok": true,
                "taskId": task_id,
                "status": "waiting_approval",
                "approvalId": app_id,
            }));
        }

        let assigned_model: String = conn
            .query_row("SELECT model FROM agents WHERE id = ?1", params![aid], |r| r.get(0))
            .unwrap_or_default();
        let ollama_model = assigned_model
            .strip_prefix("ollama:")
            .filter(|s| !s.is_empty())
            .unwrap_or(default_model)
            .to_string();

        conn.execute(
            "INSERT INTO tasks (id, title, dept_id, agent_id, status, requires_approval, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, 'in_progress', 0, ?5, ?6)",
            params![task_id, clean_title, dept_id, aid, now, now],
        )
        .map_err(|e| e.to_string())?;
        conn.execute("UPDATE agents SET status = 'working' WHERE id = ?1", params![aid])
            .map_err(|e| e.to_string())?;
        log_activity(&conn, &aid, "task_started", &format!("Executing ({}): {}", ollama_model, clean_title))?;

        (aid, ollama_model)
    };

    let t0 = Instant::now();
    let chat_url = format!("{}/api/chat", ollama_base.trim_end_matches('/'));
    let prompt = format!(
        "[Agent {} | Dept {}] Execute concise action brief: {}",
        resolved_agent_id, dept_id, clean_title
    );

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|e| e.to_string())?;

    let mut fallback_chain: Vec<&str> = vec![target_model.as_str(), target_model.as_str()];
    for fb in ["gemma4:26b", "llama3.2:3b"] {
        if fb != target_model.as_str() {
            fallback_chain.push(fb);
        }
    }

    let mut final_status = "failed";
    let mut reply_text = String::from("Ollama unavailable");
    let mut tokens_est: i64 = 0;

    for model_try in fallback_chain {
        let payload = json!({
            "model": model_try,
            "messages": [
                { "role": "system", "content": "You are a specialized JARVIS Swarm agent. Respond concisely with the concrete action result." },
                { "role": "user", "content": prompt }
            ],
            "keep_alive": "-1",
            "stream": false
        });

        match client.post(&chat_url).json(&payload).send().await {
            Ok(resp) if resp.status().is_success() => match resp.json::<Value>().await {
                Ok(j) => {
                    let text = j["message"]["content"].as_str().unwrap_or("").trim().to_string();
                    let eval_tok = j["eval_count"].as_i64().unwrap_or(0);
                    let prompt_tok = j["prompt_eval_count"].as_i64().unwrap_or(0);
                    let tok = if eval_tok + prompt_tok > 0 {
                        eval_tok + prompt_tok
                    } else {
                        (text.split_whitespace().count() as i64 * 2).max(1)
                    };
                    if !text.is_empty() {
                        final_status = "done";
                        reply_text = text;
                        tokens_est = tok;
                        break;
                    }
                    reply_text = "Empty Ollama response".to_string();
                }
                Err(e) => {
                    reply_text = format!("Ollama response parse error: {}", e);
                }
            },
            Ok(resp) => {
                reply_text = format!("Ollama HTTP {}", resp.status());
            }
            Err(e) => {
                reply_text = format!("Ollama connection error: {}", e);
            }
        }
    }

    let latency_ms = ((t0.elapsed().as_secs_f64() * 1000.0) * 10.0).round() / 10.0;
    let cost_usd = ((tokens_est as f64 * 0.0000008) * 1_000_000.0).round() / 1_000_000.0;
    let done_ts = utc_now_iso();
    let result_clip: String = reply_text.chars().take(1200).collect();
    let output_clip: String = reply_text.chars().take(280).collect();

    let conn = open_and_init_db(db_path)?;
    conn.execute(
        "UPDATE tasks SET status = ?1, result = ?2, tokens_used = ?3, latency_ms = ?4, updated_at = ?5 WHERE id = ?6",
        params![final_status, result_clip, tokens_est, latency_ms, done_ts, task_id],
    )
    .map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE agents SET status = 'active', tokens_used = tokens_used + ?1, cost_usd = cost_usd + ?2, tasks_completed = tasks_completed + 1, last_heartbeat_at = ?3, last_output = ?4 WHERE id = ?5",
        params![tokens_est, cost_usd, done_ts, output_clip, resolved_agent_id],
    )
    .map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE departments SET spent_usd = spent_usd + ?1 WHERE id = ?2",
        params![cost_usd, dept_id],
    )
    .map_err(|e| e.to_string())?;
    log_activity(
        &conn,
        &resolved_agent_id,
        &format!("task_{}", final_status),
        &format!("{} ({}ms, ~{} tok)", clean_title, latency_ms, tokens_est),
    )?;

    Ok(json!({
        "ok": true,
        "taskId": task_id,
        "status": final_status,
        "reply": reply_text,
        "tokensUsed": tokens_est,
        "latencyMs": latency_ms,
        "model": target_model,
    }))
}

pub fn resolve_approval_with_db(
    db_path: &Path,
    approval_id: &str,
    decision: &str,
    note: &str,
) -> Result<Value, String> {
    let clean_dec = decision.trim().to_lowercase();
    let is_approve = clean_dec == "approve" || clean_dec == "approved";
    let new_apr_status = if is_approve { "approved" } else { "denied" };
    let new_task_status = if is_approve { "done" } else { "cancelled" };
    let now = utc_now_iso();

    let conn = open_and_init_db(db_path)?;
    let row: Result<(String, String, String), _> = conn.query_row(
        "SELECT task_id, agent_id, action_summary FROM approvals WHERE id = ?1",
        params![approval_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    );
    let Ok((task_id, agent_id, action_summary)) = row else {
        return Ok(json!({ "ok": false, "error": "Approval not found" }));
    };

    conn.execute(
        "UPDATE approvals SET status = ?1, decision_note = ?2, resolved_at = ?3 WHERE id = ?4",
        params![new_apr_status, note, now, approval_id],
    )
    .map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE tasks SET status = ?1, result = ?2, updated_at = ?3 WHERE id = ?4",
        params![new_task_status, format!("Approval {}: {}", new_apr_status, note), now, task_id],
    )
    .map_err(|e| e.to_string())?;
    conn.execute("UPDATE agents SET status = 'active' WHERE id = ?1", params![agent_id])
        .map_err(|e| e.to_string())?;
    log_activity(
        &conn,
        "human_gate",
        &format!("approval_{}", new_apr_status),
        &format!("{} ({})", action_summary, new_apr_status),
    )?;

    Ok(json!({
        "ok": true,
        "approvalId": approval_id,
        "status": new_apr_status,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("jarvis_swarm_test_{}_{}.db", name, epoch_millis()))
    }

    #[test]
    fn test_native_swarm_snapshot_and_seeding() {
        let db = temp_db("snapshot");
        let root = resolve_project_root();
        let snap = get_snapshot_with_db(&db, &root, "http://127.0.0.1:11434", true).expect("snapshot ok");
        assert_eq!(snap["ok"], true);
        assert_eq!(snap["totals"]["departments"], 11);
        assert_eq!(snap["totals"]["agents"], 33);
        assert!(snap["skills"].as_array().map(|a| !a.is_empty()).unwrap_or(false));
        assert!(snap["resources"].as_array().map(|a| !a.is_empty()).unwrap_or(false));
        let eng01 = snap["agents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["code"] == "ENG-01")
            .unwrap();
        assert_eq!(eng01["model"], "ollama:qwen3.6:35b-a3b");
        let _ = std::fs::remove_file(db);
    }

    #[test]
    fn test_native_swarm_heartbeat_and_approval_gate() {
        let db = temp_db("gate");
        let root = resolve_project_root();
        let hb = run_heartbeat_with_db(&db, &root, "http://127.0.0.1:11434").expect("heartbeat ok");
        assert_eq!(hb["ok"], true);
        assert_eq!(hb["agentsPulsed"], 33);

        let rt = tokio::runtime::Runtime::new().unwrap();
        let gate_res = rt
            .block_on(dispatch_task_with_db(
                &db,
                "http://127.0.0.1:11434",
                "qwen3.6:35b-a3b",
                "Deploy release gate",
                "engineering",
                Some("agent-01"),
                true,
            ))
            .expect("gate dispatch ok");
        assert_eq!(gate_res["status"], "waiting_approval");
        let apr_id = gate_res["approvalId"].as_str().unwrap().to_string();

        let resolved = resolve_approval_with_db(&db, &apr_id, "approve", "Verified").expect("resolve ok");
        assert_eq!(resolved["ok"], true);
        assert_eq!(resolved["status"], "approved");
        let _ = std::fs::remove_file(db);
    }
}
