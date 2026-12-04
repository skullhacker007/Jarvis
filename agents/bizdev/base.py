import json
import threading
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Dict, Iterable


def utc_now() -> str:
    return datetime.now(timezone.utc).isoformat()


class BizDevStore:
    def __init__(self, root: Path, filename: str) -> None:
        self.path = root / "data" / "bizdev" / filename
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self._lock = threading.Lock()

    def load(self) -> list[Dict[str, Any]]:
        with self._lock:
            if not self.path.exists():
                return []
            try:
                data = json.loads(self.path.read_text(encoding="utf-8"))
                return data if isinstance(data, list) else []
            except json.JSONDecodeError:
                return []

    def save(self, records: Iterable[Dict[str, Any]]) -> None:
        payload = json.dumps(list(records), indent=2, ensure_ascii=False)
        with self._lock:
            tmp_path = self.path.with_suffix(".tmp")
            tmp_path.write_text(payload, encoding="utf-8")
            tmp_path.replace(self.path)
