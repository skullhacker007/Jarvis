import asyncio
import base64
import json
import logging
import math
import re
import time
from dataclasses import dataclass, field
from typing import Any

import aiohttp

from config import Config

logger = logging.getLogger("NAVI_MODEL_SELECTOR")


@dataclass
class ModelCandidate:
    id: str
    provider: str
    transport: str
    base_url: str
    api_key: str = field(repr=False)
    auth_header: str = "Authorization"
    context_tokens: int = 0
    capabilities: set[str] | None = None
    probe_latency_ms: float = 0.0
    available: bool = True
    reasoning_score: float | None = None
    measured_speed: float = 0.0
    tokens_used: int = 0
    parameter_size: str = "--"
    quantization: str = "--"
    failures: int = 0
    last_tested: float = 0.0
    cooldown_until: float = 0.0

    def in_cooldown(self) -> bool:
        return self.cooldown_until > time.monotonic()

    def public_dict(self, priority: int = 0, active: bool = False) -> dict[str, Any]:
        return {
            "id": self.id,
            "display_name": f"{self.id} ({self.provider})",
            "provider": self.provider,
            "status": "ONLINE" if self.available else "OFFLINE",
            "priority": priority,
            "context_window": _format_context(self.context_tokens),
            "context_length": self.context_tokens,
            "tokens_used": self.tokens_used,
            "speed_tok_s": round(self.measured_speed, 2),
            "latency_ms": round(self.probe_latency_ms),
            "is_active": active,
            "parameter_size": self.parameter_size or "--",
            "quantization": self.quantization or "--",
        }


def _format_context(tokens: int) -> str:
    if tokens >= 1_000_000:
        return f"{tokens // 1_000_000}M"
    if tokens >= 1_000:
        return f"{round(tokens / 1_000)}K"
    return str(tokens) if tokens else "--"


def _extract_param_size(model_id: str, details: dict[str, Any] | None = None) -> str:
    if details:
        reported = str(details.get("parameter_size") or "").strip()
        if reported:
            return reported.upper()
    moe = re.search(r"(?:^|[-_/:])(\d+x\d+(?:\.\d+)?)\s*[bB](?:$|[-_/:])", model_id)
    if moe:
        return f"{moe.group(1).upper()}B"
    match = re.search(r"(?:^|[-_/:])(\d+(?:\.\d+)?)\s*[bB](?:$|[-_/:])", model_id)
    if match:
        return f"{match.group(1)}B"
    return "--"


def _extract_quantization(model_id: str, details: dict[str, Any] | None = None) -> str:
    if details:
        reported = str(details.get("quantization_level") or "").strip()
        if reported:
            return reported.upper()
    match = re.search(
        r"(?:^|[-_/:])(fp8|fp16|bf16|int8|int4|q[2-8]_[0-9k_m]+|awq|gptq|gguf)(?:$|[-_/:])",
        model_id,
        re.IGNORECASE,
    )
    if match:
        return match.group(1).upper()
    return "--"


def _positive_int(*values: Any) -> int:
    for value in values:
        try:
            parsed = int(value)
        except (TypeError, ValueError):
            continue
        if parsed > 0:
            return parsed
    return 0


NON_CHAT_UTILITY_IDS = {
    "code-files",
    "code-run",
    "code-transcribe",
    "video-tts",
    "video-tts-expressive",
    "video-tts-hd",
    "web-fetch",
    "web-search",
    "auto",
    "auto:cheap",
    "auto:best",
}


_PROVIDER_PRIORITY = {
    "GROQ": 0,
    "GOOGLE": 1,
}


def _provider_priority(provider: str) -> int:
    """Lower value = higher priority. Exhaust all GROQ models before falling back to GOOGLE."""
    return _PROVIDER_PRIORITY.get((provider or "").upper(), 2)


def _is_chat_candidate(model_id: str) -> bool:
    lowered = model_id.strip().lower().removeprefix("models/")
    if not lowered or lowered in NON_CHAT_UTILITY_IDS:
        return False
    if lowered.startswith((
        "video-tts", "code-", "web-", "auto:", "whisper", "playai-tts",
        "canopylabs/orpheus", "orpheus", "embedding", "text-embedding",
        "imagen", "veo", "lyria", "aqa", "gemini-2.0-", "gemini-2.5-",
        "gemini-4-argon", "gemma-3n", "nano-banana",
    )):
        return False
    if any(tok in lowered for tok in (
        "whisper", "llama-guard", "prompt-guard", "safeguard", "allam", "-tts",
        "embedding", "transcribe", "robotics", "computer-use", "deep-research",
        "native-audio", "image-preview",
    )):
        return False
    return True


