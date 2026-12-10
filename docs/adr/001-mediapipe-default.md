# ADR-001: MediaPipe Default State

- **Date:** 2026-12-10
- **Status:** Accepted

## Context
`config.py` sets `ENABLE_MEDIAPIPE` to `"true"` by default, and `src/main.js` (`initMediaPipe()`, `GestureControlEngine`) actively uses MediaPipe Tasks Vision for webcam object detection and gesture PC control. `docs/PHASE6_CLEANUP_AUDIT.md` previously listed it as disabled by default.

## Decision
Keep MediaPipe **enabled by default** (`JARVIS_ENABLE_MEDIAPIPE=true`) and align `docs/PHASE6_CLEANUP_AUDIT.md` with `config.py`.
