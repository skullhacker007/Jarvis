# Tirupati Court Case

**Agent code:** LEG-02  
**Department:** Legal  
**Status:** Active

## Responsibility

Manages Tirupati court case information, local court proceedings, hearing schedules, documents, and case-status tracking.

## Capabilities

- Organize Tirupati court case records and hearing schedules.
- Track filing dates, court deadlines, orders, and adjournments.
- Retrieve and summarize relevant local case documents.
- Prepare structured court-case action plans.
- Preserve a clear distinction between legal information and legal advice.

## Primary Module

`agents/legal/tirupati_court_case.py`

## Workflow Monitor

The Tirupati case view lets an operator select one record by S.No and Number, then run that case only. The workflow panel shows all stages, the current stage, completed-stage progress, and live execution events from the local Python router.

The Google Sheets case worksheet uses the headers Type, Number, and Next. The court updater writes only the selected SQLite record's Next date and status. It verifies the case identity before processing and reads the record back after an update. A CAPTCHA pause or case-verification failure stops the selected-case workflow without processing other records.
