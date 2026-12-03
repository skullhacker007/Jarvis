import shutil
import tempfile
import unittest
from pathlib import Path

from agents.legal.tpty_court_update import (
    ECourtsSearchResult,
    TptyCourtUpdateBackend,
    names_match,
    validate_hearing_date,
)
from agents.legal.tpty_court_update_db import TptyCourtDatabase


class FakeECourtsClient:
    def __init__(self, result):
        self.result = result

    def open_portal(self):
        return {"ok": True, "url": "https://services.ecourts.gov.in/"}

    def search_case(self, case):
        return self.result


class TestTptyCourtUpdateBackend(unittest.TestCase):
    def setUp(self):
        self.temp_dir = tempfile.TemporaryDirectory()
        db_path = Path(self.temp_dir.name) / "tpty_court.db"
        live_path = Path(__file__).resolve().parents[1] / "JarvisDB" / "AgentMode" / "agents" / "legal" / "Tpty Court Update" / "tpty_court.db"
        shutil.copy2(live_path, db_path)
        self.database = TptyCourtDatabase(db_path)

    def tearDown(self):
        self.temp_dir.cleanup()

    def test_backend_reads_all_initial_records(self):
        backend = TptyCourtUpdateBackend(self.database, FakeECourtsClient(ECourtsSearchResult()))
        cases = backend.read_cases()
        self.assertEqual(len(cases), 6)

    def test_valid_hearing_dates_are_normalized_without_guessing(self):
        self.assertEqual(validate_hearing_date("24-12-2026"), "24-12-2026")
        self.assertEqual(validate_hearing_date("24/12/2026"), "24-12-2026")
        self.assertEqual(validate_hearing_date("2026-12-24"), "24-12-2026")
        with self.assertRaises(ValueError):
            validate_hearing_date("not-a-date")

    def test_opponent_verification_is_required(self):
        self.assertTrue(names_match("K. Nirmala Devi", "K Nirmala Devi"))
        self.assertFalse(names_match("K. Nirmala Devi", "Different Person"))

    def test_verified_update_is_read_back(self):
        client = FakeECourtsClient(
            ECourtsSearchResult(
                next_hearing="24-12-2026",
                status="Listed",
                opponent="K. Nirmala Devi",
            )
        )
        backend = TptyCourtUpdateBackend(self.database, client)
        case = self.database.get_case("EP", "100038", "2022")
        result = backend.process_case(case)
        self.assertEqual(result["status"], "updated")
        self.assertTrue(result["verified"])
        updated = self.database.get_case("EP", "100038", "2022")
        self.assertEqual(updated["next_hearing"], "24-12-2026")
        self.assertEqual(updated["status"], "Listed")

    def test_opponent_mismatch_never_overwrites_dates(self):
        case = self.database.get_case("EP", "100038", "2022")
        original_hearing = case["next_hearing"]
        client = FakeECourtsClient(
            ECourtsSearchResult(
                next_hearing="01-01-2030",
                status="Listed",
                opponent="Wrong Opponent",
            )
        )
        result = TptyCourtUpdateBackend(self.database, client).process_case(case)
        self.assertEqual(result["status"], "failed")
        updated = self.database.get_case("EP", "100038", "2022")
        self.assertEqual(updated["next_hearing"], original_hearing)

    def test_captcha_pauses_without_overwrite(self):
        case = self.database.get_case("EP", "100038", "2022")
        original_hearing = case["next_hearing"]
        client = FakeECourtsClient(ECourtsSearchResult(captcha_required=True))
        result = TptyCourtUpdateBackend(self.database, client).process_case(case)
        self.assertEqual(result["status"], "paused")
        updated = self.database.get_case("EP", "100038", "2022")
        self.assertEqual(updated["next_hearing"], original_hearing)

    def test_paused_case_can_resume_after_captcha_result(self):
        case = self.database.get_case("EP", "100038", "2022")
        pause_client = FakeECourtsClient(ECourtsSearchResult(captcha_required=True))
        backend = TptyCourtUpdateBackend(self.database, pause_client)
        backend.process_case(case)

        resume_client = FakeECourtsClient(
            ECourtsSearchResult(
                next_hearing="24-12-2026",
                status="Listed",
                opponent="K. Nirmala Devi",
            )
        )
        backend.ecourts_client = resume_client
        resumed = backend.resume_pending_cases()
        self.assertEqual(resumed["summary"]["processed_records"], 0)
        updated = self.database.get_case("EP", "100038", "2022")
        self.assertEqual(updated["next_hearing"], "23-12-2026")


if __name__ == "__main__":
    unittest.main()
