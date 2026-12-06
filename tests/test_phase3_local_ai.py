"""Phase 3 Local AI tests: local-first routing, cloud off by default, manual fallback, Kokoro->Piper fallback."""

import unittest

from config import Config
from core.local_router import LocalFirstRouter


class TestPhase3LocalAI(unittest.TestCase):
    def test_cloud_providers_off_by_default(self):
        self.assertTrue(Config.LOCAL_FIRST_MODE)
        self.assertFalse(Config.ALLOW_CLOUD_FALLBACK)
        self.assertFalse(Config.ENABLE_DEEPGRAM)
        self.assertFalse(Config.ENABLE_CARTESIA)
        self.assertEqual(Config.DEFAULT_LOCAL_LLM, "llama3.2:3b")

    def test_local_first_routing_defaults(self):
        router = LocalFirstRouter(
            local_first=True,
            allow_cloud_fallback=False,
            enable_deepgram=False,
            enable_cartesia=False,
        )
        llm = router.route_llm()
        stt = router.route_stt()
        tts = router.route_tts()

        self.assertEqual(llm.provider, "ollama")
        self.assertEqual(llm.model, "llama3.2:3b")
        self.assertIsNone(llm.fallback_provider)
        self.assertFalse(llm.is_cloud)

        self.assertEqual(stt.provider, "faster-whisper")
        self.assertIsNone(stt.fallback_provider)

        self.assertEqual(tts.provider, "piper")
        self.assertEqual(tts.fallback_provider, "kokoro")

        tts_kokoro = router.route_tts(use_kokoro=True)
        self.assertEqual(tts_kokoro.provider, "kokoro")
        self.assertEqual(tts_kokoro.fallback_provider, "piper")

    def test_manual_cloud_fallback_opt_in(self):
        router = LocalFirstRouter(local_first=True, allow_cloud_fallback=False)
        llm_local_down = router.route_llm(manual_cloud_fallback=True, local_available=False)
        self.assertEqual(llm_local_down.provider, "cloud")
        self.assertTrue(llm_local_down.is_cloud)

        llm_blocked = router.route_llm(manual_cloud_fallback=False, local_available=False)
        self.assertEqual(llm_blocked.provider, "ollama")
        self.assertFalse(llm_blocked.is_cloud)

    def test_kokoro_to_piper_fallback(self):
        router = LocalFirstRouter()

        def failing_kokoro(_text: str) -> bytes:
            raise RuntimeError("kokoro unavailable")

        def working_piper(_text: str) -> bytes:
            return b"RIFF_PIPER_WAV"

        engine, data = router.synthesize_with_fallback("Hello", failing_kokoro, working_piper)
        self.assertEqual(engine, "piper")
        self.assertEqual(data, b"RIFF_PIPER_WAV")


if __name__ == "__main__":
    unittest.main()
