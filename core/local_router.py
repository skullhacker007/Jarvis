"""Phase 3 Local-First AI Router: Ollama LLM, Faster-Whisper STT, Kokoro->Piper TTS; cloud off by default."""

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
        enable_deepgram: bool | None = None,
        enable_cartesia: bool | None = None,
    ):
        self.local_first = Config.LOCAL_FIRST_MODE if local_first is None else local_first
        self.allow_cloud_fallback = Config.ALLOW_CLOUD_FALLBACK if allow_cloud_fallback is None else allow_cloud_fallback
        self.enable_deepgram = Config.ENABLE_DEEPGRAM if enable_deepgram is None else enable_deepgram
        self.enable_cartesia = Config.ENABLE_CARTESIA if enable_cartesia is None else enable_cartesia

    def route_llm(self, *, manual_cloud_fallback: bool = False, local_available: bool = True) -> RouteDecision:
        if local_available and (self.local_first or not manual_cloud_fallback):
            return RouteDecision(
                modality="llm",
                provider="ollama",
                model=Config.DEFAULT_LOCAL_LLM,
                fallback_provider="cloud" if (manual_cloud_fallback or self.allow_cloud_fallback) else None,
                is_cloud=False,
            )
        if manual_cloud_fallback or self.allow_cloud_fallback:
            return RouteDecision(modality="llm", provider="cloud", model="auto", is_cloud=True)
        return RouteDecision(modality="llm", provider="ollama", model=Config.DEFAULT_LOCAL_LLM, is_cloud=False)

    def route_stt(self, *, manual_cloud_fallback: bool = False, local_available: bool = True) -> RouteDecision:
        if local_available and (self.local_first or not (self.enable_deepgram or manual_cloud_fallback)):
            return RouteDecision(
                modality="stt",
                provider="faster-whisper",
                model=Config.DEFAULT_LOCAL_STT,
                fallback_provider="deepgram" if ((self.enable_deepgram or manual_cloud_fallback) and Config.DEEPGRAM_API_KEY) else None,
                is_cloud=False,
            )
        if (self.enable_deepgram or manual_cloud_fallback) and Config.DEEPGRAM_API_KEY:
            return RouteDecision(modality="stt", provider="deepgram", model="flux-general-en", is_cloud=True)
        return RouteDecision(modality="stt", provider="faster-whisper", model=Config.DEFAULT_LOCAL_STT, is_cloud=False)

    def route_tts(
        self,
        *,
        manual_cloud_fallback: bool = False,
        use_kokoro: bool = False,
        kokoro_available: bool = True,
    ) -> RouteDecision:
        if not self.local_first and (self.enable_cartesia or manual_cloud_fallback) and Config.CARTESIA_API_KEY:
            return RouteDecision(modality="tts", provider="cartesia", model="sonic", fallback_provider="piper", is_cloud=True)
        if (use_kokoro or Config.DEFAULT_LOCAL_TTS.lower() == "kokoro") and kokoro_available:
            return RouteDecision(
                modality="tts",
                provider="kokoro",
                model="kokoro-v1.0.int8.onnx",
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
