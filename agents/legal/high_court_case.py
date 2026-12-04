from pathlib import Path

from config import Config
from core.task_planner import TaskPlanner
from .base import LegalAgent
from .high_court_case_db import HighCourtDatabase
from .high_court_update import AndhraPradeshHighCourtClient, HighCourtUpdateBackend
from .tirupati_court_case import TirupatiWorkflowMonitor


class HighCourtCaseAgent(LegalAgent):
    agent_code = "LEG-01"
    agent_name = "High Court Case"

    def __init__(self, court_backend=None, court_database=None):
        super().__init__()
        self._court_database = court_database
        self._court_backend = court_backend

    @property
    def court_database(self) -> HighCourtDatabase:
        if self._court_database is None:
            self._court_database = HighCourtDatabase()
        return self._court_database

    @property
    def court_backend(self) -> HighCourtUpdateBackend:
        if self._court_backend is None:
            self._court_backend = HighCourtUpdateBackend(
                database=self.court_database,
                ecourts_client=AndhraPradeshHighCourtClient(headless=False),
            )
        return self._court_backend

    def get_court_case(self, case_id: int):
        return self.court_database.get_case_by_id(case_id)

    def process_court_update(self, case_id: int, on_progress=None) -> dict:
        return self.court_backend.process_case_by_id(case_id, on_progress=on_progress)

    def resume_court_updates(self) -> dict:
        return self.court_backend.resume_pending_cases()

    def execute(self, prompt: str) -> dict:
        clean_prompt = (prompt or "").strip()
        if not clean_prompt:
            return self.blocked(
                "No case-management request was provided.",
                "empty_request",
            )

        steps = TaskPlanner.decompose_directive(clean_prompt)
        plan = [step.to_dict() for step in steps]
        return self.success(
            "Prepared a structured High Court case-management action plan.",
            data={"plan": plan, "legal_advice_disclaimer": "This is case-management information, not legal advice."},
        )


class HighCourtWorkflowMonitor(TirupatiWorkflowMonitor):
    """Publishes real High Court workflow lifecycle events for a selected case."""

    def __init__(self, agent=None, log_path=None):
        super().__init__(
            agent=agent or HighCourtCaseAgent(),
            log_path=Path(log_path) if log_path else Config.BASE_DIR / "data" / "logs" / "high_court_workflow.jsonl",
        )
