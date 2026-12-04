import asyncio
import copy
import json
import logging
import uuid
from datetime import datetime, timedelta, timezone
from pathlib import Path
from urllib.parse import quote

import httpx
from config import Config
from memory.rag_engine import HybridRAGEngine
from .base import LegalAgent
from .tpty_court_update import (
    ChittoorCourtClient,
    TptyCourtUpdateBackend,
)
from .tpty_court_update_db import TptyCourtDatabase


logger = logging.getLogger("NAVI_TirupatiWorkflow")
WORKFLOW_STAGES = (
    ("01", "Start", "Initialize selected-case execution"),
    ("02", "Case Selection", "Load the selected court record"),
    ("03", "Data Validation", "Validate required case details"),
    ("04", "Court Identification", "Confirm the configured court portal"),
    ("05", "eCourts Access", "Open the official eCourts portal"),
    ("06", "Case Search", "Search the selected case by type, number and year"),
    ("07", "CAPTCHA Verification", "Pause when manual CAPTCHA verification is required"),
    ("08", "Case Verification", "Verify the court result against the selected case"),
    ("09", "Next Date Extraction", "Extract the next date"),
    ("10", "Date Validation", "Validate the extracted hearing date"),
    ("11", "Court Record Update", "Update only the selected record's hearing and status"),
    ("12", "Update Verification", "Read back and verify the selected record"),
    ("13", "Final Report", "Record the selected-case execution outcome"),
    ("14", "Complete", "Finish the selected-case workflow"),
)

IST = timezone(timedelta(hours=5, minutes=30), name="IST")
EXPECTED_HEADERS = ("S.NO", "Court", "Type", "Number", "Year", "Opponent", "Next", "Status")
GOOGLE_SHEETS_SCOPE = "https://www.googleapis.com/auth/spreadsheets"


def _ist_now() -> str:
    return datetime.now(IST).isoformat(timespec="milliseconds")


class GoogleSheetsError(RuntimeError):
    reason = "google_sheets_error"


class GoogleSheetsConfigurationError(GoogleSheetsError):
    reason = "google_sheets_not_configured"


class GoogleSheetsAuthenticationError(GoogleSheetsError):
    reason = "google_sheets_authentication_failed"


class GoogleSheetsAccessError(GoogleSheetsError):
    reason = "google_sheets_access_denied"


class GoogleSheetsAPIError(GoogleSheetsError):
    reason = "google_sheets_api_error"


class GoogleSheetsWorksheetError(GoogleSheetsError):
    reason = "google_sheets_worksheet_error"


class GoogleSheetsHeaderError(GoogleSheetsError):
    reason = "invalid_headers"

    def __init__(self, message, records_discovered=0):
        super().__init__(message)
        self.records_discovered = records_discovered


class GoogleSheetsRowChangedError(GoogleSheetsError):
    reason = "target_row_changed"


class GoogleSheetsProtectedColumnError(GoogleSheetsError):
    reason = "protected_column"


class GoogleSheetsVerificationError(GoogleSheetsError):
    reason = "sheet_readback_verification_failed"


_UNSET = object()


def _normalized_header(value) -> str:
    return str(value or "").strip().casefold()


def validate_case_headers(headers) -> tuple[str, ...]:
    normalized = [_normalized_header(value) for value in headers]
    expected = tuple(_normalized_header(value) for value in EXPECTED_HEADERS)
    problems = []
    for header in expected:
        count = normalized.count(header)
        if count == 0:
            problems.append(f"Missing header: {EXPECTED_HEADERS[expected.index(header)]}")
        elif count > 1:
            problems.append(f"Duplicate header: {EXPECTED_HEADERS[expected.index(header)]}")
        elif normalized.index(header) > 7:
            problems.append(f"Header outside columns A-H: {EXPECTED_HEADERS[expected.index(header)]}")
    if tuple(normalized[:8]) != expected:
        problems.append("Headers must map in order to columns A-H.")
    if problems:
        raise GoogleSheetsHeaderError("; ".join(dict.fromkeys(problems)))
    return EXPECTED_HEADERS


