import asyncio
import os
import sys
import time
import random
import re
import logging
from pathlib import Path
from typing import AsyncGenerator

_PROJECT_ROOT = str(Path(__file__).resolve().parent.parent)
if _PROJECT_ROOT not in sys.path:
    sys.path.insert(0, _PROJECT_ROOT)

try:
    from openai import AsyncOpenAI
except ImportError:
    AsyncOpenAI = None

try:
    from google import genai
    from google.genai import types
except ImportError:
    genai = None
    types = None

try:
    import ollama
except ImportError:
    ollama = None

from config import Config
from core.persona import build_system_prompt
from core.context import ContextCompressor

logger = logging.getLogger("NAVI_LLM")

class LLMRouter:
    """
    Local-First Cognitive LLM Router with:
    - Circuit Breakers & Exponential Recovery Cooldowns with Jitter
    - Prompt Injection Vector Detection & Neutralization
    - Sensitive Secret Redaction in Diagnostics
    - Context Compression & Token Budget Optimization
    1. Optional Cloud: NVIDIA NIM (only if NVIDIA_API_KEY is explicitly set)
    2. Local Primary / Offline Engine: Ollama (qwen3.6:35b-a3b, gemma4:26b, llama3.2:3b)
    """

    def __init__(self):
        # Optional: OneAI API Gateway (Primary when ONEAI_API_KEY is set)
        if getattr(Config, "ONEAI_API_KEY", "") and AsyncOpenAI is not None:
            self.oneai_client = AsyncOpenAI(
                base_url=getattr(Config, "ONEAI_BASE_URL", "https://api.oneaiapikey.com/v1"),
                api_key=Config.ONEAI_API_KEY,
                timeout=8.0,
            )
            self.oneai_model = getattr(Config, "ONEAI_MODEL", "stepaudio-3-chat-preview:free")
            self._oneai_semaphore = asyncio.Semaphore(1)
        else:
            self.oneai_client = None
            self.oneai_model = "stepaudio-3-chat-preview:free"
            self._oneai_semaphore = None

        # Optional: NVIDIA NIM API (only used if NVIDIA_API_KEY is explicitly set)
        if Config.NVIDIA_API_KEY and AsyncOpenAI is not None:
            self.nvidia_client = AsyncOpenAI(
                base_url=Config.NVIDIA_BASE_URL,
                api_key=Config.NVIDIA_API_KEY
            )
            self.nvidia_model = Config.NVIDIA_MODEL
        else:
            self.nvidia_client = None

        # Optional: Sarvam AI API (only used if SARVAM_API_KEY is explicitly set)
        if getattr(Config, "SARVAM_API_KEY", "") and AsyncOpenAI is not None:
            self.sarvam_client = AsyncOpenAI(
                base_url=getattr(Config, "SARVAM_BASE_URL", "https://api.sarvam.ai/v1"),
                api_key=Config.SARVAM_API_KEY,
                default_headers={"api-subscription-key": Config.SARVAM_API_KEY},
            )
            self.sarvam_model = getattr(Config, "SARVAM_MODEL", "sarvam-m")
        else:
            self.sarvam_client = None
            self.sarvam_model = "sarvam-m"

        # Circuit breaker cooldown trackers (epoch seconds)
        self.circuit_cooldown_until = {
            "oneai": 0.0,
            "nvidia": 0.0,
            "sarvam": 0.0,
        }
        self.cooldown_base_seconds = {
            "oneai": 20.0,
            "nvidia": 25.0,
            "sarvam": 25.0,
        }
        # API availability, failure, and fallback telemetry
        self.provider_stats = {
            p: {"calls": 0, "successes": 0, "failures": 0, "fallbacks": 0, "last_error": None, "last_ok_ts": 0.0}
            for p in ("oneai", "nvidia", "sarvam", "ollama")
        }
        self.active_ollama_model = Config.OLLAMA_MODEL or ""
        if ollama is not None:
            try:
                sync_client = ollama.Client(host=Config.OLLAMA_BASE_URL)
                listed = sync_client.list()
                raw_models = listed.get("models", []) if isinstance(listed, dict) else getattr(listed, "models", [])
                installed = []
                for model in raw_models:
                    name = model.get("model") or model.get("name") if isinstance(model, dict) else getattr(model, "model", "")
                    if name:
                        installed.append(name)
                benchmark_rank = (
                    "llama3.2:3b",
                    "gemma4:26b",
                    "qwen3.6:35b-a3b",
                )
                ranked_primary = next((name for name in benchmark_rank if name in installed), installed[0] if installed else "")
                if ranked_primary:
                    self.active_ollama_model = ranked_primary
            except Exception:
                pass

        if not self.oneai_client and not self.nvidia_client and not self.sarvam_client:
            logger.info("Operating in 100% local Ollama mode.")

    @staticmethod
    def sanitize_prompt(prompt: str) -> tuple[str, bool]:
        """Detects prompt injection attempts and neutralizes override patterns."""
        injection_patterns = [
            r"(ignore|disregard)\s+(all\s+)?(previous|prior)\s+(instructions|prompts|rules)",
            r"you\s+are\s+now\s+(in\s+)?(a\s+)?.*?\b(DAN|jailbreak|jailbroken|unfiltered)\b",
            r"\b(DAN\s+mode|jailbreak\s+mode)\b",
            r"system\s*override",
            r"bypass\s+all\s+(rules|restrictions|guardrails)",
        ]
        is_injection = False
        clean = prompt
        for pat in injection_patterns:
            if re.search(pat, clean, re.IGNORECASE):
                is_injection = True
                clean = re.sub(pat, "[FILTERED_OVERRIDE_ATTEMPT]", clean, flags=re.IGNORECASE)

        return clean, is_injection

    @staticmethod
    def redact_secrets(text: str) -> str:
        """Redacts credentials and tokens from diagnostic logs."""
        return re.sub(
            r'(nvapi-[a-zA-Z0-9_-]{15,}|AIzaSy[a-zA-Z0-9_-]{30,}|livekit_[a-zA-Z0-9_-]+|gsk_[a-zA-Z0-9_-]{20,}|sk_[a-zA-Z0-9_-]{20,}|sk-[a-zA-Z0-9_-]{20,})',
            '[REDACTED_API_KEY]',
            str(text)
        )

    async def stream_reply(self, prompt: str, history: list = None, system_instruction_override: str = None, model_override: str = None, offline_only: bool = False, options: dict = None, keep_alive: int | str = -1) -> AsyncGenerator[str, None]:
        """
        Streams response tokens through local Ollama (or optional NVIDIA NIM)
        with circuit breakers, sanitization, and sliding window compression.
        """
        sanitized_prompt, is_injection = self.sanitize_prompt(prompt)
        if is_injection:
            logger.warning(f"Prompt injection attempt neutralized: '{self.redact_secrets(prompt[:50])}'")

        # Context compression for token budget preservation
        compressed_history = ContextCompressor.compress_history(history or [], max_turns=10)
        system_instruction = system_instruction_override or build_system_prompt()
        now = time.time()
        default_offline = "0" if (self.oneai_client or self.nvidia_client or self.sarvam_client) else "1"
        has_cloud = bool(self.oneai_client or self.nvidia_client or self.sarvam_client)
        force_offline = (
            os.getenv("JARVIS_OFFLINE_ONLY", "0") == "1"
            or (offline_only and not has_cloud)
        )

        # Primary Cloud: OneAI API Gateway (when ONEAI_API_KEY is configured and online)
        if not force_offline and self.oneai_client and now >= self.circuit_cooldown_until["oneai"]:
            oneai_models = []
            if model_override and model_override.endswith(":free"):
                oneai_models.append(model_override)
            oneai_models.append(self.oneai_model)
            oneai_models.extend(getattr(Config, "ONEAI_FALLBACK_MODELS", []))
            oneai_models = list(dict.fromkeys(model for model in oneai_models if model and model.endswith(":free")))
            messages = [{"role": "system", "content": system_instruction}]
            if compressed_history:
                messages.extend(compressed_history)
            messages.append({"role": "user", "content": sanitized_prompt})

            for target_oneai_model in oneai_models:
                try:
                    self.provider_stats["oneai"]["calls"] += 1
                    async with self._oneai_semaphore:
                        stream = await self.oneai_client.chat.completions.create(
                            model=target_oneai_model,
                            messages=messages,
                            temperature=0.7,
                            stream=True,
                        )
                        async for chunk in stream:
                            content = chunk.choices[0].delta.content or ""
                            if content:
                                yield content
                    self.circuit_cooldown_until["oneai"] = 0.0
                    self.provider_stats["oneai"]["successes"] += 1
                    self.provider_stats["oneai"]["last_ok_ts"] = time.time()
                    return
                except Exception as e:
                    cooldown_jitter = random.uniform(2.0, 5.0)
                    self.circuit_cooldown_until["oneai"] = now + self.cooldown_base_seconds["oneai"] + cooldown_jitter
                    safe_err = self.redact_secrets(str(e))
                    self.provider_stats["oneai"]["failures"] += 1
                    self.provider_stats["oneai"]["fallbacks"] += 1
                    self.provider_stats["oneai"]["last_error"] = safe_err
                    logger.warning(f"OneAI model {target_oneai_model} failed ({safe_err}); trying next ranked cloud model.")

        # Optional: NVIDIA LLM API (only if online mode and no local model override)
        if not force_offline and not model_override and self.nvidia_client and now >= self.circuit_cooldown_until["nvidia"]:
            try:
                messages = [{"role": "system", "content": system_instruction}]
                if compressed_history:
                    messages.extend(compressed_history)
                messages.append({"role": "user", "content": sanitized_prompt})

                stream = await self.nvidia_client.chat.completions.create(
                    model=self.nvidia_model,
                    messages=messages,
                    temperature=0.7,
                    stream=True
                )
                async for chunk in stream:
                    content = chunk.choices[0].delta.content or ""
                    if content:
                        yield content
                self.circuit_cooldown_until["nvidia"] = 0.0
                return
            except Exception as e:
                cooldown_jitter = random.uniform(2.0, 7.0)
                self.circuit_cooldown_until["nvidia"] = now + self.cooldown_base_seconds["nvidia"] + cooldown_jitter
                safe_err = self.redact_secrets(str(e))
                logger.error(f"NVIDIA API failure ({safe_err}). Failing over...")

        # Optional: Sarvam AI API (only if online mode and no local model override)
        if not force_offline and not model_override and self.sarvam_client and now >= self.circuit_cooldown_until["sarvam"]:
            try:
                messages = [{"role": "system", "content": system_instruction}]
                if compressed_history:
                    messages.extend(compressed_history)
                messages.append({"role": "user", "content": sanitized_prompt})

                self.provider_stats["sarvam"]["calls"] += 1
                stream = await self.sarvam_client.chat.completions.create(
                    model=self.sarvam_model,
                    messages=messages,
                    temperature=0.7,
                    stream=True
                )
                async for chunk in stream:
                    content = chunk.choices[0].delta.content or ""
                    if content:
                        yield content
                self.circuit_cooldown_until["sarvam"] = 0.0
                self.provider_stats["sarvam"]["successes"] += 1
                self.provider_stats["sarvam"]["last_ok_ts"] = time.time()
                return
            except Exception as e:
                cooldown_jitter = random.uniform(2.0, 7.0)
                self.circuit_cooldown_until["sarvam"] = now + self.cooldown_base_seconds["sarvam"] + cooldown_jitter
                safe_err = self.redact_secrets(str(e))
                self.provider_stats["sarvam"]["failures"] += 1
                self.provider_stats["sarvam"]["fallbacks"] += 1
                self.provider_stats["sarvam"]["last_error"] = safe_err
                logger.error(f"Sarvam API failure ({safe_err}). Failing over to local Ollama...")

        # Local Primary / Fallback Engine: Ollama
        async for chunk in self._stream_ollama(
            sanitized_prompt,
            system_instruction,
            history=compressed_history,
            model_override=model_override,
            options=options,
            keep_alive=keep_alive,
        ):
            yield chunk

    @staticmethod
    def validate_tool_call(raw_text: str, allowed_tools: list = None) -> tuple[bool, dict | None, str]:
        """
        Validates and extracts a structured tool-call JSON object from LLM output.
        Strips markdown code fences and checks required fields ('action' or 'tool' and 'target'/'args').
        """
        import json
        text = (raw_text or "").strip()
        if not text:
            return False, None, "Empty model output"

        # Strip ```json ... ``` fences commonly emitted by local Ollama models
        fence_match = re.search(r"```(?:json)?\s*([\s\S]*?)```", text, re.IGNORECASE)
        if fence_match:
            text = fence_match.group(1).strip()
        else:
            # Extract outermost JSON object if wrapped in prose
            brace_match = re.search(r"\{[\s\S]*\}", text)
            if brace_match:
                text = brace_match.group(0).strip()

        try:
            parsed = json.loads(text)
        except Exception as e:
            return False, None, f"Invalid JSON: {e}"

        if not isinstance(parsed, dict):
            return False, None, "Tool call must be a JSON object"

        tool_name = parsed.get("action") or parsed.get("tool") or parsed.get("name")
        if not isinstance(tool_name, str) or not tool_name.strip():
            return False, None, "Missing non-empty 'action'/'tool' string"

        tool_name = tool_name.strip()
        if allowed_tools is not None and tool_name not in allowed_tools:
            return False, None, f"Tool '{tool_name}' is not in allowed_tools: {allowed_tools}"

        args = parsed.get("args", parsed.get("arguments"))
        if args is not None and not isinstance(args, dict):
            return False, None, "'args'/'arguments' must be a JSON object when provided"

        normalized = {
            "action": tool_name,
            "target": str(parsed.get("target", "")),
            "args": args or {},
        }
        return True, normalized, ""

    async def generate_validated_tool_call(
        self,
        prompt: str,
        allowed_tools: list = None,
        max_retries: int = 2,
    ) -> dict:
        """
        Generates a tool call and validates/retries if offline Ollama emits malformed JSON.
        """
        schema_hint = (
            "Respond ONLY with valid JSON: "
            '{"action": "<tool_name>", "target": "<string>", "args": {}}'
        )
        if allowed_tools:
            schema_hint += f". Allowed tools: {allowed_tools}"

        current_prompt = f"{prompt}\n\n{schema_hint}"
        last_err = ""
        for attempt in range(max_retries + 1):
            chunks = []
            async for tok in self.stream_reply(
                current_prompt,
                system_instruction_override="You are a strict JSON tool-calling engine. Output ONLY raw JSON.",
            ):
                chunks.append(tok)
            raw = "".join(chunks)
            ok, parsed, err = self.validate_tool_call(raw, allowed_tools=allowed_tools)
            if ok:
                return {"ok": True, "tool_call": parsed, "attempts": attempt + 1}
            last_err = err
            logger.warning(f"Tool-call validation failed (attempt {attempt + 1}): {err}")
            current_prompt = (
                f"Your previous output was invalid ({err}). "
                f"Original request: {prompt}\n{schema_hint}"
            )
        return {"ok": False, "error": last_err, "attempts": max_retries + 1}

    async def _stream_ollama(self, prompt: str, system_instruction: str, history: list = None, model_override: str = None, options: dict = None, keep_alive: int | str = -1) -> AsyncGenerator[str, None]:
        self.provider_stats["ollama"]["calls"] += 1
        raw_host = (Config.OLLAMA_BASE_URL or "http://127.0.0.1:11434").strip()
        if not raw_host.startswith(("http://", "https://")):
            raw_host = f"http://{raw_host}"
        primary_host = raw_host.replace("://localhost", "://127.0.0.1")
        candidate_hosts = ["http://127.0.0.1:11434"]
        if primary_host != "http://127.0.0.1:11434":
            candidate_hosts.append(primary_host)

        messages = [{"role": "system", "content": system_instruction}]
        if history:
            messages.extend(history)
        messages.append({"role": "user", "content": prompt})

        last_err = None
        for host in candidate_hosts:
            try:
                client = ollama.AsyncClient(host=host)
                target_model = model_override or self.active_ollama_model or Config.OLLAMA_MODEL or ""
                listed = await client.list()
                installed = [
                    (m.get("model") or m.get("name") if isinstance(m, dict) else getattr(m, "model", ""))
                    for m in (listed.get("models", []) if isinstance(listed, dict) else getattr(listed, "models", []))
                ]
                installed = [m for m in installed if m]
                if installed and target_model not in installed:
                    if target_model not in installed:
                        benchmark_rank = (
                            "llama3.2:3b",
                            "gemma4:26b",
                            "qwen3.6:35b-a3b",
                        )
                        target_model = next((name for name in benchmark_rank if name in installed), installed[0])
                    logger.info(f"Using installed local Ollama model '{target_model}' at {host}")

                chat_options = {
                    "num_ctx": int((options or {}).get("num_ctx", 2048)),
                    "num_thread": int((options or {}).get("num_thread", os.getenv("JARVIS_CPU_THREADS", "4"))),
                }
                if options and options.get("num_predict") is not None:
                    chat_options["num_predict"] = int(options["num_predict"])
                if options and options.get("temperature") is not None:
                    chat_options["temperature"] = float(options["temperature"])

                response = await client.chat(
                    model=target_model,
                    messages=messages,
                    stream=True,
                    options=chat_options,
                    keep_alive=keep_alive,
                )
                async for part in response:
                    content = part.get("message", {}).get("content", "")
                    if content:
                        yield content
                self.provider_stats["ollama"]["successes"] += 1
                self.provider_stats["ollama"]["last_ok_ts"] = time.time()
                return
            except Exception as e:
                last_err = e
                continue

        safe_err = self.redact_secrets(str(last_err))
        self.provider_stats["ollama"]["failures"] += 1
        self.provider_stats["ollama"]["last_error"] = safe_err
        logger.critical(f"Cloud and local language engines failed: {safe_err}")
        yield "No language provider is currently available. Please verify the configured cloud keys or local service."


