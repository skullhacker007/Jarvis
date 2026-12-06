"""Phase 0 baseline smoke tests for core JARVIS modules and artifacts."""

import importlib
import os
import unittest


class TestBaselineSmoke(unittest.TestCase):
    """Lightweight import and artifact smoke tests (no network or side effects)."""

    CORE_MODULES = [
        "core.context",
        "core.llm_client",
        "core.local_auth",
        "core.model_selector",
        "core.persona",
        "core.skills_registry",
        "core.speculative",
        "core.swarm_engine",
        "core.task_planner",
        "core.telemetry",
        "core.url_safety",
        "memory.memory_manager",
        "tools.playwright_browser",
        "tools.web_search",
        "voice.audio_enhancer",
        "voice.tts_piper",
        "voice.pipecat_voice_agent",
    ]

    def test_core_modules_import_cleanly(self):
        import sys
        from unittest.mock import patch

        for mod_name in self.CORE_MODULES:
            with self.subTest(module=mod_name):
                with patch.object(sys, "argv", ["unittest"]):
                    mod = importlib.import_module(mod_name)
                    self.assertIsNotNone(mod)

    def test_jarvis_exe_present(self):
        root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
        exe_path = os.path.join(root, "Jarvis.exe")
        self.assertTrue(os.path.isfile(exe_path), f"Missing {exe_path}")

    def test_audio_enhancer_passthrough_smoke(self):
        from voice.audio_enhancer import AudioEnhancer

        enhancer = AudioEnhancer()
        pcm = b"\x00\x00" * 160
        out = enhancer.process_frame(pcm) if hasattr(enhancer, "process_frame") else pcm
        self.assertIsInstance(out, (bytes, bytearray))


if __name__ == "__main__":
    unittest.main()