def validate_case_records(records) -> tuple[list[dict], dict]:
    s_no_counts = {}
    identity_counts = {}
    for record in records:
        values = record["values"]
        serial = values[0].strip()
        identity = tuple(value.strip().casefold() for value in values[1:5])
        if serial:
            s_no_counts[serial] = s_no_counts.get(serial, 0) + 1
        if all(identity):
            identity_counts[identity] = identity_counts.get(identity, 0) + 1

    validated = []
    counts = {"eligible_records": 0, "manual_review_records": 0, "skipped_records": 0}
    for record in records:
        values = record["values"]
        serial = values[0].strip()
        identity = tuple(value.strip().casefold() for value in values[1:5])
        if (serial and s_no_counts[serial] > 1) or (all(identity) and identity_counts[identity] > 1):
            status = "Manual Review"
            counts["manual_review_records"] += 1
        elif not all(values[index].strip() for index in (1, 2, 3, 4)):
            status = "Skipped"
            counts["skipped_records"] += 1
        else:
            status = "Eligible"
            counts["eligible_records"] += 1
        validated.append({**record, "processing_status": status})
    return validated, counts


class GoogleSheetsClient:
    """Small Google Sheets v4 client using the existing google-auth and httpx packages."""

    def __init__(self, credentials_file=None, spreadsheet_id=None, http_client=None, access_token=None):
        self.credentials_file = credentials_file or Config.GOOGLE_SHEETS_CREDENTIALS_FILE
        self.spreadsheet_id = spreadsheet_id or Config.GOOGLE_SHEET_ID
        self._http_client = http_client
        self._credentials = None
        self._access_token = access_token

    def _resolve_credentials_path(self) -> Path:
        if not self.credentials_file:
            raise GoogleSheetsConfigurationError("Google Sheets service-account credentials are not configured.")
        path = Path(self.credentials_file).expanduser()
        if not path.is_absolute():
            path = Config.BASE_DIR / path
        if not path.is_file():
            raise GoogleSheetsConfigurationError("Google Sheets service-account credentials file was not found.")
        return path

    def _get_http_client(self):
        if self._http_client is not None:
            return self._http_client
        if not self.spreadsheet_id:
            raise GoogleSheetsConfigurationError("Google Sheets spreadsheet ID is not configured.")
        try:
            from google.auth.transport.requests import Request
            from google.oauth2.service_account import Credentials

            self._credentials = Credentials.from_service_account_file(
                str(self._resolve_credentials_path()),
                scopes=[GOOGLE_SHEETS_SCOPE],
            )
            self._credentials.refresh(Request())
            self._access_token = self._credentials.token
        except GoogleSheetsError:
            raise
        except Exception as exc:
            logger.warning("Google Sheets service-account authentication failed (%s).", type(exc).__name__)
            raise GoogleSheetsAuthenticationError("Google Sheets service-account authentication failed.") from exc
        self._http_client = httpx.Client(timeout=20.0)
        return self._http_client

    def _request(self, method, url, params=None, body=None):
        if not self.spreadsheet_id:
            raise GoogleSheetsConfigurationError("Google Sheets spreadsheet ID is not configured.")
        client = self._get_http_client()
        headers = {"Authorization": f"Bearer {self._access_token}"} if self._access_token else {}
        try:
            response = client.request(method, url, params=params, json=body, headers=headers)
        except httpx.HTTPError as exc:
            raise GoogleSheetsAPIError(
                f"Google Sheets API network request failed ({type(exc).__name__})."
            ) from exc
        if response.status_code in (401, 403):
            raise GoogleSheetsAccessError(
                f"Google Sheets rejected access (HTTP {response.status_code}); check sharing and API permissions."
            )
        if response.status_code >= 400:
            raise GoogleSheetsAPIError(f"Google Sheets API request failed (HTTP {response.status_code}).")
        try:
            return response.json()
        except ValueError as exc:
            raise GoogleSheetsAPIError("Google Sheets API returned an invalid response.") from exc

    def _spreadsheet_url(self) -> str:
        return f"https://sheets.googleapis.com/v4/spreadsheets/{quote(self.spreadsheet_id, safe='')}"

    @staticmethod
    def _quoted_sheet_range(title, cell_range) -> str:
        escaped = str(title).replace("'", "''")
        return f"'{escaped}'!{cell_range}"

    def _get_values(self, title, cell_range):
        value_range = self._quoted_sheet_range(title, cell_range)
        url = f"{self._spreadsheet_url()}/values/{quote(value_range, safe='')}"
        result = self._request("GET", url, params={"majorDimension": "ROWS"})
        return result.get("values", [])

    def read_all_records(self) -> dict:
        metadata = self._request(
            "GET",
            self._spreadsheet_url(),
            params={"fields": "spreadsheetId,sheets(properties(title,index))"},
        )
        sheets = metadata.get("sheets", [])
        if not sheets:
            raise GoogleSheetsWorksheetError("The spreadsheet has no worksheets.")

        candidates = []
        valid_sheets = []
        for sheet in sheets:
            properties = sheet.get("properties") or {}
            title = properties.get("title")
            if not title:
                continue
            header_values = self._get_values(title, "1:1")
            header = header_values[0] if header_values else []
            normalized = [_normalized_header(value) for value in header]
            if any(_normalized_header(item) in normalized for item in EXPECTED_HEADERS):
                candidates.append((title, header))
                try:
                    validate_case_headers(header)
                    valid_sheets.append((title, header))
                except GoogleSheetsHeaderError:
                    pass

        if len(valid_sheets) > 1:
            raise GoogleSheetsWorksheetError("More than one worksheet has the required case headers.")
        if valid_sheets:
            title, headers = valid_sheets[0]
        elif len(candidates) == 1:
            title, headers = candidates[0]
        elif not candidates and len(sheets) == 1:
            title = (sheets[0].get("properties") or {}).get("title")
            headers = []
        else:
            raise GoogleSheetsWorksheetError("Could not uniquely identify the case worksheet.")

        rows = self._get_values(title, "A:H")
        populated_rows = [
            row for row in rows[1:]
            if any(str(value).strip() for value in row[:8])
        ]
        try:
            validate_case_headers(headers)
        except GoogleSheetsHeaderError as exc:
            raise GoogleSheetsHeaderError(str(exc), len(populated_rows)) from exc

        records = []
        for row_number, row in enumerate(rows[1:], start=2):
            if not any(str(value).strip() for value in row[:8]):
                continue
            values = [str(value).strip() for value in row[:8]]
            values.extend([""] * (8 - len(values)))
            records.append({
                "row_number": row_number,
                "values": values,
                "s_no": values[0],
                "court": values[1],
                "type": values[2],
                "number": values[3],
                "year": values[4],
                "opponent": values[5],
                "next": values[6],
                "status": values[7],
            })
        validated_headers = validate_case_headers(headers)
        return {
            "worksheet_title": title,
            "headers": list(validated_headers),
            "records": records,
        }

    def verify_access(self) -> dict:
        dataset = self.read_all_records()
        validated, counts = validate_case_records(dataset["records"])
        return {
            "spreadsheet_access": True,
            "headers_valid": True,
            "records_discovered": len(validated),
            **counts,
        }

    def _read_row(self, worksheet_title, row_number):
        rows = self._get_values(worksheet_title, f"A{row_number}:H{row_number}")
        values = rows[0] if rows else []
        normalized = [str(value).strip() for value in values[:8]]
        normalized.extend([""] * (8 - len(normalized)))
        return normalized

    def update_cell(
        self,
        worksheet_title,
        row_number,
        column,
        value,
        expected_a_to_f,
        expected_current_value=_UNSET,
    ):
        column = str(column).strip().upper()
        if column not in ("G", "H"):
            raise GoogleSheetsProtectedColumnError("Only columns G and H may be updated.")
        if int(row_number) < 2:
            raise ValueError("Header and invalid row numbers cannot be updated.")
        if value is None or len(expected_a_to_f) != 6 or expected_current_value is _UNSET:
            raise ValueError("A value, original A-F values, and the original target-cell value are required.")

        original_readonly = [str(item).strip() for item in expected_a_to_f]
        dataset = self.read_all_records()
        validated_records, _ = validate_case_records(dataset["records"])
        target = next((record for record in validated_records if record["row_number"] == int(row_number)), None)
        if target is None or target["processing_status"] != "Eligible":
            raise GoogleSheetsRowChangedError("The target row is ambiguous or incomplete; no update was written.")
        if dataset["worksheet_title"] != worksheet_title or target["values"][:6] != original_readonly:
            raise GoogleSheetsRowChangedError("The target case identity changed; no update was written.")

        before = self._read_row(worksheet_title, int(row_number))
        if before[:6] != original_readonly:
            raise GoogleSheetsRowChangedError("The target row changed; no update was written.")
        target_index = ord(column) - ord("A")
        if before[target_index] != str(expected_current_value).strip():
            raise GoogleSheetsRowChangedError("The target G/H value changed; no update was written.")

        value_range = self._quoted_sheet_range(worksheet_title, f"{column}{int(row_number)}")
        url = f"{self._spreadsheet_url()}/values/{quote(value_range, safe='')}"
        self._request(
            "PUT",
            url,
            params={"valueInputOption": "RAW"},
            body={"values": [[value]]},
        )

        after = self._read_row(worksheet_title, int(row_number))
        if after[:6] != original_readonly:
            raise GoogleSheetsVerificationError("A-F changed during the update; read-back verification failed.")
        expected_value = str(value).strip()
        if after[target_index] != expected_value:
            raise GoogleSheetsVerificationError("The cell read-back did not match the requested value.")
        return {"verified": True, "column": column, "row_number": int(row_number), "value": expected_value}


