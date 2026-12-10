# Security Policy

## Reporting a Vulnerability

If you discover a security issue (e.g., command-guard bypass, DPAPI vault leak, local auth bypass on `:5008`, or SSRF), please report it privately to the repository maintainer rather than opening a public issue.

## Security Architecture Summary
- **Secrets:** Stored in `.env.local` (gitignored) or encrypted at rest via Windows DPAPI (`data/vault.enc`).
- **Local Auth:** `:5008` HTTP/WebSocket endpoints require the per-session bearer token in `data/cache/.local_token`.
- **Guards:** `src-tauri/src/safety.rs` hard-blocks destructive commands (`delete_file`, `rmdir`, `format`, `diskpart`, `clear_memory_items`) and `src-tauri/src/permissions.rs` enforces `Allow` / `Ask` / `Deny` policies.
