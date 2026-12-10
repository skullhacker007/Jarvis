# Contributing to JARVIS

## Test & Verification Commands

```powershell
# Python unit tests
.\.venv\Scripts\python.exe -m unittest discover -s tests -v

# Frontend JS tests
node tests/test_voice_pipeline_controller.mjs
node tests/test_jarvis_brain.mjs

# Rust library compile / tests
cargo test --manifest-path src-tauri\Cargo.toml --lib
```

## Build Gate
After any Rust (`src-tauri/`) or frontend (`src/`) change:
1. Stop any running `Jarvis.exe` process.
2. Rebuild and update root `Jarvis.exe` via `npm run build:exe`.
3. Update the Graphify AST graph via `graphify update .`.
