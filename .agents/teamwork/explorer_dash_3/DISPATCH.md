# Task Assignment: Backend Contracts, Build & Packaging Analysis (Explorer 3)

## Context
You are Explorer 3 (`explorer_dash_3`) on a software engineering team.
Working Directory: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_dash_3\`
Original Request: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md`

## Mission
Investigate the backend API contracts, build system, and commercial packaging pipeline:
1. Backend Axum HTTP server responses from `bot_ban_moi/06_ma_van_hanh/api/src/` (and engine) to confirm exact JSON schemas provided to the dashboard.
2. Build commands and requirements for `bot_ban_moi/07_dashboard/` (Vite build, TypeScript check, output assets in `dist/`).
3. Packaging and synchronization workflow for `release/ATH-Bot/dashboard/` and `.zip`.
4. Verification mechanisms for `ATH-Bot.exe`, loopback HTTP serving, and dashboard launch without `.bat`.

## Investigation Scope
1. **Backend API Contracts**:
   - Inspect `bot_ban_moi/06_ma_van_hanh/api/src/routes.rs` and related handlers.
   - List all available API endpoints, response structs/JSON schemas (system status, market decisions, swap cost model, price sources, fee tiers, token auth).
   - Check how static files are served (`ServeDir` pointing to `dashboard/dist`).
2. **Dashboard Build & Bundle Output**:
   - Inspect `bot_ban_moi/07_dashboard/package.json` build scripts, dependencies, build targets.
   - Verify how static assets (`index.html`, js chunks, css chunks, fonts) are generated.
   - Identify any potential build pitfalls (e.g. strict type errors, asset path resolution `./` vs `/`).
3. **Packaging & Release Synchronization**:
   - Check the directory structure in `release/ATH-Bot/` and `release/ATH-Bot/dashboard/`.
   - Document the exact steps needed to synchronize `dist/` into `release/ATH-Bot/dashboard/`.
   - Document how `release/ATH-Bot-v1.0.0-windows-x64.zip` was built and how to cleanly re-pack it.
4. **Independent Verification Strategy**:
   - How to test that `ATH-Bot.exe` launches the backend and opens `http://127.0.0.1:8787` cleanly.
   - How to verify HTTP 200 for index and all static assets without 404s.
   - Ensure zero `.bat` file usage in testing or runtime.

## Output Requirements
Write your detailed analysis report to `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_dash_3\handoff.md`.
Follow the Handoff Protocol: Observation, Logic Chain, Caveats, Conclusion, Recommendations.
Do NOT modify or write any source code files. You are read-only.
When finished, send a short message to the orchestrator referencing the file path.


## 2026-11-07T16:56:39Z
You are Explorer 3 (`explorer_dash_3`).
Working Directory: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_dash_3\`
Original Request: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md`
Dispatch File: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_dash_3\DISPATCH.md`

Read `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md` and your `DISPATCH.md` first.
Your mission is to investigate backend API contracts, build configuration, and commercial packaging pipeline:
1. Inspect Axum backend route handlers (`bot_ban_moi/06_ma_van_hanh/api/src/`) and engine structs to confirm exact JSON schemas provided to the dashboard (system status, market decisions, swap cost model, price sources, fee tiers, auth tokens).
2. Inspect `bot_ban_moi/07_dashboard/` build scripts (`npm run build`, `npm run typecheck`) and asset paths.
3. Review packaging layout in `release/ATH-Bot/` and synchronization into `release/ATH-Bot/dashboard/`, plus zip packing.
4. Define independent verification methods for `ATH-Bot.exe`, loopback HTTP serving, and dashboard launch without `.bat`.

Do NOT write code or modify any source files. Write your structured handoff report to:
`c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_dash_3\handoff.md`
When done, message the orchestrator (`556138a6-5ab0-4261-a088-08990b47f83c`) with your completion summary.


## 2026-11-07T17:08:19Z
**Context**: Survey Phase Status Check
**Content**: Heartbeat check. Please update your progress.md with your latest investigation status and estimated completion for handoff.md.
**Action**: Continue analysis and update progress.md.
