import tempfile
import unittest
from pathlib import Path

from agents.legal.high_court_case import HighCourtCaseAgent
from agents.legal.high_court_case_db import HighCourtDatabase
from agents.legal.tirupati_court_case import GoogleSheetsConfigurationError, TirupatiCourtCaseAgent
from agents.legal.company_policies import CompanyPoliciesAgent


class StubRAG:
    def query(self, query):
        return {
            "answer": f"Retrieved context for: {query}",
            "citations": [{"file_name": "policy.md", "page_label": "1", "score": 1.0}],
        }


class StubRouter:
    async def stream_reply(self, *args, **kwargs):
        yield "Policy guidance"
        yield " with a disclaimer."


class UnconfiguredSheetsClient:
    def verify_access(self):
        raise GoogleSheetsConfigurationError("Google Sheets is not configured in this test.")


class TestLegalAgents(unittest.TestCase):
    def test_high_court_agent_returns_plan(self):
        result = HighCourtCaseAgent().execute("review filing deadlines and prepare an action plan")
        self.assertEqual(result["agent_code"], "LEG-01")
        self.assertEqual(result["status"], "ok")
        self.assertIn("plan", result["data"])

    def test_tirupati_agent_uses_rag_and_citations(self):
        result = TirupatiCourtCaseAgent(rag_engine=StubRAG()).execute("hearing status")
        self.assertEqual(result["agent_code"], "LEG-02")
        self.assertEqual(result["status"], "ok")
        self.assertEqual(len(result["citations"]), 1)

    def test_tirupati_monitor_blocks_without_sheets_integration(self):
        result = TirupatiCourtCaseAgent(
            rag_engine=StubRAG(),
            sheet_config=UnconfiguredSheetsClient(),
        ).prepare_hearing_monitor()
        self.assertEqual(result["status"], "blocked")
        self.assertIn("google_sheets_not_configured", result["data"]["reason"])
        self.assertFalse(result["data"]["production_writes"])

    def test_company_policy_agent_returns_guidance(self):
        result = CompanyPoliciesAgent(rag_engine=StubRAG(), llm_router=StubRouter()).execute(
            "What approval is required?"
        )
        self.assertEqual(result["agent_code"], "LEG-03")
        self.assertEqual(result["status"], "ok")
        self.assertIn("Policy guidance", result["response"])
        self.assertEqual(len(result["citations"]), 1)

    def test_empty_requests_are_blocked(self):
        for agent in (
            HighCourtCaseAgent(),
            TirupatiCourtCaseAgent(rag_engine=StubRAG()),
            CompanyPoliciesAgent(rag_engine=StubRAG(), llm_router=StubRouter()),
        ):
            result = agent.execute("")
            self.assertEqual(result["status"], "blocked")

    def test_high_court_database_reads_default_records(self):
        db = HighCourtDatabase()
        records = db.list_cases()
        self.assertGreaterEqual(len(records), 1)
        first = records[0]
        for col in ("id", "type", "number", "year", "opponent", "next", "status"):
            self.assertIn(col, first)
        fetched = db.get_case_by_id(first["id"])
        self.assertEqual(fetched, first)

    def test_high_court_database_rejects_missing_file(self):
        with tempfile.TemporaryDirectory() as tmp_dir:
            with self.assertRaises(FileNotFoundError):
                HighCourtDatabase(Path(tmp_dir) / "missing.db")


if __name__ == "__main__":
    unittest.main()
