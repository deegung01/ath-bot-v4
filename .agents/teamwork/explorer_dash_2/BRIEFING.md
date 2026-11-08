# BRIEFING — 2026-11-07T17:11:00Z

## Mission
Analyze existing React / Vite / TypeScript dashboard source code in bot_ban_moi/07_dashboard/src/ to ensure zero data/logic loss during redesign to match mau_thiet_ke (tongquan.html and chi_tiet_swap.html).

## 🔒 My Identity
- Archetype: explorer
- Roles: investigation, synthesis
- Working directory: c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_dash_2\
- Original parent: 556138a6-5ab0-4261-a088-08990b47f83c
- Milestone: Dashboard Source & API Data Flow Analysis

## 🔒 Key Constraints
- Read-only investigation — do NOT implement or modify source code
- Only write metadata, reports, and progress in .agents\teamwork\explorer_dash_2\
- No data or logic lost: verify all existing data models, API endpoints, fields, and state bindings

## Current Parent
- Conversation ID: 556138a6-5ab0-4261-a088-08990b47f83c
- Updated: 2026-11-07T17:08:12Z

## Investigation State
- **Explored paths**:
  - `bot_ban_moi/07_dashboard/package.json`, `vite.config.ts`, `tailwind.config.js`, `tsconfig.json`, `index.html`
  - `bot_ban_moi/07_dashboard/src/` (`App.tsx`, `Header.tsx`, `api.ts`, `poll.ts`, `types.ts`, `decision.ts`, `format.ts`, `explorer.ts`)
  - All components in `src/components/` (`DecisionCard.tsx`, `StatusPanel.tsx`, `TradesTable.tsx`, `MetricCard.tsx`, `StatusBadge.tsx`, `TradingViewWrapper.tsx`, `TxHashLink.tsx`, `ui.tsx`, `Skeleton.tsx`)
  - All sections in `src/sections/` (`ChartSection.tsx`, `LatencySection.tsx`, `LedgerSection.tsx`, `LiquiditySection.tsx`, `NotesSection.tsx`, `PoolSection.tsx`, `PricesSection.tsx`, `StatusSection.tsx`, `SwapSection.tsx`, `VolumeSection.tsx`)
  - Charting files in `src/chart/` (`InternalChart.tsx`, `loadLwc.ts`, `tv.ts`)
  - Mockup designs in `bot_ban_moi/07_dashboard/mau_thiet_ke/` (`tongquan.html` and `chi_tiet_swap.html`)
  - Previous notes in `bot_ban_moi/01_bao_cao/notes_restyle_mock.md`
  - Build pipeline (`tsc --noEmit && vite build`) and release destination in `release/ATH-Bot/dashboard/dist/`
- **Key findings**:
  1. API polling connects exclusively to loopback `http://127.0.0.1:8787` with 7 endpoints: `/health` (3s, public), `/api/status` (3s), `/api/market` (3s), `/api/ledger` (3s, range/limit=50), `/api/candles` (60s/on-change, tf/bars=400), `/api/alerts` (15s), and POST `/api/halt` (kill switch).
  2. Single interval timer in `poll.ts` (tick 250ms), with page visibility detection (`document.hidden` pauses poll).
  3. Token is strictly memory-only, sent via `Authorization: Bearer <token>`, with 2-step clearing and 2-step emergency halt.
  4. Core gap: The current React app implements `tongquan.html` top section, but does NOT implement the clean 2-column layout of `chi_tiet_swap.html`. Instead, it dumps 11 uncoordinated sections below `tongquan.html`.
  5. Refactoring plan: Unify into seamless view switcher (or tabbed/stacked view): "Tổng quan" (`tongquan.html`) + "Chi tiết Swap" (`chi_tiet_swap.html`) + "Hệ thống / Audit Ledger" (preserving all host, latency, liquidity, volume, alerts, notes, and metamask-style ledger).
- **Unexplored areas**: None. Entire frontend stack, API contracts, and mockup mapping verified.

## Key Decisions Made
- Recommend view switcher / tabbed layout or integrated multi-section layout where `chi_tiet_swap.html` is faithfully realized with live data, while keeping all 11 system sections intact so zero data is lost.
- Keep strict zero-CDN, memory-only token security, and local Lightweight Charts fallback.

## Artifact Index
- DISPATCH.md — Task assignment & heartbeat logs
- BRIEFING.md — Persistent context & identity
- progress.md — Execution log
- handoff.md — Comprehensive 5-component handoff report
