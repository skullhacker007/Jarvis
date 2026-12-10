# ADR-003: Kokoro ONNX Model Version

- **Date:** 2026-12-10
- **Status:** Accepted

## Context
Active runtime code (`scripts/neural_tts_service.py`, `voice/tts_piper.py`) and local weights (`models/kokoro/kokoro-v0_19.onnx`) use `kokoro-v0_19.onnx`, whereas `docs/BASELINE_REPORT.md` cited `kokoro-v1.0.int8.onnx` from the Phase 0 machine snapshot.

## Decision
Standardize all active documentation on `models/kokoro/kokoro-v0_19.onnx` and label `docs/BASELINE_REPORT.md` as a historical snapshot.
