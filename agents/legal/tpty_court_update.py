"""Chittoor District Courts case-status updater.

For each database record: open the case-number search, select the fixed court
complex, Type, Number and year, wait for a person to type the CAPTCHA and press
Search, verify the matching row, open View, read the next date
and case status, and write only those two columns when they changed.
"""
from __future__ import annotations

import logging
import re
import time
from datetime import date, datetime
from dataclasses import dataclass
from typing import Callable, Optional, Protocol

from playwright.sync_api import Error as PlaywrightError
from playwright.sync_api import sync_playwright

from .tpty_court_update_db import TptyCourtDatabase


logger = logging.getLogger("NAVI_TptyCourtUpdate")

COURT_URL = "https://chittoor.dcourts.gov.in/case-status-search-by-case-number/"
COURT_COMPLEX = "III Addl. District Court,, Tirupathi (Taluka)"
DATE_FORMATS = ("%d-%m-%Y", "%d/%m/%Y", "%Y-%m-%d", "%d.%m.%Y", "%d %B %Y", "%d %b %Y", "%d-%b-%Y", "%d-%B-%Y")
DETAIL_LABELS = {
    "firsthearingdate": "first_hearing",
    "nexthearingdate": "next",
    "nextdate": "next",
    "casestatus": "status",
    "stageofcase": "stage",
    "casestage": "stage",
    "courtnumberandjudge": "court",
}
NOT_FOUND_TEXT = re.compile(r"no records? found|record not found", re.IGNORECASE)
VIEW_TEXT = re.compile(r"^\s*view\s*$", re.IGNORECASE)
DETAIL_HINT = re.compile(r"next(?:\W+\w+)?\W+date", re.IGNORECASE)


class CaseVerificationError(RuntimeError):
    """The website record does not match the database record."""


@dataclass
class ECourtsSearchResult:
    next: Optional[str] = None
    status: Optional[str] = None
    opponent: Optional[str] = None
    captcha_required: bool = False
    not_found: bool = False
    raw_text: str = ""


class ECourtsSearchProtocol(Protocol):
    def search_case(self, case: dict) -> ECourtsSearchResult:
        ...


def normalize_text(value) -> str:
    text = re.sub(r"[^\w\s]", " ", str(value or ""))
    return re.sub(r"\s+", " ", text).strip().casefold()


def contains_whole_name(name, text) -> bool:
    """True when every word of name appears, whole and in order, in text."""
    needle = normalize_text(name)
    return bool(needle) and f" {needle} " in f" {normalize_text(text)} "


def parse_date(value) -> Optional[date]:
    text = re.sub(r"(\d)(st|nd|rd|th)\b", r"\1", str(value or "").strip(), flags=re.IGNORECASE)
    for date_format in DATE_FORMATS:
        try:
            return datetime.strptime(text, date_format).date()
        except ValueError:
            continue
    return None


def validate_hearing_date(value) -> str:
    parsed = parse_date(value)
    if parsed is None:
        raise ValueError(f"Next date is missing or unreadable: {value!r}")
    return parsed.strftime("%d-%m-%Y")


def same_hearing_date(stored, extracted: str) -> bool:
    stored_date = parse_date(stored)
    return stored_date is not None and stored_date == parse_date(extracted)


