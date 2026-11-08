# Task Assignment: React Source & API Data Flow Analysis (Explorer 2)

## Context
You are Explorer 2 (`explorer_dash_2`) on a software engineering team.
Working Directory: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_dash_2\`
Original Request: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md`

## Mission
Investigate the existing React / Vite / TypeScript dashboard source code in `bot_ban_moi/07_dashboard/src/` to map out:
1. All existing data models, TypeScript types, and state management.
2. All API polling/websocket/fetch mechanisms connecting to `http://127.0.0.1:8787`.
3. How live data is currently wired to UI components, ensuring NO DATA OR LOGIC IS LOST during redesign.

## Investigation Scope
1. **Source Code Structure**:
   - List and analyze all files in `bot_ban_moi/07_dashboard/src/` (`App.tsx`, `main.tsx`, components, types, hooks, services, styles).
   - Review `package.json`, `vite.config.ts`, `tailwind.config.js`, `tsconfig.json`.
2. **API & Data Flow Integration**:
   - Trace all endpoints called by the React app (e.g., `/api/status`, `/api/market`, `/api/trades`, `/api/candles`, `/api/ledger`, etc.).
   - Document how auth tokens, refresh intervals, error handling, and offline/connecting states are handled.
   - Specifically trace data fields related to:
     * System status (uptime, engine mode, loopback status, memory/CPU if any)
     * Auth tokens and credentials display/management
     * Market decisions (signals, thresholds, spread, slippage)
     * Swap cost model details (breakdown, fixed/variable costs, gas, routing)
     * Price sources (Binance, Raydium, DexScreener, Pyth, etc.)
     * Fee tiers (DEX fee, priority fee, protocol fee)
3. **Data Binding & Component Mapping**:
   - Map existing data fields and props to the target UI elements in the mockup designs (`tongquan.html` and `chi_tiet_swap.html`).
   - Identify which components in `src/` should be refactored, restyled, or preserved.
   - Ensure that restructuring will not break any existing feature, chart, table, or API contract.

## Output Requirements
Write your detailed analysis report to `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_dash_2\handoff.md`.
Follow the Handoff Protocol: Observation, Logic Chain, Caveats, Conclusion, Recommendations.
Do NOT modify or write any source code files. You are read-only.
When finished, send a short message to the orchestrator referencing the file path.


## 2026-11-07T17:08:12Z
**Context**: Survey Phase Status Check
**Content**: Heartbeat check. Please update your progress.md with your latest investigation status and estimated completion for handoff.md.
**Action**: Continue analysis and update progress.md.
