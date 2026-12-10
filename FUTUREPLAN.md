# JARVIS Future Capabilities Roadmap

This document tracks planned and proposed desktop, browser, and system-automation capabilities. All items are subject to `src-tauri/src/safety.rs` guards and the `Allow` / `Ask` / `Deny` policy in `src-tauri/src/permissions.rs`.

## 1. Read-Only & Monitoring

| Capability | Status | Guard Required | Notes |
| :--- | :--- | :--- | :--- |
| Active screen control (capture, multi-monitor, DPI) | Implemented | `Allow` (local) | WGC + GDI fallback in `desktop_intel.rs` |
| Scan active window (control tree and text) | Implemented | `Allow` (local) | Win32 UIA (`EnumChildWindows`) |
| Capture, scan, and control (screenshots, OCR, vision) | Implemented | `Allow` / `Ask` | Windows Native OCR + Vision LLM |
| Application inspection (installed apps, windows, versions) | Planned | `Allow` | Read-only inventory |
| System monitoring (CPU, memory, disk, network) | Implemented | `Allow` | `core/telemetry.py` |
| Windows event logs and error reports | Planned | `Ask` | Read-only diagnostics |
| Network diagnostics (HTTP, connectivity, ping, open ports) | Planned | `Ask` | SSRF validation via `core/url_safety.py` |
| Date, time, and time zone | Implemented | `Allow` | Dynamic host context (`core/context.py`) |
| Network device discovery | Implemented | `Allow` | ADB USB + mDNS |

## 2. Reversible & Interactive Automation

| Capability | Status | Guard Required | Notes |
| :--- | :--- | :--- | :--- |
| Desktop control (click UI, mouse, keyboard, hotkeys) | Implemented | `Allow` / `Ask` | Routed via `control_bus.rs` |
| Window management (switch, minimize, maximize, resize, move, close) | Implemented | `Allow` / `Ask` | `win_control.rs` |
| Dialogs, popups, and file pickers | Planned | `Ask` | UIA dialog handling |
| Playwright browser controller (click, type, scroll, forms, downloads, uploads) | Implemented | `Ask` | Persistent Chromium on `:5006` |
| Browser launch (Chrome, Edge, Firefox, headless) & CDP attach | Planned | `Ask` | CDP attach to everyday browser |
| Browser tabs, history, cookies, and PDFs | Planned | `Ask` | Requires explicit permission |
| Clipboard (text, images, files) | Implemented | `Allow` / `Ask` | `paste_tx.rs` |
| Files (read, write, create, move, copy, search, watch) | Partial | `Ask` | Write/move requires policy |
| Open, edit, and convert documents, PDFs, and spreadsheets | Planned | `Ask` | Office / document automation |
| Archive compress and extract | Planned | `Ask` | Local archive helper |
| Launch, list, and close apps | Implemented | `Allow` / `Ask` | Force-quit requires `Ask` |
| Audio (volume, mute, output device) & Display (brightness, layout) | Partial | `Allow` / `Ask` | System audio ducking active |
| Microphone and camera (voice and vision) | Implemented | `Allow` | Local audio + MediaPipe |
| Windows Settings pages, notifications, printers | Planned | `Ask` | OS integration |
| Wi-Fi, Bluetooth, and network adapters | Planned | `Ask` | Adapter state changes require `Ask` |
| JARVIS self-control (window, settings, restart, reload, action log, backup) | Partial | `Allow` / `Ask` | Core window/log active |
| Multi-step task execution, workflow recorder, scheduler, session management | Partial | `Ask` | `core/task_planner.py` |
| Error detection and recovery, permission manager, Automation API | Implemented | `Allow` / `Ask` | `permissions.rs` + `swarm.rs` |
| Connectors (email, calendar, messaging, cloud storage) | Planned | `Ask` | OAuth / scoped credentials |

## 3. Destructive, Privileged & Remote Operations

> [!IMPORTANT]
> Items below are **not allowed by default**. Each requires explicit policy design, `safety.rs` / `permissions.rs` guard implementation, and user approval before enabling.

| Capability | Status | Guard Required | Notes |
| :--- | :--- | :--- | :--- |
| File/folder deletion & Recycle Bin | Requires policy design | `Ask` + hard-block on system/root paths | Currently hard-blocked (`delete_file`, `rmdir`) in `safety.rs` |
| Shell and scripting (PowerShell, cmd, Python, elevated) | Partial | `Ask` + `safety.rs` deny list | Obfuscated payloads, `format`, `diskpart`, `bcdedit` blocked |
| Install software and updates (`winget` / installers) | Planned | `Ask` + UAC confirmation | Requires explicit approval |
| Silent uninstall (`msiexec`, `winget`, registry strings) | Planned | `Ask` + policy design | Destructive; requires approval |
| Windows Services (start, stop, check, delete) | Planned | `Ask` + `Deny` on `delete` | Service deletion requires policy design |
| Scheduled tasks (create, run, list, delete) | Planned | `Ask` | Persistent execution guard |
| Registry (read, write, and delete keys) | Planned | `Ask` (write/delete) | High-risk; requires policy design |
| Environment variables (read and set) | Planned | `Ask` (write) | System/user scope guard |
| Power (sleep, shutdown, restart, lock) | Planned | `Ask` + confirmation | Prevents accidental shutdown |
| Admin rights (elevated launch, autostart at logon) | Partial | `Ask` + UAC | `set_auto_startup` active |
| Remote PC Control | Planned | `Ask` + mTLS / token auth + policy design | Out of scope until security review |
| Hard-blocked operations (`format`, `diskpart`, `bcdedit`, `clear_memory_items`) | **Rejected / Hard-Blocked** | `Deny` (`safety.rs`) | Permanently blocked |
