import asyncio
import os
import sys
import time
import re
import logging
from pathlib import Path
from typing import AsyncGenerator

_PROJECT_ROOT = str(Path(__file__).resolve().parent.parent)
if _PROJECT_ROOT not in sys.path:
    sys.path.insert(0, _PROJECT_ROOT)

from config import Config
from core.persona import build_system_prompt
from core.context import ContextCompressor
from core.model_selector import DynamicModelSelector

logger = logging.getLogger("NAVI_LLM")

class LLMRouter:
    """Single dynamic model route shared by chat, tools, voice, and swarm requests."""

    def __init__(self):
        self.selector = DynamicModelSelector()
        self.active_model_id = ""
        self.last_result = {}
        self.provider_stats = {}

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

    async def stream_reply(
        self,
        prompt: str,
        history: list = None,
        system_instruction_override: str = None,
        offline_only: bool = False,
        options: dict = None,
        task: str = "chat",
        image_b64: str | None = None,
        image_mime_type: str = "image/jpeg",
    ) -> AsyncGenerator[str, None]:
        sanitized_prompt, is_injection = self.sanitize_prompt(prompt)
        if is_injection:
            logger.warning(f"Prompt injection attempt neutralized: '{self.redact_secrets(prompt[:50])}'")
        compressed_history = ContextCompressor.compress_history(history or [], max_turns=10)
        system_instruction = system_instruction_override or build_system_prompt()
        generation_options = options or {}
        offline = offline_only or os.getenv("JARVIS_OFFLINE_ONLY", "0") == "1"
        allowed_providers = {"OLLAMA"} if offline else None
        self.provider_stats.setdefault("requests", 0)
        self.provider_stats["requests"] += 1
        result = await self.selector.generate(
            sanitized_prompt,
            history=compressed_history,
            system_prompt=system_instruction,
            task=task,
            context_tokens=int(generation_options.get("num_ctx", 0) or 0),
            max_tokens=int(generation_options.get("num_predict", 220) or 220),
            temperature=float(generation_options.get("temperature", 0.35)),
            image_b64=image_b64,
            image_mime_type=image_mime_type,
            allowed_providers=allowed_providers,
        )
        self.last_result = result
        self.active_model_id = result["model"]
        self.provider_stats["active_model"] = result["model"]
        text = result["text"]
        for match in re.finditer(r"\S+\s*", text):
            yield match.group(0)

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
                task="command",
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
        return web.json_response({
            "status": "ok",
            "service": "unified-llm-router",
            "active_model": router.active_model_id,
            "provider_stats": router.provider_stats,
        })

    async def handle_models(req):
        force = req.query.get("refresh") == "1"
        models = await router.selector.ranked_models(force=force)
        active = next((model["id"] for model in models if model["is_active"]), "")
        if active and not router.active_model_id:
            router.active_model_id = active
            router.provider_stats["active_model"] = active
        return web.json_response({"ok": True, "active_model": active or router.active_model_id, "models": models})

    async def handle_chat(req):
        data = await req.json()
        prompt = str(data.get("prompt", "")).strip()
        history = data.get("history") or []
        system_prompt = data.get("system_prompt")
        if not prompt:
            return web.json_response({"ok": False, "error": "Empty prompt"}, status=400)
        try:
            chunks = []
            async for tok in router.stream_reply(
                prompt,
                history=history,
                system_instruction_override=system_prompt,
                task=str(data.get("task", "chat")),
                image_b64=data.get("image_b64"),
                image_mime_type=str(data.get("image_mime_type", "image/jpeg")),
                options={
                    "num_ctx": data.get("context_tokens", 0),
                    "num_predict": data.get("max_tokens", 220),
                    "temperature": data.get("temperature", 0.35),
                },
            ):
                chunks.append(tok)
            prompt_tok = int(router.last_result.get("prompt_tokens") or max(1, len(prompt) // 4))
            comp_tok = int(router.last_result.get("completion_tokens") or max(1, len("".join(chunks)) // 4))
            return web.json_response({
                "ok": True,
                "reply": "".join(chunks),
                "prompt_tokens": prompt_tok,
                "completion_tokens": comp_tok,
                "total_tokens": prompt_tok + comp_tok,
                **{
                    key: router.last_result.get(key)
                    for key in ("model", "provider", "latency_ms", "speed_tok_s")
                },
            })
        except Exception as exc:
            logger.exception("Central model request failed")
            return web.json_response({"ok": False, "error": str(exc)}, status=503)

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
        num_predict = int(data.get("num_predict", 90))
        num_ctx = int(data.get("num_ctx", 2048))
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
                options={"num_ctx": num_ctx, "num_predict": num_predict},
                task=str(data.get("task", "voice")),
                image_b64=data.get("image_b64"),
                image_mime_type=str(data.get("image_mime_type", "image/jpeg")),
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
            prompt_tok = int(router.last_result.get("prompt_tokens") or max(1, len(prompt) // 4))
            comp_tok = int(router.last_result.get("completion_tokens") or max(1, len(reply_text) // 4))
            await resp.write((_json.dumps({
                "done": True,
                "first_token_ms": first_token_ms,
                "total_ms": total_ms,
                "latency_ms": router.last_result.get("latency_ms", total_ms),
                "speed_tok_s": router.last_result.get("speed_tok_s", 0.0),
                "prompt_tokens": prompt_tok,
                "completion_tokens": comp_tok,
                "total_tokens": prompt_tok + comp_tok,
                "chunks": token_count,
                "model": router.last_result.get("model"),
                "provider": router.last_result.get("provider"),
            }) + "\n").encode("utf-8"))
            await resp.write_eof()
        except Exception as exc:
            logger.exception("Central model stream failed")
            await resp.write((_json.dumps({"error": str(exc), "done": True}) + "\n").encode("utf-8"))
            await resp.write_eof()
        return resp

    async def handle_llm_probe(_req):
        t0 = time.perf_counter()
        try:
            chunks = []
            async for chunk in router.stream_reply("Reply with OK.", task="probe", options={"num_predict": 4}):
                chunks.append(chunk)
            return web.json_response({
                "ok": True,
                "model": router.last_result.get("model"),
                "provider": router.last_result.get("provider"),
                "latency_ms": round((time.perf_counter() - t0) * 1000, 1),
            })
        except Exception as e:
            return web.json_response({
                "ok": False,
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

    async def _bg_warmup():
        try:
            t0 = time.perf_counter()
            models = await router.selector.ranked_models(force=True)
            if models:
                router.active_model_id = models[0]["id"]
                router.provider_stats["active_model"] = router.active_model_id
            print(f"[Unified AI Router] Warmed up top {len(models)} models in {(time.perf_counter()-t0)*1000:.1f}ms (primary={router.active_model_id})", flush=True)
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
