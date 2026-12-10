import asyncio
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import numpy as np

from core.local_auth import (
    build_aiohttp_security_middleware,
    get_local_auth_token,
    is_allowed_origin,
    verify_token,
)
from core.skills_registry import CustomSkill, SkillsRegistry
from core.swarm_engine import SwarmEngine
from core.url_safety import validate_public_http_url
from voice.ecapa_verifier import AntiSpoofDetector, EcapaSpeakerVerifier


class TestSecurityAndRegressions(unittest.TestCase):
    def test_local_auth_token_and_origin_allowlist(self):
        token = get_local_auth_token()
        self.assertGreaterEqual(len(token), 32)
        self.assertTrue(verify_token(token))
        self.assertFalse(verify_token("wrong-token"))
        self.assertFalse(verify_token(""))

        self.assertTrue(is_allowed_origin("http://tauri.localhost"))
        self.assertTrue(is_allowed_origin("https://tauri.localhost"))
        self.assertFalse(is_allowed_origin("https://evil.example.com"))
        self.assertFalse(is_allowed_origin("*"))
        self.assertFalse(is_allowed_origin("null"))

    def test_aiohttp_security_middleware_blocks_unauthenticated(self):
        from aiohttp import web
        from aiohttp.test_utils import TestClient, TestServer

        async def run_check():
            app = web.Application(middlewares=[build_aiohttp_security_middleware(public_paths=("/health",))])

            async def ok_handler(_req):
                return web.json_response({"ok": True})

            app.router.add_get("/health", ok_handler)
            app.router.add_post("/chat", ok_handler)

            async with TestClient(TestServer(app)) as client:
                r_health = await client.get("/health")
                self.assertEqual(r_health.status, 200)

                r_unauth = await client.post("/chat", json={"prompt": "hi"})
                self.assertEqual(r_unauth.status, 401)

                tok = get_local_auth_token()
                r_query_http = await client.post(f"/chat?token={tok}", json={"prompt": "hi"})
                self.assertEqual(r_query_http.status, 401)

                r_bad_origin = await client.options("/chat", headers={"Origin": "https://evil.example"})
                self.assertEqual(r_bad_origin.status, 403)

                r_auth = await client.post(
                    "/chat",
                    json={"prompt": "hi"},
                    headers={"Authorization": f"Bearer {tok}", "Origin": "http://tauri.localhost"},
                )
                self.assertEqual(r_auth.status, 200)
                self.assertEqual(r_auth.headers.get("Access-Control-Allow-Origin"), "http://tauri.localhost")

        asyncio.run(run_check())

    def test_skills_registry_blocks_path_traversal(self):
        with tempfile.TemporaryDirectory() as tmp:
            reg = SkillsRegistry(skills_dir=Path(tmp))
            for bad_id in ("../escape", "..\\escape", "a/b", "bad.id", ""):
                ok = reg.register_skill(
                    CustomSkill(
                        skill_id=bad_id,
                        name="Bad",
                        description="Test",
                        triggers=["bad"],
                        action="run_cmd",
                        target_template="echo hi",
                    )
                )
                self.assertFalse(ok, f"Should reject skill_id={bad_id!r}")

            ok_good = reg.register_skill(
                CustomSkill(
                    skill_id="safe_skill-1",
                    name="Safe",
                    description="Test",
                    triggers=["safe"],
                    action="run_cmd",
                    target_template="echo hi",
                )
            )
            self.assertTrue(ok_good)
            self.assertTrue((Path(tmp) / "safe_skill-1.json").exists())

    def test_ssrf_url_validation(self):
        for bad_url in (
            "http://127.0.0.1:5008/health",
            "http://localhost:8080/",
            "http://169.254.169.254/latest/meta-data/",
            "http://10.0.0.1/admin",
            "http://192.168.1.1/",
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
        ):
            ok, _ = validate_public_http_url(bad_url)
            self.assertFalse(ok, f"Should block SSRF URL: {bad_url}")

        ok, _ = validate_public_http_url("https://example.com/article")
        self.assertTrue(ok)

        with patch("core.url_safety.socket.getaddrinfo", side_effect=OSError("DNS fail")):
            import socket
            with patch("core.url_safety.socket.getaddrinfo", side_effect=socket.gaierror("DNS fail")):
                ok_dns, _ = validate_public_http_url("https://unresolvable.invalid/path")
                self.assertFalse(ok_dns)

    def test_ecapa_and_antispoof_fail_closed(self):
        short_pcm = np.zeros(100, dtype=np.int16)
        is_live, _score, _msg = AntiSpoofDetector.check_liveness(short_pcm)
        self.assertFalse(is_live)

        with patch("voice.ecapa_verifier.os.path.exists", return_value=True):
            verifier = EcapaSpeakerVerifier.__new__(EcapaSpeakerVerifier)
            verifier.threshold = 0.65
            verifier._owner_emb = None
            verifier._classifier = None
            ok, _conf, _msg = verifier.verify(np.zeros(16000, dtype=np.int16))
            self.assertFalse(ok)

        with patch("voice.ecapa_verifier.os.path.exists", return_value=False):
            verifier = EcapaSpeakerVerifier.__new__(EcapaSpeakerVerifier)
            verifier.threshold = 0.65
            verifier._owner_emb = None
            verifier._classifier = None
            ok_strict, conf_strict, _msg_strict = verifier.verify(
                np.zeros(16000, dtype=np.int16), require_enrolled=True
            )
            self.assertFalse(ok_strict)
            self.assertEqual(conf_strict, 0.0)

    def test_swarm_unique_ids_and_non_destructive_init(self):
        with tempfile.TemporaryDirectory() as tmp:
            db_path = Path(tmp) / "swarm.db"
            engine = SwarmEngine(project_root=Path(tmp), db_path=db_path)

            async def dispatch_two():
                return await asyncio.gather(
                    engine.dispatch_task(title="Task A", dept_id="strategy", requires_approval=True),
                    engine.dispatch_task(title="Task B", dept_id="strategy", requires_approval=True),
                )

            r1, r2 = asyncio.run(dispatch_two())
            self.assertTrue(r1["ok"] and r2["ok"])
            self.assertNotEqual(r1["taskId"], r2["taskId"])
            self.assertNotEqual(r1["approvalId"], r2["approvalId"])
            del engine
            import gc
            gc.collect()

    def test_company_policies_inside_running_loop(self):
        from agents.legal.company_policies import CompanyPoliciesAgent

        class StubRAG:
            def query(self, q):
                return {"answer": "ctx", "citations": []}

        class StubRouter:
            async def stream_reply(self, *args, **kwargs):
                yield "Policy OK"

        async def call_inside_loop():
            return CompanyPoliciesAgent(rag_engine=StubRAG(), llm_router=StubRouter()).execute("Leave policy?")

        res = asyncio.run(call_inside_loop())
        self.assertEqual(res["status"], "ok")
        self.assertEqual(res["response"], "Policy OK")


if __name__ == "__main__":
    unittest.main()
