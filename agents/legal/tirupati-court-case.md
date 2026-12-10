# Tirupati Court Case

**Agent code:** LEG-02  
**Department:** Legal  
**Status:** Active

## Responsibility

Manages Tirupati court case information, local court proceedings, hearing schedules, documents, and case-status tracking. Preserves a clear distinction between legal information and legal advice.

## Inputs and Outputs

- **Inputs:** Selected case record (`S.No` and `Number`), Playwright court portal responses, and workflow monitor actions (`src/modules/tirupatiWorkflow.js`).
- **Outputs:** Updated `Next` date and case status in SQLite/Google Sheets, plus live stage progress events on `:5008`.

## Data Store

- **SQLite:** `JarvisDB/AgentMode/agents/legal/Tpty Court Update/`
- **Google Sheets:** Case worksheet using headers `Type`, `Number`, and `Next`, accessed via `google-auth` service account in `credentials/`.

## Runtime Entry Point

- Agent: `agents/legal/tirupati_court_case.py`
- Updater & DB: `agents/legal/tpty_court_update.py`, `agents/legal/tpty_court_update_db.py`

## Workflow Monitor

The Tirupati case view lets an operator select one record by `S.No` and `Number`, then run that case only. The workflow panel shows all stages, the current stage, completed-stage progress, and live execution events from the local Python router. The court updater writes only the selected SQLite record's `Next` date and status, verifies case identity before processing, and reads the record back after an update.

## Status and Known Limits

- Active. A CAPTCHA pause or case-verification failure stops the selected-case workflow without processing other records.

## Tests

- `tests/test_legal_agents.py`
- `tests/test_tirupati_workflow.py`
- `tests/test_tpty_court_update.py`
- `tests/test_tpty_court_update_db.py`

## Data-Handling Note

Case numbers, hearing dates, and court status records are stored locally in `JarvisDB/AgentMode/agents/legal/Tpty Court Update/` (gitignored) until manually archived or deleted by the operator.