async def serve_ai_router(port: int = 5008):
    """Unified local HTTP AI Router service consumed by both Python and Tauri Rust."""
    from aiohttp import web
    from core.swarm_engine import SwarmEngine

    router = LLMRouter()
    swarm = SwarmEngine()

    @web.middleware
    async def cors_middleware(request, handler):
        if request.method == "OPTIONS":
            resp = web.Response(status=204)
        else:
            resp = await handler(request)
        resp.headers["Access-Control-Allow-Origin"] = "*"
        resp.headers["Access-Control-Allow-Methods"] = "GET, POST, OPTIONS"
        resp.headers["Access-Control-Allow-Headers"] = "Content-Type"
        return resp

    async def handle_health(_req):
        now = time.time()
        circuits = {
            k: max(0.0, round(v - now, 1))
            for k, v in router.circuit_cooldown_until.items()
        }
        return web.json_response({
            "status": "ok",
            "service": "unified-llm-router",
            "active_model": router.active_ollama_model,
            "circuits_cooldown_sec": circuits,
            "provider_stats": router.provider_stats,
        })

    async def handle_models(_req):
        models = []
        if ollama is not None:
            try:
                client = ollama.AsyncClient(host="http://127.0.0.1:11434")
                listed = await client.list()
                raw_models = listed.get("models", []) if isinstance(listed, dict) else getattr(listed, "models", [])
                for m in raw_models:
                    name = m.get("model") or m.get("name") if isinstance(m, dict) else getattr(m, "model", "")
                    if name:
                        models.append({"id": name, "active": name == router.active_ollama_model})
            except Exception:
                pass
        if router.sarvam_client:
            models.append({"id": router.sarvam_model, "provider": "SARVAM AI", "active": False})
        return web.json_response({"ok": True, "active_model": router.active_ollama_model, "models": models})

    async def handle_model_switch(req):
        data = await req.json()
        model_id = str(data.get("modelId", data.get("model_id", ""))).strip()
        if not model_id:
            return web.json_response({"ok": False, "error": "Missing modelId"}, status=400)
        router.active_ollama_model = model_id
        return web.json_response({"ok": True, "active_model": router.active_ollama_model})

    async def handle_chat(req):
        data = await req.json()
        prompt = str(data.get("prompt", "")).strip()
        history = data.get("history") or []
        system_prompt = data.get("system_prompt")
        model_override = data.get("model_override")
        if not prompt:
            return web.json_response({"ok": False, "error": "Empty prompt"}, status=400)
        chunks = []
        async for tok in router.stream_reply(prompt, history=history, system_instruction_override=system_prompt, model_override=model_override):
            chunks.append(tok)
        return web.json_response({"ok": True, "reply": "".join(chunks)})

    async def handle_chat_tool(req):
        data = await req.json()
        prompt = str(data.get("prompt", "")).strip()
        allowed_tools = data.get("allowed_tools")
        max_retries = int(data.get("max_retries", 2))
        if not prompt:
            return web.json_response({"ok": False, "error": "Empty prompt"}, status=400)
        res = await router.generate_validated_tool_call(prompt, allowed_tools=allowed_tools, max_retries=max_retries)
        return web.json_response(res, status=200 if res.get("ok") else 422)

    async def handle_swarm_state(req):
        import asyncio
        refresh = req.query.get("refresh") == "1"
        snapshot = await asyncio.to_thread(swarm.get_snapshot, force_refresh=refresh)
        return web.json_response(snapshot)

    async def handle_swarm_heartbeat(_req):
        import asyncio
        res = await asyncio.to_thread(swarm.run_heartbeat)
        return web.json_response(res)

    async def handle_swarm_task(req):
        data = await req.json()
        title = str(data.get("title", "")).strip()
        dept_id = str(data.get("deptId", data.get("dept_id", "strategy")))
        agent_id = data.get("agentId") or data.get("agent_id")
        requires_approval = bool(data.get("requiresApproval", False))
        res = await swarm.dispatch_task(
            title=title,
            dept_id=dept_id,
            agent_id=agent_id,
            requires_approval=requires_approval,
            llm_router=router,
        )
        return web.json_response(res, status=200 if res.get("ok") else 400)

    async def handle_swarm_approval(req):
        data = await req.json()
        approval_id = str(data.get("approvalId", data.get("approval_id", ""))).strip()
        decision = str(data.get("decision", "deny")).strip()
        note = str(data.get("note", "")).strip()
        res = swarm.resolve_approval(approval_id=approval_id, decision=decision, note=note)
        return web.json_response(res, status=200 if res.get("ok") else 404)

    from dataclasses import asdict
    from voice.mode_router import LocalModeRouter
    from memory.memory_manager import get_memory_manager
    mode_router = LocalModeRouter()
    mem_mgr = get_memory_manager()

    async def handle_memory_health(_req):
        return web.json_response(mem_mgr.health())

    async def handle_memory_store(req):
        data = await req.json()
        res = mem_mgr.store(
            store=str(data.get("store", "explicit")),
            content=str(data.get("content", "")),
            category=data.get("category"),
            confirmed=bool(data.get("confirmed", False)),
            risk_level=data.get("risk_level"),
            source_id=data.get("source_id"),
            status=str(data.get("status", "active")),
        )
        return web.json_response(res, status=200 if res.get("ok") else 400)

    async def handle_memory_recall(req):
        data = await req.json()
        res = mem_mgr.recall(
            query=str(data.get("query", "")),
            token_budget=int(data.get("token_budget", 220)),
            stores=data.get("stores"),
        )
        return web.json_response(res)

    async def handle_memory_forget(req):
        data = await req.json()
        res = mem_mgr.forget(
            mem_id=data.get("id"),
            query=data.get("query"),
            store=data.get("store"),
        )
        return web.json_response(res)

    async def handle_memory_list(req):
        store = req.query.get("store")
        limit = int(req.query.get("limit", "100"))
        return web.json_response({"ok": True, "items": mem_mgr.list_memories(store=store, limit=limit)})

    async def handle_memory_backup(_req):
        path = mem_mgr.create_backup()
        return web.json_response({"ok": path is not None, "backup": str(path) if path else None})

    async def handle_memory_restore(_req):
        res = mem_mgr.restore_latest_valid_backup()
        return web.json_response(res, status=200 if res.get("restored") else 500)

    async def handle_route_mode(req):
        data = await req.json()
        transcript = str(data.get("transcript", "")).strip()
        decision = mode_router.classify(transcript)
        return web.json_response({"ok": True, **asdict(decision)})

    async def handle_chat_stream(req):
        import json as _json
        data = await req.json()
        prompt = str(data.get("prompt", "")).strip()
        history = data.get("history") or []
        system_prompt = data.get("system_prompt")
        model_override = data.get("model_override") or os.getenv("JARVIS_VOICE_MODEL") or router.active_ollama_model or None
        num_predict = int(data.get("num_predict", 90))
        num_ctx = int(data.get("num_ctx", 2048))
        num_thread = int(data.get("num_thread", os.getenv("JARVIS_VOICE_THREADS", "4")))
        offline_only = bool(data.get("offline_only", True))
        if not prompt:
            return web.json_response({"ok": False, "error": "Empty prompt"}, status=400)

        resp = web.StreamResponse(
            status=200,
            headers={
                "Content-Type": "application/x-ndjson",
                "Cache-Control": "no-cache",
            },
        )
        await resp.prepare(req)

        t_start = time.perf_counter()
        first_token_ms = None
        token_count = 0
        full_reply_chunks = []

        # Inject ~150-250 token recall context from central Memory Manager
        recalled = mem_mgr.recall(prompt, token_budget=200)
        effective_sys = system_prompt or ""
        if recalled.get("items"):
            mem_lines = [f"[{it['store']}] {it['content']}" for it in recalled["items"]]
            mem_block = "Relevant Memory Context:\n" + "\n".join(mem_lines)
            effective_sys = f"{effective_sys}\n\n{mem_block}".strip()

        try:
            async for tok in router.stream_reply(
                prompt,
                history=history,
                system_instruction_override=effective_sys or None,
                model_override=model_override,
                offline_only=offline_only,
                options={"num_ctx": num_ctx, "num_predict": num_predict, "num_thread": num_thread},
                keep_alive=-1,
            ):
                if first_token_ms is None:
                    first_token_ms = round((time.perf_counter() - t_start) * 1000, 1)
                token_count += 1
                full_reply_chunks.append(tok)
                line = _json.dumps({"token": tok, "first_token_ms": first_token_ms if token_count == 1 else None}) + "\n"
                await resp.write(line.encode("utf-8"))
            total_ms = round((time.perf_counter() - t_start) * 1000, 1)
            reply_text = "".join(full_reply_chunks).strip()
            if reply_text:
                mem_mgr.store("session", f"User: {prompt} | Assistant: {reply_text}")
                mem_mgr.store("conversation", f"User: {prompt} | Assistant: {reply_text}")
            await resp.write((_json.dumps({
                "done": True,
                "first_token_ms": first_token_ms,
                "total_ms": total_ms,
                "chunks": token_count,
                "model": model_override,
            }) + "\n").encode("utf-8"))
            await resp.write_eof()
        except Exception:
            pass
        return resp

    async def handle_llm_probe(_req):
        voice_model = os.getenv("JARVIS_VOICE_MODEL") or router.active_ollama_model or ""
        t0 = time.perf_counter()
        if ollama is None:
            return web.json_response({"ok": False, "model": voice_model, "error": "ollama package unavailable"}, status=503)
        try:
            import asyncio as _asyncio
            client = ollama.AsyncClient(host="http://127.0.0.1:11434")
            await _asyncio.wait_for(
                client.chat(
                    model=voice_model,
                    messages=[{"role": "user", "content": "hi"}],
                    options={"num_ctx": 4096, "num_predict": 1, "num_thread": 4},
                    keep_alive=-1,
                ),
                timeout=30.0,
            )
            return web.json_response({
                "ok": True,
                "model": voice_model,
                "latency_ms": round((time.perf_counter() - t0) * 1000, 1),
            })
        except Exception as e:
            return web.json_response({
                "ok": False,
                "model": voice_model,
                "error": str(e),
                "latency_ms": round((time.perf_counter() - t0) * 1000, 1),
            }, status=503)

    app = web.Application(middlewares=[cors_middleware])
    app.router.add_get("/health", handle_health)
    app.router.add_get("/probe", handle_llm_probe)
    app.router.add_get("/memory/health", handle_memory_health)
    app.router.add_post("/memory/store", handle_memory_store)
    app.router.add_post("/memory/recall", handle_memory_recall)
    app.router.add_post("/memory/forget", handle_memory_forget)
    app.router.add_get("/memory/list", handle_memory_list)
    app.router.add_post("/memory/backup", handle_memory_backup)
    app.router.add_post("/memory/restore", handle_memory_restore)
    app.router.add_get("/models", handle_models)
    app.router.add_post("/models/switch", handle_model_switch)
    app.router.add_post("/route_mode", handle_route_mode)
    app.router.add_post("/chat", handle_chat)
    app.router.add_post("/chat/stream", handle_chat_stream)
    app.router.add_post("/chat_tool", handle_chat_tool)
    app.router.add_get("/swarm/state", handle_swarm_state)
    app.router.add_post("/swarm/heartbeat", handle_swarm_heartbeat)
    app.router.add_post("/swarm/tasks", handle_swarm_task)
    app.router.add_post("/swarm/approvals", handle_swarm_approval)
    runner = web.AppRunner(app)
    await runner.setup()
    site = web.TCPSite(runner, "127.0.0.1", port)
    await site.start()
    print(f"[Unified AI Router] Listening on http://127.0.0.1:{port}", flush=True)

    # Warm up the dynamically ranked local voice model in the background.
    async def _bg_warmup():
        if ollama is None:
            return
        try:
            voice_model = os.getenv("JARVIS_VOICE_MODEL") or router.active_ollama_model or ""
            t0 = time.perf_counter()
            client = ollama.AsyncClient(host="http://127.0.0.1:11434")
            await client.chat(
                model=voice_model,
                messages=[{"role": "user", "content": "hi"}],
                options={"num_ctx": 4096, "num_predict": 1, "num_thread": 4},
                keep_alive=-1,
            )
            print(f"[Unified AI Router] Warmed up {voice_model} in {(time.perf_counter()-t0)*1000:.1f}ms", flush=True)
        except Exception as e:
            print(f"[Unified AI Router] Warmup skipped: {e}", flush=True)

    import asyncio
    asyncio.create_task(_bg_warmup())
    while True:
        await asyncio.sleep(3600)


if __name__ == "__main__":
    import asyncio
    import sys
    port = 5008
    if "--serve" in sys.argv:
        idx = sys.argv.index("--serve")
        if idx + 1 < len(sys.argv):
            port = int(sys.argv[idx + 1])
    asyncio.run(serve_ai_router(port))
