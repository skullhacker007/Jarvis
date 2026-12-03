from __future__ import annotations

import sqlite3
from contextlib import contextmanager
from datetime import datetime, timezone
from pathlib import Path
from typing import Iterable, Optional


PROJECT_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_DB_PATH = (
    PROJECT_ROOT
    / "JarvisDB"
    / "AgentMode"
    / "agents"
    / "legal"
    / "Tpty Court Update"
    / "tpty_court.db"
)

_UNSET = object()


def utc_now() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="milliseconds").replace("+00:00", "Z")


class TptyCourtDatabase:
    def __init__(self, db_path: Optional[Path | str] = None):
        self.db_path = Path(db_path) if db_path is not None else DEFAULT_DB_PATH
        self.db_path.parent.mkdir(parents=True, exist_ok=True)
        self.initialize()

    @contextmanager
    def connect(self) -> Iterable[sqlite3.Connection]:
        connection = sqlite3.connect(str(self.db_path), timeout=10.0)
        connection.row_factory = sqlite3.Row
        connection.execute("PRAGMA foreign_keys = ON")
        try:
            yield connection
        finally:
            connection.close()

    def initialize(self) -> int:
        with self.connect() as connection:
            connection.execute("SELECT 1 FROM court_cases LIMIT 1")
            return 0

    def list_cases(self) -> list[dict]:
        with self.connect() as connection:
            rows = connection.execute(
                "SELECT * FROM court_cases ORDER BY id"
            ).fetchall()
            return [dict(row) for row in rows]

    @staticmethod
    def _integer_identity(case_number, year) -> tuple[int, int]:
        return int(str(case_number).strip()), int(str(year).strip())

    def get_case(self, case_type: str, case_number: int | str, year: int | str) -> Optional[dict]:
        case_number, year = self._integer_identity(case_number, year)
        with self.connect() as connection:
            row = connection.execute(
                """
                SELECT * FROM court_cases
                WHERE case_type = ? AND case_number = ? AND year = ?
                """,
                (case_type, case_number, year),
            ).fetchone()
            return dict(row) if row else None

    def update_dynamic_fields(
        self,
        case_type: str,
        case_number: int | str,
        year: int | str,
        *,
        next_hearing: Optional[str] = None,
        status: Optional[str] = None,
        workflow_status: Optional[str] = None,
        last_error: object = _UNSET,
    ) -> bool:
        case_number, year = self._integer_identity(case_number, year)
        fields = []
        values = []
        if next_hearing is not None:
            fields.append("next_hearing = ?")
            values.append(next_hearing)
        if status is not None:
            fields.append("status = ?")
            values.append(status)

        if not fields:
            return False

        values.extend((case_type, case_number, year))
        with self.connect() as connection:
            cursor = connection.execute(
                f"""
                UPDATE court_cases
                SET {", ".join(fields)}
                WHERE case_type = ? AND case_number = ? AND year = ?
                """,
                values,
            )
            connection.commit()
            return cursor.rowcount == 1

    def delete_case(self, case_type: str, case_number: int | str, year: int | str) -> bool:
        case_number, year = self._integer_identity(case_number, year)
        with self.connect() as connection:
            cursor = connection.execute(
                """
                DELETE FROM court_cases
                WHERE case_type = ? AND case_number = ? AND year = ?
                """,
                (case_type, case_number, year),
            )
            connection.commit()
            return cursor.rowcount == 1