class ChittoorCourtClient:
    """Drives the Chittoor District Courts case-status page in a real browser.

    The CAPTCHA is typed by a person in the visible browser window. This class
    never reads, solves or submits it; it only waits for the result to appear.
    """

    def __init__(
        self,
        url: str = COURT_URL,
        court_complex: str = COURT_COMPLEX,
        headless: bool = False,
        captcha_timeout_s: int = 300,
        timeout_ms: int = 45_000,
    ):
        self.url = url
        self.court_complex = court_complex
        self.headless = headless
        self.captcha_timeout_s = captcha_timeout_s
        self.timeout_ms = timeout_ms
        self._playwright = None
        self._browser = None
        self._page = None

    def start(self) -> None:
        self._playwright = sync_playwright().start()
        try:
            self._browser = self._playwright.chromium.launch(headless=self.headless)
            self._page = self._browser.new_page()
            self._page.set_default_timeout(self.timeout_ms)
        except Exception:
            self.close()
            raise

    def close(self) -> None:
        if self._browser is not None:
            try:
                self._browser.close()
            except PlaywrightError as exc:
                logger.warning("Browser did not close cleanly: %s", exc)
        if self._playwright is not None:
            self._playwright.stop()
        self._page = self._browser = self._playwright = None

    def search_case(self, case: dict) -> ECourtsSearchResult:
        if self._page is None:
            raise RuntimeError("Browser session is not started.")
        page = self._page
        type_value = str(case["type"]).strip()
        number = str(case["number"]).strip()
        year = str(case["year"]).strip()

        page.goto(self.url, wait_until="domcontentloaded")
        self._open_case_number_search(page)
        page.get_by_label("Court Complex", exact=True).check()
        self._choose_option(page, "Court Complex", self.court_complex)
        self._choose_option(page, "Case Type", type_value)
        self._fill(page, "Case Number", number)
        self._fill(page, "Year", year)
        self._field(page, "Captcha").focus()
        logger.info(
            "Waiting up to %ss for manual CAPTCHA and Search: %s/%s/%s",
            self.captcha_timeout_s, type_value, number, year,
        )

        state = self._wait_for_result(page, number, year)
        if state == "timeout":
            return ECourtsSearchResult(captcha_required=True)
        if state == "not_found":
            return ECourtsSearchResult(not_found=True)

        matches = page.locator("tr:visible").filter(has_text=self._identity(number, year)).all()
        if len(matches) != 1:
            raise CaseVerificationError(f"Expected 1 matching result row, found {len(matches)}.")
        party_text = self._verify_row(matches[0].inner_text(), type_value, number, year)

        matches[0].get_by_text(VIEW_TEXT).click()
        page.get_by_text(DETAIL_HINT).first.wait_for(state="visible")
        body = page.inner_text("body")
        if not re.search(rf"\b0*{re.escape(number)}\b", body) or year not in body:
            raise CaseVerificationError("The opened case page does not show the verified case number and year.")

        details = self._read_details(page)
        return ECourtsSearchResult(
            next=details["next"],
            status=details["status"],
            opponent=party_text,
        )

    # ----- page helpers -------------------------------------------------

    @staticmethod
    def _identity(number: str, year: str) -> re.Pattern:
        return re.compile(rf"/\s*0*{re.escape(number)}\s*/\s*{re.escape(year)}(?!\d)")

    @staticmethod
    def _field(page, label: str):
        return page.locator(
            f"xpath=(//label[contains(normalize-space(.),'{label}')]"
            "/following::input[not(@type='radio') and not(@type='hidden')])[1]"
        )

    def _fill(self, page, label: str, value: str) -> None:
        self._field(page, label).fill(value)

    @staticmethod
    def _open_case_number_search(page) -> None:
        tab = page.get_by_role("button", name=re.compile(r"Case Number", re.IGNORECASE))
        if tab.count():
            tab.first.click()

    def _choose_option(self, page, label: str, wanted: str) -> None:
        selectors = {
            "Court Complex": "#est_code",
            "Case Type": "#case_type",
        }
        selector = selectors[label]
        allow_prefix = label == "Case Type"
        target = normalize_text(wanted)
        select = page.locator(selector)
        select.wait_for(state="visible")

        page.wait_for_function(
            """({selector, target, allowPrefix}) => {
                const control = document.querySelector(selector);
                if (!control || control.disabled) return false;
                const normalize = value => String(value || "")
                    .replace(/[^\\w\\s]/g, " ")
                    .replace(/\\s+/g, " ")
                    .trim()
                    .toLowerCase();
                return [...control.options].some(option => {
                    const text = option.textContent || "";
                    return normalize(text) === target ||
                        (allowPrefix && normalize(text.split(/\\s*[-–]\\s*/, 1)[0]) === target);
                });
            }""",
            arg={
                "selector": selector,
                "target": target,
                "allowPrefix": allow_prefix,
            },
            timeout=self.timeout_ms,
        )

        options = select.locator("option").all_text_contents()
        hits = [i for i, text in enumerate(options) if normalize_text(text) == target]
        if not hits and allow_prefix:
            # Accept option labels such as "EP - Execution Petition".
            hits = [
                i for i, text in enumerate(options)
                if normalize_text(re.split(r"\s*[-–]\s*", text, maxsplit=1)[0]) == target
            ]
        if len(hits) != 1:
            raise RuntimeError(f"{label} option '{wanted}' matched {len(hits)} options on the website.")
        select.select_option(index=hits[0])

    def _wait_for_result(self, page, number: str, year: str) -> str:
        pattern = self._identity(number, year)
        not_found = page.get_by_text(NOT_FOUND_TEXT)
        deadline = time.monotonic() + self.captcha_timeout_s
        while time.monotonic() < deadline:
            if page.locator("tr:visible").filter(has_text=pattern).count():
                return "found"
            if not_found.count() and not_found.first.is_visible():
                return "not_found"
            page.wait_for_timeout(1000)
        return "timeout"

    @staticmethod
    def _verify_row(row_text: str, type_value: str, number: str, year: str) -> str:
        match = re.search(r"([A-Za-z]+)\s*/\s*0*(\d+)\s*/\s*(\d{4})", row_text)
        if not match:
            raise CaseVerificationError("Result row has no case type, number and year.")
        mismatches = []
        if normalize_text(match.group(1)) != normalize_text(type_value):
            mismatches.append("case type")
        if int(match.group(2)) != int(number):
            mismatches.append("Number")
        if int(match.group(3)) != int(year):
            mismatches.append("year")
        if mismatches:
            raise CaseVerificationError("Result does not match the database record: " + ", ".join(mismatches) + ".")
        return " ".join(re.sub(r"\bview\s*$", "", row_text[match.end():], flags=re.IGNORECASE).split())

    @staticmethod
    def _read_details(page) -> dict:
        rows = page.evaluate(
            """() => [...document.querySelectorAll('tr')]
                .filter(tr => tr.offsetParent !== null)
                .map(tr => [...tr.cells].map(cell => cell.innerText.trim()))"""
        )
        found: dict[str, set[str]] = {}
        for index, cells in enumerate(rows):
            keys = [normalize_text(cell).replace(" ", "") for cell in cells]
            # Label and value side by side.
            for col, key in enumerate(keys):
                if key in DETAIL_LABELS and col + 1 < len(cells):
                    value_key = keys[col + 1]
                    if cells[col + 1] and value_key not in DETAIL_LABELS:
                        found.setdefault(DETAIL_LABELS[key], set()).add(cells[col + 1])
            # Labels as a header row with values in the row below.
            if any(keys) and all(key in DETAIL_LABELS or not key for key in keys) and index + 1 < len(rows):
                below = rows[index + 1]
                for col, key in enumerate(keys):
                    if key in DETAIL_LABELS and col < len(below) and below[col]:
                        found.setdefault(DETAIL_LABELS[key], set()).add(below[col])

        def single(name: str) -> Optional[str]:
            values = found.get(name, set())
            if len(values) > 1:
                raise CaseVerificationError(f"Conflicting {name} values on the case page: {sorted(values)}")
            return next(iter(values), None)

        next_date = single("next")
        status = single("status") or single("stage")
        if not next_date:
            raise ValueError("Next date was not found on the case page.")
        if not status:
            raise ValueError("Case status was not found on the case page.")
        return {"next": next_date, "status": status}


