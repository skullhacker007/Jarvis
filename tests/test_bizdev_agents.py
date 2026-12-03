from pathlib import Path

from agents.bizdev.job_scout import JobScout
from agents.bizdev.project_manager import CompanyProjectManager
from agents.bizdev.freelance_scout import FreelanceScout
from core.swarm_engine import DEFAULT_AGENTS


def test_bizdev_roster_contains_only_three_replacements(tmp_path: Path) -> None:
    bizdev = [agent for agent in DEFAULT_AGENTS if agent[2] == "sales"]
    assert len(bizdev) == 3
    assert [(agent[0], agent[1]) for agent in bizdev] == [
        ("BIZ-01", "Job Scout"),
        ("BIZ-02", "Company Project Manager"),
        ("BIZ-03", "Freelance Scout"),
    ]
    assert all(name not in {"Lead & Outreach Scout", "Proposal & Pitch Lead", "Client & Partner CRM"} for _, name, *_ in bizdev)


def test_bizdev_agents_create_and_track_records(tmp_path: Path) -> None:
    job = JobScout(tmp_path).track("Senior Python Engineer", "Example Corp", "Remote", "https://example.com/job")
    project = CompanyProjectManager(tmp_path).create("Website Relaunch", "Sam", "2026-12-31")
    freelance = FreelanceScout(tmp_path).track("Build automation dashboard", "Acme", "Upwork", "$2,000", "https://example.com/project")

    assert job["status"] == "tracked"
    assert project["status"] == "planned"
    assert freelance["status"] == "discovered"
    assert CompanyProjectManager(tmp_path).update(project["id"], status="active")["status"] == "active"
