import os
from config import LOCAL_ENV
from memory.rag_engine import HybridRAGEngine
from .base import LegalAgent


class TirupatiCourtCaseAgent(LegalAgent):
    agent_code = "LEG-02"
    agent_name = "Tirupati Court Case"

    def __init__(self, rag_engine=None, sheet_config=None):
        self.rag_engine = rag_engine or HybridRAGEngine()
        self.sheet_config = sheet_config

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
        sheets_configured = bool(
            self.sheet_config
            or LOCAL_ENV.get("GOOGLE_SHEETS_CREDENTIALS")
            or LOCAL_ENV.get("GOOGLE_APPLICATION_CREDENTIALS")
            or os.getenv("GOOGLE_SHEETS_CREDENTIALS")
            or os.getenv("GOOGLE_APPLICATION_CREDENTIALS")
        )
        if not sheets_configured:
            return self.blocked(
                "TPTY-01 hearing monitoring is unavailable because no Google Sheets integration is configured.",
                "missing_google_sheets_integration",
                data={"production_writes": False, "pilot_approval_required": True},
            )

        return self.success(
            "Google Sheets integration is configured; the production pilot is not enabled.",
            data={"production_writes": False, "pilot_approval_required": True},
        )