def _empty_summary(discovered: int) -> dict:
    return {
        "records_discovered": discovered,
        "processed_records": 0,
        "verified_cases": 0,
        "updated_records": 0,
        "no_change_records": 0,
        "failed_records": 0,
        "paused_records": 0,
        "skipped_records": 0,
    }


class TptyCourtUpdateBackend:
    keep_open_on_failure: bool = False

    def __init__(
        self,
        database: Optional[TptyCourtDatabase] = None,
        ecourts_client: Optional[ECourtsSearchProtocol] = None,
    ):
        self.database = database or TptyCourtDatabase()
        self.ecourts_client = ecourts_client
        self._paused_ids: list[int] = []

    def read_cases(self) -> list[dict]:
        return self.database.list_cases()

    def open_ecourts(self) -> dict:
        """Readiness check only. The browser is started on the worker thread that runs the cases."""
        if self.ecourts_client is None:
            raise RuntimeError("Court website client is not configured.")
        return {"ok": True, "url": getattr(self.ecourts_client, "url", COURT_URL)}

    def process_case(self, case: dict, on_progress: Optional[Callable[..., None]] = None) -> dict:
        active_stage = "06"

        def progress(stage_id, status, message, error_message=None, details=None):
            if on_progress:
                on_progress(stage_id, status, message, error_message, details)

        try:
            missing = [k for k in ("type", "number", "year", "opponent") if not str(case.get(k) or "").strip()]
            if missing:
                raise ValueError(f"Database fields are empty: {', '.join(missing)}")
            if self.ecourts_client is None:
                raise RuntimeError("Court website client is not configured.")

            progress("06", "Running", "Searching the selected case")
            result = self.ecourts_client.search_case(case)
            progress("06", "Success", "Court search returned a result")
            if result.captcha_required:
                if case["id"] not in self._paused_ids:
                    self._paused_ids.append(case["id"])
                progress("07", "Paused", "Manual CAPTCHA verification is required", "captcha_required")
                return self._record(case, "paused", "Paused – CAPTCHA not entered in time", error="captcha_required")
            if result.not_found:
                progress("06", "Failed", "No matching court record was found", "record_not_found")
                return self._record(
                    case, "failed", "Failed – no matching record on the court website",
                    error="record_not_found",
                )

            active_stage = "08"
            progress("07", "Running", "Checking the court search response")
            progress("07", "Success", "No CAPTCHA pause was required")
            progress("08", "Running", "Verifying the opponent against the selected case")
            if not self._verify_opponent(case["opponent"], result.opponent or ""):
                raise CaseVerificationError("Opponent name does not match the database record.")
            progress("08", "Success", "Opponent identity verified")

            active_stage = "09"
            progress("09", "Running", "Extracting the next date")
            extracted_hearing = result.next
            progress("09", "Success", "Next date extracted", details={"next": extracted_hearing})

            active_stage = "10"
            progress("10", "Running", "Validating the extracted hearing date")
            hearing = self._validate_hearing_date(extracted_hearing)
            status = " ".join(str(result.status or "").split())
            if not status:
                raise ValueError("Case status is missing.")
            progress("10", "Success", "Hearing date and case status validated")

            changes: dict[str, str] = {}
            if not self._same_hearing_date(case["next"], hearing):
                changes["next"] = hearing
            if status != str(case["status"] or "").strip():
                changes["status"] = status

            active_stage = "11"
            progress("11", "Running", "Updating the selected court record")
            if not changes:
                outcome = "Verified – No Changes"
            else:
                expected = {column: case[column] for column in changes}
                if not self.database.update_case_fields(case["id"], changes, expected):
                    raise RuntimeError("Database row changed during the update; nothing was written.")
                outcome = "Database Updated"

            progress("11", "Success", "Court record update step completed", details={"changes": changes})
            active_stage = "12"
            progress("12", "Running", "Reading back the selected court record")
            stored = self.database.get_case_by_id(case["id"])
            if stored is None or not self._same_hearing_date(stored.get("next"), hearing) or (stored.get("status") or "") != status:
                raise RuntimeError("Database read-back did not match the verified court details.")
            progress("12", "Success", "Court record read-back verified")

            return self._record(
                case, "updated", outcome,
                next=hearing, case_status=status, changes=changes,
            )
        except Exception as exc:
            reason = str(exc).strip() or type(exc).__name__
            progress(active_stage, "Failed", f"Case processing failed: {reason}", reason)
            return self._record(case, "failed", f"Failed – {reason}", error=reason)

    def process_case_by_id(self, case_id: int, on_progress: Optional[Callable[..., None]] = None) -> dict:
        case = self.database.get_case_by_id(case_id)
        if case is None:
            raise LookupError(f"No court case found with S.No {case_id}.")
        self._paused_ids = []
        return self._run([case], on_progress=on_progress)

    def process_all_cases(self) -> dict:
        self._paused_ids = []
        return self._run(self.read_cases())

    def resume_pending_cases(self) -> dict:
        paused = set(self._paused_ids)
        self._paused_ids = []
        if not paused:
            return {"summary": _empty_summary(len(self.read_cases())), "results": []}
        return self._run([case for case in self.read_cases() if case["id"] in paused])

    # ----- internals ----------------------------------------------------

    def _run(self, cases: list[dict], on_progress: Optional[Callable[..., None]] = None) -> dict:
        if on_progress:
            on_progress("05", "Running", "Opening the court portal for the selected case", None, None)
        try:
            self._start_browser()
        except Exception as exc:
            logger.error("Court browser could not start: %s", exc)
            if on_progress:
                on_progress("05", "Failed", f"Court browser could not start: {exc}", str(exc), None)
            results = [
                self._record(case, "failed", f"Failed – browser could not start ({exc})", error=str(exc))
                for case in cases
            ]
        else:
            if on_progress:
                on_progress("05", "Success", "Court portal opened", None, None)
            results = []
            try:
                results = [self.process_case(case, on_progress=on_progress) for case in cases]
            finally:
                has_failure = not results or any(item["status"] != "updated" for item in results)
                if not (self.keep_open_on_failure and has_failure):
                    self._stop_browser()

        summary = _empty_summary(len(cases))
        for item in results:
            summary["processed_records"] += 1
            if item["status"] == "updated":
                summary["verified_cases"] += 1
                key = "updated_records" if item["outcome"] == "Database Updated" else "no_change_records"
                summary[key] += 1
            elif item["status"] == "paused":
                summary["paused_records"] += 1
            else:
                summary["failed_records"] += 1
        return {"summary": summary, "results": results}

    def _verify_opponent(self, expected_opponent: str, actual_text: str) -> bool:
        return contains_whole_name(expected_opponent, actual_text)

    def _validate_hearing_date(self, value: Optional[str]) -> str:
        return validate_hearing_date(value)

    def _same_hearing_date(self, stored, extracted: str) -> bool:
        return same_hearing_date(stored, extracted)

    def _start_browser(self) -> None:
        if self.ecourts_client is None:
            raise RuntimeError("Court website client is not configured.")
        start = getattr(self.ecourts_client, "start", None)
        if callable(start):
            start()

    def _stop_browser(self) -> None:
        stop = getattr(self.ecourts_client, "close", None)
        if callable(stop):
            stop()

    @staticmethod
    def _record(case, status, outcome, error=None, next=None, case_status=None, changes=None) -> dict:
        item = {
            "id": case.get("id"),
            "type": case.get("type"),
            "number": case.get("number"),
            "year": case.get("year"),
            "status": status,
            "outcome": outcome,
            "error": error,
            "verified": status == "updated" and error is None,
            "message": error or outcome,
            "next": next,
            "case_status": case_status,
            "changes": changes or {},
        }
        line = "id=%s %s/%s/%s | hearing=%s | status=%s | %s" % (
            item["id"], item["type"], item["number"], item["year"],
            next, case_status, outcome,
        )
        (logger.error if status == "failed" else logger.info)("%s", line)
        return item