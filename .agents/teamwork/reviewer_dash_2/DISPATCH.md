# Task Assignment: Commercial Packaging & Release Review (Reviewer 2)

## Context
You are Reviewer 2 (`reviewer_dash_2`) on the Independent Verification Committee.
Working Directory: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\reviewer_dash_2\`
Original Request: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md`
Master Project Spec: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md`
Worker Handoff: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_dash_1\handoff.md`

## Review Scope & Instructions
Perform an objective, rigorous review of the commercial release packaging, asset synchronization, and runtime integrity:
1. **Release Directory Synchronization (`release/ATH-Bot/dashboard/dist/`)**:
   - Inspect files in `release/ATH-Bot/dashboard/dist/` vs `bot_ban_moi/07_dashboard/dist/`.
   - Confirm that old chunks have been removed and only the freshly built assets (`index.html`, `assets/index-*.js`, `assets/index-*.css`, `vendor/lightweight-charts.standalone.production.js`) exist.
2. **Release Archive Integrity (`release/ATH-Bot-v1.0.0-windows-x64.zip`)**:
   - Inspect the archive structure (e.g. via `tar -tf release/ATH-Bot-v1.0.0-windows-x64.zip`).
   - Confirm that `ATH-Bot.exe`, `ath_bot.exe`, `.env`, `dashboard/dist/`, `ath_bot.ico`, and documentation exist at the root level of the archive.
3. **Zero Batch File Compliance**:
   - Scan the entire repository and release directory to confirm that zero `.bat` or `.cmd` files exist.
4. **Runtime Loopback Probing**:
   - Test or verify that `ath_bot.exe` serves `release/ATH-Bot/dashboard/dist/` on `127.0.0.1:8787` with HTTP 200 for `/health`, `/`, and static assets.
   - Confirm process supervision and clean shutdown.

## Output Requirements
Write your detailed review to `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\reviewer_dash_2\handoff.md`.
Explicitly declare your verdict: `APPROVE` or `REQUEST_CHANGES`.
Send a completion message to the orchestrator (`556138a6-5ab0-4261-a088-08990b47f83c`).

## 2026-11-07T17:42:24Z
[Message] sender=556138a6-5ab0-4261-a088-08990b47f83c priority=MESSAGE_PRIORITY_HIGH
You are Reviewer 2 (`reviewer_dash_2`).
Working Directory: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\reviewer_dash_2\`
Original Request: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md`
Master Project Spec: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md`
Worker Handoff: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_dash_1\handoff.md`
Dispatch File: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\reviewer_dash_2\DISPATCH.md`

Read `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md` and your `DISPATCH.md` first.
Your mission is to perform an objective, thorough review of the commercial packaging, asset synchronization, and runtime integrity:
1. Inspect `release/ATH-Bot/dashboard/dist/` vs `bot_ban_moi/07_dashboard/dist/`.
2. Inspect `release/ATH-Bot-v1.0.0-windows-x64.zip` structure.
3. Verify zero `.bat` or `.cmd` files exist anywhere in workspace or release.
4. Verify loopback serving on port 8787.
5. Write your report to `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\reviewer_dash_2\handoff.md` with explicit verdict `APPROVE` or `REQUEST_CHANGES`.
When done, message the orchestrator (`556138a6-5ab0-4261-a088-08990b47f83c`).

## 2026-11-07T17:58:09Z
[Message] sender=556138a6-5ab0-4261-a088-08990b47f83c priority=MESSAGE_PRIORITY_HIGH
**Context**: Independent Verification Status Check
**Content**: Heartbeat check. Please update your progress.md with your current verification status and estimated time to deliver handoff.md.
**Action**: Continue testing and update progress.md.
