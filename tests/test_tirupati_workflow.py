import asyncio
import json
import tempfile
import unittest
from pathlib import Path
from urllib.parse import unquote

import httpx

from config import Config
from agents.legal.tirupati_court_case import (
    EXPECTED_HEADERS,
    GoogleSheetsClient,
    GoogleSheetsAPIError,
    GoogleSheetsHeaderError,
    GoogleSheetsProtectedColumnError,
    GoogleSheetsRowChangedError,
    GoogleSheetsVerificationError,
    TirupatiWorkflowMonitor,
    WORKFLOW_STAGES,
    validate_case_headers,
    validate_case_records,
)


class EventSocket:
    closed = False

    def __init__(self):
        self.events = []

    async def send_json(self, event):
        self.events.append(event)


class FakeCourtBackend:
    def open_ecourts(self):
        return {"ok": True, "url": "https://example.test/court"}


class ReadyAgent:
    def __init__(self, case=None):
        self.case = case or {
            "id": 7,
            "type": "CC",
            "number": "123",
            "year": "2026",
            "opponent": "Test Opponent",
        }
        self.court_backend = FakeCourtBackend()
        self.processed_case_ids = []

    def get_court_case(self, case_id):
        return self.case if case_id == self.case["id"] else None

    def process_court_update(self, case_id, on_progress=None):
        self.processed_case_ids.append(case_id)
        for stage_id, message in (
            ("05", "Court portal opened"),
            ("06", "Court search returned a result"),
            ("07", "No CAPTCHA pause was required"),
            ("08", "Opponent identity verified"),
            ("09", "Next date extracted"),
            ("10", "Hearing date and case status validated"),
            ("11", "Court record update step completed"),
            ("12", "Court record read-back verified"),
        ):
            on_progress(stage_id, "Running", message)
            on_progress(stage_id, "Success", message)
        return {
            "summary": {
                "processed_records": 1,
                "verified_cases": 1,
                "updated_records": 1,
                "no_change_records": 0,
                "failed_records": 0,
                "paused_records": 0,
            },
            "results": [{"id": case_id, "status": "updated"}],
        }


class MockSheetsAPI:
    def __init__(self, mutate_readonly_on_write=False, suppress_write=False, fail_write=False):
        self.headers = list(EXPECTED_HEADERS)
        self.rows = [
            list(EXPECTED_HEADERS),
            ["1", "Test Court", "CC", "12", "2026", "Test Opponent", "", "Pending"],
        ]
        self.writes = []
        self.readonly_mutates = mutate_readonly_on_write
        self.suppress_write = suppress_write
        self.fail_write = fail_write
        self.calls = 0
        self.client = httpx.Client(transport=httpx.MockTransport(self.handle))

    def handle(self, request):
        self.calls += 1
        path = unquote(request.url.path)
        if request.method == "GET" and path.endswith("/v4/spreadsheets/test-sheet"):
            return httpx.Response(200, json={"sheets": [{"properties": {"title": "Case Log"}}]})

        if "/values/" not in path:
            return httpx.Response(404, json={"error": "not found"})
        value_range = path.split("/values/", 1)[1]
        if request.method == "GET":
            if value_range.endswith("!1:1"):
                return httpx.Response(200, json={"values": [self.headers]})
            if value_range.endswith("!A:H"):
                return httpx.Response(200, json={"values": self.rows})
            if value_range.endswith("!A2:H2"):
                return httpx.Response(200, json={"values": [self.rows[1]]})
            return httpx.Response(404, json={"error": "unknown range"})

        if request.method == "PUT":
            self.writes.append(value_range)
            if self.fail_write:
                return httpx.Response(500, json={"error": "failed"})
            if not self.suppress_write:
                cell = value_range.rsplit("!", 1)[1]
                column = cell[0]
                index = ord(column) - ord("A")
                value = json.loads(request.content)["values"][0][0]
                self.rows[1][index] = str(value)
                if self.readonly_mutates:
                    self.rows[1][0] = "changed"
            return httpx.Response(200, json={"updatedRange": value_range})
        return httpx.Response(405)

    def sheets_client(self):
        return GoogleSheetsClient(
            spreadsheet_id="test-sheet",
            http_client=self.client,
            access_token="unit-test-token",
        )


