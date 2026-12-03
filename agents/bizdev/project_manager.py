from pathlib import Path
from typing import Any, Dict, Optional

from .base import BizDevStore, utc_now


class CompanyProjectManager:
    code = "BIZ-02"
    name = "Company Project Manager"

    def __init__(self, root: Optional[Path] = None) -> None:
        self.store = BizDevStore(root or Path(__file__).resolve().parents[2], "projects.json")

    def create(self, name: str, owner: str = "", deadline: str = "", status: str = "planned") -> Dict[str, Any]:
        records = self.store.load()
        record = {
            "id": f"project-{len(records) + 1}",
            "name": name.strip(),
            "owner": owner.strip(),
            "deadline": deadline.strip(),
            "status": status.strip() or "planned",
            "milestones": [],
            "createdAt": utc_now(),
            "updatedAt": utc_now(),
        }
        records.append(record)
        self.store.save(records)
        return record

    def update(self, project_id: str, **changes: Any) -> Optional[Dict[str, Any]]:
        records = self.store.load()
        for record in records:
            if record.get("id") == project_id:
                allowed = {"name", "owner", "deadline", "status", "milestones"}
                for key, value in changes.items():
                    if key in allowed:
                        record[key] = value
                record["updatedAt"] = utc_now()
                self.store.save(records)
                return record
        return None

    def list(self, status: Optional[str] = None) -> list[Dict[str, Any]]:
        records = self.store.load()
        return [r for r in records if status is None or r.get("status") == status]
