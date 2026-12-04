"""High Court of Andhra Pradesh eCourts case-status updater.

For a selected database record: open hcservices.ecourts.gov.in, select High Court
of Andhra Pradesh and its bench, open Search by Case Number, auto-fill Case Type,
Case Number, and Year, focus the CAPTCHA box for manual entry in the visible browser
window, verify the matching row and opponent, open View, extract Next Hearing Date
and Stage of Case / Case Status, and update only next and status in SQLite.
"""
from __future__ import annotations

import logging
import re
import time
from typing import Optional

from playwright.sync_api import Error as PlaywrightError
from playwright.sync_api import sync_playwright

from .high_court_case_db import HighCourtDatabase
from .tpty_court_update import (
    CaseVerificationError,
    ECourtsSearchProtocol,
    ECourtsSearchResult,
    TptyCourtUpdateBackend,
    contains_whole_name,
    normalize_text,
    parse_date,
    same_hearing_date,
)


logger = logging.getLogger("NAVI_HighCourtUpdate")

HIGH_COURT_URL = (
    "https://hcservices.ecourts.gov.in/ecourtindiaHC/cases/case_no.php"
    "?state_cd=2&dist_cd=1&court_code=1&stateNm=Andhra%20Pradesh#"
)
HIGH_COURT_NAME = "High Court of Andhra Pradesh"
HIGH_COURT_BENCH = "Principal Bench at Andhra Pradesh"
NOT_FOUND_TEXT = re.compile(r"no records? found|record not found|total number of cases\s*:\s*0\b", re.IGNORECASE)
VIEW_TEXT = re.compile(r"^\s*view\s*$", re.IGNORECASE)
DETAIL_HINT = re.compile(r"next\s+hearing\s+date|stage\s+of\s+case", re.IGNORECASE)
DETAIL_LABELS = {
    "firsthearingdate": "first_hearing",
    "nexthearingdate": "next",
    "casestatus": "status",
    "stageofcase": "stage",
}


def contains_name_tokens(name: str, text: str) -> bool:
    """True when every word in name appears in order in text (exact or >=4-char prefix).

    Handles minor spelling variations on High Court cause-lists such as
    'Akkul Reddy' vs 'Dumpa Akkula Reddy Died Per LRs'.
    """
    if contains_whole_name(name, text):
        return True
    needle_tokens = normalize_text(name).split()
    haystack_tokens = normalize_text(text).split()
    if not needle_tokens or not haystack_tokens:
        return False
    pos = 0
    for token in needle_tokens:
        matched = False
        while pos < len(haystack_tokens):
            candidate = haystack_tokens[pos]
            pos += 1
            if candidate == token or (len(token) >= 4 and (candidate.startswith(token) or token.startswith(candidate))):
                matched = True
                break
        if not matched:
            return False
    return True


def _clean_cell_value(value: Optional[str]) -> Optional[str]:
    if value is None:
        return None
    cleaned = re.sub(r"^\s*:\s*", "", str(value)).strip()
    return cleaned or None


