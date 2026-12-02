from core.task_planner import TaskPlanner
from .base import LegalAgent


class HighCourtCaseAgent(LegalAgent):
    agent_code = "LEG-01"
    agent_name = "High Court Case"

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
