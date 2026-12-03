from pathlib import Path
from typing import Any, Dict, Optional

from .base import BizDevStore, utc_now


class FreelanceScout:
    code = "BIZ-03"
    name = "Freelance Scout"

    def __init__(self, root: Optional[Path] = None) -> None:
        self.store = BizDevStore(root or Path(__file__).resolve().parents[2], "freelance.json")

    def track(self, title: str, client: str = "", platform: str = "", budget: str = "", url: str = "", status: str = "discovered") -> Dict[str, Any]:
        records = self.store.load()
        record = {
            "id": f"freelance-{len(records) + 1}",
            "title": title.strip(),
            "client": client.strip(),
            "platform": platform.strip(),
            "budget": budget.strip(),
            "url": url.strip(),
            "status": status.strip() or "discovered",
            "createdAt": utc_now(),
            "updatedAt": utc_now(),
        }
        records.append(record)
        self.store.save(records)
        return record

    def list(self, status: Optional[str] = None) -> list[Dict[str, Any]]:
        records = self.store.load()
        return [r for r in records if status is None or r.get("status") == status]
