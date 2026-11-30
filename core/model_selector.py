import asyncio
import base64
import logging
import math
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
    failures: int = 0
    last_tested: float = 0.0

    def public_dict(self, priority: int = 0, active: bool = False) -> dict[str, Any]:
        return {
            "id": self.id,
            "display_name": f"{self.id} ({self.provider})",
            "provider": self.provider,
            "status": "ONLINE" if self.available else "OFFLINE",
            "priority": priority,
            "context_window": _format_context(self.context_tokens),
            "context_length": self.context_tokens,
            "tokens_used": 0,
            "speed_tok_s": round(self.measured_speed, 2),
            "latency_ms": round(self.probe_latency_ms),
            "is_active": active,
            "parameter_size": "Dynamic",
            "quantization": "Provider managed",
        }


def _format_context(tokens: int) -> str:
    if tokens >= 1_000_000:
        return f"{tokens // 1_000_000}M"
    if tokens >= 1_000:
        return f"{round(tokens / 1_000)}K"
    return str(tokens) if tokens else "Unknown"


def _positive_int(*values: Any) -> int:
    for value in values:
        try:
            parsed = int(value)
        except (TypeError, ValueError):
            continue
        if parsed > 0:
            return parsed
    return 0


class DynamicModelSelector:
    """Discovers provider catalogs and selects from measured, task-suitable models."""

    def __init__(self):
        self._catalog: list[ModelCandidate] = []
        self._catalog_at = 0.0
        self._refresh_lock = asyncio.Lock()
        self._probe_lock = asyncio.Semaphore(4)

    @staticmethod
    def _provider_specs() -> list[dict[str, str]]:
        specs = []
        if Config.ONEAI_API_KEY and Config.ONEAI_BASE_URL:
            specs.append({
                "provider": "ONEAI",
                "transport": "openai",
                "api_key": Config.ONEAI_API_KEY,
                "base_url": Config.ONEAI_BASE_URL,
                "auth_header": "Authorization",
            })
        if Config.OLLAMA_BASE_URL:
            specs.append({
                "provider": "OLLAMA",
                "transport": "ollama",
                "api_key": "",
                "base_url": Config.OLLAMA_BASE_URL,
                "auth_header": "",
            })
        return specs

    async def discover(self, force: bool = False) -> list[ModelCandidate]:
        if not force and self._catalog and time.monotonic() - self._catalog_at < 30:
            return list(self._catalog)
        async with self._refresh_lock:
            if not force and self._catalog and time.monotonic() - self._catalog_at < 30:
                return list(self._catalog)
            timeout = aiohttp.ClientTimeout(total=5)
            async with aiohttp.ClientSession(timeout=timeout) as session:
                tasks = [
                    self._discover_openai(session, spec)
                    for spec in self._provider_specs()
                    if spec["transport"] == "openai"
                ]
                tasks.extend(
                    self._discover_ollama(session, spec)
                    for spec in self._provider_specs()
                    if spec["transport"] == "ollama"
                )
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
                    candidate.failures = old.failures
                    candidate.last_tested = old.last_tested
                    candidate.available = old.available or now - old.last_tested >= 900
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
        started = time.perf_counter()
        async with session.get(f"{spec['base_url']}/models", headers=headers) as response:
            if response.status >= 400:
                logger.info("%s model catalog returned HTTP %s", spec["provider"], response.status)
                return []
            payload = await response.json()
        elapsed = (time.perf_counter() - started) * 1000
        entries = payload.get("data", payload.get("models", [])) if isinstance(payload, dict) else []
        candidates = []
        for entry in entries if isinstance(entries, list) else []:
            if not isinstance(entry, dict):
                continue
            model_id = entry.get("id") or entry.get("name")
            if not isinstance(model_id, str) or not model_id.strip():
                continue
            raw_caps = entry.get("capabilities") or entry.get("supported_capabilities")
            caps = {str(cap).lower() for cap in raw_caps} if isinstance(raw_caps, list) else None
            candidates.append(ModelCandidate(
                id=model_id.strip(),
                provider=spec["provider"],
                transport="openai",
                base_url=spec["base_url"],
                api_key=spec["api_key"],
                auth_header=spec["auth_header"],
                context_tokens=_positive_int(
                    entry.get("context_length"),
                    entry.get("context_window"),
                    entry.get("input_token_limit"),
                ),
                capabilities=caps,
                probe_latency_ms=elapsed,
            ))
        return candidates

    async def _discover_ollama(
        self,
        session: aiohttp.ClientSession,
        spec: dict[str, str],
    ) -> list[ModelCandidate]:
        started = time.perf_counter()
        async with session.get(f"{spec['base_url']}/api/tags") as response:
            if response.status >= 400:
                return []
            payload = await response.json()
        elapsed = (time.perf_counter() - started) * 1000
        candidates = []
        for entry in payload.get("models", []):
            if not isinstance(entry, dict):
                continue
            model_id = entry.get("model") or entry.get("name")
            if not isinstance(model_id, str) or not model_id.strip():
                continue
            details = entry.get("details") or {}
            candidates.append(ModelCandidate(
                id=model_id.strip(),
                provider=spec["provider"],
                transport="ollama",
                base_url=spec["base_url"],
                api_key="",
                context_tokens=_positive_int(
                    entry.get("context_length"),
                    (entry.get("model_info") or {}).get("context_length"),
                ),
                capabilities={str(cap).lower() for cap in entry.get("capabilities", [])}
                if isinstance(entry.get("capabilities"), list) else None,
                probe_latency_ms=elapsed,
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
        speed = candidate.measured_speed / (candidate.measured_speed + 30) if candidate.measured_speed > 0 else 0.5
        latency = candidate.probe_latency_ms
        latency_score = 1 / (1 + latency / 1000) if latency > 0 else 0.5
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
        reasoning = candidate.reasoning_score if candidate.reasoning_score is not None else 0.5
        return (
            0.28 * reasoning
            + 0.24 * speed
            + 0.18 * latency_score
            + 0.18 * context_score
            + 0.12 * capability_score
        ) * availability

    async def _probe(self, candidate: ModelCandidate) -> bool:
        now = time.monotonic()
        if candidate.last_tested and now - candidate.last_tested < 900:
            return candidate.available
        async with self._probe_lock:
            started = time.perf_counter()
            try:
                result = await self._generate(
                    candidate,
                    [{"role": "user", "content": "Calculate 19 multiplied by 23. Reply with only the integer."}],
                    max_tokens=8,
                    temperature=0,
                )
                answer = "".join(result.get("text", "").split())
                candidate.reasoning_score = 1.0 if answer == "437" else (0.5 if answer else 0.0)
                candidate.probe_latency_ms = (time.perf_counter() - started) * 1000
                candidate.available = bool(answer)
                candidate.last_tested = now
            except Exception as exc:
                logger.info("Model capability probe failed for %s: %s", candidate.provider, exc)
                candidate.reasoning_score = 0.0
                candidate.available = False
                candidate.failures += 1
                candidate.last_tested = now
        return candidate.available

    async def _generate(
        self,
        candidate: ModelCandidate,
        messages: list[dict[str, Any]],
        *,
        max_tokens: int,
        temperature: float,
        image_b64: str | None = None,
        image_mime_type: str = "image/jpeg",
    ) -> dict[str, Any]:
        timeout = aiohttp.ClientTimeout(total=90)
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
            async with session.post(
                f"{candidate.base_url}/api/chat",
                json={
                    "model": candidate.id,
                    "messages": user_messages,
                    "stream": False,
                    "options": {"num_predict": max_tokens, "temperature": temperature},
                    "keep_alive": -1,
                },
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
        messages = []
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
            if item.available
            and (allowed_providers is None or item.provider in allowed_providers)
            and (not item.context_tokens or item.context_tokens >= required_context)
            and (
                item.capabilities is None
                or not requirements.intersection({"vision"})
                or "vision" in item.capabilities
            )
        ]
        candidates.sort(
            key=lambda item: self._score(item, requirements, required_context),
            reverse=True,
        )
        if not candidates:
            raise RuntimeError("No available discovered model satisfies this request")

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
                output_tokens = result.get("completion_tokens") or self._estimated_tokens(text)
                candidate.measured_speed = output_tokens / elapsed
                candidate.probe_latency_ms = elapsed * 1000
                candidate.failures = 0
                candidate.available = True
                self._catalog_at = 0
                return {
                    **result,
                    "text": text,
                    "model": candidate.id,
                    "provider": candidate.provider,
                    "latency_ms": round(elapsed * 1000, 1),
                    "speed_tok_s": round(candidate.measured_speed, 2),
                }
            except Exception as exc:
                candidate.failures += 1
                candidate.available = False
                candidate.last_tested = time.monotonic()
                errors.append(f"{candidate.provider}: {exc}")
                logger.warning("Selected model failed; attempting next suitable candidate: %s", exc)
        raise RuntimeError("All suitable discovered models failed: " + "; ".join(errors))

    async def ranked_models(self, force: bool = False) -> list[dict[str, Any]]:
        catalog = await self.discover(force=force)
        candidates = [candidate for candidate in catalog if candidate.available]
        candidates.sort(
            key=lambda item: self._score(item, set(), 1),
            reverse=True,
        )
        return [
            candidate.public_dict(priority=index + 1, active=index == 0)
            for index, candidate in enumerate(candidates)
        ]


def encode_image_bytes(data: bytes) -> str:
    return base64.b64encode(data).decode("ascii")