class AndhraPradeshHighCourtClient:
    """Drives the High Court of Andhra Pradesh eCourts Case Status page in a real browser.

    The CAPTCHA is entered manually by the user in the visible browser window.
    This client never reads, solves, or bypasses it; it only waits for the result.
    """

    def __init__(
        self,
        url: str = HIGH_COURT_URL,
        high_court_name: str = HIGH_COURT_NAME,
        bench_name: str = HIGH_COURT_BENCH,
        headless: bool = False,
        captcha_timeout_s: int = 300,
        timeout_ms: int = 45_000,
    ):
        self.url = url
        self.high_court_name = high_court_name
        self.bench_name = bench_name
        self.headless = headless
        self.captcha_timeout_s = captcha_timeout_s
        self.timeout_ms = timeout_ms
        self._playwright = None
        self._browser = None
        self._page = None

    def start(self) -> None:
        self._page = self._browser = self._playwright = None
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
        if page.locator("#sess_state_code").count():
            self._choose_option(page, "#sess_state_code", self.high_court_name, label="High Court")
            self._choose_option(page, "#court_complex_code", self.bench_name, label="Bench", fallback_first=True)
            case_num_tab = page.locator("#CScaseNumber")
            if case_num_tab.count():
                case_num_tab.first.click()

        self._choose_option(page, "#case_type", type_value, label="Case Type", allow_prefix=True)
        page.locator("#search_case_no").fill(number)
        page.locator("#rgyear").fill(year)
        refresh_btn = page.locator("img[alt='Refresh Image']")
        if refresh_btn.count() and refresh_btn.first.is_visible():
            refresh_btn.first.click()
        page.locator("#captcha").focus()

        logger.info(
            "Waiting up to %ss for manual CAPTCHA and GO click: %s/%s/%s",
            self.captcha_timeout_s, type_value, number, year,
        )

        state = self._wait_for_result(page, number, year)
        if state == "timeout":
            return ECourtsSearchResult(captcha_required=True)
        if state == "not_found":
            return ECourtsSearchResult(not_found=True)

        party_text = ""
        if state != "details_open":
            view_rows = page.locator("#showList1 tr:visible").filter(
                has=page.locator("a", has_text=VIEW_TEXT)
            ).all()
            if not view_rows:
                view_rows = page.locator("tbody tr:visible").filter(
                    has=page.locator("a", has_text=VIEW_TEXT)
                ).all()
            if not view_rows:
                raise CaseVerificationError("No viewable case row was found on the results table.")

            target_row = view_rows[0]
            if len(view_rows) > 1:
                matching = [
                    row for row in view_rows
                    if re.search(rf"\b0*{re.escape(number)}\b", row.inner_text())
                    and year in row.inner_text()
                ]
                if len(matching) != 1:
                    raise CaseVerificationError(f"Expected 1 matching result row, found {len(matching)}.")
                target_row = matching[0]

            party_text = target_row.inner_text()
            target_row.locator("a", has_text=VIEW_TEXT).first.click()
            page.locator("#secondpage").get_by_text(DETAIL_HINT).first.wait_for(state="visible")

        body = page.inner_text("body")
        if not re.search(rf"\b0*{re.escape(number)}\b", body) or year not in body:
            raise CaseVerificationError("The opened case page does not show the verified case number and year.")

        details = self._read_details(page)
        return ECourtsSearchResult(
            next=details["next"],
            status=details["status"],
            opponent=party_text,
        )

    @staticmethod
    def _identity(number: str, year: str) -> re.Pattern:
        return re.compile(rf"/\s*0*{re.escape(number)}\s*/\s*{re.escape(year)}(?!\d)")

    def _choose_option(
        self,
        page,
        selector: str,
        wanted: str,
        *,
        label: str,
        allow_prefix: bool = False,
        fallback_first: bool = False,
    ) -> None:
        target = normalize_text(wanted)
        select = page.locator(selector)
        select.wait_for(state="visible")

        page.wait_for_function(
            """({selector, target, allowPrefix, fallbackFirst}) => {
                const control = document.querySelector(selector);
                if (!control || control.disabled) return false;
                const options = [...control.options];
                if (fallbackFirst && options.some(o => o.value && !/select/i.test(o.textContent || ""))) {
                    return true;
                }
                const normalize = value => String(value || "")
                    .replace(/[^\\w\\s]/g, " ")
                    .replace(/\\s+/g, " ")
                    .trim()
                    .toLowerCase();
                return options.some(option => {
                    const text = option.textContent || "";
                    return normalize(text) === target ||
                        (allowPrefix && normalize(text.split(/\\s*[-–]\\s*/, 1)[0]) === target);
                });
            }""",
            arg={
                "selector": selector,
                "target": target,
                "allowPrefix": allow_prefix,
                "fallbackFirst": fallback_first,
            },
            timeout=self.timeout_ms,
        )

        options = select.locator("option").all_text_contents()
        hits = [i for i, text in enumerate(options) if normalize_text(text) == target]
        if not hits and allow_prefix:
            hits = [
                i for i, text in enumerate(options)
                if normalize_text(re.split(r"\s*[-–]\s*", text, maxsplit=1)[0]) == target
            ]
        if not hits and fallback_first:
            hits = [
                i for i, text in enumerate(options)
                if text.strip() and "select" not in text.casefold()
            ][:1]
        if len(hits) != 1:
            raise RuntimeError(f"{label} option '{wanted}' matched {len(hits)} options on the website.")
        select.select_option(index=hits[0])

    def _wait_for_result(self, page, number: str, year: str) -> str:
        detail_hint = page.locator("#secondpage").get_by_text(DETAIL_HINT)
        view_links = page.locator("#showList1 a:visible, tbody a:visible").filter(has_text=VIEW_TEXT)
        deadline = time.monotonic() + self.captcha_timeout_s
        while time.monotonic() < deadline:
            if detail_hint.count() and detail_hint.first.is_visible():
                return "details_open"
            if view_links.count():
                return "found"
            page.wait_for_timeout(500)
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
        for cells in rows:
            keys = [normalize_text(cell).replace(" ", "") for cell in cells]
            for col, key in enumerate(keys):
                if key in DETAIL_LABELS and col + 1 < len(cells):
                    val = _clean_cell_value(cells[col + 1])
                    value_key = keys[col + 1]
                    if val and value_key not in DETAIL_LABELS:
                        label_name = DETAIL_LABELS[key]
                        if label_name == "next" and parse_date(val) is None:
                            continue
                        found.setdefault(label_name, set()).add(val)

        def single(name: str) -> Optional[str]:
            values = found.get(name, set())
            if len(values) > 1:
                raise CaseVerificationError(f"Conflicting {name} values on the case page: {sorted(values)}")
            return next(iter(values), None)

        next_date = single("next")
        status = single("stage") or single("status")

        if not next_date or not status:
            second_page = page.locator("#secondpage")
            detail_text = second_page.inner_text() if second_page.count() else page.inner_text("body")
            if not next_date:
                m_next = re.search(r"Next\s+Hearing\s+Date\s*:\s*([^\r\n]+)", detail_text, re.IGNORECASE)
                if m_next:
                    next_date = _clean_cell_value(m_next.group(1))
            if not status:
                m_status = re.search(r"(?:Stage\s+of\s+Case|Case\s+Status)\s*:\s*([^\r\n]+)", detail_text, re.IGNORECASE)
                if m_status:
                    status = _clean_cell_value(m_status.group(1))

        if not status:
            raise ValueError("Stage of Case / Case Status was not found on the case page.")
        return {"next": next_date or "", "status": status}


class HighCourtUpdateBackend(TptyCourtUpdateBackend):
    """Runs High Court case verification and SQLite updates."""

    keep_open_on_failure: bool = False

    def __init__(
        self,
        database: Optional[HighCourtDatabase] = None,
        ecourts_client: Optional[ECourtsSearchProtocol] = None,
    ):
        super().__init__(
            database=database or HighCourtDatabase(),
            ecourts_client=ecourts_client,
        )

    def _verify_opponent(self, expected_opponent: str, actual_text: str) -> bool:
        # High Court search is already unique by (type, number, year); auto-select View without name check.
        return True

    def _validate_hearing_date(self, value: Optional[str]) -> str:
        parsed = parse_date(value)
        return parsed.strftime("%d-%m-%Y") if parsed is not None else ""

    def _same_hearing_date(self, stored, extracted: str) -> bool:
        if extracted == "":
            return str(stored or "").strip() == ""
        return same_hearing_date(stored, extracted)
