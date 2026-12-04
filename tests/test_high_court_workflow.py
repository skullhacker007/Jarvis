import asyncio
import sqlite3
import tempfile
import unittest
from pathlib import Path

from agents.legal.high_court_case import HighCourtCaseAgent, HighCourtWorkflowMonitor
from agents.legal.high_court_case_db import HighCourtDatabase
from agents.legal.high_court_update import HighCourtUpdateBackend, _clean_cell_value, contains_name_tokens
from agents.legal.tpty_court_update import ECourtsSearchResult, validate_hearing_date


def _create_temp_high_court_db(tmp_dir: str) -> Path:
    db_path = Path(tmp_dir) / "high_court_cases.db"
    conn = sqlite3.connect(str(db_path))
    with conn:
        conn.execute(
            'CREATE TABLE "court_cases" ('
            "id INTEGER PRIMARY KEY AUTOINCREMENT, "
            "type TEXT, number INTEGER, year INTEGER, opponent TEXT, next TEXT, status TEXT)"
        )
        conn.execute(
            "INSERT INTO court_cases (id, type, number, year, opponent, next, status) "
            "VALUES (1, 'SA', 1534, 2018, 'Akkul Reddy', '', '')"
        )
    conn.close()
    return db_path


class StubHighCourtClient:
    def __init__(self, result: ECourtsSearchResult):
        self.url = (
            "https://hcservices.ecourts.gov.in/ecourtindiaHC/cases/case_no.php"
            "?state_cd=2&dist_cd=1&court_code=1&stateNm=Andhra%20Pradesh#"
        )
        self._result = result
        self.closed = False

    def start(self):
        self.closed = False

    def close(self):
        self.closed = True

    def search_case(self, case: dict) -> ECourtsSearchResult:
        return self._result


class TestHighCourtWorkflow(unittest.TestCase):
    def test_contains_name_tokens_handles_minor_spelling_variation(self):
        self.assertTrue(
            contains_name_tokens(
                "Akkul Reddy",
                "Dumpa Akkula Reddy Died Per LRs Versus Konda Andharkesary Chowdary",
            )
        )
        self.assertFalse(contains_name_tokens("Akkul Reddy", "Someone Else Versus Another"))

    def test_database_update_case_fields_and_optimistic_guard(self):
        with tempfile.TemporaryDirectory() as tmp_dir:
            db = HighCourtDatabase(_create_temp_high_court_db(tmp_dir))
            ok = db.update_case_fields(
                1,
                {"next": "23-04-2024", "status": "SPECIALLY IDENTIFIED CASES"},
                {"next": "", "status": ""},
            )
            self.assertTrue(ok)
            row = db.get_case_by_id(1)
            self.assertEqual(row["next"], "23-04-2024")
            self.assertEqual(row["status"], "SPECIALLY IDENTIFIED CASES")

            # Optimistic guard rejects stale expected values
            stale = db.update_case_fields(1, {"status": "DISPOSED"}, {"status": ""})
            self.assertFalse(stale)

            with self.assertRaises(ValueError):
                db.update_case_fields(1, {"opponent": "Other"}, {"opponent": "Akkul Reddy"})

    def test_workflow_monitor_updates_db_on_verified_match(self):
        with tempfile.TemporaryDirectory() as tmp_dir:
            db = HighCourtDatabase(_create_temp_high_court_db(tmp_dir))
            client = StubHighCourtClient(
                ECourtsSearchResult(
                    next="23rd April 2024",
                    status="SPECIALLY IDENTIFIED CASES",
                    opponent="Dumpa Akkula Reddy Died Per LRs",
                )
            )
            backend = HighCourtUpdateBackend(database=db, ecourts_client=client)
            agent = HighCourtCaseAgent(court_backend=backend, court_database=db)
            monitor = HighCourtWorkflowMonitor(agent=agent, log_path=Path(tmp_dir) / "hc.jsonl")

            workflow = asyncio.run(monitor.start(1))
            self.assertEqual(workflow["status"], "Complete")
            self.assertEqual(workflow["summary"]["updated_records"], 1)
            row = db.get_case_by_id(1)
            self.assertEqual(row["next"], "23-04-2024")
            self.assertEqual(row["status"], "SPECIALLY IDENTIFIED CASES")

    def test_workflow_monitor_pauses_when_captcha_required(self):
        with tempfile.TemporaryDirectory() as tmp_dir:
            db = HighCourtDatabase(_create_temp_high_court_db(tmp_dir))
            client = StubHighCourtClient(ECourtsSearchResult(captcha_required=True))
            backend = HighCourtUpdateBackend(database=db, ecourts_client=client)
            agent = HighCourtCaseAgent(court_backend=backend, court_database=db)
            monitor = HighCourtWorkflowMonitor(agent=agent, log_path=Path(tmp_dir) / "hc.jsonl")

            workflow = asyncio.run(monitor.start(1))
            self.assertEqual(workflow["status"], "Blocked")
            self.assertEqual(workflow["summary"]["paused_records"], 1)
            stage_07 = next(s for s in workflow["stages"] if s["stage_id"] == "07")
            self.assertEqual(stage_07["status"], "Paused")

    def test_parses_ap_high_court_date_and_stage_format(self):
        self.assertEqual(validate_hearing_date(_clean_cell_value(": 20th June 2014")), "20-06-2014")
        self.assertEqual(_clean_cell_value(": FOR ORDERS OF COURT"), "FOR ORDERS OF COURT")

    def test_browser_closes_on_failure_and_success(self):
        with tempfile.TemporaryDirectory() as tmp_dir:
            db = HighCourtDatabase(_create_temp_high_court_db(tmp_dir))

            fail_client = StubHighCourtClient(ECourtsSearchResult(not_found=True))
            fail_backend = HighCourtUpdateBackend(database=db, ecourts_client=fail_client)
            fail_backend.process_case_by_id(1)
            self.assertTrue(fail_client.closed)

            ok_client = StubHighCourtClient(
                ECourtsSearchResult(next="20th June 2014", status="FOR ORDERS OF COURT")
            )
            ok_backend = HighCourtUpdateBackend(database=db, ecourts_client=ok_client)
            ok_backend.process_case_by_id(1)
            self.assertTrue(ok_client.closed)

    def test_missing_next_date_updates_only_status(self):
        with tempfile.TemporaryDirectory() as tmp_dir:
            db = HighCourtDatabase(_create_temp_high_court_db(tmp_dir))
            client = StubHighCourtClient(
                ECourtsSearchResult(
                    next="Next Date is not given",
                    status="ADMISSION (REVENUE)",
                )
            )
            backend = HighCourtUpdateBackend(database=db, ecourts_client=client)
            agent = HighCourtCaseAgent(court_backend=backend, court_database=db)
            monitor = HighCourtWorkflowMonitor(agent=agent, log_path=Path(tmp_dir) / "hc.jsonl")

            workflow = asyncio.run(monitor.start(1))
            self.assertEqual(workflow["status"], "Complete")
            row = db.get_case_by_id(1)
            self.assertEqual(row["next"], "")
            self.assertEqual(row["status"], "ADMISSION (REVENUE)")


if __name__ == "__main__":
    unittest.main()
