import tempfile
import unittest
from pathlib import Path

from core.permissions import normalize_action
from voice.mode_router import LocalModeRouter


TOOL_ACCURACY_CASES = [
    # (input_text, expected_mode, expected_fast_path)
    ("stop", "command", "stop"),
    ("Stop.", "command", "stop"),
    ("wait", "command", "stop"),
    ("stop jarvis", "command", "stop"),
    ("be quiet", "discussion", None),
    ("silence", "discussion", None),
    ("hello jarvis", "discussion", None),
    ("good morning", "discussion", None),
    ("hi", "discussion", None),
    ("thanks, that's all", "discussion", None),
    ("thank you, that is all", "discussion", None),
    ("close", "discussion", None),
    ("open", "discussion", None),
    ("close Chrome", "command", None),
    ("close notepad", "command", None),
    ("open notepad", "command", "launch_app"),
    ("open calculator", "command", "launch_app"),
    ("what time is it", "command", "time_date"),
    ("today's date", "command", "time_date"),
    ("explain how quantum entanglement works", "discussion", None),
    ("why is the sky blue", "discussion", None),
    ("remember that my favorite color is blue", "command", None),
    ("mute audio", "command", None),
    ("take a screenshot", "discussion", None),
    ("screenshot", "command", None),
    ("git status", "command", None),
    ("maybe something interesting", "discussion", None),
]


class TestToolAccuracy(unittest.TestCase):
    def test_routing_accuracy_at_least_98_percent(self):
        with tempfile.TemporaryDirectory() as td:
            router = LocalModeRouter(log_path=Path(td) / "router.jsonl")
            passed = 0
            failures = []
            for text, exp_mode, exp_fp in TOOL_ACCURACY_CASES:
                dec = router.classify(text)
                if dec.mode == exp_mode and dec.fast_path == exp_fp:
                    passed += 1
                else:
                    failures.append((text, (exp_mode, exp_fp), (dec.mode, dec.fast_path)))
            accuracy = (passed / len(TOOL_ACCURACY_CASES)) * 100.0
            self.assertGreaterEqual(accuracy, 98.0, f"Accuracy {accuracy:.1f}% < 98%: {failures}")

    def test_stop_never_maps_to_close_app(self):
        self.assertNotEqual(normalize_action("stop"), "close_app")
        self.assertEqual(normalize_action("close"), "close_app")


if __name__ == "__main__":
    unittest.main()
