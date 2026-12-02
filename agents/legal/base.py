from dataclasses import asdict, dataclass, field
from typing import Any, Dict, Optional


@dataclass
class LegalAgentResult:
    agent_code: str
    agent_name: str
    status: str
    response: str
    citations: list = field(default_factory=list)
    data: Optional[Dict[str, Any]] = None

    def to_dict(self) -> Dict[str, Any]:
        return asdict(self)


class LegalAgent:
    agent_code = ""
    agent_name = ""

    def success(self, response: str, citations: Optional[list] = None, data: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
        return LegalAgentResult(
            agent_code=self.agent_code,
            agent_name=self.agent_name,
            status="ok",
            response=response,
            citations=citations or [],
            data=data,
        ).to_dict()

    def blocked(self, response: str, reason: str, data: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
        return LegalAgentResult(
            agent_code=self.agent_code,
            agent_name=self.agent_name,
            status="blocked",
            response=response,
            citations=[],
            data={"reason": reason, **(data or {})},
        ).to_dict()
