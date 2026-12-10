# High Court Case

**Agent code:** LEG-01  
**Department:** Legal  
**Status:** Active

## Responsibility

Manages High Court case information, proceedings, hearings, deadlines, documents, and case-status tracking. Preserves a clear distinction between legal information and legal advice.

## Inputs and Outputs

- **Inputs:** Case query/number, S.No selection, Playwright court portal responses, and Google Sheets sync commands.
- **Outputs:** Structured case-status records, hearing schedules, action plans, and updated SQLite/Sheets rows.

## Data Store

- **SQLite:** `JarvisDB/AgentMode/agents/legal/High Court Case/`
- **Google Sheets:** Synced via `google-auth` service account credentials in `credentials/` (gitignored).

## Runtime Entry Point

- Agent: `agents/legal/high_court_case.py`
- Updater & DB: `agents/legal/high_court_update.py`, `agents/legal/high_court_case_db.py`

## Status and Known Limits

- Active via Playwright court updater and local `:5008` router.
- Requires valid service-account key in `credentials/` for Google Sheets sync; court portal CAPTCHAs pause execution for manual operator input.

## Tests

- `tests/test_legal_agents.py`
- `tests/test_high_court_workflow.py`

## Data-Handling Note

Case numbers, party/hearing metadata, and court status updates are stored locally in `JarvisDB/AgentMode/agents/legal/High Court Case/` (gitignored) until manually archived or deleted by the operator.