def _voice_suitability_bonus(candidate: "ModelCandidate") -> float:
    """Dynamic voice/conversational suitability score based on measured latency, speed, and capabilities."""
    caps = candidate.capabilities or set()
    score = 0.0
    if "audio" in caps or "voice" in caps or "realtime" in caps:
        score += 0.45
    if candidate.probe_latency_ms > 0 and candidate.probe_latency_ms <= 1500:
        score += 0.35
    if candidate.measured_speed >= 30.0:
        score += 0.20
    return min(score, 1.0)


def _apply_failure_cooldown(candidate: ModelCandidate, exc: Exception) -> None:
    """Apply failure-type cooldowns: 429->5m, 503/504->30m, 404->6h."""
    msg = str(exc).lower()
    now = time.monotonic()
    candidate.failures += 1
    candidate.last_tested = now
    if "429" in msg or "rate limit" in msg:
        candidate.cooldown_until = now + 300.0
        candidate.available = False
    elif "503" in msg or "504" in msg:
        candidate.cooldown_until = now + 1800.0
        candidate.available = False
    elif "404" in msg:
        candidate.cooldown_until = now + 21600.0
        candidate.available = False
    elif candidate.failures >= 2:
        candidate.cooldown_until = now + 60.0
        candidate.available = False


class DynamicModelSelector:
    """Discovers provider catalogs and selects from measured, task-suitable models."""

    def __init__(self):
        self._catalog: list[ModelCandidate] = []
        self._catalog_at = 0.0
        self._benchmarked_at = 0.0
        self._refresh_lock = asyncio.Lock()
        self._benchmark_lock = asyncio.Lock()
        self._probe_lock = asyncio.Semaphore(1)
        self._session: aiohttp.ClientSession | None = None
        self._session_loop: asyncio.AbstractEventLoop | None = None

    def _get_session(self, timeout_s: float = 30.0) -> aiohttp.ClientSession:
        """Return a pooled ClientSession bound to the current running event loop."""
        loop = asyncio.get_running_loop()
        if (
            self._session is None
            or self._session.closed
            or self._session_loop is not loop
        ):
            connector = aiohttp.TCPConnector(limit=24, keepalive_timeout=60)
            self._session = aiohttp.ClientSession(connector=connector)
            self._session_loop = loop
        return self._session

    async def close(self):
        if self._session is not None and not self._session.closed:
            await self._session.close()
        self._session = None
        self._session_loop = None

    @staticmethod
    def _provider_specs() -> list[dict[str, str]]:
        specs = []
        providers = (
            ("GROQ", Config.GROQ_API_KEY, Config.GROQ_BASE_URL or "https://api.groq.com/openai/v1"),
            ("GOOGLE", Config.GOOGLE_API_KEY, Config.GOOGLE_BASE_URL or "https://generativelanguage.googleapis.com/v1beta/openai"),
            ("FREEMODEL", Config.FREEMODEL_API_KEY, Config.FREEMODEL_BASE_URL),
            ("EXPLABS", Config.EXPLABS_API_KEY, Config.EXPLABS_BASE_URL),
            ("COARENA", Config.COARENA_API_KEY, Config.COARENA_BASE_URL),
        )
        for provider, api_key, base_url in providers:
            if api_key and base_url:
                specs.append({
                    "provider": provider,
                    "transport": "openai",
                    "api_key": api_key,
                    "base_url": base_url,
                    "auth_header": "Authorization",
                })
            elif api_key:
                logger.warning("%s API key is configured but its base URL is missing", provider)
        return specs

    async def discover(self, force: bool = False) -> list[ModelCandidate]:
        if not force and self._catalog and time.monotonic() - self._catalog_at < 30:
            return list(self._catalog)
        async with self._refresh_lock:
            if not force and self._catalog and time.monotonic() - self._catalog_at < 30:
                return list(self._catalog)
            session = self._get_session()
            tasks = [
                self._discover_openai(session, spec)
                for spec in self._provider_specs()
                if spec["transport"] == "openai"
            ]
            results = await asyncio.gather(*tasks, return_exceptions=True)

            catalog = []
            seen = set()
            for result in results:
                if isinstance(result, Exception):
                    logger.warning("Model discovery failed: %s", result)
                    continue
                for candidate in result:
                    key = (candidate.provider, candidate.id)
                    if key not in seen:
                        seen.add(key)
                        catalog.append(candidate)

            previous = {(m.provider, m.id): m for m in self._catalog}
            now = time.monotonic()
            for candidate in catalog:
                old = previous.get((candidate.provider, candidate.id))
                if old:
                    candidate.reasoning_score = old.reasoning_score
                    candidate.measured_speed = old.measured_speed
                    candidate.probe_latency_ms = old.probe_latency_ms
                    candidate.tokens_used = old.tokens_used
                    candidate.failures = old.failures
                    candidate.last_tested = old.last_tested
                    candidate.cooldown_until = old.cooldown_until
                    candidate.available = old.available or (now >= old.cooldown_until and now - old.last_tested >= 120)
            if not catalog and self._catalog:
                logger.warning("Model discovery returned empty catalog; preserving %d cached models", len(self._catalog))
                return list(self._catalog)
            self._catalog = catalog
            self._catalog_at = time.monotonic()
            return list(catalog)

    async def _discover_openai(
        self,
        session: aiohttp.ClientSession,
        spec: dict[str, str],
    ) -> list[ModelCandidate]:
        headers = {}
        if spec["auth_header"] == "Authorization":
            headers["Authorization"] = f"Bearer {spec['api_key']}"
        else:
            headers[spec["auth_header"]] = spec["api_key"]
        async with session.get(f"{spec['base_url']}/models", headers=headers) as response:
            if response.status >= 400:
                logger.info("%s model catalog returned HTTP %s", spec["provider"], response.status)
                return []
            payload = await response.json()
        entries = payload.get("data", payload.get("models", [])) if isinstance(payload, dict) else []
        candidates = []
        for entry in entries if isinstance(entries, list) else []:
            if not isinstance(entry, dict):
                continue
            model_id = entry.get("id") or entry.get("name")
            if not isinstance(model_id, str) or not model_id.strip():
                continue
            clean_id = model_id.strip().removeprefix("models/")
            if not _is_chat_candidate(clean_id):
                continue
            raw_caps = entry.get("capabilities") or entry.get("supported_capabilities")
            caps = {str(cap).lower() for cap in raw_caps} if isinstance(raw_caps, list) else None
            candidates.append(ModelCandidate(
                id=clean_id,
                provider=spec["provider"],
                transport="openai",
                base_url=spec["base_url"],
                api_key=spec["api_key"],
                auth_header=spec["auth_header"],
                context_tokens=_positive_int(
                    entry.get("context_length"),
                    entry.get("context_window"),
                    entry.get("input_token_limit"),
                    entry.get("max_model_len"),
                ),
                capabilities=caps,
                parameter_size=_extract_param_size(clean_id),
                quantization=_extract_quantization(clean_id),
            ))
        return candidates

    @staticmethod
    def _requirements(task: str, prompt: str) -> set[str]:
        requirements = set()
        lowered = task.lower()
        if "vision" in lowered or "image" in lowered:
            requirements.add("vision")
        if "reason" in lowered or "agent" in lowered or "command" in lowered or "code" in lowered:
            requirements.add("reasoning")
        if "command" in lowered or "structured" in lowered:
            requirements.add("json")
        if len(prompt) > 4000:
            requirements.add("long_context")
        return requirements

    @staticmethod
    def _estimated_tokens(text: str) -> int:
        return max(1, math.ceil(len(text) / 4))

    def _score(
        self,
        candidate: ModelCandidate,
        requirements: set[str],
        required_context: int,
    ) -> float:
        availability = 1 / (1 + candidate.failures)
        speed = candidate.measured_speed / (candidate.measured_speed + 25) if candidate.measured_speed > 0 else 0.35
        latency = candidate.probe_latency_ms
        latency_score = 1 / (1 + latency / 1000) if latency > 0 else 0.4
        context_score = (
            min(candidate.context_tokens / max(required_context, 1), 1.0)
            if candidate.context_tokens else 0.5
        )
        if candidate.capabilities is None:
            capability_score = 0.5
        else:
            capability_score = sum(
                1.0 if requirement in candidate.capabilities else 0.0
                for requirement in requirements
            ) / max(len(requirements), 1)
        reasoning = candidate.reasoning_score if candidate.reasoning_score is not None else 0.4
        voice_bonus = _voice_suitability_bonus(candidate)
        return (
            0.26 * reasoning
            + 0.24 * speed
            + 0.22 * latency_score
            + 0.14 * voice_bonus
            + 0.08 * context_score
            + 0.06 * capability_score
        ) * availability

    async def _probe(self, candidate: ModelCandidate, *, force: bool = False) -> bool:
        now = time.monotonic()
        if not force and candidate.last_tested and now - candidate.last_tested < 300:
            return candidate.available
        async with self._probe_lock:
            try:
                result = await self._generate_stream(
                    candidate,
                    [{"role": "user", "content": "Calculate 19 multiplied by 23. State the integer and explain your step briefly."}],
                    max_tokens=160,
                    temperature=0,
                    timeout_s=8.0,
                )
                raw_text = result.get("text", "")
                answer = "".join(raw_text.split())
                candidate.reasoning_score = 1.0 if "437" in answer else (0.6 if answer else 0.0)
                if result.get("ttft_ms", 0.0) > 0:
                    candidate.probe_latency_ms = result["ttft_ms"]
                elif result.get("latency_ms", 0.0) > 0:
                    candidate.probe_latency_ms = result["latency_ms"]
                if result.get("speed_tok_s", 0.0) > 0:
                    candidate.measured_speed = result["speed_tok_s"]
                candidate.available = bool(answer)
                if candidate.available:
                    candidate.failures = 0
                candidate.last_tested = now
            except Exception as exc:
                err_str = str(exc)
                logger.info("Model capability probe failed for %s (%s): %s", candidate.id, candidate.provider, exc)
                is_permanent = any(code in err_str for code in (
                    "HTTP 402", "HTTP 403", "HTTP 404", "HTTP 503",
                    "paid balance", "model_not_found",
                ))
                is_rate_limit = (
                    "429" in err_str
                    or "rate_limited" in err_str.lower()
                    or "daily_limit_free" in err_str
                    or "free_quota_daily" in err_str
                ) and not is_permanent
                if is_rate_limit:
                    candidate.failures += 1
                    candidate.reasoning_score = candidate.reasoning_score or 0.25
                    candidate.last_tested = now
                    return False
                candidate.reasoning_score = 0.0
                candidate.available = False
                candidate.failures += 2 if is_permanent else 1
                candidate.last_tested = now
        return candidate.available

    async def _generate_stream(
        self,
        candidate: ModelCandidate,
        messages: list[dict[str, Any]],
        *,
        max_tokens: int,
        temperature: float,
        timeout_s: float = 12.0,
    ) -> dict[str, Any]:
        timeout = aiohttp.ClientTimeout(total=timeout_s)
        headers = {}
        if candidate.auth_header == "Authorization":
            headers["Authorization"] = f"Bearer {candidate.api_key}"
        elif candidate.auth_header:
            headers[candidate.auth_header] = candidate.api_key

        started = time.perf_counter()
        first_token_at: float | None = None
        chunks: list[str] = []
        prompt_tokens = 0
        completion_tokens = 0

        async with aiohttp.ClientSession(timeout=timeout) as session:
            if candidate.transport == "openai":
                async with session.post(
                    f"{candidate.base_url}/chat/completions",
                    headers=headers,
                    json={
                        "model": candidate.id,
                        "messages": messages,
                        "max_tokens": max_tokens,
                        "temperature": temperature,
                        "stream": True,
                        "stream_options": {"include_usage": True},
                    },
                ) as response:
                    if response.status >= 400:
                        payload = await response.text()
                        raise RuntimeError(f"HTTP {response.status}: {payload[:300]}")
                    ctype = response.headers.get("Content-Type", "")
                    if "text/event-stream" not in ctype.lower():
                        payload = await response.json()
                        elapsed_s = max(time.perf_counter() - started, 0.001)
                        text = payload.get("choices", [{}])[0].get("message", {}).get("content", "") or ""
                        usage = payload.get("usage", {})
                        out_tok = _positive_int(usage.get("completion_tokens")) or self._estimated_tokens(text)
                        return {
                            "text": text,
                            "prompt_tokens": _positive_int(usage.get("prompt_tokens")),
                            "completion_tokens": out_tok,
                            "ttft_ms": elapsed_s * 1000,
                            "latency_ms": elapsed_s * 1000,
                            "speed_tok_s": (out_tok / elapsed_s) if text else 0.0,
                        }
                    async for raw_line in response.content:
                        line = raw_line.decode("utf-8", errors="ignore").strip()
                        if not line.startswith("data:"):
                            continue
                        data_str = line[5:].strip()
                        if data_str == "[DONE]":
                            break
                        try:
                            pkt = json.loads(data_str)
                        except Exception:
                            continue
                        usage = pkt.get("usage")
                        if isinstance(usage, dict):
                            prompt_tokens = _positive_int(usage.get("prompt_tokens"), prompt_tokens)
                            completion_tokens = _positive_int(usage.get("completion_tokens"), completion_tokens)
                        delta = (pkt.get("choices") or [{}])[0].get("delta", {})
                        tok = delta.get("content") or delta.get("reasoning_content") or ""
                        if tok:
                            if first_token_at is None:
                                first_token_at = time.perf_counter()
                            chunks.append(tok)
            else:
                ollama_body: dict[str, Any] = {
                    "model": candidate.id,
                    "messages": messages,
                    "stream": True,
                    "options": {"num_predict": max_tokens, "temperature": temperature},
                    "keep_alive": -1,
                }
                if "qwen3" in candidate.id.lower():
                    ollama_body["think"] = False
                async with session.post(
                    f"{candidate.base_url}/api/chat",
                    json=ollama_body,
                ) as response:
                    if response.status >= 400:
                        payload = await response.text()
                        raise RuntimeError(f"HTTP {response.status}: {payload[:300]}")
                    async for raw_line in response.content:
                        line = raw_line.decode("utf-8", errors="ignore").strip()
                        if not line:
                            continue
                        try:
                            pkt = json.loads(line)
                        except Exception:
                            continue
                        tok = pkt.get("message", {}).get("content", "")
                        if tok:
                            if first_token_at is None:
                                first_token_at = time.perf_counter()
                            chunks.append(tok)
                        if pkt.get("done"):
                            prompt_tokens = _positive_int(pkt.get("prompt_eval_count"), prompt_tokens)
                            completion_tokens = _positive_int(pkt.get("eval_count"), completion_tokens)
                            break

        ended = time.perf_counter()
        text = "".join(chunks)
        out_tok = completion_tokens or (self._estimated_tokens(text) if text else 0)
        ttft_ms = ((first_token_at - started) * 1000) if first_token_at else ((ended - started) * 1000)
        decode_s = (ended - first_token_at) if first_token_at else (ended - started)
        if out_tok >= 3 and decode_s > 0.02:
            speed = (out_tok - 1) / decode_s
        elif text:
            speed = out_tok / max(ended - started, 0.001)
        else:
            speed = 0.0
        return {
            "text": text,
            "prompt_tokens": prompt_tokens,
            "completion_tokens": out_tok,
            "ttft_ms": ttft_ms,
            "latency_ms": (ended - started) * 1000,
            "speed_tok_s": speed,
        }

    async def _generate(
        self,
        candidate: ModelCandidate,
        messages: list[dict[str, Any]],
        *,
        max_tokens: int,
        temperature: float,
        image_b64: str | None = None,
        image_mime_type: str = "image/jpeg",
        timeout_s: float = 90.0,
    ) -> dict[str, Any]:
        timeout = aiohttp.ClientTimeout(total=timeout_s)
        headers = {}
        if candidate.auth_header == "Authorization":
            headers["Authorization"] = f"Bearer {candidate.api_key}"
        elif candidate.auth_header:
            headers[candidate.auth_header] = candidate.api_key

        async with aiohttp.ClientSession(timeout=timeout) as session:
            if candidate.transport == "openai":
                request_messages = messages
                if image_b64:
                    request_messages = [dict(message) for message in messages]
                    user = next((m for m in reversed(request_messages) if m.get("role") == "user"), None)
                    if user:
                        content = user.get("content", "")
                        user["content"] = [
                            {"type": "text", "text": content},
                            {"type": "image_url", "image_url": {"url": f"data:{image_mime_type};base64,{image_b64}"}},
                        ]
                async with session.post(
                    f"{candidate.base_url}/chat/completions",
                    headers=headers,
                    json={
                        "model": candidate.id,
                        "messages": request_messages,
                        "max_tokens": max_tokens,
                        "temperature": temperature,
                    },
                ) as response:
                    payload = await response.json()
                    if response.status >= 400:
                        raise RuntimeError(f"HTTP {response.status}: {payload}")
                text = payload.get("choices", [{}])[0].get("message", {}).get("content", "")
                usage = payload.get("usage", {})
                return {
                    "text": text if isinstance(text, str) else "",
                    "prompt_tokens": _positive_int(usage.get("prompt_tokens")),
                    "completion_tokens": _positive_int(usage.get("completion_tokens")),
                }

            user_messages = [dict(message) for message in messages]
            if image_b64:
                user = next((m for m in reversed(user_messages) if m.get("role") == "user"), None)
                if user:
                    user["images"] = [image_b64]
            ollama_body_sync: dict[str, Any] = {
                "model": candidate.id,
                "messages": user_messages,
                "stream": False,
                "options": {"num_predict": max_tokens, "temperature": temperature},
                "keep_alive": -1,
            }
            if "qwen3" in candidate.id.lower():
                ollama_body_sync["think"] = False
            async with session.post(
                f"{candidate.base_url}/api/chat",
                json=ollama_body_sync,
            ) as response:
                payload = await response.json()
                if response.status >= 400:
                    raise RuntimeError(f"HTTP {response.status}: {payload}")
            text = payload.get("message", {}).get("content", "")
            return {
                "text": text if isinstance(text, str) else "",
                "prompt_tokens": _positive_int(payload.get("prompt_eval_count")),
                "completion_tokens": _positive_int(payload.get("eval_count")),
            }

    async def _build_candidates(
        self,
        prompt: str,
        *,
        history: list[dict[str, Any]] | None = None,
        system_prompt: str = "",
        task: str = "chat",
        context_tokens: int = 0,
        max_tokens: int = 220,
        allowed_providers: set[str] | None = None,
    ) -> tuple[list[dict[str, Any]], list[ModelCandidate]]:
        messages: list[dict[str, Any]] = []
        if system_prompt:
            messages.append({"role": "system", "content": system_prompt})
        messages.extend(history or [])
        messages.append({"role": "user", "content": prompt})
        required_context = context_tokens or self._estimated_tokens(
            "\n".join(str(message.get("content", "")) for message in messages)
        ) + max_tokens
        requirements = self._requirements(task, prompt)
        catalog = await self.discover()
        candidates = [
            item for item in catalog
            if item.available and not item.in_cooldown()
            and (allowed_providers is None or item.provider in allowed_providers)
            and (not item.context_tokens or item.context_tokens >= required_context)
            and (
                item.capabilities is None
                or not requirements.intersection({"vision"})
                or "vision" in item.capabilities
            )
        ]
        candidates.sort(
            key=lambda item: (
                -_provider_priority(item.provider),
                self._score(item, requirements, required_context),
            ),
            reverse=True,
        )
        if not candidates:
            raise RuntimeError("No available discovered model satisfies this request")
        return messages, candidates

    async def stream_generate(
        self,
        prompt: str,
        *,
        history: list[dict[str, Any]] | None = None,
        system_prompt: str = "",
        task: str = "voice",
        context_tokens: int = 0,
        max_tokens: int = 220,
        temperature: float = 0.35,
        image_b64: str | None = None,
        image_mime_type: str = "image/jpeg",
        allowed_providers: set[str] | None = None,
    ):
        """True async-generator token streaming from Groq/OpenAI-compatible endpoints."""
        if image_b64:
            result = await self.generate(
                prompt,
                history=history,
                system_prompt=system_prompt,
                task=task,
                context_tokens=context_tokens,
                max_tokens=max_tokens,
                temperature=temperature,
                image_b64=image_b64,
                image_mime_type=image_mime_type,
                allowed_providers=allowed_providers,
            )
            text = result.get("text", "")
            for match in re.finditer(r"\S+\s*", text):
                yield {"token": match.group(0)}
            yield {"done": True, **result}
            return

        effective_task = "vision" if (image_b64 and "vision" not in task.lower() and "image" not in task.lower()) else task
        messages, candidates = await self._build_candidates(
            prompt,
            history=history,
            system_prompt=system_prompt,
            task=effective_task,
            context_tokens=context_tokens,
            max_tokens=max_tokens,
            allowed_providers=allowed_providers,
        )

        errors = []
        session = self._get_session()
        for candidate in candidates:
            if not await self._probe(candidate):
                errors.append(f"{candidate.provider}: capability probe failed")
                continue

            headers: dict[str, str] = {}
            if candidate.auth_header == "Authorization":
                headers["Authorization"] = f"Bearer {candidate.api_key}"
            elif candidate.auth_header:
                headers[candidate.auth_header] = candidate.api_key

            started = time.perf_counter()
            first_token_at: float | None = None
            chunks: list[str] = []
            prompt_tokens = 0
            completion_tokens = 0
            timeout = aiohttp.ClientTimeout(total=30.0)

            try:
                if candidate.transport == "openai":
                    async with session.post(
                        f"{candidate.base_url}/chat/completions",
                        headers=headers,
                        timeout=timeout,
                        json={
                            "model": candidate.id,
                            "messages": messages,
                            "max_tokens": max_tokens,
                            "temperature": temperature,
                            "stream": True,
                            "stream_options": {"include_usage": True},
                        },
                    ) as response:
                        if response.status >= 400:
                            payload = await response.text()
                            raise RuntimeError(f"HTTP {response.status}: {payload[:300]}")
                        ctype = response.headers.get("Content-Type", "")
                        if "text/event-stream" not in ctype.lower():
                            payload = await response.json()
                            text = payload.get("choices", [{}])[0].get("message", {}).get("content", "") or ""
                            usage = payload.get("usage", {})
                            prompt_tokens = _positive_int(usage.get("prompt_tokens"))
                            completion_tokens = _positive_int(usage.get("completion_tokens"))
                            if text:
                                first_token_at = time.perf_counter()
                                chunks.append(text)
                                yield {"token": text}
                        else:
                            async for raw_line in response.content:
                                line = raw_line.decode("utf-8", errors="ignore").strip()
                                if not line.startswith("data:"):
                                    continue
                                data_str = line[5:].strip()
                                if data_str == "[DONE]":
                                    break
                                try:
                                    pkt = json.loads(data_str)
                                except Exception:
                                    continue
                                usage = pkt.get("usage")
                                if isinstance(usage, dict):
                                    prompt_tokens = _positive_int(usage.get("prompt_tokens"), prompt_tokens)
                                    completion_tokens = _positive_int(usage.get("completion_tokens"), completion_tokens)
                                delta = (pkt.get("choices") or [{}])[0].get("delta", {})
                                tok = delta.get("content") or delta.get("reasoning_content") or ""
                                if tok:
                                    if first_token_at is None:
                                        first_token_at = time.perf_counter()
                                    chunks.append(tok)
                                    yield {"token": tok}
                else:
                    result = await self._generate(
                        candidate,
                        messages,
                        max_tokens=max_tokens,
                        temperature=temperature,
                    )
                    text = result.get("text", "")
                    prompt_tokens = _positive_int(result.get("prompt_tokens"))
                    completion_tokens = _positive_int(result.get("completion_tokens"))
                    if text:
                        first_token_at = time.perf_counter()
                        chunks.append(text)
                        yield {"token": text}

                full_text = "".join(chunks).strip()
                if not full_text:
                    raise RuntimeError("Model returned empty stream output")

                elapsed = max(time.perf_counter() - started, 0.001)
                p_tok = prompt_tokens or self._estimated_tokens(
                    "\n".join(str(m.get("content", "")) for m in messages)
                )
                c_tok = completion_tokens or self._estimated_tokens(full_text)
                candidate.tokens_used += p_tok + c_tok
                if c_tok >= 6 or candidate.measured_speed <= 0:
                    candidate.measured_speed = c_tok / elapsed
                if candidate.probe_latency_ms <= 0:
                    candidate.probe_latency_ms = elapsed * 1000
                candidate.failures = 0
                candidate.available = True

                yield {
                    "done": True,
                    "text": full_text,
                    "model": candidate.id,
                    "provider": candidate.provider,
                    "prompt_tokens": p_tok,
                    "completion_tokens": c_tok,
                    "ttft_ms": round(((first_token_at or time.perf_counter()) - started) * 1000, 1),
                    "latency_ms": round(elapsed * 1000, 1),
                    "speed_tok_s": round(candidate.measured_speed, 2),
                }
                return
            except Exception as exc:
                if chunks:
                    # Already streamed partial tokens to caller; do not mix another model's output.
                    raise RuntimeError(f"Stream interrupted mid-response ({candidate.provider}): {exc}") from exc
                _apply_failure_cooldown(candidate, exc)
                errors.append(f"{candidate.provider}: {exc}")
                logger.warning("Selected stream model failed; attempting next suitable candidate: %s", exc)

        raise RuntimeError("All suitable discovered models failed: " + "; ".join(errors))

    async def generate(
        self,
        prompt: str,
        *,
        history: list[dict[str, Any]] | None = None,
        system_prompt: str = "",
        task: str = "chat",
        context_tokens: int = 0,
        max_tokens: int = 220,
        temperature: float = 0.35,
        image_b64: str | None = None,
        image_mime_type: str = "image/jpeg",
        allowed_providers: set[str] | None = None,
    ) -> dict[str, Any]:
        effective_task = "vision" if (image_b64 and "vision" not in task.lower() and "image" not in task.lower()) else task
        messages, candidates = await self._build_candidates(
            prompt,
            history=history,
            system_prompt=system_prompt,
            task=effective_task,
            context_tokens=context_tokens,
            max_tokens=max_tokens,
            allowed_providers=allowed_providers,
        )

        errors = []
        for candidate in candidates:
            if not await self._probe(candidate):
                errors.append(f"{candidate.provider}: capability probe failed")
                continue
            started = time.perf_counter()
            try:
                result = await self._generate(
                    candidate,
                    messages,
                    max_tokens=max_tokens,
                    temperature=temperature,
                    image_b64=image_b64,
                    image_mime_type=image_mime_type,
                )
                text = result.get("text", "").strip()
                if not text:
                    raise RuntimeError("Model returned empty output")
                elapsed = max(time.perf_counter() - started, 0.001)
                prompt_tokens = result.get("prompt_tokens") or self._estimated_tokens(
                    "\n".join(str(m.get("content", "")) for m in messages)
                )
                output_tokens = result.get("completion_tokens") or self._estimated_tokens(text)
                candidate.tokens_used += prompt_tokens + output_tokens
                if output_tokens >= 6 or candidate.measured_speed <= 0:
                    candidate.measured_speed = output_tokens / elapsed
                if candidate.probe_latency_ms <= 0:
                    candidate.probe_latency_ms = elapsed * 1000
                candidate.failures = 0
                candidate.available = True
                return {
                    **result,
                    "text": text,
                    "model": candidate.id,
                    "provider": candidate.provider,
                    "latency_ms": round(elapsed * 1000, 1),
                    "speed_tok_s": round(candidate.measured_speed, 2),
                }
            except Exception as exc:
                _apply_failure_cooldown(candidate, exc)
                errors.append(f"{candidate.provider}: {exc}")
                logger.warning("Selected model failed; attempting next suitable candidate: %s", exc)
        raise RuntimeError("All suitable discovered models failed: " + "; ".join(errors))

    async def benchmark_top_models(
        self,
        force: bool = False,
        target_count: int = 5,
        time_budget_s: float = 5.0,
    ) -> None:
        now = time.monotonic()
        if not force and self._benchmarked_at and now - self._benchmarked_at < 300:
            return
        async with self._benchmark_lock:
            now = time.monotonic()
            if not force and self._benchmarked_at and now - self._benchmarked_at < 300:
                return
            started = time.monotonic()
            catalog = await self.discover(force=force)
            if not catalog:
                return
            ordered = sorted(
                catalog,
                key=lambda c: (-_provider_priority(c.provider), _voice_suitability_bonus(c), -(c.failures)),
                reverse=True,
            )
            verified_count = 0 if force else sum(
                1 for c in ordered if c.last_tested > 0 and c.available and c.measured_speed > 0
            )
            to_probe = [
                c for c in ordered
                if force or not c.last_tested or (time.monotonic() - c.last_tested) >= 300
            ][:15]
            consecutive_failures = 0
            for candidate in to_probe:
                if verified_count >= target_count:
                    break
                if time.monotonic() - started >= time_budget_s:
                    break
                ok = await self._probe(candidate, force=force)
                if ok:
                    verified_count += 1
                    consecutive_failures = 0
                else:
                    consecutive_failures += 1
                    if consecutive_failures >= 6 and verified_count == 0:
                        break
                await asyncio.sleep(0.25 if ok else 0.35)
            self._benchmarked_at = time.monotonic()

    async def ranked_models(self, force: bool = False, limit: int = 10) -> list[dict[str, Any]]:
        catalog = list(self._catalog)
        if not catalog or force:
            catalog = await self.discover(force=force)
        if force:
            await self.benchmark_top_models(force=True, target_count=limit, time_budget_s=5.0)
            catalog = list(self._catalog) or catalog
        elif not self._benchmarked_at or (time.monotonic() - self._benchmarked_at) >= 300:
            if not self._benchmark_lock.locked():
                asyncio.create_task(self.benchmark_top_models(force=False, target_count=limit, time_budget_s=5.0))
        pool = [c for c in catalog if c.available]
        if not pool and catalog:
            pool = list(catalog)
        pool.sort(
            key=lambda item: (
                1 if item.available else 0,
                -_provider_priority(item.provider),
                1 if (item.measured_speed > 0 and (item.reasoning_score or 0) > 0) else 0,
                self._score(item, {"voice"}, 1),
            ),
            reverse=True,
        )
        top_models = pool[:limit]
        return [
            candidate.public_dict(priority=index + 1, active=index == 0)
            for index, candidate in enumerate(top_models)
        ]


def encode_image_bytes(data: bytes) -> str:
    return base64.b64encode(data).decode("ascii")