class TirupatiCourtCaseAgent(LegalAgent):
    agent_code = "LEG-02"
    agent_name = "Tirupati Court Case"

    def __init__(
        self,
        rag_engine=None,
        sheet_config=None,
        court_database=None,
        ecourts_client=None,
    ):
        self.rag_engine = rag_engine or HybridRAGEngine()
        self.sheet_config = sheet_config
        self.sheet_client = sheet_config or GoogleSheetsClient()
        self.court_database = court_database or TptyCourtDatabase()
        self.ecourts_client = ecourts_client or ChittoorCourtClient()
        self.court_backend = TptyCourtUpdateBackend(
            database=self.court_database,
            ecourts_client=self.ecourts_client,
        )

    def process_court_updates(self) -> dict:
        return self.court_backend.process_all_cases()

    def get_court_case(self, case_id: int) -> dict | None:
        return self.court_database.get_case_by_id(case_id)

    def process_court_update(self, case_id: int, on_progress=None) -> dict:
        return self.court_backend.process_case_by_id(case_id, on_progress=on_progress)

    def resume_court_updates(self) -> dict:
        return self.court_backend.resume_pending_cases()

    def execute(self, prompt: str) -> dict:
        clean_prompt = (prompt or "").strip()
        if not clean_prompt:
            return self.blocked(
                "No Tirupati court request was provided.",
                "empty_request",
            )

        result = self.rag_engine.query(clean_prompt)
        citations = result.get("citations") or []
        return self.success(
            str(result.get("answer") or ""),
            citations=citations,
            data={"legal_advice_disclaimer": "This is court-case information, not legal advice."},
        )

    def prepare_hearing_monitor(self) -> dict:
        if self.sheet_config is not None:
            try:
                self.sheet_client.verify_access()
            except GoogleSheetsError as exc:
                return self.blocked(
                    str(exc),
                    exc.reason,
                    data={"production_writes": False},
                )
        cases = self.court_database.list_cases()
        return self.success(
            "Dedicated SQLite court database is ready.",
            data={
                "records_discovered": len(cases),
                "eligible_records": len(cases),
                "manual_review_records": 0,
                "skipped_records": 0,
                "database": str(self.court_database.db_path),
                "production_writes": False,
                "pilot_approval_required": True,
            },
        )


