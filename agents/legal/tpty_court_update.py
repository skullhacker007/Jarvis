from __future__ import annotations

import re
from dataclasses import dataclass
from datetime import datetime
from typing import Optional, Protocol

import httpx

from .tpty_court_update_db import TptyCourtDatabase


ECOURTS_HOME_URL = "https://services.ecourts.gov.in/ecourtindia_v6/?p=home/index"


@dataclass
class ECourtsSearchResult:
    next_hearing: Optional[str] = None
    status: Optional[str] = None
    opponent: Optional[str] = None
    captcha_required: bool = False
    raw_text: str = ""


class ECourtsSearchProtocol(Protocol):
    def search_case(self, case: dict) -> ECourtsSearchResult:
        ...


def normalize_text(value) -> str:
    text = re.sub(r"[^\w\s]", " ", str(value or ""), flags=re.UNICODE)
    return re.sub(r"\s+", " ", text).strip().casefold()


def names_match(expected: str, actual: str) -> bool:
    if not expected or not actual:
        return False
    expected_norm = normalize_text(expected)
    actual_norm = normalize_text(actual)
    return expected_norm in actual_norm or actual_norm in expected_norm


def validate_hearing_date(value) -> str:
    text = str(value or "").strip()
    if not text:
        raise ValueError("No next-hearing date was extracted.")
    for date_format in ("%d-%m-%Y", "%d/%m/%Y", "%Y-%m-%d"):
        try:
            parsed = datetime.strptime(text, date_format)
            return parsed.strftime("%d-%m-%Y")
        except ValueError:
            pass
    raise ValueError("The extracted next-hearing date is invalid.")


class ECourtsPlaywrightClient:
    """Bridge to the existing persistent Playwright controller on port 5006."""

    def __init__(self, base_url: str = "http://127.0.0.1:5006", http_client=None):
        self.base_url = base_url.rstrip("/")
        self.http_client = http_client

    def _client(self):
        return self.http_client or httpx.Client(timeout=20.0)

    def open_portal(self) -> dict:
        client = self._client()
        try:
            health = client.get(f"{self.base_url}/health")
            health.raise_for_status()
            response = client.post(
                f"{self.base_url}/action",
                json={"action": "navigate", "target": ECOURTS_HOME_URL},
            )
            response.raise_for_status()
            data = response.json()
            if not data.get("ok"):
                raise RuntimeError(data.get("error") or "Could not open eCourts.")
            return data
        finally:
            if self.http_client is None:
                client.close()

    def search_case(self, case: dict) -> ECourtsSearchResult:
        self.open_portal()
        client = self._client()
        try:
            response = client.post(
                f"{self.base_url}/action",
                json={"action": "browser_read"},
            )
            response.raise_for_status()
            page = response.json()
        finally:
            if self.http_client is None:
                client.close()

        content = str(page.get("content") or "")
        lower = content.casefold()
        captcha_required = any(
            marker in lower
            for marker in ("captcha", "enter the text", "human verification")
        )
        return ECourtsSearchResult(
            captcha_required=captcha_required,
            raw_text=content,
        )


