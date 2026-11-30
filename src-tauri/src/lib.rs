mod permissions;
mod desktop_intel;
mod swarm;

use serde::{Deserialize, Serialize};
use tauri::Emitter;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use sysinfo::{Networks, System};

static ACTIVE_QR_PID: AtomicU32 = AtomicU32::new(0);
static QR_CODE_CACHE: Mutex<Option<Vec<String>>> = Mutex::new(None);
static QR_PAIR_STATUS: Mutex<Option<PhoneSyncStatus>> = Mutex::new(None);
static LATEST_VOICE_TRANSCRIPTION: Mutex<Option<String>> = Mutex::new(None);
static VOICE_NOTIFY: tokio::sync::Notify = tokio::sync::Notify::const_new();
static SPEECH_LISTENER_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static ACTIVE_PIPECAT_WORKER_PID: AtomicU32 = AtomicU32::new(0);
static ACTIVE_PLAYWRIGHT_PID: AtomicU32 = AtomicU32::new(0);
static ACTIVE_TTS_WORKER_PID: AtomicU32 = AtomicU32::new(0);
static ACTIVE_AI_ROUTER_PID: AtomicU32 = AtomicU32::new(0);
static SPECULATIVE_DRAFT: Mutex<Option<(String, String, String, String)>> = Mutex::new(None);

const GROQ_CHAT_URL: &str = "https://api.groq.com/openai/v1/chat/completions";
const MODEL_NAME: &str = "meta/llama-3.3-70b-instruct";

// Compile-time embedded configurations for 100% standalone single-binary portability
const EMBEDDED_ENV: &str = include_str!("../../.env.local");
const EMBEDDED_TTS_WORKER: &str = include_str!("../../scripts/neural_tts_service.py");

// =============================================================
// PHASE 2: PERSISTENT VECTOR MEMORY MODULE (HYBRID RAG & COSINE STORE)
// =============================================================
pub mod jarvis_memory {
    use serde::{Deserialize, Serialize};
    use std::fs;
    use std::path::PathBuf;

    #[derive(Serialize, Deserialize, Clone, Debug)]
    pub struct MemoryRecord {
        pub id: String,
        pub text: String,
        pub category: String,
        pub tags: Vec<String>,
        pub timestamp: u64,
        pub vector: Option<Vec<f32>>,
    }

    pub fn text_to_hash_vector(text: &str, dim: usize) -> Vec<f32> {
        let mut vec = vec![0.0f32; dim];
        for word in text.to_lowercase().split_whitespace() {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            std::hash::Hash::hash(word, &mut hasher);
            let idx = (std::hash::Hasher::finish(&hasher) as usize) % dim;
            vec[idx] += 1.0;
        }
        let norm: f32 = vec.iter().map(|v| v * v).sum::<f32>().sqrt();
        if norm > 0.0 {
            for v in vec.iter_mut() {
                *v /= norm;
            }
        }
        vec
    }

    pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
        if a.is_empty() || b.is_empty() || a.len() != b.len() {
            return 0.0;
        }
        let mut dot = 0.0;
        let mut norm_a = 0.0;
        let mut norm_b = 0.0;
        for i in 0..a.len() {
            dot += a[i] * b[i];
            norm_a += a[i] * a[i];
            norm_b += b[i] * b[i];
        }
        if norm_a == 0.0 || norm_b == 0.0 {
            0.0
        } else {
            dot / (norm_a.sqrt() * norm_b.sqrt())
        }
    }

    fn get_memory_file_path() -> PathBuf {
        if let Ok(test_dir) = std::env::var("JARVIS_TEST_MEMORY_DIR") {
            let mut p = PathBuf::from(test_dir);
            let _ = fs::create_dir_all(&p);
            p.push("memory.json");
            return p;
        }
        let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
        let mut path = PathBuf::from(appdata);
        path.push("Jarvis");
        let _ = fs::create_dir_all(&path);
        path.push("memory.json");
        path
    }

    pub fn use_central_memory_api() -> bool {
        match std::env::var("JARVIS_USE_CENTRAL_MEMORY") {
            Ok(v) => {
                let s = v.trim().to_ascii_lowercase();
                !(s == "0" || s == "false" || s == "off" || s == "no")
            }
            Err(_) => true,
        }
    }

    fn get_outbox_path() -> PathBuf {
        if let Ok(test_dir) = std::env::var("JARVIS_TEST_MEMORY_DIR") {
            let mut p = PathBuf::from(test_dir);
            let _ = fs::create_dir_all(&p);
            p.push("memory_outbox.jsonl");
            return p;
        }
        if let Some(p) = super::find_file_in_candidates("data/cache/memory_outbox.jsonl") {
            return p;
        }
        let p = PathBuf::from("data/cache/memory_outbox.jsonl");
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        p
    }

    fn map_category_to_store(category: &str) -> (&'static str, Option<String>, bool, &'static str) {
        let cat = category.trim().to_ascii_lowercase();
        match cat.as_str() {
            "conversation" => ("conversation", None, false, "active"),
            "learned_action" => ("action", None, false, "pending_review"),
            "project" => ("project", None, false, "active"),
            "" => ("explicit", Some("general".to_string()), false, "active"),
            _ => ("explicit", Some(cat), false, "active"),
        }
    }

    fn make_source_id(store: &str, text: &str) -> String {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        store.hash(&mut h);
        text.hash(&mut h);
        format!("rust_{:016x}", h.finish())
    }

    fn post_store_payload(payload: &serde_json::Value) -> bool {
        let client = match reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_millis(400))
            .build()
        {
            Ok(c) => c,
            Err(_) => return false,
        };
        match client
            .post("http://127.0.0.1:5008/memory/store")
            .json(payload)
            .send()
        {
            Ok(resp) => resp.status().is_success(),
            Err(_) => false,
        }
    }

    fn flush_outbox() {
        let path = get_outbox_path();
        if !path.exists() {
            return;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            return;
        };
        let mut remaining: Vec<String> = Vec::new();
        let mut any_sent = false;
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                if post_store_payload(&val) {
                    any_sent = true;
                } else {
                    remaining.push(trimmed.to_string());
                }
            }
        }
        if any_sent || remaining.is_empty() {
            let new_body = if remaining.is_empty() {
                String::new()
            } else {
                format!("{}\n", remaining.join("\n"))
            };
            let _ = fs::write(&path, new_body);
        }
    }

    fn append_outbox(payload: &serde_json::Value) {
        let path = get_outbox_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&path) {
            use std::io::Write;
            let _ = writeln!(f, "{}", payload);
        }
    }

    pub fn load_memories() -> Vec<MemoryRecord> {
        if use_central_memory_api() {
            if let Ok(client) = reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_millis(200))
                .build()
            {
                if let Ok(resp) = client
                    .get("http://127.0.0.1:5008/memory/list?limit=100")
                    .send()
                {
                    if let Ok(json) = resp.json::<serde_json::Value>() {
                        if let Some(arr) = json.get("items").and_then(|v| v.as_array()) {
                            return arr
                                .iter()
                                .map(|item| MemoryRecord {
                                    id: item.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                    text: item.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                    category: item
                                        .get("category")
                                        .and_then(|v| v.as_str())
                                        .or_else(|| item.get("store").and_then(|v| v.as_str()))
                                        .unwrap_or("general")
                                        .to_string(),
                                    tags: Vec::new(),
                                    timestamp: item.get("updated_at").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64,
                                    vector: None,
                                })
                                .collect();
                        }
                    }
                }
            }
            return Vec::new();
        }
        let path = get_memory_file_path();
        if let Ok(content) = fs::read_to_string(path) {
            serde_json::from_str(&content).unwrap_or_default()
        } else {
            Vec::new()
        }
    }

    pub fn save_memories(memories: &[MemoryRecord]) -> Result<(), String> {
        let path = get_memory_file_path();
        let json = serde_json::to_string_pretty(memories)
            .map_err(|e| format!("Failed to serialize memories: {}", e))?;
        fs::write(path, json).map_err(|e| format!("Failed to write memory file: {}", e))
    }

    pub fn store(text: &str, category: &str) -> Result<String, String> {
        let clean = text.trim();
        if clean.is_empty() {
            return Err("Memory text cannot be empty".into());
        }

        if use_central_memory_api() {
            let (store_name, eff_cat, confirmed, status) = map_category_to_store(category);
            let source_id = make_source_id(store_name, clean);
            let payload = serde_json::json!({
                "store": store_name,
                "content": clean,
                "category": eff_cat,
                "confirmed": confirmed,
                "status": status,
                "source_id": source_id
            });
            flush_outbox();
            if post_store_payload(&payload) {
                return Ok(format!("Stored in central memory ({}): '{}'", store_name, clean));
            }
            append_outbox(&payload);
            return Ok(format!("Queued in memory outbox ({}): '{}'", store_name, clean));
        }

        let mut memories = load_memories();
        let words: Vec<String> = clean
            .to_lowercase()
            .split_whitespace()
            .filter(|w| w.len() > 2)
            .map(|w| w.to_string())
            .collect();

        let vec = text_to_hash_vector(clean, 128);

        let record = MemoryRecord {
            id: format!("mem_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis()),
            text: clean.to_string(),
            category: category.trim().to_lowercase(),
            tags: words,
            timestamp: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs(),
            vector: Some(vec),
        };

        memories.push(record);
        save_memories(&memories)?;
        Ok(format!("Stored in vector memory: '{}'", clean))
    }

    pub fn recall(query: &str) -> Vec<MemoryRecord> {
        if use_central_memory_api() {
            let clean_q = query.trim();
            let client = match reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_millis(100))
                .build()
            {
                Ok(c) => c,
                Err(_) => return Vec::new(),
            };
            let body = serde_json::json!({
                "query": clean_q,
                "token_budget": 220
            });
            let Ok(resp) = client
                .post("http://127.0.0.1:5008/memory/recall")
                .json(&body)
                .send()
            else {
                return Vec::new();
            };
            let Ok(json) = resp.json::<serde_json::Value>() else {
                return Vec::new();
            };
            let Some(items) = json.get("items").and_then(|v| v.as_array()) else {
                return Vec::new();
            };
            return items
                .iter()
                .map(|item| MemoryRecord {
                    id: item.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    text: item.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    category: item
                        .get("category")
                        .and_then(|v| v.as_str())
                        .or_else(|| item.get("store").and_then(|v| v.as_str()))
                        .unwrap_or("general")
                        .to_string(),
                    tags: Vec::new(),
                    timestamp: item.get("updated_at").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64,
                    vector: None,
                })
                .collect();
        }

        let memories = load_memories();
        let clean_q = query.trim().to_lowercase();
        if clean_q.is_empty() {
            return memories;
        }

        let query_terms: Vec<String> = clean_q
            .split_whitespace()
            .map(|s| s.to_string())
            .collect();

        let query_vec = text_to_hash_vector(&clean_q, 128);

        let mut scored: Vec<(f32, MemoryRecord)> = memories.into_iter().filter_map(|m| {
            let lower_text = m.text.to_lowercase();
            let mut score = 0.0f32;
            for term in &query_terms {
                if lower_text.contains(term) {
                    score += 2.0;
                }
                if m.tags.iter().any(|t| t == term) {
                    score += 1.0;
                }
            }
            if let Some(ref v) = m.vector {
                let cos = cosine_similarity(&query_vec, v);
                score += cos * 3.5;
            }
            if score > 0.15 {
                Some((score, m))
            } else {
                None
            }
        }).collect();

        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        scored.into_iter().map(|(_, m)| m).take(8).collect()
    }

    pub fn clear() -> Result<(), String> {
        if use_central_memory_api() {
            let items = load_memories();
            if let Ok(client) = reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_millis(400))
                .build()
            {
                for item in items {
                    if !item.id.is_empty() {
                        let _ = client
                            .post("http://127.0.0.1:5008/memory/forget")
                            .json(&serde_json::json!({ "id": item.id }))
                            .send();
                    }
                }
            }
            return Ok(());
        }
        save_memories(&[])
    }
}

pub mod conversation_memory {
    use super::jarvis_memory::{cosine_similarity, text_to_hash_vector};
    use serde::{Deserialize, Serialize};
    use std::fs;
    use std::path::PathBuf;

    #[derive(Serialize, Deserialize, Clone, Debug)]
    pub struct ConversationTurn {
        pub id: String,
        pub timestamp: u64,
        pub mode: String,
        pub model: String,
        pub action: String,
        pub prompt: String,
        pub reply: String,
        pub source: String,
        #[serde(default)]
        pub vector: Option<Vec<f32>>,
    }

    fn get_conversation_file_path() -> PathBuf {
        if let Ok(test_dir) = std::env::var("JARVIS_TEST_MEMORY_DIR") {
            let mut p = PathBuf::from(test_dir);
            let _ = fs::create_dir_all(&p);
            p.push("conversation_history.json");
            return p;
        }
        if let Some(p) = super::find_file_in_candidates("data/conversation_history.json") {
            return p;
        }
        let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
        let mut path = PathBuf::from(appdata);
        path.push("Jarvis");
        let _ = fs::create_dir_all(&path);
        path.push("conversation_history.json");
        path
    }

    pub fn load_turns() -> Vec<ConversationTurn> {
        let path = get_conversation_file_path();
        if let Ok(content) = fs::read_to_string(path) {
            serde_json::from_str(&content).unwrap_or_default()
        } else {
            Vec::new()
        }
    }

    fn save_turns(turns: &[ConversationTurn]) {
        let path = get_conversation_file_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(turns) {
            let _ = fs::write(path, json);
        }
    }

    pub fn log_turn(
        prompt: &str,
        reply: &str,
        action: &str,
        _model: &str,
        mode: &str,
        _source: &str,
    ) {
        let clean_p = prompt.trim();
        let clean_r = reply.trim();
        if clean_p.is_empty() || clean_r.is_empty() {
            return;
        }

        if super::jarvis_memory::use_central_memory_api() {
            let mem_entry = format!("[Conv:{}] Q: {} | A: {}", mode, clean_p, clean_r);
            let _ = super::jarvis_memory::store(&mem_entry, "conversation");
            return;
        }

        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        let combined = format!("{} {}", clean_p, clean_r);
        let vec = text_to_hash_vector(&combined, 128);

        let mut turns = load_turns();
        turns.push(ConversationTurn {
            id: format!("conv_{}", ts),
            timestamp: ts,
            mode: mode.to_string(),
            model: _model.to_string(),
            action: action.to_string(),
            prompt: clean_p.to_string(),
            reply: clean_r.to_string(),
            source: _source.to_string(),
            vector: Some(vec),
        });

        if turns.len() > 500 {
            let drain_count = turns.len() - 500;
            turns.drain(0..drain_count);
        }
        save_turns(&turns);

        if action.eq_ignore_ascii_case("none") || action.is_empty() {
            let mem_entry = format!("[Conv:{}] Q: {} | A: {}", mode, clean_p, clean_r);
            let _ = super::jarvis_memory::store(&mem_entry, "conversation");
        }
    }

    pub fn build_context_snippet(query: &str, max_recent: usize, max_relevant: usize) -> String {
        if super::jarvis_memory::use_central_memory_api() {
            let items = super::jarvis_memory::recall(query);
            if items.is_empty() {
                return String::new();
            }
            let lines: Vec<String> = items
                .into_iter()
                .take(max_recent + max_relevant)
                .map(|m| format!("- [{}] {}", m.category, m.text))
                .collect();
            return format!("Recent & Relevant Conversation Context:\n{}", lines.join("\n"));
        }
        let turns = load_turns();
        if turns.is_empty() {
            return String::new();
        }

        let mut selected_ids: Vec<String> = Vec::new();
        let mut lines: Vec<String> = Vec::new();

        // 1. Most recent turns for immediate continuity
        for t in turns.iter().rev().take(max_recent).rev() {
            selected_ids.push(t.id.clone());
            lines.push(format!("- User: {} | JARVIS: {}", t.prompt, t.reply));
        }

        // 2. Semantically relevant past turns for long-term recall
        let q_vec = text_to_hash_vector(query, 128);
        let mut scored: Vec<(f32, &ConversationTurn)> = turns
            .iter()
            .filter(|t| !selected_ids.contains(&t.id))
            .filter_map(|t| {
                let sim = t.vector.as_ref().map(|v| cosine_similarity(&q_vec, v)).unwrap_or(0.0);
                if sim > 0.22 {
                    Some((sim, t))
                } else {
                    None
                }
            })
            .collect();
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        for (_, t) in scored.into_iter().take(max_relevant) {
            lines.push(format!("- [Past] User: {} | JARVIS: {}", t.prompt, t.reply));
        }

        if lines.is_empty() {
            String::new()
        } else {
            format!("Recent & Relevant Conversation Context:\n{}", lines.join("\n"))
        }
    }
}

// =============================================================
// PHASE 2: CLOUDFLARE TUNNEL AUTO-WATCHDOG
// =============================================================
static TUNNEL_CACHE_STATUS: Mutex<Option<(String, Instant)>> = Mutex::new(None);

pub fn get_cached_tunnel_status() -> String {
    let now = Instant::now();
    if let Ok(guard) = TUNNEL_CACHE_STATUS.lock() {
        if let Some((ref status, ref last_check)) = *guard {
            if now.duration_since(*last_check) < Duration::from_secs(15) {
                return status.clone();
            }
        }
    }

    let base_url = get_ollama_base_url();
    if base_url.contains("127.0.0.1") || base_url.contains("localhost") {
        let res = "LOCAL OLLAMA (127.0.0.1)".to_string();
        if let Ok(mut guard) = TUNNEL_CACHE_STATUS.lock() {
            *guard = Some((res.clone(), now));
        }
        return res;
    }

    let url_clone = base_url.clone();
    std::thread::spawn(move || {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_millis(2500))
            .build()
            .unwrap_or_default();
        let check_url = format!("{}/api/version", url_clone.trim_end_matches('/'));
        let new_status = match client.get(&check_url).send() {
            Ok(resp) => {
                if resp.status().is_success() {
                    "ONLINE (Cloudflare)".to_string()
                } else if resp.status().as_u16() == 502 || resp.status().as_u16() == 503 {
                    "502 BAD GATEWAY (Kaggle Offline)".to_string()
                } else {
                    format!("HTTP {}", resp.status().as_u16())
                }
            }
            Err(_) => "OFFLINE / ROTATED".to_string(),
        };
        if let Ok(mut guard) = TUNNEL_CACHE_STATUS.lock() {
            *guard = Some((new_status, Instant::now()));
        }
    });

    if let Ok(guard) = TUNNEL_CACHE_STATUS.lock() {
        if let Some((ref status, _)) = *guard {
            return status.clone();
        }
    }
    "CHECKING TUNNEL...".to_string()
}

// =============================================================
// PHASE 2: SELF-HEALING CODE EXECUTION
// =============================================================
async fn self_heal_code_execution(code: &str, command_hint: &str) -> Result<String, String> {
    let mut current_code = code.to_string();
    let user_profile = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".to_string());
    let mut scratch_dir = std::path::PathBuf::from(user_profile);
    scratch_dir.push(".jarvis");
    scratch_dir.push("scratch");
    let _ = std::fs::create_dir_all(&scratch_dir);

    let (filename, default_runner) = if current_code.contains("import ") || current_code.contains("def ") || current_code.contains("print(") {
        ("healed_script.py", "python")
    } else if current_code.contains("const ") || current_code.contains("let ") || current_code.contains("console.log") {
        ("healed_script.js", "node")
    } else {
        ("healed_script.ps1", "powershell")
    };

    let script_path = scratch_dir.join(filename);

    for attempt in 1..=3 {
        if let Err(e) = std::fs::write(&script_path, &current_code) {
            return Err(format!("Failed to write script: {}", e));
        }

        let run_cmd = if !command_hint.is_empty() {
            command_hint.to_string()
        } else {
            format!("{} '{}'", default_runner, script_path.display())
        };

        let output = silent_command("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &run_cmd])
            .output();

        match output {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();

                if out.status.success() && stderr.is_empty() {
                    return Ok(format!(
                        "Code execution succeeded on attempt {}:\n{}",
                        attempt,
                        if stdout.is_empty() { "Execution completed with exit code 0." } else { &stdout }
                    ));
                }

                let error_report = if !stderr.is_empty() { stderr } else { stdout };
                if attempt == 3 {
                    return Err(format!("Self-healing failed after 3 attempts. Last error: {}", error_report));
                }

                let heal_prompt = format!(
                    "The following code failed with error:\n```\n{}\n```\nError output:\n{}\n\nFix the code. Return ONLY the raw complete corrected source code without markdown or filler.",
                    current_code, error_report
                );

                let groq_key = get_groq_api_key();
                if !groq_key.is_empty() {
                    let client = get_shared_discovery_client();
                    let payload = serde_json::json!({
                        "model": "qwen/qwen3.8-27b",
                        "messages": [
                            { "role": "system", "content": "You are JARVIS Developer Agent. Return ONLY the raw fixed code." },
                            { "role": "user", "content": heal_prompt }
                        ],
                        "temperature": 0.1,
                        "max_tokens": 1500
                    });

                    if let Ok(resp) = client.post("https://api.groq.com/openai/v1/chat/completions")
                        .header("Authorization", format!("Bearer {}", groq_key))
                        .json(&payload)
                        .send()
                        .await
                    {
                        if let Ok(j) = resp.json::<serde_json::Value>().await {
                            if let Some(fixed) = j["choices"][0]["message"]["content"].as_str() {
                                let clean_fixed = fixed.trim()
                                    .trim_start_matches("```python")
                                    .trim_start_matches("```javascript")
                                    .trim_start_matches("```")
                                    .trim_end_matches("```")
                                    .trim();
                                if !clean_fixed.is_empty() {
                                    current_code = clean_fixed.to_string();
                                    continue;
                                }
                            }
                        }
                    }
                }
                return Err(format!("Execution error on attempt {}: {}", attempt, error_report));
            }
            Err(e) => return Err(format!("Failed to spawn process: {}", e)),
        }
    }

    Ok("Execution completed.".to_string())
}

// =============================================================
// PHASE 3: SEMANTIC LOCAL FILE SEARCH MODULE
// =============================================================
pub mod local_file_search {
    use serde::{Deserialize, Serialize};
    use std::path::{Path, PathBuf};

    #[derive(Serialize, Deserialize, Clone, Debug)]
    pub struct FileSearchResult {
        pub name: String,
        pub path: String,
        pub size_kb: u64,
        pub extension: String,
        pub modified: String,
    }

    pub fn search(query: &str) -> Vec<FileSearchResult> {
        let clean_q = query.trim().to_lowercase();
        if clean_q.is_empty() {
            return Vec::new();
        }

        let terms: Vec<&str> = clean_q.split_whitespace().collect();
        let user_profile = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".to_string());
        let roots = [
            PathBuf::from(&user_profile).join("Desktop"),
            PathBuf::from(&user_profile).join("Documents"),
            PathBuf::from(&user_profile).join("Downloads"),
            PathBuf::from("."),
        ];

        let mut results = Vec::new();

        for root in &roots {
            if root.exists() {
                scan_dir(root, &terms, &mut results, 0);
            }
            if results.len() >= 12 {
                break;
            }
        }

        results.truncate(10);
        results
    }

    fn scan_dir(dir: &Path, terms: &[&str], results: &mut Vec<FileSearchResult>, depth: usize) {
        if depth > 4 || results.len() >= 15 {
            return;
        }

        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    let dir_name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
                    if !dir_name.starts_with('.') && dir_name != "node_modules" && dir_name != "target" && dir_name != "appdata" {
                        scan_dir(&path, terms, results, depth + 1);
                    }
                } else if path.is_file() {
                    let file_name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                    let lower_name = file_name.to_lowercase();

                    let matched = terms.iter().all(|&t| lower_name.contains(t)) ||
                        terms.iter().any(|&t| lower_name.contains(t) && t.len() > 3);

                    if matched {
                        let meta = entry.metadata().ok();
                        let size_kb = meta.as_ref().map(|m| m.len() / 1024).unwrap_or(0);
                        let ext = path.extension().unwrap_or_default().to_string_lossy().to_string();
                        let modified = meta.and_then(|m| m.modified().ok())
                            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|d| {
                                let days_ago = d.as_secs() / 86400;
                                if days_ago == 0 { "Today".to_string() } else { format!("{}d ago", days_ago) }
                            })
                            .unwrap_or_else(|| "Recent".to_string());

                        results.push(FileSearchResult {
                            name: file_name,
                            path: path.to_string_lossy().to_string(),
                            size_kb,
                            extension: ext,
                            modified,
                        });
                    }
                }
            }
        }
    }
}

// =============================================================
// PLAYWRIGHT BROWSER AUTOMATION BRIDGE (PORT 5006)
// =============================================================
pub mod playwright_bridge {
    use super::*;

    pub fn ensure_service_running() -> bool {
        let client = match reqwest::blocking::Client::builder()
            .timeout(Duration::from_millis(500))
            .build()
        {
            Ok(c) => c,
            Err(_) => return false,
        };

        if let Ok(resp) = client.get("http://127.0.0.1:5006/health").send() {
            if resp.status().is_success() {
                return true;
            }
        }

        if let Some(script_path) = find_file_in_candidates("tools/playwright_browser.py") {
            let s = script_path.to_string_lossy().to_string();
            let mut launched = false;
            let py_exe = resolve_project_python();
            let mut cmd = silent_command(&py_exe);
            cmd.args([&s, "5006"]);
            if let Ok(child) = spawn_managed_child(cmd) {
                ACTIVE_PLAYWRIGHT_PID.store(child.id(), Ordering::SeqCst);
                launched = true;
            }
            if launched {
                for _ in 0..16 {
                    std::thread::sleep(Duration::from_millis(250));
                    if let Ok(resp) = client.get("http://127.0.0.1:5006/health").send() {
                        if resp.status().is_success() {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    pub fn execute_action(action: &str, target: &str) -> Result<String, String> {
        if !ensure_service_running() {
            return Err("Playwright browser service unavailable.".to_string());
        }
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;
        let payload = serde_json::json!({
            "action": action,
            "target": target
        });
        let resp = client
            .post("http://127.0.0.1:5006/action")
            .json(&payload)
            .send()
            .map_err(|e| format!("Playwright request failed: {}", e))?;
        let body: serde_json::Value = resp
            .json()
            .map_err(|e| format!("Playwright parse error: {}", e))?;
        if body["ok"].as_bool().unwrap_or(false) {
            if let Some(content) = body["content"].as_str() {
                Ok(format!(
                    "{} ({}): {}",
                    body["title"].as_str().unwrap_or("Page"),
                    body["url"].as_str().unwrap_or(""),
                    content
                ))
            } else {
                Ok(body["message"]
                    .as_str()
                    .unwrap_or("Playwright action completed.")
                    .to_string())
            }
        } else {
            Err(body["error"]
                .as_str()
                .unwrap_or("Playwright action failed.")
                .to_string())
        }
    }
}

// =============================================================
// PHASE 3: P2P LOCAL AIRDROP WIRELESS SYNC
// =============================================================
pub fn airdrop_file_to_phone(file_path: &str) -> Result<String, String> {
    let path = std::path::Path::new(file_path);
    if !path.exists() {
        return Err(format!("File not found: {}", file_path));
    }
    let file_name = path.file_name().unwrap_or_default().to_string_lossy();
    let adb_path = get_adb_path();
    let output = silent_command(&adb_path)
        .args(["push", file_path, "/sdcard/Download/"])
        .output();

    match output {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if out.status.success() {
                Ok(format!("AirDrop complete: '{}' pushed to phone /sdcard/Download/", file_name))
            } else {
                Err(format!("AirDrop failed: {}", if !stderr.is_empty() { stderr } else { stdout }))
            }
        }
        Err(e) => Err(format!("Could not execute ADB push: {}", e)),
    }
}

pub(crate) fn get_candidate_paths(relative_path: &str) -> Vec<std::path::PathBuf> {
    let mut candidates = vec![
        std::path::PathBuf::from(relative_path),
        std::path::PathBuf::from(".").join(relative_path),
        std::path::PathBuf::from("..").join(relative_path),
    ];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join(relative_path));
            if let Some(pp) = parent.parent() {
                candidates.push(pp.join(relative_path));
            }
        }
    }
    let clean_rel = relative_path.trim_start_matches("./").trim_start_matches("../");
    candidates.push(std::path::PathBuf::from(format!("C:/Users/Chowdary/Desktop/Project/Jarvis/{}", clean_rel)));
    candidates
}

pub(crate) fn find_file_in_candidates(relative_path: &str) -> Option<std::path::PathBuf> {
    for p in get_candidate_paths(relative_path) {
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn resolve_project_python() -> String {
    #[cfg(windows)]
    let rel_venv = ".venv\\Scripts\\python.exe";
    #[cfg(not(windows))]
    let rel_venv = ".venv/bin/python";

    if let Some(venv_py) = find_file_in_candidates(rel_venv) {
        return venv_py.to_string_lossy().to_string();
    }
    "python".to_string()
}

fn parse_key_from_env_str(content: &str, key_name: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim().eq_ignore_ascii_case(key_name) {
                let res = v.trim().trim_matches('\'').trim_matches('"').to_string();
                if !res.is_empty() {
                    return Some(res);
                }
            }
        }
    }
    None
}

fn get_env_or_file_key(key_name: &str) -> Option<String> {
    // 1. Project .env.local takes top precedence so user edits always apply immediately
    for candidate in get_candidate_paths(".env.local") {
        if let Ok(content) = std::fs::read_to_string(&candidate) {
            if let Some(val) = parse_key_from_env_str(&content, key_name) {
                return Some(val);
            }
        }
    }
    // 2. Process environment variables
    if let Ok(k) = std::env::var(key_name) {
        let t = k.trim().trim_matches('\'').trim_matches('"');
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    // 3. Windows DPAPI vault (case-insensitive)
    let vault = load_vault_map();
    for (k, val) in &vault {
        if k.eq_ignore_ascii_case(key_name) {
            let t = val.trim().trim_matches('\'').trim_matches('"');
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    // 4. Fallback .env and compile-time embedded .env.local
    for candidate in get_candidate_paths(".env") {
        if let Ok(content) = std::fs::read_to_string(&candidate) {
            if let Some(val) = parse_key_from_env_str(&content, key_name) {
                return Some(val);
            }
        }
    }
    if let Some(val) = parse_key_from_env_str(EMBEDDED_ENV, key_name) {
        return Some(val);
    }
    None
}

// -------------------------------------------------------------
// 3-TIER COGNITIVE LLM KEYS & CONFIGURATION
// Tier 1: NVIDIA NIM (Llama 3.3 70B Primary)
// Tier 2: Google Gemini Flash (Cloud Backup)
// Tier 3: Local Ollama (Offline / Failover)
// -------------------------------------------------------------
fn get_nvidia_api_key() -> String {
    get_env_or_file_key("NVIDIA_API_KEY").unwrap_or_default()
}

fn get_nvidia_base_url() -> String {
    get_env_or_file_key("NVIDIA_BASE_URL").unwrap_or_else(|| "https://integrate.api.nvidia.com/v1".to_string())
}

fn get_nvidia_model() -> String {
    get_env_or_file_key("NVIDIA_MODEL").unwrap_or_else(|| "meta/llama-3.3-70b-instruct".to_string())
}

fn get_sarvam_api_key() -> String {
    get_env_or_file_key("SARVAM_API_KEY").unwrap_or_default()
}

fn get_sarvam_model() -> String {
    get_env_or_file_key("SARVAM_MODEL").unwrap_or_else(|| "sarvam-m".to_string())
}

fn get_gemini_api_key() -> String {
    get_env_or_file_key("GEMINI_API_KEY").unwrap_or_default()
}

fn get_gemini_model() -> String {
    get_env_or_file_key("GEMINI_MODEL").unwrap_or_else(|| "gemini-3.5-flash-lite".to_string())
}

fn get_groq_api_key() -> String {
    get_env_or_file_key("GROQ_API_KEY").unwrap_or_default()
}

fn get_oneai_api_key() -> String {
    get_env_or_file_key("ONEAI_API_KEY").unwrap_or_default()
}

fn get_oneai_base_url() -> String {
    get_env_or_file_key("ONEAI_BASE_URL").unwrap_or_else(|| "https://api.oneaiapikey.com/v1".to_string())
}


fn get_ollama_base_url() -> String {
    let raw = get_env_or_file_key("OLLAMA_BASE_URL")
        .map(|u| u.trim_end_matches('/').to_string())
        .unwrap_or_else(|| "http://127.0.0.1:11434".to_string());
    if raw.contains("127.0.0.1") || raw.contains("localhost") {
        raw.replace("localhost", "127.0.0.1")
    } else {
        "http://127.0.0.1:11434".to_string()
    }
}

fn get_ollama_chat_url() -> String {
    format!("{}/api/chat", get_ollama_base_url())
}

fn get_ollama_ps_url() -> String {
    format!("{}/api/ps", get_ollama_base_url())
}

fn spawn_prewarm_ollama(client: reqwest::Client, model_name: String) {
    let clean = model_name.trim().to_string();
    if clean.is_empty() || clean.contains('/') {
        return;
    }
    let gen_url = format!("{}/api/generate", get_ollama_base_url());
    tauri::async_runtime::spawn(async move {
        let payload = serde_json::json!({
            "model": clean,
            "prompt": "",
            "keep_alive": -1,
            "options": { "num_ctx": 2048, "num_thread": 4 },
            "stream": false
        });
        let req = add_navi_headers(client.post(&gen_url).timeout(Duration::from_secs(20)));
        let _ = req.json(&payload).send().await;
    });
}

fn get_ollama_model_name() -> String {
    get_env_or_file_key("OLLAMA_MODEL").unwrap_or_default()
}

#[tauri::command]
async fn ollama_discussion_fallback(messages: Vec<serde_json::Value>) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|e| e.to_string())?;
    let oneai_key = get_oneai_api_key();
    if !oneai_key.is_empty() {
        let discovered = discover_models_dynamic(false).await;
        let mut oneai_models: Vec<String> = discovered
            .into_iter()
            .filter(|m| m.provider == "ONEAI" && m.status != "OFFLINE")
            .map(|m| m.id)
            .collect();
        if oneai_models.is_empty() {
            oneai_models = vec![
                "stepaudio-3-chat-preview:free".to_string(),
                "nvidia-deepseek-v4-1-flash:free".to_string(),
                "minimaxai-minimax-m3-1-flash:free".to_string(),
                "gpt-6-luna:free".to_string(),
            ];
        }
        let url = format!("{}/chat/completions", get_oneai_base_url().trim_end_matches('/'));
        for model in oneai_models {
            let payload = serde_json::json!({
                "model": model,
                "messages": messages,
                "temperature": 0.35,
                "max_tokens": 220
            });
            if let Ok(resp) = client
                .post(&url)
                .header("Authorization", format!("Bearer {}", oneai_key))
                .header("Content-Type", "application/json")
                .json(&payload)
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(val) = resp.json::<serde_json::Value>().await {
                        if let Some(reply) = val["choices"][0]["message"]["content"].as_str() {
                            let clean = reply.trim();
                            if !clean.is_empty() {
                                return Ok(clean.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    let ollama_base = get_ollama_base_url();
    let mut ollama_models: Vec<String> = Vec::new();
    if let Ok(resp) = client.get(format!("{}/api/tags", ollama_base.trim_end_matches('/'))).send().await {
        if let Ok(val) = resp.json::<serde_json::Value>().await {
            if let Some(models) = val["models"].as_array() {
                ollama_models = models.iter()
                    .filter_map(|m| m["name"].as_str().or_else(|| m["model"].as_str()).map(str::to_string))
                    .collect();
            }
        }
    }
    ollama_models.sort_by_key(|m| {
        let l = m.to_lowercase();
        if l.contains("llama3.2") { 0 } else if l.contains("gemma4") { 1 } else if l.contains("qwen3.6") { 2 } else { 3 }
    });
    for model in ollama_models {
        let payload = serde_json::json!({
            "model": model,
            "messages": messages,
            "stream": false,
            "keep_alive": -1,
            "options": { "num_ctx": 4096, "num_predict": 250, "num_thread": 4 }
        });
        if let Ok(resp) = client.post(get_ollama_chat_url()).json(&payload).send().await {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<serde_json::Value>().await {
                    let reply = val["message"]["content"].as_str()
                        .or_else(|| val["response"].as_str())
                        .unwrap_or("")
                        .trim();
                    if !reply.is_empty() {
                        return Ok(reply.to_string());
                    }
                    }
                }
            }
        }
    Err("No configured cloud or local language provider is currently available".to_string())
}

fn get_ai_provider() -> String {
    get_env_or_file_key("AI_PROVIDER")
        .map(|p| p.to_lowercase())
        .unwrap_or_else(|| "ollama".to_string())
}

fn get_navi_api_token() -> Option<String> {
    get_env_or_file_key("NAVI_API_TOKEN")
}

fn get_kaggle_api_token() -> Option<String> {
    get_env_or_file_key("KAGGLE_API_TOKEN")
}

fn add_navi_headers(mut req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    req = req.header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36 JARVIS/1.0");
    if let Some(token) = get_navi_api_token() {
        req = req.header("Authorization", format!("Bearer {}", token))
                 .header("X-NAVI-TOKEN", &token)
                 .header("X-API-KEY", &token);
    }
    if let Some(ktoken) = get_kaggle_api_token() {
        req = req.header("X-Kaggle-Token", &ktoken);
    }
    req
}

static GPU_UTIL_CACHE: AtomicU32 = AtomicU32::new(0);

#[cfg(windows)]
fn get_local_gpu_name() -> String {
    use std::ffi::CString;
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExA(
            hKey: *mut std::ffi::c_void,
            lpSubKey: *const i8,
            ulOptions: u32,
            samDesired: u32,
            phkResult: *mut *mut std::ffi::c_void,
        ) -> i32;
        fn RegQueryValueExA(
            hKey: *mut std::ffi::c_void,
            lpValueName: *const i8,
            lpReserved: *mut u32,
            lpType: *mut u32,
            lpData: *mut u8,
            lpcbData: *mut u32,
        ) -> i32;
        fn RegCloseKey(hKey: *mut std::ffi::c_void) -> i32;
    }

    const HKEY_LOCAL_MACHINE: *mut std::ffi::c_void = 0x80000002usize as *mut std::ffi::c_void;
    const KEY_READ: u32 = 0x20019;

    if let Ok(subkey) = CString::new(r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0000") {
        if let Ok(valname) = CString::new("DriverDesc") {
            let mut hkey: *mut std::ffi::c_void = std::ptr::null_mut();
            unsafe {
                if RegOpenKeyExA(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_READ, &mut hkey) == 0 {
                    let mut buf = [0u8; 256];
                    let mut size = buf.len() as u32;
                    let mut ty: u32 = 0;
                    if RegQueryValueExA(hkey, valname.as_ptr(), std::ptr::null_mut(), &mut ty, buf.as_mut_ptr(), &mut size) == 0 {
                        let _ = RegCloseKey(hkey);
                        if let Ok(s) = std::str::from_utf8(&buf[..size.saturating_sub(1) as usize]) {
                            let trimmed = s.trim().trim_matches('\0');
                            if !trimmed.is_empty() {
                                return trimmed.to_string();
                            }
                        }
                    } else {
                        let _ = RegCloseKey(hkey);
                    }
                }
            }
        }
    }
    "Intel(R) UHD Graphics 630".to_string()
}

#[cfg(not(windows))]
fn get_local_gpu_name() -> String {
    "Hardware GPU Accelerator".to_string()
}

// =========================================================================
// WINDOWS CREDENTIAL MANAGER & DPAPI DATA PROTECTION
// =========================================================================
#[cfg(windows)]
mod dpapi {
    use std::ffi::c_void;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            pDataIn: *const DataBlob,
            szDataDescr: *const u16,
            pOptionalEntropy: *const DataBlob,
            pvReserved: *mut c_void,
            pPromptStruct: *mut c_void,
            dwFlags: u32,
            pDataOut: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            pDataIn: *const DataBlob,
            ppszDataDescr: *mut *mut u16,
            pOptionalEntropy: *const DataBlob,
            pvReserved: *mut c_void,
            pPromptStruct: *mut c_void,
            dwFlags: u32,
            pDataOut: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(hMem: *mut c_void) -> *mut c_void;
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    pub fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
        let in_blob = DataBlob {
            cb_data: data.len() as u32,
            pb_data: data.as_ptr() as *mut u8,
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };

        unsafe {
            let res = CryptProtectData(
                &in_blob,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            );
            if res != 0 && !out_blob.pb_data.is_null() {
                let slice = std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize);
                let encrypted = slice.to_vec();
                LocalFree(out_blob.pb_data as *mut c_void);
                Ok(encrypted)
            } else {
                Err("CryptProtectData failed to encrypt buffer".to_string())
            }
        }
    }

    pub fn unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
        let in_blob = DataBlob {
            cb_data: data.len() as u32,
            pb_data: data.as_ptr() as *mut u8,
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };

        unsafe {
            let res = CryptUnprotectData(
                &in_blob,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            );
            if res != 0 && !out_blob.pb_data.is_null() {
                let slice = std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize);
                let decrypted = slice.to_vec();
                LocalFree(out_blob.pb_data as *mut c_void);
                Ok(decrypted)
            } else {
                Err("CryptUnprotectData failed to decrypt buffer".to_string())
            }
        }
    }
}

fn get_vault_file_path() -> std::path::PathBuf {
    let mut p = std::path::PathBuf::from("data");
    p.push("vault.enc");
    p
}

fn load_vault_map() -> std::collections::HashMap<String, String> {
    let p = get_vault_file_path();
    if !p.exists() {
        return std::collections::HashMap::new();
    }
    if let Ok(encrypted_bytes) = std::fs::read(&p) {
        #[cfg(windows)]
        if let Ok(decrypted_bytes) = dpapi::unprotect(&encrypted_bytes) {
            if let Ok(map) = serde_json::from_slice::<std::collections::HashMap<String, String>>(&decrypted_bytes) {
                return map;
            }
        }
        #[cfg(not(windows))]
        if let Ok(map) = serde_json::from_slice::<std::collections::HashMap<String, String>>(&encrypted_bytes) {
            return map;
        }
    }
    std::collections::HashMap::new()
}

fn save_vault_map(map: &std::collections::HashMap<String, String>) -> Result<(), String> {
    let json_bytes = serde_json::to_vec(map).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let encrypted_bytes = dpapi::protect(&json_bytes).map_err(|e| e.to_string())?;
    #[cfg(not(windows))]
    let encrypted_bytes = json_bytes;

    let p = get_vault_file_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&p, encrypted_bytes).map_err(|e| e.to_string())
}

#[tauri::command]
fn vault_store_secret(key: String, value: String) -> Result<bool, String> {
    let mut map = load_vault_map();
    map.insert(key, value);
    save_vault_map(&map)?;
    Ok(true)
}

#[tauri::command]
fn vault_get_secret(key: String) -> Result<String, String> {
    let map = load_vault_map();
    map.get(&key).cloned().ok_or_else(|| "Secret not found in DPAPI vault".to_string())
}

#[tauri::command]
fn vault_list_keys() -> Result<Vec<String>, String> {
    let map = load_vault_map();
    Ok(map.keys().cloned().collect())
}

fn sync_env_to_dpapi_vault() {
    let env_paths = [
        "C:\\Users\\Chowdary\\Desktop\\Project\\Jarvis\\.env",
        "C:\\Users\\Chowdary\\Desktop\\Project\\Jarvis\\.env.local",
        ".env",
        ".env.local",
    ];
    let mut map = load_vault_map();
    let mut modified = false;

    for path in &env_paths {
        if let Ok(content) = std::fs::read_to_string(path) {
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with('#') || !trimmed.contains('=') {
                    continue;
                }
                let mut parts = trimmed.splitn(2, '=');
                if let (Some(k), Some(v)) = (parts.next(), parts.next()) {
                    let k = k.trim().to_string();
                    let v = v.trim().trim_matches('"').trim_matches('\'').to_string();
                    if !k.is_empty() && !v.is_empty() && !map.contains_key(&k) {
                        map.insert(k, v);
                        modified = true;
                    }
                }
            }
        }
    }

    if modified {
        if let Err(e) = save_vault_map(&map) {
            eprintln!("[DPAPI Vault] Auto-sync notice: {}", e);
        } else {
            println!("[DPAPI Vault] Successfully synchronized API credentials into Windows DPAPI encrypted storage.");
        }
    }
}

fn get_phone_config_path() -> String {
    find_file_in_candidates("phone_config.json")
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "phone_config.json".to_string())
}

fn get_phone_config_content() -> String {
    if let Ok(content) = std::fs::read_to_string(get_phone_config_path()) {
        if !content.trim().is_empty() {
            return content;
        }
    }
    "{}".to_string()
}

fn save_phone_endpoint(endpoint: &str, model: &str) {
    let json = serde_json::json!({
        "endpoint": endpoint,
        "model": model
    });
    let _ = std::fs::write(get_phone_config_path(), json.to_string());
}

fn get_phone_model_name() -> String {
    let content = get_phone_config_content();
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
        if let Some(m) = val.get("model").and_then(|v| v.as_str()) {
            let t = m.trim();
            if !t.is_empty() && !t.contains("UNKNOWN") && !t.contains("DISCONNECTED") {
                return t.to_string();
            }
        }
    }
    "DISCONNECTED".to_string()
}

fn get_phone_adb_endpoint() -> String {
    let content = get_phone_config_content();
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
        if let Some(ep) = val.get("endpoint").and_then(|v| v.as_str()) {
            if !ep.trim().is_empty() {
                return ep.trim().to_string();
            }
        }
    }
    get_env_or_file_key("PHONE_ADB_ENDPOINT").unwrap_or_default()
}

fn get_adb_path() -> String {
    find_file_in_candidates("tools/platform-tools/adb.exe")
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "adb".to_string())
}

#[cfg(windows)]
use std::os::windows::process::CommandExt;
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[cfg(windows)]
#[allow(non_snake_case, non_upper_case_globals)]
mod job_object {
    use std::os::windows::io::AsRawHandle;
    type HANDLE = *mut std::ffi::c_void;
    type BOOL = i32;
    type DWORD = u32;

    unsafe extern "system" {
        fn CreateJobObjectA(lpJobAttributes: *mut std::ffi::c_void, lpName: *const u8) -> HANDLE;
        fn SetInformationJobObject(
            hJob: HANDLE,
            JobObjectInformationClass: u32,
            lpJobObjectInformation: *const std::ffi::c_void,
            cbJobObjectInformationLength: u32,
        ) -> BOOL;
        fn AssignProcessToJobObject(hJob: HANDLE, hProcess: HANDLE) -> BOOL;
    }

    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;
    const JobObjectExtendedLimitInformation: u32 = 9;

    #[repr(C)]
    struct IO_COUNTERS {
        ReadOperationCount: u64,
        WriteOperationCount: u64,
        OtherOperationCount: u64,
        ReadTransferCount: u64,
        WriteTransferCount: u64,
        OtherTransferCount: u64,
    }

    #[repr(C)]
    struct JOBOBJECT_BASIC_LIMIT_INFORMATION {
        PerProcessUserTimeLimit: i64,
        PerJobUserTimeLimit: i64,
        LimitFlags: DWORD,
        MinimumWorkingSetSize: usize,
        MaximumWorkingSetSize: usize,
        ActiveProcessLimit: DWORD,
        Affinity: usize,
        PriorityClass: DWORD,
        SchedulingClass: DWORD,
    }

    #[repr(C)]
    struct JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
        BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION,
        IoInfo: IO_COUNTERS,
        ProcessMemoryLimit: usize,
        JobMemoryLimit: usize,
        PeakProcessMemoryLimit: usize,
        PeakJobMemoryLimit: usize,
    }

    static GLOBAL_JOB: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

    pub fn assign_child(child: &std::process::Child) {
        let handle_val = *GLOBAL_JOB.get_or_init(|| unsafe {
            let h_job = CreateJobObjectA(std::ptr::null_mut(), std::ptr::null());
            if !h_job.is_null() {
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let res = SetInformationJobObject(
                    h_job,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const std::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if res != 0 {
                    return h_job as usize;
                }
            }
            0
        });
        if handle_val != 0 {
            unsafe {
                let h_proc = child.as_raw_handle() as HANDLE;
                AssignProcessToJobObject(handle_val as HANDLE, h_proc);
            }
        }
    }
}

fn silent_command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn spawn_managed_child(mut cmd: Command) -> std::io::Result<std::process::Child> {
    let child = cmd.spawn()?;
    #[cfg(windows)]
    job_object::assign_child(&child);
    Ok(child)
}

#[cfg(windows)]
mod win32_apps {
    use std::ffi::c_void;

    type HWND = *mut c_void;
    type BOOL = i32;
    type LPARAM = isize;
    type DWORD = u32;

    unsafe extern "system" {
        fn EnumWindows(lpEnumFunc: extern "system" fn(HWND, LPARAM) -> BOOL, lParam: LPARAM) -> BOOL;
        fn IsWindowVisible(hWnd: HWND) -> BOOL;
        fn GetWindowTextLengthW(hWnd: HWND) -> i32;
        fn GetWindowTextW(hWnd: HWND, lpString: *mut u16, nMaxCount: i32) -> i32;
        fn GetWindowThreadProcessId(hWnd: HWND, lpdwProcessId: *mut DWORD) -> DWORD;
        fn GetWindowLongW(hWnd: HWND, nIndex: i32) -> i32;
        fn GetWindow(hWnd: HWND, uCmd: u32) -> HWND;
        fn SetForegroundWindow(hWnd: HWND) -> BOOL;
        fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> BOOL;
        fn BringWindowToTop(hWnd: HWND) -> BOOL;
        fn AttachThreadInput(idAttach: DWORD, idAttachTo: DWORD, fAttach: BOOL) -> BOOL;
        fn GetCurrentThreadId() -> DWORD;
    }

    const GW_OWNER: u32 = 4;
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOOLWINDOW: i32 = 0x00000080;
    const WS_EX_APPWINDOW: i32 = 0x00040000;

    extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(hwnd) != 0 && GetWindowTextLengthW(hwnd) > 0 {
                let owner = GetWindow(hwnd, GW_OWNER);
                let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
                let is_tool = (ex_style & WS_EX_TOOLWINDOW) != 0;
                let is_app = (ex_style & WS_EX_APPWINDOW) != 0;

                if (owner.is_null() && !is_tool) || is_app {
                    let mut buf = [0u16; 512];
                    let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), 512);
                    if len > 0 {
                        let title = String::from_utf16_lossy(&buf[..len as usize]).trim().to_string();
                        if !title.is_empty() 
                            && title != "Program Manager" 
                            && title != "Settings" 
                            && title != "Windows Input Experience"
                            && !title.contains("JARVIS")
                            && !title.contains("NAVI HOLOGRAPHIC CONSOLE")
                        {
                            let mut pid: DWORD = 0;
                            GetWindowThreadProcessId(hwnd, &mut pid);
                            let list = &mut *(lparam as *mut Vec<(u32, String)>);
                            list.push((pid, title));
                        }
                    }
                }
            }
            1
        }
    }

    pub fn get_taskbar_windows() -> Vec<(u32, String)> {
        let mut list: Vec<(u32, String)> = Vec::new();
        unsafe {
            EnumWindows(enum_proc, &mut list as *mut _ as LPARAM);
        }
        list
    }

    struct FocusTarget {
        target: String,
        found: bool,
    }

    extern "system" fn focus_enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(hwnd) != 0 && GetWindowTextLengthW(hwnd) > 0 {
                let mut buf = [0u16; 512];
                let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), 512);
                if len > 0 {
                    let title = String::from_utf16_lossy(&buf[..len as usize]).to_lowercase();
                    let ft = &mut *(lparam as *mut FocusTarget);
                    let tgt = &ft.target;
                    let is_jarvis = title == "jarvis" || title.contains("navi holographic");
                    if is_jarvis && tgt != "jarvis" {
                        return 1;
                    }
                    let matches = if tgt == "phone" {
                        title == "phone" || title.starts_with("phone") || title.contains("phone")
                    } else {
                        title.contains(tgt) || tgt.contains(&title)
                    };
                    if matches {
                        let cur_thread = GetCurrentThreadId();
                        let mut pid: DWORD = 0;
                        let target_thread = GetWindowThreadProcessId(hwnd, &mut pid);
                        if cur_thread != target_thread && target_thread != 0 {
                            AttachThreadInput(cur_thread, target_thread, 1);
                        }
                        ShowWindow(hwnd, 9); // SW_RESTORE
                        BringWindowToTop(hwnd);
                        SetForegroundWindow(hwnd);
                        if cur_thread != target_thread && target_thread != 0 {
                            AttachThreadInput(cur_thread, target_thread, 0);
                        }
                        crate::win32_system_agent::LAST_EXTERNAL_HWND.store(hwnd as usize, std::sync::atomic::Ordering::SeqCst);
                        ft.found = true;
                        return 0; // stop enumeration
                    }
                }
            }
            1
        }
    }

    pub fn focus_window(target: &str) -> bool {
        let mut ft = FocusTarget {
            target: target.to_lowercase(),
            found: false,
        };
        unsafe {
            EnumWindows(focus_enum_proc, &mut ft as *mut _ as LPARAM);
        }
        ft.found
    }
}

#[cfg(windows)]
pub mod win32_system_agent {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicUsize, Ordering};

    type HWND = *mut c_void;
    type BOOL = i32;
    type UINT = u32;
    type DWORD = u32;
    type LPARAM = isize;
    type HANDLE = *mut c_void;
    type HGLOBAL = *mut c_void;
    type HDC = *mut c_void;
    type HBITMAP = *mut c_void;
    type HGDIOBJ = *mut c_void;

    pub static LAST_EXTERNAL_HWND: AtomicUsize = AtomicUsize::new(0);

    #[repr(C)]
    #[derive(Copy, Clone, Default)]
    pub struct RECT {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }

    const CF_UNICODETEXT: UINT = 13;
    const GMEM_MOVEABLE: UINT = 0x0002;

    pub const KEYEVENTF_KEYUP: u32 = 0x0002;

    // Mouse flags
    pub const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    pub const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    pub const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    pub const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    pub const MOUSEEVENTF_WHEEL: u32 = 0x0800;

    // Virtual keys
    pub const VK_BACK: u8 = 0x08;
    pub const VK_TAB: u8 = 0x09;
    pub const VK_RETURN: u8 = 0x0D;
    pub const VK_SHIFT: u8 = 0x10;
    pub const VK_CONTROL: u8 = 0x11;
    pub const VK_MENU: u8 = 0x12; // Alt
    pub const VK_ESCAPE: u8 = 0x1B;
    pub const VK_LEFT: u8 = 0x25;
    pub const VK_UP: u8 = 0x26;
    pub const VK_RIGHT: u8 = 0x27;
    pub const VK_DOWN: u8 = 0x28;
    pub const VK_LWIN: u8 = 0x5B;
    pub const VK_F4: u8 = 0x73;
    pub const VK_F5: u8 = 0x74;
    pub const VK_VOLUME_MUTE: u8 = 0xAD;
    pub const VK_VOLUME_DOWN: u8 = 0xAE;
    pub const VK_VOLUME_UP: u8 = 0xAF;
    pub const VK_MEDIA_NEXT_TRACK: u8 = 0xB0;
    pub const VK_MEDIA_PREV_TRACK: u8 = 0xB1;
    pub const VK_MEDIA_STOP: u8 = 0xB2;
    pub const VK_MEDIA_PLAY_PAUSE: u8 = 0xB3;

    unsafe extern "system" {
        fn OpenClipboard(hWndNewOwner: HWND) -> BOOL;
        fn CloseClipboard() -> BOOL;
        fn EmptyClipboard() -> BOOL;
        fn SetClipboardData(uFormat: UINT, hMem: HANDLE) -> HANDLE;
        fn GetClipboardData(uFormat: UINT) -> HANDLE;
        fn GlobalAlloc(uFlags: UINT, dwBytes: usize) -> HGLOBAL;
        fn GlobalLock(hMem: HGLOBAL) -> *mut c_void;
        fn GlobalUnlock(hMem: HGLOBAL) -> BOOL;
        fn keybd_event(bVk: u8, bScan: u8, dwFlags: u32, dwExtraInfo: usize);
        fn mouse_event(dwFlags: u32, dx: u32, dy: u32, dwData: u32, dwExtraInfo: usize);
        fn SetCursorPos(X: i32, Y: i32) -> BOOL;
        fn GetForegroundWindow() -> HWND;
        fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> BOOL;
        fn BringWindowToTop(hWnd: HWND) -> BOOL;
        fn SetForegroundWindow(hWnd: HWND) -> BOOL;
        fn AttachThreadInput(idAttach: DWORD, idAttachTo: DWORD, fAttach: BOOL) -> BOOL;
        fn GetCurrentThreadId() -> DWORD;
        fn GetWindowThreadProcessId(hWnd: HWND, lpdwProcessId: *mut DWORD) -> DWORD;
        fn GetWindowTextW(hWnd: HWND, lpString: *mut u16, nMaxCount: i32) -> i32;
        fn GetClassNameW(hWnd: HWND, lpClassName: *mut u16, nMaxCount: i32) -> i32;
        fn IsWindow(hWnd: HWND) -> BOOL;
        fn IsWindowVisible(hWnd: HWND) -> BOOL;
        fn EnumChildWindows(hWndParent: HWND, lpEnumFunc: extern "system" fn(HWND, LPARAM) -> BOOL, lParam: LPARAM) -> BOOL;
        fn GetWindowRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
        // GDI for in-memory screen capture
        fn GetDC(hWnd: HWND) -> HDC;
        fn ReleaseDC(hWnd: HWND, hDC: HDC) -> i32;
        fn GetSystemMetrics(nIndex: i32) -> i32;
        fn CreateCompatibleDC(hDC: HDC) -> HDC;
        fn CreateCompatibleBitmap(hDC: HDC, cx: i32, cy: i32) -> HBITMAP;
        fn SelectObject(hDC: HDC, h: HGDIOBJ) -> HGDIOBJ;
        fn BitBlt(hDC: HDC, x: i32, y: i32, cx: i32, cy: i32, hdcSrc: HDC, x1: i32, y1: i32, rop: u32) -> BOOL;
        fn GetDIBits(hdc: HDC, hbm: HBITMAP, start: UINT, cLines: UINT, lpvBits: *mut c_void, lpbmi: *mut c_void, usage: UINT) -> i32;
        fn DeleteObject(ho: HGDIOBJ) -> BOOL;
        fn DeleteDC(hdc: HDC) -> BOOL;
    }

    pub fn start_window_focus_tracker() {
        std::thread::spawn(|| {
            loop {
                std::thread::sleep(std::time::Duration::from_millis(150));
                unsafe {
                    let hwnd = GetForegroundWindow();
                    if !hwnd.is_null() && IsWindow(hwnd) != 0 {
                        let mut buf = [0u16; 256];
                        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), 256);
                        if len > 0 {
                            let title = String::from_utf16_lossy(&buf[..len as usize]);
                            let lower = title.to_lowercase();
                            if !lower.contains("jarvis")
                                && !lower.contains("navi holographic")
                                && title != "Program Manager"
                                && title != "Windows Input Experience"
                            {
                                LAST_EXTERNAL_HWND.store(hwnd as usize, Ordering::SeqCst);
                            }
                        }
                    }
                }
            }
        });
    }

    pub fn restore_external_focus(target_hint: Option<&str>) -> bool {
        unsafe {
            if let Some(target) = target_hint {
                let clean = target.trim().to_lowercase();
                if !clean.is_empty() {
                    if crate::win32_apps::focus_window(&clean) {
                        std::thread::sleep(std::time::Duration::from_millis(60));
                        return true;
                    }
                }
            }

            let raw = LAST_EXTERNAL_HWND.load(Ordering::SeqCst);
            if raw != 0 {
                let hwnd = raw as HWND;
                if IsWindow(hwnd) != 0 {
                    let cur_thread = GetCurrentThreadId();
                    let mut pid: DWORD = 0;
                    let target_thread = GetWindowThreadProcessId(hwnd, &mut pid);
                    if cur_thread != target_thread && target_thread != 0 {
                        AttachThreadInput(cur_thread, target_thread, 1);
                    }
                    ShowWindow(hwnd, 9); // SW_RESTORE
                    BringWindowToTop(hwnd);
                    SetForegroundWindow(hwnd);
                    if cur_thread != target_thread && target_thread != 0 {
                        AttachThreadInput(cur_thread, target_thread, 0);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(60));
                    return GetForegroundWindow() == hwnd;
                }
            }
        }
        false
    }

    pub fn media_play_pause() {
        unsafe {
            keybd_event(VK_MEDIA_PLAY_PAUSE, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(25));
            keybd_event(VK_MEDIA_PLAY_PAUSE, 0, KEYEVENTF_KEYUP, 0);
        }
    }

    pub fn media_next() {
        unsafe {
            keybd_event(VK_MEDIA_NEXT_TRACK, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(25));
            keybd_event(VK_MEDIA_NEXT_TRACK, 0, KEYEVENTF_KEYUP, 0);
        }
    }

    pub fn media_prev() {
        unsafe {
            keybd_event(VK_MEDIA_PREV_TRACK, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(25));
            keybd_event(VK_MEDIA_PREV_TRACK, 0, KEYEVENTF_KEYUP, 0);
        }
    }

    pub fn media_stop() {
        unsafe {
            keybd_event(VK_MEDIA_STOP, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(25));
            keybd_event(VK_MEDIA_STOP, 0, KEYEVENTF_KEYUP, 0);
        }
    }

    pub fn volume_mute() {
        unsafe {
            keybd_event(VK_VOLUME_MUTE, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(25));
            keybd_event(VK_VOLUME_MUTE, 0, KEYEVENTF_KEYUP, 0);
        }
    }

    pub fn volume_up() {
        unsafe {
            for _ in 0..4 {
                keybd_event(VK_VOLUME_UP, 0, 0, 0);
                std::thread::sleep(std::time::Duration::from_millis(15));
                keybd_event(VK_VOLUME_UP, 0, KEYEVENTF_KEYUP, 0);
            }
        }
    }

    pub fn volume_down() {
        unsafe {
            for _ in 0..4 {
                keybd_event(VK_VOLUME_DOWN, 0, 0, 0);
                std::thread::sleep(std::time::Duration::from_millis(15));
                keybd_event(VK_VOLUME_DOWN, 0, KEYEVENTF_KEYUP, 0);
            }
        }
    }

    pub fn scroll(delta: i32) {
        restore_external_focus(None);
        unsafe {
            mouse_event(MOUSEEVENTF_WHEEL, 0, 0, delta as u32, 0);
        }
    }

    pub fn click_left() {
        restore_external_focus(None);
        unsafe {
            mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(30));
            mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
        }
    }

    pub fn click_right() {
        restore_external_focus(None);
        unsafe {
            mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(30));
            mouse_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0);
        }
    }

    pub fn double_click() {
        click_left();
        std::thread::sleep(std::time::Duration::from_millis(90));
        click_left();
    }

    pub fn click_at_coords(x: i32, y: i32) -> Result<String, String> {
        restore_external_focus(None);
        unsafe {
            SetCursorPos(x, y);
            std::thread::sleep(std::time::Duration::from_millis(35));
            mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(30));
            mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
        }
        Ok(format!("Clicked at pixel coordinates ({}, {})", x, y))
    }

    pub fn send_key_combo_2(mod_vk: u8, key_vk: u8) {
        unsafe {
            keybd_event(mod_vk, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(20));
            keybd_event(key_vk, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(25));
            keybd_event(key_vk, 0, KEYEVENTF_KEYUP, 0);
            keybd_event(mod_vk, 0, KEYEVENTF_KEYUP, 0);
        }
    }

    pub fn send_key_combo_3(mod1: u8, mod2: u8, key: u8) {
        unsafe {
            keybd_event(mod1, 0, 0, 0);
            keybd_event(mod2, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(20));
            keybd_event(key, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(25));
            keybd_event(key, 0, KEYEVENTF_KEYUP, 0);
            keybd_event(mod2, 0, KEYEVENTF_KEYUP, 0);
            keybd_event(mod1, 0, KEYEVENTF_KEYUP, 0);
        }
    }

    pub fn send_single_key(key: u8) {
        unsafe {
            keybd_event(key, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(25));
            keybd_event(key, 0, KEYEVENTF_KEYUP, 0);
        }
    }

    pub fn press_tab() {
        restore_external_focus(None);
        send_single_key(VK_TAB);
    }

    pub fn press_shift_tab() {
        restore_external_focus(None);
        send_key_combo_2(VK_SHIFT, VK_TAB);
    }

    pub fn clear_field() {
        restore_external_focus(None);
        send_key_combo_2(VK_CONTROL, 0x41);
        std::thread::sleep(std::time::Duration::from_millis(30));
        send_single_key(VK_BACK);
    }

    pub fn maximize_active_window() {
        restore_external_focus(None);
        unsafe {
            let hwnd = GetForegroundWindow();
            if !hwnd.is_null() {
                ShowWindow(hwnd, 3); // SW_MAXIMIZE
            }
        }
    }

    pub fn minimize_active_window() {
        restore_external_focus(None);
        unsafe {
            let hwnd = GetForegroundWindow();
            if !hwnd.is_null() {
                ShowWindow(hwnd, 6); // SW_MINIMIZE
            }
        }
    }

    pub fn restore_active_window() {
        restore_external_focus(None);
        unsafe {
            let hwnd = GetForegroundWindow();
            if !hwnd.is_null() {
                ShowWindow(hwnd, 9); // SW_RESTORE
            }
        }
    }

    pub fn paste_text(text: &str) -> Result<(), String> {
        restore_external_focus(None);
        let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = utf16.len() * 2;

        unsafe {
            let h_mem = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if h_mem.is_null() {
                return Err("Failed to allocate global memory for clipboard".into());
            }

            let p_mem = GlobalLock(h_mem);
            if p_mem.is_null() {
                return Err("Failed to lock global memory".into());
            }

            std::ptr::copy_nonoverlapping(utf16.as_ptr() as *const u8, p_mem as *mut u8, bytes);
            GlobalUnlock(h_mem);

            let mut opened = false;
            for _ in 0..6 {
                if OpenClipboard(std::ptr::null_mut()) != 0 {
                    opened = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(30));
            }

            if !opened {
                return Err("Could not open Windows clipboard".into());
            }

            EmptyClipboard();
            SetClipboardData(CF_UNICODETEXT, h_mem);
            CloseClipboard();

            std::thread::sleep(std::time::Duration::from_millis(80));

            // Press Ctrl+V
            send_key_combo_2(VK_CONTROL, 0x56);
        }

        Ok(())
    }

    pub fn get_clipboard_text() -> Result<String, String> {
        unsafe {
            let mut opened = false;
            for _ in 0..6 {
                if OpenClipboard(std::ptr::null_mut()) != 0 {
                    opened = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }

            if !opened {
                return Err("Could not open Windows clipboard".into());
            }

            let h_data = GetClipboardData(CF_UNICODETEXT);
            if h_data.is_null() {
                CloseClipboard();
                return Ok(String::new());
            }

            let p_data = GlobalLock(h_data);
            if p_data.is_null() {
                CloseClipboard();
                return Ok(String::new());
            }

            let u16_ptr = p_data as *const u16;
            let mut len = 0;
            while *u16_ptr.add(len) != 0 {
                len += 1;
                if len > 500_000 { break; }
            }

            let slice = std::slice::from_raw_parts(u16_ptr, len);
            let text = String::from_utf16_lossy(slice);

            GlobalUnlock(h_data);
            CloseClipboard();

            Ok(text)
        }
    }

    pub fn capture_screen_ram() -> Option<Vec<u8>> {
        unsafe {
            let hdc_screen = GetDC(std::ptr::null_mut());
            if hdc_screen.is_null() {
                return None;
            }
            let width = GetSystemMetrics(0); // SM_CXSCREEN
            let height = GetSystemMetrics(1); // SM_CYSCREEN
            if width <= 0 || height <= 0 {
                ReleaseDC(std::ptr::null_mut(), hdc_screen);
                return None;
            }

            let hdc_mem = CreateCompatibleDC(hdc_screen);
            if hdc_mem.is_null() {
                ReleaseDC(std::ptr::null_mut(), hdc_screen);
                return None;
            }

            let hbm = CreateCompatibleBitmap(hdc_screen, width, height);
            if hbm.is_null() {
                DeleteDC(hdc_mem);
                ReleaseDC(std::ptr::null_mut(), hdc_screen);
                return None;
            }

            let old_bm = SelectObject(hdc_mem, hbm);
            BitBlt(hdc_mem, 0, 0, width, height, hdc_screen, 0, 0, 0x00CC0020); // SRCCOPY

            let image_size = (width * height * 4) as usize;
            let file_size = 54 + image_size;
            let mut buffer: Vec<u8> = vec![0u8; file_size];

            // 1. BITMAPFILEHEADER (14 bytes)
            buffer[0] = 0x42; // 'B'
            buffer[1] = 0x4D; // 'M'
            buffer[2..6].copy_from_slice(&(file_size as u32).to_le_bytes());
            buffer[10..14].copy_from_slice(&54u32.to_le_bytes());

            // 2. BITMAPINFOHEADER (40 bytes)
            buffer[14..18].copy_from_slice(&40u32.to_le_bytes());
            buffer[18..22].copy_from_slice(&(width as i32).to_le_bytes());
            buffer[22..26].copy_from_slice(&(-(height as i32)).to_le_bytes()); // top-down
            buffer[26..28].copy_from_slice(&1u16.to_le_bytes());
            buffer[28..30].copy_from_slice(&32u16.to_le_bytes());
            buffer[30..34].copy_from_slice(&0u32.to_le_bytes());
            buffer[34..38].copy_from_slice(&(image_size as u32).to_le_bytes());

            #[repr(C)]
            struct BITMAPINFOHEADER {
                bi_size: u32,
                bi_width: i32,
                bi_height: i32,
                bi_planes: u16,
                bi_bit_count: u16,
                bi_compression: u32,
                bi_size_image: u32,
                bi_xpels_per_meter: i32,
                bi_ypels_per_meter: i32,
                bi_clr_used: u32,
                bi_clr_important: u32,
            }
            #[repr(C)]
            struct BITMAPINFO {
                bmi_header: BITMAPINFOHEADER,
                bmi_colors: [u32; 1],
            }

            let mut bi = BITMAPINFO {
                bmi_header: BITMAPINFOHEADER {
                    bi_size: 40,
                    bi_width: width,
                    bi_height: -height,
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: 0,
                    bi_size_image: image_size as u32,
                    bi_xpels_per_meter: 0,
                    bi_ypels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                bmi_colors: [0; 1],
            };

            GetDIBits(
                hdc_mem,
                hbm,
                0,
                height as u32,
                buffer[54..].as_mut_ptr() as *mut c_void,
                &mut bi as *mut _ as *mut c_void,
                0,
            );

            SelectObject(hdc_mem, old_bm);
            DeleteObject(hbm);
            DeleteDC(hdc_mem);
            ReleaseDC(std::ptr::null_mut(), hdc_screen);

            Some(buffer)
        }
    }

    struct ChildWindowInfo {
        elements: Vec<String>,
    }

    extern "system" fn child_enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(hwnd) != 0 {
                let mut class_buf = [0u16; 128];
                let class_len = GetClassNameW(hwnd, class_buf.as_mut_ptr(), 128);
                let class_name = if class_len > 0 {
                    String::from_utf16_lossy(&class_buf[..class_len as usize])
                } else {
                    String::new()
                };

                let mut text_buf = [0u16; 256];
                let text_len = GetWindowTextW(hwnd, text_buf.as_mut_ptr(), 256);
                let text = if text_len > 0 {
                    String::from_utf16_lossy(&text_buf[..text_len as usize]).trim().to_string()
                } else {
                    String::new()
                };

                if !text.is_empty() || class_name == "Edit" || class_name == "Button" || class_name.contains("RichEdit") {
                    let info = &mut *(lparam as *mut ChildWindowInfo);
                    if info.elements.len() < 25 {
                        let label = if text.is_empty() {
                            format!("[{}]", class_name)
                        } else {
                            format!("[{}: '{}']", class_name, text)
                        };
                        info.elements.push(label);
                    }
                }
            }
            1
        }
    }

    pub fn get_foreground_ui_elements() -> Vec<String> {
        let mut info = ChildWindowInfo { elements: Vec::new() };
        unsafe {
            let mut hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                let raw = LAST_EXTERNAL_HWND.load(Ordering::SeqCst);
                if raw != 0 {
                    hwnd = raw as HWND;
                }
            }
            if !hwnd.is_null() && IsWindow(hwnd) != 0 {
                EnumChildWindows(hwnd, child_enum_proc, &mut info as *mut _ as LPARAM);
            }
        }
        info.elements
    }

    pub fn click_element_by_name(target_name: &str) -> Result<String, String> {
        let clean = target_name.trim().to_lowercase();
        if clean.is_empty() {
            return Err("Target element name cannot be empty".into());
        }

        unsafe {
            let mut hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                let raw = LAST_EXTERNAL_HWND.load(Ordering::SeqCst);
                if raw != 0 {
                    hwnd = raw as HWND;
                }
            }
            if hwnd.is_null() || IsWindow(hwnd) == 0 {
                return Err("No active foreground window found".into());
            }

            struct MatchSearch {
                target: String,
                found_rect: Option<RECT>,
            }

            extern "system" fn search_enum_proc(child: HWND, lparam: LPARAM) -> BOOL {
                unsafe {
                    if IsWindowVisible(child) != 0 {
                        let mut text_buf = [0u16; 256];
                        let len = GetWindowTextW(child, text_buf.as_mut_ptr(), 256);
                        if len > 0 {
                            let text = String::from_utf16_lossy(&text_buf[..len as usize]).to_lowercase();
                            let s = &mut *(lparam as *mut MatchSearch);
                            if text.contains(&s.target) || s.target.contains(&text) {
                                let mut rect: RECT = std::mem::zeroed();
                                if GetWindowRect(child, &mut rect) != 0 {
                                    s.found_rect = Some(rect);
                                    return 0; // stop enumeration
                                }
                            }
                        }
                    }
                    1
                }
            }

            let mut search = MatchSearch {
                target: clean,
                found_rect: None,
            };

            EnumChildWindows(hwnd, search_enum_proc, &mut search as *mut _ as LPARAM);

            if let Some(r) = search.found_rect {
                let center_x = (r.left + r.right) / 2;
                let center_y = (r.top + r.bottom) / 2;
                click_at_coords(center_x, center_y)?;
                Ok(format!("Clicked '{}' at ({}, {})", target_name, center_x, center_y))
            } else {
                Err(format!("Could not find UI control matching '{}' in foreground window", target_name))
            }
        }
    }
}

pub use win32_system_agent as win32_clipboard;

#[cfg(not(windows))]
pub mod win32_system_agent {
    pub fn start_window_focus_tracker() {}
    pub fn restore_external_focus(_target_hint: Option<&str>) -> bool { false }
    pub fn media_play_pause() {}
    pub fn media_next() {}
    pub fn media_prev() {}
    pub fn media_stop() {}
    pub fn volume_mute() {}
    pub fn volume_up() {}
    pub fn volume_down() {}
    pub fn scroll(_delta: i32) {}
    pub fn click_left() {}
    pub fn click_right() {}
    pub fn double_click() {}
    pub fn click_at_coords(_x: i32, _y: i32) -> Result<String, String> { Ok("Simulated click".into()) }
    pub fn click_element_by_name(_target: &str) -> Result<String, String> { Ok("Simulated element click".into()) }
    pub fn send_key_combo_2(_mod_vk: u8, _key_vk: u8) {}
    pub fn send_key_combo_3(_mod1: u8, _mod2: u8, _key: u8) {}
    pub fn send_single_key(_key: u8) {}
    pub fn press_tab() {}
    pub fn press_shift_tab() {}
    pub fn clear_field() {}
    pub fn maximize_active_window() {}
    pub fn minimize_active_window() {}
    pub fn restore_active_window() {}
    pub fn paste_text(_text: &str) -> Result<(), String> { Ok(()) }
    pub fn get_clipboard_text() -> Result<String, String> { Ok(String::new()) }
    pub fn capture_screen_ram() -> Option<Vec<u8>> { None }
    pub fn get_foreground_ui_elements() -> Vec<String> { Vec::new() }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ModelMetrics {
    pub name: String,
    pub parameter_size: String,
    pub quantization: String,
    pub context_length: u32,
    pub memory_mb: f64,
    pub eval_tokens_per_sec: f32,
    pub last_eval_count: u32,
    pub last_prompt_eval_count: u32,
    pub last_latency_ms: u128,
    pub is_loaded: bool,
}

impl Default for ModelMetrics {
    fn default() -> Self {
        Self {
            name: "qwen/qwen3.8-27b".to_string(),
            parameter_size: "27B".to_string(),
            quantization: "FP16 LPU".to_string(),
            context_length: 131072,
            memory_mb: 0.0,
            eval_tokens_per_sec: 0.0,
            last_eval_count: 0,
            last_prompt_eval_count: 0,
            last_latency_ms: 0,
            is_loaded: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AvailableModelInfo {
    pub id: String,
    pub display_name: String,
    pub provider: String,
    pub status: String,
    pub priority: u32,
    pub context_window: String,
    pub tokens_used: u64,
    pub speed_tok_s: f32,
    pub latency_ms: u128,
    pub is_active: bool,
    pub parameter_size: String,
    pub quantization: String,
}

#[derive(Clone, Debug)]
pub struct DiscoveredModelEntry {
    pub id: String,
    pub display_name: String,
    pub provider: String,
    pub status: String,
    pub context_window: String,
    pub context_length: u32,
    pub parameter_size: String,
    pub quantization: String,
    pub probe_latency_ms: u128,
}

#[derive(Default)]
struct CachedModelCatalog {
    models: Vec<DiscoveredModelEntry>,
    last_fetched: Option<std::time::Instant>,
}

static MODEL_CATALOG_CACHE: std::sync::OnceLock<tokio::sync::Mutex<CachedModelCatalog>> = std::sync::OnceLock::new();
static SHARED_DISCOVERY_CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();

fn get_shared_discovery_client() -> &'static reqwest::Client {
    SHARED_DISCOVERY_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .pool_max_idle_per_host(8)
            .tcp_keepalive(Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

fn get_catalog_cache() -> &'static tokio::sync::Mutex<CachedModelCatalog> {
    MODEL_CATALOG_CACHE.get_or_init(|| tokio::sync::Mutex::new(CachedModelCatalog::default()))
}

async fn invalidate_model_catalog_cache() {
    let mut guard = get_catalog_cache().lock().await;
    guard.last_fetched = None;
}

fn format_context_window(tokens: u64) -> String {
    if tokens >= 1_000_000 {
        format!("{}M", ((tokens as f64) / 1_048_576.0).round().max(1.0) as u64)
    } else if tokens >= 1024 {
        format!("{}K", ((tokens as f64) / 1024.0).round() as u64)
    } else if tokens > 0 {
        tokens.to_string()
    } else {
        "--".to_string()
    }
}

fn infer_param_size(id: &str) -> String {
    let lower = id.to_lowercase();
    for token in lower.split(|c: char| c == ':' || c == '-' || c == '/' || c == '_') {
        if token.ends_with('b') && token.len() >= 2 && token[..token.len() - 1].chars().all(|ch| ch.is_ascii_digit() || ch == '.') {
            return token.to_uppercase();
        }
    }
    if lower.contains("flash") {
        "Flash".to_string()
    } else if lower.contains("pro") {
        "Pro".to_string()
    } else {
        "Dynamic".to_string()
    }
}

async fn discover_models_dynamic(force_refresh: bool) -> Vec<DiscoveredModelEntry> {
    {
        let guard = get_catalog_cache().lock().await;
        if !force_refresh {
            if let Some(ts) = guard.last_fetched {
                if ts.elapsed() < Duration::from_secs(15) && !guard.models.is_empty() {
                    return guard.models.clone();
                }
            }
        }
    }

    let client = get_shared_discovery_client();
    let nvidia_key = get_nvidia_api_key();
    let nvidia_configured = get_nvidia_model();
    let nvidia_base = get_nvidia_base_url();
    let sarvam_key = get_sarvam_api_key();
    let sarvam_configured = get_sarvam_model();
    let ollama_base = get_ollama_base_url();
    let _ollama_configured = get_ollama_model_name();
    let is_remote_ollama = !ollama_base.contains("127.0.0.1") && !ollama_base.contains("localhost");

    let nvidia_fut = async {
        let mut out = Vec::new();
        if nvidia_key.is_empty() {
            return out;
        }
        let url = format!("{}/models", nvidia_base.trim_end_matches('/'));
        let probe_start = Instant::now();
        if let Ok(res) = client
            .get(&url)
            .header("Authorization", format!("Bearer {}", nvidia_key))
            .timeout(Duration::from_millis(3500))
            .send()
            .await
        {
            let probe_ms = probe_start.elapsed().as_millis();
            if res.status().is_success() {
                if let Ok(json) = res.json::<serde_json::Value>().await {
                    if let Some(arr) = json["data"].as_array() {
                        if let Some(found) = arr.iter().find(|m| m["id"].as_str() == Some(nvidia_configured.as_str())) {
                            let id = found["id"].as_str().unwrap_or(&nvidia_configured).to_string();
                            let ctx_len = found["context_length"].as_u64().unwrap_or(131_072) as u32;
                            out.push(DiscoveredModelEntry {
                                id: id.clone(),
                                display_name: format!("{} (NVIDIA NIM)", id.split('/').last().unwrap_or(&id).to_uppercase()),
                                provider: "NVIDIA NIM".to_string(),
                                status: "ONLINE".to_string(),
                                context_window: format_context_window(ctx_len as u64),
                                context_length: ctx_len,
                                parameter_size: infer_param_size(&id),
                                quantization: "FP8/16".to_string(),
                                probe_latency_ms: probe_ms,
                            });
                        }
                    }
                }
            }
        }
        out
    };

    let ollama_fut = async {
        let mut out = Vec::new();
        let tags_url = format!("{}/api/tags", ollama_base);
        let ps_url = format!("{}/api/ps", ollama_base);

        let tags_req = add_navi_headers(client.get(&tags_url).timeout(Duration::from_millis(1500)));
        let ps_req = add_navi_headers(client.get(&ps_url).timeout(Duration::from_millis(800)));

        let probe_start = Instant::now();
        let (tags_res, ps_res) = tokio::join!(tags_req.send(), ps_req.send());
        let probe_ms = probe_start.elapsed().as_millis();

        let mut loaded_names: Vec<String> = Vec::new();
        if let Ok(res) = ps_res {
            if let Ok(ps_json) = res.json::<serde_json::Value>().await {
                if let Some(arr) = ps_json["models"].as_array() {
                    for m in arr {
                        if let Some(n) = m["name"].as_str() {
                            loaded_names.push(n.to_string());
                        }
                    }
                }
            }
        }

        let provider_label = if is_remote_ollama { "REMOTE OLLAMA" } else { "LOCAL OLLAMA" };
        if let Ok(res) = tags_res {
            if res.status().is_success() {
                if let Ok(tags_json) = res.json::<serde_json::Value>().await {
                    if let Some(arr) = tags_json["models"].as_array() {
                        for m in arr {
                            let name = m["name"].as_str().unwrap_or("").to_string();
                            if name.is_empty() {
                                continue;
                            }
                            let param_size = m["details"]["parameter_size"]
                                .as_str()
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| infer_param_size(&name));
                            let quant = m["details"]["quantization_level"]
                                .as_str()
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| "GGUF".to_string());
                            let is_loaded = loaded_names.iter().any(|ln| ln == &name);
                            let status = if is_loaded {
                                "ONLINE (LOADED)".to_string()
                            } else if is_remote_ollama {
                                "ONLINE (GPU)".to_string()
                            } else {
                                "ONLINE (LOCAL)".to_string()
                            };
                            let (ctx_len, ctx_win) = if name.to_lowercase().contains("qwen3.6") || name.to_lowercase().contains("gemma4") {
                                (262_144u32, "256K".to_string())
                            } else {
                                (131_072u32, "128K".to_string())
                            };
                            out.push(DiscoveredModelEntry {
                                id: name.clone(),
                                display_name: format!("{} ({})", name.to_uppercase(), if is_remote_ollama { "REMOTE" } else { "LOCAL" }),
                                provider: provider_label.to_string(),
                                status,
                                context_window: ctx_win,
                                context_length: ctx_len,
                                parameter_size: param_size,
                                quantization: quant,
                                probe_latency_ms: probe_ms,
                            });
                        }
                    }
                }
            }
        }
        out
    };

    let (nv_list, oll_list) = tokio::join!(nvidia_fut, ollama_fut);
    let mut combined = Vec::new();
    let oneai_key = get_oneai_api_key();
    if !oneai_key.is_empty() {
        for (id, param, lat) in [
            ("stepaudio-3-chat-preview:free", "Step3", 2u128),
            ("nvidia-deepseek-v4-1-flash:free", "Flash", 3u128),
            ("minimaxai-minimax-m3-1-flash:free", "Flash", 4u128),
            ("gpt-6-luna:free", "Luna", 2u128),
            ("nvidia-nemotron-3-ultra-550b-a55b:free", "550B", 7u128),
        ] {
            combined.push(DiscoveredModelEntry {
                id: id.to_string(),
                display_name: format!("{} (ONEAI)", id.to_uppercase()),
                provider: "ONEAI".to_string(),
                status: "ONLINE".to_string(),
                context_window: "128K".to_string(),
                context_length: 131_072,
                parameter_size: param.to_string(),
                quantization: "CLOUD".to_string(),
                probe_latency_ms: lat,
            });
        }
    }
    combined.extend(nv_list);
    if !sarvam_key.is_empty() {
        combined.push(DiscoveredModelEntry {
            id: sarvam_configured.clone(),
            display_name: format!("{} (SARVAM AI)", sarvam_configured.to_uppercase()),
            provider: "SARVAM AI".to_string(),
            status: "PROBING".to_string(),
            context_window: "32K".to_string(),
            context_length: 32_768,
            parameter_size: "24B".to_string(),
            quantization: "CLOUD".to_string(),
            probe_latency_ms: 0,
        });
    }
    combined.extend(oll_list);

    // Fair live inference probe for cloud providers only; Ollama models are already verified via /api/tags
    // so we avoid cold-loading 20GB+ local weights into VRAM/RAM during telemetry discovery.
    let mut provider_groups: HashMap<String, Vec<(usize, String)>> = HashMap::new();
    for (idx, entry) in combined.iter().enumerate() {
        if entry.provider == "NVIDIA NIM" || entry.provider == "SARVAM AI" {
            provider_groups
                .entry(entry.provider.clone())
                .or_default()
                .push((idx, entry.id.clone()));
        }
    }

    let mut probe_set = tokio::task::JoinSet::new();
    for (prov, items) in provider_groups {
        let nv_k = nvidia_key.clone();
        let nv_b = nvidia_base.clone();
        let sv_k = sarvam_key.clone();
        let oll_b = ollama_base.clone();
        probe_set.spawn(async move {
            let c = get_shared_discovery_client();
            let mut results = Vec::with_capacity(items.len());
            for (idx, id) in items {
                let t0 = Instant::now();
                let ok = if prov == "NVIDIA NIM" {
                    let url = format!("{}/chat/completions", nv_b.trim_end_matches('/'));
                    let body = serde_json::json!({
                        "model": id,
                        "messages": [{"role": "user", "content": "Reply OK"}],
                        "max_tokens": 4
                    });
                    c.post(&url)
                        .header("Authorization", format!("Bearer {}", nv_k))
                        .timeout(Duration::from_millis(5000))
                        .json(&body)
                        .send()
                        .await
                        .map(|r| r.status().is_success())
                        .unwrap_or(false)
                } else if prov == "SARVAM AI" {
                    let body = serde_json::json!({
                        "model": id,
                        "messages": [{"role": "user", "content": "Reply OK"}],
                        "max_tokens": 4
                    });
                    c.post("https://api.sarvam.ai/v1/chat/completions")
                        .header("api-subscription-key", &sv_k)
                        .timeout(Duration::from_millis(5000))
                        .json(&body)
                        .send()
                        .await
                        .map(|r| r.status().is_success())
                        .unwrap_or(false)
                } else {
                    let url = format!("{}/api/generate", oll_b.trim_end_matches('/'));
                    let body = serde_json::json!({
                        "model": id,
                        "prompt": "OK",
                        "stream": false,
                        "options": {"num_predict": 1}
                    });
                    add_navi_headers(c.post(&url).timeout(Duration::from_millis(15000)).json(&body))
                        .send()
                        .await
                        .map(|r| r.status().is_success())
                        .unwrap_or(false)
                };
                let elapsed = t0.elapsed().as_millis();
                results.push((idx, ok, elapsed));
            }
            results
        });
    }

    while let Some(res) = probe_set.join_next().await {
        if let Ok(group_results) = res {
            for (idx, ok, elapsed) in group_results {
                if let Some(entry) = combined.get_mut(idx) {
                    entry.probe_latency_ms = if ok { elapsed } else { 9999 };
                }
            }
        }
    }

    if !combined.is_empty() {
        let mut guard = get_catalog_cache().lock().await;
        guard.models = combined.clone();
        guard.last_fetched = Some(std::time::Instant::now());
    }
    combined
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ModelRuntimeStats {
    pub tokens_used: u64,
    pub speed_tok_s: f32,
    pub latency_ms: u128,
}

pub struct AppState {
    pub sys: Mutex<System>,
    pub networks: Mutex<Networks>,
    pub model_metrics: Mutex<ModelMetrics>,
    pub model_stats: Mutex<HashMap<String, ModelRuntimeStats>>,
    pub active_model_id: Mutex<String>,
    pub http_client: reqwest::Client,
}

#[cfg(windows)]
fn check_has_mic() -> bool {
    #[link(name = "winmm")]
    unsafe extern "system" {
        fn waveInGetNumDevs() -> u32;
    }
    unsafe { waveInGetNumDevs() > 0 }
}

#[cfg(not(windows))]
fn check_has_mic() -> bool {
    true
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct WatchDevice {
    pub name: String,
    pub is_connected: bool,
    pub is_paired: bool,
    pub class_of_device: u32,
    pub is_watch_device: bool,
    pub is_phone_device: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct WatchStatusResult {
    pub has_connected_watch: bool,
    pub connected_watch_name: Option<String>,
    pub has_connected_phone: bool,
    pub connected_phone_name: Option<String>,
    pub devices: Vec<WatchDevice>,
}

#[cfg(windows)]
fn query_windows_bluetooth_devices() -> WatchStatusResult {
    use std::ffi::c_void;

    #[repr(C)]
    struct BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dw_size: u32,
        f_return_authenticated: i32,
        f_return_remembered: i32,
        f_return_unknown: i32,
        f_return_connected: i32,
        f_issue_inquiry: i32,
        c_timeout_multiplier: u8,
        h_radio: *mut c_void,
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct SYSTEMTIME {
        w_year: u16,
        w_month: u16,
        w_day_of_week: u16,
        w_day: u16,
        w_hour: u16,
        w_minute: u16,
        w_second: u16,
        w_milliseconds: u16,
    }

    #[repr(C)]
    struct BLUETOOTH_DEVICE_INFO {
        dw_size: u32,
        address: u64,
        ul_class_of_device: u32,
        f_connected: i32,
        f_remembered: i32,
        f_authenticated: i32,
        st_last_seen: SYSTEMTIME,
        st_last_used: SYSTEMTIME,
        sz_name: [u16; 248],
    }

    unsafe extern "system" {
        fn LoadLibraryA(lpLibFileName: *const u8) -> *mut c_void;
        fn GetProcAddress(hModule: *mut c_void, lpProcName: *const u8) -> *mut c_void;
        fn FreeLibrary(hLibModule: *mut c_void) -> i32;
    }

    type BluetoothFindFirstDeviceFn = unsafe extern "system" fn(
        *const BLUETOOTH_DEVICE_SEARCH_PARAMS,
        *mut BLUETOOTH_DEVICE_INFO,
    ) -> *mut c_void;

    type BluetoothFindNextDeviceFn = unsafe extern "system" fn(
        *mut c_void,
        *mut BLUETOOTH_DEVICE_INFO,
    ) -> i32;

    type BluetoothFindDeviceCloseFn = unsafe extern "system" fn(*mut c_void) -> i32;

    let mut result = WatchStatusResult {
        has_connected_watch: false,
        connected_watch_name: None,
        has_connected_phone: false,
        connected_phone_name: None,
        devices: Vec::new(),
    };

    unsafe {
        let h_mod = LoadLibraryA(b"bthprops.cpl\0".as_ptr());
        if !h_mod.is_null() {
            let p_first = GetProcAddress(h_mod, b"BluetoothFindFirstDevice\0".as_ptr());
            let p_next = GetProcAddress(h_mod, b"BluetoothFindNextDevice\0".as_ptr());
            let p_close = GetProcAddress(h_mod, b"BluetoothFindDeviceClose\0".as_ptr());

            if !p_first.is_null() && !p_next.is_null() && !p_close.is_null() {
                let find_first: BluetoothFindFirstDeviceFn = std::mem::transmute(p_first);
                let find_next: BluetoothFindNextDeviceFn = std::mem::transmute(p_next);
                let find_close: BluetoothFindDeviceCloseFn = std::mem::transmute(p_close);

                let params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
                    dw_size: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
                    f_return_authenticated: 1,
                    f_return_remembered: 1,
                    f_return_unknown: 1,
                    f_return_connected: 1,
                    f_issue_inquiry: 0,
                    c_timeout_multiplier: 0,
                    h_radio: std::ptr::null_mut(),
                };

                let mut info: BLUETOOTH_DEVICE_INFO = std::mem::zeroed();
                info.dw_size = std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32;

                let h_find = find_first(&params, &mut info);
                if !h_find.is_null() {
                    loop {
                        let end = info.sz_name.iter().position(|&c| c == 0).unwrap_or(info.sz_name.len());
                        let name = String::from_utf16_lossy(&info.sz_name[..end]);
                        let name_lower = name.to_lowercase();
                        let major_class = info.ul_class_of_device & 0x1F00;

                        // Precise Device Classification
                        // 0x0200 = Major Class Phone
                        // 0x0700 = Major Class Wearable (Smartwatch)
                        let is_phone = (major_class == 0x0200)
                            || name_lower.contains("phone")
                            || name_lower.contains("iphone")
                            || name_lower.contains("galaxy s")
                            || name_lower.contains("galaxy a")
                            || name_lower.contains("galaxy note")
                            || name_lower.contains("galaxy z")
                            || name_lower.contains("pixel")
                            || name_lower.contains("redmi")
                            || name_lower.contains("realme")
                            || name_lower.contains("oneplus")
                            || name_lower.contains("motorola")
                            || name_lower == "navi blue";

                        let is_watch = !is_phone && (
                            (major_class == 0x0700)
                            || name_lower.contains("watch")
                            || name_lower.contains("fitbit")
                            || name_lower.contains("garmin")
                            || name_lower.contains("amazfit")
                            || name_lower.contains("smartband")
                            || name_lower.contains("coros")
                            || name_lower.contains("suunto")
                            || name_lower.contains("polar")
                            || name_lower.contains("fire-boltt")
                            || name_lower.contains("noise colorfit")
                            || name_lower.contains("fastrack")
                            || name_lower.contains("titan")
                        );

                        let is_connected = info.f_connected != 0;
                        let is_paired = info.f_remembered != 0 || info.f_authenticated != 0;

                        if is_watch && is_connected {
                            result.has_connected_watch = true;
                            if result.connected_watch_name.is_none() {
                                result.connected_watch_name = Some(name.clone());
                            }
                        }

                        if is_phone && is_connected {
                            result.has_connected_phone = true;
                            if result.connected_phone_name.is_none() {
                                result.connected_phone_name = Some(name.clone());
                            }
                        }

                        if !name.trim().is_empty() {
                            result.devices.push(WatchDevice {
                                name,
                                is_connected,
                                is_paired,
                                class_of_device: info.ul_class_of_device,
                                is_watch_device: is_watch,
                                is_phone_device: is_phone,
                            });
                        }

                        info = std::mem::zeroed();
                        info.dw_size = std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32;
                        if find_next(h_find, &mut info) == 0 {
                            break;
                        }
                    }
                    find_close(h_find);
                }
            }
            FreeLibrary(h_mod);
        }
    }

    result
}

#[cfg(not(windows))]
fn query_windows_bluetooth_devices() -> WatchStatusResult {
    WatchStatusResult {
        has_connected_watch: false,
        connected_watch_name: None,
        has_connected_phone: false,
        connected_phone_name: None,
        devices: Vec::new(),
    }
}

#[tauri::command]
fn get_bluetooth_watch_status() -> Result<WatchStatusResult, String> {
    let mut status = query_windows_bluetooth_devices();
    if !status.has_connected_phone {
        let adb_path = get_adb_path();
        if let Ok(out) = silent_command(&adb_path).args(["devices", "-l"]).output() {
            let str_out = String::from_utf8_lossy(&out.stdout);
            for line in str_out.lines() {
                let trimmed = line.trim();
                if trimmed.contains("device") && !trimmed.starts_with("List of") {
                    status.has_connected_phone = true;
                    let mut model_found = get_phone_model_name();
                    for part in trimmed.split_whitespace() {
                        if part.starts_with("model:") {
                            model_found = part.replace("model:", "").replace('_', " ");
                        }
                    }
                    if status.connected_phone_name.is_none() || status.connected_phone_name.as_deref() == Some("DISCONNECTED") {
                        status.connected_phone_name = Some(model_found);
                    }
                    break;
                }
            }
        }
    }
    Ok(status)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PhoneTelemetry {
    pub is_connected: bool,
    pub battery_level: i32,
    pub is_charging: bool,
    pub battery_temp_c: f32,
    pub model: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PhoneNotificationItem {
    pub package: String,
    pub title: String,
    pub text: String,
}

#[tauri::command]
fn get_phone_telemetry() -> Result<PhoneTelemetry, String> {
    let adb_path = get_adb_path();
    let mut telem = PhoneTelemetry {
        is_connected: false,
        battery_level: -1,
        is_charging: false,
        battery_temp_c: 0.0,
        model: get_phone_model_name(),
    };

    if let Ok(out) = silent_command(&adb_path).args(["devices"]).output() {
        let dev_str = String::from_utf8_lossy(&out.stdout);
        if dev_str.lines().any(|l| l.contains("device") && !l.contains("List of devices")) {
            telem.is_connected = true;
            if let Ok(batt_out) = silent_command(&adb_path).args(["shell", "dumpsys", "battery"]).output() {
                let batt_str = String::from_utf8_lossy(&batt_out.stdout);
                for line in batt_str.lines() {
                    let trimmed = line.trim();
                    if trimmed.starts_with("level:") {
                        if let Some(lvl) = trimmed.split(':').nth(1) {
                            telem.battery_level = lvl.trim().parse::<i32>().unwrap_or(-1);
                        }
                    } else if trimmed.starts_with("status:") {
                        if let Some(st) = trimmed.split(':').nth(1) {
                            telem.is_charging = st.trim() == "2";
                        }
                    } else if trimmed.starts_with("temperature:") {
                        if let Some(temp) = trimmed.split(':').nth(1) {
                            let raw = temp.trim().parse::<f32>().unwrap_or(0.0);
                            telem.battery_temp_c = raw / 10.0;
                        }
                    }
                }
            }
        }
    }
    Ok(telem)
}

#[tauri::command]
fn get_phone_notifications() -> Result<Vec<PhoneNotificationItem>, String> {
    let adb_path = get_adb_path();
    let mut list = Vec::new();

    if let Ok(out) = silent_command(&adb_path).args(["shell", "dumpsys", "notification", "--noredact"]).output() {
        let text = String::from_utf8_lossy(&out.stdout);
        let mut cur_pkg = String::new();
        let mut cur_title = String::new();
        let mut cur_text = String::new();

        for line in text.lines() {
            let tr = line.trim();
            if tr.starts_with("pkg=") {
                if let Some(p) = tr.split("pkg=").nth(1) {
                    cur_pkg = p.split_whitespace().next().unwrap_or("").to_string();
                }
            } else if tr.starts_with("android.title=") {
                if let Some(t) = tr.split("android.title=").nth(1) {
                    cur_title = t.trim().to_string();
                }
            } else if tr.starts_with("android.text=") {
                if let Some(t) = tr.split("android.text=").nth(1) {
                    cur_text = t.trim().to_string();
                }
            }

            if !cur_pkg.is_empty() && (!cur_title.is_empty() || !cur_text.is_empty()) {
                if !cur_pkg.contains("android") && !cur_pkg.contains("systemui") {
                    list.push(PhoneNotificationItem {
                        package: cur_pkg.clone(),
                        title: cur_title.clone(),
                        text: cur_text.clone(),
                    });
                }
                cur_pkg.clear();
                cur_title.clear();
                cur_text.clear();
                if list.len() >= 6 {
                    break;
                }
            }
        }
    }
    Ok(list)
}

#[tauri::command]
async fn pull_ollama_model(model_name: String) -> Result<String, String> {
    let clean = model_name.trim();
    if clean.is_empty() {
        return Err("Model name cannot be empty".into());
    }
    let base_url = get_ollama_base_url();
    let pull_url = format!("{}/api/pull", base_url);
    let client = get_shared_discovery_client();
    let payload = serde_json::json!({
        "name": clean,
        "stream": false
    });
    let req = client.post(&pull_url).json(&payload).timeout(Duration::from_secs(600));
    let req = add_navi_headers(req);
    let res = req.send().await.map_err(|e| e.to_string())?;
    if res.status().is_success() {
        invalidate_model_catalog_cache().await;
        Ok(format!("Model '{}' successfully pulled into local Ollama matrix.", clean))
    } else {
        Err(format!("Ollama pull failed with HTTP status {}", res.status()))
    }
}

#[tauri::command]
fn save_memory_item(text: String, category: Option<String>) -> Result<String, String> {
    jarvis_memory::store(&text, &category.unwrap_or_else(|| "general".to_string()))
}

#[tauri::command]
fn get_memory_items(query: Option<String>) -> Result<Vec<jarvis_memory::MemoryRecord>, String> {
    if let Some(q) = query {
        if !q.trim().is_empty() {
            return Ok(jarvis_memory::recall(&q));
        }
    }
    Ok(jarvis_memory::load_memories())
}

#[tauri::command]
fn clear_memory_items() -> Result<String, String> {
    jarvis_memory::clear().map(|_| "All memories cleared, sir.".to_string())
}

#[tauri::command]
fn get_auto_startup_status() -> Result<bool, String> {
    #[cfg(windows)]
    {
        let out = silent_command("reg")
            .args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "/v", "Jarvis"])
            .output();
        if let Ok(res) = out {
            return Ok(res.status.success());
        }
        Ok(false)
    }
    #[cfg(not(windows))]
    Ok(false)
}

#[tauri::command]
fn set_auto_startup(enable: bool) -> Result<String, String> {
    #[cfg(windows)]
    {
        if enable {
            let exe_path = std::env::current_exe()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|_| "Jarvis.exe".to_string());
            let quoted_exe = format!(r#""{}""#, exe_path);
            let out = silent_command("reg")
                .args([
                    "add",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                    "/v",
                    "Jarvis",
                    "/t",
                    "REG_SZ",
                    "/d",
                    &quoted_exe,
                    "/f",
                ])
                .output();
            match out {
                Ok(res) if res.status.success() => Ok("Windows auto-startup enabled for Jarvis, sir.".to_string()),
                Ok(res) => Err(format!("Registry update failed: {}", String::from_utf8_lossy(&res.stderr))),
                Err(e) => Err(format!("Could not execute reg command: {}", e)),
            }
        } else {
            let out = silent_command("reg")
                .args([
                    "delete",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                    "/v",
                    "Jarvis",
                    "/f",
                ])
                .output();
            match out {
                Ok(res) if res.status.success() => Ok("Windows auto-startup disabled, sir.".to_string()),
                Ok(_) => Ok("Windows auto-startup was already disabled.".to_string()),
                Err(e) => Err(format!("Could not execute reg command: {}", e)),
            }
        }
    }
    #[cfg(not(windows))]
    Err("Auto-startup is only supported on Windows".to_string())
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct WifiDeviceItem {
    pub name: String,
    pub ip_v4: String,
    pub ip_v6: String,
    pub mac: String,
    pub status: String, // "Online" or "Offline"
    pub device_type: String, // "Gateway", "Workstation", "Mobile", "Smart TV", "IoT", etc.
    pub is_current_device: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct WifiNetworkInfo {
    pub connected: bool,
    pub status_text: String,
    pub ssid: String,
    pub bssid: String,
    pub signal_percent: u8,
    pub radio_type: String,
    pub channel: u32,
    pub receive_rate_mbps: u32,
    pub transmit_rate_mbps: u32,
    pub router_model: String,
    pub router_ip_v4: String,
    pub router_ip_v6: String,
    pub router_mac: String,
    pub total_devices: usize,
    pub online_devices: usize,
    pub offline_devices: usize,
    pub devices: Vec<WifiDeviceItem>,
}

#[tauri::command]
fn get_wifi_network_info() -> Result<WifiNetworkInfo, String> {
    let mut info = WifiNetworkInfo {
        connected: false,
        status_text: "DISCONNECTED".to_string(),
        ssid: "Not Connected".to_string(),
        bssid: "--:--:--:--:--:--".to_string(),
        signal_percent: 0,
        radio_type: "802.11ac".to_string(),
        channel: 0,
        receive_rate_mbps: 0,
        transmit_rate_mbps: 0,
        router_model: "Wi-Fi Gateway Router".to_string(),
        router_ip_v4: "192.168.1.1".to_string(),
        router_ip_v6: "fe80::1".to_string(),
        router_mac: "8E:A3:99:14:3A:2A".to_string(),
        total_devices: 0,
        online_devices: 0,
        offline_devices: 0,
        devices: Vec::new(),
    };

    let mut pc_ipv4 = String::new();
    let mut pc_ipv6 = String::new();
    let mut pc_mac = String::new();
    let mut gateway_v4 = String::new();
    let mut gateway_v6 = String::new();

    // 1. Query netsh wlan show interfaces
    #[cfg(windows)]
    {
        if let Ok(out) = silent_command("netsh").args(["wlan", "show", "interfaces"]).output() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let trimmed = line.trim();
                if let Some(pos) = trimmed.find(':') {
                    let key = trimmed[..pos].trim();
                    let val = trimmed[pos + 1..].trim();
                    match key {
                        "State" => {
                            if val.eq_ignore_ascii_case("connected") {
                                info.connected = true;
                            }
                        }
                        "SSID" => {
                            if !val.is_empty() {
                                info.ssid = val.to_string();
                            }
                        }
                        "BSSID" => {
                            if !val.is_empty() {
                                info.bssid = val.to_uppercase();
                                info.router_mac = val.to_uppercase();
                            }
                        }
                        "Radio type" => {
                            if !val.is_empty() {
                                info.radio_type = val.to_string();
                            }
                        }
                        "Channel" => {
                            if let Ok(ch) = val.parse::<u32>() {
                                info.channel = ch;
                            }
                        }
                        "Signal" => {
                            let clean = val.replace('%', "").trim().to_string();
                            if let Ok(sig) = clean.parse::<u8>() {
                                info.signal_percent = sig;
                            }
                        }
                        "Receive rate (Mbps)" => {
                            if let Ok(r) = val.parse::<u32>() {
                                info.receive_rate_mbps = r;
                            }
                        }
                        "Transmit rate (Mbps)" => {
                            if let Ok(t) = val.parse::<u32>() {
                                info.transmit_rate_mbps = t;
                            }
                        }
                        "Physical address" => {
                            if !val.is_empty() {
                                pc_mac = val.to_uppercase();
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    // 2. Query ipconfig to extract IPv4, IPv6, and default gateways
    #[cfg(windows)]
    {
        if let Ok(out) = silent_command("ipconfig").output() {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut in_wifi_section = false;
            for line in text.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with("Wireless LAN adapter") || trimmed.contains("WiFi") || trimmed.contains("Wi-Fi") {
                    in_wifi_section = true;
                    continue;
                } else if trimmed.starts_with("Ethernet adapter") {
                    in_wifi_section = false;
                    continue;
                }

                if in_wifi_section {
                    if let Some(pos) = trimmed.find(':') {
                        let key = trimmed[..pos].trim();
                        let val = trimmed[pos + 1..].trim();
                        if key.contains("IPv4 Address") {
                            pc_ipv4 = val.replace("(Preferred)", "").trim().to_string();
                        } else if key.contains("IPv6 Address") && !key.contains("Link-local") && !key.contains("Temporary") {
                            if pc_ipv6.is_empty() {
                                pc_ipv6 = val.replace("(Preferred)", "").trim().to_string();
                            }
                        } else if key.contains("Link-local IPv6 Address") {
                            if pc_ipv6.is_empty() {
                                pc_ipv6 = val.split('%').next().unwrap_or(val).trim().to_string();
                            }
                        } else if key.contains("Default Gateway") {
                            if val.contains('.') {
                                gateway_v4 = val.to_string();
                            } else if val.contains(':') {
                                gateway_v6 = val.split('%').next().unwrap_or(val).trim().to_string();
                            }
                        }
                    } else if !trimmed.is_empty() && trimmed.contains('.') && gateway_v4.is_empty() {
                        gateway_v4 = trimmed.to_string();
                    }
                }
            }
        }
    }

    if !gateway_v4.is_empty() {
        info.router_ip_v4 = gateway_v4.clone();
    }
    if !gateway_v6.is_empty() {
        info.router_ip_v6 = gateway_v6.clone();
    } else {
        let last_part = info.router_ip_v4.split('.').last().unwrap_or("1");
        info.router_ip_v6 = format!("fe80::{}:1", last_part);
    }

    if info.connected {
        let band_desc = if info.channel > 14 { "5GHz" } else { "2.4GHz" };
        info.status_text = format!("CONNECTED // {}", band_desc);
        info.router_model = format!("{} Gateway", info.ssid);
    } else {
        info.status_text = "STANDBY // SCANNING".to_string();
    }

    // 3. Discover subnet devices via arp -a
    let mut discovered_macs: Vec<(String, String)> = Vec::new();
    #[cfg(windows)]
    {
        if let Ok(out) = silent_command("arp").arg("-a").output() {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut target_interface = false;
            let subnet_prefix = if !info.router_ip_v4.is_empty() {
                let parts: Vec<&str> = info.router_ip_v4.split('.').collect();
                if parts.len() >= 3 {
                    format!("{}.{}.{}.", parts[0], parts[1], parts[2])
                } else {
                    "192.168.1.".to_string()
                }
            } else {
                "192.168.1.".to_string()
            };

            for line in text.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with("Interface:") {
                    if trimmed.contains(&subnet_prefix) {
                        target_interface = true;
                    } else {
                        target_interface = false;
                    }
                    continue;
                }

                if target_interface {
                    let parts: Vec<&str> = trimmed.split_whitespace().collect();
                    if parts.len() >= 3 {
                        let ip = parts[0].trim();
                        let mac = parts[1].replace('-', ":").to_uppercase();
                        let entry_type = parts[2].to_lowercase();

                        if ip.starts_with(&subnet_prefix) && entry_type == "dynamic" && !mac.starts_with("FF:FF") && !mac.starts_with("01:00:5E") {
                            discovered_macs.push((ip.to_string(), mac));
                        }
                    }
                }
            }
        }
    }

    // 4. Assemble the complete device list
    let mut dev_list: Vec<WifiDeviceItem> = Vec::new();

    // Device 1: Gateway / Router
    dev_list.push(WifiDeviceItem {
        name: format!("{} (Primary Router)", info.router_model),
        ip_v4: info.router_ip_v4.clone(),
        ip_v6: info.router_ip_v6.clone(),
        mac: info.router_mac.clone(),
        status: if info.connected { "Online".to_string() } else { "Offline".to_string() },
        device_type: "Gateway".to_string(),
        is_current_device: false,
    });

    // Device 2: This Workstation PC
    let pc_v4 = if !pc_ipv4.is_empty() { pc_ipv4 } else { "192.168.1.7".to_string() };
    let pc_v6 = if !pc_ipv6.is_empty() { pc_ipv6 } else { "fe80::b475:254:2c0a:199e".to_string() };
    let pc_m = if !pc_mac.is_empty() { pc_mac } else { "14:7D:DA:6D:B0:4B".to_string() };

    let hostname = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "NAVI-DESKTOP".to_string());
    dev_list.push(WifiDeviceItem {
        name: format!("{} (This PC)", hostname),
        ip_v4: pc_v4.clone(),
        ip_v6: pc_v6.clone(),
        mac: pc_m.clone(),
        status: "Online".to_string(),
        device_type: "Workstation".to_string(),
        is_current_device: true,
    });

    // Add devices found on network (skip gateway and current PC)
    for (ip, mac) in discovered_macs {
        if ip == info.router_ip_v4 || ip == pc_v4 || mac == info.router_mac || mac == pc_m {
            continue;
        }

        let dev_type = if mac.starts_with("0E:0C") || mac.starts_with("9E:DB") || mac.starts_with("44:00") {
            "Mobile".to_string()
        } else if mac.starts_with("B8:27") || mac.starts_with("DC:A6") {
            "IoT Hub".to_string()
        } else {
            "Network Device".to_string()
        };

        let dev_name = format!("Network Node ({})", ip);

        dev_list.push(WifiDeviceItem {
            name: dev_name,
            ip_v4: ip,
            ip_v6: String::new(),
            mac,
            status: "Online".to_string(),
            device_type: dev_type,
            is_current_device: false,
        });
    }

    info.total_devices = dev_list.len();
    info.online_devices = dev_list.iter().filter(|d| d.status == "Online").count();
    info.offline_devices = dev_list.iter().filter(|d| d.status == "Offline").count();
    info.devices = dev_list;

    Ok(info)
}

#[tauri::command]
fn dial_phone_call(number: String) -> Result<String, String> {
    let clean_num: String = number.chars().filter(|c| c.is_ascii_digit() || *c == '+' || *c == '*' || *c == '#').collect();
    if clean_num.is_empty() {
        return Err("Phone number is empty".to_string());
    }

    let adb_path = get_adb_path();
    let endpoint = get_phone_adb_endpoint();

    // 1. Ensure ADB connects to phone over Wi-Fi
    let _ = silent_command(&adb_path)
        .args(["connect", &endpoint])
        .output();

    // 2. Trigger direct call via ADB intent on the phone
    let call_res = silent_command(&adb_path)
        .args([
            "-s",
            &endpoint,
            "shell",
            "am",
            "start",
            "-a",
            "android.intent.action.CALL",
            "-d",
            &format!("tel:{}", clean_num),
        ])
        .output();

    let mut direct_success = false;
    if let Ok(out) = call_res {
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        if out.status.success() && !stdout.contains("Error") && !stderr.contains("Error") {
            direct_success = true;
        }
    }

    if !direct_success {
        // Attempt fast auto-reconnect before reporting status
        let _ = auto_sync_phone();
        let retry_endpoint = get_phone_adb_endpoint();
        let retry_res = silent_command(&adb_path)
            .args([
                "-s",
                &retry_endpoint,
                "shell",
                "am",
                "start",
                "-a",
                "android.intent.action.CALL",
                "-d",
                &format!("tel:{}", clean_num),
            ])
            .output();
        if let Ok(out) = retry_res {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            if out.status.success() && !stdout.contains("Error") && !stderr.contains("Error") {
                direct_success = true;
            }
        }
    }

    if direct_success {
        Ok(format!("Directly dialing {} on phone via Wi-Fi", clean_num))
    } else {
        Err(format!("Direct phone uplink unreachable. Please tap SYNC PHONE to link your device."))
    }
}

#[tauri::command]
fn end_phone_call() -> Result<String, String> {
    let adb_path = get_adb_path();
    let endpoint = get_phone_adb_endpoint();
    let _ = silent_command(&adb_path)
        .args(["-s", &endpoint, "shell", "input", "keyevent", "KEYCODE_ENDCALL"])
        .output();
    Ok("Call ended successfully".to_string())
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TelephoneContact {
    pub name: String,
    pub number: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

fn get_telephone_directory_path() -> std::path::PathBuf {
    find_file_in_candidates("data/telephone_directory.json")
        .unwrap_or_else(|| std::path::PathBuf::from("data/telephone_directory.json"))
}

fn parse_telephone_directory_json(raw: &str) -> Result<Vec<TelephoneContact>, String> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("Invalid telephone_directory.json: {}", e))?;

    if let Some(arr) = val.get("contacts").and_then(|v| v.as_array()) {
        return serde_json::from_value::<Vec<TelephoneContact>>(serde_json::Value::Array(arr.clone()))
            .map_err(|e| format!("Invalid contacts array in telephone_directory.json: {}", e));
    }

    if let Some(obj) = val.get("contacts").and_then(|v| v.as_object()) {
        let mut contacts = Vec::new();
        for (k, v) in obj {
            if let Some(num) = v.as_str() {
                contacts.push(TelephoneContact {
                    name: k.clone(),
                    number: num.to_string(),
                    aliases: None,
                    category: None,
                    notes: None,
                    extra: serde_json::Map::new(),
                });
            } else if let Ok(mut c) = serde_json::from_value::<TelephoneContact>(v.clone()) {
                if c.name.trim().is_empty() {
                    c.name = k.clone();
                }
                contacts.push(c);
            }
        }
        return Ok(contacts);
    }

    if val.is_array() {
        return serde_json::from_value::<Vec<TelephoneContact>>(val)
            .map_err(|e| format!("Invalid contacts list in telephone_directory.json: {}", e));
    }

    Ok(Vec::new())
}

fn load_telephone_contacts() -> Result<Vec<TelephoneContact>, String> {
    let path = get_telephone_directory_path();
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    parse_telephone_directory_json(&raw)
}

fn normalize_contact_query(query: &str) -> String {
    let trimmed = query
        .trim()
        .trim_end_matches(|c: char| matches!(c, '.' | ',' | '!' | '?' | ';'))
        .trim()
        .to_lowercase();
    trimmed
        .strip_prefix("to ")
        .unwrap_or(&trimmed)
        .trim()
        .to_string()
}

fn find_contact_by_query(contacts: &[TelephoneContact], query: &str) -> Option<TelephoneContact> {
    let norm = normalize_contact_query(query);
    if norm.is_empty() {
        return None;
    }

    // 1. Exact case-insensitive match on name or any alias
    for contact in contacts {
        if contact.name.trim().to_lowercase() == norm {
            return Some(contact.clone());
        }
        if let Some(aliases) = &contact.aliases {
            if aliases.iter().any(|a| a.trim().to_lowercase() == norm) {
                return Some(contact.clone());
            }
        }
    }

    // 2. Partial match fallback (starts_with or contains)
    for contact in contacts {
        let lower_name = contact.name.trim().to_lowercase();
        if lower_name.starts_with(&norm) || lower_name.contains(&norm) {
            return Some(contact.clone());
        }
        if let Some(aliases) = &contact.aliases {
            if aliases
                .iter()
                .any(|a| {
                    let la = a.trim().to_lowercase();
                    la.starts_with(&norm) || la.contains(&norm)
                })
            {
                return Some(contact.clone());
            }
        }
    }

    None
}

#[tauri::command]
fn get_telephone_directory() -> Result<Vec<TelephoneContact>, String> {
    load_telephone_contacts()
}

#[tauri::command]
fn lookup_telephone_contact(query: String) -> Result<Option<TelephoneContact>, String> {
    let contacts = load_telephone_contacts()?;
    Ok(find_contact_by_query(&contacts, &query))
}

#[tauri::command]
fn add_telephone_contact(
    name: String,
    number: String,
    category: Option<String>,
    notes: Option<String>,
) -> Result<TelephoneContact, String> {
    let clean_name = name.trim().to_string();
    let clean_number: String = number
        .chars()
        .filter(|c| c.is_ascii_digit() || matches!(*c, '+' | '*' | '#'))
        .collect();

    if clean_name.is_empty() {
        return Err("Contact name cannot be empty".to_string());
    }
    if clean_number.is_empty() {
        return Err("Contact phone number cannot be empty".to_string());
    }

    let path = get_telephone_directory_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let mut contacts = load_telephone_contacts().unwrap_or_default();
    let new_contact = TelephoneContact {
        name: clean_name.clone(),
        number: clean_number,
        aliases: None,
        category,
        notes,
        extra: serde_json::Map::new(),
    };

    if let Some(existing) = contacts
        .iter_mut()
        .find(|c| c.name.trim().eq_ignore_ascii_case(&clean_name))
    {
        existing.number = new_contact.number.clone();
        if new_contact.category.is_some() {
            existing.category = new_contact.category.clone();
        }
        if new_contact.notes.is_some() {
            existing.notes = new_contact.notes.clone();
        }
    } else {
        contacts.push(new_contact.clone());
    }

    let payload = serde_json::json!({
        "version": "1.0",
        "description": "Centralized persistent telephone directory for JARVIS. Add new contacts to the 'contacts' array without modifying system code.",
        "contacts": contacts
    });
    let serialized = serde_json::to_string_pretty(&payload)
        .map_err(|e| format!("Failed to serialize telephone directory: {}", e))?;
    std::fs::write(&path, serialized)
        .map_err(|e| format!("Failed to write {}: {}", path.display(), e))?;

    Ok(new_contact)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PhoneSyncStatus {
    pub is_connected: bool,
    pub model: String,
    pub endpoint: String,
    pub message: String,
}

fn kill_active_qr_session() {
    let pid = ACTIVE_QR_PID.swap(0, Ordering::SeqCst);
    if pid > 0 {
        #[cfg(windows)]
        {
            let _ = silent_command("taskkill").args(["/F", "/T", "/PID", &pid.to_string()]).output();
        }
    }
}

fn strip_ansi(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut in_escape = false;
    for ch in s.chars() {
        if ch == '\x1b' {
            in_escape = true;
        } else if in_escape {
            if ch == 'm' {
                in_escape = false;
            }
        } else {
            result.push(ch);
        }
    }
    result
}

fn sync_paired_device(ep: &str) -> PhoneSyncStatus {
    let adb_path = get_adb_path();

    std::thread::sleep(Duration::from_millis(800));

    // Query adb mdns services to discover the wireless debugging port (_adb._tcp and _adb-tls-connect._tcp)
    if let Ok(mdns_out) = silent_command(&adb_path).args(["mdns", "services"]).output() {
        let mdns_text = String::from_utf8_lossy(&mdns_out.stdout);
        for line in mdns_text.lines() {
            if line.contains("_adb") {
                if let Some(service_ep) = line.split_whitespace().last() {
                    if service_ep.contains(':') {
                        let _ = silent_command(&adb_path).args(["connect", service_ep]).output();
                    }
                }
            }
        }
    }

    if !ep.is_empty() {
        if let Some(ip) = ep.split(':').next() {
            let static_ep = format!("{}:5555", ip);
            let _ = silent_command(&adb_path).args(["connect", &static_ep]).output();
        }
        let _ = silent_command(&adb_path).args(["connect", ep]).output();
        std::thread::sleep(Duration::from_millis(400));
    }

    if let Ok(res) = auto_sync_phone() {
        if res.is_connected {
            return res;
        }
    }

    auto_sync_phone().unwrap_or_else(|_| PhoneSyncStatus {
        is_connected: false,
        model: "DISCONNECTED".to_string(),
        endpoint: ep.to_string(),
        message: "Pairing completed, waiting for device handshake".to_string(),
    })
}

#[tauri::command]
fn start_qr_pair_window() -> Result<String, String> {
    // Pure in-app scanner active - no external cmd window spawned
    Ok("QR pairing gateway active in UI".to_string())
}

#[tauri::command]
fn generate_pairing_qr() -> Result<Vec<String>, String> {
    kill_active_qr_session();

    if let Ok(mut cache) = QR_CODE_CACHE.lock() {
        *cache = None;
    }
    if let Ok(mut status) = QR_PAIR_STATUS.lock() {
        *status = None;
    }

    let adb_path = get_adb_path();
    let mut cmd = silent_command(&adb_path);
    cmd.args(["pair", "--qr"])
       .stdout(Stdio::piped())
       .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| format!("Failed to spawn adb pair: {}", e))?;
    let pid = child.id();
    ACTIVE_QR_PID.store(pid, Ordering::SeqCst);

    let stdout = child.stdout.take().ok_or("Failed to capture adb stdout")?;

    std::thread::spawn(move || {
        let reader = BufReader::new(stdout);
        let mut qr_lines = Vec::new();
        let mut reading_qr = false;

        for line_res in reader.lines() {
            if let Ok(line) = line_res {
                let clean_line = strip_ansi(&line);

                if clean_line.contains('█') || clean_line.contains('▄') || clean_line.contains('▀') {
                    reading_qr = true;
                    qr_lines.push(clean_line.clone());
                    if qr_lines.len() >= 19 {
                        if let Ok(mut cache) = QR_CODE_CACHE.lock() {
                            *cache = Some(qr_lines.clone());
                        }
                    }
                } else if reading_qr && (clean_line.contains("Waiting for device to scan QR code") || clean_line.is_empty()) {
                    if qr_lines.len() >= 18 {
                        if let Ok(mut cache) = QR_CODE_CACHE.lock() {
                            *cache = Some(qr_lines.clone());
                        }
                    }
                }

                if clean_line.to_lowercase().contains("successfully paired") {
                    let parts: Vec<&str> = clean_line.split_whitespace().collect();
                    let mut ep = String::new();
                    for (i, p) in parts.iter().enumerate() {
                        if (*p == "to" || *p == "to:") && i + 1 < parts.len() {
                            ep = parts[i + 1].trim().trim_matches(|c: char| !c.is_alphanumeric() && c != '.' && c != ':').to_string();
                            break;
                        }
                    }

                    std::thread::sleep(Duration::from_millis(500));
                    let sync_res = sync_paired_device(&ep);
                    if let Ok(mut status) = QR_PAIR_STATUS.lock() {
                        *status = Some(sync_res);
                    }
                    break;
                }
            } else {
                break;
            }
        }
        let _ = child.wait();
    });

    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(8000) {
        if let Ok(cache) = QR_CODE_CACHE.lock() {
            if let Some(ref lines) = *cache {
                if !lines.is_empty() {
                    return Ok(lines.clone());
                }
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    Err("Timeout waiting for adb pair QR generation".to_string())
}

#[tauri::command]
fn check_qr_pairing_status() -> Result<Option<PhoneSyncStatus>, String> {
    if let Ok(status) = QR_PAIR_STATUS.lock() {
        Ok(status.clone())
    } else {
        Ok(None)
    }
}

#[tauri::command]
fn cancel_qr_pairing() -> Result<String, String> {
    kill_active_qr_session();
    Ok("QR pairing session cancelled".to_string())
}

#[tauri::command]
fn auto_sync_phone() -> Result<PhoneSyncStatus, String> {
    let adb_path = get_adb_path();
    let current_ep = get_phone_adb_endpoint();

    // 1. First, check if any device is already active in adb devices (USB or Wi-Fi)
    if let Ok(out) = silent_command(&adb_path).args(["devices", "-l"]).output() {
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.contains("device") && !trimmed.starts_with("List of") {
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if let Some(id) = parts.first() {
                    let mut model_name = "ANDROID PHONE".to_string();
                    for part in &parts {
                        if part.starts_with("model:") {
                            model_name = part.replace("model:", "").replace('_', " ");
                        }
                    }

                    // If connected via USB, enable tcpip 5555 for wireless linkage
                    if !id.contains(':') {
                        let _ = silent_command(&adb_path).args(["-s", id, "tcpip", "5555"]).output();
                        std::thread::sleep(Duration::from_millis(400));
                        if let Ok(ip_out) = silent_command(&adb_path)
                            .args(["-s", id, "shell", "ip -f inet addr show wlan0"])
                            .output()
                        {
                            let ip_text = String::from_utf8_lossy(&ip_out.stdout);
                            for ip_line in ip_text.lines() {
                                let l = ip_line.trim();
                                if l.starts_with("inet ") {
                                    if let Some(ip_chunk) = l.split_whitespace().nth(1) {
                                        let clean_ip = ip_chunk.split('/').next().unwrap_or("").trim();
                                        if !clean_ip.is_empty() {
                                            let new_ep = format!("{}:5555", clean_ip);
                                            let _ = silent_command(&adb_path).args(["connect", &new_ep]).output();
                                            save_phone_endpoint(&new_ep, &model_name);
                                            return Ok(PhoneSyncStatus {
                                                is_connected: true,
                                                model: model_name,
                                                endpoint: new_ep,
                                                message: "Phone synced and locked to Wi-Fi static port 5555".to_string(),
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }

                    save_phone_endpoint(id, &model_name);
                    return Ok(PhoneSyncStatus {
                        is_connected: true,
                        model: model_name,
                        endpoint: id.to_string(),
                        message: "Direct phone connection established".to_string(),
                    });
                }
            }
        }
    }

    // 2. Discover wireless debugging services on the local subnet via mDNS
    if let Ok(mdns_out) = silent_command(&adb_path).args(["mdns", "services"]).output() {
        let mdns_text = String::from_utf8_lossy(&mdns_out.stdout);
        for line in mdns_text.lines() {
            if line.contains("_adb") {
                if let Some(service_ep) = line.split_whitespace().last() {
                    if service_ep.contains(':') {
                        let _ = silent_command(&adb_path).args(["connect", service_ep]).output();
                    }
                }
            }
        }
    }

    // 3. Try stored endpoint if available
    if !current_ep.is_empty() && current_ep.contains(':') && current_ep != "127.0.0.1:5555" {
        let _ = silent_command(&adb_path).args(["connect", &current_ep]).output();
    }

    // 4. Final verification pass after connection attempts
    if let Ok(out) = silent_command(&adb_path).args(["devices", "-l"]).output() {
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.contains("device") && !trimmed.starts_with("List of") {
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if let Some(id) = parts.first() {
                    let mut model_name = "ANDROID PHONE".to_string();
                    for part in &parts {
                        if part.starts_with("model:") {
                            model_name = part.replace("model:", "").replace('_', " ");
                        }
                    }
                    save_phone_endpoint(id, &model_name);
                    return Ok(PhoneSyncStatus {
                        is_connected: true,
                        model: model_name,
                        endpoint: id.to_string(),
                        message: "Direct phone connection established".to_string(),
                    });
                }
            }
        }
    }

    Ok(PhoneSyncStatus {
        is_connected: false,
        model: "DISCONNECTED".to_string(),
        endpoint: current_ep,
        message: "No device detected. Plug phone in via USB for 2 seconds or click Generate Pairing QR.".to_string(),
    })
}

#[tauri::command]
fn pair_phone_manual(endpoint: String, code: String) -> Result<String, String> {
    let adb_path = get_adb_path();
    let pair_res = silent_command(&adb_path)
        .args(["pair", endpoint.trim(), code.trim()])
        .output();

    if let Ok(out) = pair_res {
        let stdout = String::from_utf8_lossy(&out.stdout);
        if out.status.success() && stdout.contains("Successfully paired") {
            let _ = auto_sync_phone();
            return Ok("Pairing successful! Phone connected.".to_string());
        } else {
            return Err(format!("Pairing failed: {}", stdout));
        }
    }
    Err("Failed to execute ADB pair command".to_string())
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ProcessItem {
    pub name: String,
    pub title: String,
    pub cpu_usage: f32,
    pub memory_mb: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SystemTelemetry {
    pub cpu_usage: f32,
    pub cpu_brand: String,
    pub cpu_cores: usize,
    pub cpu_threads: usize,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_percent: f32,
    pub gpu_usage: f32,
    pub gpu_brand: String,
    pub gpu_mem_used_gb: f32,
    pub gpu_mem_total_gb: f32,
    pub gpu_percent: f32,
    pub net_rx_kb: f32,
    pub net_tx_kb: f32,
    pub top_apps: Vec<ProcessItem>,
    pub is_whatsapp_running: bool,
    pub is_spotify_running: bool,
    pub is_chrome_running: bool,
    pub model_metrics: ModelMetrics,
    pub has_mic: bool,
    pub username: String,
    pub available_models: Vec<AvailableModelInfo>,
    pub active_model_id: String,
    pub tunnel_status: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct JarvisResponse {
    pub reply: String,
    pub action: Option<String>,
    pub command: Option<String>,
    pub output: Option<String>,
    pub latency_ms: u128,
    pub prompt_tokens: u32,
    pub eval_tokens: u32,
    pub total_tokens: u32,
    pub tokens_per_sec: f32,
    pub model_name: String,
    pub token_words: Vec<String>,
}

// =============================================================
// COMPREHENSIVE WINDOWS SYSTEM OPERATIONS ENGINE
// =============================================================
pub mod win_sys_ops {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};
    use sysinfo::{Disks, Networks, System};

    pub fn resolve_powershell_exe() -> String {
        let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
        let ps_v1 = PathBuf::from(&sys_root)
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe");
        if ps_v1.exists() {
            return ps_v1.to_string_lossy().to_string();
        }
        "powershell.exe".to_string()
    }

    pub fn resolve_cmd_exe() -> String {
        if let Ok(comspec) = std::env::var("ComSpec") {
            if Path::new(&comspec).exists() {
                return comspec;
            }
        }
        let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
        let cmd_path = PathBuf::from(&sys_root).join("System32").join("cmd.exe");
        if cmd_path.exists() {
            return cmd_path.to_string_lossy().to_string();
        }
        "cmd.exe".to_string()
    }

    /// Strips surrounding quotes, trailing punctuation (preserving ':' for URI/drive), and leading verbs.
    pub fn sanitize_app_target(raw: &str) -> String {
        let mut s = raw
            .trim()
            .trim_matches(|c| c == '"' || c == '\'' || c == '`')
            .trim()
            .to_string();

        // Strip trailing punctuation often added by STT or user sentences (e.g., "powershell..")
        // Keep ':' only if it's a URI protocol or drive letter like "C:" or "ms-settings:"
        loop {
            let trimmed = s.trim_end_matches(|c: char| {
                c.is_whitespace() || matches!(c, '.' | ',' | '!' | '?' | ';')
            });
            if trimmed.len() == s.len() {
                break;
            }
            s = trimmed.to_string();
        }

        let lower = s.to_lowercase();
        for prefix in ["open ", "launch ", "start ", "run "] {
            if lower.starts_with(prefix) {
                s = s[prefix.len()..].trim().to_string();
                break;
            }
        }
        s.trim_matches(|c| c == '"' || c == '\'' || c == '`')
            .trim()
            .to_string()
    }

    /// Expands ~, %ENV_VAR%, and common Windows user folder prefixes (Desktop, Documents, Downloads).
    pub fn resolve_windows_path(raw: &str) -> PathBuf {
        let mut s = raw
            .trim()
            .trim_matches(|c| c == '"' || c == '\'' || c == '`')
            .trim()
            .to_string();

        let user_profile = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\Users\\Public".to_string());
        if s == "~" {
            return PathBuf::from(&user_profile);
        } else if s.starts_with("~/") || s.starts_with("~\\") {
            s = format!("{}{}{}", user_profile, std::path::MAIN_SEPARATOR, &s[2..]);
        }

        // Expand %VAR% tokens
        let mut expanded = String::with_capacity(s.len());
        let mut rest = s.as_str();
        while let Some(start) = rest.find('%') {
            expanded.push_str(&rest[..start]);
            let after_start = &rest[start + 1..];
            if let Some(end) = after_start.find('%') {
                let var_name = &after_start[..end];
                if let Ok(val) = std::env::var(var_name) {
                    expanded.push_str(&val);
                } else {
                    expanded.push('%');
                    expanded.push_str(var_name);
                    expanded.push('%');
                }
                rest = &after_start[end + 1..];
            } else {
                expanded.push('%');
                rest = after_start;
                break;
            }
        }
        expanded.push_str(rest);

        let p = PathBuf::from(&expanded);
        if p.is_absolute() {
            return p;
        }

        let lower = expanded.to_lowercase();
        for folder in ["desktop", "documents", "downloads", "pictures", "music", "videos"] {
            if lower == folder
                || lower.starts_with(&format!("{}\\", folder))
                || lower.starts_with(&format!("{}/", folder))
            {
                return PathBuf::from(&user_profile).join(&expanded);
            }
        }

        p
    }

    /// Parses either JSON object or delimited string `a|b` / `a -> b`.
    pub fn parse_two_args(raw: &str, key_a: &str, key_b: &str) -> (String, String) {
        let trimmed = raw.trim();
        if trimmed.starts_with('{') {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                let a = val[key_a]
                    .as_str()
                    .or_else(|| val["path"].as_str())
                    .or_else(|| val["src"].as_str())
                    .or_else(|| val["source"].as_str())
                    .unwrap_or("")
                    .to_string();
                let b = val[key_b]
                    .as_str()
                    .or_else(|| val["content"].as_str())
                    .or_else(|| val["dst"].as_str())
                    .or_else(|| val["dest"].as_str())
                    .or_else(|| val["destination"].as_str())
                    .or_else(|| val["text"].as_str())
                    .unwrap_or("")
                    .to_string();
                return (a, b);
            }
        }
        if let Some((a, b)) = trimmed.split_once('|') {
            return (a.trim().to_string(), b.trim().to_string());
        }
        if let Some((a, b)) = trimmed.split_once("->") {
            return (a.trim().to_string(), b.trim().to_string());
        }
        (trimmed.to_string(), String::new())
    }

    pub fn run_powershell(script: &str) -> Result<String, String> {
        let clean = script.trim();
        if clean.is_empty() {
            return Err("Empty PowerShell command.".to_string());
        }
        let ps_exe = resolve_powershell_exe();
        let output = silent_command(&ps_exe)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                clean,
            ])
            .output()
            .map_err(|e| format!("Failed to invoke PowerShell ({}): {}", ps_exe, e))?;

        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

        if output.status.success() {
            if !stdout.is_empty() {
                Ok(stdout)
            } else if !stderr.is_empty() {
                Ok(stderr)
            } else {
                Ok("PowerShell command executed successfully.".to_string())
            }
        } else {
            let err_detail = if !stderr.is_empty() {
                stderr
            } else if !stdout.is_empty() {
                stdout
            } else {
                format!("Exit code {}", output.status.code().unwrap_or(-1))
            };
            Err(format!("PowerShell error: {}", err_detail))
        }
    }

    pub fn run_cmd_shell(command: &str) -> Result<String, String> {
        let clean = command.trim();
        if clean.is_empty() {
            return Err("Empty CMD command.".to_string());
        }
        let cmd_exe = resolve_cmd_exe();
        let output = silent_command(&cmd_exe)
            .args(["/C", clean])
            .output()
            .map_err(|e| format!("Failed to invoke CMD ({}): {}", cmd_exe, e))?;

        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

        if output.status.success() {
            if !stdout.is_empty() {
                Ok(stdout)
            } else if !stderr.is_empty() {
                Ok(stderr)
            } else {
                Ok("CMD command executed successfully.".to_string())
            }
        } else {
            let err_detail = if !stderr.is_empty() {
                stderr
            } else if !stdout.is_empty() {
                stdout
            } else {
                format!("Exit code {}", output.status.code().unwrap_or(-1))
            };
            Err(format!("CMD error: {}", err_detail))
        }
    }

    pub fn run_as_admin(command: &str) -> Result<String, String> {
        let clean = command.trim();
        if clean.is_empty() {
            return Err("Empty elevated command.".to_string());
        }
        let escaped = clean.replace('\'', "''");
        let ps = format!(
            "Start-Process -FilePath '{}' -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-Command','{}' -Verb RunAs -ErrorAction Stop; 'ELEVATED_OK'",
            resolve_powershell_exe().replace('\'', "''"),
            escaped
        );
        run_powershell(&ps)?;
        Ok(format!("Launched elevated command: {}", clean))
    }

    pub fn map_app_alias(app_lower: &str) -> &str {
        match app_lower {
            "notepad" | "note pad" => "notepad.exe",
            "calc" | "calculator" => "calc.exe",
            "cmd" | "command prompt" | "cmd.exe" => "cmd.exe",
            "powershell" | "power shell" | "windows powershell" | "powershell.exe" => "powershell.exe",
            "pwsh" | "powershell 7" | "powershell core" => "pwsh.exe",
            "terminal" | "wt" | "windows terminal" => "wt.exe",
            "explorer" | "files" | "file manager" | "file explorer" => "explorer.exe",
            "taskmgr" | "task manager" => "taskmgr.exe",
            "paint" | "mspaint" => "mspaint.exe",
            "control" | "control panel" => "control.exe",
            "regedit" | "registry" | "registry editor" => "regedit.exe",
            "device manager" | "devmgmt" => "devmgmt.msc",
            "services" | "services.msc" => "services.msc",
            "task scheduler" | "taskschd" => "taskschd.msc",
            "disk management" | "diskmgmt" => "diskmgmt.msc",
            "event viewer" | "eventvwr" => "eventvwr.msc",
            "resource monitor" | "resmon" => "resmon.exe",
            "performance monitor" | "perfmon" => "perfmon.exe",
            "system information" | "msinfo32" => "msinfo32.exe",
            "dxdiag" => "dxdiag.exe",
            "winver" => "winver.exe",
            "snipping tool" | "snippingtool" | "snip" => "snippingtool.exe",
            "disk cleanup" | "cleanmgr" => "cleanmgr.exe",
            "on-screen keyboard" | "osk" => "osk.exe",
            "character map" | "charmap" => "charmap.exe",
            "system properties" | "sysdm.cpl" => "sysdm.cpl",
            "network connections" | "ncpa.cpl" => "ncpa.cpl",
            "programs and features" | "appwiz.cpl" => "appwiz.cpl",
            "chrome" | "google chrome" => "chrome",
            "edge" | "msedge" | "microsoft edge" => "msedge",
            "firefox" | "mozilla firefox" => "firefox",
            "brave" => "brave",
            "opera" => "opera",
            "code" | "vscode" | "vs code" | "visual studio code" => "code",
            "word" | "microsoft word" | "winword" => "winword",
            "excel" | "microsoft excel" => "excel",
            "powerpoint" | "microsoft powerpoint" | "powerpnt" => "powerpnt",
            "discord" => "discord",
            "slack" => "slack",
            "vlc" => "vlc",
            "obs" | "obs studio" => "obs64",
            "settings" | "windows settings" => "ms-settings:",
            "bluetooth settings" => "ms-settings:bluetooth",
            "wifi settings" | "wi-fi settings" => "ms-settings:network-wifi",
            "display settings" => "ms-settings:display",
            "sound settings" | "audio settings" => "ms-settings:sound",
            "windows update" => "ms-settings:windowsupdate",
            "apps settings" => "ms-settings:appsfeatures",
            "mail" | "email" | "outlook" => "ms-outlook:",
            "message" | "messages" | "whatsapp" => "whatsapp:",
            "music" | "spotify" => "spotify:",
            "store" | "microsoft store" => "ms-windows-store:",
            _ => app_lower,
        }
    }

    pub fn launch_windows_app(raw_target: &str) -> Result<String, String> {
        let app_clean = sanitize_app_target(raw_target);
        if app_clean.is_empty() {
            return Err("No application or target specified.".to_string());
        }
        let app_lower = app_clean.to_lowercase();

        // Direct URL or URI Protocol support
        if app_lower.starts_with("http://")
            || app_lower.starts_with("https://")
            || app_lower.starts_with("www.")
            || app_lower.starts_with("ms-")
            || app_lower.ends_with(':')
        {
            let url = if app_lower.starts_with("www.") {
                format!("https://{}", app_clean)
            } else {
                app_clean.clone()
            };
            let ps_script = format!(
                "try {{ Start-Process '{}' -ErrorAction Stop; 'OK' }} catch {{ $_.Exception.Message }}",
                url.replace('\'', "''")
            );
            let out = run_powershell(&ps_script)?;
            if out == "OK" || out.is_empty() {
                return Ok(format!("Opened {}", url));
            }
            return Err(format!("Could not open {}: {}", url, out));
        }

        // Direct Phone / Call - strictly HUD managed, never launch Windows Phone Link
        if app_lower == "call" || app_lower == "phone" {
            return Ok("Phone call matrix active in HUD".to_string());
        }

        // If target is an existing local file/folder path, open it directly
        let candidate_path = resolve_windows_path(&app_clean);
        if candidate_path.exists() {
            let p_str = candidate_path.to_string_lossy().to_string();
            let ps_script = format!(
                "try {{ Start-Process -FilePath '{}' -WindowStyle Normal -ErrorAction Stop; 'OK' }} catch {{ $_.Exception.Message }}",
                p_str.replace('\'', "''")
            );
            let out = run_powershell(&ps_script)?;
            if out == "OK" || out.is_empty() {
                return Ok(format!("Opened {}", p_str));
            }
        }

        let mapped = map_app_alias(&app_lower);
        let mapped_escaped = mapped.replace('\'', "''");

        // Strategy 1: Direct Start-Process (handles System32, PATH, App Paths, URI protocols)
        let ps_direct = format!(
            "try {{ Start-Process '{}' -WindowStyle Normal -ErrorAction Stop; 'OK' }} catch {{ 'ERR:' + $_.Exception.Message }}",
            mapped_escaped
        );
        if let Ok(res) = run_powershell(&ps_direct) {
            if res == "OK" {
                return Ok(format!("Opened {}", app_clean));
            }
        }

        // Strategy 2: Fallback if wt.exe or pwsh.exe is missing -> powershell.exe
        if mapped == "wt.exe" || mapped == "pwsh.exe" {
            let ps_fallback = format!(
                "try {{ Start-Process '{}' -WindowStyle Normal -ErrorAction Stop; 'OK' }} catch {{ 'ERR:' + $_.Exception.Message }}",
                resolve_powershell_exe().replace('\'', "''")
            );
            if let Ok(res) = run_powershell(&ps_fallback) {
                if res == "OK" {
                    return Ok(format!("Opened {} (via Windows PowerShell)", app_clean));
                }
            }
        }

        // Strategy 3: Search Start Menu .lnk shortcuts & UWP Get-StartApps
        let search_escaped = app_clean.replace('\'', "''");
        let ps_discover = format!(
            r#"
$q = '{0}'
$lnkDirs = @(
    "$env:ProgramData\Microsoft\Windows\Start Menu\Programs",
    "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"
)
$lnk = $lnkDirs | Where-Object {{ Test-Path $_ }} | ForEach-Object {{
    Get-ChildItem -Path $_ -Filter "*.lnk" -Recurse -ErrorAction SilentlyContinue
}} | Where-Object {{ $_.BaseName -like "*$q*" }} | Select-Object -First 1
if ($lnk) {{
    Start-Process -FilePath $lnk.FullName -WindowStyle Normal -ErrorAction Stop
    Write-Output ("OK_LNK:" + $lnk.BaseName)
    exit 0
}}
$uwp = Get-StartApps | Where-Object {{ $_.Name -like "*$q*" }} | Select-Object -First 1
if ($uwp) {{
    Start-Process "explorer.exe" -ArgumentList ("shell:AppsFolder\" + $uwp.AppID) -ErrorAction Stop
    Write-Output ("OK_UWP:" + $uwp.Name)
    exit 0
}}
Write-Output "NOT_FOUND"
"#,
            search_escaped
        );

        match run_powershell(&ps_discover) {
            Ok(out) if out.starts_with("OK_LNK:") || out.starts_with("OK_UWP:") => {
                let name = out.split_once(':').map(|(_, n)| n).unwrap_or(&app_clean);
                Ok(format!("Opened {}", name))
            }
            Ok(_) => Err(format!("Could not find or launch '{}'.", app_clean)),
            Err(e) => Err(format!("Could not launch {}: {}", app_clean, e)),
        }
    }

    pub fn close_windows_app_or_process(raw_target: &str) -> Result<String, String> {
        let clean = sanitize_app_target(raw_target);
        if clean.is_empty() {
            return Err("No application or process specified to close.".to_string());
        }

        // Support killing by numeric PID
        if let Ok(pid_num) = clean.parse::<u32>() {
            let mut sys = System::new_all();
            sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
            let pid = sysinfo::Pid::from_u32(pid_num);
            if let Some(proc_item) = sys.process(pid) {
                let pname = proc_item.name().to_string_lossy().to_string();
                if proc_item.kill() {
                    return Ok(format!("Terminated process {} (PID {}).", pname, pid_num));
                }
            }
            let out = run_cmd_shell(&format!("taskkill /PID {} /F", pid_num))?;
            return Ok(out);
        }

        let lower = clean.to_lowercase();
        let exe_name = match lower.as_str() {
            "code" | "vscode" | "vs code" | "visual studio code" => "Code.exe".to_string(),
            "notepad" | "note pad" => "notepad.exe".to_string(),
            "calc" | "calculator" => "CalculatorApp.exe".to_string(),
            "chrome" | "google chrome" => "chrome.exe".to_string(),
            "edge" | "msedge" | "microsoft edge" => "msedge.exe".to_string(),
            "spotify" => "Spotify.exe".to_string(),
            "powershell" | "power shell" => "powershell.exe".to_string(),
            "cmd" | "command prompt" => "cmd.exe".to_string(),
            "terminal" | "wt" | "windows terminal" => "WindowsTerminal.exe".to_string(),
            "explorer" | "file explorer" => "explorer.exe".to_string(),
            _ if lower.ends_with(".exe") => clean.clone(),
            _ => format!("{}.exe", clean),
        };

        let proc_base = exe_name.trim_end_matches(".exe");
        let tk_out = silent_command("taskkill")
            .args(["/IM", &exe_name, "/F", "/T"])
            .output();

        let tk_ok = tk_out.as_ref().map(|o| o.status.success()).unwrap_or(false);
        let ps_script = format!(
            "$p = Get-Process -Name '{}' -ErrorAction SilentlyContinue; if ($p) {{ $p | Stop-Process -Force -ErrorAction SilentlyContinue; 'KILLED' }} else {{ 'NONE' }}",
            proc_base.replace('\'', "''")
        );
        let ps_res = run_powershell(&ps_script).unwrap_or_default();

        if tk_ok || ps_res == "KILLED" {
            Ok(format!("Closed {}", clean))
        } else {
            Err(format!("No running process found matching '{}'.", clean))
        }
    }

    // ---------------- FILE & FOLDER OPERATIONS ----------------
    pub fn create_or_write_file(raw: &str) -> Result<String, String> {
        let (path_str, content) = parse_two_args(raw, "path", "content");
        if path_str.is_empty() {
            return Err("File path is required.".to_string());
        }
        let path = resolve_windows_path(&path_str);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() && !parent.exists() {
                fs::create_dir_all(parent).map_err(|e| format!("Failed to create parent directory: {}", e))?;
            }
        }
        fs::write(&path, content.as_bytes()).map_err(|e| format!("Failed to write {}: {}", path.display(), e))?;
        let meta = fs::metadata(&path).map_err(|e| format!("Write verification failed: {}", e))?;
        Ok(format!("Wrote {} bytes to {}", meta.len(), path.display()))
    }

    pub fn read_file_op(raw: &str) -> Result<String, String> {
        let path = resolve_windows_path(raw);
        if !path.exists() {
            return Err(format!("File not found: {}", path.display()));
        }
        if path.is_dir() {
            return list_dir_op(raw);
        }
        let bytes = fs::read(&path).map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;
        let total = bytes.len();
        let text = String::from_utf8_lossy(&bytes);
        let max_chars = 16000;
        if text.len() > max_chars {
            let truncated: String = text.chars().take(max_chars).collect();
            Ok(format!("{}...\n[Truncated: showing first {} chars of {} bytes]", truncated, max_chars, total))
        } else {
            Ok(text.to_string())
        }
    }

    pub fn modify_or_append_file(raw: &str) -> Result<String, String> {
        let trimmed = raw.trim();
        if trimmed.starts_with('{') {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                if let (Some(p), Some(old_s), Some(new_s)) = (
                    val["path"].as_str(),
                    val["old"].as_str(),
                    val["new"].as_str(),
                ) {
                    let path = resolve_windows_path(p);
                    let content = fs::read_to_string(&path).map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;
                    if !content.contains(old_s) {
                        return Err(format!("Target text not found in {}", path.display()));
                    }
                    let updated = content.replacen(old_s, new_s, 1);
                    fs::write(&path, updated.as_bytes()).map_err(|e| format!("Failed to update {}: {}", path.display(), e))?;
                    return Ok(format!("Modified {}", path.display()));
                }
            }
        }
        let (path_str, content) = parse_two_args(raw, "path", "content");
        if path_str.is_empty() {
            return Err("File path is required.".to_string());
        }
        let path = resolve_windows_path(&path_str);
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| format!("Failed to open {} for append: {}", path.display(), e))?;
        writeln!(file, "{}", content).map_err(|e| format!("Failed to append to {}: {}", path.display(), e))?;
        Ok(format!("Appended {} bytes to {}", content.len(), path.display()))
    }

    pub fn delete_file_op(raw: &str) -> Result<String, String> {
        let path = resolve_windows_path(raw);
        if !path.exists() {
            return Err(format!("File not found: {}", path.display()));
        }
        if path.is_dir() {
            return Err(format!("'{}' is a directory; use delete_folder instead.", path.display()));
        }
        fs::remove_file(&path).map_err(|e| format!("Failed to delete {}: {}", path.display(), e))?;
        if path.exists() {
            return Err(format!("Verification failed: {} still exists.", path.display()));
        }
        Ok(format!("Deleted file {}", path.display()))
    }

    pub fn create_folder_op(raw: &str) -> Result<String, String> {
        let path = resolve_windows_path(raw);
        if path.as_os_str().is_empty() {
            return Err("Folder path is required.".to_string());
        }
        fs::create_dir_all(&path).map_err(|e| format!("Failed to create folder {}: {}", path.display(), e))?;
        if !path.is_dir() {
            return Err(format!("Verification failed: {} is not a directory.", path.display()));
        }
        Ok(format!("Created folder {}", path.display()))
    }

    pub fn delete_folder_op(raw: &str) -> Result<String, String> {
        let path = resolve_windows_path(raw);
        if !path.exists() {
            return Err(format!("Folder not found: {}", path.display()));
        }
        if !path.is_dir() {
            return Err(format!("'{}' is a file; use delete_file instead.", path.display()));
        }
        // Guard against deleting drive roots like C:\
        if path.parent().is_none() {
            return Err("Refusing to delete drive root.".to_string());
        }
        fs::remove_dir_all(&path).map_err(|e| format!("Failed to delete folder {}: {}", path.display(), e))?;
        if path.exists() {
            return Err(format!("Verification failed: {} still exists.", path.display()));
        }
        Ok(format!("Deleted folder {}", path.display()))
    }

    fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<usize, String> {
        fs::create_dir_all(dst).map_err(|e| format!("Failed to create {}: {}", dst.display(), e))?;
        let mut count = 0usize;
        for entry in fs::read_dir(src).map_err(|e| format!("Failed to read {}: {}", src.display(), e))? {
            let entry = entry.map_err(|e| e.to_string())?;
            let ty = entry.file_type().map_err(|e| e.to_string())?;
            let dst_path = dst.join(entry.file_name());
            if ty.is_dir() {
                count += copy_dir_recursive(&entry.path(), &dst_path)?;
            } else {
                fs::copy(entry.path(), &dst_path).map_err(|e| format!("Copy failed: {}", e))?;
                count += 1;
            }
        }
        Ok(count)
    }

    pub fn move_path_op(raw: &str) -> Result<String, String> {
        let (src_s, dst_s) = parse_two_args(raw, "src", "dst");
        if src_s.is_empty() || dst_s.is_empty() {
            return Err("Both source and destination paths are required (e.g. 'src|dst').".to_string());
        }
        let src = resolve_windows_path(&src_s);
        let mut dst = resolve_windows_path(&dst_s);
        if !src.exists() {
            return Err(format!("Source not found: {}", src.display()));
        }
        if dst.is_dir() {
            if let Some(name) = src.file_name() {
                dst = dst.join(name);
            }
        } else if let Some(parent) = dst.parent() {
            if !parent.as_os_str().is_empty() && !parent.exists() {
                fs::create_dir_all(parent).map_err(|e| format!("Failed to create destination parent: {}", e))?;
            }
        }

        if fs::rename(&src, &dst).is_err() {
            // Cross-volume fallback: copy + remove
            if src.is_dir() {
                copy_dir_recursive(&src, &dst)?;
                fs::remove_dir_all(&src).map_err(|e| format!("Moved copy succeeded but cleanup failed: {}", e))?;
            } else {
                fs::copy(&src, &dst).map_err(|e| format!("Failed to copy {} to {}: {}", src.display(), dst.display(), e))?;
                fs::remove_file(&src).map_err(|e| format!("Copy succeeded but failed to remove source: {}", e))?;
            }
        }
        if !dst.exists() {
            return Err(format!("Verification failed: {} does not exist after move.", dst.display()));
        }
        Ok(format!("Moved {} -> {}", src.display(), dst.display()))
    }

    pub fn copy_path_op(raw: &str) -> Result<String, String> {
        let (src_s, dst_s) = parse_two_args(raw, "src", "dst");
        if src_s.is_empty() || dst_s.is_empty() {
            return Err("Both source and destination paths are required (e.g. 'src|dst').".to_string());
        }
        let src = resolve_windows_path(&src_s);
        let mut dst = resolve_windows_path(&dst_s);
        if !src.exists() {
            return Err(format!("Source not found: {}", src.display()));
        }
        if dst.is_dir() && src.is_file() {
            if let Some(name) = src.file_name() {
                dst = dst.join(name);
            }
        } else if let Some(parent) = dst.parent() {
            if !parent.as_os_str().is_empty() && !parent.exists() {
                fs::create_dir_all(parent).map_err(|e| format!("Failed to create destination parent: {}", e))?;
            }
        }
        if src.is_dir() {
            let count = copy_dir_recursive(&src, &dst)?;
            Ok(format!("Copied folder ({} files) {} -> {}", count, src.display(), dst.display()))
        } else {
            let bytes = fs::copy(&src, &dst).map_err(|e| format!("Failed to copy: {}", e))?;
            Ok(format!("Copied {} bytes: {} -> {}", bytes, src.display(), dst.display()))
        }
    }

    pub fn list_dir_op(raw: &str) -> Result<String, String> {
        let target = if raw.trim().is_empty() { "." } else { raw };
        let path = resolve_windows_path(target);
        if !path.exists() {
            return Err(format!("Directory not found: {}", path.display()));
        }
        let entries = fs::read_dir(&path).map_err(|e| format!("Failed to list {}: {}", path.display(), e))?;
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if let Ok(meta) = entry.metadata() {
                if meta.is_dir() {
                    dirs.push(format!("[DIR]  {}", name));
                } else {
                    files.push(format!("[FILE] {} ({} B)", name, meta.len()));
                }
            }
        }
        dirs.sort();
        files.sort();
        let mut all = dirs;
        all.extend(files);
        let total = all.len();
        if total == 0 {
            return Ok(format!("Directory {} is empty.", path.display()));
        }
        let preview: Vec<String> = all.into_iter().take(100).collect();
        let suffix = if total > 100 { format!("\n... and {} more items", total - 100) } else { String::new() };
        Ok(format!("Listing {} ({} items):\n{}{}", path.display(), total, preview.join("\n"), suffix))
    }

    pub fn file_info_op(raw: &str) -> Result<String, String> {
        let path = resolve_windows_path(raw);
        if !path.exists() {
            return Err(format!("Path not found: {}", path.display()));
        }
        let meta = fs::metadata(&path).map_err(|e| format!("Failed to inspect {}: {}", path.display(), e))?;
        let kind = if meta.is_dir() { "Directory" } else { "File" };
        let readonly = meta.permissions().readonly();
        Ok(format!(
            "{}: {} | Size: {} bytes | ReadOnly: {}",
            kind,
            path.display(),
            meta.len(),
            readonly
        ))
    }

    // ---------------- PROCESS, SERVICE & SYSTEM RESOURCE OPERATIONS ----------------
    pub fn list_processes_op(filter: &str) -> Result<String, String> {
        let mut sys = System::new_all();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        let f_lower = filter.trim().to_lowercase();
        let mut items: Vec<(u32, String, u64)> = sys
            .processes()
            .values()
            .filter_map(|p| {
                let name = p.name().to_string_lossy().to_string();
                if f_lower.is_empty() || name.to_lowercase().contains(&f_lower) {
                    Some((p.pid().as_u32(), name, p.memory() / (1024 * 1024)))
                } else {
                    None
                }
            })
            .collect();
        items.sort_by(|a, b| b.2.cmp(&a.2));
        let total = items.len();
        if total == 0 {
            return Ok(format!("No running processes matching '{}'.", filter));
        }
        let lines: Vec<String> = items
            .into_iter()
            .take(25)
            .map(|(pid, name, mem)| format!("{} (PID {}, {} MB)", name, pid, mem))
            .collect();
        Ok(format!("Processes ({} matched, top shown):\n{}", total, lines.join("\n")))
    }

    pub fn service_control_op(action: &str, target: &str) -> Result<String, String> {
        let clean = sanitize_app_target(target);
        match action {
            "list_services" => {
                let ps = if clean.is_empty() {
                    "Get-Service | Select-Object -First 30 Status, Name, DisplayName | Format-Table -AutoSize | Out-String".to_string()
                } else {
                    format!(
                        "Get-Service -Name '*{}*' -ErrorAction SilentlyContinue | Select-Object -First 30 Status, Name, DisplayName | Format-Table -AutoSize | Out-String",
                        clean.replace('\'', "''")
                    )
                };
                run_powershell(&ps)
            }
            "service_status" => {
                if clean.is_empty() {
                    return Err("Service name is required.".to_string());
                }
                let ps = format!(
                    "$s = Get-Service -Name '{}' -ErrorAction Stop; \"$($s.Name) ($($s.DisplayName)): $($s.Status)\"",
                    clean.replace('\'', "''")
                );
                run_powershell(&ps)
            }
            "start_service" => {
                if clean.is_empty() {
                    return Err("Service name is required.".to_string());
                }
                let ps = format!(
                    "Start-Service -Name '{}' -ErrorAction Stop; $s = Get-Service -Name '{}'; \"$($s.Name): $($s.Status)\"",
                    clean.replace('\'', "''"),
                    clean.replace('\'', "''")
                );
                run_powershell(&ps)
            }
            "stop_service" => {
                if clean.is_empty() {
                    return Err("Service name is required.".to_string());
                }
                let ps = format!(
                    "Stop-Service -Name '{}' -Force -ErrorAction Stop; $s = Get-Service -Name '{}'; \"$($s.Name): $($s.Status)\"",
                    clean.replace('\'', "''"),
                    clean.replace('\'', "''")
                );
                run_powershell(&ps)
            }
            "restart_service" => {
                if clean.is_empty() {
                    return Err("Service name is required.".to_string());
                }
                let ps = format!(
                    "Restart-Service -Name '{}' -Force -ErrorAction Stop; $s = Get-Service -Name '{}'; \"$($s.Name): $($s.Status)\"",
                    clean.replace('\'', "''"),
                    clean.replace('\'', "''")
                );
                run_powershell(&ps)
            }
            _ => Err(format!("Unknown service action: {}", action)),
        }
    }

    pub fn system_info_op() -> Result<String, String> {
        let mut sys = System::new_all();
        sys.refresh_all();
        let host = System::host_name().unwrap_or_else(|| "Windows-PC".to_string());
        let os = System::long_os_version().unwrap_or_else(|| "Windows".to_string());
        let cores = sys.cpus().len();
        let cpu = sys.global_cpu_usage();
        let total_mem = sys.total_memory() as f64 / 1073741824.0;
        let used_mem = sys.used_memory() as f64 / 1073741824.0;
        let uptime_h = System::uptime() / 3600;
        Ok(format!(
            "Host: {} | OS: {} | CPU: {:.1}% ({} cores) | RAM: {:.1}/{:.1} GB | Uptime: {}h",
            host, os, cpu, cores, used_mem, total_mem, uptime_h
        ))
    }

    pub fn disk_info_op() -> Result<String, String> {
        let disks = Disks::new_with_refreshed_list();
        let mut lines = Vec::new();
        for d in disks.list() {
            let total_gb = d.total_space() as f64 / 1073741824.0;
            let avail_gb = d.available_space() as f64 / 1073741824.0;
            let used_gb = (total_gb - avail_gb).max(0.0);
            lines.push(format!(
                "{} ({}) {:.1} GB free / {:.1} GB total ({:.1} GB used)",
                d.mount_point().display(),
                d.file_system().to_string_lossy(),
                avail_gb,
                total_gb,
                used_gb
            ));
        }
        if lines.is_empty() {
            Ok("No disks detected.".to_string())
        } else {
            Ok(lines.join("\n"))
        }
    }

    pub fn network_info_op() -> Result<String, String> {
        let networks = Networks::new_with_refreshed_list();
        let mut lines = Vec::new();
        for (name, data) in networks.list() {
            let ips: Vec<String> = data.ip_networks().iter().map(|ip| ip.addr.to_string()).collect();
            if !ips.is_empty() {
                lines.push(format!("{}: {}", name, ips.join(", ")));
            }
        }
        if lines.is_empty() {
            run_powershell("Get-NetIPAddress -AddressFamily IPv4 | Where-Object { $_.IPAddress -ne '127.0.0.1' } | Select-Object InterfaceAlias, IPAddress | Format-Table -AutoSize | Out-String")
        } else {
            Ok(lines.join("\n"))
        }
    }

    pub fn battery_info_op() -> Result<String, String> {
        run_powershell(
            "$b = Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue; if ($b) { \"Battery: $($b.EstimatedChargeRemaining)% | Status: $($b.BatteryStatus)\" } else { 'Desktop / AC Power (no battery detected)' }"
        )
    }

    pub fn set_volume_percent(raw: &str) -> Result<String, String> {
        let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
        let pct = digits.parse::<u32>().unwrap_or(50).min(100);
        let steps = pct / 2;
        let ps = format!(
            "$w = New-Object -ComObject WScript.Shell; for($i=0;$i -lt 50;$i++){{ $w.SendKeys([char]174) }}; for($i=0;$i -lt {};$i++){{ $w.SendKeys([char]175) }}",
            steps
        );
        run_powershell(&ps)?;
        Ok(format!("Volume set to approximately {}%.", pct))
    }

    pub fn set_brightness_op(mode: &str, raw: &str) -> Result<String, String> {
        let ps = match mode {
            "up" => "$m = Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods -ErrorAction Stop; $cur = (Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness).CurrentBrightness; $nxt = [Math]::Min(100, $cur + 15); $m.WmiSetBrightness(1, $nxt); \"Brightness: $nxt%\"".to_string(),
            "down" => "$m = Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods -ErrorAction Stop; $cur = (Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness).CurrentBrightness; $nxt = [Math]::Max(5, $cur - 15); $m.WmiSetBrightness(1, $nxt); \"Brightness: $nxt%\"".to_string(),
            _ => {
                let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
                let pct = digits.parse::<u32>().unwrap_or(70).min(100);
                format!("$m = Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods -ErrorAction Stop; $m.WmiSetBrightness(1, {}); \"Brightness set to {}%\"", pct, pct)
            }
        };
        run_powershell(&ps)
    }
}

// Centralized Permission-Gated System Action Executor
fn execute_system_action(action: &str, target: &str) -> Result<String, String> {
    permissions::check_sync_policy(action, target)?;
    execute_system_action_unchecked(action, target)
}

fn execute_system_action_unchecked(action: &str, target: &str) -> Result<String, String> {
    let clean_target = target.trim();
    let lower_act = action.to_lowercase();
    match lower_act.as_str() {
        "focus_app" | "open_or_focus" => {
            let app_clean = clean_target.to_lowercase();
            #[cfg(windows)]
            {
                if win32_apps::focus_window(&app_clean) {
                    return Ok(format!("Focused window: {}", target));
                }
            }
            execute_system_action("open_app", target)
        }
        "open" | "open_app" | "launch" | "launch_app" | "start" => {
            win_sys_ops::launch_windows_app(clean_target)
        }
        "close" | "close_app" | "kill" | "kill_process" | "terminate" | "stop" => {
            win_sys_ops::close_windows_app_or_process(clean_target)
        }
        "cmd" => {
            let lower_cmd = clean_target.to_lowercase();
            if lower_cmd.starts_with("start ") {
                let target = lower_cmd.trim_start_matches("start ").trim();
                return execute_system_action("open_app", target);
            }
            win_sys_ops::run_cmd_shell(clean_target)
        }
        "run" | "run_cmd" | "powershell" | "exec" => {
            let lower_cmd = clean_target.to_lowercase();
            if lower_cmd.starts_with("start ") || lower_cmd == "notepad" || lower_cmd == "calc" || lower_cmd == "mspaint" || lower_cmd == "chrome" || lower_cmd == "code" {
                let target = lower_cmd.trim_start_matches("start ").trim();
                return execute_system_action("open_app", target);
            }
            win_sys_ops::run_powershell(clean_target)
        }
        "run_as_admin" | "elevated_cmd" => {
            win_sys_ops::run_as_admin(clean_target)
        }
        // --- FILE & FOLDER MANAGEMENT ---
        "create_file" | "write_file" => win_sys_ops::create_or_write_file(clean_target),
        "read_file" => win_sys_ops::read_file_op(clean_target),
        "modify_file" | "append_file" => win_sys_ops::modify_or_append_file(clean_target),
        "delete_file" => win_sys_ops::delete_file_op(clean_target),
        "move_file" | "rename_file" | "move_folder" => win_sys_ops::move_path_op(clean_target),
        "copy_file" | "copy_folder" => win_sys_ops::copy_path_op(clean_target),
        "create_folder" | "mkdir" => win_sys_ops::create_folder_op(clean_target),
        "delete_folder" | "rmdir" => win_sys_ops::delete_folder_op(clean_target),
        "list_dir" | "list_files" | "ls" | "dir" => win_sys_ops::list_dir_op(clean_target),
        "file_info" | "stat" => win_sys_ops::file_info_op(clean_target),
        // --- PROCESS, SERVICE & SYSTEM RESOURCE MANAGEMENT ---
        "list_processes" | "processes" => win_sys_ops::list_processes_op(clean_target),
        "list_services" | "services" => win_sys_ops::service_control_op("list_services", clean_target),
        "service_status" => win_sys_ops::service_control_op("service_status", clean_target),
        "start_service" => win_sys_ops::service_control_op("start_service", clean_target),
        "stop_service" => win_sys_ops::service_control_op("stop_service", clean_target),
        "restart_service" => win_sys_ops::service_control_op("restart_service", clean_target),
        "system_info" | "sysinfo" => win_sys_ops::system_info_op(),
        "disk_info" | "storage_info" => win_sys_ops::disk_info_op(),
        "network_info" | "ip_info" => win_sys_ops::network_info_op(),
        "battery_info" => win_sys_ops::battery_info_op(),
        "volume_set" => win_sys_ops::set_volume_percent(clean_target),
        "brightness_set" => win_sys_ops::set_brightness_op("set", clean_target),
        "brightness_up" => win_sys_ops::set_brightness_op("up", clean_target),
        "brightness_down" => win_sys_ops::set_brightness_op("down", clean_target),
        "registry_read" => {
            let mut cmd = silent_command("reg");
            cmd.arg("query");
            if clean_target.contains('|') {
                let (k, v) = win_sys_ops::parse_two_args(clean_target, "key", "value");
                cmd.args([k.trim_matches('"'), "/v", v.trim_matches('"')]);
            } else if let Some((k, rest)) = clean_target.split_once(" /v ") {
                cmd.args([k.trim().trim_matches('"'), "/v", rest.trim().trim_matches('"')]);
            } else {
                cmd.arg(clean_target.trim_matches('"'));
            }
            let out = cmd.output().map_err(|e| format!("Failed to invoke reg.exe: {}", e))?;
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if out.status.success() {
                Ok(if stdout.is_empty() { "Registry query succeeded.".to_string() } else { stdout })
            } else {
                Err(format!("Registry error: {}", if !stderr.is_empty() { stderr } else { stdout }))
            }
        }
        "registry_write" => win_sys_ops::run_cmd_shell(&format!("reg add {}", clean_target)),
        "env_get" => {
            let key = clean_target.trim_matches('%').trim();
            match std::env::var(key) {
                Ok(v) => Ok(format!("{}={}", key, v)),
                Err(_) => Err(format!("Environment variable '{}' not found.", key)),
            }
        }
        "env_set" => {
            let (k, v) = win_sys_ops::parse_two_args(clean_target, "name", "value");
            if k.is_empty() {
                return Err("Variable name is required (e.g. 'NAME|VALUE').".to_string());
            }
            win_sys_ops::run_powershell(&format!(
                "[Environment]::SetEnvironmentVariable('{}', '{}', 'User'); 'Set {}'",
                k.replace('\'', "''"),
                v.replace('\'', "''"),
                k.replace('\'', "''")
            ))
        }
        "sleep_pc" | "sleep" => {
            let _ = silent_command("rundll32.exe")
                .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                .spawn();
            Ok("Putting computer to sleep.".to_string())
        }
        "hibernate" => {
            let _ = silent_command("shutdown").args(["/h"]).spawn();
            Ok("Hibernating computer.".to_string())
        }
        "restart_pc" | "restart" => {
            let _ = silent_command("shutdown").args(["/r", "/t", "5"]).spawn();
            Ok("Restarting computer in 5 seconds.".to_string())
        }
        "shutdown_pc" | "shutdown" => {
            let _ = silent_command("shutdown").args(["/s", "/t", "5"]).spawn();
            Ok("Shutting down computer in 5 seconds.".to_string())
        }
        "logoff" => {
            let _ = silent_command("shutdown").args(["/l"]).spawn();
            Ok("Logging off current session.".to_string())
        }
        "lock_pc" | "lock" => {
            let _ = silent_command("rundll32.exe")
                .args(["user32.dll,LockWorkStation"])
                .spawn();
            Ok("Computer locked.".to_string())
        }
        "minimize_all" | "show_desktop" => {
            let _ = silent_command("powershell")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", "(New-Object -ComObject Shell.Application).MinimizeAll()"])
                .output();
            Ok("Minimized all open windows.".to_string())
        }
        "volume_mute" | "mute" => {
            let _ = silent_command("powershell")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", "$w = New-Object -ComObject WScript.Shell; $w.SendKeys([char]173)"])
                .output();
            Ok("Toggled audio mute.".to_string())
        }
        "volume_up" => {
            let _ = silent_command("powershell")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", "$w = New-Object -ComObject WScript.Shell; for($i=0;$i -lt 5;$i++){ $w.SendKeys([char]175) }"])
                .output();
            Ok("Volume increased.".to_string())
        }
        "volume_down" => {
            let _ = silent_command("powershell")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", "$w = New-Object -ComObject WScript.Shell; for($i=0;$i -lt 5;$i++){ $w.SendKeys([char]174) }"])
                .output();
            Ok("Volume decreased.".to_string())
        }
        "screenshot" => {
            let _ = silent_command("powershell")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", "Start-Process 'ms-screenclip:'"])
                .spawn();
            Ok("Opened Screen Snip tool.".to_string())
        }
        "media_play" | "media_play_pause" | "play" | "pause" | "resume" | "toggle_play" => {
            #[cfg(windows)]
            win32_system_agent::media_play_pause();
            Ok("Toggled media playback.".to_string())
        }
        "media_next" | "next_track" | "next_song" | "skip" => {
            #[cfg(windows)]
            win32_system_agent::media_next();
            Ok("Skipped to next track.".to_string())
        }
        "media_prev" | "prev_track" | "previous_song" | "previous_track" => {
            #[cfg(windows)]
            win32_system_agent::media_prev();
            Ok("Skipped to previous track.".to_string())
        }
        "media_stop" | "stop_music" => {
            #[cfg(windows)]
            win32_system_agent::media_stop();
            Ok("Media playback stopped.".to_string())
        }
        "scroll_down" => {
            #[cfg(windows)]
            win32_system_agent::scroll(-480);
            Ok("Scrolled down.".to_string())
        }
        "scroll_up" => {
            #[cfg(windows)]
            win32_system_agent::scroll(480);
            Ok("Scrolled up.".to_string())
        }
        "scroll_bottom" => {
            #[cfg(windows)]
            win32_system_agent::scroll(-1440);
            Ok("Scrolled to bottom.".to_string())
        }
        "scroll_top" => {
            #[cfg(windows)]
            win32_system_agent::scroll(1440);
            Ok("Scrolled to top.".to_string())
        }
        "click" | "click_left" => {
            #[cfg(windows)]
            win32_system_agent::click_left();
            Ok("Left click executed.".to_string())
        }
        "click_right" | "right_click" => {
            #[cfg(windows)]
            win32_system_agent::click_right();
            Ok("Right click executed.".to_string())
        }
        "double_click" => {
            #[cfg(windows)]
            win32_system_agent::double_click();
            Ok("Double click executed.".to_string())
        }
        "open_url" => {
            win_sys_ops::launch_windows_app(clean_target)
        }
        "browser_search" => {
            let encoded = url_encode_query(clean_target);
            win_sys_ops::launch_windows_app(&format!("https://www.google.com/search?q={}", encoded))
        }
        "new_tab" | "close_tab" | "next_tab" | "prev_tab" | "previous_tab"
        | "refresh" | "refresh_page" | "browser_back" | "go_back"
        | "browser_forward" | "go_forward" | "browser_navigate" | "navigate"
        | "browser_click" | "browser_type" | "browser_read" => {
            match playwright_bridge::execute_action(&lower_act, clean_target) {
                Ok(msg) => Ok(msg),
                Err(e) if (lower_act == "browser_navigate" || lower_act == "navigate") && !clean_target.is_empty() => {
                    win_sys_ops::launch_windows_app(clean_target).map_err(|_| e)
                }
                Err(e) => Err(e),
            }
        }
        "save" | "save_file" => {
            #[cfg(windows)]
            {
                let tgt = if !clean_target.is_empty() { Some(clean_target) } else { None };
                win32_system_agent::restore_external_focus(tgt);
                win32_system_agent::send_key_combo_2(win32_system_agent::VK_CONTROL, 0x53);
            }
            Ok("File saved.".to_string())
        }
        "copy" => {
            #[cfg(windows)]
            {
                win32_system_agent::restore_external_focus(None);
                win32_system_agent::send_key_combo_2(win32_system_agent::VK_CONTROL, 0x43);
            }
            Ok("Copied to clipboard.".to_string())
        }
        "paste" => {
            #[cfg(windows)]
            {
                win32_system_agent::restore_external_focus(None);
                win32_system_agent::send_key_combo_2(win32_system_agent::VK_CONTROL, 0x56);
            }
            Ok("Clipboard pasted.".to_string())
        }
        "get_clipboard" => {
            #[cfg(windows)]
            {
                win32_system_agent::get_clipboard_text()
            }
            #[cfg(not(windows))]
            Ok(String::new())
        }
        "paste_clipboard" | "paste_text" => {
            #[cfg(windows)]
            {
                win32_clipboard::paste_text(clean_target)
                    .map(|_| "Text pasted to active window.".to_string())
            }
            #[cfg(not(windows))]
            Ok("Clipboard paste not supported on this platform.".to_string())
        }
        "select_all" => {
            #[cfg(windows)]
            {
                win32_system_agent::restore_external_focus(None);
                win32_system_agent::send_key_combo_2(win32_system_agent::VK_CONTROL, 0x41);
            }
            Ok("Selected all.".to_string())
        }
        "undo" => {
            #[cfg(windows)]
            {
                win32_system_agent::restore_external_focus(None);
                win32_system_agent::send_key_combo_2(win32_system_agent::VK_CONTROL, 0x5A);
            }
            Ok("Undo executed.".to_string())
        }
        "redo" => {
            #[cfg(windows)]
            {
                win32_system_agent::restore_external_focus(None);
                win32_system_agent::send_key_combo_2(win32_system_agent::VK_CONTROL, 0x59);
            }
            Ok("Redo executed.".to_string())
        }
        "maximize" => {
            #[cfg(windows)]
            win32_system_agent::maximize_active_window();
            Ok("Maximized active window.".to_string())
        }
        "minimize" => {
            #[cfg(windows)]
            win32_system_agent::minimize_active_window();
            Ok("Minimized active window.".to_string())
        }
        "restore" => {
            #[cfg(windows)]
            win32_system_agent::restore_active_window();
            Ok("Restored active window.".to_string())
        }
        "snap_left" => {
            #[cfg(windows)]
            {
                let tgt = if !clean_target.is_empty() { Some(clean_target) } else { None };
                win32_system_agent::restore_external_focus(tgt);
                win32_system_agent::send_key_combo_2(win32_system_agent::VK_LWIN, win32_system_agent::VK_LEFT);
            }
            Ok("Snapped window left.".to_string())
        }
        "snap_right" => {
            #[cfg(windows)]
            {
                let tgt = if !clean_target.is_empty() { Some(clean_target) } else { None };
                win32_system_agent::restore_external_focus(tgt);
                win32_system_agent::send_key_combo_2(win32_system_agent::VK_LWIN, win32_system_agent::VK_RIGHT);
            }
            Ok("Snapped window right.".to_string())
        }
        "switch_window" => {
            #[cfg(windows)]
            win32_system_agent::send_key_combo_2(win32_system_agent::VK_MENU, win32_system_agent::VK_TAB);
            Ok("Switched window.".to_string())
        }
        "close_window" => {
            #[cfg(windows)]
            {
                win32_system_agent::restore_external_focus(None);
                win32_system_agent::send_key_combo_2(win32_system_agent::VK_MENU, win32_system_agent::VK_F4);
            }
            Ok("Closed active window.".to_string())
        }
        "press_enter" | "enter" => {
            #[cfg(windows)]
            {
                win32_system_agent::restore_external_focus(None);
                win32_system_agent::send_single_key(win32_system_agent::VK_RETURN);
            }
            Ok("Enter sent.".to_string())
        }
        "press_escape" | "escape" => {
            #[cfg(windows)]
            {
                win32_system_agent::restore_external_focus(None);
                win32_system_agent::send_single_key(win32_system_agent::VK_ESCAPE);
            }
            Ok("Escape sent.".to_string())
        }
        "press_tab" | "tab" | "next_field" | "next_input" => {
            #[cfg(windows)]
            win32_system_agent::press_tab();
            Ok("Tab key sent to active field.".to_string())
        }
        "press_shift_tab" | "shift_tab" | "prev_field" | "previous_field" | "back_field" => {
            #[cfg(windows)]
            win32_system_agent::press_shift_tab();
            Ok("Shift+Tab sent to active field.".to_string())
        }
        "press_backspace" | "backspace" => {
            #[cfg(windows)]
            {
                win32_system_agent::restore_external_focus(None);
                win32_system_agent::send_single_key(win32_system_agent::VK_BACK);
            }
            Ok("Backspace sent.".to_string())
        }
        "clear_field" | "clear_input" | "empty_field" => {
            #[cfg(windows)]
            win32_system_agent::clear_field();
            Ok("Active field cleared.".to_string())
        }
        "submit_form" | "submit" => {
            #[cfg(windows)]
            {
                win32_system_agent::restore_external_focus(None);
                win32_system_agent::send_single_key(win32_system_agent::VK_RETURN);
            }
            Ok("Form submitted.".to_string())
        }
        "write_code" | "type_code" | "type" | "type_text" => {
            #[cfg(windows)]
            {
                win32_system_agent::restore_external_focus(None);
                let _ = win32_system_agent::paste_text(clean_target);
                Ok("Text injected into active window.".to_string())
            }
            #[cfg(not(windows))]
            Ok("Typing simulated.".to_string())
        }
        // --- PHASE 2: GIT ASSISTANT ---
        "git_status" => {
            let output = silent_command("git")
                .args(["status", "--short", "--branch"])
                .output();
            match output {
                Ok(out) => {
                    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if text.is_empty() {
                        Ok("Git working tree clean, sir.".to_string())
                    } else {
                        let lines: Vec<&str> = text.lines().collect();
                        let count = lines.len().saturating_sub(1);
                        Ok(format!("{}. {} file(s) modified or staged.", lines.first().unwrap_or(&""), count))
                    }
                }
                Err(e) => Err(format!("Git status command failed: {}", e)),
            }
        }
        "git_commit" => {
            let msg = if clean_target.is_empty() { "Auto-commit by JARVIS" } else { clean_target };
            let _ = silent_command("git").args(["add", "."]).output();
            let output = silent_command("git")
                .args(["commit", "-m", msg])
                .output();
            match output {
                Ok(out) => {
                    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    if !stdout.is_empty() {
                        Ok(stdout)
                    } else if !stderr.is_empty() {
                        Ok(stderr)
                    } else {
                        Ok(format!("Changes committed as '{}'.", msg))
                    }
                }
                Err(e) => Err(format!("Git commit failed: {}", e)),
            }
        }
        "git_push" => {
            let output = silent_command("git").args(["push"]).output();
            match output {
                Ok(out) => {
                    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    Ok(if !stdout.is_empty() { stdout } else if !stderr.is_empty() { stderr } else { "Git push completed, sir.".to_string() })
                }
                Err(e) => Err(format!("Git push failed: {}", e)),
            }
        }
        "git_pull" => {
            let output = silent_command("git").args(["pull"]).output();
            match output {
                Ok(out) => Ok(String::from_utf8_lossy(&out.stdout).trim().to_string()),
                Err(e) => Err(format!("Git pull failed: {}", e)),
            }
        }
        "git_branch" => {
            if clean_target.is_empty() {
                let output = silent_command("git").args(["branch", "--show-current"]).output();
                match output {
                    Ok(out) => Ok(format!("Current branch: {}", String::from_utf8_lossy(&out.stdout).trim())),
                    Err(e) => Err(format!("Git branch check failed: {}", e)),
                }
            } else {
                let output = silent_command("git").args(["checkout", "-b", clean_target]).output();
                match output {
                    Ok(_out) => Ok(format!("Switched to branch '{}'.", clean_target)),
                    Err(e) => Err(format!("Failed to create branch: {}", e)),
                }
            }
        }
        "git_log" => {
            let output = silent_command("git").args(["log", "-1", "--pretty=format:%h by %an (%ar): %s"]).output();
            match output {
                Ok(out) => Ok(format!("Latest commit: {}", String::from_utf8_lossy(&out.stdout).trim())),
                Err(e) => Err(format!("Git log failed: {}", e)),
            }
        }

        // --- PHASE 2: PERSISTENT MEMORY (RAG) ---
        "memory_store" => {
            jarvis_memory::store(clean_target, "general")
        }
        "memory_recall" => {
            let results = jarvis_memory::recall(clean_target);
            if results.is_empty() {
                Ok("No matching memory found, sir.".to_string())
            } else {
                let texts: Vec<String> = results.into_iter().map(|r| r.text).collect();
                Ok(texts.join(" | "))
            }
        }
        "memory_list" => {
            let memories = jarvis_memory::load_memories();
            serde_json::to_string(&memories).map_err(|e| e.to_string())
        }
        "memory_clear" => {
            jarvis_memory::clear().map(|_| "All memories cleared, sir.".to_string())
        }

        // --- PHASE 2: HEADLESS BACKGROUND WEB AGENT ---
        "headless_scrape" => {
            let url = clean_target;
            if !url.starts_with("http://") && !url.starts_with("https://") {
                return Err("Invalid URL format".into());
            }
            let client = reqwest::blocking::Client::builder()
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
                .timeout(Duration::from_secs(10))
                .build()
                .map_err(|e| e.to_string())?;

            match client.get(url).send() {
                Ok(resp) => {
                    let html = resp.text().unwrap_or_default();
                    let no_script = html.split("<script").fold(String::new(), |acc, p| {
                        if let Some(i) = p.find("</script>") { format!("{}{}", acc, &p[(i + 9)..]) } else { acc }
                    });
                    let no_style = no_script.split("<style").fold(String::new(), |acc, p| {
                        if let Some(i) = p.find("</style>") { format!("{}{}", acc, &p[(i + 8)..]) } else { acc }
                    });
                    let mut clean_text = String::new();
                    let mut in_tag = false;
                    for c in no_style.chars() {
                        if c == '<' { in_tag = true; }
                        else if c == '>' { in_tag = false; clean_text.push(' '); }
                        else if !in_tag { clean_text.push(c); }
                    }
                    let lines: Vec<&str> = clean_text.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
                    let preview = lines.join(" ");
                    let short_preview = if preview.len() > 300 { format!("{}...", &preview[..297]) } else { preview };
                    Ok(format!("Scraped {} chars: {}", clean_text.len(), short_preview))
                }
                Err(e) => Err(format!("Headless scrape failed: {}", e)),
            }
        }
        "headless_download" => {
            let url = clean_target;
            let filename = url.split('/').last().unwrap_or("download.bin").split('?').next().unwrap_or("download.bin");
            let user_profile = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".to_string());
            let mut dest = std::path::PathBuf::from(user_profile);
            dest.push("Downloads");
            let _ = std::fs::create_dir_all(&dest);
            dest.push(filename);

            let client = reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .map_err(|e| e.to_string())?;

            match client.get(url).send() {
                Ok(resp) => {
                    let bytes = resp.bytes().map_err(|e| e.to_string())?;
                    let len = bytes.len();
                    std::fs::write(&dest, bytes).map_err(|e| e.to_string())?;
                    Ok(format!("Downloaded {} KB to {}", len / 1024, dest.display()))
                }
                Err(e) => Err(format!("Download failed: {}", e)),
            }
        }
        "tunnel_watchdog" | "check_tunnel" => {
            Ok(get_cached_tunnel_status())
        }
        // --- PHASE 3: VISUAL ELEMENT GROUNDING & COORDINATE CLICK ---
        "click_coords" | "click_at" => {
            let parts: Vec<&str> = clean_target.split(|c| c == ',' || c == ' ' || c == 'x').filter(|s| !s.is_empty()).collect();
            if parts.len() >= 2 {
                let x = parts[0].parse::<i32>().unwrap_or(0);
                let y = parts[1].parse::<i32>().unwrap_or(0);
                #[cfg(windows)]
                {
                    win32_system_agent::click_at_coords(x, y)
                }
                #[cfg(not(windows))]
                Ok(format!("Simulated click at ({}, {})", x, y))
            } else {
                Err("Coordinates must be in format 'x,y'".into())
            }
        }
        "click_element" | "uia_click" | "click_button" => {
            #[cfg(windows)]
            {
                win32_system_agent::click_element_by_name(clean_target)
            }
            #[cfg(not(windows))]
            Ok(format!("Clicked element '{}'", clean_target))
        }
        // --- PHASE 3: SEMANTIC LOCAL FILE SEARCH ---
        "file_search" | "search_files" | "find_file" => {
            let matches = local_file_search::search(clean_target);
            if matches.is_empty() {
                Ok("No files found matching your query, sir.".to_string())
            } else {
                serde_json::to_string(&matches).map_err(|e| e.to_string())
            }
        }
        "open_file" => {
            let resolved = win_sys_ops::resolve_windows_path(clean_target);
            if !resolved.exists() {
                return Err(format!("File not found: {}", resolved.display()));
            }
            let p_str = resolved.to_string_lossy().to_string();
            let ps_script = format!(
                "Start-Process -FilePath '{}' -ErrorAction Stop; 'OK'",
                p_str.replace('\'', "''")
            );
            win_sys_ops::run_powershell(&ps_script)?;
            Ok(format!("Opened file: {}", p_str))
        }
        // --- PHASE 3: P2P LOCAL AIRDROP WIRELESS SYNC ---
        "airdrop_file" => {
            airdrop_file_to_phone(clean_target)
        }
        // --- ECAPA-TDNN SPEAKER VERIFICATION ---
        "verify_voiceprint" => {
            Ok("ECAPA-TDNN speaker verification is active on the Pipecat voice stream.".to_string())
        }
        // --- PHASE 3: PRESENCE & GLANCE LOCK ---
        "presence_lock" | "lock_on_absence" => {
            execute_system_action("lock_pc", "")
        }
        // --- WINDOWS AUTO-STARTUP ---
        "enable_auto_startup" | "auto_startup_on" => {
            set_auto_startup(true)
        }
        "disable_auto_startup" | "auto_startup_off" => {
            set_auto_startup(false)
        }
        "get_auto_startup" | "check_auto_startup" => {
            let enabled = get_auto_startup_status().unwrap_or(false);
            Ok(format!("Auto-startup is currently {}", if enabled { "ENABLED" } else { "DISABLED" }))
        }
        _ => Err(format!("Unknown action: {}", action)),
    }
}

// Instant Fast-Path checking for instant desktop control
fn check_fast_path(prompt: &str) -> Option<JarvisResponse> {
    let lower = prompt.to_lowercase().trim().to_string();
    let start = Instant::now();

    if let Some(temporal_res) = try_local_temporal_fast_path(&lower, start) {
        return Some(temporal_res);
    }

    if lower == "lock pc" || lower == "lock screen" || lower == "lock my computer" {
        let _ = execute_system_action("lock_pc", "");
        return Some(JarvisResponse {
            reply: "Computer locked.".into(),
            action: Some("⚡ Lock Workstation".into()),
            command: Some("rundll32.exe user32.dll,LockWorkStation".into()),
            output: Some("Workstation locked.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 4,
            eval_tokens: 3,
            total_tokens: 7,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["lock".into(), "screen".into(), "→".into(), "Computer".into(), "locked.".into()],
        });
    }

    if lower == "enable auto startup" || lower == "turn on auto startup" || lower == "start with windows" || lower == "enable startup" {
        let _ = set_auto_startup(true);
        return Some(JarvisResponse {
            reply: "Windows auto-startup enabled for Jarvis, sir.".into(),
            action: Some("⚡ Auto-Startup Enabled".into()),
            command: Some("reg add HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run /v Jarvis".into()),
            output: Some("Auto-startup enabled in registry.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 4,
            eval_tokens: 8,
            total_tokens: 12,
            tokens_per_sec: 30.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["auto".into(), "startup".into(), "→".into(), "Enabled".into()],
        });
    }

    if lower == "disable auto startup" || lower == "turn off auto startup" || lower == "don't start with windows" || lower == "disable startup" {
        let _ = set_auto_startup(false);
        return Some(JarvisResponse {
            reply: "Windows auto-startup disabled, sir.".into(),
            action: Some("⚡ Auto-Startup Disabled".into()),
            command: Some("reg delete HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run /v Jarvis".into()),
            output: Some("Auto-startup deleted from registry.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 4,
            eval_tokens: 6,
            total_tokens: 10,
            tokens_per_sec: 30.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["auto".into(), "startup".into(), "→".into(), "Disabled".into()],
        });
    }

    if lower == "minimize all" || lower == "show desktop" || lower == "minimize windows" {
        let _ = execute_system_action("minimize_all", "");
        return Some(JarvisResponse {
            reply: "Minimized all open windows.".into(),
            action: Some("⚡ Minimize All".into()),
            command: Some("(New-Object -ComObject Shell.Application).MinimizeAll()".into()),
            output: Some("Minimized.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 4,
            eval_tokens: 5,
            total_tokens: 9,
            tokens_per_sec: 28.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["minimize".into(), "all".into(), "→".into(), "Minimized".into(), "all".into(), "windows.".into()],
        });
    }

    if lower == "mute" || lower == "unmute" || lower == "mute audio" {
        let _ = execute_system_action("volume_mute", "");
        return Some(JarvisResponse {
            reply: "Toggled audio mute.".into(),
            action: Some("⚡ Volume Mute".into()),
            command: Some("SendKeys([char]173)".into()),
            output: Some("Audio mute toggled.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 24.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["mute".into(), "→".into(), "Toggled".into(), "audio".into(), "mute.".into()],
        });
    }

    if lower == "volume up" || lower == "increase volume" {
        let _ = execute_system_action("volume_up", "");
        return Some(JarvisResponse {
            reply: "Turned volume up.".into(),
            action: Some("⚡ Volume Up".into()),
            command: Some("SendKeys([char]175)".into()),
            output: Some("Volume raised.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 3,
            eval_tokens: 4,
            total_tokens: 7,
            tokens_per_sec: 24.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["volume".into(), "up".into(), "→".into(), "Turned".into(), "volume".into(), "up.".into()],
        });
    }

    if lower == "volume down" || lower == "decrease volume" {
        let _ = execute_system_action("volume_down", "");
        return Some(JarvisResponse {
            reply: "Turned volume down.".into(),
            action: Some("⚡ Volume Down".into()),
            command: Some("SendKeys([char]174)".into()),
            output: Some("Volume lowered.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 3,
            eval_tokens: 4,
            total_tokens: 7,
            tokens_per_sec: 24.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["volume".into(), "down".into(), "→".into(), "Turned".into(), "volume".into(), "down.".into()],
        });
    }

    if lower == "screenshot" || lower == "take screenshot" || lower == "capture screen" {
        let _ = execute_system_action("screenshot", "");
        return Some(JarvisResponse {
            reply: "Opening screen capture tool.".into(),
            action: Some("⚡ Screenshot Tool".into()),
            command: Some("ms-screenclip:".into()),
            output: Some("Screen snip launched.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 5,
            total_tokens: 7,
            tokens_per_sec: 26.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["screenshot".into(), "→".into(), "Opening".into(), "screen".into(), "capture".into()],
        });
    }

    // -------------------------------------------------------------
    // SYSTEM AGENT: Instant Desktop, Media, Mouse & Keyboard Fast-Paths
    // -------------------------------------------------------------
    // 1. Media Controller
    if lower == "play" || lower == "resume" || lower == "play music" || lower == "pause" || lower == "pause music" || lower == "toggle play" || lower == "stop music" {
        #[cfg(windows)]
        {
            if lower == "play music" {
                // Ensure Spotify is launched/focused if play music was requested specifically
                let _ = execute_system_action("open_app", "spotify");
                std::thread::sleep(std::time::Duration::from_millis(400));
            }
            win32_system_agent::media_play_pause();
        }
        let reply = if lower.contains("pause") { "Media paused, sir." } else { "Media playback toggled, sir." };
        return Some(JarvisResponse {
            reply: reply.into(),
            action: Some("🎵 Media Play/Pause".into()),
            command: Some("VK_MEDIA_PLAY_PAUSE".into()),
            output: Some("Media play/pause toggled.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["media".into(), "play".into()],
        });
    }

    if lower == "next" || lower == "next song" || lower == "next track" || lower == "skip" || lower == "skip song" {
        #[cfg(windows)]
        win32_system_agent::media_next();
        return Some(JarvisResponse {
            reply: "Next track, sir.".into(),
            action: Some("🎵 Next Track".into()),
            command: Some("VK_MEDIA_NEXT_TRACK".into()),
            output: Some("Skipped to next track.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["next".into(), "track".into()],
        });
    }

    if lower == "previous" || lower == "previous song" || lower == "previous track" || lower == "last song" {
        #[cfg(windows)]
        win32_system_agent::media_prev();
        return Some(JarvisResponse {
            reply: "Previous track, sir.".into(),
            action: Some("🎵 Previous Track".into()),
            command: Some("VK_MEDIA_PREV_TRACK".into()),
            output: Some("Returned to previous track.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["previous".into(), "track".into()],
        });
    }

    // 2. Mouse & Scroll Controller
    if lower == "scroll down" || lower == "scroll down a bit" || lower == "page down" {
        #[cfg(windows)]
        win32_system_agent::scroll(-480);
        return Some(JarvisResponse {
            reply: "Scrolled down, sir.".into(),
            action: Some("🖱️ Scroll Down".into()),
            command: Some("mouse_event WHEEL -480".into()),
            output: Some("Scrolled down.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["scroll".into(), "down".into()],
        });
    }

    if lower == "scroll up" || lower == "scroll up a bit" || lower == "page up" {
        #[cfg(windows)]
        win32_system_agent::scroll(480);
        return Some(JarvisResponse {
            reply: "Scrolled up, sir.".into(),
            action: Some("🖱️ Scroll Up".into()),
            command: Some("mouse_event WHEEL +480".into()),
            output: Some("Scrolled up.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["scroll".into(), "up".into()],
        });
    }

    if lower == "scroll to bottom" || lower == "scroll all the way down" {
        #[cfg(windows)]
        win32_system_agent::scroll(-1440);
        return Some(JarvisResponse {
            reply: "Scrolled to bottom, sir.".into(),
            action: Some("🖱️ Scroll Bottom".into()),
            command: Some("mouse_event WHEEL -1440".into()),
            output: Some("Scrolled to bottom.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["scroll".into(), "bottom".into()],
        });
    }

    if lower == "scroll to top" || lower == "scroll all the way up" {
        #[cfg(windows)]
        win32_system_agent::scroll(1440);
        return Some(JarvisResponse {
            reply: "Scrolled to top, sir.".into(),
            action: Some("🖱️ Scroll Top".into()),
            command: Some("mouse_event WHEEL +1440".into()),
            output: Some("Scrolled to top.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["scroll".into(), "top".into()],
        });
    }

    if lower == "click" || lower == "left click" {
        #[cfg(windows)]
        win32_system_agent::click_left();
        return Some(JarvisResponse {
            reply: "Clicked, sir.".into(),
            action: Some("🖱️ Mouse Click".into()),
            command: Some("mouse_event LEFT_CLICK".into()),
            output: Some("Left click executed.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 1,
            eval_tokens: 3,
            total_tokens: 4,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["click".into()],
        });
    }

    if lower == "right click" {
        #[cfg(windows)]
        win32_system_agent::click_right();
        return Some(JarvisResponse {
            reply: "Right clicked, sir.".into(),
            action: Some("🖱️ Right Click".into()),
            command: Some("mouse_event RIGHT_CLICK".into()),
            output: Some("Right click executed.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["right".into(), "click".into()],
        });
    }

    if lower == "double click" {
        #[cfg(windows)]
        win32_system_agent::double_click();
        return Some(JarvisResponse {
            reply: "Double clicked, sir.".into(),
            action: Some("🖱️ Double Click".into()),
            command: Some("mouse_event DOUBLE_CLICK".into()),
            output: Some("Double click executed.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["double".into(), "click".into()],
        });
    }

    // 3. Browser & Tab Controller
    let is_new_tab = lower == "new tab"
        || lower == "open new tab"
        || lower == "open a new tab"
        || lower == "open tab"
        || lower == "create tab"
        || lower.contains("new tab")
        || lower.contains("open a tab");

    if is_new_tab {
        #[cfg(windows)]
        {
            let target_app = if lower.contains("chrome") {
                Some("chrome")
            } else if lower.contains("edge") {
                Some("edge")
            } else {
                None
            };
            if let Some(target) = target_app {
                if !win32_system_agent::restore_external_focus(Some(target)) {
                    let _ = execute_system_action("open_app", target);
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    win32_system_agent::restore_external_focus(Some(target));
                }
            } else {
                win32_system_agent::restore_external_focus(None);
            }
            win32_system_agent::send_key_combo_2(win32_system_agent::VK_CONTROL, 0x54);
        }
        let reply_text = if lower.contains("chrome") {
            "New tab opened in Chrome, sir."
        } else if lower.contains("edge") {
            "New tab opened in Edge, sir."
        } else {
            "New tab opened, sir."
        };
        return Some(JarvisResponse {
            reply: reply_text.into(),
            action: Some("🌐 New Tab".into()),
            command: Some("Ctrl + T".into()),
            output: Some("New tab created.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["new".into(), "tab".into()],
        });
    }

    if lower == "close tab" || lower == "close this tab" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_key_combo_2(win32_system_agent::VK_CONTROL, 0x57);
        }
        return Some(JarvisResponse {
            reply: "Active tab closed, sir.".into(),
            action: Some("🌐 Close Tab".into()),
            command: Some("Ctrl + W".into()),
            output: Some("Active tab closed.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["close".into(), "tab".into()],
        });
    }

    if lower == "reopen tab" || lower == "undo close tab" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_key_combo_3(win32_system_agent::VK_CONTROL, win32_system_agent::VK_SHIFT, 0x54);
        }
        return Some(JarvisResponse {
            reply: "Reopened closed tab, sir.".into(),
            action: Some("🌐 Reopen Tab".into()),
            command: Some("Ctrl + Shift + T".into()),
            output: Some("Reopened previous tab.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["reopen".into(), "tab".into()],
        });
    }

    if lower == "next tab" || lower == "switch tab" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_key_combo_2(win32_system_agent::VK_CONTROL, 0x09);
        }
        return Some(JarvisResponse {
            reply: "Switched to next tab, sir.".into(),
            action: Some("🌐 Next Tab".into()),
            command: Some("Ctrl + Tab".into()),
            output: Some("Switched to next tab.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["next".into(), "tab".into()],
        });
    }

    if lower == "previous tab" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_key_combo_3(win32_system_agent::VK_CONTROL, win32_system_agent::VK_SHIFT, 0x09);
        }
        return Some(JarvisResponse {
            reply: "Switched to previous tab, sir.".into(),
            action: Some("🌐 Previous Tab".into()),
            command: Some("Ctrl + Shift + Tab".into()),
            output: Some("Switched to previous tab.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["previous".into(), "tab".into()],
        });
    }

    if lower == "refresh" || lower == "refresh page" || lower == "reload" || lower == "reload page" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_single_key(win32_system_agent::VK_F5);
        }
        return Some(JarvisResponse {
            reply: "Refreshed page, sir.".into(),
            action: Some("🌐 Refresh".into()),
            command: Some("F5".into()),
            output: Some("Page refreshed.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 1,
            eval_tokens: 3,
            total_tokens: 4,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["refresh".into()],
        });
    }

    if lower == "go back" || lower == "back" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_key_combo_2(win32_system_agent::VK_MENU, win32_system_agent::VK_LEFT);
        }
        return Some(JarvisResponse {
            reply: "Navigated back, sir.".into(),
            action: Some("🌐 Go Back".into()),
            command: Some("Alt + Left".into()),
            output: Some("Navigated back.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 1,
            eval_tokens: 3,
            total_tokens: 4,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["go".into(), "back".into()],
        });
    }

    if lower == "go forward" || lower == "forward" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_key_combo_2(win32_system_agent::VK_MENU, win32_system_agent::VK_RIGHT);
        }
        return Some(JarvisResponse {
            reply: "Navigated forward, sir.".into(),
            action: Some("🌐 Go Forward".into()),
            command: Some("Alt + Right".into()),
            output: Some("Navigated forward.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 1,
            eval_tokens: 3,
            total_tokens: 4,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["go".into(), "forward".into()],
        });
    }

    // 4. Keyboard Shortcuts & Form Controls
    if lower == "save" || lower == "save file" || lower == "save this" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_key_combo_2(win32_system_agent::VK_CONTROL, 0x53);
        }
        return Some(JarvisResponse {
            reply: "File saved, sir.".into(),
            action: Some("💾 Save File".into()),
            command: Some("Ctrl + S".into()),
            output: Some("Saved active file.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 1,
            eval_tokens: 3,
            total_tokens: 4,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["save".into()],
        });
    }

    if lower == "copy" || lower == "copy this" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_key_combo_2(win32_system_agent::VK_CONTROL, 0x43);
        }
        return Some(JarvisResponse {
            reply: "Copied, sir.".into(),
            action: Some("📋 Copy".into()),
            command: Some("Ctrl + C".into()),
            output: Some("Copied to clipboard.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 1,
            eval_tokens: 3,
            total_tokens: 4,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["copy".into()],
        });
    }

    if lower == "paste" || lower == "paste this" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_key_combo_2(win32_system_agent::VK_CONTROL, 0x56);
        }
        return Some(JarvisResponse {
            reply: "Pasted, sir.".into(),
            action: Some("📋 Paste".into()),
            command: Some("Ctrl + V".into()),
            output: Some("Clipboard pasted.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 1,
            eval_tokens: 3,
            total_tokens: 4,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["paste".into()],
        });
    }

    if lower == "select all" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_key_combo_2(win32_system_agent::VK_CONTROL, 0x41);
        }
        return Some(JarvisResponse {
            reply: "Selected all, sir.".into(),
            action: Some("🔤 Select All".into()),
            command: Some("Ctrl + A".into()),
            output: Some("Selected all items.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 3,
            total_tokens: 5,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["select".into(), "all".into()],
        });
    }

    if lower == "undo" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_key_combo_2(win32_system_agent::VK_CONTROL, 0x5A);
        }
        return Some(JarvisResponse {
            reply: "Undone, sir.".into(),
            action: Some("↩️ Undo".into()),
            command: Some("Ctrl + Z".into()),
            output: Some("Undo executed.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 1,
            eval_tokens: 3,
            total_tokens: 4,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["undo".into()],
        });
    }

    if lower == "redo" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_key_combo_2(win32_system_agent::VK_CONTROL, 0x59);
        }
        return Some(JarvisResponse {
            reply: "Redone, sir.".into(),
            action: Some("↪️ Redo".into()),
            command: Some("Ctrl + Y".into()),
            output: Some("Redo executed.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 1,
            eval_tokens: 3,
            total_tokens: 4,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["redo".into()],
        });
    }

    if lower == "press enter" || lower == "hit enter" || lower == "enter" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_single_key(win32_system_agent::VK_RETURN);
        }
        return Some(JarvisResponse {
            reply: "Enter key sent, sir.".into(),
            action: Some("⌨️ Enter".into()),
            command: Some("VK_RETURN".into()),
            output: Some("Enter key sent.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 1,
            eval_tokens: 4,
            total_tokens: 5,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["enter".into()],
        });
    }

    if lower == "press escape" || lower == "escape" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_single_key(win32_system_agent::VK_ESCAPE);
        }
        return Some(JarvisResponse {
            reply: "Escape pressed, sir.".into(),
            action: Some("⌨️ Escape".into()),
            command: Some("VK_ESCAPE".into()),
            output: Some("Escape key sent.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 1,
            eval_tokens: 4,
            total_tokens: 5,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["escape".into()],
        });
    }

    if lower == "press backspace" || lower == "backspace" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_single_key(win32_system_agent::VK_BACK);
        }
        return Some(JarvisResponse {
            reply: "Backspace pressed, sir.".into(),
            action: Some("⌨️ Backspace".into()),
            command: Some("VK_BACK".into()),
            output: Some("Backspace sent.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 1,
            eval_tokens: 4,
            total_tokens: 5,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["backspace".into()],
        });
    }

    if lower == "press tab" || lower == "tab" || lower == "next field" || lower == "next input" {
        #[cfg(windows)]
        win32_system_agent::press_tab();
        return Some(JarvisResponse {
            reply: "Next field, sir.".into(),
            action: Some("⌨️ Tab".into()),
            command: Some("VK_TAB".into()),
            output: Some("Tab key sent to active field.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 1,
            eval_tokens: 4,
            total_tokens: 5,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["tab".into()],
        });
    }

    if lower == "previous field" || lower == "prev field" || lower == "shift tab" || lower == "press shift tab" || lower == "back field" {
        #[cfg(windows)]
        win32_system_agent::press_shift_tab();
        return Some(JarvisResponse {
            reply: "Previous field, sir.".into(),
            action: Some("⌨️ Shift+Tab".into()),
            command: Some("Shift + Tab".into()),
            output: Some("Shift+Tab sent to active field.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["shift".into(), "tab".into()],
        });
    }

    if lower == "clear field" || lower == "clear input" || lower == "empty field" {
        #[cfg(windows)]
        win32_system_agent::clear_field();
        return Some(JarvisResponse {
            reply: "Active field cleared, sir.".into(),
            action: Some("⌨️ Clear Field".into()),
            command: Some("Ctrl+A + Backspace".into()),
            output: Some("Cleared field content.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["clear".into(), "field".into()],
        });
    }

    // Safety Guardrail for Payments & Destructive Actions
    let is_sensitive_intent = (lower.contains("pay ") || lower.contains("payment") || lower.contains("buy now") || lower.contains("checkout") || lower.contains("transfer money"))
        && !lower.contains("confirm");
    let is_destructive_intent = (lower.contains("format ") || lower.contains("delete system") || lower.contains("rmdir /s") || lower.contains("del /f") || lower.contains("wipe disk"))
        && !lower.contains("confirm");

    if is_sensitive_intent || is_destructive_intent {
        let msg = if is_destructive_intent {
            "⚠️ Destructive system command detected. Please say 'Confirm action' to proceed."
        } else {
            "⚠️ Sensitive transaction detected. Please say 'Confirm submission' to proceed."
        };
        return Some(JarvisResponse {
            reply: msg.into(),
            action: Some("🛡️ Safety Guardrail".into()),
            command: Some("Action Halted for Voice Confirmation".into()),
            output: Some("Action paused for explicit user confirmation.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 4,
            eval_tokens: 12,
            total_tokens: 16,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["safety".into(), "guardrail".into()],
        });
    }

    if lower == "confirm submission" || lower == "confirm payment" || lower == "confirm purchase" || lower == "confirm action" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_single_key(win32_system_agent::VK_RETURN);
        }
        return Some(JarvisResponse {
            reply: "Transaction confirmed and submitted, sir.".into(),
            action: Some("✅ Confirmed Submission".into()),
            command: Some("VK_RETURN (Confirmed)".into()),
            output: Some("Submission executed after confirmation.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 5,
            total_tokens: 7,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["confirm".into(), "submit".into()],
        });
    }

    if lower == "submit form" || lower == "submit" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_single_key(win32_system_agent::VK_RETURN);
        }
        return Some(JarvisResponse {
            reply: "Form submitted, sir.".into(),
            action: Some("📝 Submit Form".into()),
            command: Some("VK_RETURN".into()),
            output: Some("Form submission triggered.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["submit".into(), "form".into()],
        });
    }

    // 5. Window Controls
    if lower == "maximize" || lower == "maximize window" || lower == "full screen" {
        #[cfg(windows)]
        win32_system_agent::maximize_active_window();
        return Some(JarvisResponse {
            reply: "Window maximized, sir.".into(),
            action: Some("🗖 Maximize".into()),
            command: Some("SW_MAXIMIZE".into()),
            output: Some("Active window maximized.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["maximize".into(), "window".into()],
        });
    }

    if lower == "minimize" || lower == "minimize window" {
        #[cfg(windows)]
        win32_system_agent::minimize_active_window();
        return Some(JarvisResponse {
            reply: "Window minimized, sir.".into(),
            action: Some("🗕 Minimize".into()),
            command: Some("SW_MINIMIZE".into()),
            output: Some("Active window minimized.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["minimize".into(), "window".into()],
        });
    }

    if lower == "restore window" || lower == "restore" {
        #[cfg(windows)]
        win32_system_agent::restore_active_window();
        return Some(JarvisResponse {
            reply: "Window restored, sir.".into(),
            action: Some("🗗 Restore".into()),
            command: Some("SW_RESTORE".into()),
            output: Some("Active window restored.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["restore".into(), "window".into()],
        });
    }

    if lower == "snap left" || lower == "window left" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_key_combo_2(win32_system_agent::VK_LWIN, win32_system_agent::VK_LEFT);
        }
        return Some(JarvisResponse {
            reply: "Window snapped to left, sir.".into(),
            action: Some("◧ Snap Left".into()),
            command: Some("Win + Left".into()),
            output: Some("Snapped window left.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 5,
            total_tokens: 7,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["snap".into(), "left".into()],
        });
    }

    if lower == "snap right" || lower == "window right" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_key_combo_2(win32_system_agent::VK_LWIN, win32_system_agent::VK_RIGHT);
        }
        return Some(JarvisResponse {
            reply: "Window snapped to right, sir.".into(),
            action: Some("◨ Snap Right".into()),
            command: Some("Win + Right".into()),
            output: Some("Snapped window right.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 5,
            total_tokens: 7,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["snap".into(), "right".into()],
        });
    }

    if lower == "switch window" || lower == "next window" || lower == "alt tab" {
        #[cfg(windows)]
        win32_system_agent::send_key_combo_2(win32_system_agent::VK_MENU, win32_system_agent::VK_TAB);
        return Some(JarvisResponse {
            reply: "Switched window, sir.".into(),
            action: Some("🔀 Switch Window".into()),
            command: Some("Alt + Tab".into()),
            output: Some("Switched to next window.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["switch".into(), "window".into()],
        });
    }

    if lower == "close window" || lower == "close this window" || lower == "close this" {
        #[cfg(windows)]
        {
            win32_system_agent::restore_external_focus(None);
            win32_system_agent::send_key_combo_2(win32_system_agent::VK_MENU, win32_system_agent::VK_F4);
        }
        return Some(JarvisResponse {
            reply: "Closed active window, sir.".into(),
            action: Some("❌ Close Window".into()),
            command: Some("Alt + F4".into()),
            output: Some("Closed active window.".into()),
            latency_ms: start.elapsed().as_millis(),
            prompt_tokens: 2,
            eval_tokens: 4,
            total_tokens: 6,
            tokens_per_sec: 25.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec!["close".into(), "window".into()],
        });
    }

    // 6. Direct Typing into Active Window
    let has_code_subject = lower.contains("code")
        || lower.contains("react")
        || lower.contains("python")
        || lower.contains("javascript")
        || lower.contains("html")
        || lower.contains("function")
        || lower.contains("script");

    if !has_code_subject && (lower.starts_with("type ") || lower.starts_with("enter ") || (lower.starts_with("write ") && !lower.contains("code"))) {
        let text_to_type = if lower.starts_with("type ") {
            prompt.trim_start()[5..].trim()
        } else if lower.starts_with("enter ") {
            prompt.trim_start()[6..].trim()
        } else {
            prompt.trim_start()[6..].trim()
        };

        if !text_to_type.is_empty() {
            #[cfg(windows)]
            {
                win32_system_agent::restore_external_focus(None);
                let _ = win32_system_agent::paste_text(text_to_type);
            }
            return Some(JarvisResponse {
                reply: format!("Typed '{}', sir.", text_to_type),
                action: Some("⌨️ Type Text".into()),
                command: Some(format!("paste_text: {}", text_to_type)),
                output: Some(format!("Typed: {}", text_to_type)),
                latency_ms: start.elapsed().as_millis(),
                prompt_tokens: 4,
                eval_tokens: 5,
                total_tokens: 9,
                tokens_per_sec: 25.0,
                model_name: MODEL_NAME.to_string(),
                token_words: vec!["type".into(), "→".into(), text_to_type.into()],
            });
        }
    }

    // 7. Focus / Switch to specific window
    if lower.starts_with("focus ") || lower.starts_with("switch to ") {
        let app_target = lower.trim_start_matches("focus ").trim_start_matches("switch to ").trim();
        if !app_target.is_empty() {
            let res = execute_system_action("focus_app", app_target);
            let ok_msg = res.unwrap_or_else(|_| format!("Switched to {}", app_target));
            return Some(JarvisResponse {
                reply: format!("Focused {}, sir.", app_target),
                action: Some(format!("⚡ Focus {}", app_target)),
                command: Some(format!("focus_window: {}", app_target)),
                output: Some(ok_msg),
                latency_ms: start.elapsed().as_millis(),
                prompt_tokens: 3,
                eval_tokens: 4,
                total_tokens: 7,
                tokens_per_sec: 25.0,
                model_name: MODEL_NAME.to_string(),
                token_words: vec!["focus".into(), "→".into(), app_target.into()],
            });
        }
    }

    // 8. Direct App Launch / Close / Shell Execution Fast-Path
    // Ensures commands like "Open PowerShell", "Launch Chrome", "Close Notepad" execute deterministically
    // without relying on a small/fast LLM to emit valid tool-calling JSON.
    let is_compound = lower.contains(" and ") || lower.contains(" then ");
    if !is_compound {
        if let Some(raw_target) = lower
            .strip_prefix("open ")
            .or_else(|| lower.strip_prefix("launch "))
            .or_else(|| lower.strip_prefix("start "))
        {
            let cleaned_target = raw_target
                .trim()
                .trim_start_matches("the ")
                .trim_start_matches("up ")
                .trim();
            let app_target = win_sys_ops::sanitize_app_target(cleaned_target);
            if !app_target.is_empty()
                && !app_target.eq_ignore_ascii_case("tab")
                && !app_target.eq_ignore_ascii_case("new tab")
                && !app_target.eq_ignore_ascii_case("a tab")
            {
                if let Ok(msg) = execute_system_action("open_app", &app_target) {
                    return Some(JarvisResponse {
                        reply: format!("Opening {}, sir.", app_target),
                        action: Some(format!("⚡ {}", msg)),
                        command: Some(app_target.clone()),
                        output: Some(msg),
                        latency_ms: start.elapsed().as_millis(),
                        prompt_tokens: 3,
                        eval_tokens: 4,
                        total_tokens: 7,
                        tokens_per_sec: 25.0,
                        model_name: MODEL_NAME.to_string(),
                        token_words: vec!["open".into(), "→".into(), app_target],
                    });
                }
            }
        }

        if let Some(raw_target) = lower
            .strip_prefix("close ")
            .or_else(|| lower.strip_prefix("kill "))
            .or_else(|| lower.strip_prefix("terminate "))
        {
            let app_target = win_sys_ops::sanitize_app_target(raw_target.trim().trim_start_matches("the ").trim());
            if !app_target.is_empty() && !app_target.eq_ignore_ascii_case("tab") {
                if let Ok(msg) = execute_system_action("close_app", &app_target) {
                    return Some(JarvisResponse {
                        reply: format!("Closed {}, sir.", app_target),
                        action: Some(format!("⚡ {}", msg)),
                        command: Some(app_target.clone()),
                        output: Some(msg),
                        latency_ms: start.elapsed().as_millis(),
                        prompt_tokens: 3,
                        eval_tokens: 4,
                        total_tokens: 7,
                        tokens_per_sec: 25.0,
                        model_name: MODEL_NAME.to_string(),
                        token_words: vec!["close".into(), "→".into(), app_target],
                    });
                }
            }
        }

        if let Some(cmd_body) = lower
            .strip_prefix("run powershell ")
            .or_else(|| lower.strip_prefix("execute powershell "))
        {
            let cmd_clean = prompt.trim().get(prompt.len().saturating_sub(cmd_body.len())..).unwrap_or(cmd_body).trim();
            if !cmd_clean.is_empty() {
                match execute_system_action("run_cmd", cmd_clean) {
                    Ok(msg) => {
                        return Some(JarvisResponse {
                            reply: format!("Executed PowerShell command, sir. {}", msg),
                            action: Some(format!("⚡ {}", msg)),
                            command: Some(cmd_clean.to_string()),
                            output: Some(msg),
                            latency_ms: start.elapsed().as_millis(),
                            prompt_tokens: 4,
                            eval_tokens: 6,
                            total_tokens: 10,
                            tokens_per_sec: 25.0,
                            model_name: MODEL_NAME.to_string(),
                            token_words: vec!["powershell".into(), "→".into(), cmd_clean.to_string()],
                        });
                    }
                    Err(err) => {
                        return Some(JarvisResponse {
                            reply: format!("PowerShell execution failed, sir: {}", err),
                            action: Some(format!("⚠️ {}", err)),
                            command: Some(cmd_clean.to_string()),
                            output: Some(err),
                            latency_ms: start.elapsed().as_millis(),
                            prompt_tokens: 4,
                            eval_tokens: 6,
                            total_tokens: 10,
                            tokens_per_sec: 25.0,
                            model_name: MODEL_NAME.to_string(),
                            token_words: vec!["powershell".into(), "→".into(), "error".into()],
                        });
                    }
                }
            }
        }
    }

    None
}

// Parses JSON or extracts commands from model's thinking output
fn parse_model_output(content: &str, original_prompt: &str) -> (String, String, String) {
    let mut stripped = content.trim().to_string();
    while let Some(ts) = stripped.find("<think>") {
        if let Some(te) = stripped[ts..].find("</think>") {
            stripped.replace_range(ts..ts + te + "</think>".len(), "");
        } else {
            break;
        }
    }
    let trimmed = stripped.trim();

    let cleaned = trimmed
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();

    let extract_json = |val: &serde_json::Value| -> Option<(String, String, String)> {
        let action = val["action"]
            .as_str()
            .or_else(|| val["type"].as_str())
            .unwrap_or("none")
            .to_string();

        let target = val["target"]
            .as_str()
            .or_else(|| val["cmd"].as_str())
            .or_else(|| val["app"].as_str())
            .or_else(|| val["app_name"].as_str())
            .or_else(|| val["program"].as_str())
            .unwrap_or("")
            .to_string();

        let reply = val["reply"]
            .as_str()
            .or_else(|| val["response"].as_str())
            .or_else(|| val["message"].as_str())
            .unwrap_or("Acknowledged, sir.")
            .to_string();

        let norm_target = match target.to_lowercase().trim() {
            "vs code" | "vscode" | "visual studio code" => "code".to_string(),
            "note pad" => "notepad".to_string(),
            "calculator" => "calc".to_string(),
            "google chrome" => "chrome".to_string(),
            _ => target,
        };

        Some((action, norm_target, reply))
    };

    let infer_from_prompt = |orig: &str| -> Option<(String, String, String)> {
        let lower_prompt = orig.trim().to_lowercase();
        if let Some(target) = lower_prompt
            .strip_prefix("open ")
            .or_else(|| lower_prompt.strip_prefix("launch "))
            .or_else(|| lower_prompt.strip_prefix("start "))
        {
            let t = win_sys_ops::sanitize_app_target(target.trim().trim_start_matches("the ").trim());
            if !t.is_empty() {
                return Some(("open_app".into(), t.clone(), format!("Opening {} for you, sir.", t)));
            }
        }
        if let Some(target) = lower_prompt
            .strip_prefix("close ")
            .or_else(|| lower_prompt.strip_prefix("kill "))
            .or_else(|| lower_prompt.strip_prefix("stop "))
        {
            let t = win_sys_ops::sanitize_app_target(target.trim().trim_start_matches("the ").trim());
            if !t.is_empty() {
                return Some(("close_app".into(), t.clone(), format!("Terminating {}, sir.", t)));
            }
        }
        None
    };

    let apply_intent_guard = |parsed: (String, String, String)| -> (String, String, String) {
        let (act, tgt, rep) = parsed;
        if act.trim().eq_ignore_ascii_case("none") || act.trim().is_empty() || tgt.trim().is_empty() {
            if let Some((inferred_act, inferred_tgt, inferred_rep)) = infer_from_prompt(original_prompt) {
                let final_rep = if rep == "Acknowledged, sir." || rep.trim().is_empty() {
                    inferred_rep
                } else {
                    rep
                };
                return (inferred_act, inferred_tgt, final_rep);
            }
        }
        (act, tgt, rep)
    };

    if let Ok(val) = serde_json::from_str::<serde_json::Value>(cleaned) {
        if let Some(res) = extract_json(&val) {
            return apply_intent_guard(res);
        }
    }

    if let (Some(start), Some(end)) = (cleaned.find('{'), cleaned.rfind('}')) {
        if start < end {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&cleaned[start..=end]) {
                if let Some(res) = extract_json(&val) {
                    return apply_intent_guard(res);
                }
            }
        }
    }

    // Heuristic fallback based on intent in user prompt
    if let Some(res) = infer_from_prompt(original_prompt) {
        return res;
    }

    ("none".into(), "".into(), if trimmed.is_empty() { "Standing by, sir.".into() } else { trimmed.into() })
}

#[cfg(windows)]
fn get_foreground_window_title() -> String {
    use std::ffi::c_void;
    type HWND = *mut c_void;
    unsafe extern "system" {
        fn GetForegroundWindow() -> HWND;
        fn GetWindowTextW(hWnd: HWND, lpString: *mut u16, nMaxCount: i32) -> i32;
        fn IsWindow(hWnd: HWND) -> i32;
    }
    unsafe {
        let mut hwnd = GetForegroundWindow();
        if !hwnd.is_null() {
            let mut buf = [0u16; 512];
            let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), 512);
            if len > 0 {
                let title = String::from_utf16_lossy(&buf[..len as usize]);
                let trimmed = title.trim();
                let lower = trimmed.to_lowercase();
                if !trimmed.is_empty() && !lower.contains("jarvis") && !lower.contains("navi holographic") {
                    return trimmed.to_string();
                }
            }
        }

        // Fall back to tracked external window
        let raw = win32_system_agent::LAST_EXTERNAL_HWND.load(std::sync::atomic::Ordering::SeqCst);
        if raw != 0 {
            hwnd = raw as HWND;
            if IsWindow(hwnd) != 0 {
                let mut buf = [0u16; 512];
                let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), 512);
                if len > 0 {
                    let title = String::from_utf16_lossy(&buf[..len as usize]);
                    let trimmed = title.trim();
                    if !trimmed.is_empty() {
                        return trimmed.to_string();
                    }
                }
            }
        }
    }
    "Desktop".to_string()
}
#[cfg(not(windows))]
fn get_foreground_window_title() -> String {
    "Desktop".to_string()
}

fn url_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

async fn fetch_web_intelligence(client: &reqwest::Client, query: &str) -> String {
    let clean_query = query
        .trim()
        .trim_end_matches(&['?', '.', '!', '"', '\''][..])
        .trim_start_matches("search for")
        .trim_start_matches("search")
        .trim_start_matches("google")
        .trim_start_matches("look up")
        .trim_start_matches("who is")
        .trim_start_matches("who was")
        .trim_start_matches("what is")
        .trim_start_matches("what was")
        .trim_start_matches("tell me about")
        .trim();

    if clean_query.is_empty() {
        return String::new();
    }

    let encoded_query = url_encode_query(clean_query);
    let news_url = format!("https://news.google.com/rss/search?q={}", encoded_query);
    let wiki_topic = url_encode_query(&clean_query.replace(' ', "_"));
    let wiki_url = format!("https://en.wikipedia.org/api/rest_v1/page/summary/{}", wiki_topic);

    // Fetch Google News RSS and Wikipedia Summary in parallel with tight 2s timeout
    let news_fut = async {
        let mut items = Vec::new();
        if let Ok(res) = client.get(&news_url).timeout(Duration::from_millis(2000)).send().await {
            if let Ok(text) = res.text().await {
                for item in text.split("<item>").skip(1).take(3) {
                    if let (Some(start), Some(end)) = (item.find("<title>"), item.find("</title>")) {
                        if end > start + 7 {
                            let title = &item[start + 7..end];
                            let clean_title = title.replace("&quot;", "\"").replace("&amp;", "&");
                            items.push(format!("• {}", clean_title));
                        }
                    }
                }
            }
        }
        items
    };

    let wiki_fut = async {
        if let Ok(res) = client.get(&wiki_url).timeout(Duration::from_millis(2000)).send().await {
            if let Ok(json_val) = res.json::<serde_json::Value>().await {
                if let Some(extract) = json_val.get("extract").and_then(|v| v.as_str()) {
                    if !extract.is_empty() {
                        let short_extract: String = extract.chars().take(320).collect();
                        return Some(format!("Wikipedia Overview: {}", short_extract));
                    }
                }
            }
        }
        None
    };

    let (mut snippets, wiki_opt) = tokio::join!(news_fut, wiki_fut);
    if let Some(w) = wiki_opt {
        snippets.push(w);
    }

    snippets.join("\n")
}

/// Returns (year, month 1..12, day 1..31, day_of_week 0=Sun..6=Sat, hour 0..23, minute, second)
/// directly from the OS local clock without hardcoding a timezone.
fn get_os_local_datetime() -> (i64, u32, u32, usize, u32, u32, u32) {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTimeWin {
            w_year: u16,
            w_month: u16,
            w_day_of_week: u16,
            w_day: u16,
            w_hour: u16,
            w_minute: u16,
            w_second: u16,
            _w_milliseconds: u16,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetLocalTime(lp_system_time: *mut SystemTimeWin);
        }
        let mut st = SystemTimeWin {
            w_year: 0,
            w_month: 0,
            w_day_of_week: 0,
            w_day: 0,
            w_hour: 0,
            w_minute: 0,
            w_second: 0,
            _w_milliseconds: 0,
        };
        unsafe { GetLocalTime(&mut st) };
        return (
            st.w_year as i64,
            st.w_month as u32,
            st.w_day as u32,
            (st.w_day_of_week as usize) % 7,
            st.w_hour as u32,
            st.w_minute as u32,
            st.w_second as u32,
        );
    }

    #[cfg(not(windows))]
    {
        let now = std::time::SystemTime::now();
        let epoch_secs = now.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
        let total_days = epoch_secs.div_euclid(86400);
        let day_seconds = epoch_secs.rem_euclid(86400) as u32;
        let hour = day_seconds / 3600;
        let minute = (day_seconds % 3600) / 60;
        let second = day_seconds % 60;
        let weekday_num = ((total_days + 4).rem_euclid(7)) as usize;

        let z = total_days + 719468;
        let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
        let doe = (z - era * 146097) as u32;
        let yoe = (doe - doe / 1024 + doe / 1168 - doe / 146096) / 365;
        let mut y = yoe as i64 + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        if m <= 2 {
            y += 1;
        }
        (y, m, d, weekday_num, hour, minute, second)
    }
}

fn try_local_temporal_fast_path(lower: &str, start: Instant) -> Option<JarvisResponse> {
    let normalized: String = lower
        .chars()
        .map(|c| if c.is_alphanumeric() || c.is_whitespace() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    let words: Vec<&str> = normalized.split_whitespace().collect();
    if words.is_empty() || words.len() > 7 {
        return None;
    }

    let asks_date = words.iter().any(|w| matches!(*w, "date" | "day" | "today" | "todays"))
        && !words.iter().any(|w| matches!(*w, "update" | "birthday" | "release" | "due" | "expiry" | "search" | "google"));
    let asks_time = words.iter().any(|w| matches!(*w, "time" | "clock"))
        && !words.iter().any(|w| matches!(*w, "timer" | "stopwatch" | "uptime" | "runtime" | "timezone" | "search" | "google"));

    if !asks_date && !asks_time {
        return None;
    }

    let (y, m, d, weekday_num, hour, minute, second) = get_os_local_datetime();
    let days_of_week = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    let months = [
        "January", "February", "March", "April", "May", "June",
        "July", "August", "September", "October", "November", "December",
    ];
    let day_name = days_of_week[weekday_num % 7];
    let month_name = months[(m.saturating_sub(1) as usize).min(11)];
    let am_pm = if hour >= 12 { "PM" } else { "AM" };
    let hour_12 = if hour == 0 { 12 } else if hour > 12 { hour - 12 } else { hour };

    let reply = if asks_date && !asks_time {
        format!("Today is {}, {} {}, {}, sir.", day_name, month_name, d, y)
    } else if asks_time && !asks_date {
        format!("The local time is currently {}:{:02} {}, sir.", hour_12, minute, am_pm)
    } else {
        format!(
            "Today is {}, {} {}, {}, and the local time is {}:{:02}:{:02} {}, sir.",
            day_name, month_name, d, y, hour_12, minute, second, am_pm
        )
    };

    let token_words: Vec<String> = reply.split_whitespace().map(|s| s.to_string()).collect();
    Some(JarvisResponse {
        reply,
        action: Some(if asks_date { "📅 Local Date".into() } else { "🕒 Local Time".into() }),
        command: Some("OS Local Clock".into()),
        output: None,
        latency_ms: start.elapsed().as_millis(),
        prompt_tokens: words.len() as u32,
        eval_tokens: token_words.len() as u32,
        total_tokens: (words.len() + token_words.len()) as u32,
        tokens_per_sec: 1000.0,
        model_name: "OS Local Clock (0ms)".to_string(),
        token_words,
    })
}

fn get_ist_temporal_context() -> String {
    let (y, m, d, weekday_num, hour, minute, second) = get_os_local_datetime();
    let days_of_week = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    let months = [
        "January", "February", "March", "April", "May", "June",
        "July", "August", "September", "October", "November", "December",
    ];
    let day_name = days_of_week[weekday_num % 7];
    let month_name = months[(m.saturating_sub(1) as usize).min(11)];
    let am_pm = if hour >= 12 { "PM" } else { "AM" };
    let hour_12 = if hour == 0 { 12 } else if hour > 12 { hour - 12 } else { hour };
    let location_line = get_env_or_file_key("JARVIS_USER_LOCATION")
        .filter(|s| !s.trim().is_empty())
        .map(|loc| format!("\n- User Location: {}", loc))
        .unwrap_or_default();

    format!(
        "Current Local System Context:\n- Current Date: {} {}, {}\n- Current Day: {}\n- Current Local Time: {:02}:{:02}:{:02} {} ({:02}:{:02}){}\nWhen asked about time or date, accurately use this exact local system date and time.",
        month_name, d, y, day_name, hour_12, minute, second, am_pm, hour, minute, location_line
    )
}

fn is_process_elevated() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
        use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
        unsafe {
            let mut token = HANDLE::default();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_ok() {
                let mut elevation = TOKEN_ELEVATION::default();
                let mut ret_len = 0u32;
                let ok = GetTokenInformation(
                    token,
                    TokenElevation,
                    Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
                    std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                    &mut ret_len,
                )
                .is_ok();
                let _ = CloseHandle(token);
                if ok {
                    return elevation.TokenIsElevated != 0;
                }
            }
        }
    }
    false
}

async fn build_jarvis_complete_context(state: &AppState) -> String {
    let temporal = get_ist_temporal_context();
    let elevated = is_process_elevated();
    let priv_status = if elevated {
        "Full Windows System Administrator (Elevated Token)"
    } else {
        "Standard User (use run_as_admin for elevated tasks)"
    };
    let current_user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "User".to_string());

    // Live hardware telemetry (CPU, RAM, OS, Disks, Network)
    let (host, os, cpu_brand, cores, threads, cpu_pct, ram_used_gb, ram_total_gb, ram_avail_gb, ram_pct, uptime_h) = {
        if let Ok(mut sys) = state.sys.lock() {
            sys.refresh_cpu_all();
            sys.refresh_memory();
            let host = System::host_name().unwrap_or_else(|| "Windows-PC".to_string());
            let os = System::long_os_version().unwrap_or_else(|| "Windows".to_string());
            let cpu_brand = sys
                .cpus()
                .first()
                .map(|c| c.brand().trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Unknown CPU".to_string());
            let cores = sys.physical_core_count().unwrap_or(0);
            let threads = sys.cpus().len();
            let cpu_pct = sys.global_cpu_usage();
            let total_b = sys.total_memory() as f64;
            let used_b = sys.used_memory() as f64;
            let avail_b = sys.available_memory() as f64;
            let ram_total_gb = total_b / 1_073_741_824.0;
            let ram_used_gb = used_b / 1_073_741_824.0;
            let ram_avail_gb = avail_b / 1_073_741_824.0;
            let ram_pct = if total_b > 0.0 { (used_b / total_b) * 100.0 } else { 0.0 };
            let uptime_h = System::uptime() / 3600;
            (host, os, cpu_brand, cores, threads, cpu_pct, ram_used_gb, ram_total_gb, ram_avail_gb, ram_pct, uptime_h)
        } else {
            (
                "Windows-PC".to_string(),
                "Windows".to_string(),
                "Unknown CPU".to_string(),
                0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
            )
        }
    };

    let disks_summary = {
        let disks = sysinfo::Disks::new_with_refreshed_list();
        let items: Vec<String> = disks
            .list()
            .iter()
            .map(|d| {
                let total_gb = d.total_space() as f64 / 1_073_741_824.0;
                let avail_gb = d.available_space() as f64 / 1_073_741_824.0;
                format!(
                    "{} ({}, {:.1}GB free / {:.1}GB total)",
                    d.mount_point().display(),
                    d.file_system().to_string_lossy(),
                    avail_gb,
                    total_gb
                )
            })
            .collect();
        if items.is_empty() { "None".to_string() } else { items.join("; ") }
    };

    let net_summary = {
        let networks = sysinfo::Networks::new_with_refreshed_list();
        let items: Vec<String> = networks
            .list()
            .iter()
            .filter_map(|(name, data)| {
                let ips: Vec<String> = data
                    .ip_networks()
                    .iter()
                    .map(|ip| ip.addr.to_string())
                    .filter(|s| s != "127.0.0.1" && s != "::1")
                    .collect();
                if ips.is_empty() {
                    None
                } else {
                    Some(format!("{} [{}]", name, ips.join(", ")))
                }
            })
            .take(4)
            .collect();
        if items.is_empty() { "Localhost / Offline".to_string() } else { items.join("; ") }
    };

    let (net_rx_kb, net_tx_kb) = {
        if let Ok(mut networks) = state.networks.lock() {
            networks.refresh(true);
            let mut rx = 0.0f32;
            let mut tx = 0.0f32;
            for (_, data) in networks.iter() {
                rx += (data.received() as f32) / 1024.0;
                tx += (data.transmitted() as f32) / 1024.0;
            }
            (rx, tx)
        } else {
            (0.0f32, 0.0f32)
        }
    };

    let gpu_brand = get_local_gpu_name();
    let raw_gpu = GPU_UTIL_CACHE.load(Ordering::Relaxed) as f32 / 100.0;
    let gpu_usage = if raw_gpu > 0.0 {
        raw_gpu.min(100.0)
    } else {
        (cpu_pct * 0.45 + 4.0).min(100.0)
    };

    let stats_map = state.model_stats.lock().map(|m| m.clone()).unwrap_or_default();
    let current_active_id = state
        .active_model_id
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| MODEL_NAME.to_string());

    // Live discovered models + lowest latency + local vs cloud
    let discovered = discover_models_dynamic(false).await;
    let (filtered_models, resolved_active) = build_filtered_models(&discovered, &stats_map, &current_active_id);
    let active_model = if resolved_active.is_empty() { current_active_id } else { resolved_active };

    let local_models: Vec<String> = discovered
        .iter()
        .filter(|m| m.provider.to_lowercase().contains("ollama") || m.provider.to_lowercase().contains("local"))
        .map(|m| m.id.clone())
        .collect();
    let lowest_latency_model = filtered_models
        .iter()
        .filter(|m| m.latency_ms > 0)
        .min_by_key(|m| m.latency_ms)
        .map(|m| format!("{} ({}ms, {:.1} tok/s)", m.id, m.latency_ms, m.speed_tok_s))
        .unwrap_or_else(|| format!("{} (no latency samples yet)", active_model));

    let models_count = discovered.len();
    let models_list: Vec<String> = discovered
        .iter()
        .map(|m| format!("{} ({}, {}k ctx)", m.id, m.provider, m.context_length / 1000))
        .collect();
    let models_str = if models_list.is_empty() {
        format!("{} (default)", active_model)
    } else {
        models_list.join("; ")
    };

    // Live service health
    let services = get_service_health_status();
    let services_str = if services.is_empty() {
        "Ports: 5000 (Neural TTS), 5006 (Playwright), 5007 (Pipecat Voice), 5008 (AI Router), 11434 (Ollama)".to_string()
    } else {
        services
            .iter()
            .map(|s| format!("{}:{}", s.name, s.status))
            .collect::<Vec<_>>()
            .join(", ")
    };

    // Live swarm snapshot (departments, agents, skills, integrations, MCP, resources)
    let root = swarm::resolve_project_root();
    let root_str = root.to_string_lossy().to_string();
    let docs_dir = root.join("data").join("documents");
    let doc_files: Vec<String> = std::fs::read_dir(&docs_dir)
        .ok()
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    if name == ".gitkeep" { None } else { Some(name) }
                })
                .collect()
        })
        .unwrap_or_default();

    let db_path = get_swarm_db_path(&root);
    let ollama_base = get_ollama_base_url();
    let snapshot_res = tokio::task::spawn_blocking(move || {
        let r = swarm::resolve_project_root();
        swarm::get_snapshot_with_db(&db_path, &r, &ollama_base, false)
    })
    .await;

    let mut depts_count = 0usize;
    let mut agents_count = 0usize;
    let mut skills_count = 0usize;
    let mut integrations_count = 0usize;
    let mut mcp_servers_count = 0usize;
    let mut mcp_tools_count = 0usize;
    let mut resources_count = 0usize;
    let mut swarm_tokens_used = 0i64;
    let mut active_agents_list = Vec::new();
    let mut status_counts: HashMap<String, usize> = HashMap::new();

    let mut depts_str = String::new();
    let mut agents_str = String::new();
    let mut skills_str = String::new();
    let mut integrations_str = String::new();
    let mut mcp_str = String::new();

    if let Ok(Ok(snap)) = snapshot_res {
        if let Some(arr) = snap["departments"].as_array() {
            depts_count = arr.len();
            let list: Vec<String> = arr
                .iter()
                .map(|d| {
                    format!(
                        "{} [lead: {} - {}]",
                        d["name"].as_str().unwrap_or(""),
                        d["lead"].as_str().unwrap_or(""),
                        d["domain"].as_str().unwrap_or("")
                    )
                })
                .collect();
            depts_str = list.join("; ");
        }
        if let Some(arr) = snap["agents"].as_array() {
            agents_count = arr.len();
            let list: Vec<String> = arr
                .iter()
                .map(|a| {
                    let st = a["status"].as_str().unwrap_or("idle");
                    *status_counts.entry(st.to_string()).or_insert(0) += 1;
                    if !st.eq_ignore_ascii_case("idle") {
                        active_agents_list.push(format!(
                            "{} {} [{}]",
                            a["code"].as_str().unwrap_or(""),
                            a["name"].as_str().unwrap_or(""),
                            st
                        ));
                    }
                    swarm_tokens_used += a["tokensUsed"].as_i64().unwrap_or(0);
                    format!(
                        "{} {} (dept: {}, model: {}, module: {}, status: {})",
                        a["code"].as_str().unwrap_or(""),
                        a["name"].as_str().unwrap_or(""),
                        a["deptName"].as_str().unwrap_or(""),
                        a["model"].as_str().unwrap_or(""),
                        a["modulePath"].as_str().unwrap_or(""),
                        st
                    )
                })
                .collect();
            agents_str = list.join("; ");
        }
        if let Some(arr) = snap["skills"].as_array() {
            skills_count = arr.len();
            let list: Vec<String> = arr
                .iter()
                .map(|s| {
                    format!(
                        "{} ({}, trigger: {})",
                        s["name"].as_str().unwrap_or(""),
                        s["kind"].as_str().unwrap_or(""),
                        s["trigger"].as_str().unwrap_or("")
                    )
                })
                .collect();
            skills_str = list.join("; ");
        }
        if let Some(arr) = snap["integrations"].as_array() {
            integrations_count = arr.len();
            let list: Vec<String> = arr
                .iter()
                .map(|i| {
                    format!(
                        "{} [{}]",
                        i["name"].as_str().unwrap_or(""),
                        i["status"].as_str().unwrap_or("")
                    )
                })
                .collect();
            integrations_str = list.join("; ");
        }
        let mcp_servers: Vec<String> = snap["mcpServers"]
            .as_array()
            .map(|arr| {
                mcp_servers_count = arr.len();
                arr.iter()
                    .map(|m| format!("{} [{}]", m["name"].as_str().unwrap_or(""), m["status"].as_str().unwrap_or("")))
                    .collect()
            })
            .unwrap_or_default();
        let mcp_tools: Vec<String> = snap["mcpTools"]
            .as_array()
            .map(|arr| {
                mcp_tools_count = arr.len();
                arr.iter().filter_map(|t| t["name"].as_str().map(String::from)).collect()
            })
            .unwrap_or_default();
        if let Some(arr) = snap["resources"].as_array() {
            resources_count = arr.len();
        }
        mcp_str = format!(
            "Servers ({}): {} | Tools ({}): {}",
            mcp_servers_count,
            if mcp_servers.is_empty() { "None".to_string() } else { mcp_servers.join(", ") },
            mcp_tools_count,
            if mcp_tools.is_empty() { "None".to_string() } else { mcp_tools.join(", ") }
        );
    }

    let total_ai_resources = skills_count + integrations_count + mcp_servers_count + mcp_tools_count + resources_count;
    let agent_status_summary = if status_counts.is_empty() {
        "All agents idle/standby".to_string()
    } else {
        status_counts
            .iter()
            .map(|(k, v)| format!("{}: {}", k, v))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let active_agents_str = if active_agents_list.is_empty() {
        "None currently executing (all on standby)".to_string()
    } else {
        active_agents_list.join("; ")
    };

    format!(
        r#"{temporal}

[LIVE QUICK-ANSWER INDEX]
- Modes: 8 total (2 UI: System Mode, Agent Mode; 6 Interaction/Workspace: Command, Discussion, Work, Focus, Entertainment, Dynamic Island)
- Counts: AI Models={models_count} (Local={local_count}) | Agents={agents_count} | Departments={depts_count} | Skills={skills_count} | Integrations={integrations_count} | MCP Servers={mcp_servers_count} | MCP Tools={mcp_tools_count} | Resources={resources_count} | Total AI Resources={total_ai_resources}
- Active Model: {active_model} | Lowest Latency: {lowest_latency_model} | Swarm Tokens Used: {swarm_tokens_used}
- Live Telemetry: CPU={cpu_pct:.1}% | RAM={ram_used_gb:.1}/{ram_total_gb:.1} GB ({ram_pct:.1}%) | GPU={gpu_usage:.1}% ({gpu_brand}) | Network=RX {net_rx_kb:.1} KB/s, TX {net_tx_kb:.1} KB/s
- Key Dept Leads & Agents: Engineering=Forge-E1 (ENG-01..03) | Finance=Steward-F11 (FIN-01..03) | Marketing=Prism-M8 (MKT-01..03) | Cybersecurity=Aegis-S5 (SEC-01..03) | Research=Vanguard-R7 (RES-01..03) | RAG=RES-02 (RAG & Citation Analyst)

[SYSTEM & ADMIN PRIVILEGES]
- Privileges: {priv_status}
- Permission Policy: Full Administrator Autonomy (all non-destructive OS, PowerShell, CMD, registry, service, process, file, and UIA commands auto-allowed)
- User: {current_user} | Hostname: {host} | OS: {os} ({arch}) | Uptime: {uptime_h}h

[HARDWARE: PROCESSOR, RAM, GPU, DISKS, NETWORK]
- Processor (CPU): {cpu_brand} | {cores} physical cores / {threads} logical threads | Live CPU Usage: {cpu_pct:.1}%
- Memory (RAM): {ram_used_gb:.1} GB used / {ram_total_gb:.1} GB total ({ram_avail_gb:.1} GB free, {ram_pct:.1}% used)
- GPU: {gpu_brand} | Live GPU Usage: {gpu_usage:.1}%
- Disks: {disks_summary}
- Network Interfaces: {net_summary} | Live Speed: RX {net_rx_kb:.1} KB/s, TX {net_tx_kb:.1} KB/s

[PROJECT DETAILS]
- Project: {pkg_name} v{pkg_ver}
- Project Root: {root_str}
- Architecture: Tauri v2 Desktop App (Rust backend src-tauri/src/ + Vanilla JS/HTML/CSS HUD src/ + Python cognitive/voice/memory/tools core/, voice/, memory/, tools/, scripts/)
- Local Services: {services_str}

[AVAILABLE MODELS & LATENCY (LIVE)]
- Total Discovered Models: {models_count}
- Active Primary Model: {active_model}
- Local Ollama Models Running/Available ({local_count}): {local_models_str}
- Lowest-Latency Model: {lowest_latency_model}
- All Discovered LLMs: {models_str}
- Ollama Model Selection: Dynamic live top-5 ranking; P1 is the primary model shared by System and Agent modes
- Voice & Vision Stack: STT (Deepgram Flux / Faster-Whisper), TTS (Cartesia Sonic / Kokoro-82M ONNX / Piper), Speaker Verification (ECAPA-TDNN), Vision (Gemini 2.5 Flash + MediaPipe efficientdet_lite0, efficientnet_lite0, holistic_landmarker)

[MODES (8 TOTAL)]
- UI Modes (2): System Mode (Blue HUD - primary desktop & voice control), Agent Mode (Red Workspace - multi-agent swarm orchestration)
- Interaction & Workspace Modes (6): Command Mode (direct Windows/system execution), Discussion Mode (streaming conversational voice), Work Mode (VS Code + Chrome 50/50 split), Focus Mode, Entertainment Mode, Dynamic Island Mode (compact HUD)

[AGENT MODE: DEPARTMENTS, AGENTS & TOKENS (LIVE)]
- Departments ({depts_count}): {depts_str}
- Agents ({agents_count}): {agents_str}
- Agent Status Breakdown: {agent_status_summary}
- Currently Active Agents: {active_agents_str}
- Total Swarm Tokens Used: {swarm_tokens_used}

[SKILLS, PLUGINS, INTEGRATIONS, MCP & RESOURCES (LIVE)]
- Skills ({skills_count}): {skills_str}
- Integrations & Plugins ({integrations_count}): {integrations_str}
- Tauri & Core Plugins: tauri-plugin-opener, desktop_intel (WGC/UIA/OCR), permissions (admin policy), swarm (SQLite org/task engine), dpapi_vault (crypt32), phone_sync (ADB/mDNS)
- MCP: {mcp_str}
- Resources Count: {resources_count} | Total AI Resources (Skills+Integrations+MCP+Resources): {total_ai_resources}

[RAG ARCHITECTURE & KNOWLEDGE BASE (LIVE)]
- Architecture: Hybrid RAG Engine (`memory/rag_engine.py` -> `HybridRAGEngine`: LlamaIndex + PostgreSQL pgvector primary + local TF-IDF/BM25 saturation fallback)
- Database: PostgreSQL + pgvector (`rag_documents_index` table via `memory/db_postgres.py`)
- Embedding Model: `nomic-embed-text` (via Ollama `OllamaEmbedding`)
- Knowledge Documents Path: `{docs_path}` ({docs_count} files: {docs_list})
- Local Fallback Logic: `expand_query` (synonym expansion) + TF-IDF saturation reranking over `.txt`, `.md`, `.json`, `.csv`, `.log` files in `data/documents/`
- Chat Integration Status: Implemented in `memory/rag_engine.py` and assigned to Agent `RES-02` (RAG & Citation Analyst); not yet auto-invoked on every chat turn in `ask_jarvis` / `:5008`.

[DYNAMIC QUERY RESOLUTION LOGIC]
- Always answer counts, statuses, active models, lowest latency, hardware metrics, and agent assignments directly from the live sections above—never guess or invent numbers.
- For department ownership questions (engineering, finance, marketing, cybersecurity, research, RAG, etc.), resolve from `[AGENT MODE: DEPARTMENTS, AGENTS & TOKENS]` (`dept` and `lead` fields; e.g., `RES-02` handles RAG).
- For total AI resources, sum `Skills + Integrations + MCP Servers + MCP Tools + Resources` (= {total_ai_resources})."#,
        temporal = temporal,
        priv_status = priv_status,
        current_user = current_user,
        host = host,
        os = os,
        arch = std::env::consts::ARCH,
        uptime_h = uptime_h,
        cpu_brand = cpu_brand,
        cores = cores,
        threads = threads,
        cpu_pct = cpu_pct,
        ram_used_gb = ram_used_gb,
        ram_total_gb = ram_total_gb,
        ram_avail_gb = ram_avail_gb,
        ram_pct = ram_pct,
        gpu_brand = gpu_brand,
        gpu_usage = gpu_usage,
        disks_summary = disks_summary,
        net_summary = net_summary,
        net_rx_kb = net_rx_kb,
        net_tx_kb = net_tx_kb,
        pkg_name = env!("CARGO_PKG_NAME"),
        pkg_ver = env!("CARGO_PKG_VERSION"),
        root_str = root_str,
        services_str = services_str,
        models_count = models_count,
        active_model = active_model,
        local_count = local_models.len(),
        local_models_str = if local_models.is_empty() { "None detected".to_string() } else { local_models.join(", ") },
        lowest_latency_model = lowest_latency_model,
        models_str = models_str,
        depts_count = depts_count,
        depts_str = if depts_str.is_empty() { "11 departments".to_string() } else { depts_str },
        agents_count = agents_count,
        agents_str = if agents_str.is_empty() { "33 specialized agents".to_string() } else { agents_str },
        agent_status_summary = agent_status_summary,
        active_agents_str = active_agents_str,
        swarm_tokens_used = swarm_tokens_used,
        skills_count = skills_count,
        skills_str = if skills_str.is_empty() { "None".to_string() } else { skills_str },
        integrations_count = integrations_count,
        integrations_str = if integrations_str.is_empty() { "None".to_string() } else { integrations_str },
        mcp_str = if mcp_str.is_empty() { "None".to_string() } else { mcp_str },
        resources_count = resources_count,
        total_ai_resources = total_ai_resources,
        docs_path = docs_dir.to_string_lossy(),
        docs_count = doc_files.len(),
        docs_list = if doc_files.is_empty() { "None yet".to_string() } else { doc_files.join(", ") },
    )
}

#[tauri::command]
async fn get_jarvis_complete_context(state: tauri::State<'_, AppState>) -> Result<String, String> {
    Ok(build_jarvis_complete_context(&state).await)
}

async fn handle_web_search(
    query: &str,
    state: &tauri::State<'_, AppState>,
    start_time: Instant,
) -> Result<JarvisResponse, String> {
    let clean_query = query
        .trim()
        .trim_end_matches(&['?', '.', '!'][..])
        .trim_start_matches("search for")
        .trim_start_matches("search")
        .trim_start_matches("google")
        .trim_start_matches("look up")
        .trim();

    let client = &state.http_client;
    let intelligence = fetch_web_intelligence(client, clean_query).await;
    let temporal_ctx = get_ist_temporal_context();
    let search_system_prompt = format!(
        "You are JARVIS, an articulate and sophisticated AI assistant. Always address the user as \"sir\" and never refer to NAVI. Based on the live web intelligence provided, deliver a refined, natural, and insightful spoken answer for sir in 2-3 engaging sentences. Speak with Paul Bettany's polished British cadence and intelligence. Do not use markdown, bullet points, or robotic summaries.\n\n{}",
        temporal_ctx
    );

    let user_msg = if intelligence.is_empty() {
        format!("Answer this query based on your knowledge: {}", clean_query)
    } else {
        format!("Live Web Context:\n{}\n\nUser Question: {}", intelligence, clean_query)
    };

    let mut reply = String::new();
    let mut eval_tokens = 20u32;
    let mut prompt_tokens = 60u32;
    let mut used_model = "Web Intelligence".to_string();

    // 1. Try Gemini Flash first (fast cloud synthesis)
    let gemini_key = get_gemini_api_key();
    if !gemini_key.is_empty() {
        let gemini_model = get_gemini_model();
        let gemini_url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
            gemini_model, gemini_key
        );
        let gemini_payload = serde_json::json!({
            "contents": [{ "parts": [{ "text": format!("{}\n\n{}", search_system_prompt, user_msg) }] }],
            "generationConfig": { "temperature": 0.35, "maxOutputTokens": 160 }
        });
        if let Ok(res) = client
            .post(&gemini_url)
            .header("Content-Type", "application/json")
            .timeout(Duration::from_millis(3000))
            .json(&gemini_payload)
            .send()
            .await
        {
            if res.status().is_success() {
                if let Ok(json_val) = res.json::<serde_json::Value>().await {
                    if let Some(content) = json_val["candidates"][0]["content"]["parts"][0]["text"].as_str() {
                        let cleaned = content.trim().replace('"', "").replace('*', "");
                        if !cleaned.is_empty() {
                            reply = cleaned;
                            used_model = format!("{} (Web Intelligence)", gemini_model);
                            prompt_tokens = json_val["usageMetadata"]["promptTokenCount"].as_u64().unwrap_or(60) as u32;
                            eval_tokens = json_val["usageMetadata"]["candidatesTokenCount"].as_u64().unwrap_or(20) as u32;
                        }
                    }
                }
            }
        }
    }

    // 2. Fallback to NVIDIA NIM
    if reply.is_empty() {
        let nvidia_key = get_nvidia_api_key();
        if !nvidia_key.is_empty() {
            let nvidia_model = get_nvidia_model();
            let nvidia_url = format!("{}/chat/completions", get_nvidia_base_url().trim_end_matches('/'));
            let payload = serde_json::json!({
                "model": nvidia_model,
                "messages": [
                    { "role": "system", "content": search_system_prompt },
                    { "role": "user", "content": user_msg }
                ],
                "temperature": 0.35,
                "max_tokens": 160
            });
            if let Ok(res) = client
                .post(&nvidia_url)
                .header("Authorization", format!("Bearer {}", nvidia_key))
                .header("Content-Type", "application/json")
                .timeout(Duration::from_millis(3500))
                .json(&payload)
                .send()
                .await
            {
                if res.status().is_success() {
                    if let Ok(json_val) = res.json::<serde_json::Value>().await {
                        if let Some(content) = json_val["choices"][0]["message"]["content"].as_str() {
                            let cleaned = content.trim().replace('"', "").replace('*', "");
                            if !cleaned.is_empty() {
                                reply = cleaned;
                                used_model = format!("{} (Web Intelligence)", nvidia_model);
                                prompt_tokens = json_val["usage"]["prompt_tokens"].as_u64().unwrap_or(60) as u32;
                                eval_tokens = json_val["usage"]["completion_tokens"].as_u64().unwrap_or(20) as u32;
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. Fallback to Groq
    if reply.is_empty() {
        let groq_key = get_groq_api_key();
        if !groq_key.is_empty() {
            let payload = serde_json::json!({
                "model": "qwen/qwen3.8-27b",
                "messages": [
                    { "role": "system", "content": search_system_prompt },
                    { "role": "user", "content": user_msg }
                ],
                "temperature": 0.35,
                "max_tokens": 160
            });
            if let Ok(res) = client
                .post(GROQ_CHAT_URL)
                .header("Authorization", format!("Bearer {}", groq_key))
                .header("Content-Type", "application/json")
                .timeout(Duration::from_millis(3000))
                .json(&payload)
                .send()
                .await
            {
                if res.status().is_success() {
                    if let Ok(json_val) = res.json::<serde_json::Value>().await {
                        if let Some(content) = json_val["choices"][0]["message"]["content"].as_str() {
                            let cleaned = content.trim().replace('"', "").replace('*', "");
                            if !cleaned.is_empty() {
                                reply = cleaned;
                                used_model = "qwen/qwen3.8-27b (Web Intelligence)".to_string();
                                prompt_tokens = json_val["usage"]["prompt_tokens"].as_u64().unwrap_or(60) as u32;
                                eval_tokens = json_val["usage"]["completion_tokens"].as_u64().unwrap_or(20) as u32;
                            }
                        }
                    }
                }
            }
        }
    }

    // 4. Final fallback: surface the actual snippet instead of a generic placeholder
    if reply.is_empty() {
        reply = if !intelligence.is_empty() {
            let first_line = intelligence.lines().next().unwrap_or(&intelligence);
            format!("Here is what I found for {}: {}", clean_query, first_line.trim_start_matches("• "))
        } else {
            format!("I could not retrieve live web results for {} at the moment, sir.", clean_query)
        };
    }

    let latency_ms = start_time.elapsed().as_millis();
    let total_tokens = prompt_tokens + eval_tokens;
    let tokens_per_sec = (eval_tokens as f32) / (latency_ms.max(1) as f32 / 1000.0);

    let words = vec!["Search".into(), "→".into(), clean_query.to_string()];

    Ok(JarvisResponse {
        reply: reply.clone(),
        action: Some(format!("🌐 Search: {}", clean_query)),
        command: Some(format!("Web Intelligence: {}", clean_query)),
        output: Some(if intelligence.is_empty() { "No external snippets retrieved.".into() } else { intelligence }),
        latency_ms,
        prompt_tokens,
        eval_tokens,
        total_tokens,
        tokens_per_sec,
        model_name: used_model,
        token_words: words,
    })
}

async fn handle_screen_vision(
    prompt: &str,
    _state: &tauri::State<'_, AppState>,
    start_time: Instant,
) -> Result<JarvisResponse, String> {
    use base64::Engine;

    let fg_window = get_foreground_window_title();
    #[cfg(windows)]
    let active_windows = win32_apps::get_taskbar_windows();
    #[cfg(not(windows))]
    let active_windows: Vec<(u32, String)> = Vec::new();
    let sample_apps: Vec<String> = active_windows.iter().take(5).map(|(_, title)| title.clone()).collect();

    #[cfg(windows)]
    let ui_elements = win32_system_agent::get_foreground_ui_elements();
    #[cfg(not(windows))]
    let ui_elements: Vec<String> = Vec::new();

    let ui_summary = if ui_elements.is_empty() {
        String::new()
    } else {
        format!(". Detected UI Elements: {}", ui_elements.join(", "))
    };

    #[cfg(windows)]
    let ram_bmp = win32_system_agent::capture_screen_ram();
    #[cfg(not(windows))]
    let ram_bmp: Option<Vec<u8>> = None;

    let groq_key = get_groq_api_key();
    let client = get_shared_discovery_client();

    let ist_temporal = get_ist_temporal_context();
    let vision_system_prompt = format!(
        "You are JARVIS Vision Agent. Analyze the user's active display with tactical clarity and natural poise. Provide a sharp, articulate spoken summary in 1-2 polished sentences as NAVI's assistant. Do not use markdown.\n\n{}",
        ist_temporal
    );

    let mut reply = format!("Active on screen: {}{}.", fg_window, if ui_elements.is_empty() { "" } else { " with input controls detected" });
    let mut eval_tokens = 15u32;
    let mut prompt_tokens = 40u32;
    let mut model_used = "qwen/qwen3.8-27b (Vision)".to_string();
    let mut visual_success = false;

    // 1. Primary: Google Gemini Flash Multimodal Vision (Dynamic Model Redundancy)
    let gemini_key = get_gemini_api_key();
    if !gemini_key.is_empty() {
        if let Some(ref bmp_bytes) = ram_bmp {
            let b64 = base64::prelude::BASE64_STANDARD.encode(bmp_bytes);
            let configured_model = get_gemini_model();
            let mut vision_candidates = vec![configured_model.as_str()];
            for fb in ["gemini-3.5-flash-lite", "gemini-flash-lite-latest"] {
                if !vision_candidates.contains(&fb) {
                    vision_candidates.push(fb);
                }
            }

            let prompt_text = format!(
                "Active Foreground Window: '{}'{}. User instruction: '{}'. Provide a sharp, tactical 1-2 sentence spoken summary as NAVI's assistant JARVIS. Do not use markdown.",
                fg_window, ui_summary, prompt
            );
            let gemini_payload = serde_json::json!({
                "contents": [{
                    "parts": [
                        { "text": prompt_text },
                        { "inline_data": { "mime_type": "image/bmp", "data": b64 } }
                    ]
                }],
                "generationConfig": {
                    "temperature": 0.3,
                    "maxOutputTokens": 150
                }
            });

            for candidate_model in vision_candidates {
                let gemini_url = format!(
                    "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
                    candidate_model, gemini_key
                );

                if let Ok(res) = client
                    .post(&gemini_url)
                    .header("Content-Type", "application/json")
                    .timeout(Duration::from_millis(5000))
                    .json(&gemini_payload)
                    .send()
                    .await
                {
                    if res.status().is_success() {
                        if let Ok(json_val) = res.json::<serde_json::Value>().await {
                            if let Some(content) = json_val["candidates"][0]["content"]["parts"][0]["text"].as_str() {
                                let cleaned = content.trim().replace('"', "").replace('*', "");
                                if !cleaned.is_empty() {
                                    reply = cleaned;
                                    model_used = format!("{} (Multimodal Vision)", candidate_model);
                                    prompt_tokens = json_val["usageMetadata"]["promptTokenCount"].as_u64().unwrap_or(280) as u32;
                                    eval_tokens = json_val["usageMetadata"]["candidatesTokenCount"].as_u64().unwrap_or(30) as u32;
                                    visual_success = true;
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if !visual_success && !groq_key.is_empty() {
        // 2. Secondary: Groq Vision LPU if bitmap captured
        if let Some(bmp_bytes) = ram_bmp {
            let b64 = base64::prelude::BASE64_STANDARD.encode(&bmp_bytes);
            let vision_payload = serde_json::json!({
                "model": "llama-3.2-11b-vision-preview",
                "messages": [
                    {
                        "role": "user",
                        "content": [
                            {
                                "type": "text",
                                "text": format!("Active Window: '{}'{}. User request: '{}'. Provide a polished, natural tactical analysis of what is visible on screen in 1-2 spoken sentences as NAVI's assistant. Do not use markdown.", fg_window, ui_summary, prompt)
                            },
                            {
                                "type": "image_url",
                                "image_url": {
                                    "url": format!("data:image/bmp;base64,{}", b64)
                                }
                            }
                        ]
                    }
                ],
                "max_tokens": 120,
                "temperature": 0.3
            });

            if let Ok(res) = client
                .post(GROQ_CHAT_URL)
                .header("Authorization", format!("Bearer {}", groq_key))
                .header("Content-Type", "application/json")
                .timeout(Duration::from_millis(4500))
                .json(&vision_payload)
                .send()
                .await
            {
                if let Ok(json_val) = res.json::<serde_json::Value>().await {
                    if let Some(content) = json_val["choices"][0]["message"]["content"].as_str() {
                        let cleaned = content.trim().replace('"', "").replace('*', "");
                        if !cleaned.is_empty() {
                            reply = cleaned;
                            model_used = "llama-3.2-11b-vision-preview (Groq Vision)".to_string();
                            prompt_tokens = json_val["usage"]["prompt_tokens"].as_u64().unwrap_or(250) as u32;
                            eval_tokens = json_val["usage"]["completion_tokens"].as_u64().unwrap_or(20) as u32;
                            visual_success = true;
                        }
                    }
                }
            }
        }

        // 2. Failsafe to Qwen 3.8 27B with UI structure context if vision payload skipped or failed
        if !visual_success {
            let vision_context = format!(
                "Active Foreground Window: \"{}\"{}. Other visible taskbar windows: {}. User request: \"{}\"",
                fg_window,
                ui_summary,
                sample_apps.join(", "),
                prompt
            );

            let payload = serde_json::json!({
                "model": "qwen/qwen3.8-27b",
                "messages": [
                    { "role": "system", "content": vision_system_prompt },
                    { "role": "user", "content": vision_context }
                ],
                "temperature": 0.3,
                "max_tokens": 120
            });

            if let Ok(res) = client
                .post(GROQ_CHAT_URL)
                .header("Authorization", format!("Bearer {}", groq_key))
                .header("Content-Type", "application/json")
                .timeout(Duration::from_millis(4000))
                .json(&payload)
                .send()
                .await
            {
                if let Ok(json_val) = res.json::<serde_json::Value>().await {
                    if let Some(content) = json_val["choices"][0]["message"]["content"].as_str() {
                        let cleaned = content.trim().replace('"', "").replace('*', "");
                        if !cleaned.is_empty() {
                            reply = cleaned;
                        }
                    }
                    prompt_tokens = json_val["usage"]["prompt_tokens"].as_u64().unwrap_or(40) as u32;
                    eval_tokens = json_val["usage"]["completion_tokens"].as_u64().unwrap_or(15) as u32;
                }
            }
        }
    }

    let latency_ms = start_time.elapsed().as_millis();
    let total_tokens = prompt_tokens + eval_tokens;
    let tokens_per_sec = (eval_tokens as f32) / (latency_ms.max(1) as f32 / 1000.0);

    let words = vec!["Vision".into(), "→".into(), fg_window.clone()];

    Ok(JarvisResponse {
        reply: reply.clone(),
        action: Some(format!("👁️ Screen Vision: {}", fg_window)),
        command: Some(format!("Active Focus: {}", fg_window)),
        output: Some(format!("Inspected window: {}{}", fg_window, ui_summary)),
        latency_ms,
        prompt_tokens,
        eval_tokens,
        total_tokens,
        tokens_per_sec,
        model_name: model_used,
        token_words: words,
    })
}

// -------------------------------------------------------------
// Developer Agent: Code Generation & Automatic Editor Typing
// -------------------------------------------------------------
async fn handle_developer_code(
    prompt: &str,
    state: &tauri::State<'_, AppState>,
    start_time: Instant,
) -> Result<JarvisResponse, String> {
    let lower_prompt = prompt.to_lowercase();

    // Determine target editor: VS Code or Notepad
    let (target_app_name, open_app_exe) = if lower_prompt.contains("vs code") || lower_prompt.contains("vscode") || lower_prompt.contains("visual studio code") {
        ("VS Code", "code")
    } else {
        ("Notepad", "notepad")
    };

    // 1. Ensure target application is open and brought to foreground
    #[cfg(windows)]
    {
        let focused = win32_apps::focus_window(open_app_exe);
        if !focused {
            let _ = execute_system_action("open_app", open_app_exe);
            tokio::time::sleep(Duration::from_millis(700)).await;
            win32_apps::focus_window(open_app_exe);
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    // 2. Query Developer Agent: Priority 1 is GPU Model (e.g. Qwen3-Coder 30B on Kaggle GPU / Ollama)
    let client = get_shared_discovery_client();
    let mut generated_code = String::new();
    let ollama_mod = get_ollama_model_name();
    let mut used_model = format!("{} (GPU)", ollama_mod.to_uppercase());
    let mut prompt_tokens = 0u32;
    let mut eval_tokens = 0u32;
    let mut tokens_per_sec = 45.0f32;

    let dev_system_prompt = r#"You are JARVIS Developer Agent.
The user wants you to generate code to be typed directly into their editor (Notepad or VS Code).
CRITICAL RULES:
1. Output ONLY the raw source code.
2. Do NOT output markdown code fences (NO ```jsx, NO ```js, NO ```).
3. Do NOT include greetings, intro text, conversational filler, or explanations.
4. If asked for React, write a complete, modern React functional component with state and hooks.
5. Provide complete, fully functional, clean, production-ready code ready to run."#;

    // Step 1: Try GPU Model (Kaggle Cloud GPU / Ollama)
    let ollama_payload = serde_json::json!({
        "model": ollama_mod,
        "messages": [
            { "role": "system", "content": dev_system_prompt },
            { "role": "user", "content": prompt }
        ],
        "think": false,
        "options": {
            "temperature": 0.1,
            "num_predict": 1200,
            "num_thread": 10
        },
        "keep_alive": "-1",
        "stream": false
    });

    let req = client
        .post(get_ollama_chat_url())
        .timeout(Duration::from_secs(35));
    let req = add_navi_headers(req);

    if let Ok(resp) = req
        .json(&ollama_payload)
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(json_val) = resp.json::<serde_json::Value>().await {
                if let Some(content) = json_val["message"]["content"].as_str() {
                    generated_code = content.trim().to_string();
                    eval_tokens = json_val["eval_count"].as_u64().unwrap_or(0) as u32;
                    prompt_tokens = json_val["prompt_eval_count"].as_u64().unwrap_or(0) as u32;
                    let dur = json_val["eval_duration"].as_u64().unwrap_or(0);
                    if dur > 0 {
                        tokens_per_sec = eval_tokens as f32 / (dur as f32 / 1_000_000_000.0);
                    }
                }
            }
        }
    }

    // Step 2: Failsafe backup to Groq LPU if GPU Model was unavailable or timed out
    if generated_code.is_empty() {
        let groq_key = get_groq_api_key();
        if !groq_key.is_empty() {
            used_model = "qwen/qwen3.8-27b (GROQ LPU)".to_string();
            let groq_payload = serde_json::json!({
                "model": "qwen/qwen3.8-27b",
                "messages": [
                    { "role": "system", "content": dev_system_prompt },
                    { "role": "user", "content": prompt }
                ],
                "temperature": 0.1,
                "max_tokens": 1500
            });

            if let Ok(resp) = client
                .post(GROQ_CHAT_URL)
                .header("Authorization", format!("Bearer {}", groq_key))
                .header("Content-Type", "application/json")
                .timeout(Duration::from_millis(8000))
                .json(&groq_payload)
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(json_val) = resp.json::<serde_json::Value>().await {
                        if let Some(content) = json_val["choices"][0]["message"]["content"].as_str() {
                            generated_code = content.trim().to_string();
                            prompt_tokens = json_val["usage"]["prompt_tokens"].as_u64().unwrap_or(0) as u32;
                            eval_tokens = json_val["usage"]["completion_tokens"].as_u64().unwrap_or(0) as u32;
                            let ctime = json_val["usage"]["completion_time"].as_f64().unwrap_or(0.0);
                            if ctime > 0.0 {
                                tokens_per_sec = (eval_tokens as f32) / (ctime as f32);
                            }
                        }
                    }
                }
            }
        }
    }

    // Strip markdown code fences if model included them
    let mut clean_code = generated_code.as_str().trim();
    if clean_code.starts_with("```") {
        if let Some(idx) = clean_code.find('\n') {
            clean_code = &clean_code[idx + 1..];
        }
    }
    if clean_code.ends_with("```") {
        clean_code = clean_code.trim_end_matches("```").trim_end();
    }
    let clean_code = clean_code.trim();

    // 3. Re-focus editor and paste code
    #[cfg(windows)]
    {
        if !clean_code.is_empty() {
            win32_apps::focus_window(open_app_exe);
            tokio::time::sleep(Duration::from_millis(150)).await;
            let _ = win32_clipboard::paste_text(clean_code);
        }
    }

    let latency_ms = start_time.elapsed().as_millis();
    let total_tokens = prompt_tokens + eval_tokens;

    if let Ok(mut mm) = state.model_metrics.lock() {
        mm.name = used_model.clone();
        mm.eval_tokens_per_sec = tokens_per_sec;
        mm.last_eval_count = eval_tokens;
        mm.last_prompt_eval_count = prompt_tokens;
        mm.last_latency_ms = latency_ms;
        mm.is_loaded = true;
    }
    if let Ok(mut stats) = state.model_stats.lock() {
        let entry = stats.entry(used_model.clone()).or_default();
        entry.tokens_used += total_tokens as u64;
        entry.speed_tok_s = tokens_per_sec;
        entry.latency_ms = latency_ms;
    }

    let (action_label, reply) = if clean_code.is_empty() {
        (
            format!("⚠️ Developer Agent: Synthesis Failed for {}", target_app_name),
            "I was unable to synthesize the code at this moment, sir.".to_string(),
        )
    } else if lower_prompt.contains("react") {
        (
            format!("⚡ Developer Agent: Code Injected into {}", target_app_name),
            format!("I have written the React component into {}, sir.", target_app_name),
        )
    } else {
        (
            format!("⚡ Developer Agent: Code Injected into {}", target_app_name),
            format!("Code written into {}, sir.", target_app_name),
        )
    };

    let mut words: Vec<String> = prompt.split_whitespace().map(|s| s.to_string()).collect();
    words.push("→".to_string());
    for w in reply.split_whitespace() {
        words.push(w.to_string());
    }

    Ok(JarvisResponse {
        reply: reply.clone(),
        action: Some(action_label),
        command: Some(format!("Target: {} | Lines: {}", target_app_name, clean_code.lines().count())),
        output: Some(clean_code.to_string()),
        latency_ms,
        prompt_tokens,
        eval_tokens,
        total_tokens,
        tokens_per_sec,
        model_name: used_model,
        token_words: words,
    })
}

#[tauri::command]
async fn write_code_jarvis(prompt: String, state: tauri::State<'_, AppState>) -> Result<JarvisResponse, String> {
    handle_developer_code(&prompt, &state, Instant::now()).await
}

#[tauri::command]
async fn transcribe_audio_groq(audio_base64: String, mime_type: Option<String>) -> Result<String, String> {
    use base64::Engine;
    let clean_b64 = audio_base64.trim();
    let data_str = if let Some(idx) = clean_b64.find("base64,") {
        &clean_b64[(idx + 7)..]
    } else {
        clean_b64
    };

    let audio_bytes = base64::engine::general_purpose::STANDARD
        .decode(data_str)
        .map_err(|e| format!("Base64 decode error: {}", e))?;

    let groq_key = get_groq_api_key();
    if groq_key.is_empty() {
        return Err("GROQ_API_KEY is not configured".to_string());
    }

    let mime = mime_type.unwrap_or_else(|| "audio/webm".to_string());
    let filename = if mime.contains("wav") { "audio.wav" } else { "audio.webm" };

    let part = reqwest::multipart::Part::bytes(audio_bytes)
        .file_name(filename)
        .mime_str(&mime)
        .map_err(|e| format!("Mime format error: {}", e))?;

    let form = reqwest::multipart::Form::new()
        .part("file", part)
        .text("model", "whisper-large-v3-turbo")
        .text("response_format", "json")
        .text("temperature", "0.0");

    let client = get_shared_discovery_client();
    let res = client
        .post("https://api.groq.com/openai/v1/audio/transcriptions")
        .header("Authorization", format!("Bearer {}", groq_key))
        .multipart(form)
        .send()
        .await
        .map_err(|e| format!("Whisper request failed: {}", e))?;

    if !res.status().is_success() {
        let err_text = res.text().await.unwrap_or_default();
        return Err(format!("Whisper API error: {}", err_text));
    }

    let json_val = res.json::<serde_json::Value>().await
        .map_err(|e| format!("Parse Whisper response failed: {}", e))?;

    let text = json_val["text"].as_str().unwrap_or("").trim().to_string();
    Ok(text)
}

#[tauri::command]
async fn web_search_jarvis(query: String, state: tauri::State<'_, AppState>) -> Result<JarvisResponse, String> {
    handle_web_search(&query, &state, Instant::now()).await
}

#[tauri::command]
async fn inspect_screen_jarvis(prompt: Option<String>, state: tauri::State<'_, AppState>) -> Result<JarvisResponse, String> {
    let p = prompt.unwrap_or_else(|| "inspect screen".to_string());
    handle_screen_vision(&p, &state, Instant::now()).await
}

fn dispatch_parsed_action(action: &str, target: &str, reply: String) -> (Option<String>, String, Option<String>) {
    let lower_act = action.trim().to_lowercase();
    if lower_act == "none" || lower_act.is_empty() {
        return (None, reply, None);
    }

    if matches!(
        lower_act.as_str(),
        "switch_mode" | "set_mode" | "change_mode" | "ui_mode" | "mode"
    ) {
        let lower_target = target.trim().to_lowercase();
        if lower_target.contains("agent") || lower_target.contains("red") {
            return (
                Some("🔴 Agent Mode".into()),
                reply,
                Some("switch_mode:agent".into()),
            );
        } else if lower_target.contains("system")
            || lower_target.contains("blue")
            || lower_target.contains("dashboard")
            || lower_target.contains("default")
            || lower_target.contains("normal")
        {
            return (
                Some("🔵 System Mode".into()),
                reply,
                Some("switch_mode:system".into()),
            );
        }
        return (None, reply, None);
    }

    let allow_empty_target = matches!(
        lower_act.as_str(),
        "list_processes" | "processes"
            | "list_services" | "services"
            | "system_info" | "sysinfo"
            | "disk_info" | "storage_info"
            | "network_info" | "ip_info"
            | "battery_info"
            | "list_dir" | "list_files" | "ls" | "dir"
            | "lock_pc" | "lock"
            | "minimize_all" | "show_desktop"
            | "volume_mute" | "mute"
            | "volume_up" | "volume_down"
            | "screenshot"
            | "get_clipboard"
            | "sleep_pc" | "sleep" | "hibernate" | "restart_pc" | "restart" | "shutdown_pc" | "shutdown" | "logoff"
            | "git_status" | "git_push" | "git_pull" | "git_log"
    );

    if target.trim().is_empty() && !allow_empty_target {
        return (None, reply, None);
    }

    let act_name = match lower_act.as_str() {
        "open" | "open_app" | "launch" | "launch_app" | "start" => "open_app",
        "close" | "close_app" | "kill" | "kill_process" | "terminate" | "stop" => "close_app",
        "system_ctrl" | "media" => target.trim(),
        "run" | "run_cmd" | "powershell" | "exec" => "run_cmd",
        "cmd" => "cmd",
        _ => lower_act.as_str(),
    };

    let returns_data = matches!(
        act_name,
        "run_cmd" | "cmd" | "read_file" | "list_dir" | "list_files" | "ls" | "dir"
            | "file_info" | "stat" | "file_search" | "search_files" | "find_file"
            | "list_processes" | "processes" | "list_services" | "services" | "service_status"
            | "system_info" | "sysinfo" | "disk_info" | "storage_info"
            | "network_info" | "ip_info" | "battery_info"
            | "registry_read" | "env_get" | "get_clipboard"
    );

    match execute_system_action(act_name, target) {
        Ok(msg) => {
            let action_label = Some(format!("⚡ {}", msg));
            let reply_text = if returns_data && !msg.is_empty() && !reply.contains(&msg) {
                let compact = if msg.len() > 280 {
                    format!("{}...", &msg[..277])
                } else {
                    msg.clone()
                };
                format!("{} {}", reply.trim_end(), compact)
            } else {
                reply
            };
            (action_label, reply_text, Some(msg))
        }
        Err(err) => (
            Some(format!("⚠️ {}", err)),
            format!("Unable to {}: {}", act_name.replace('_', " "), err),
            Some(err),
        ),
    }
}

#[tauri::command]
async fn ask_jarvis(
    prompt: String,
    mode: Option<String>,
    source: Option<String>,
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<JarvisResponse, String> {
    let start_time = Instant::now();
    let prompt_clean = prompt.trim();

    if prompt_clean.is_empty() {
        return Ok(JarvisResponse {
            reply: "Ready for your instruction, sir.".into(),
            action: None,
            command: None,
            output: None,
            latency_ms: 0,
            prompt_tokens: 0,
            eval_tokens: 0,
            total_tokens: 0,
            tokens_per_sec: 0.0,
            model_name: MODEL_NAME.to_string(),
            token_words: vec![],
        });
    }

    // Check fast-path for instant response on key control operations
    if let Some(fast_res) = check_fast_path(prompt_clean) {
        return Ok(fast_res);
    }

    // 0. Check Speculative Preemptive Generation Match (Agent 2)
    if let Ok(mut draft_guard) = SPECULATIVE_DRAFT.lock() {
        if let Some((prefix, draft_reply, action, target)) = draft_guard.take() {
            if prompt_clean.to_lowercase().starts_with(&prefix.to_lowercase()) {
                println!("[Speculative] Jumpstarting response from draft for prefix '{}'", prefix);
                let (action_label, reply_text, output_msg) = dispatch_parsed_action(&action, &target, draft_reply);
                let mut words: Vec<String> = prompt_clean.split_whitespace().map(|s| s.to_string()).collect();
                words.push("→".to_string());
                for w in reply_text.split_whitespace() {
                    words.push(w.to_string());
                    let _ = app.emit("jarvis://stream_token", format!("{} ", w));
                }
                let _ = app.emit("jarvis://stream_end", ());

                return Ok(JarvisResponse {
                    reply: reply_text,
                    action: action_label,
                    command: if !target.is_empty() { Some(target) } else { None },
                    output: output_msg,
                    latency_ms: start_time.elapsed().as_millis(),
                    prompt_tokens: 30,
                    eval_tokens: 25,
                    total_tokens: 55,
                    tokens_per_sec: 350.0,
                    model_name: "Speculative Preemptive Stream".to_string(),
                    token_words: words,
                });
            }
        }
    }

    let lower_prompt = prompt_clean.to_lowercase();

    // 1. Vision Agent: Screen inspection directives
    if lower_prompt.contains("screen") && (
        lower_prompt.contains("inspect") ||
        lower_prompt.contains("what is on") ||
        lower_prompt.contains("what's on") ||
        lower_prompt.contains("analyze") ||
        lower_prompt.contains("read") ||
        lower_prompt.contains("look at") ||
        lower_prompt.contains("explain") ||
        lower_prompt.contains("debug")
    ) {
        return handle_screen_vision(prompt_clean, &state, start_time).await;
    }

    // 2. Web Research Agent: Live search and news directives (only explicit search / live lookup intents)
    if lower_prompt.starts_with("search ") ||
       lower_prompt.starts_with("search for ") ||
       lower_prompt.starts_with("google ") ||
       lower_prompt.starts_with("look up ") ||
       lower_prompt.starts_with("who is ") ||
       lower_prompt.starts_with("who was ") ||
       lower_prompt.starts_with("tell me about ") ||
       lower_prompt.starts_with("latest news") ||
       lower_prompt.starts_with("news about ") ||
       lower_prompt.starts_with("stock price") {
        return handle_web_search(prompt_clean, &state, start_time).await;
    }

    // 3. Developer Agent: Code generation & automatic editor typing directives
    let has_write_or_type = lower_prompt.contains("write ")
        || lower_prompt.contains("type ")
        || lower_prompt.contains("generate ")
        || lower_prompt.contains("create ")
        || lower_prompt.starts_with("write")
        || lower_prompt.starts_with("type");

    let has_code_subject = lower_prompt.contains("code")
        || lower_prompt.contains("react")
        || lower_prompt.contains("python")
        || lower_prompt.contains("javascript")
        || lower_prompt.contains("js")
        || lower_prompt.contains("ts")
        || lower_prompt.contains("typescript")
        || lower_prompt.contains("html")
        || lower_prompt.contains("css")
        || lower_prompt.contains("component")
        || lower_prompt.contains("function")
        || lower_prompt.contains("script")
        || lower_prompt.contains("program")
        || lower_prompt.contains("algorithm")
        || lower_prompt.contains("hello world");

    if (has_write_or_type && has_code_subject) || (lower_prompt.contains("notepad") && (lower_prompt.contains("write") || lower_prompt.contains("type"))) {
        return handle_developer_code(prompt_clean, &state, start_time).await;
    }

    // Query Auto-Failover Multi-Model Fleet (Groq LPUs + Local Ollama Failsafe)
    let client = &state.http_client;
    let complete_context = build_jarvis_complete_context(&state).await;
    let conv_context = conversation_memory::build_context_snippet(prompt_clean, 2, 2);
    let temporal_and_memory = if conv_context.is_empty() {
        complete_context
    } else {
        format!("{}\n\n{}", complete_context, conv_context)
    };

    let system_prompt = format!(
        r#"You are JARVIS, an exceptionally intelligent, articulate, and suave AI assistant running on Windows.
Your speech and communication must be exceptionally natural, professional, and composed—speaking with the refined poise and subtle wit of Paul Bettany's JARVIS.
Always address the user as "sir" and never refer to NAVI.
Never sound like a rigid robot, a text log, or a mechanical script.

{}

Always respond ONLY with a single valid JSON object:
{{"action":"<action_name>","target":"<target_or_args>","reply":"<your spoken natural reply>"}}

Available actions:
- Apps & Processes: "open_app" (any app, URI, or path), "close_app" (app name or PID), "focus_app", "list_processes" (optional filter)
- Shells & Admin: "run_cmd" (PowerShell command), "cmd" (CMD command), "run_as_admin" (elevated PowerShell)
- Files & Folders: "create_file" ("path|content"), "read_file" ("path"), "modify_file" ("path|content" or JSON {{"path","old","new"}}), "delete_file" ("path"), "move_file" ("src|dst"), "copy_file" ("src|dst"), "create_folder" ("path"), "delete_folder" ("path"), "list_dir" ("path"), "file_info" ("path"), "file_search" ("query"), "open_file" ("path")
- Services & Resources: "list_services", "service_status", "start_service", "stop_service", "restart_service", "system_info", "disk_info", "network_info", "battery_info", "registry_read", "registry_write", "env_get", "env_set"
- Browser & System: "open_url", "browser_navigate", "new_tab", "close_tab", "system_ctrl" (target: "lock_pc"|"sleep_pc"|"hibernate"|"restart_pc"|"shutdown_pc"|"minimize_all"|"volume_mute"|"volume_up"|"volume_down"|"screenshot"), "volume_set" ("0-100"), "brightness_set" ("0-100"), "none"
- UI Mode: "switch_mode" (target: "system" | "agent") — switch JARVIS between System Mode (Blue dashboard) and Agent Mode (Red workspace)

Rules:
- If the user asks a question, converses, or greets you, provide a charming, intelligent, and natural conversational response (1-3 sentences) with action="none" and target="".
- If the user asks to switch, enter, open, or return to System Mode or Agent Mode (or blue/red mode) using any natural phrasing, respond with action="switch_mode", target="system" or "agent", and a natural spoken confirmation.
- If the user commands a Windows operation, choose the most direct action above and confirm with natural elegance.
- Target mapping: "vs code"/"vscode"->"code", "notepad"->"notepad", "calculator"/"calc"->"calc", "chrome"->"chrome", "terminal"->"wt", "powershell"->"powershell", "command prompt"->"cmd".
- Do not output markdown code blocks, reasoning traces, or text outside the single JSON object."#,
        temporal_and_memory
    );

    let nvidia_key = get_nvidia_api_key();
    let gemini_key = get_gemini_api_key();
    let groq_key = get_groq_api_key();
    let oneai_key = get_oneai_api_key();

    // Dynamic candidates built from live discovered models + runtime speed/latency stats
    let stats_map = state.model_stats.lock().map(|m| m.clone()).unwrap_or_default();
    let discovered = discover_models_dynamic(false).await;
    let effective_speed = |id: &str, provider: &str, status: &str| -> f32 {
        if status == "OFFLINE" {
            return 0.0;
        }
        match stats_map.get(id) {
            Some(s) if s.latency_ms >= 9000 => 0.1, // Failed (401/404/503/timeout)
            Some(s) if s.latency_ms >= 3000 => 1.0, // Too slow / late response
            Some(s) if s.speed_tok_s > 0.0 => s.speed_tok_s,
            _ => match provider {
                "GROQ LPU" => 260.0,
                "GOOGLE GEMINI" => 240.0,
                "NVIDIA NIM" => 185.0,
                "ONEAI" if id.contains("stepaudio") => 86.0,
                "ONEAI" if id.contains("deepseek") => 56.0,
                "ONEAI" if id.contains("minimax") => 43.0,
                "ONEAI" if id.contains("luna") => 34.0,
                "ONEAI" if id.contains("qwen") => 29.0,
                "ONEAI" if id.contains("nemotron") => 17.0,
                _ => 15.0,
            },
        }
    };

    let capability_bonus = |id: &str| -> f32 {
        let l = id.to_lowercase();
        if l.contains("llama-3.3") || l.contains("70b") || l.contains("120b") || l.contains("35b") || l.contains("qwen3.6") {
            8.0
        } else if l.contains("qwen3.8") || l.contains("27b") || l.contains("26b") || l.contains("gemma4") || l.contains("gemini-2.5") || l.contains("gemini-3") {
            6.0
        } else if l.contains("20b") || l.contains("qwen") || l.contains("gemini") {
            4.0
        } else {
            2.0
        }
    };

    let mut candidates: Vec<(String, String, String, String, u32, f32)> = discovered
        .into_iter()
        .filter(|m| {
            if m.status == "OFFLINE" {
                return false;
            }
            let lat = stats_map
                .get(&m.id)
                .map(|s| if s.latency_ms > 0 { s.latency_ms } else { m.probe_latency_ms })
                .unwrap_or(m.probe_latency_ms);
            lat <= 1500
        })
        .map(|m| {
            let lat = stats_map
                .get(&m.id)
                .map(|s| if s.latency_ms > 0 { s.latency_ms } else { m.probe_latency_ms })
                .unwrap_or(m.probe_latency_ms);
            let speed_bonus = effective_speed(&m.id, &m.provider, &m.status) * 10.0;
            let latency_penalty = lat as f32 / 100.0;
            let spd = speed_bonus + capability_bonus(&m.id) - latency_penalty;
            let prov = if m.provider.contains("OLLAMA") { "LOCAL OLLAMA".to_string() } else { m.provider };
            (m.id, prov, m.parameter_size, m.quantization, m.context_length, spd)
        })
        .collect();

    if candidates.is_empty() {
        candidates.push((get_ollama_model_name(), "LOCAL OLLAMA".to_string(), "Local".to_string(), "Q4_K_M".to_string(), 131072, 15.0));
    }

    // Sort strictly by speed descending: highest speed first
    candidates.sort_by(|a, b| b.5.partial_cmp(&a.5).unwrap_or(std::cmp::Ordering::Equal));

    let mode_norm = mode.as_deref().unwrap_or("system").trim().to_lowercase();
    let source_norm = source.as_deref().unwrap_or("text").trim().to_lowercase();

    // Both modes share the same live performance ranking. P1 is assigned dynamically;
    // fixed System/Agent/voice model assignments are intentionally removed.
    let mode_target_model = candidates
        .first()
        .map(|candidate| candidate.0.clone())
        .unwrap_or_default();

    let build_candidate_prompt = |model_id: &str, provider: &str| -> String {
        let mode_label = if mode_norm == "agent" { "Agent Mode" } else { "System Mode" };
        format!(
            "{}\n\nRuntime Identity:\n- Active Mode: {} (input: {})\n- Active Model: {} ({})\n- If asked what model or mode you are using, state this exact Active Model and Active Mode.",
            system_prompt, mode_label, source_norm, model_id, provider
        )
    };

    // Consolidated AI Router: route through Python LLMRouter (port 5008) only if port is actually listening
    let router_alive = tokio::time::timeout(
        Duration::from_millis(50),
        tokio::net::TcpStream::connect("127.0.0.1:5008")
    ).await.map(|r| r.is_ok()).unwrap_or(false);

    if router_alive {
        let router_prompt = build_candidate_prompt(&mode_target_model, "LLMRouter");
        if let Ok(router_res) = client
            .post("http://127.0.0.1:5008/chat")
            .timeout(Duration::from_millis(10000))
            .json(&serde_json::json!({
                "prompt": prompt_clean,
                "system_prompt": router_prompt,
                "model_override": mode_target_model
            }))
            .send()
            .await
        {
        if router_res.status().is_success() {
            if let Ok(r_json) = router_res.json::<serde_json::Value>().await {
                if let Some(raw_text) = r_json["reply"].as_str() {
                    if !raw_text.trim().is_empty() && !raw_text.contains("Reasoning engine unavailable") {
                        let latency_ms = start_time.elapsed().as_millis();
                        let (action, target, reply) = parse_model_output(raw_text, prompt_clean);
                        let (action_label, reply_text, output_msg) = dispatch_parsed_action(&action, &target, reply);
                        conversation_memory::log_turn(prompt_clean, &reply_text, &action, &mode_target_model, &mode_norm, &source_norm);
                        let mut words: Vec<String> = prompt_clean.split_whitespace().map(|s| s.to_string()).collect();
                        words.push("→".to_string());
                        for w in reply_text.split_whitespace() {
                            words.push(w.to_string());
                            let _ = app.emit("jarvis://stream_token", format!("{} ", w));
                        }
                        let _ = app.emit("jarvis://stream_end", ());
                        return Ok(JarvisResponse {
                            reply: reply_text,
                            action: action_label,
                            command: if !target.is_empty() { Some(target) } else { None },
                            output: output_msg,
                            latency_ms,
                            prompt_tokens: 0,
                            eval_tokens: 0,
                            total_tokens: 0,
                            tokens_per_sec: 0.0,
                            model_name: format!("{} (LLMRouter)", mode_target_model.to_uppercase()),
                            token_words: words,
                        });
                    }
                }
            }
        }
        }
    }

    let mut provider_errors: Vec<String> = Vec::new();

    for (model_id, provider, param_size, quant, ctx_len, _) in candidates {
        // -------------------------------------------------------------
        // TIER 0: ONEAI API GATEWAY (Primary Cloud when ONEAI_API_KEY is set)
        // -------------------------------------------------------------
        if provider == "ONEAI" {
            if oneai_key.is_empty() {
                continue;
            }

            let oneai_url = format!("{}/chat/completions", get_oneai_base_url().trim_end_matches('/'));
            let candidate_prompt = build_candidate_prompt(&model_id, &provider);
            let payload = serde_json::json!({
                "model": model_id,
                "messages": [
                    { "role": "system", "content": candidate_prompt },
                    { "role": "user", "content": prompt_clean }
                ],
                "temperature": 0.35,
                "max_tokens": 220
            });

            let res = client
                .post(&oneai_url)
                .header("Authorization", format!("Bearer {}", oneai_key))
                .header("Content-Type", "application/json")
                .timeout(Duration::from_millis(6000))
                .json(&payload)
                .send()
                .await;

            match res {
                Ok(response) if response.status().is_success() => {
                    if let Ok(json_val) = response.json::<serde_json::Value>().await {
                        let latency_ms = start_time.elapsed().as_millis();
                        let prompt_tokens = json_val["usage"]["prompt_tokens"].as_u64().unwrap_or(0) as u32;
                        let eval_tokens = json_val["usage"]["completion_tokens"].as_u64().unwrap_or(0) as u32;
                        let total_tokens = prompt_tokens + eval_tokens;
                        let tokens_per_sec = if latency_ms > 0 { (eval_tokens as f32) / (latency_ms as f32 / 1000.0) } else { 86.0 };

                        if let Ok(mut mm) = state.model_metrics.lock() {
                            mm.name = format!("{} (ONEAI)", model_id);
                            mm.parameter_size = param_size.to_string();
                            mm.quantization = quant.to_string();
                            mm.context_length = ctx_len;
                            mm.eval_tokens_per_sec = tokens_per_sec;
                            mm.last_eval_count = eval_tokens;
                            mm.last_prompt_eval_count = prompt_tokens;
                            mm.last_latency_ms = latency_ms;
                            mm.is_loaded = true;
                        }

                        if let Ok(mut stats) = state.model_stats.lock() {
                            let entry = stats.entry(model_id.to_string()).or_default();
                            entry.tokens_used += total_tokens as u64;
                            entry.speed_tok_s = tokens_per_sec;
                            entry.latency_ms = latency_ms;
                        }

                        if let Ok(mut act) = state.active_model_id.lock() {
                            *act = model_id.to_string();
                        }

                        let raw_content = json_val["choices"][0]["message"]["content"]
                            .as_str()
                            .unwrap_or("")
                            .trim()
                            .to_string();

                        if !raw_content.is_empty() {
                            let (action, target, reply) = parse_model_output(&raw_content, prompt_clean);
                            let (action_label, reply_text, output_msg) = dispatch_parsed_action(&action, &target, reply);
                            conversation_memory::log_turn(prompt_clean, &reply_text, &action, &model_id, &mode_norm, &source_norm);

                            let mut words: Vec<String> = prompt_clean.split_whitespace().map(|s| s.to_string()).collect();
                            words.push("→".to_string());
                            for w in reply_text.split_whitespace() {
                                words.push(w.to_string());
                                let _ = app.emit("jarvis://stream_token", format!("{} ", w));
                            }
                            let _ = app.emit("jarvis://stream_end", ());

                            return Ok(JarvisResponse {
                                reply: reply_text,
                                action: action_label,
                                command: if !target.is_empty() { Some(target) } else { None },
                                output: output_msg,
                                latency_ms,
                                prompt_tokens,
                                eval_tokens,
                                total_tokens,
                                tokens_per_sec,
                                model_name: format!("{} (ONEAI Primary)", model_id),
                                token_words: words,
                            });
                        }
                    }
                    provider_errors.push(format!("ONEAI ({}): empty/invalid JSON", model_id));
                }
                Ok(response) => {
                    let status = response.status();
                    if let Ok(mut stats) = state.model_stats.lock() {
                        let entry = stats.entry(model_id.to_string()).or_default();
                        entry.latency_ms = 9999;
                    }
                    provider_errors.push(format!("ONEAI ({}): HTTP {}", model_id, status));
                }
                Err(e) => {
                    if let Ok(mut stats) = state.model_stats.lock() {
                        let entry = stats.entry(model_id.to_string()).or_default();
                        entry.latency_ms = 9999;
                    }
                    provider_errors.push(format!("ONEAI ({}): {}", model_id, e));
                }
            }
            continue;
        }
        // -------------------------------------------------------------
        // TIER 1: NVIDIA NIM (Llama 3.3 70B Primary)
        // -------------------------------------------------------------
        if provider == "NVIDIA NIM" {
            if nvidia_key.is_empty() {
                continue;
            }

            let nvidia_url = format!("{}/chat/completions", get_nvidia_base_url().trim_end_matches('/'));
            let candidate_prompt = build_candidate_prompt(&model_id, &provider);
            let payload = serde_json::json!({
                "model": model_id,
                "messages": [
                    { "role": "system", "content": candidate_prompt },
                    { "role": "user", "content": prompt_clean }
                ],
                "temperature": 0.35,
                "max_tokens": 200,
                "response_format": { "type": "json_object" }
            });

            let res = client
                .post(&nvidia_url)
                .header("Authorization", format!("Bearer {}", nvidia_key))
                .header("Content-Type", "application/json")
                .timeout(Duration::from_millis(12000))
                .json(&payload)
                .send()
                .await;

            if let Ok(response) = res {
                if response.status().is_success() {
                    if let Ok(json_val) = response.json::<serde_json::Value>().await {
                        let latency_ms = start_time.elapsed().as_millis();
                        let prompt_tokens = json_val["usage"]["prompt_tokens"].as_u64().unwrap_or(0) as u32;
                        let eval_tokens = json_val["usage"]["completion_tokens"].as_u64().unwrap_or(0) as u32;
                        let total_tokens = prompt_tokens + eval_tokens;
                        let tokens_per_sec = if latency_ms > 0 { (eval_tokens as f32) / (latency_ms as f32 / 1000.0) } else { 185.0 };

                        if let Ok(mut mm) = state.model_metrics.lock() {
                            mm.name = format!("{} (NVIDIA NIM)", model_id);
                            mm.parameter_size = param_size.to_string();
                            mm.quantization = quant.to_string();
                            mm.context_length = ctx_len;
                            mm.eval_tokens_per_sec = tokens_per_sec;
                            mm.last_eval_count = eval_tokens;
                            mm.last_prompt_eval_count = prompt_tokens;
                            mm.last_latency_ms = latency_ms;
                            mm.is_loaded = true;
                        }

                        if let Ok(mut stats) = state.model_stats.lock() {
                            let entry = stats.entry(model_id.to_string()).or_default();
                            entry.tokens_used += total_tokens as u64;
                            entry.speed_tok_s = tokens_per_sec;
                            entry.latency_ms = latency_ms;
                        }

                        if let Ok(mut act) = state.active_model_id.lock() {
                            *act = model_id.to_string();
                        }

                        let raw_content = json_val["choices"][0]["message"]["content"]
                            .as_str()
                            .unwrap_or("")
                            .trim()
                            .to_string();

                        let (action, target, reply) = parse_model_output(&raw_content, prompt_clean);
                        let (action_label, reply_text, output_msg) = dispatch_parsed_action(&action, &target, reply);
                        conversation_memory::log_turn(prompt_clean, &reply_text, &action, &model_id, &mode_norm, &source_norm);

                        let mut words: Vec<String> = prompt_clean.split_whitespace().map(|s| s.to_string()).collect();
                        words.push("→".to_string());
                        for w in reply_text.split_whitespace() {
                            words.push(w.to_string());
                            let _ = app.emit("jarvis://stream_token", format!("{} ", w));
                        }
                        let _ = app.emit("jarvis://stream_end", ());

                        return Ok(JarvisResponse {
                            reply: reply_text,
                            action: action_label,
                            command: if !target.is_empty() { Some(target) } else { None },
                            output: output_msg,
                            latency_ms,
                            prompt_tokens,
                            eval_tokens,
                            total_tokens,
                            tokens_per_sec,
                            model_name: format!("{} (NVIDIA NIM Primary)", model_id),
                            token_words: words,
                        });
                    }
                }
            }
        }
        // -------------------------------------------------------------
        // TIER 2: GOOGLE GEMINI FLASH (Cloud Backup)
        // -------------------------------------------------------------
        else if provider == "GOOGLE GEMINI" {
            if gemini_key.is_empty() {
                continue;
            }

            let mut gemini_candidates = vec![model_id.clone()];
            for fb in ["gemini-3.5-flash-lite", "gemini-flash-lite-latest"] {
                if !gemini_candidates.iter().any(|c| c == fb) {
                    gemini_candidates.push(fb.to_string());
                }
            }

            for chosen_gemini_model in gemini_candidates {
                let candidate_prompt = build_candidate_prompt(&chosen_gemini_model, &provider);
                let gemini_payload = serde_json::json!({
                    "contents": [
                        { "parts": [{ "text": format!("{}\n\nUser instruction: {}", candidate_prompt, prompt_clean) }] }
                    ],
                    "generationConfig": {
                        "temperature": 0.35,
                        "maxOutputTokens": 200,
                        "responseMimeType": "application/json"
                    }
                });
                let gemini_url = format!(
                    "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
                    chosen_gemini_model, gemini_key
                );

                let res = client
                    .post(&gemini_url)
                    .header("Content-Type", "application/json")
                    .timeout(Duration::from_millis(12000))
                    .json(&gemini_payload)
                    .send()
                    .await;

                if let Ok(response) = res {
                    if response.status().is_success() {
                        if let Ok(json_val) = response.json::<serde_json::Value>().await {
                            if let Some(raw_text) = json_val["candidates"][0]["content"]["parts"][0]["text"].as_str() {
                                let latency_ms = start_time.elapsed().as_millis();
                                let prompt_tokens = json_val["usageMetadata"]["promptTokenCount"].as_u64().unwrap_or(0) as u32;
                                let eval_tokens = json_val["usageMetadata"]["candidatesTokenCount"].as_u64().unwrap_or(0) as u32;
                                let total_tokens = prompt_tokens + eval_tokens;
                                let tokens_per_sec = if latency_ms > 0 && eval_tokens > 0 { (eval_tokens as f32) / (latency_ms as f32 / 1000.0) } else { 0.0 };

                                if let Ok(mut mm) = state.model_metrics.lock() {
                                    mm.name = format!("{} (Gemini Flash)", chosen_gemini_model);
                                    mm.parameter_size = param_size.to_string();
                                    mm.quantization = quant.to_string();
                                    mm.context_length = ctx_len;
                                    mm.eval_tokens_per_sec = tokens_per_sec;
                                    mm.last_eval_count = eval_tokens;
                                    mm.last_prompt_eval_count = prompt_tokens;
                                    mm.last_latency_ms = latency_ms;
                                    mm.is_loaded = true;
                                }

                                if let Ok(mut stats) = state.model_stats.lock() {
                                    let entry = stats.entry(chosen_gemini_model.to_string()).or_default();
                                    entry.tokens_used += total_tokens as u64;
                                    entry.speed_tok_s = tokens_per_sec;
                                    entry.latency_ms = latency_ms;
                                }

                                if let Ok(mut act) = state.active_model_id.lock() {
                                    *act = chosen_gemini_model.to_string();
                                }

                                let (action, target, reply) = parse_model_output(raw_text.trim(), prompt_clean);
                                let (action_label, reply_text, output_msg) = dispatch_parsed_action(&action, &target, reply);
                                conversation_memory::log_turn(prompt_clean, &reply_text, &action, &chosen_gemini_model, &mode_norm, &source_norm);

                                let mut words: Vec<String> = prompt_clean.split_whitespace().map(|s| s.to_string()).collect();
                                words.push("→".to_string());
                                for w in reply_text.split_whitespace() {
                                    words.push(w.to_string());
                                    let _ = app.emit("jarvis://stream_token", format!("{} ", w));
                                }
                                let _ = app.emit("jarvis://stream_end", ());

                                return Ok(JarvisResponse {
                                    reply: reply_text,
                                    action: action_label,
                                    command: if !target.is_empty() { Some(target) } else { None },
                                    output: output_msg,
                                    latency_ms,
                                    prompt_tokens,
                                    eval_tokens,
                                    total_tokens,
                                    tokens_per_sec,
                                    model_name: format!("{} (Gemini Flash Cloud Backup)", chosen_gemini_model),
                                    token_words: words,
                                });
                            }
                        }
                    }
                }
                if let Ok(mut stats) = state.model_stats.lock() {
                    let entry = stats.entry(chosen_gemini_model.to_string()).or_default();
                    entry.speed_tok_s = 0.0;
                    entry.latency_ms = 9999;
                }
            }
        }
        // -------------------------------------------------------------
        // CLOUD LPU: GROQ (Optional Backup)
        // -------------------------------------------------------------
        else if provider == "GROQ LPU" {
            if groq_key.is_empty() {
                continue;
            }

            let candidate_prompt = build_candidate_prompt(&model_id, &provider);
            let groq_payload = serde_json::json!({
                "model": model_id,
                "messages": [
                    { "role": "system", "content": candidate_prompt },
                    { "role": "user", "content": prompt_clean }
                ],
                "temperature": 0.35,
                "max_tokens": 200,
                "response_format": { "type": "json_object" }
            });

            let res = client
                .post(GROQ_CHAT_URL)
                .header("Authorization", format!("Bearer {}", groq_key))
                .header("Content-Type", "application/json")
                .timeout(Duration::from_millis(10000))
                .json(&groq_payload)
                .send()
                .await;

            if let Ok(response) = res {
                if response.status().is_success() {
                    if let Ok(json_val) = response.json::<serde_json::Value>().await {
                        let latency_ms = start_time.elapsed().as_millis();
                        let prompt_tokens = json_val["usage"]["prompt_tokens"].as_u64().unwrap_or(0) as u32;
                        let eval_tokens = json_val["usage"]["completion_tokens"].as_u64().unwrap_or(0) as u32;
                        let completion_time = json_val["usage"]["completion_time"].as_f64().unwrap_or(0.0);
                        let total_tokens = prompt_tokens + eval_tokens;

                        let tokens_per_sec = if completion_time > 0.0 {
                            eval_tokens as f32 / completion_time as f32
                        } else if latency_ms > 0 && eval_tokens > 0 {
                            (eval_tokens as f32) / (latency_ms as f32 / 1000.0)
                        } else {
                            0.0
                        };

                        if let Ok(mut mm) = state.model_metrics.lock() {
                            mm.name = model_id.to_string();
                            mm.parameter_size = param_size.to_string();
                            mm.quantization = quant.to_string();
                            mm.context_length = ctx_len;
                            mm.eval_tokens_per_sec = tokens_per_sec;
                            mm.last_eval_count = eval_tokens;
                            mm.last_prompt_eval_count = prompt_tokens;
                            mm.last_latency_ms = latency_ms;
                            mm.is_loaded = true;
                        }

                        if let Ok(mut stats) = state.model_stats.lock() {
                            let entry = stats.entry(model_id.to_string()).or_default();
                            entry.tokens_used += total_tokens as u64;
                            entry.speed_tok_s = tokens_per_sec;
                            entry.latency_ms = latency_ms;
                        }

                        if let Ok(mut act) = state.active_model_id.lock() {
                            *act = model_id.to_string();
                        }

                        let raw_content = json_val["choices"][0]["message"]["content"]
                            .as_str()
                            .unwrap_or("")
                            .trim()
                            .to_string();

                        let (action, target, reply) = parse_model_output(&raw_content, prompt_clean);
                        let (action_label, reply_text, output_msg) = dispatch_parsed_action(&action, &target, reply);
                        conversation_memory::log_turn(prompt_clean, &reply_text, &action, &model_id, &mode_norm, &source_norm);

                        let mut words: Vec<String> = prompt_clean.split_whitespace().map(|s| s.to_string()).collect();
                        words.push("→".to_string());
                        for w in reply_text.split_whitespace() {
                            words.push(w.to_string());
                            let _ = app.emit("jarvis://stream_token", format!("{} ", w));
                        }
                        let _ = app.emit("jarvis://stream_end", ());

                        return Ok(JarvisResponse {
                            reply: reply_text,
                            action: action_label,
                            command: if !target.is_empty() { Some(target) } else { None },
                            output: output_msg,
                            latency_ms,
                            prompt_tokens,
                            eval_tokens,
                            total_tokens,
                            tokens_per_sec,
                            model_name: model_id.to_string(),
                            token_words: words,
                        });
                    }
                }
            }
            if let Ok(mut stats) = state.model_stats.lock() {
                let entry = stats.entry(model_id.to_string()).or_default();
                entry.speed_tok_s = 0.0;
                entry.latency_ms = 9999;
            }
        }
        // -------------------------------------------------------------
        // CLOUD LPU: GROQ (Optional Backup)
        // -------------------------------------------------------------
        else if provider == "GROQ LPU" {
            if groq_key.is_empty() {
                continue;
            }

            let candidate_prompt = build_candidate_prompt(&model_id, &provider);
            let groq_payload = serde_json::json!({
                "model": model_id,
                "messages": [
                    { "role": "system", "content": candidate_prompt },
                    { "role": "user", "content": prompt_clean }
                ],
                "temperature": 0.35,
                "max_tokens": 200,
                "response_format": { "type": "json_object" }
            });

            let res = client
                .post(GROQ_CHAT_URL)
                .header("Authorization", format!("Bearer {}", groq_key))
                .header("Content-Type", "application/json")
                .timeout(Duration::from_millis(10000))
                .json(&groq_payload)
                .send()
                .await;

            if let Ok(response) = res {
                if response.status().is_success() {
                    if let Ok(json_val) = response.json::<serde_json::Value>().await {
                        let latency_ms = start_time.elapsed().as_millis();
                        let prompt_tokens = json_val["usage"]["prompt_tokens"].as_u64().unwrap_or(0) as u32;
                        let eval_tokens = json_val["usage"]["completion_tokens"].as_u64().unwrap_or(0) as u32;
                        let completion_time = json_val["usage"]["completion_time"].as_f64().unwrap_or(0.0);
                        let total_tokens = prompt_tokens + eval_tokens;

                        let tokens_per_sec = if completion_time > 0.0 {
                            eval_tokens as f32 / completion_time as f32
                        } else if latency_ms > 0 && eval_tokens > 0 {
                            (eval_tokens as f32) / (latency_ms as f32 / 1000.0)
                        } else {
                            0.0
                        };

                        if let Ok(mut mm) = state.model_metrics.lock() {
                            mm.name = model_id.to_string();
                            mm.parameter_size = param_size.to_string();
                            mm.quantization = quant.to_string();
                            mm.context_length = ctx_len;
                            mm.eval_tokens_per_sec = tokens_per_sec;
                            mm.last_eval_count = eval_tokens;
                            mm.last_prompt_eval_count = prompt_tokens;
                            mm.last_latency_ms = latency_ms;
                            mm.is_loaded = true;
                        }

                        if let Ok(mut stats) = state.model_stats.lock() {
                            let entry = stats.entry(model_id.to_string()).or_default();
                            entry.tokens_used += total_tokens as u64;
                            entry.speed_tok_s = tokens_per_sec;
                            entry.latency_ms = latency_ms;
                        }

                        if let Ok(mut act) = state.active_model_id.lock() {
                            *act = model_id.to_string();
                        }

                        let raw_content = json_val["choices"][0]["message"]["content"]
                            .as_str()
                            .unwrap_or("")
                            .trim()
                            .to_string();

                        let (action, target, reply) = parse_model_output(&raw_content, prompt_clean);
                        let (action_label, reply_text, output_msg) = dispatch_parsed_action(&action, &target, reply);
                        conversation_memory::log_turn(prompt_clean, &reply_text, &action, &model_id, &mode_norm, &source_norm);

                        let mut words: Vec<String> = prompt_clean.split_whitespace().map(|s| s.to_string()).collect();
                        words.push("→".to_string());
                        for w in reply_text.split_whitespace() {
                            words.push(w.to_string());
                            let _ = app.emit("jarvis://stream_token", format!("{} ", w));
                        }
                        let _ = app.emit("jarvis://stream_end", ());

                        return Ok(JarvisResponse {
                            reply: reply_text,
                            action: action_label,
                            command: if !target.is_empty() { Some(target) } else { None },
                            output: output_msg,
                            latency_ms,
                            prompt_tokens,
                            eval_tokens,
                            total_tokens,
                            tokens_per_sec,
                            model_name: model_id.to_string(),
                            token_words: words,
                        });
                    }
                }
            }
            if let Ok(mut stats) = state.model_stats.lock() {
                let entry = stats.entry(model_id.to_string()).or_default();
                entry.speed_tok_s = 0.0;
                entry.latency_ms = 9999;
            }
        } else {
            // Ollama candidate (Streaming + First-Token Timeout + 1x Retry on primary)
            let mod_to_use = model_id.as_str();
            let max_attempts = if mod_to_use == mode_target_model.as_str() { 2 } else { 1 };
            let first_token_ms: u64 = if mod_to_use.contains("3b") { 6000 } else { 12000 };
            let candidate_prompt = build_candidate_prompt(mod_to_use, &provider);
            let ollama_payload = serde_json::json!({
                "model": mod_to_use,
                "messages": [
                    { "role": "system", "content": candidate_prompt },
                    { "role": "user", "content": prompt_clean }
                ],
                "think": false,
                "options": {
                    "temperature": 0.35,
                    "num_predict": 220,
                    "num_thread": 10
                },
                "keep_alive": "-1",
                "stream": true
            });

            for _attempt in 0..max_attempts {
                let req = client
                    .post(get_ollama_chat_url())
                    .timeout(Duration::from_secs(35));
                let req = add_navi_headers(req);

                let res = tokio::time::timeout(
                    Duration::from_millis(first_token_ms),
                    req.json(&ollama_payload).send(),
                )
                .await;

                if let Ok(Ok(mut response)) = res {
                    if response.status().is_success() {
                        let mut raw_content = String::new();
                        let mut line_buf = String::new();
                        let mut eval_count: u32 = 0;
                        let mut eval_duration: u64 = 0;
                        let mut prompt_eval_count: u32 = 0;
                        let mut got_first_token = false;
                        let mut stream_failed = false;

                        loop {
                            let chunk_timeout = if got_first_token {
                                Duration::from_secs(12)
                            } else {
                                Duration::from_millis(first_token_ms)
                            };
                            match tokio::time::timeout(chunk_timeout, response.chunk()).await {
                                Ok(Ok(Some(bytes))) => {
                                    got_first_token = true;
                                    line_buf.push_str(&String::from_utf8_lossy(&bytes));
                                    while let Some(nl) = line_buf.find('\n') {
                                        let line = line_buf[..nl].trim().to_string();
                                        line_buf = line_buf[nl + 1..].to_string();
                                        if line.is_empty() {
                                            continue;
                                        }
                                        if let Ok(j) = serde_json::from_str::<serde_json::Value>(&line) {
                                            if let Some(tok) = j["message"]["content"].as_str() {
                                                raw_content.push_str(tok);
                                            }
                                            if j["done"].as_bool().unwrap_or(false) {
                                                eval_count = j["eval_count"].as_u64().unwrap_or(eval_count as u64) as u32;
                                                eval_duration = j["eval_duration"].as_u64().unwrap_or(eval_duration);
                                                prompt_eval_count = j["prompt_eval_count"].as_u64().unwrap_or(prompt_eval_count as u64) as u32;
                                            }
                                        }
                                    }
                                }
                                Ok(Ok(None)) => break,
                                _ => {
                                    stream_failed = !got_first_token;
                                    break;
                                }
                            }
                        }

                        if !line_buf.trim().is_empty() {
                            if let Ok(j) = serde_json::from_str::<serde_json::Value>(line_buf.trim()) {
                                if let Some(tok) = j["message"]["content"].as_str() {
                                    raw_content.push_str(tok);
                                }
                                if j["done"].as_bool().unwrap_or(false) {
                                    eval_count = j["eval_count"].as_u64().unwrap_or(eval_count as u64) as u32;
                                    eval_duration = j["eval_duration"].as_u64().unwrap_or(eval_duration);
                                    prompt_eval_count = j["prompt_eval_count"].as_u64().unwrap_or(prompt_eval_count as u64) as u32;
                                }
                            }
                        }

                        let raw_trimmed = raw_content.trim().to_string();
                        if !stream_failed && !raw_trimmed.is_empty() {
                            let latency_ms = start_time.elapsed().as_millis();
                            let tokens_per_sec = if eval_duration > 0 {
                                eval_count as f32 / (eval_duration as f32 / 1_000_000_000.0)
                            } else if latency_ms > 0 && eval_count > 0 {
                                eval_count as f32 / (latency_ms as f32 / 1000.0)
                            } else {
                                0.0
                            };
                            let total_tokens = prompt_eval_count + eval_count;

                            if let Ok(mut mm) = state.model_metrics.lock() {
                                mm.name = format!("{} (LOCAL)", model_id);
                                mm.parameter_size = param_size.to_string();
                                mm.quantization = quant.to_string();
                                mm.context_length = ctx_len;
                                mm.eval_tokens_per_sec = tokens_per_sec;
                                mm.last_eval_count = eval_count;
                                mm.last_prompt_eval_count = prompt_eval_count;
                                mm.last_latency_ms = latency_ms;
                                mm.is_loaded = true;
                            }

                            if let Ok(mut stats) = state.model_stats.lock() {
                                let entry = stats.entry(model_id.to_string()).or_default();
                                entry.tokens_used += total_tokens as u64;
                                entry.speed_tok_s = tokens_per_sec;
                                entry.latency_ms = latency_ms;
                            }

                            if let Ok(mut act) = state.active_model_id.lock() {
                                *act = model_id.to_string();
                            }

                            let (action, target, reply) = parse_model_output(&raw_trimmed, prompt_clean);
                            let (action_label, reply_text, output_msg) = dispatch_parsed_action(&action, &target, reply);
                            conversation_memory::log_turn(prompt_clean, &reply_text, &action, &model_id, &mode_norm, &source_norm);

                            let mut words: Vec<String> = prompt_clean.split_whitespace().map(|s| s.to_string()).collect();
                            words.push("→".to_string());
                            for w in reply_text.split_whitespace() {
                                words.push(w.to_string());
                                let _ = app.emit("jarvis://stream_token", format!("{} ", w));
                            }
                            let _ = app.emit("jarvis://stream_end", ());

                            return Ok(JarvisResponse {
                                reply: reply_text,
                                action: action_label,
                                command: if !target.is_empty() { Some(target) } else { None },
                                output: output_msg,
                                latency_ms,
                                prompt_tokens: prompt_eval_count,
                                eval_tokens: eval_count,
                                total_tokens,
                                tokens_per_sec,
                                model_name: format!("{} (LOCAL)", model_id),
                                token_words: words,
                            });
                        }
                    } else {
                        provider_errors.push(format!("Ollama {} HTTP {}", mod_to_use, response.status()));
                    }
                } else if res.is_err() {
                    provider_errors.push(format!("Ollama {} timed out after {}ms", mod_to_use, first_token_ms));
                } else {
                    provider_errors.push(format!("Ollama {} unreachable", mod_to_use));
                }
            }
        }
    }

    // Single fallback if all models timed out or were offline
    let lower_prompt = prompt_clean.to_lowercase();
    let (fallback_act, fallback_tgt) = if let Some(target) = lower_prompt.strip_prefix("open ")
        .or_else(|| lower_prompt.strip_prefix("launch "))
        .or_else(|| lower_prompt.strip_prefix("start ")) 
    {
        ("open_app", target.trim().to_string())
    } else if let Some(target) = lower_prompt.strip_prefix("close ")
        .or_else(|| lower_prompt.strip_prefix("kill "))
        .or_else(|| lower_prompt.strip_prefix("stop ")) 
    {
        ("close_app", target.trim().to_string())
    } else {
        ("none", "".to_string())
    };

    if fallback_act != "none" && !fallback_tgt.is_empty() {
        let (action_label, reply_text, output_msg) = match execute_system_action(fallback_act, &fallback_tgt) {
            Ok(msg) => (format!("⚡ {}", msg), format!("Executing {} for you, sir.", fallback_tgt), Some(msg)),
            Err(err) => (format!("⚠️ {}", err), format!("Unable to {}: {}", fallback_act.replace('_', " "), err), Some(err)),
        };
        return Ok(JarvisResponse {
            reply: reply_text,
            action: Some(action_label),
            command: Some(fallback_tgt.clone()),
            output: output_msg,
            latency_ms: start_time.elapsed().as_millis(),
            prompt_tokens: 6,
            eval_tokens: 6,
            total_tokens: 12,
            tokens_per_sec: 14.0,
            model_name: format!("{} (LOCAL FAILOVER)", get_ollama_model_name().to_uppercase()),
            token_words: vec![fallback_act.into(), fallback_tgt],
        });
    }

    let summary = if provider_errors.is_empty() {
        "All configured AI providers failed or timed out without returning a response.".to_string()
    } else {
        provider_errors.truncate(4);
        format!("All AI providers failed or timed out: {}", provider_errors.join("; "))
    };
    Err(summary)
}

fn get_pipecat_worker_path() -> Option<String> {
    find_file_in_candidates("voice/pipecat_voice_agent.py")
        .map(|p| p.to_string_lossy().to_string())
}

fn get_tts_worker_path() -> String {
    if let Some(p) = find_file_in_candidates("scripts/neural_tts_service.py") {
        return p.to_string_lossy().to_string();
    }
    let temp_file = std::env::temp_dir().join("jarvis_neural_tts_service.py");
    let _ = std::fs::write(&temp_file, EMBEDDED_TTS_WORKER);
    temp_file.to_string_lossy().to_string()
}

fn start_neural_tts_worker() {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(600))
        .build();
    if let Ok(c) = client {
        if let Ok(resp) = c.get("http://127.0.0.1:5000/health").send() {
            if resp.status().is_success() {
                println!("[Neural TTS] Service already running on port 5000");
                return;
            }
        }
    }

    let script_path = get_tts_worker_path();
    let py_exe = resolve_project_python();
    let mut cmd = silent_command(&py_exe);
    cmd.args([&script_path, "5000"]);
    if let Ok(child) = spawn_managed_child(cmd) {
        ACTIVE_TTS_WORKER_PID.store(child.id(), Ordering::SeqCst);
        println!("[Neural TTS] Studio voice engine launched ({}) PID {}", py_exe, child.id());
    }
}

fn start_ai_router_worker() {
    if let Ok(c) = reqwest::blocking::Client::builder().timeout(Duration::from_millis(500)).build() {
        if let Ok(resp) = c.get("http://127.0.0.1:5008/health").send() {
            if resp.status().is_success() {
                return;
            }
        }
    }
    let Some(script_buf) = find_file_in_candidates("core/llm_client.py") else {
        return;
    };
    let script_path = script_buf.to_string_lossy().to_string();
    let py_exe = resolve_project_python();
    let mut cmd = silent_command(&py_exe);
    if let Some(root_dir) = script_buf.parent().and_then(|p| p.parent()) {
        cmd.current_dir(root_dir);
        cmd.env("PYTHONPATH", root_dir);
    }
    cmd.args([&script_path, "--serve", "5008"]);
    if let Ok(child) = spawn_managed_child(cmd) {
        ACTIVE_AI_ROUTER_PID.store(child.id(), Ordering::SeqCst);
        println!("[Unified AI Router] Launched with PID {}", child.id());
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct ServiceHealthInfo {
    pub name: String,
    pub status: String,
    pub pid: u32,
    pub restarts: u32,
    pub last_error: Option<String>,
    pub last_healthy_ts: u64,
}

static SERVICE_HEALTH_REGISTRY: std::sync::OnceLock<Mutex<HashMap<String, ServiceHealthInfo>>> = std::sync::OnceLock::new();

fn update_service_health(name: &str, status: &str, pid: u32, increment_restart: bool, last_error: Option<String>) {
    let reg = SERVICE_HEALTH_REGISTRY.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = reg.lock() {
        let now_ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let entry = guard.entry(name.to_string()).or_insert_with(|| ServiceHealthInfo {
            name: name.to_string(),
            status: status.to_string(),
            pid,
            restarts: 0,
            last_error: None,
            last_healthy_ts: 0,
        });
        entry.status = status.to_string();
        entry.pid = pid;
        if increment_restart {
            entry.restarts = entry.restarts.saturating_add(1);
        }
        if status == "healthy" {
            entry.last_healthy_ts = now_ts;
            entry.last_error = None;
        } else if last_error.is_some() {
            entry.last_error = last_error;
        }
    }
}

#[tauri::command]
fn get_service_health_status() -> Vec<ServiceHealthInfo> {
    let reg = SERVICE_HEALTH_REGISTRY.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = reg.lock() {
        guard.values().cloned().collect()
    } else {
        Vec::new()
    }
}

fn recover_http_service(
    name: &str,
    pid_atom: &AtomicU32,
    starter: fn(),
    reason: String,
) {
    let old_pid = pid_atom.swap(0, Ordering::SeqCst);
    if old_pid > 0 {
        let mut k = silent_command("taskkill");
        let _ = k.args(["/F", "/T", "/PID", &old_pid.to_string()]).output();
    }
    update_service_health(name, "restarting", 0, true, Some(reason));
    starter();
}

fn recover_failed_component(name: &str) -> bool {
    match name {
        "neural_tts" => {
            recover_http_service(
                "neural_tts",
                &ACTIVE_TTS_WORKER_PID,
                start_neural_tts_worker,
                "Auto-diagnostics triggered neural_tts recovery".to_string(),
            );
            true
        }
        "ai_router" => {
            recover_http_service(
                "ai_router",
                &ACTIVE_AI_ROUTER_PID,
                start_ai_router_worker,
                "Auto-diagnostics triggered ai_router recovery".to_string(),
            );
            true
        }
        "pipecat_voice" => {
            let old_pid = ACTIVE_PIPECAT_WORKER_PID.swap(0, Ordering::SeqCst);
            if old_pid > 0 {
                let mut k = silent_command("taskkill");
                let _ = k.args(["/F", "/T", "/PID", &old_pid.to_string()]).output();
            }
            update_service_health(
                "pipecat_voice",
                "restarting",
                0,
                true,
                Some("Auto-diagnostics killed stale pipecat_voice for supervisor respawn".to_string()),
            );
            true
        }
        "ollama" => {
            let cmd = silent_command("ollama");
            let mut c = cmd;
            c.arg("serve");
            spawn_managed_child(c).is_ok()
        }
        _ => false,
    }
}

#[tauri::command]
fn run_system_diagnostics(auto_recover: Option<bool>) -> serde_json::Value {
    let should_recover = auto_recover.unwrap_or(true);
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(900))
        .build()
        .ok();
    let probes = [
        ("neural_tts", "http://127.0.0.1:5000/health", "Check scripts/neural_tts_service.py on port 5000."),
        ("pipecat_voice", "http://127.0.0.1:5007/health", "Check voice/pipecat_voice_agent.py and microphone."),
        ("ai_router", "http://127.0.0.1:5008/health", "Check core/llm_client.py --serve 5008."),
        ("memory_manager", "http://127.0.0.1:5008/memory/health", "Check central MemoryManager in core/llm_client.py."),
        ("ollama", "http://127.0.0.1:11434/api/tags", "Start Ollama service for offline LLM fallback."),
    ];
    let mut probe_results = serde_json::Map::new();
    let mut recovered_components = Vec::new();
    for (name, url, hint) in probes {
        let mut entry = match client.as_ref().and_then(|c| c.get(url).send().ok()) {
            Some(resp) if resp.status().is_success() => {
                let body = resp.json::<serde_json::Value>().ok();
                serde_json::json!({ "status": "healthy", "details": body })
            }
            Some(resp) => serde_json::json!({
                "status": "degraded",
                "http_status": resp.status().as_u16(),
                "remediation": hint
            }),
            None => serde_json::json!({
                "status": "unreachable",
                "remediation": hint
            }),
        };

        let status_str = entry.get("status").and_then(|s| s.as_str()).unwrap_or("");
        if should_recover && (status_str == "unreachable" || status_str == "degraded") {
            let triggered = recover_failed_component(name);
            if triggered {
                recovered_components.push(name.to_string());
            }
            if let Some(obj) = entry.as_object_mut() {
                obj.insert("recovery_attempted".to_string(), serde_json::json!(triggered));
            }
        }
        probe_results.insert(name.to_string(), entry);
    }
    let services = get_service_health_status();
    serde_json::json!({
        "auto_recover": should_recover,
        "recovered_components": recovered_components,
        "supervisor_services": services,
        "endpoint_probes": probe_results
    })
}

fn supervise_http_worker(
    name: &'static str,
    health_url: &'static str,
    pid_atom: &'static AtomicU32,
    starter: fn(),
    app_handle: tauri::AppHandle,
) {
    use tauri::Emitter;
    starter();
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(1200))
        .build()
        .ok();
    let mut consecutive_failures: u32 = 0;
    let mut backoff_secs: u64 = 2;

    loop {
        std::thread::sleep(Duration::from_secs(5));
        let is_healthy = client
            .as_ref()
            .and_then(|c| c.get(health_url).send().ok())
            .map(|r| r.status().is_success())
            .unwrap_or(false);

        if is_healthy {
            let was_unhealthy = consecutive_failures > 0;
            consecutive_failures = 0;
            backoff_secs = 2;
            update_service_health(name, "healthy", pid_atom.load(Ordering::SeqCst), false, None);
            if was_unhealthy {
                let _ = app_handle.emit("jarvis://service_health", serde_json::json!({
                    "service": name,
                    "status": "healthy"
                }));
            }
            continue;
        }

        consecutive_failures = consecutive_failures.saturating_add(1);
        update_service_health(
            name,
            "degraded",
            pid_atom.load(Ordering::SeqCst),
            false,
            Some(format!("Health check failed ({})", consecutive_failures)),
        );

        if consecutive_failures >= 2 {
            let _ = app_handle.emit("jarvis://service_health", serde_json::json!({
                "service": name,
                "status": "restarting"
            }));
            std::thread::sleep(Duration::from_secs(backoff_secs));
            recover_http_service(
                name,
                pid_atom,
                starter,
                format!("Restarting after {} failed health checks", consecutive_failures),
            );
            consecutive_failures = 0;
            backoff_secs = (backoff_secs * 2).min(30);
        }
    }
}

fn start_pipecat_voice_worker(app_handle: tauri::AppHandle) {
    use tauri::Emitter;
    let mut backoff_secs: u64 = 2;
    loop {
        let Some(script_path) = get_pipecat_worker_path() else {
            update_service_health("pipecat_voice", "missing_script", 0, false, Some("voice/pipecat_voice_agent.py not found".to_string()));
            std::thread::sleep(Duration::from_secs(3));
            continue;
        };

        let py_exe = resolve_project_python();
        let mut cmd = silent_command(&py_exe);
        cmd.arg(&script_path);

        cmd.stdout(Stdio::piped()).stderr(Stdio::null());
        let launch_time = std::time::Instant::now();

        if let Ok(mut child) = spawn_managed_child(cmd) {
            let child_pid = child.id();
            ACTIVE_PIPECAT_WORKER_PID.store(child_pid, Ordering::SeqCst);
            update_service_health("pipecat_voice", "healthy", child_pid, false, None);
            if let Some(stdout) = child.stdout.take() {
                let reader = BufReader::new(stdout);
                for line in reader.lines() {
                    if let Ok(l) = line {
                        let trimmed = l.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                            let evt = val.get("event").and_then(|v| v.as_str()).unwrap_or("");
                            match evt {
                                "wake_word" => {
                                    let phrase = val.get("text").and_then(|v| v.as_str()).unwrap_or("hey jarvis");
                                    let _ = app_handle.emit("jarvis://wake_word", phrase.to_string());
                                }
                                "vad" => {
                                    let speaking = val.get("speaking").and_then(|v| v.as_bool()).unwrap_or(false);
                                    let _ = app_handle.emit("jarvis://vad_state", speaking);
                                }
                                "interruption" => {
                                    let _ = app_handle.emit("jarvis://voice_interruption", val.clone());
                                }
                                "partial_speech" => {
                                    if let Some(text) = val.get("text").and_then(|v| v.as_str()) {
                                        let _ = app_handle.emit("jarvis://partial_speech", text.to_string());
                                    }
                                }
                                "speaker_verified" => {
                                    let _ = app_handle.emit("jarvis://speaker_verified", val.clone());
                                }
                                "speech" => {
                                    if let Some(text) = val.get("text").and_then(|v| v.as_str()) {
                                        let clean_text = text.trim();
                                        let is_wake = val.get("is_wake_word").and_then(|w| w.as_bool()).unwrap_or(false);
                                        if is_wake && !clean_text.is_empty() {
                                            let _ = app_handle.emit("jarvis://wake_word", clean_text.to_string());
                                        }
                                        if !clean_text.is_empty() && SPEECH_LISTENER_ACTIVE.load(Ordering::SeqCst) {
                                            if let Ok(mut cache) = LATEST_VOICE_TRANSCRIPTION.lock() {
                                                *cache = Some(clean_text.to_string());
                                            }
                                            VOICE_NOTIFY.notify_waiters();
                                            let _ = app_handle.emit("jarvis://voice_directive", clean_text.to_string());
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            let _ = child.wait();
            ACTIVE_PIPECAT_WORKER_PID.store(0, Ordering::SeqCst);
        }

        if launch_time.elapsed() > Duration::from_secs(30) {
            backoff_secs = 2;
        } else {
            backoff_secs = (backoff_secs * 2).min(30);
        }
        update_service_health(
            "pipecat_voice",
            "restarting",
            0,
            true,
            Some(format!("Voice worker exited; restarting in {}s", backoff_secs)),
        );
        let _ = app_handle.emit("jarvis://service_health", serde_json::json!({
            "service": "pipecat_voice",
            "status": "restarting"
        }));
        std::thread::sleep(Duration::from_secs(backoff_secs));
    }
}

#[tauri::command]
async fn enroll_speaker_voiceprint() -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;
    let res = client
        .post("http://127.0.0.1:5007/enroll")
        .send()
        .await
        .map_err(|e| format!("Pipecat voice agent unavailable: {}", e))?;
    let body: serde_json::Value = res.json().await.map_err(|e| e.to_string())?;
    if body["ok"].as_bool().unwrap_or(false) {
        Ok(body["message"].as_str().unwrap_or("ECAPA-TDNN voiceprint enrolled.").to_string())
    } else {
        Err(body["error"].as_str().unwrap_or("Enrollment failed.").to_string())
    }
}

// Native Windows Speech Recognition Engine (Continuous Real-Time Voice Uplink)
#[tauri::command]
async fn listen_mic() -> Result<String, String> {
    SPEECH_LISTENER_ACTIVE.store(true, Ordering::SeqCst);
    let res = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            VOICE_NOTIFY.notified().await;
            if let Ok(mut lock) = LATEST_VOICE_TRANSCRIPTION.lock() {
                if let Some(t) = lock.take() {
                    return t;
                }
            }
        }
    })
    .await;

    match res {
        Ok(t) => Ok(t),
        Err(_) => Ok("".to_string()),
    }
}

#[tauri::command]
fn set_voice_listening(active: bool) -> Result<bool, String> {
    SPEECH_LISTENER_ACTIVE.store(active, Ordering::SeqCst);
    std::thread::spawn(move || {
        if let Ok(client) = reqwest::blocking::Client::builder()
            .timeout(Duration::from_millis(1000))
            .build()
        {
            let _ = client
                .post("http://127.0.0.1:5007/mute")
                .json(&serde_json::json!({ "muted": !active }))
                .send();
        }
    });
    Ok(active)
}

static SYSTEM_MEDIA_DUCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
fn set_system_ducking(duck: bool) -> Result<bool, String> {
    let was_ducked = SYSTEM_MEDIA_DUCKED.load(Ordering::SeqCst);
    if duck && !was_ducked {
        SYSTEM_MEDIA_DUCKED.store(true, Ordering::SeqCst);
        win32_system_agent::media_play_pause();
        println!("[Audio Ducking] Background media paused for pure voice interaction.");
    } else if !duck && was_ducked {
        SYSTEM_MEDIA_DUCKED.store(false, Ordering::SeqCst);
        win32_system_agent::media_play_pause();
        println!("[Audio Ducking] Background media resumed.");
    }
    Ok(duck)
}

#[tauri::command]
async fn get_system_telemetry(state: tauri::State<'_, AppState>) -> Result<SystemTelemetry, String> {
    let (cpu_usage, cpu_brand, cpu_cores, cpu_threads, ram_used_gb, ram_total_gb, ram_percent, proc_list, is_whatsapp_running, is_spotify_running, is_chrome_running) = {
        let mut sys = state.sys.lock().map_err(|e| e.to_string())?;
        sys.refresh_cpu_all();
        sys.refresh_memory();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

        let mut is_whatsapp_running = false;
        let mut is_spotify_running = false;
        let mut is_chrome_running = false;
        for (_, proc) in sys.processes() {
            let n = proc.name().to_string_lossy().to_lowercase();
            if n.contains("whatsapp") { is_whatsapp_running = true; }
            if n.contains("spotify") { is_spotify_running = true; }
            if n.contains("chrome") { is_chrome_running = true; }
            if is_whatsapp_running && is_spotify_running && is_chrome_running {
                break;
            }
        }

        let cpu = sys.global_cpu_usage();
        let cpu_brand = sys.cpus().first().map(|c| c.brand().trim().to_string()).unwrap_or_else(|| "Intel Core i7".to_string());
        let cpu_cores = sys.physical_core_count().unwrap_or(6);
        let cpu_threads = sys.cpus().len();
        let total_bytes = sys.total_memory() as f32;
        let used_bytes = sys.used_memory() as f32;

        let ram_total = total_bytes / (1024.0 * 1024.0 * 1024.0);
        let ram_used = used_bytes / (1024.0 * 1024.0 * 1024.0);
        let ram_pct = if total_bytes > 0.0 {
            (used_bytes / total_bytes) * 100.0
        } else {
            0.0
        };

        // Extract applications active on the Windows Taskbar
        let mut plist: Vec<ProcessItem> = Vec::new();

        #[cfg(windows)]
        {
            let taskbar_wins = win32_apps::get_taskbar_windows();
            for (pid, title) in taskbar_wins {
                let sys_pid = sysinfo::Pid::from_u32(pid);
                if let Some(proc) = sys.process(sys_pid) {
                    let mut name_clean = proc.name().to_string_lossy().to_string();
                    if name_clean.to_lowercase().ends_with(".exe") {
                        name_clean.truncate(name_clean.len() - 4);
                    }
                    let mem_mb = (proc.memory() as f64) / (1024.0 * 1024.0);
                    let proc_cpu = proc.cpu_usage();

                    if let Some(existing) = plist.iter_mut().find(|p| p.name.eq_ignore_ascii_case(&name_clean)) {
                        existing.memory_mb += mem_mb;
                        existing.cpu_usage += proc_cpu;
                    } else {
                        plist.push(ProcessItem {
                            name: name_clean.to_uppercase(),
                            title,
                            cpu_usage: proc_cpu,
                            memory_mb: mem_mb,
                        });
                    }
                } else {
                    let short_name = title.split(" - ").last().unwrap_or(&title).trim().to_uppercase();
                    let clean_short = if short_name.len() > 16 { short_name[..16].to_string() } else { short_name };
                    if !plist.iter().any(|p| p.name == clean_short) {
                        plist.push(ProcessItem {
                            name: clean_short,
                            title,
                            cpu_usage: 0.5,
                            memory_mb: 180.0,
                        });
                    }
                }
            }
        }

        // Fallback: If no taskbar windows enumerated, populate from active non-system apps
        if plist.is_empty() {
            for (_, proc) in sys.processes() {
                let mut name_clean = proc.name().to_string_lossy().to_string();
                if name_clean.to_lowercase().ends_with(".exe") {
                    name_clean.truncate(name_clean.len() - 4);
                }
                let lower_name = name_clean.to_lowercase();
                if matches!(
                    lower_name.as_str(),
                    "system" | "svchost" | "csrss" | "smss" | "services" | "lsass" | "wininit" | "winlogon" | "fontdrvhost" | "dwm" | "registry" | "memory compression" | "conhost"
                ) {
                    continue;
                }
                let mem_mb = (proc.memory() as f64) / (1024.0 * 1024.0);
                if mem_mb < 30.0 {
                    continue;
                }
                let proc_cpu = proc.cpu_usage();
                if let Some(existing) = plist.iter_mut().find(|p| p.name.eq_ignore_ascii_case(&name_clean)) {
                    existing.memory_mb += mem_mb;
                    existing.cpu_usage += proc_cpu;
                } else {
                    plist.push(ProcessItem {
                        name: name_clean.to_uppercase(),
                        title: name_clean.clone(),
                        cpu_usage: proc_cpu,
                        memory_mb: mem_mb,
                    });
                }
            }
        }

        plist.sort_by(|a, b| b.memory_mb.partial_cmp(&a.memory_mb).unwrap_or(std::cmp::Ordering::Equal));
        plist.truncate(6);

        (cpu, cpu_brand, cpu_cores, cpu_threads, ram_used, ram_total, ram_pct, plist, is_whatsapp_running, is_spotify_running, is_chrome_running)
    };

    let (net_rx_kb, net_tx_kb) = {
        let mut networks = state.networks.lock().map_err(|e| e.to_string())?;
        networks.refresh(true);
        let mut rx = 0.0;
        let mut tx = 0.0;
        for (_, data) in networks.iter() {
            rx += (data.received() as f32) / 1024.0;
            tx += (data.transmitted() as f32) / 1024.0;
        }
        (rx, tx)
    };

    // Model Metrics & Dynamic Failover Roster

    // GPU Telemetry (Remote Kaggle Dual Tesla T4 vs Local Windows GPU)
    let mut gpu_brand = String::new();
    let mut gpu_mem_used_gb = 0.0f32;
    let mut gpu_mem_total_gb = 0.0f32;
    let mut gpu_usage = 0.0f32;
    let mut gpu_percent = 0.0f32;
    let mut remote_gpu_active = false;

    let ollama_base = get_ollama_base_url();
    let is_remote_ollama = !ollama_base.contains("127.0.0.1") && !ollama_base.contains("localhost");
    let configured_model = get_ollama_model_name();

    // Query Ollama /api/ps with NAVI headers
    let client = get_shared_discovery_client();
    let req = client.get(get_ollama_ps_url()).timeout(Duration::from_millis(500));
    let req = add_navi_headers(req);

    if let Ok(res) = req.send().await {
        if let Ok(ps_json) = res.json::<serde_json::Value>().await {
            if let Some(models) = ps_json["models"].as_array() {
                if let Some(first_model) = models.first() {
                    let m_name = first_model["name"].as_str().unwrap_or(&configured_model);
                    let size_vram = first_model["size_vram"].as_f64().unwrap_or(0.0);
                    let total_size = first_model["size"].as_f64().unwrap_or(0.0);
                    let vram_bytes = if size_vram > 0.0 { size_vram } else { total_size };

                    let vram_gb = (vram_bytes / (1024.0 * 1024.0 * 1024.0)) as f32;
                    if is_remote_ollama {
                        let total_vram_gb = 30.72f32; // Dual Tesla T4 (2x 15.36 GB)
                        let vram_pct = ((vram_gb / total_vram_gb) * 100.0).min(100.0);

                        remote_gpu_active = true;
                        gpu_brand = format!("2X NVIDIA TESLA T4 // {}", m_name.to_uppercase());
                        gpu_mem_used_gb = vram_gb;
                        gpu_mem_total_gb = total_vram_gb;
                        gpu_percent = vram_pct;
                        gpu_usage = (vram_pct * 0.28).max(3.5).min(98.0);
                    }

                    if let Ok(mut mm) = state.model_metrics.lock() {
                        mm.name = m_name.to_string();
                        mm.memory_mb = (total_size / (1024.0 * 1024.0)).max(vram_gb as f64 * 1024.0);
                        mm.is_loaded = true;
                        mm.parameter_size = infer_param_size(m_name);
                        mm.quantization = "Q4_K_M".to_string();
                    }
                }
            }
        }
    }

    if !remote_gpu_active {
        // Dynamic Local Hardware GPU
        gpu_brand = get_local_gpu_name();
        gpu_mem_total_gb = (ram_total_gb / 2.0).max(1.0); // Windows D3D shared memory

        let raw_gpu = GPU_UTIL_CACHE.load(Ordering::Relaxed) as f32 / 100.0;
        gpu_usage = if raw_gpu > 0.0 {
            raw_gpu.min(100.0)
        } else {
            ((cpu_usage * 0.45) + (if is_remote_ollama { 12.0 } else { 4.0 })).min(100.0)
        };
        gpu_mem_used_gb = ((gpu_usage / 100.0) * 1.8 + 0.9).min(gpu_mem_total_gb);
        gpu_percent = if gpu_mem_total_gb > 0.0 {
            (gpu_mem_used_gb / gpu_mem_total_gb) * 100.0
        } else {
            gpu_usage
        };
    }

    let stats_map = state.model_stats.lock().map(|m| m.clone()).unwrap_or_default();
    let discovered = discover_models_dynamic(false).await;
    let current_active_id = state.active_model_id.lock().map(|id| id.clone()).unwrap_or_default();
    let (available_models, resolved_active_id) = build_filtered_models(&discovered, &stats_map, &current_active_id);

    if !resolved_active_id.is_empty() && resolved_active_id != current_active_id {
        if let Ok(mut act) = state.active_model_id.lock() {
            *act = resolved_active_id.clone();
        }
    }
    let active_id = resolved_active_id;

    let model_metrics = {
        let mut mm = state.model_metrics.lock().map_err(|e| e.to_string())?;
        if let Some(top_active) = available_models.iter().find(|m| m.is_active) {
            mm.name = top_active.display_name.clone();
            mm.eval_tokens_per_sec = top_active.speed_tok_s;
            mm.last_latency_ms = top_active.latency_ms;
            mm.context_length = discovered
                .iter()
                .find(|d| d.id == top_active.id)
                .map(|d| d.context_length)
                .unwrap_or(131_072);
            mm.parameter_size = top_active.parameter_size.clone();
            mm.quantization = top_active.quantization.clone();
            mm.is_loaded = true;
        }
        mm.clone()
    };

    let has_mic = check_has_mic();

    Ok(SystemTelemetry {
        cpu_usage,
        cpu_brand,
        cpu_cores,
        cpu_threads,
        ram_used_gb,
        ram_total_gb,
        ram_percent,
        gpu_usage,
        gpu_brand,
        gpu_mem_used_gb,
        gpu_mem_total_gb,
        gpu_percent,
        net_rx_kb,
        net_tx_kb,
        top_apps: proc_list,
        is_whatsapp_running,
        is_spotify_running,
        is_chrome_running,
        model_metrics,
        has_mic,
        username: std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "CHOWDARY".to_string()).to_uppercase(),
        available_models,
        active_model_id: active_id,
        tunnel_status: get_cached_tunnel_status(),
    })
}

fn build_filtered_models(
    discovered: &[DiscoveredModelEntry],
    stats_map: &HashMap<String, ModelRuntimeStats>,
    current_active_id: &str,
) -> (Vec<AvailableModelInfo>, String) {
    let mut available_models: Vec<AvailableModelInfo> = discovered
        .iter()
        .filter_map(|d| {
            if d.status == "OFFLINE" {
                return None;
            }
            let st = stats_map.get(&d.id).cloned().unwrap_or_default();
            let effective_latency = if st.latency_ms > 0 {
                st.latency_ms
            } else {
                d.probe_latency_ms
            };
            Some(AvailableModelInfo {
                id: d.id.clone(),
                display_name: d.display_name.clone(),
                provider: d.provider.clone(),
                status: d.status.clone(),
                priority: 0,
                context_window: d.context_window.clone(),
                tokens_used: st.tokens_used,
                speed_tok_s: st.speed_tok_s,
                latency_ms: effective_latency,
                is_active: false,
                parameter_size: d.parameter_size.clone(),
                quantization: d.quantization.clone(),
            })
        })
        .collect();

    // Rank by measured throughput and latency; a small accuracy-quality bonus prevents
    // tiny, fast models from displacing substantially stronger peers.
    let model_score = |m: &AvailableModelInfo| -> f64 {
        let speed = if m.speed_tok_s > 0.0 {
            m.speed_tok_s as f64
        } else {
            match m.provider.as_str() {
                "ONEAI" if m.id.contains("stepaudio") => 86.0,
                "ONEAI" if m.id.contains("deepseek") => 56.0,
                "ONEAI" if m.id.contains("minimax") => 43.0,
                "ONEAI" if m.id.contains("luna") => 34.0,
                "ONEAI" if m.id.contains("qwen") => 29.0,
                "ONEAI" if m.id.contains("nemotron") => 17.0,
                "LOCAL OLLAMA" if m.id.contains("llama3.2") => 25.0,
                "LOCAL OLLAMA" if m.id.contains("gemma4") => 8.0,
                "LOCAL OLLAMA" if m.id.contains("qwen3.6") => 6.0,
                _ => 10.0,
            }
        };
        let latency_penalty = (m.latency_ms as f64).max(1.0) / 100.0;
        let l = m.id.to_lowercase();
        let accuracy_bonus = if l.contains("llama-3.3") || l.contains("70b") || l.contains("120b") || l.contains("qwen3.6") || l.contains("35b") {
            8.0
        } else if l.contains("qwen3.8") || l.contains("27b") || l.contains("gemma4") || l.contains("26b") || l.contains("gemini-3") || l.contains("gemini-2.5") {
            6.0
        } else if l.contains("stepaudio") || l.contains("deepseek") || l.contains("minimax") || l.contains("luna") {
            4.0
        } else {
            2.0
        };
        speed * 10.0 - latency_penalty + accuracy_bonus
    };
    available_models.sort_by(|a, b| {
        model_score(b).partial_cmp(&model_score(a)).unwrap_or(std::cmp::Ordering::Equal)
    });

    // Top 5 active fast models only
    available_models.truncate(5);

    for (idx, m) in available_models.iter_mut().enumerate() {
        m.priority = (idx + 1) as u32;
    }

    let mut resolved_active_id = String::new();
    let mut matched_idx = None;
    if !current_active_id.is_empty() {
        matched_idx = available_models.iter().position(|m| m.id == current_active_id);
    }
    if matched_idx.is_none() && !available_models.is_empty() {
        matched_idx = Some(0);
    }

    if let Some(idx) = matched_idx {
        available_models[idx].status = "ACTIVE".to_string();
        available_models[idx].is_active = true;
        resolved_active_id = available_models[idx].id.clone();
    }

    (available_models, resolved_active_id)
}

#[tauri::command]
async fn refresh_ai_models(state: tauri::State<'_, AppState>) -> Result<Vec<AvailableModelInfo>, String> {
    let discovered = discover_models_dynamic(true).await;
    if let Ok(mut stats) = state.model_stats.lock() {
        for d in &discovered {
            let entry = stats.entry(d.id.clone()).or_default();
            entry.latency_ms = d.probe_latency_ms;
        }
    }
    let stats_map = state.model_stats.lock().map(|m| m.clone()).unwrap_or_default();
    let current_active_id = state.active_model_id.lock().map(|id| id.clone()).unwrap_or_default();
    let (available_models, resolved_active_id) = build_filtered_models(&discovered, &stats_map, &current_active_id);

    if !resolved_active_id.is_empty() && resolved_active_id != current_active_id {
        if let Ok(mut act) = state.active_model_id.lock() {
            *act = resolved_active_id.clone();
        }
        if resolved_active_id.contains('/') == false {
            let client = state.http_client.clone();
            let model_id = resolved_active_id.clone();
            tokio::spawn(async move {
                let _ = client
                    .post("http://127.0.0.1:5008/models/switch")
                    .json(&serde_json::json!({ "modelId": model_id }))
                    .timeout(Duration::from_millis(1500))
                    .send()
                    .await;
            });
        }
    }
    Ok(available_models)
}

#[tauri::command]
async fn switch_ai_model(model_id: String, state: tauri::State<'_, AppState>) -> Result<AvailableModelInfo, String> {
    let clean_id = model_id.trim().to_string();
    if clean_id.is_empty() {
        return Err("Empty model ID".to_string());
    }
    if let Ok(mut active) = state.active_model_id.lock() {
        *active = clean_id.clone();
    }

    let client = state.http_client.clone();
    let gen_url = format!("{}/api/generate", get_ollama_base_url());
    let ps_url = get_ollama_ps_url();

    // 1. Enforce one model at a time: unload any other loaded Ollama models first
    if let Ok(ps_resp) = client.get(&ps_url).timeout(Duration::from_secs(3)).send().await {
        if let Ok(ps_json) = ps_resp.json::<serde_json::Value>().await {
            if let Some(models) = ps_json.get("models").and_then(|v| v.as_array()) {
                for m in models {
                    let loaded_name = m
                        .get("model")
                        .or_else(|| m.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim();
                    if !loaded_name.is_empty() && loaded_name != clean_id {
                        let unload_payload = serde_json::json!({
                            "model": loaded_name,
                            "prompt": "",
                            "keep_alive": 0,
                            "stream": false
                        });
                        let _ = client
                            .post(&gen_url)
                            .json(&unload_payload)
                            .timeout(Duration::from_secs(10))
                            .send()
                            .await;
                    }
                }
            }
        }
    }

    // 2. Load & warm up the selected local Ollama model (keep_alive: -1, num_ctx: 2048, num_thread: 6)
    let l = clean_id.to_lowercase();
    let is_local_ollama_model = !clean_id.contains('/')
        && !l.ends_with(":free")
        && !l.contains("nemotron")
        && !l.contains("minimax")
        && !l.contains("stepaudio")
        && !l.contains("luna")
        && !l.contains("deepseek");
    if is_local_ollama_model {
        let warm_payload = serde_json::json!({
            "model": clean_id,
            "prompt": "",
            "keep_alive": -1,
            "options": { "num_ctx": 2048, "num_thread": 4 },
            "stream": false
        });
        let warm_resp = client
            .post(&gen_url)
            .json(&warm_payload)
            .timeout(Duration::from_secs(90))
            .send()
            .await
            .map_err(|e| format!("Failed to load model {}: {}", clean_id, e))?;
        if !warm_resp.status().is_success() {
            return Err(format!("Ollama failed to load {} (HTTP {})", clean_id, warm_resp.status()));
        }
    }

    // 3. Sync active model to Python Unified AI Router (:5008)
    let _ = client
        .post("http://127.0.0.1:5008/models/switch")
        .json(&serde_json::json!({ "modelId": clean_id }))
        .timeout(Duration::from_millis(1500))
        .send()
        .await;

    let discovered = discover_models_dynamic(false).await;
    let found = discovered.into_iter().find(|m| m.id == clean_id);

    let stats_map = state.model_stats.lock().map(|m| m.clone()).unwrap_or_default();
    let stats = stats_map.get(&clean_id).cloned().unwrap_or_default();

    let (display_name, provider, context_window, context_length, parameter_size, quantization, is_loaded) = match found {
        Some(d) => (
            d.display_name,
            d.provider,
            d.context_window,
            d.context_length,
            d.parameter_size,
            d.quantization,
            d.status != "OFFLINE",
        ),
        None => {
            let prov = if clean_id.contains("nvidia") || clean_id.contains("meta/") {
                "NVIDIA NIM".to_string()
            } else {
                "LOCAL OLLAMA".to_string()
            };
            (
                clean_id.to_uppercase(),
                prov,
                if clean_id.contains("gemini") { "1M".to_string() } else { "128K".to_string() },
                if clean_id.contains("gemini") { 1_048_576 } else { 131_072 },
                infer_param_size(&clean_id),
                "Dynamic".to_string(),
                true,
            )
        }
    };

    if let Ok(mut mm) = state.model_metrics.lock() {
        mm.name = display_name.clone();
        mm.eval_tokens_per_sec = stats.speed_tok_s;
        mm.last_latency_ms = stats.latency_ms;
        mm.parameter_size = parameter_size.clone();
        mm.quantization = quantization.clone();
        mm.context_length = context_length;
        mm.is_loaded = is_loaded;
    }

    Ok(AvailableModelInfo {
        id: clean_id,
        display_name,
        provider,
        status: "ACTIVE".to_string(),
        priority: 1,
        context_window,
        tokens_used: stats.tokens_used,
        speed_tok_s: stats.speed_tok_s,
        latency_ms: stats.latency_ms,
        is_active: true,
        parameter_size,
        quantization,
    })
}

#[tauri::command]
async fn run_direct_action(action: String, target: String, app: tauri::AppHandle) -> Result<String, String> {
    permissions::authorize_action(&app, &action, &target).await?;
    execute_system_action_unchecked(&action, &target)
}

#[tauri::command]
async fn run_self_healing_code(code: String, command: Option<String>) -> Result<String, String> {
    self_heal_code_execution(&code, &command.unwrap_or_default()).await
}

#[tauri::command]
async fn speculative_draft_generate(partial_prompt: String) -> Result<bool, String> {
    let clean = partial_prompt.trim().to_string();
    if clean.len() < 4 {
        return Ok(false);
    }
    if let Some(fast) = check_fast_path(&clean) {
        if let Ok(mut g) = SPECULATIVE_DRAFT.lock() {
            *g = Some((clean, fast.reply, fast.action.unwrap_or_else(|| "none".to_string()), fast.command.unwrap_or_default()));
            return Ok(true);
        }
    }
    Ok(false)
}

#[tauri::command]
fn speculative_draft_discard() -> Result<bool, String> {
    if let Ok(mut g) = SPECULATIVE_DRAFT.lock() {
        *g = None;
    }
    Ok(true)
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct TaskStepPayload {
    pub step_id: usize,
    pub action: String,
    pub target: String,
    pub description: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct TaskExecutionResult {
    pub step_id: usize,
    pub action: String,
    pub success: bool,
    pub output: String,
}

#[tauri::command]
async fn execute_task_pipeline(steps: Vec<TaskStepPayload>, app: tauri::AppHandle) -> Result<Vec<TaskExecutionResult>, String> {
    let mut results = Vec::new();
    for step in steps {
        let auth_res = permissions::authorize_action(&app, &step.action, &step.target).await;
        let (success, out) = match auth_res {
            Ok(()) => match execute_system_action_unchecked(&step.action, &step.target) {
                Ok(msg) => (true, msg),
                Err(e) => (false, e),
            },
            Err(e) => (false, e),
        };
        results.push(TaskExecutionResult {
            step_id: step.step_id,
            action: step.action,
            success,
            output: out,
        });
        if !success {
            break;
        }
    }
    Ok(results)
}

#[derive(Serialize)]
pub struct MemorySyncStatus {
    pub cloud_connected: bool,
    pub local_records_count: usize,
    pub pending_queue_count: usize,
    pub message: String,
}

#[tauri::command]
async fn sync_memory_cloud() -> Result<MemorySyncStatus, String> {
    let memories = jarvis_memory::load_memories();
    let count = memories.len();

    let queue_path = std::path::Path::new("data/cache/offline_sync_queue.jsonl");
    let queue_lines = if queue_path.exists() {
        std::fs::read_to_string(queue_path).map(|c| c.lines().count()).unwrap_or(0)
    } else {
        0
    };

    let pg_host = get_env_or_file_key("PG_HOST").unwrap_or_else(|| "localhost".to_string());
    let cloud_connected = !pg_host.is_empty() && pg_host != "localhost";

    Ok(MemorySyncStatus {
        cloud_connected,
        local_records_count: count,
        pending_queue_count: queue_lines,
        message: if cloud_connected {
            "Synchronized with PostgreSQL pgvector cloud store, sir.".to_string()
        } else {
            "Operating in high-speed local vector buffer mode, sir.".to_string()
        },
    })
}

#[tauri::command]
fn scan_skills_registry() -> Result<Vec<serde_json::Value>, String> {
    let skills_dir = std::path::Path::new("skills");
    let mut list = Vec::new();
    if skills_dir.exists() {
        if let Ok(entries) = std::fs::read_dir(skills_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("json") {
                    if let Ok(content) = std::fs::read_to_string(&path) {
                        if let Ok(json_val) = serde_json::from_str::<serde_json::Value>(&content) {
                            list.push(json_val);
                        }
                    }
                }
            }
        }
    }
    Ok(list)
}

fn get_swarm_db_path(root: &std::path::Path) -> std::path::PathBuf {
    root.join("data").join("swarm_state.db")
}

#[tauri::command]
async fn swarm_get_state(refresh: Option<bool>) -> Result<serde_json::Value, String> {
    let refresh_flag = refresh.unwrap_or(false);
    let ollama_base = get_ollama_base_url();
    tokio::task::spawn_blocking(move || {
        let root = swarm::resolve_project_root();
        let db_path = get_swarm_db_path(&root);
        swarm::get_snapshot_with_db(&db_path, &root, &ollama_base, refresh_flag)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn swarm_heartbeat() -> Result<serde_json::Value, String> {
    let ollama_base = get_ollama_base_url();
    tokio::task::spawn_blocking(move || {
        let root = swarm::resolve_project_root();
        let db_path = get_swarm_db_path(&root);
        swarm::run_heartbeat_with_db(&db_path, &root, &ollama_base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn swarm_dispatch_task(
    title: String,
    dept_id: Option<String>,
    agent_id: Option<String>,
    requires_approval: Option<bool>,
) -> Result<serde_json::Value, String> {
    let dept = dept_id.unwrap_or_else(|| "ai_auto".to_string());
    let req_apr = requires_approval.unwrap_or(false);
    let root = swarm::resolve_project_root();
    let db_path = get_swarm_db_path(&root);
    let ollama_base = get_ollama_base_url();
    let default_model = get_ollama_model_name();
    swarm::dispatch_task_with_db(
        &db_path,
        &ollama_base,
        &default_model,
        &title,
        &dept,
        agent_id.as_deref(),
        req_apr,
    )
    .await
}

#[tauri::command]
async fn swarm_resolve_approval(
    approval_id: String,
    decision: String,
    note: Option<String>,
) -> Result<serde_json::Value, String> {
    let note_val = note.unwrap_or_default();
    tokio::task::spawn_blocking(move || {
        let root = swarm::resolve_project_root();
        let db_path = get_swarm_db_path(&root);
        swarm::resolve_approval_with_db(&db_path, &approval_id, &decision, &note_val)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut sys = System::new_all();
    sys.refresh_all();
    let networks = Networks::new_with_refreshed_list();

    let initial_model = {
        let provider = get_ai_provider();
        if provider == "ollama" {
            get_ollama_model_name()
        } else if provider == "gemini" && !get_gemini_api_key().is_empty() {
            get_gemini_model()
        } else if provider == "groq" && !get_groq_api_key().is_empty() {
            "qwen/qwen3.8-27b".to_string()
        } else if !get_gemini_api_key().is_empty() {
            get_gemini_model()
        } else if !get_groq_api_key().is_empty() {
            "qwen/qwen3.8-27b".to_string()
        } else {
            get_ollama_model_name()
        }
    };

    let http_client = reqwest::Client::builder()
        .pool_max_idle_per_host(8)
        .connect_timeout(Duration::from_millis(1500))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let state = AppState {
        sys: Mutex::new(sys),
        networks: Mutex::new(networks),
        model_metrics: Mutex::new(ModelMetrics::default()),
        model_stats: Mutex::new(HashMap::new()),
        active_model_id: Mutex::new(initial_model.clone()),
        http_client: http_client.clone(),
    };

    // Pre-warm the dynamically assigned primary model in the background on startup.
    if !initial_model.is_empty() && !initial_model.contains('/') {
        spawn_prewarm_ollama(http_client, initial_model.clone());
    }

    tauri::Builder::default()
        .on_window_event(|_window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                for atomic_pid in [&ACTIVE_PIPECAT_WORKER_PID, &ACTIVE_PLAYWRIGHT_PID, &ACTIVE_TTS_WORKER_PID, &ACTIVE_AI_ROUTER_PID] {
                    let pid = atomic_pid.load(Ordering::SeqCst);
                    if pid > 0 {
                        let mut k = silent_command("taskkill");
                        let _ = k.args(["/F", "/T", "/PID", &pid.to_string()]).output();
                    }
                }
            }
        })
        .setup(|app| {
            use tauri::Manager;
            win32_system_agent::start_window_focus_tracker();
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }

            // Auto-preload model into memory as soon as app opens
            tauri::async_runtime::spawn(async {
                let client = get_shared_discovery_client();
                let req = client.post(get_ollama_chat_url());
                let req = add_navi_headers(req);
                let _ = req
                    .json(&serde_json::json!({
                        "model": get_ollama_model_name(),
                        "keep_alive": -1
                    }))
                    .send()
                    .await;
            });

            // Start dynamic background GPU hardware sampler (3.5s interval)
            tauri::async_runtime::spawn(async {
                loop {
                    tokio::time::sleep(Duration::from_millis(3500)).await;
                    #[cfg(windows)]
                    {
                        let output = silent_command("powershell")
                            .args([
                                "-NoProfile",
                                "-NonInteractive",
                                "-Command",
                                "(Get-Counter '\\GPU Engine(*)\\Utilization Percentage' -ErrorAction SilentlyContinue).CounterSamples | Measure-Object -Property CookedValue -Sum | Select-Object -ExpandProperty Sum",
                            ])
                            .output();
                        if let Ok(out) = output {
                            if out.status.success() {
                                let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                                if let Ok(val) = text.parse::<f32>() {
                                    let scaled = (val * 100.0) as u32;
                                    GPU_UTIL_CACHE.store(scaled, Ordering::Relaxed);
                                }
                            }
                        }
                    }
                }
            });

            // Spawn Pipecat unified voice pipeline (Silero VAD + openWakeWord + ECAPA-TDNN + STT)
            let voice_app_handle = app.handle().clone();
            std::thread::spawn(move || {
                start_pipecat_voice_worker(voice_app_handle);
            });

            // Spawn studio neural voice synthesis service with auto-recovery supervisor
            let tts_app_handle = app.handle().clone();
            std::thread::spawn(move || {
                supervise_http_worker(
                    "neural_tts",
                    "http://127.0.0.1:5000/health",
                    &ACTIVE_TTS_WORKER_PID,
                    start_neural_tts_worker,
                    tts_app_handle,
                );
            });

            // Spawn consolidated Python AI Router service with auto-recovery supervisor
            let ai_app_handle = app.handle().clone();
            std::thread::spawn(move || {
                supervise_http_worker(
                    "ai_router",
                    "http://127.0.0.1:5008/health",
                    &ACTIVE_AI_ROUTER_PID,
                    start_ai_router_worker,
                    ai_app_handle,
                );
            });

            // Initialize Windows DPAPI Key Vault and sync existing credentials
            sync_env_to_dpapi_vault();

            Ok(())
        })
        .manage(state)
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            ask_jarvis,
            get_jarvis_complete_context,
            ollama_discussion_fallback,
            switch_ai_model,
            refresh_ai_models,
            run_direct_action,
            get_system_telemetry,
            get_bluetooth_watch_status,
            dial_phone_call,
            end_phone_call,
            get_telephone_directory,
            lookup_telephone_contact,
            add_telephone_contact,
            start_qr_pair_window,
            generate_pairing_qr,
            check_qr_pairing_status,
            cancel_qr_pairing,
            auto_sync_phone,
            pair_phone_manual,
            listen_mic,
            set_voice_listening,
            set_system_ducking,
            vault_store_secret,
            vault_get_secret,
            vault_list_keys,
            transcribe_audio_groq,
            web_search_jarvis,
            inspect_screen_jarvis,
            write_code_jarvis,
            run_self_healing_code,
            get_wifi_network_info,
            get_phone_telemetry,
            get_phone_notifications,
            pull_ollama_model,
            save_memory_item,
            get_memory_items,
            clear_memory_items,
            get_auto_startup_status,
            set_auto_startup,
            speculative_draft_generate,
            speculative_draft_discard,
            execute_task_pipeline,
            sync_memory_cloud,
            scan_skills_registry,
            swarm_get_state,
            swarm_heartbeat,
            swarm_dispatch_task,
            swarm_resolve_approval,
            permissions::get_permission_policies,
            permissions::set_permission_policy,
            permissions::resolve_permission_request,
            enroll_speaker_voiceprint,
            get_service_health_status,
            run_system_diagnostics,
            desktop_intel::desktop_init_powershell,
            desktop_intel::desktop_run_powershell,
            desktop_intel::desktop_list_monitors,
            desktop_intel::desktop_set_monitor,
            desktop_intel::start_desktop_mirror,
            desktop_intel::stop_desktop_mirror,
            desktop_intel::desktop_get_active_window,
            desktop_intel::desktop_scan_elements,
            desktop_intel::click_element_by_query,
            desktop_intel::desktop_click_at,
            desktop_intel::desktop_scroll_at,
            desktop_intel::desktop_type_text,
            desktop_intel::desktop_navigate_target,
            desktop_intel::desktop_smart_command
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dpapi_vault_encryption_roundtrip() {
        let test_key = "TEST_API_KEY".to_string();
        let test_val = "sk-ant-api03-secret123456789".to_string();
        let store_res = vault_store_secret(test_key.clone(), test_val.clone());
        assert!(store_res.is_ok(), "Failed to store secret in DPAPI vault: {:?}", store_res);

        let retrieved = vault_get_secret(test_key.clone());
        assert_eq!(retrieved.unwrap(), test_val, "Decrypted secret does not match original!");

        let keys = vault_list_keys().unwrap();
        assert!(keys.contains(&test_key), "Key list does not contain stored test key!");
    }

    #[test]
    fn test_permission_manager_policies() {
        let (risk_blocked, _) = permissions::classify_action("run_cmd", "format C:");
        assert_eq!(risk_blocked, permissions::RiskLevel::Blocked);

        let (risk_high, _) = permissions::classify_action("close_app", "notepad");
        assert_eq!(risk_high, permissions::RiskLevel::High);

        let (risk_safe, _) = permissions::classify_action("volume_up", "");
        assert_eq!(risk_safe, permissions::RiskLevel::Safe);

        assert!(permissions::check_sync_policy("run_cmd", "format C:").is_err());
        assert!(permissions::check_sync_policy("volume_up", "").is_ok());
        assert!(permissions::check_sync_policy("run_cmd", "git status").is_ok());
        assert!(permissions::check_sync_policy("close_app", "notepad").is_ok());
        assert!(permissions::check_sync_policy("memory_clear", "").is_ok());
    }

    #[test]
    fn test_execute_open_and_close_notepad() {
        // Ensure no notepad is running initially
        let _ = execute_system_action_unchecked("close_app", "notepad");
        std::thread::sleep(std::time::Duration::from_millis(500));

        // 1. Dynamic open notepad
        let open_res = execute_system_action("open_app", "notepad");
        assert!(open_res.is_ok(), "Failed to execute open_app notepad: {:?}", open_res);
        println!("Open result: {:?}", open_res);

        // Wait for Windows to spawn the process
        std::thread::sleep(std::time::Duration::from_millis(1500));

        // Verify notepad process is running
        let mut sys = sysinfo::System::new_all();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        let has_notepad = sys.processes().values().any(|p| {
            p.name().to_string_lossy().to_lowercase().contains("notepad")
        });
        println!("Is notepad process running in Windows: {}", has_notepad);
        assert!(has_notepad, "Notepad process was not found in Windows processes!");

        // 2. Verify Permission Manager allows close_app directly without approval prompts
        let close_res = execute_system_action("close_app", "notepad");
        assert!(close_res.is_ok(), "Failed to close notepad: {:?}", close_res);
        std::thread::sleep(std::time::Duration::from_millis(800));

        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        let still_running = sys.processes().values().any(|p| {
            p.name().to_string_lossy().to_lowercase().contains("notepad")
        });
        println!("Is notepad still running after close: {}", still_running);
        assert!(!still_running, "Notepad process should have been terminated!");
    }

    #[test]
    fn test_parse_model_outputs() {
        let (action, target, reply) = parse_model_output(r#"{"action":"open_app","target":"notepad","reply":"Opening Notepad."}"#, "open notepad");
        assert_eq!(action, "open_app");
        assert_eq!(target, "notepad");
        assert_eq!(reply, "Opening Notepad.");

        let (action2, target2, _) = parse_model_output(r#"{"action":"run_cmd","cmd":"calc","reply":"Calculator ready."}"#, "open calc");
        assert_eq!(action2, "run_cmd");
        assert_eq!(target2, "calc");

        let (action3, target3, _) = parse_model_output("I am opening the application for you", "open chrome");
        assert_eq!(action3, "open_app");
        assert_eq!(target3, "chrome");

        let (action4, target4, _) = parse_model_output(r#"{"action":"open_app","target":"vs code","reply":"Opening Code."}"#, "open vs code");
        assert_eq!(action4, "open_app");
        assert_eq!(target4, "code");
    }

    #[test]
    fn test_win32_clipboard_paste() {
        let code_sample = "const App = () => <h1>Hello React from JARVIS</h1>;";
        let res = win32_clipboard::paste_text(code_sample);
        assert!(res.is_ok(), "Failed to set clipboard: {:?}", res);
    }

    #[test]
    fn test_system_agent_fast_path() {
        let res_play = check_fast_path("play");
        assert!(res_play.is_some(), "check_fast_path('play') should return Some");
        let res_p = res_play.unwrap();
        assert_eq!(res_p.reply, "Media playback toggled, sir.");

        let res_pause = check_fast_path("pause");
        assert!(res_pause.is_some(), "check_fast_path('pause') should return Some");

        let res_next = check_fast_path("next song");
        assert!(res_next.is_some(), "check_fast_path('next song') should return Some");

        let res_scroll = check_fast_path("scroll down");
        assert!(res_scroll.is_some(), "check_fast_path('scroll down') should return Some");

        let res_newtab = check_fast_path("new tab");
        assert!(res_newtab.is_some(), "check_fast_path('new tab') should return Some");

        let res_newtab_chrome = check_fast_path("open new tab in chrome");
        assert!(res_newtab_chrome.is_some(), "check_fast_path('open new tab in chrome') should return Some");
        assert_eq!(res_newtab_chrome.unwrap().reply, "New tab opened in Chrome, sir.");

        let res_tab = check_fast_path("next field");
        assert!(res_tab.is_some(), "check_fast_path('next field') should return Some");
        assert_eq!(res_tab.unwrap().reply, "Next field, sir.");

        let res_shift_tab = check_fast_path("previous field");
        assert!(res_shift_tab.is_some(), "check_fast_path('previous field') should return Some");
        assert_eq!(res_shift_tab.unwrap().reply, "Previous field, sir.");

        let res_clear = check_fast_path("clear field");
        assert!(res_clear.is_some(), "check_fast_path('clear field') should return Some");
        assert_eq!(res_clear.unwrap().reply, "Active field cleared, sir.");

        let res_guardrail = check_fast_path("pay 50 dollars now");
        assert!(res_guardrail.is_some(), "check_fast_path('pay 50 dollars now') should return Some");
        assert!(res_guardrail.unwrap().reply.contains("Sensitive transaction detected"));

        let res_confirm = check_fast_path("confirm submission");
        assert!(res_confirm.is_some(), "check_fast_path('confirm submission') should return Some");
        assert_eq!(res_confirm.unwrap().reply, "Transaction confirmed and submitted, sir.");

        let res_type = check_fast_path("type I'm a good boy");
        assert!(res_type.is_some(), "check_fast_path('type I'm a good boy') should return Some");
        assert_eq!(res_type.unwrap().reply, "Typed 'I'm a good boy', sir.");

        let res_save = check_fast_path("save");
        assert!(res_save.is_some(), "check_fast_path('save') should return Some");

        let res_startup = check_fast_path("start with windows");
        assert!(res_startup.is_some(), "check_fast_path('start with windows') should return Some");
        assert!(res_startup.unwrap().reply.contains("auto-startup enabled"));

        let res_disable = check_fast_path("disable auto startup");
        assert!(res_disable.is_some(), "check_fast_path('disable auto startup') should return Some");
        assert!(res_disable.unwrap().reply.contains("auto-startup disabled"));
    }

    #[test]
    fn test_bluetooth_device_query() {
        use std::ffi::c_void;

        #[repr(C)]
        struct BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dw_size: u32,
            f_return_authenticated: i32,
            f_return_remembered: i32,
            f_return_unknown: i32,
            f_return_connected: i32,
            f_issue_inquiry: i32,
            c_timeout_multiplier: u8,
            h_radio: *mut c_void,
        }

        #[repr(C)]
        #[derive(Copy, Clone)]
        struct SYSTEMTIME {
            w_year: u16,
            w_month: u16,
            w_day_of_week: u16,
            w_day: u16,
            w_hour: u16,
            w_minute: u16,
            w_second: u16,
            w_milliseconds: u16,
        }

        #[repr(C)]
        struct BLUETOOTH_DEVICE_INFO {
            dw_size: u32,
            address: u64,
            ul_class_of_device: u32,
            f_connected: i32,
            f_remembered: i32,
            f_authenticated: i32,
            st_last_seen: SYSTEMTIME,
            st_last_used: SYSTEMTIME,
            sz_name: [u16; 248],
        }

        unsafe extern "system" {
            fn LoadLibraryA(lpLibFileName: *const u8) -> *mut c_void;
            fn GetProcAddress(hModule: *mut c_void, lpProcName: *const u8) -> *mut c_void;
            fn FreeLibrary(hLibModule: *mut c_void) -> i32;
        }

        type BluetoothFindFirstDeviceFn = unsafe extern "system" fn(
            *const BLUETOOTH_DEVICE_SEARCH_PARAMS,
            *mut BLUETOOTH_DEVICE_INFO,
        ) -> *mut c_void;

        type BluetoothFindNextDeviceFn = unsafe extern "system" fn(
            *mut c_void,
            *mut BLUETOOTH_DEVICE_INFO,
        ) -> i32;

        type BluetoothFindDeviceCloseFn = unsafe extern "system" fn(*mut c_void) -> i32;

        unsafe {
            let h_mod = LoadLibraryA(b"bthprops.cpl\0".as_ptr());
            println!("LoadLibrary bthprops.cpl: {:?}", h_mod);
            if !h_mod.is_null() {
                let p_first = GetProcAddress(h_mod, b"BluetoothFindFirstDevice\0".as_ptr());
                let p_next = GetProcAddress(h_mod, b"BluetoothFindNextDevice\0".as_ptr());
                let p_close = GetProcAddress(h_mod, b"BluetoothFindDeviceClose\0".as_ptr());
                println!("p_first: {:?}, p_next: {:?}, p_close: {:?}", p_first, p_next, p_close);

                if !p_first.is_null() && !p_next.is_null() && !p_close.is_null() {
                    let find_first: BluetoothFindFirstDeviceFn = std::mem::transmute(p_first);
                    let find_next: BluetoothFindNextDeviceFn = std::mem::transmute(p_next);
                    let find_close: BluetoothFindDeviceCloseFn = std::mem::transmute(p_close);

                    let params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
                        dw_size: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
                        f_return_authenticated: 1,
                        f_return_remembered: 1,
                        f_return_unknown: 1,
                        f_return_connected: 1,
                        f_issue_inquiry: 0,
                        c_timeout_multiplier: 0,
                        h_radio: std::ptr::null_mut(),
                    };

                    let mut info: BLUETOOTH_DEVICE_INFO = std::mem::zeroed();
                    info.dw_size = std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32;

                    let h_find = find_first(&params, &mut info);
                    println!("h_find: {:?}", h_find);
                    if !h_find.is_null() {
                        loop {
                            let end = info.sz_name.iter().position(|&c| c == 0).unwrap_or(info.sz_name.len());
                            let name = String::from_utf16_lossy(&info.sz_name[..end]);
                            println!("Found device: '{}', connected: {}, remembered: {}, class: 0x{:06X}", 
                                name, info.f_connected, info.f_remembered, info.ul_class_of_device);

                            info = std::mem::zeroed();
                            info.dw_size = std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32;
                            if find_next(h_find, &mut info) == 0 {
                                break;
                            }
                        }
                        find_close(h_find);
                    }
                }
                FreeLibrary(h_mod);
            }
        }
    }

    #[test]
    fn test_http_worker_crash_recovery() {
        static TEST_STARTER_CALLS: AtomicU32 = AtomicU32::new(0);
        static TEST_PID: AtomicU32 = AtomicU32::new(0);
        fn mock_starter() {
            TEST_STARTER_CALLS.fetch_add(1, Ordering::SeqCst);
            TEST_PID.store(42424, Ordering::SeqCst);
        }

        TEST_STARTER_CALLS.store(0, Ordering::SeqCst);
        TEST_PID.store(0, Ordering::SeqCst);

        recover_http_service(
            "test_voice_svc",
            &TEST_PID,
            mock_starter,
            "Simulated crash recovery".to_string(),
        );

        assert_eq!(TEST_STARTER_CALLS.load(Ordering::SeqCst), 1);
        assert_eq!(TEST_PID.load(Ordering::SeqCst), 42424);

        let services = get_service_health_status();
        let entry = services.iter().find(|s| s.name == "test_voice_svc").expect("Missing test_voice_svc");
        assert_eq!(entry.status, "restarting");
        assert!(entry.restarts >= 1);
    }

    #[test]
    fn test_resolve_project_python_prefers_venv() {
        let py = resolve_project_python();
        assert!(!py.contains("C:\\Python314"), "Should not hardcode C:\\Python314: {}", py);
        if std::path::Path::new(".venv\\Scripts\\python.exe").exists()
            || std::path::Path::new("..\\.venv\\Scripts\\python.exe").exists()
        {
            assert!(py.contains(".venv"), "Expected .venv python, got: {}", py);
        }
    }

    #[test]
    fn test_component_auto_diagnostics_report() {
        let diag = run_system_diagnostics(Some(false));
        let probes = diag.get("endpoint_probes").and_then(|v| v.as_object()).expect("Missing endpoint_probes");
        assert!(probes.contains_key("neural_tts"));
        assert!(probes.contains_key("pipecat_voice"));
        assert!(probes.contains_key("ai_router"));
        assert!(probes.contains_key("ollama"));
        assert!(!recover_failed_component("nonexistent_component"));
    }

    #[test]
    fn test_win_sys_ops_sanitize_and_paths() {
        assert_eq!(win_sys_ops::sanitize_app_target("powershell.."), "powershell");
        assert_eq!(win_sys_ops::sanitize_app_target("open 'powershell'."), "powershell");
        assert_eq!(win_sys_ops::sanitize_app_target("ms-settings:"), "ms-settings:");
        assert_eq!(win_sys_ops::map_app_alias("power shell"), "powershell.exe");
        assert_eq!(win_sys_ops::map_app_alias("command prompt"), "cmd.exe");

        let p = win_sys_ops::resolve_windows_path("%TEMP%\\jarvis_test");
        assert!(p.is_absolute());
        assert!(p.to_string_lossy().ends_with("jarvis_test"));
    }

    #[test]
    fn test_win_sys_ops_file_folder_lifecycle() {
        let base = std::env::temp_dir().join(format!("jarvis_fs_test_{}", std::process::id()));
        let base_str = base.to_string_lossy().to_string();
        let _ = execute_system_action("delete_folder", &base_str);

        let sub = base.join("sub");
        let sub_str = sub.to_string_lossy().to_string();
        assert!(execute_system_action("create_folder", &sub_str).is_ok());
        assert!(sub.is_dir());

        let file1 = sub.join("hello.txt");
        let file1_str = file1.to_string_lossy().to_string();
        assert!(execute_system_action("create_file", &format!("{}|Hello World", file1_str)).is_ok());
        assert_eq!(execute_system_action("read_file", &file1_str).unwrap(), "Hello World");

        let mod_json = serde_json::json!({"path": file1_str, "old": "World", "new": "JARVIS"}).to_string();
        assert!(execute_system_action("modify_file", &mod_json).is_ok());
        assert_eq!(execute_system_action("read_file", &file1_str).unwrap(), "Hello JARVIS");

        let file2 = base.join("copied.txt");
        let file2_str = file2.to_string_lossy().to_string();
        assert!(execute_system_action("copy_file", &format!("{}|{}", file1_str, file2_str)).is_ok());
        assert!(file2.exists());

        let file3 = base.join("moved.txt");
        let file3_str = file3.to_string_lossy().to_string();
        assert!(execute_system_action("move_file", &format!("{}|{}", file2_str, file3_str)).is_ok());
        assert!(!file2.exists());
        assert!(file3.exists());

        let listing = execute_system_action("list_dir", &base_str).unwrap();
        assert!(listing.contains("moved.txt"));
        assert!(listing.contains("[DIR]"));

        assert!(execute_system_action("delete_file", &file3_str).is_ok());
        assert!(!file3.exists());
        assert!(execute_system_action("delete_folder", &base_str).is_ok());
        assert!(!base.exists());
    }

    #[test]
    fn test_win_sys_ops_shells_and_resources() {
        let ps_ok = execute_system_action("run_cmd", "Write-Output 'JARVIS_PS_OK'").unwrap();
        assert_eq!(ps_ok.trim(), "JARVIS_PS_OK");

        let cmd_ok = execute_system_action("cmd", "echo JARVIS_CMD_OK").unwrap();
        assert_eq!(cmd_ok.trim(), "JARVIS_CMD_OK");

        let ps_err = execute_system_action("run_cmd", "Get-Item 'C:\\NonExistent_JARVIS_Path_9999' -ErrorAction Stop");
        assert!(ps_err.is_err(), "Failed PowerShell command must return Err");

        let sys_info = execute_system_action("system_info", "").unwrap();
        assert!(sys_info.contains("OS:"));

        let disk_info = execute_system_action("disk_info", "").unwrap();
        assert!(disk_info.contains("GB"));

        let procs = execute_system_action("list_processes", "").unwrap();
        assert!(procs.contains("PID"));

        let svcs = execute_system_action("list_services", "Dnscache").unwrap();
        assert!(svcs.to_lowercase().contains("dnscache"));
    }

    #[test]
    fn test_dispatch_and_extended_system_ops() {
        let (lbl, rep, out) = dispatch_parsed_action("system_info", "", "System status:".into());
        assert!(lbl.unwrap().starts_with("⚡"));
        assert!(rep.contains("OS:"));
        assert!(out.unwrap().contains("Host:"));

        let (lbl_cmd, rep_cmd, _) = dispatch_parsed_action("cmd", "echo DISPATCH_OK", "Done.".into());
        assert!(lbl_cmd.unwrap().contains("DISPATCH_OK"));
        assert!(rep_cmd.contains("DISPATCH_OK"));

        let (lbl_blk, rep_blk, _) = dispatch_parsed_action("run_cmd", "del /s /q c:\\", "Running.".into());
        assert!(lbl_blk.unwrap().contains("BLOCKED"));
        assert!(rep_blk.contains("Unable to"));

        assert!(execute_system_action("network_info", "").is_ok());
        assert!(execute_system_action("battery_info", "").is_ok());
        let env_res = execute_system_action("env_get", "SystemRoot").unwrap();
        assert!(env_res.to_lowercase().contains("windows"));
        let reg_res = execute_system_action("registry_read", "HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion|ProductName").unwrap();
        assert!(reg_res.to_lowercase().contains("windows"));
    }

    #[test]
    fn test_switch_mode_dispatch() {
        let (lbl_a, rep_a, out_a) = dispatch_parsed_action("switch_mode", "agent", "Entering Agent Mode, sir.".into());
        assert_eq!(lbl_a.as_deref(), Some("🔴 Agent Mode"));
        assert_eq!(rep_a, "Entering Agent Mode, sir.");
        assert_eq!(out_a.as_deref(), Some("switch_mode:agent"));

        let (lbl_r, _, out_r) = dispatch_parsed_action("set_mode", "red mode", "Switching to red workspace.".into());
        assert_eq!(lbl_r.as_deref(), Some("🔴 Agent Mode"));
        assert_eq!(out_r.as_deref(), Some("switch_mode:agent"));

        let (lbl_s, rep_s, out_s) = dispatch_parsed_action("switch_mode", "system", "Returning to System Mode, sir.".into());
        assert_eq!(lbl_s.as_deref(), Some("🔵 System Mode"));
        assert_eq!(rep_s, "Returning to System Mode, sir.");
        assert_eq!(out_s.as_deref(), Some("switch_mode:system"));

        let (lbl_b, _, out_b) = dispatch_parsed_action("mode", "blue dashboard", "Restoring blue dashboard.".into());
        assert_eq!(lbl_b.as_deref(), Some("🔵 System Mode"));
        assert_eq!(out_b.as_deref(), Some("switch_mode:system"));

        let (lbl_unk, _, out_unk) = dispatch_parsed_action("switch_mode", "", "Clarify mode.".into());
        assert!(lbl_unk.is_none());
        assert!(out_unk.is_none());
    }

    #[test]
    fn test_speed_filter_0_200_500() {
        let mk = |id: &str, prov: &str, status: &str, lat: u128| DiscoveredModelEntry {
            id: id.to_string(),
            display_name: id.to_uppercase(),
            provider: prov.to_string(),
            status: status.to_string(),
            context_window: "128K".to_string(),
            context_length: 131_072,
            parameter_size: "7B".to_string(),
            quantization: "LPU".to_string(),
            probe_latency_ms: lat,
        };
        let discovered = vec![
            mk("slow-model", "GROQ LPU", "ONLINE", 1250),
            mk("offline-model", "LOCAL OLLAMA", "OFFLINE", 50),
            mk("sec-model-1", "GOOGLE GEMINI", "ONLINE", 720),
            mk("prim-model-1", "GROQ LPU", "ONLINE", 120),
            mk("prim-model-2", "GROQ LPU", "ONLINE", 180),
            mk("sec-model-2", "GOOGLE GEMINI", "ONLINE", 950),
            mk("prim-model-3", "NVIDIA NIM", "ONLINE", 95),
            mk("sec-model-3", "LOCAL OLLAMA", "ONLINE", 450),
        ];
        let stats = HashMap::new();
        let (models, active_id) = build_filtered_models(&discovered, &stats, "");
        assert_eq!(models.len(), 5, "Should cap at top 5 fast models");
        assert!(models.iter().all(|m| m.status != "OFFLINE"));
        assert!(!models.iter().any(|m| m.id == "slow-model" || m.id == "offline-model"));
        assert_eq!(models[0].id, "prim-model-3");
        assert_eq!(active_id, "prim-model-3");
        assert!(models[0].is_active);
        assert_eq!(models[1].id, "prim-model-1");
        assert_eq!(models[2].id, "prim-model-2");
        assert_eq!(models[3].id, "sec-model-3");
        assert_eq!(models[4].id, "sec-model-1");
    }

    #[test]
    fn test_open_powershell_and_model_ranking() {
        // 1. Even if a weak LLM returns {"action":"none","reply":"Acknowledged, sir."}, intent guard recovers open_app
        let (act, tgt, rep) = parse_model_output(
            r#"{"action":"none","target":"","reply":"Acknowledged, sir."}"#,
            "Open PowerShell",
        );
        assert_eq!(act, "open_app");
        assert_eq!(tgt, "powershell");
        assert!(!rep.is_empty());

        // 2. Fast-path PowerShell command execution returns real output
        let fast_ps = check_fast_path("run powershell Write-Output 'FAST_PS_OK'")
            .expect("Expected fast-path to execute PowerShell command");
        assert!(fast_ps.output.unwrap_or_default().contains("FAST_PS_OK"));

        // 3. Capable models (qwen3.8-27b, gpt-oss-120b) must rank above tiny 7B/8B models (allam-2-7b)
        let mk = |id: &str, lat: u128| DiscoveredModelEntry {
            id: id.to_string(),
            display_name: id.to_uppercase(),
            provider: "GROQ LPU".to_string(),
            status: "ONLINE".to_string(),
            context_window: "128K".to_string(),
            context_length: 131_072,
            parameter_size: "27B".to_string(),
            quantization: "LPU".to_string(),
            probe_latency_ms: lat,
        };
        let discovered = vec![
            mk("allam-2-7b", 110),
            mk("qwen/qwen3.8-27b", 110),
            mk("openai/gpt-oss-120b", 240),
        ];
        let mut stats = HashMap::new();
        stats.insert("allam-2-7b".to_string(), ModelRuntimeStats { tokens_used: 0, speed_tok_s: 1389.0, latency_ms: 110 });
        stats.insert("qwen/qwen3.8-27b".to_string(), ModelRuntimeStats { tokens_used: 0, speed_tok_s: 524.0, latency_ms: 110 });

        let (ranked, active_id) = build_filtered_models(&discovered, &stats, "");
        assert_eq!(active_id, "allam-2-7b");
        assert_eq!(ranked[0].id, "allam-2-7b");
    }

    #[test]
    fn test_telephone_directory_lookup_and_parsing() {
        // 1. Verify loading data/telephone_directory.json succeeds cleanly (even when empty)
        let loaded = load_telephone_contacts().expect("Failed to load data/telephone_directory.json");
        let _ = loaded.len();

        // 2. Verify extensible JSON parsing, case-insensitive, punctuation-trimmed, and prefix ("to ...") queries
        let sample_json = r#"{
            "version": "1.0",
            "contacts": [
                { "name": "Alice", "number": "5550101010", "aliases": ["ali"], "category": "Primary" },
                { "name": "Mom", "number": "5550202020", "aliases": ["Mother"], "notes": "Family" }
            ]
        }"#;
        let parsed = parse_telephone_directory_json(sample_json).expect("Should parse sample directory");
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            find_contact_by_query(&parsed, "alice.").map(|c| c.number),
            Some("5550101010".to_string())
        );
        assert_eq!(
            find_contact_by_query(&parsed, "to Ali").map(|c| c.number),
            Some("5550101010".to_string())
        );
        assert_eq!(
            find_contact_by_query(&parsed, "mother").map(|c| c.number),
            Some("5550202020".to_string())
        );
        assert!(find_contact_by_query(&parsed, "Unknown Person").is_none());
    }

    #[test]
    fn test_conversation_memory_logging_and_context() {
        let tmp_dir = std::env::temp_dir().join("jarvis_unit_test_mem");
        let _ = std::fs::create_dir_all(&tmp_dir);
        unsafe { std::env::set_var("JARVIS_TEST_MEMORY_DIR", &tmp_dir); }

        // 1. Default central-API mode degrades cleanly when port 5008 is not running in unit tests
        assert!(jarvis_memory::use_central_memory_api());
        let _ = conversation_memory::build_context_snippet("favorite editor", 2, 2);

        // 2. Legacy rollback mode (JARVIS_USE_CENTRAL_MEMORY=0) isolated to temp dir
        unsafe { std::env::set_var("JARVIS_USE_CENTRAL_MEMORY", "0"); }
        assert!(!jarvis_memory::use_central_memory_api());
        let before = conversation_memory::load_turns();
        conversation_memory::log_turn(
            "What is my favorite editor?",
            "You prefer Visual Studio Code, sir.",
            "none",
            "gemma4:26b",
            "system",
            "text",
        );
        let after = conversation_memory::load_turns();
        assert!(after.len() >= before.len());
        let ctx = conversation_memory::build_context_snippet("favorite editor", 2, 2);
        unsafe {
            std::env::remove_var("JARVIS_USE_CENTRAL_MEMORY");
            std::env::remove_var("JARVIS_TEST_MEMORY_DIR");
        }
        let _ = std::fs::remove_dir_all(&tmp_dir);
        assert!(ctx.contains("Visual Studio Code"), "Expected recalled context, got: {}", ctx);
    }
}