class TirupatiWorkflowMonitor:
    """Publishes real workflow lifecycle events without pretending to process cases."""

    def __init__(self, agent=None, log_path=None):
        self.agent = agent or TirupatiCourtCaseAgent(rag_engine=object())
        self._workflows = {}
        self._subscribers = set()
        self._lock = asyncio.Lock()
        self.log_path = Path(log_path) if log_path else Config.BASE_DIR / "data" / "logs" / "tirupati_workflow.jsonl"

    def snapshot(self) -> dict:
        return {
            "ok": True,
            "stages": [
                {"stage_id": stage_id, "stage_name": name, "description": description, "status": "Pending"}
                for stage_id, name, description in WORKFLOW_STAGES
            ],
            "workflows": [copy.deepcopy(item) for item in self._workflows.values()],
        }

    async def subscribe(self, websocket):
        self._subscribers.add(websocket)
        await websocket.send_json({"type": "workflow.snapshot", **self.snapshot()})

    def unsubscribe(self, websocket):
        self._subscribers.discard(websocket)

    async def resume(self, workflow_id=None) -> dict:
        if hasattr(self.agent, "resume_court_updates"):
            result = await asyncio.to_thread(self.agent.resume_court_updates)
            if workflow_id and workflow_id in self._workflows:
                workflow = self._workflows[workflow_id]
                summary = result.get("summary") or {}
                workflow["summary"].update(summary)
                paused = int(summary.get("paused_records") or 0)
                failed = int(summary.get("failed_records") or 0)
                workflow["status"] = "Blocked" if paused else ("Failed" if failed else "Complete")
                await self._transition(
                    workflow,
                    "14",
                    "Blocked" if paused else ("Failed" if failed else "Success"),
                    "CAPTCHA verification remains paused." if paused else ("Resume completed with case failures." if failed else "Resumed workflow completed successfully."),
                    error_message="captcha_required" if paused else ("court_case_processing_failed" if failed else None),
                )
                return copy.deepcopy(workflow)
            return copy.deepcopy(result)
        return {"status": "Blocked", "error": "resume_not_supported"}

    async def _publish(self, event: dict):
        for websocket in tuple(self._subscribers):
            if websocket.closed:
                self._subscribers.discard(websocket)
                continue
            try:
                await websocket.send_json(event)
            except (ConnectionError, RuntimeError):
                self._subscribers.discard(websocket)

    async def _log(self, workflow: dict, message: str, details=None):
        entry = {
            "timestamp": _ist_now(),
            "message": message,
            "details": details or {},
        }
        workflow["logs"].append(entry)
        self.log_path.parent.mkdir(parents=True, exist_ok=True)
        with self.log_path.open("a", encoding="utf-8") as log_file:
            log_file.write(json.dumps({
                "workflow_id": workflow["workflow_id"],
                "case_reference": workflow["case_reference"],
                **entry,
            }, ensure_ascii=False) + "\n")
        event = {
            "type": "workflow.log",
            "workflow_id": workflow["workflow_id"],
            "case_reference": workflow["case_reference"],
            **entry,
        }
        await self._publish(event)
        logger.info("Tirupati workflow event: %s", message)

    async def _transition(self, workflow: dict, stage_id: str, status: str, message: str, error_message=None, details=None):
        stage = next(item for item in workflow["stages"] if item["stage_id"] == stage_id)
        now = _ist_now()
        if status == "Running":
            stage["start_timestamp"] = now
            workflow["current_stage_id"] = stage_id
        else:
            if not stage.get("start_timestamp"):
                stage["start_timestamp"] = now
            stage["end_timestamp"] = now
            start = datetime.fromisoformat(stage["start_timestamp"])
            end = datetime.fromisoformat(now)
            stage["duration_ms"] = max(0, round((end - start).total_seconds() * 1000))
            if workflow.get("current_stage_id") == stage_id:
                workflow["current_stage_id"] = None

        stage.update({
            "status": status,
            "message": message,
            "error_message": error_message,
            "details": details or {},
        })
        workflow["updated_at"] = now
        workflow["status"] = status if status in ("Failed", "Blocked") else workflow["status"]

        event = {
            "type": "workflow.stage",
            "workflow_id": workflow["workflow_id"],
            "case_reference": workflow["case_reference"],
            "stage_id": stage_id,
            "stage_name": stage["stage_name"],
            "status": status,
            "start_timestamp": stage.get("start_timestamp"),
            "end_timestamp": stage.get("end_timestamp"),
            "duration_ms": stage.get("duration_ms"),
            "error_message": error_message,
            "message": message,
            "details": details or {},
        }
        await self._publish(event)
        await self._log(workflow, message, {"stage_id": stage_id, "status": status, **(details or {})})

    async def start(self, case_id: int) -> dict:
        async with self._lock:
            case = await asyncio.to_thread(self.agent.get_court_case, case_id)
            if case is None:
                raise LookupError(f"No court case found with S.No {case_id}.")

            workflow = {
                "workflow_id": str(uuid.uuid4()),
                "case_reference": f"S.No {case_id} · Number {case['number']}",
                "started_at": _ist_now(),
                "updated_at": _ist_now(),
                "status": "Running",
                "current_stage_id": None,
                "case": {
                    "id": case["id"],
                    "type": case["type"],
                    "number": case["number"],
                    "year": case["year"],
                    "opponent": case["opponent"],
                },
                "stages": [
                    {
                        "stage_id": stage_id,
                        "stage_name": name,
                        "description": description,
                        "status": "Pending",
                        "message": "Not started",
                        "error_message": None,
                        "start_timestamp": None,
                        "end_timestamp": None,
                        "duration_ms": None,
                        "details": {},
                    }
                    for stage_id, name, description in WORKFLOW_STAGES
                ],
                "logs": [],
                "summary": {
                    "records_discovered": 1,
                    "eligible_records": 1,
                    "processed_records": None,
                    "verified_cases": None,
                    "updated_records": None,
                    "no_change_records": None,
                    "manual_review_records": None,
                    "failed_records": None,
                    "skipped_records": None,
                },
            }
            self._workflows[workflow["workflow_id"]] = workflow
            await self._publish({"type": "workflow.started", **copy.deepcopy(workflow)})
            await self._transition(workflow, "01", "Running", "Workflow execution initialized")
            await self._transition(workflow, "01", "Success", "Workflow execution initialized")
            await self._transition(
                workflow,
                "02",
                "Running",
                "Loading the selected court case",
                details=workflow["case"],
            )
            await self._transition(
                workflow,
                "02",
                "Success",
                "Selected case loaded",
                details=workflow["case"],
            )

            await self._transition(workflow, "03", "Running", "Validating required case details")
            missing = [
                key for key in ("type", "number", "year", "opponent")
                if not str(case.get(key) or "").strip()
            ]
            if missing:
                workflow["status"] = "Failed"
                await self._transition(
                    workflow,
                    "03",
                    "Failed",
                    f"Selected case is missing required fields: {', '.join(missing)}",
                    error_message="required_case_fields_missing",
                    details={"missing_fields": missing},
                )
                await self._transition(workflow, "13", "Success", "Validation failure recorded")
                await self._transition(workflow, "14", "Failed", "Selected case cannot be processed")
                return copy.deepcopy(workflow)
            await self._transition(workflow, "03", "Success", "Required case details are present")

            await self._transition(workflow, "04", "Running", "Confirming the configured court portal")
            try:
                portal = await asyncio.to_thread(self.agent.court_backend.open_ecourts)
            except Exception as exc:
                workflow["status"] = "Blocked"
                await self._transition(
                    workflow,
                    "04",
                    "Blocked",
                    "The court website could not be prepared.",
                    error_message="ecourts_portal_unavailable",
                    details={"required_action": "Install the Playwright Chromium browser and confirm the court website is reachable.", "error": str(exc)},
                )
                await self._transition(workflow, "13", "Success", "Portal blocker recorded")
                await self._transition(workflow, "14", "Blocked", "Court portal is unavailable")
                return copy.deepcopy(workflow)

            await self._transition(
                workflow,
                "04",
                "Success",
                "Court portal configuration confirmed",
                details={"url": portal.get("url")},
            )

            loop = asyncio.get_running_loop()

            def publish_progress(stage_id, status, message, error_message=None, details=None):
                future = asyncio.run_coroutine_threadsafe(
                    self._transition(workflow, stage_id, status, message, error_message, details),
                    loop,
                )
                future.result()

            processing = await asyncio.to_thread(
                self.agent.process_court_update,
                case_id,
                publish_progress,
            )
            summary = processing.get("summary") or {}
            workflow["summary"].update(summary)
            paused = int(summary.get("paused_records") or 0)
            failed = int(summary.get("failed_records") or 0)
            await self._transition(
                workflow,
                "13",
                "Running",
                "Recording the selected-case outcome",
                details={"results": processing.get("results", [])},
            )
            await self._transition(
                workflow,
                "13",
                "Success",
                "Selected-case execution report recorded",
                details={"results": processing.get("results", [])},
            )
            if paused:
                workflow["status"] = "Blocked"
                await self._transition(
                    workflow,
                    "14",
                    "Blocked",
                    "Workflow paused for manual CAPTCHA verification.",
                    error_message="captcha_required",
                )
            elif failed:
                workflow["status"] = "Failed"
                await self._transition(
                    workflow,
                    "14",
                    "Failed",
                    "Selected case could not be verified and updated.",
                    error_message="court_case_processing_failed",
                )
            else:
                workflow["status"] = "Complete"
                await self._transition(workflow, "14", "Running", "Finalizing selected-case workflow")
                await self._transition(workflow, "14", "Success", "Selected-case workflow completed")
            return copy.deepcopy(workflow)