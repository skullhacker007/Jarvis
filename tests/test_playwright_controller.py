import os
import sys
import tempfile
import unittest
from pathlib import Path

PROJECT_ROOT = Path(__file__).resolve().parent.parent
if str(PROJECT_ROOT) not in sys.path:
    sys.path.insert(0, str(PROJECT_ROOT))

from tools.playwright_browser import PlaywrightController


class TestPlaywrightControllerExtended(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        self.ctrl = PlaywrightController()

    async def asyncTearDown(self):
        await self.ctrl.shutdown()

    async def test_launch_headless_inspect_form_upload_and_screenshot(self):
        res = await self.ctrl.execute({
            "action": "launch_browser",
            "browser": "chromium",
            "headless": True,
        })
        self.assertTrue(res.get("ok"), res)
        self.assertTrue(res.get("headless"))

        page = self.ctrl._active_page()
        await page.set_content("""
            <html><head><title>Jarvis Test Form</title></head>
            <body>
                <h1>Control Test</h1>
                <form id="f">
                    <input id="name" name="name" placeholder="Full Name" />
                    <select id="role" name="role">
                        <option value="dev">Developer</option>
                        <option value="admin">Admin</option>
                    </select>
                    <input type="checkbox" id="agree" name="agree" />
                    <input type="file" id="upload" name="upload" />
                    <button type="button" id="btn" onclick="document.getElementById('out').innerText='submitted:'+document.getElementById('name').value">Submit</button>
                </form>
                <div id="out"></div>
                <div style="height:2000px">spacer</div>
            </body></html>
        """)

        inspect_res = await self.ctrl.execute({"action": "browser_inspect"})
        self.assertTrue(inspect_res.get("ok"), inspect_res)
        self.assertEqual(inspect_res.get("title"), "Jarvis Test Form")
        self.assertGreaterEqual(len(inspect_res.get("inputs", [])), 3)
        self.assertGreaterEqual(len(inspect_res.get("buttons", [])), 1)

        form_res = await self.ctrl.execute({
            "action": "browser_fill_form",
            "fields": {
                "#name": "Tony Stark",
                "#role": "admin",
                "#agree": True,
            },
        })
        self.assertTrue(form_res.get("ok"), form_res)

        click_res = await self.ctrl.execute({"action": "browser_click", "selector": "#btn"})
        self.assertTrue(click_res.get("ok"), click_res)

        read_res = await self.ctrl.execute({"action": "browser_read"})
        self.assertIn("submitted:Tony Stark", read_res.get("content", ""))

        scroll_res = await self.ctrl.execute({"action": "browser_scroll", "direction": "down", "amount": 400})
        self.assertTrue(scroll_res.get("ok"), scroll_res)

        with tempfile.NamedTemporaryFile(delete=False, suffix=".txt") as tmp:
            tmp.write(b"jarvis upload test")
            tmp_path = tmp.name
        try:
            up_res = await self.ctrl.execute({
                "action": "browser_upload",
                "selector": "#upload",
                "file_path": tmp_path,
            })
            self.assertTrue(up_res.get("ok"), up_res)
        finally:
            os.unlink(tmp_path)

        shot_res = await self.ctrl.execute({"action": "browser_screenshot"})
        self.assertTrue(shot_res.get("ok"), shot_res)
        self.assertTrue(len(shot_res.get("frame_b64", "")) > 100)


if __name__ == "__main__":
    unittest.main()
