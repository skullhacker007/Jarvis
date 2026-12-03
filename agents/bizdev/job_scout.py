from pathlib import Path
from typing import Any, Dict, Optional

from .base import BizDevStore, utc_now


class JobScout:
    code = "BIZ-01"
    name = "Job Scout"

    def __init__(self, root: Optional[Path] = None) -> None:
        self.store = BizDevStore(root or Path(__file__).resolve().parents[2], "jobs.json")

    def track(self, title: str, company: str = "", location: str = "", url: str = "", status: str = "tracked") -> Dict[str, Any]:
        records = self.store.load()
        record = {
            "id": f"job-{len(records) + 1}",
            "title": title.strip(),
            "company": company.strip(),
            "location": location.strip(),
            "url": url.strip(),
            "status": status.strip() or "tracked",
            "createdAt": utc_now(),
            "updatedAt": utc_now(),
        }
        records.append(record)
        self.store.save(records)
        return record

    def list(self, status: Optional[str] = None) -> list[Dict[str, Any]]:
        records = self.store.load()
        return [r for r in records if status is None or r.get("status") == status]
