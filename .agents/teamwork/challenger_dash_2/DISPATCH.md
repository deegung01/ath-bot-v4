# Task Assignment: Empirical E2E Runtime & Packaging Sandbox Verification (Challenger 2)

## Context
You are Challenger 2 (`challenger_dash_2`) on the Independent Verification Committee.
Working Directory: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\challenger_dash_2\`
Original Request: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md`
Master Project Spec: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md`
Worker Handoff: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_dash_1\handoff.md`

## Empirical Verification Scope
Act as an empirical verifier. Execute independent, empirical probes to test the commercial package and runtime behavior:
1. **Standalone Distribution Archive Validation**:
   - Inspect and verify `release/ATH-Bot-v1.0.0-windows-x64.zip`.
   - Test that unzipping extracts a complete, self-contained `ATH-Bot` package containing `ATH-Bot.exe`, `ath_bot.exe`, `.env`, and `dashboard/dist/`.
   - Confirm archive contains no corrupt files, directory traversal vulnerabilities, or broken links.
2. **Empirical Loopback HTTP Server Probe**:
   - Execute an empirical test against the release build: launch `ath_bot.exe` (or `ATH-Bot.exe`) in release mode.
   - Send HTTP requests to `http://127.0.0.1:8787`:
     * Probe `/health` (expect HTTP 200, `ok: true`)
     * Probe `/` (expect HTTP 200, contains `<div id="root">`)
     * Probe all script/style assets in `dist/assets/` and `dist/vendor/` (expect HTTP 200 for each, non-zero length)
     * Probe `/api/status` and `/api/market` with Bearer token (expect HTTP 200)
3. **Supervision & Process Lifecycle**:
   - Verify that process termination cleans up all child processes, leaving 0 lingering or orphaned `ath_bot.exe` instances.
4. **Zero .bat Execution**:
   - Confirm that the entire execution and launch cycle operates without calling or requiring any `.bat` files.

## Output Requirements
Write your empirical test report to `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\challenger_dash_2\handoff.md`.
Explicitly declare your verdict: `APPROVE` or `REQUEST_CHANGES`.
Send a completion message to the orchestrator (`556138a6-5ab0-4261-a088-08990b47f83c`).


## 2026-11-07T17:42:56Z
[Message] timestamp=2026-11-07T17:42:56Z sender=556138a6-5ab0-4261-a088-08990b47f83c priority=MESSAGE_PRIORITY_HIGH content=You are Challenger 2 (`challenger_dash_2`).
Working Directory: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\challenger_dash_2\`
Original Request: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md`
Master Project Spec: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md`
Worker Handoff: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_dash_1\handoff.md`
Dispatch File: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\challenger_dash_2\DISPATCH.md`

Read `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md` and your `DISPATCH.md` first.
Your mission is to perform empirical E2E runtime & packaging sandbox verification:
1. Validate `release/ATH-Bot-v1.0.0-windows-x64.zip` integrity and standalone extraction.
2. Probe live loopback HTTP server: test `/health`, `/`, all assets in `dist/assets/` and `dist/vendor/`, `/api/status`, `/api/market`.
3. Verify clean process termination and zero lingering background processes.
4. Verify complete absence of `.bat` files.
5. Write your empirical report to `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\challenger_dash_2\handoff.md` with explicit verdict `APPROVE` or `REQUEST_CHANGES`.
When done, message the orchestrator (`556138a6-5ab0-4261-a088-08990b47f83c`).


## 2026-11-07T17:58:47Z
[Message] timestamp=2026-11-07T17:58:47Z sender=556138a6-5ab0-4261-a088-08990b47f83c priority=MESSAGE_PRIORITY_HIGH content=**Context**: Independent Verification Status Check
**Content**: Heartbeat check. Please update your progress.md with your current verification status and estimated time to deliver handoff.md.
**Action**: Continue testing and update progress.md.
