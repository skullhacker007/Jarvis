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

The Agent dashboard's left-side Tirupati workflow monitor receives live stage and log events from the local Python router. The Google Sheets Input stage checks service-account access, discovers populated rows, and validates the expected A-H headers. Invalid or inaccessible sheets are reported as failed/blocked stages; later case-processing stages are not simulated.

The Sheets client writes only individual G (Next Hearing) or H (Status) cells. Before each write it re-reads the row and checks the case identity, A-F values, and current target-cell value; it then reads the row back to verify the change. Live write tests must use a separate spreadsheet configured through `GOOGLE_SHEETS_TEST_ID`, never the production spreadsheet ID.
