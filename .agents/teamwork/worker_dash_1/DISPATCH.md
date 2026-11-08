# Task Assignment: Dashboard Redesign, Build & Release Sync (Worker)

## Context
You are the Lead Implementation Engineer (`worker_dash_1`).
Working Directory: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_dash_1\`
Original Request: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md`
Master Project Spec: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md`
Explorer Findings:
- Explorer 1 (UI & Design Analysis): `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_dash_1\handoff.md`
- Explorer 2 (React Codebase & Data Flow): `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_dash_2\handoff.md`
- Explorer 3 (API Contracts & Release Packaging): `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_dash_3\handoff.md`

## MANDATORY INTEGRITY WARNING
> DO NOT CHEAT. All implementations must be genuine. DO NOT
> hardcode test results, create dummy/facade implementations, or
> circumvent the intended task. A teamwork_auditor will independently
> verify your work. Integrity violations WILL be detected and your
> work WILL be rejected.

## Objective & Scope Boundaries
Your mission encompasses Milestones M1 and M2:
1. **Redesign React Dashboard UI**:
   - Apply design language, monospace font, neat cards, tables, and minimal tone pills from `mau_thiet_ke/tongquan.html` and `mau_thiet_ke/chi_tiet_swap.html` into `bot_ban_moi/07_dashboard/src/`.
   - Organize screens via clean Tab Navigation (`[Tổng quan]`, `[Chi tiết swap]`, `[Kỹ thuật / Telemetry]`):
     * **Tổng quan**: Exact 3-column layout (`260px 1fr 340px`) matching `tongquan.html` (Status Panel, Decision Card with 56px mono intent + 6 KPI cards + compact Candle chart, Trades Table + Total PnL + alert card).
     * **Chi tiết swap**: Exact 2-column layout (`1.5fr 1fr`) matching `chi_tiet_swap.html`:
       - Left (1.5fr): "Mô hình chi phí" table (10 items: Chiều lệnh, Lượng vào → ước nhận, Nhận tối thiểu, Phí pool, Trượt giá / price impact, Phí gas, Dung sai trượt, requiredTargetBps, plannedTargetBps, Tổng chi phí vòng lệnh).
       - Right (1fr): "Giá từng nguồn" table (OKX, Kraken, age, timestamp + deviation / consensus pills) AND "Ứng viên theo fee tier" table (candidates with "Đã chọn" pill and ranking note).
     * **Kỹ thuật / Telemetry**: House the 11 detailed telemetry sections so that ZERO data, diagnostics, or host indicators (L1-L9) from the API are lost.
     * **Cross-link**: Decision Card and KPI cards in Overview should have a clean link `[Xem chi tiết mô hình swap →]` that directly switches to the "Chi tiết swap" tab.
   - PRESERVE 100% of live real-time API integrations (`http://127.0.0.1:8787`): `/health`, `/api/status`, `/api/market`, `/api/ledger`, `/api/candles`, `/api/alerts`, `/api/halt`, Bearer token authentication, 2-step clear token, 2-step kill switch.
2. **Typecheck and Static Production Build**:
   - Run `npm run typecheck` in `bot_ban_moi/07_dashboard/` and ensure 0 TypeScript errors.
   - Run `npm run build` in `bot_ban_moi/07_dashboard/` to generate `bot_ban_moi/07_dashboard/dist/`.
   - Ensure vendor asset (`vendor/lightweight-charts.standalone.production.js`) is present and relative asset links are intact (`base: './'`).
3. **Commercial Release Synchronization & Re-packaging**:
   - Clean `release/ATH-Bot/dashboard/dist/assets/` to eliminate orphaned previous build hashes.
   - Copy all contents of `bot_ban_moi/07_dashboard/dist/*` to `release/ATH-Bot/dashboard/dist/` (and root `release/ATH-Bot/dashboard/` if applicable).
   - Re-pack `release/ATH-Bot-v1.0.0-windows-x64.zip` using PowerShell `Compress-Archive` with the exact standalone release folder structure.
4. **Execution Verification (Zero .bat Policy)**:
   - Verify that NO `.bat` files are created or referenced.
   - Run independent verification commands to test loopback HTTP 200 response on `/health`, `/`, and all static JS/CSS assets without 404/500 errors.
   - Verify that `ATH-Bot.exe` launches properly and opens the dashboard without error.

## Write Ownership
You exclusively own:
- Files in `bot_ban_moi/07_dashboard/src/` (`App.tsx`, `components/`, `views/`, etc.)
- Build and output files in `bot_ban_moi/07_dashboard/dist/`
- Target release files in `release/ATH-Bot/dashboard/dist/` and `release/ATH-Bot-v1.0.0-windows-x64.zip`
- Your working directory: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_dash_1\`

You MUST NOT touch:
- Any other agent directory in `.agents/teamwork/`
- Backend Rust code or Go shell code unless strictly necessary (they are already verified passing)

## Completion Criteria & Output
1. `npm run typecheck` exits with 0 errors.
2. `npm run build` exits with 0 errors and generates fresh `dist/`.
3. Release directory `release/ATH-Bot/dashboard/dist/` is synchronized and contains fresh assets.
4. `release/ATH-Bot-v1.0.0-windows-x64.zip` is re-created with the updated dashboard.
5. Verification commands demonstrate HTTP 200 for index and assets on loopback port 8787.
6. Zero `.bat` files.
7. Write your detailed handoff report to `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_dash_1\handoff.md`.
8. Send a completion message to the orchestrator (`556138a6-5ab0-4261-a088-08990b47f83c`).

## 2026-11-07T17:27:44Z
**Context**: Worker 1 Status Check
**Content**: Heartbeat check. Please update your progress.md with your latest implementation progress (components modified, typecheck/build status) and estimated time to completion.
**Action**: Continue work and update progress.md.
