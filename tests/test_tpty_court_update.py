import shutil
import tempfile
import unittest
from pathlib import Path

from agents.legal.tpty_court_update import (
    COURT_COMPLEX,
    ChittoorCourtClient,
    ECourtsSearchResult,
    TptyCourtUpdateBackend,
    contains_whole_name,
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


class RecordingECourtsClient:
    def __init__(self):
        self.searched_ids = []

    def search_case(self, case):
        self.searched_ids.append(case["id"])
        return ECourtsSearchResult(
            next_hearing=case["next_hearing"] or "24-12-2026",
            status=case["status"] or "Pending",
            opponent=case["opponent"],
        )


class FakeCourtSelect:
    def __init__(self, page, selector, options):
        self.page = page
        self.selector = selector
        self.options = options
        self.selected = None

    def wait_for(self, state):
        self.page.visible_selects.append(self.selector)

    def locator(self, selector):
        if selector != "option":
            raise AssertionError(f"Unexpected child selector: {selector}")
        return self

    def all_text_contents(self):
        return list(self.options)

    def select_option(self, index):
        self.selected = self.options[index]
        if self.selector == "#est_code":
            self.page.case_type.options = [
                "--Select Case Type--",
                "EP",
                "EP - Execution Petition",
            ]
            self.page.case_type.disabled = False


class FakeCourtPage:
    def __init__(self):
        self.visible_selects = []
        self.complex = FakeCourtSelect(
            self,
            "#est_code",
            ["Select Court Complex", COURT_COMPLEX],
        )
        self.case_type = FakeCourtSelect(
            self,
            "#case_type",
            ["--Select Case Type--"],
        )
        self.case_type.disabled = True
        self.waited_for = []

    def locator(self, selector):
        if selector == "#est_code":
            return self.complex
        if selector == "#case_type":
            return self.case_type
        raise AssertionError(f"Unexpected select: {selector}")

    def wait_for_function(self, _expression, *, arg, timeout):
        self.waited_for.append(arg["selector"])
        if arg["selector"] == "#case_type":
            if self.complex.selected != COURT_COMPLEX:
                raise AssertionError("Case Type was checked before Court Complex was selected.")
            if self.case_type.disabled:
                raise AssertionError("Case Type is still disabled.")


class FakeCourtDetailsPage:
    def __init__(self, rows):
        self.rows = rows

    def evaluate(self, _script):
        return self.rows


class TestTptyCourtUpdateBackend(unittest.TestCase):
    def setUp(self):
        self.temp_dir = tempfile.TemporaryDirectory()
        db_path = Path(self.temp_dir.name) / "tpty_court.db"
        live_path = Path(__file__).resolve().parents[1] / "JarvisDB" / "AgentMode" / "agents" / "legal" / "Tpty Court Update" / "tpty_court.db"
        shutil.copy2(live_path, db_path)
        self.database = TptyCourtDatabase(db_path)

    def tearDown(self):
        self.temp_dir.cleanup()

    def get_case(self, case_type, case_number, year):
        return next(
            case for case in self.database.list_cases()
            if (
                str(case["case_type"]),
                str(case["case_number"]),
                str(case["year"]),
            ) == (str(case_type), str(case_number), str(year))
        )

    def test_case_type_waits_for_the_default_court_complex(self):
        page = FakeCourtPage()
        client = ChittoorCourtClient(timeout_ms=1000)

        client._choose_option(page, "Court Complex", COURT_COMPLEX)
        client._choose_option(page, "Case Type", "EP")

        self.assertEqual(page.waited_for, ["#est_code", "#case_type"])
        self.assertEqual(page.complex.selected, COURT_COMPLEX)
        self.assertEqual(page.case_type.selected, "EP")

    def test_backend_reads_all_initial_records(self):
        backend = TptyCourtUpdateBackend(self.database, FakeECourtsClient(ECourtsSearchResult()))
        cases = backend.read_cases()
        self.assertEqual(len(cases), 6)

    def test_selected_case_run_searches_only_the_requested_id(self):
        client = RecordingECourtsClient()
        backend = TptyCourtUpdateBackend(self.database, client)
        selected = self.database.list_cases()[2]

        result = backend.process_case_by_id(selected["id"])

        self.assertEqual(client.searched_ids, [selected["id"]])
        self.assertEqual(result["summary"]["processed_records"], 1)
        self.assertEqual(result["results"][0]["id"], selected["id"])

    def test_selected_case_run_rejects_unknown_id(self):
        backend = TptyCourtUpdateBackend(self.database, RecordingECourtsClient())
        with self.assertRaises(LookupError):
            backend.process_case_by_id(999999)

    def test_case_processing_reports_each_real_stage_transition(self):
        client = FakeECourtsClient(
            ECourtsSearchResult(
                next_hearing="24-12-2026",
                status="Listed",
                opponent="Nirmala",
            )
        )
        backend = TptyCourtUpdateBackend(self.database, client)
        case = self.get_case("EP", "100038", "2022")
        transitions = []

        backend.process_case(case, on_progress=lambda *event: transitions.append(event))

        self.assertEqual(
            [(stage_id, status) for stage_id, status, *_ in transitions],
            [
                ("06", "Running"), ("06", "Success"),
                ("07", "Running"), ("07", "Success"),
                ("08", "Running"), ("08", "Success"),
                ("09", "Running"), ("09", "Success"),
                ("10", "Running"), ("10", "Success"),
                ("11", "Running"), ("11", "Success"),
                ("12", "Running"), ("12", "Success"),
            ],
        )

    def test_valid_hearing_dates_are_normalized_without_guessing(self):
        self.assertEqual(validate_hearing_date("24-12-2026"), "24-12-2026")
        self.assertEqual(validate_hearing_date("24/12/2026"), "24-12-2026")
        self.assertEqual(validate_hearing_date("2026-12-24"), "24-12-2026")
        self.assertEqual(validate_hearing_date("23-December-2026"), "23-12-2026")
        with self.assertRaises(ValueError):
            validate_hearing_date("not-a-date")

    def test_details_read_next_hearing_from_case_status_header_table(self):
        page = FakeCourtDetailsPage([
            ["First Hearing Date", "Next Hearing Date", "Case Status", "Stage of Case", "Court Number and Judge"],
            ["11-April-2022", "23-December-2026", "Pending", "SP AND EC", "1-III ADDL. DISTRICT JUDGE"],
        ])

        details = ChittoorCourtClient._read_details(page)

        self.assertEqual(details["next_hearing"], "23-December-2026")
        self.assertEqual(validate_hearing_date(details["next_hearing"]), "23-12-2026")
        self.assertEqual(details["status"], "Pending")

    def test_opponent_verification_is_required(self):
        self.assertTrue(contains_whole_name("Nirmala", "Nirmala Devi"))
        self.assertFalse(contains_whole_name("Nirmala", "Different Person"))

    def test_verified_update_is_read_back(self):
        client = FakeECourtsClient(
            ECourtsSearchResult(
                next_hearing="24-12-2026",
                status="Listed",
                opponent="Nirmala",
            )
        )
        backend = TptyCourtUpdateBackend(self.database, client)
        case = self.get_case("EP", "100038", "2022")
        result = backend.process_case(case)
        self.assertEqual(result["status"], "updated")
        self.assertTrue(result["verified"])
        updated = self.get_case("EP", "100038", "2022")
        self.assertEqual(updated["next_hearing"], "24-12-2026")
        self.assertEqual(updated["status"], "Listed")

    def test_opponent_mismatch_never_overwrites_dates(self):
        case = self.get_case("EP", "100038", "2022")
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
        updated = self.get_case("EP", "100038", "2022")
        self.assertEqual(updated["next_hearing"], original_hearing)

    def test_captcha_pauses_without_overwrite(self):
        case = self.get_case("EP", "100038", "2022")
        original_hearing = case["next_hearing"]
        client = FakeECourtsClient(ECourtsSearchResult(captcha_required=True))
        result = TptyCourtUpdateBackend(self.database, client).process_case(case)
        self.assertEqual(result["status"], "paused")
        updated = self.get_case("EP", "100038", "2022")
        self.assertEqual(updated["next_hearing"], original_hearing)

    def test_paused_case_can_resume_after_captcha_result(self):
        case = self.get_case("EP", "100038", "2022")
        pause_client = FakeECourtsClient(ECourtsSearchResult(captcha_required=True))
        backend = TptyCourtUpdateBackend(self.database, pause_client)
        backend.process_case(case)

        resume_client = FakeECourtsClient(
            ECourtsSearchResult(
                next_hearing="24-12-2026",
                status="Listed",
                opponent="Nirmala",
            )
        )
        backend.ecourts_client = resume_client
        resumed = backend.resume_pending_cases()
        self.assertEqual(resumed["summary"]["processed_records"], 1)
        updated = self.get_case("EP", "100038", "2022")
        self.assertEqual(updated["next_hearing"], "24-12-2026")
        self.assertEqual(updated["status"], "Listed")


if __name__ == "__main__":
    unittest.main()