class TptyCourtUpdateBackend:
    def __init__(
        self,
        database: Optional[TptyCourtDatabase] = None,
        ecourts_client: Optional[ECourtsSearchProtocol] = None,
    ):
        self.database = database or TptyCourtDatabase()
        self.ecourts_client = ecourts_client

    def read_cases(self) -> list[dict]:
        return self.database.list_cases()

    def open_ecourts(self) -> dict:
        if hasattr(self.ecourts_client, "open_portal"):
            return self.ecourts_client.open_portal()
        raise RuntimeError("eCourts Playwright client is not configured.")

    def process_case(self, case: dict) -> dict:
        identity = (case["case_type"], case["case_number"], case["year"])
        if self.ecourts_client is None:
            raise RuntimeError("eCourts search client is not configured.")

        try:
            result = self.ecourts_client.search_case(case)
            if result.captcha_required:
                self.database.update_dynamic_fields(
                    *identity,
                    workflow_status="Paused",
                    last_error="captcha_required",
                )
                return {
                    "status": "paused",
                    "workflow_status": "Paused",
                    "error": "captcha_required",
                    "message": "Manual CAPTCHA verification is required.",
                }

            if not names_match(case["opponent"], result.opponent or ""):
                self.database.update_dynamic_fields(
                    *identity,
                    workflow_status="Failed",
                    last_error="opponent_mismatch",
                )
                return {
                    "status": "failed",
                    "workflow_status": "Failed",
                    "error": "opponent_mismatch",
                    "message": "The eCourts opponent did not match the stored fixed case details.",
                }

            hearing = validate_hearing_date(result.next_hearing)
            if not result.status:
                raise ValueError("No case status was extracted.")

            updated = self.database.update_dynamic_fields(
                *identity,
                next_hearing=hearing,
                status=result.status,
                workflow_status="Completed",
                last_error=None,
            )
            if not updated:
                raise RuntimeError("The database update did not affect the case.")

            verified = self.database.get_case(*identity)
            if (
                verified is None
                or verified["next_hearing"] != hearing
                or verified["status"] != result.status
            ):
                raise RuntimeError("The database update could not be verified.")

            return {
                "status": "updated",
                "workflow_status": "Completed",
                "next_hearing": hearing,
                "case_status": result.status,
                "verified": True,
            }
        except Exception as exc:
            message = str(exc).strip() or exc.__class__.__name__
            self.database.update_dynamic_fields(
                *identity,
                workflow_status="Failed",
                last_error=message,
            )
            return {
                "status": "failed",
                "workflow_status": "Failed",
                "error": message,
                "message": message,
            }

    def process_all_cases(self) -> dict:
        cases = self.read_cases()
        summary = {
            "records_discovered": len(cases),
            "processed_records": 0,
            "verified_cases": 0,
            "updated_records": 0,
            "no_change_records": 0,
            "failed_records": 0,
            "paused_records": 0,
            "skipped_records": 0,
        }
        results = []
        for case in cases:
            original = (case["next_hearing"], case["status"])
            result = self.process_case(case)
            summary["processed_records"] += 1
            if result["status"] == "updated":
                summary["verified_cases"] += 1
                if original == (result["next_hearing"], result["case_status"]):
                    summary["no_change_records"] += 1
                else:
                    summary["updated_records"] += 1
            elif result["status"] == "paused":
                summary["paused_records"] += 1
            else:
                summary["failed_records"] += 1
            results.append({
                "case_type": case["case_type"],
                "case_number": case["case_number"],
                "year": case["year"],
                **result,
            })
        return {"summary": summary, "results": results}

    def resume_pending_cases(self) -> dict:
        paused_cases = [
            case for case in self.read_cases()
            if str(case.get("workflow_status") or "").casefold() == "paused"
        ]
        if not paused_cases:
            return {
                "summary": {
                    "records_discovered": len(self.read_cases()),
                    "processed_records": 0,
                    "verified_cases": 0,
                    "updated_records": 0,
                    "no_change_records": 0,
                    "failed_records": 0,
                    "paused_records": 0,
                    "skipped_records": 0,
                },
                "results": [],
            }

        summary = {
            "records_discovered": len(self.read_cases()),
            "processed_records": 0,
            "verified_cases": 0,
            "updated_records": 0,
            "no_change_records": 0,
            "failed_records": 0,
            "paused_records": 0,
            "skipped_records": 0,
        }
        results = []
        for case in paused_cases:
            original = (case["next_hearing"], case["status"])
            result = self.process_case(case)
            summary["processed_records"] += 1
            if result["status"] == "updated":
                summary["verified_cases"] += 1
                if original == (result["next_hearing"], result["case_status"]):
                    summary["no_change_records"] += 1
                else:
                    summary["updated_records"] += 1
            elif result["status"] == "paused":
                summary["paused_records"] += 1
            else:
                summary["failed_records"] += 1
            results.append({
                "case_type": case["case_type"],
                "case_number": case["case_number"],
                "year": case["year"],
                **result,
            })
        return {"summary": summary, "results": results}
