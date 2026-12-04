"""SQLite access for the High Court court_cases table."""
from __future__ import annotations

import sqlite3
from contextlib import contextmanager
from pathlib import Path
from typing import Iterator, Mapping, Optional


PROJECT_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_DB_PATH = (
    PROJECT_ROOT
    / "JarvisDB"
    / "AgentMode"
    / "agents"
    / "legal"
    / "High Court Case"
    / "high_court_cases.db"
)

TABLE = "court_cases"
REQUIRED_COLUMNS = frozenset({"id", "type", "number", "year", "opponent", "next", "status"})
UPDATABLE_COLUMNS = ("next", "status")


class HighCourtDatabase:
    """Read-only SQLite access for High Court case records."""

    def __init__(self, db_path: Optional[Path | str] = None):
        self.db_path = Path(db_path) if db_path is not None else DEFAULT_DB_PATH
        if not self.db_path.is_file():
            raise FileNotFoundError(f"High Court database not found: {self.db_path}")
        self.initialize()

    @contextmanager
    def connect(self) -> Iterator[sqlite3.Connection]:
        connection = sqlite3.connect(str(self.db_path), timeout=10.0)
        connection.row_factory = sqlite3.Row
        try:
            with connection:
                yield connection
        finally:
            connection.close()

    def initialize(self) -> None:
        with self.connect() as connection:
            columns = {row["name"] for row in connection.execute(f"PRAGMA table_info({TABLE})")}
        missing = sorted(REQUIRED_COLUMNS - columns)
        if missing:
            raise RuntimeError(f"{TABLE} is absent or missing columns: {missing}")

    def list_cases(self) -> list[dict]:
        with self.connect() as connection:
            rows = connection.execute(
                f"SELECT id, type, number, year, opponent, next, status FROM {TABLE} ORDER BY id"
            ).fetchall()
        return [dict(row) for row in rows]

    def get_case_by_id(self, case_id: int) -> Optional[dict]:
        with self.connect() as connection:
            row = connection.execute(
                f"SELECT id, type, number, year, opponent, next, status FROM {TABLE} WHERE id = ?",
                (case_id,),
            ).fetchone()
        return dict(row) if row else None

    def update_case_fields(
        self,
        case_id: int,
        changes: Mapping[str, str],
        expected: Mapping[str, object],
    ) -> bool:
        """Write only the changed columns (next, status) if they still hold expected values."""
        if not changes:
            raise ValueError("No changes to write.")
        unknown = set(changes) - set(UPDATABLE_COLUMNS)
        if unknown:
            raise ValueError(f"Columns that may not be updated: {sorted(unknown)}")
        if set(expected) != set(changes):
            raise ValueError("expected must contain exactly the columns being changed.")

        columns = list(changes)
        assignments = ", ".join(f"{column} = ?" for column in columns)
        guards = " AND ".join(f"{column} IS ?" for column in columns)
        values = [*(changes[c] for c in columns), case_id, *(expected[c] for c in columns)]
        with self.connect() as connection:
            cursor = connection.execute(
                f"UPDATE {TABLE} SET {assignments} WHERE id = ? AND {guards}",
                values,
            )
            return cursor.rowcount == 1
