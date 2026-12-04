import os
import shutil
import socket
import subprocess
from pathlib import Path
from typing import Dict, Any


class DevTools:
    """
    Developer productivity & diagnostics toolkit for JARVIS:
    - Git status & diff inspection
    - Project .venv / uv / Node / Cargo environment health checks
    - Local service port checks (5000 TTS, 5006 Playwright, 5007 Pipecat, 5008 LLM)
    - Automated test execution
    """

    def __init__(self, project_root: str | Path | None = None):
        self.root = Path(project_root) if project_root else Path(__file__).resolve().parent.parent

    def _run(self, cmd: list[str], timeout: int = 30) -> Dict[str, Any]:
        try:
            proc = subprocess.run(
                cmd,
                cwd=str(self.root),
                capture_output=True,
                text=True,
                timeout=timeout,
            )
            return {
                "ok": proc.returncode == 0,
                "returncode": proc.returncode,
                "stdout": proc.stdout.strip(),
                "stderr": proc.stderr.strip(),
            }
        except Exception as e:
            return {"ok": False, "returncode": -1, "stdout": "", "stderr": str(e)}

    def git_status(self) -> Dict[str, Any]:
        return self._run(["git", "status", "-sb"])

    def git_diff_stat(self) -> Dict[str, Any]:
        return self._run(["git", "diff", "--stat"])

    def check_port(self, port: int, host: str = "127.0.0.1") -> bool:
        try:
            with socket.create_connection((host, port), timeout=0.4):
                return True
        except Exception:
            return False

    def env_doctor(self) -> Dict[str, Any]:
        venv_py = self.root / ".venv" / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
        return {
            "venv_exists": venv_py.exists(),
            "venv_python": str(venv_py),
            "uv_available": shutil.which("uv") is not None,
            "node_available": shutil.which("node") is not None,
            "cargo_available": shutil.which("cargo") is not None,
            "git_available": shutil.which("git") is not None,
            "services": {
                "playwright_5006": self.check_port(5006),
                "llm_router_5008": self.check_port(5008),
            },
        }

    def run_python_tests(self) -> Dict[str, Any]:
        venv_py = self.root / ".venv" / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
        py = str(venv_py) if venv_py.exists() else "python"
        return self._run([py, "-m", "unittest", "discover", "-s", "tests", "-v"], timeout=60)

    def graph_stats(self) -> Dict[str, Any]:
        from memory.knowledge_graph import KnowledgeGraphEngine
        kg = KnowledgeGraphEngine(
            graph_path=self.root / "data" / "knowledge_graph.json",
            code_graph_path=self.root / "graphify-out" / "graph.json",
        )
        return kg.stats()

    def graph_explain(self, symbol: str, limit: int = 20) -> Dict[str, Any]:
        from memory.knowledge_graph import KnowledgeGraphEngine
        kg = KnowledgeGraphEngine(
            graph_path=self.root / "data" / "knowledge_graph.json",
            code_graph_path=self.root / "graphify-out" / "graph.json",
        )
        return kg.explain_code_node(symbol, limit=limit)

    def graph_path(self, source: str, target: str, max_depth: int = 6) -> Dict[str, Any]:
        from memory.knowledge_graph import KnowledgeGraphEngine
        kg = KnowledgeGraphEngine(
            graph_path=self.root / "data" / "knowledge_graph.json",
            code_graph_path=self.root / "graphify-out" / "graph.json",
        )
        return kg.trace_code_path(source, target, max_depth=max_depth)

    def graph_update(self) -> Dict[str, Any]:
        if shutil.which("graphify") is None:
            return {"ok": False, "returncode": -1, "stdout": "", "stderr": "graphify CLI not installed"}
        return self._run(["graphify", "update", "."], timeout=120)