class TestTirupatiWorkflowMonitor(unittest.TestCase):
    def create_monitor(self, log_path):
        return TirupatiWorkflowMonitor(agent=ReadyAgent(), log_path=log_path)

    def test_pipeline_definitions_follow_requested_order(self):
        self.assertEqual(
            [stage[1] for stage in WORKFLOW_STAGES],
            [
                "Start",
                "Case Selection",
                "Data Validation",
                "Court Identification",
                "eCourts Access",
                "Case Search",
                "CAPTCHA Verification",
                "Case Verification",
                "Next Date Extraction",
                "Date Validation",
                "Court Record Update",
                "Update Verification",
                "Final Report",
                "Complete",
            ],
        )

    def test_run_processes_only_the_selected_case_and_publishes_all_actual_stages(self):
        with tempfile.TemporaryDirectory() as temp_dir:
            log_path = Path(temp_dir) / "workflow.jsonl"
            agent = ReadyAgent()
            monitor = TirupatiWorkflowMonitor(agent=agent, log_path=log_path)
            workflow = asyncio.run(monitor.start(7))

            self.assertEqual(agent.processed_case_ids, [7])
            self.assertEqual(workflow["case"]["id"], 7)
            self.assertEqual(workflow["case_reference"], "S.No 7 · Number 123")
            self.assertEqual(workflow["status"], "Complete")
            self.assertTrue(all(stage["status"] == "Success" for stage in workflow["stages"]))

            entries = [json.loads(line) for line in log_path.read_text(encoding="utf-8").splitlines()]
            self.assertTrue(entries)
            self.assertTrue(all(entry["timestamp"].endswith("+05:30") for entry in entries))

    def test_websocket_receives_live_stage_events_for_selected_case(self):
        async def run():
            with tempfile.TemporaryDirectory() as temp_dir:
                monitor = TirupatiWorkflowMonitor(
                    agent=ReadyAgent(),
                    log_path=Path(temp_dir) / "workflow.jsonl",
                )
                socket = EventSocket()
                await monitor.subscribe(socket)
                workflow = await monitor.start(7)
                return socket.events, workflow

        events, workflow = asyncio.run(run())
        stage_events = [event for event in events if event["type"] == "workflow.stage"]
        self.assertTrue(stage_events)
        self.assertEqual(stage_events[-1]["stage_id"], "14")
        self.assertEqual(stage_events[-1]["status"], "Success")
        for event in stage_events:
            self.assertIn("workflow_id", event)
            self.assertIn("start_timestamp", event)
            self.assertIn("end_timestamp", event)
            self.assertIn("duration_ms", event)
            self.assertIn("error_message", event)
        self.assertEqual(stage_events[-1]["workflow_id"], workflow["workflow_id"])

    def test_missing_selected_case_is_rejected_without_processing_any_case(self):
        with tempfile.TemporaryDirectory() as temp_dir:
            agent = ReadyAgent()
            monitor = TirupatiWorkflowMonitor(agent=agent, log_path=Path(temp_dir) / "workflow.jsonl")
            with self.assertRaises(LookupError):
                asyncio.run(monitor.start(999))
        self.assertEqual(agent.processed_case_ids, [])
        self.assertEqual(monitor.snapshot()["workflows"], [])

    def test_invalid_selected_case_stops_before_portal_or_search(self):
        with tempfile.TemporaryDirectory() as temp_dir:
            agent = ReadyAgent(case={
                "id": 7,
                "type": "CC",
                "number": "123",
                "year": "2026",
                "opponent": "",
            })
            monitor = TirupatiWorkflowMonitor(agent=agent, log_path=Path(temp_dir) / "workflow.jsonl")
            workflow = asyncio.run(monitor.start(7))
        self.assertEqual(workflow["status"], "Failed")
        self.assertEqual(workflow["stages"][2]["status"], "Failed")
        self.assertTrue(all(stage["status"] == "Pending" for stage in workflow["stages"][3:12]))
        self.assertEqual(agent.processed_case_ids, [])

    def test_initial_snapshot_marks_only_unstarted_stages_pending(self):
        with tempfile.TemporaryDirectory() as temp_dir:
            snapshot = self.create_monitor(Path(temp_dir) / "workflow.jsonl").snapshot()
        self.assertEqual(snapshot["workflows"], [])
        self.assertEqual(len(snapshot["stages"]), 14)
        self.assertTrue(all(stage["status"] == "Pending" for stage in snapshot["stages"]))

    def test_headers_must_be_unique_and_map_to_a_through_h(self):
        self.assertEqual(validate_case_headers([f" {header.lower()} " for header in EXPECTED_HEADERS]), EXPECTED_HEADERS)
        invalid_headers = [
            EXPECTED_HEADERS[:-1],
            (*EXPECTED_HEADERS, "Status"),
            (*EXPECTED_HEADERS, "", "Next"),
            ("S.NO", "Court", "Number", "Type", "Year", "Opponent", "Next", "Status"),
        ]
        for headers in invalid_headers:
            with self.subTest(headers=headers), self.assertRaises(GoogleSheetsHeaderError):
                validate_case_headers(headers)

    def test_dynamic_rows_are_classified_for_duplicates_and_missing_required_fields(self):
        records = [
            {"row_number": 2, "values": ["1", "Test Court", "CC", "12", "2026", "", "", ""]},
            {"row_number": 3, "values": ["1", "Test Court", "CC", "12", "2026", "", "", ""]},
            {"row_number": 4, "values": ["3", "Test Court", "CC", "14", "", "", "", ""]},
        ]
        validated, counts = validate_case_records(records)
        self.assertEqual([item["processing_status"] for item in validated], ["Manual Review", "Manual Review", "Skipped"])
        self.assertEqual(counts, {"eligible_records": 0, "manual_review_records": 2, "skipped_records": 1})

    def test_update_writes_one_g_or_h_cell_and_verifies_readback(self):
        api = MockSheetsAPI()
        client = api.sheets_client()
        dataset = client.read_all_records()
        row = dataset["records"][0]

        date_result = client.update_cell(
            dataset["worksheet_title"], row["row_number"], "G", "10-12-2026", row["values"][:6], row["values"][6]
        )
        status_result = client.update_cell(
            dataset["worksheet_title"], row["row_number"], "H", "Verified", row["values"][:6], row["values"][7]
        )

        self.assertTrue(date_result["verified"])
        self.assertTrue(status_result["verified"])
        self.assertEqual(api.writes, ["'Case Log'!G2", "'Case Log'!H2"])
        self.assertEqual(api.rows[1][:6], row["values"][:6])

    def test_api_read_discovers_all_live_rows(self):
        api = MockSheetsAPI()
        api.rows.append(["2", "Test Court", "CC", "13", "2026", "", "11-12-2026", "Pending"])
        dataset = api.sheets_client().read_all_records()
        self.assertEqual(dataset["worksheet_title"], "Case Log")
        self.assertEqual([row["row_number"] for row in dataset["records"]], [2, 3])
        self.assertEqual(dataset["records"][1]["type"], "CC")
        self.assertEqual(dataset["records"][1]["number"], "13")
        self.assertEqual(dataset["records"][1]["next"], "11-12-2026")

    def test_columns_a_to_f_are_blocked_before_any_google_api_call(self):
        api = MockSheetsAPI()
        client = api.sheets_client()
        with self.assertRaises(GoogleSheetsProtectedColumnError):
            client.update_cell(
                "Case Log",
                2,
                "A",
                "forbidden",
                ["1", "Test Court", "CC", "12", "2026", "Test Opponent"],
            )
        self.assertEqual(api.calls, 0)

    def test_write_refuses_changed_rows_and_verification_mismatches(self):
        api = MockSheetsAPI()
        client = api.sheets_client()
        dataset = client.read_all_records()
        row = dataset["records"][0]
        changed_identity = ["wrong", *row["values"][1:6]]
        with self.assertRaises(GoogleSheetsRowChangedError):
            client.update_cell("Case Log", 2, "G", "10-12-2026", changed_identity, row["values"][6])
        self.assertEqual(api.writes, [])

        api.readonly_mutates = True
        with self.assertRaises(GoogleSheetsVerificationError):
            client.update_cell("Case Log", 2, "G", "10-12-2026", row["values"][:6], row["values"][6])
        self.assertEqual(api.writes, ["'Case Log'!G2"])

    def test_write_failure_or_mismatched_readback_is_never_reported_verified(self):
        for api in (MockSheetsAPI(suppress_write=True), MockSheetsAPI(fail_write=True)):
            client = api.sheets_client()
            row = client.read_all_records()["records"][0]
            with self.subTest(fail_write=api.fail_write), self.assertRaises(
                GoogleSheetsAPIError if api.fail_write else GoogleSheetsVerificationError
            ):
                client.update_cell("Case Log", 2, "H", "Verified", row["values"][:6], row["values"][7])

    def test_write_refuses_a_newer_g_or_h_value_before_calling_write_api(self):
        for column, index in (("G", 6), ("H", 7)):
            api = MockSheetsAPI()
            client = api.sheets_client()
            row = client.read_all_records()["records"][0]
            api.rows[1][index] = "newer value"
            with self.subTest(column=column), self.assertRaises(GoogleSheetsRowChangedError):
                client.update_cell(
                    "Case Log", 2, column, "old planned value", row["values"][:6], row["values"][index]
                )
            self.assertEqual(api.writes, [])

    @unittest.skipUnless(
        Config.GOOGLE_SHEETS_TEST_ID,
        "Set GOOGLE_SHEETS_TEST_ID to a separate, pre-populated test spreadsheet to run live API writes.",
    )
    def test_live_sheets_round_trip_uses_separate_test_spreadsheet(self):
        self.assertNotEqual(Config.GOOGLE_SHEETS_TEST_ID, Config.GOOGLE_SHEET_ID)
        client = GoogleSheetsClient(spreadsheet_id=Config.GOOGLE_SHEETS_TEST_ID)
        dataset = client.read_all_records()
        self.assertTrue(dataset["records"], "Pre-populate the test sheet with one unique test case row.")
        row = dataset["records"][0]
        validated, _ = validate_case_records(dataset["records"])
        self.assertEqual(validated[0]["processing_status"], "Eligible")
        original_g, original_h = row["next"], row["status"]
        test_date, test_status = "SHEETS-ROUNDTRIP-TEST", "TEST ONLY"
        try:
            client.update_cell(
                dataset["worksheet_title"], row["row_number"], "G", test_date, row["values"][:6], original_g
            )
            client.update_cell(
                dataset["worksheet_title"], row["row_number"], "H", test_status, row["values"][:6], original_h
            )
            verify = next(
                item for item in client.read_all_records()["records"]
                if item["row_number"] == row["row_number"]
            )
            self.assertEqual(verify["next"], test_date)
            self.assertEqual(verify["status"], test_status)
        finally:
            latest = next(
                item for item in client.read_all_records()["records"]
                if item["row_number"] == row["row_number"]
            )
            if latest["next"] == test_date:
                client.update_cell(
                    dataset["worksheet_title"], row["row_number"], "G", original_g, row["values"][:6], test_date
                )
            if latest["status"] == test_status:
                client.update_cell(
                    dataset["worksheet_title"], row["row_number"], "H", original_h, row["values"][:6], test_status
                )


if __name__ == "__main__":
    unittest.main()
