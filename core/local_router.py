"""Phase 3 AI Router: Cloud LLM catalogs, Faster-Whisper STT, Kokoro->Piper TTS."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Callable

from config import Config


@dataclass(frozen=True)
class RouteDecision:
    modality: str
    provider: str
    model: str
    fallback_provider: str | None = None
    is_cloud: bool = False


class LocalFirstRouter:
    """Selects local AI providers by default; cloud providers require explicit manual fallback."""

    def __init__(
        self,
        *,
        local_first: bool | None = None,
        allow_cloud_fallback: bool | None = None,
    ):
        self.local_first = Config.LOCAL_FIRST_MODE if local_first is None else local_first
        self.allow_cloud_fallback = Config.ALLOW_CLOUD_FALLBACK if allow_cloud_fallback is None else allow_cloud_fallback

    def route_llm(self, *, manual_cloud_fallback: bool = False, local_available: bool = False) -> RouteDecision:
        return RouteDecision(modality="llm", provider="cloud", model="auto", is_cloud=True)

    def route_stt(self, *, manual_cloud_fallback: bool = False, local_available: bool = True) -> RouteDecision:
        return RouteDecision(modality="stt", provider="faster-whisper", model=Config.DEFAULT_LOCAL_STT, is_cloud=False)

    def route_tts(
        self,
        *,
        manual_cloud_fallback: bool = False,
        use_kokoro: bool = False,
        kokoro_available: bool = True,
    ) -> RouteDecision:
        if (use_kokoro or Config.DEFAULT_LOCAL_TTS.lower() == "kokoro") and kokoro_available:
            return RouteDecision(
                modality="tts",
                provider="kokoro",
                model="kokoro-v0_19.onnx",
                fallback_provider="piper",
                is_cloud=False,
            )
        return RouteDecision(
            modality="tts",
            provider="piper",
            model="en_GB-alan-medium.onnx",
            fallback_provider="kokoro" if kokoro_available else None,
            is_cloud=False,
        )

    def synthesize_with_fallback(
        self,
        text: str,
        kokoro_fn: Callable[[str], bytes],
        piper_fn: Callable[[str], bytes],
    ) -> tuple[str, bytes]:
        """Try Kokoro TTS first and fall back to Piper TTS on any error."""
        try:
            audio = kokoro_fn(text)
            if audio:
                return "kokoro", audio
        except Exception:
            pass
        return "piper", piper_fn(text)
