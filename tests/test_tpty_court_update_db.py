import sqlite3
import shutil
import tempfile
import unittest
from pathlib import Path

from agents.legal.tpty_court_update_db import TptyCourtDatabase


class TestTptyCourtUpdateDatabase(unittest.TestCase):
    def setUp(self):
        self.temp_dir = tempfile.TemporaryDirectory()
        self.db_path = Path(self.temp_dir.name) / "tpty_court.db"
        live_path = Path(__file__).resolve().parents[1] / "JarvisDB" / "AgentMode" / "agents" / "legal" / "Tpty Court Update" / "tpty_court.db"
        shutil.copy2(live_path, self.db_path)
        self.database = TptyCourtDatabase(self.db_path)

    def tearDown(self):
        self.temp_dir.cleanup()

    def test_connection_integrity_schema_and_single_table(self):
        with self.database.connect() as connection:
            integrity = connection.execute("PRAGMA integrity_check").fetchone()[0]
            tables = [
                row[0]
                for row in connection.execute(
                    "SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name"
                )
            ]
        self.assertEqual(integrity, "ok")
        self.assertEqual(tables, ["court_cases"])

    def test_schema_and_unique_constraint(self):
        with self.database.connect() as connection:
            columns = connection.execute("PRAGMA table_info(court_cases)").fetchall()
            self.assertEqual(
                [row[1] for row in columns],
                [
                    "id",
                    "type",
                    "number",
                    "year",
                    "opponent",
                    "next",
                    "status",
                ],
            )
            indexes = connection.execute("PRAGMA index_list(court_cases)").fetchall()
            self.assertTrue(any(row[2] == 1 for row in indexes))
            column_types = {
                row[1]: row[2]
                for row in columns
            }
            self.assertEqual(column_types["number"], "INTEGER")
            self.assertEqual(column_types["year"], "INTEGER")
            with self.assertRaises(sqlite3.IntegrityError):
                connection.execute(
                    """
                    INSERT INTO court_cases
                    (type, number, year, opponent)
                    VALUES (?, ?, ?, ?)
                    """,
                    ("EP", 100038, 2022, "Duplicate"),
                )

    def test_initial_records_are_exact_and_repeatable(self):
        cases = self.database.list_cases()
        self.assertEqual(len(cases), 6)
        TptyCourtDatabase(self.db_path)
        self.assertEqual(len(self.database.list_cases()), 6)

    def test_fixed_details_protected_dynamic_fields_and_crud(self):
        case = next(
            item for item in self.database.list_cases()
            if (item["type"], item["number"], item["year"]) == ("EP", 100038, 2022)
        )
        self.assertTrue(
            self.database.update_case_fields(
                case["id"],
                {"next": "24-12-2026", "status": "Hearing scheduled"},
                {"next": case["next"], "status": case["status"]},
            )
        )
        updated = self.database.get_case_by_id(case["id"])
        self.assertEqual(updated["next"], "24-12-2026")
        self.assertEqual(updated["status"], "Hearing scheduled")
        self.assertEqual(updated["opponent"], "Nirmala")

        self.assertFalse(
            self.database.update_case_fields(
                case["id"],
                {"next": "25-12-2026"},
                {"next": case["next"]},
            )
        )
        with self.database.connect() as connection:
            with self.assertRaises(sqlite3.IntegrityError):
                connection.execute(
                    "UPDATE court_cases SET opponent = ? WHERE id = ?",
                    ("Changed", case["id"]),
                )



if __name__ == "__main__":
    unittest.main()
