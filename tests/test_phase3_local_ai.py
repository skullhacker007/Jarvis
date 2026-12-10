"""Phase 3 Local AI tests: local-first routing, cloud off by default, manual fallback, Kokoro->Piper fallback."""

import unittest

from config import Config
from core.local_router import LocalFirstRouter


class TestPhase3LocalAI(unittest.TestCase):
    def test_cloud_providers_off_by_default(self):
        self.assertFalse(Config.LOCAL_FIRST_MODE)
        self.assertTrue(Config.ALLOW_CLOUD_FALLBACK)
        self.assertEqual(Config.DEFAULT_LOCAL_TTS, "kokoro")

    def test_local_first_routing_defaults(self):
        router = LocalFirstRouter(
            local_first=True,
            allow_cloud_fallback=False,
        )
        llm = router.route_llm()
        stt = router.route_stt()
        tts = router.route_tts()

        self.assertEqual(llm.provider, "cloud")
        self.assertEqual(llm.model, "auto")
        self.assertTrue(llm.is_cloud)

        self.assertEqual(stt.provider, "faster-whisper")
        self.assertIsNone(stt.fallback_provider)

        self.assertEqual(tts.provider, "kokoro")
        self.assertEqual(tts.fallback_provider, "piper")

    def test_manual_cloud_fallback_opt_in(self):
        router = LocalFirstRouter(local_first=False, allow_cloud_fallback=True)
        llm_cloud = router.route_llm()
        self.assertEqual(llm_cloud.provider, "cloud")
        self.assertTrue(llm_cloud.is_cloud)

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
