# ADR-004: Speaker Verification Fallback Behavior

- **Date:** 2026-12-10
- **Status:** Accepted

## Context
`voice/ecapa_verifier.py` previously returned `(True, 1.0, "... (open access)")` whenever no owner voiceprint was enrolled, creating a fail-open risk for sensitive actions.

## Decision
Add `require_enrolled: bool = False` and `JARVIS_ECAPA_STRICT` to `EcapaSpeakerVerifier.verify` and `verify_with_antispoof` so sensitive actions fail closed when no owner voiceprint is enrolled, and return `0.0` confidence (never `1.0`) when unenrolled.
