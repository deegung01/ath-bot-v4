# Handoff Report: React Source & API Data Flow Analysis (Explorer 2)

- **Agent**: `explorer_dash_2`
- **Role**: Read-only Investigation & System Synthesis
- **Date**: 2026-11-07
- **Target Working Directory**: `c:\Users\Admin\Documents\local bot trade\bot_ban_moi\07_dashboard\`
- **Recipient**: Orchestrator (`556138a6-5ab0-4261-a088-08990b47f83c`)

---

## 1. Observation

### 1.1 Project Structure & Build Configuration
- `bot_ban_moi/07_dashboard/package.json`:
  - Lines 7–13: Scripts `"dev": "vite"`, `"typecheck": "tsc --noEmit"`, `"build": "tsc --noEmit && vite build"`.
  - Lines 14–20: Dependencies `react: ^19.2.0`, `react-dom: ^19.2.0`, `clsx: ^2.1.1`, `tailwind-merge: ^2.6.1`, `class-variance-authority: ^0.7.1`.
  - Lines 21–36: DevDependencies `vite: ^7.1.0`, `tailwindcss: ^3.4.19`, `typescript: ^5.9.0`, `@vitejs/plugin-react: ^5.1.0`.
- `bot_ban_moi/07_dashboard/vite.config.ts`:
  - Lines 13–14: `const API_PORT = Number(process.env.ATH_API_PORT ?? process.env.ARGX_API_PORT ?? 8787); const API_TARGET = 'http://127.0.0.1:${API_PORT}';`
  - Lines 18–24: `base: './'`, `outDir: 'dist'`, `target: 'es2022'`.
  - Lines 25–33: `server: { host: '127.0.0.1', port: 5173, strictPort: true, proxy: { '/health': { target: API_TARGET, changeOrigin: false }, '/api': { target: API_TARGET, changeOrigin: false } } }`.
- `bot_ban_moi/07_dashboard/tailwind.config.js`:
  - Lines 18–47: Semantic color mappings exclusively to CSS variables: `bg: var(--color-bg)`, `card: var(--color-card)`, `border: var(--color-border)`, `buy: var(--color-buy)`, `sell: var(--color-sell)`, `wait: var(--color-wait)`, etc.
  - Lines 71–81: Zero border radius overridden by design tokens: `borderRadius: { sm: 'var(--radius-control)', lg: 'var(--radius-card)', full: 'var(--radius-pill)' }`.
  - Lines 82–89: `boxShadow: { none: 'none', DEFAULT: 'none', ... }` (Strict prohibition on box-shadow).
- `bot_ban_moi/07_dashboard/src/styles.css`:
  - Lines 66–86: Mock tokens: `--color-mock-bg: #F3F5F7`, `--color-mock-card: #FFFFFF`, `--color-mock-line: #E6EAEE`, `--color-mock-edge: #DDE2E8`, `--color-mock-input-edge: #9AA4B0`, `--color-mock-text: #14181F`, `--color-mock-muted: #5B6470`.
  - Lines 193–195: `--radius-card: 10px`, `--radius-control: 8px`, `--radius-pill: 999px`.
  - Lines 31–62: Self-hosted `@font-face` definitions for IBM Plex Sans & IBM Plex Mono (`/fonts/plex/*.woff2`), with Fira fallback.

### 1.2 API Client & Polling Architecture
- `bot_ban_moi/07_dashboard/src/api.ts`:
  - Lines 63–79 (`getJson<T>`): Accepts relative paths (`/api/...` or `/health`), attaches `Authorization: Bearer ${req.token}` (when token is present), sets `cache: 'no-store'`, and handles `AbortSignal`.
  - Lines 85–101 (`postJson<T>`): POST handler for control actions, specifically `/api/halt`.
  - Lines 105–112: `describeFailure(f: ApiFailure)` parses status codes (401: missing/invalid token, 400: bad parameters, 502: data source failed, 0: network error).
- `bot_ban_moi/07_dashboard/src/poll.ts`:
  - Lines 26–33: Constant polling intervals:
    - `STATUS_POLL_MS = 3000` (3s)
    - `MARKET_POLL_MS = 3000` (3s)
    - `LEDGER_POLL_MS = 3000` (3s)
    - `HEALTH_POLL_MS = 3000` (3s)
    - `CANDLES_POLL_MS = 60_000` (60s)
    - `ALERTS_POLL_MS = 15_000` (15s)
  - Lines 36–100: Global single `setInterval(tick, 250)` with `document.hidden` check (`hiddenNow()`) to halt polling while tab is inactive.
  - Lines 158–206 (`usePoll<T>`): Returns `{ data, atMs, error, loading, enabled, refresh }`. Retains previous `data` when subsequent poll fails (flagging stale data instead of clearing).

### 1.3 Endpoints and Payload Contracts (`types.ts`)
1. `/health` (`HealthPayload`):
   - `ok: boolean`, `local: boolean`, `uptimeMs: number`.
2. `/api/status` (`DashboardStatus`):
   - `mode` ('LIVE' | 'PAPER' | 'DRY'), `local`, `tier`, `equityUsd`, `deployableUsd`, `gasReady`, `gasReason`, `gasReserveUsd`, `microMode`, `ethUsd`, `feedAgeMs`, `feedSources`, `quoteAgeMs`, `degraded`, `broadcasts`, `riskState`, `circuitBreaker`, `routing`, `approvalState`, `pendingTx`, `pendingTxCount`.
   - `alerts`: `{ total, codes, atMs }`.
   - `ledger`: `{ initialEquityUsd, finalEquityUsd, trades, wins, losses }`.
   - `host`: `HostIndicators` (serviceRunning, uptimeMs, lastExitCode, heartbeatAgeMs, heartbeatFile, diskFreePct, dbSizeBytes, walSizeBytes, clockSkewMs, watchdog, backup, rpc, egressViolations).
   - `sources`: `Record<string, string>`, `notes`: `readonly string[]`.
3. `/api/market` (`MarketPayload`):
   - `latency`: `{ measuredAtMs, rpc, okx, kraken, quoteSim, quoteAgeMs, maxQuoteAgeMs, source, notes }`.
   - `pool`: `{ pair, selected, reasonCode, reason, candidates, rejected, source, notes }`.
   - `prices`: `{ reference: { price, atMs, ageMs, degraded, sources, missing }, capBps, deviationBps, agreed, perSource: [{ source, price, tsMs, ageMs }], pool: { execPrice, price, diffBps, fee, pool }, source, notes }`.
   - `volume24h`: `{ timeframe, windowHours, bars, fromMs, toMs, volume, sources, degraded, orders24h, cycles24h, cyclesTotal, source, notes }`.
   - `liquidity`: `{ label, pool, fee, liquidityRaw, token0, token1, reserve0, reserve1, reserve0Units, reserve1Units, reserveUsd, depth: { notionalUsd, impactBps, definition }, perpNote, source, notes }`.
   - `swap`: `{ available, reason, side, notionalUsd, notionalSource, amountIn, amountOut, amountOutMinimum, decimalsIn, decimalsOut, poolFeeBps, priceImpactBps, gasUsd, gasBps, gasUnits, l1FeeUsd, l1BaseFeeWei, slippageBps, maxSlippageBps, feedQuoteDeviationBps, maxFeedQuoteDeviationBps, requiredTargetBps, plannedTargetBps, plannedTargetSource, atrPct, quoteAgeMs, maxQuoteAgeMs, totalCostBps, totalCostUsd, expectedNetPnlUsd, simulation, costModel, source, notes }`.
   - `sources`: `Record<string, string>`, `notes`: `readonly string[]`.
4. `/api/ledger` (`LedgerPayload`):
   - Parameters: `range` ('today' | '7d' | 'all'), `limit` (default 50).
   - Fields: `generatedAtMs`, `range`, `rangeFromMs`, `rangeToMs`, `source`, `note`, `explorer`, `count`.
   - `rows`: array of `LedgerRow` (`atMs`, `kind`, `intentType`, `code`, `cycleId`, `symbol`, `state`, `stateSource`, `txHash`, `txHashShort`, `explorerUrl`, `amountIn`, `amountOut`, `fillPrice`, `valueUsd`, `poolFeeBps`, `gasUsd`, `realizedPnlUsd`, `missing`, `note`).
   - `totals`: `{ pnlUsd, pnlSource, cycles, txs, pending }`.
5. `/api/candles` (`CandlesPayload`):
   - Parameters: `tf` ('1H' | '4H' | '1D'), `bars` (default 400).
   - Fields: `timeframe`, `requestedBars`, `sources`, `degraded`, `comparison`, `count`, `candles: [{ time, open, high, low, close, volume }]`.
6. `/api/alerts` (`AlertsPayload`):
   - Fields: `source`, `note`, `total`, `codes: Record<string, number>`, `atMs`, `runId`.
7. `/api/halt` (Kill switch action):
   - POST method with Bearer token, initiates emergency shutdown.

### 1.4 Mockup Designs Analysis (`mau_thiet_ke/`)
- `mau_thiet_ke/tongquan.html`:
  - Defines the 3-column Overview layout:
    - Header: Brand, health pill, loopback pill, uptime pill, poll interval description, token password input, "Áp dụng token", "Xoá token", token applied status pill.
    - Column 1 (260px): Heading `TRẠNG THÁI` + 5 cards: `MODE` (LIVE/PAPER), `GAS` (GAS_READY / reserve), `RISK` (UNKNOWN / breaker), `EQUITY (SỔ ẢO)` (value / report note), `TIER` (value / micro-mode note).
    - Column 2 (1fr): `QUYẾT ĐỊNH HIỆN TẠI` card (56px mono intent `NO_TRADE` / `ENTRY` / `EXIT`, reason, gate pills for API, Feed, Pool, Quote, Slip, footer metadata) + `kpis` grid (3x2 of 6 cards: `Notional`, `Giá impact`, `Phí pool`, `Gas (USD)`, `Tổng chi phí`, `PnL ròng dự kiến`).
    - Column 3 (340px): `GIAO DỊCH` card (filter buttons: Hôm nay, 7 ngày, Tất cả; dashed border empty state or trade list) + `TỔNG PNL (TRONG CỬA SỔ)` card + Red alert card `LEDGER KHÔNG ĐỌC ĐƯỢC`.
    - Footer: Rules caption.
- `mau_thiet_ke/chi_tiet_swap.html`:
  - Defines the 2-column Swap Details layout:
    - Header: Title `Chi tiết một lệnh swap` + Pill `Chưa mô phỏng` / `Mô phỏng OK`, Subtitle `Mọi số hạng đều có nhãn + nguồn; thiếu thì hiện “—” kèm lý do`.
    - Left Column (1.5fr):
      - Card `Mô hình chi phí`: 3-column table (`Hạng mục` | `Giá trị` [right-aligned mono] | `Nguồn / cách tính`):
        1. Chiều lệnh
        2. Lượng vào → ước nhận
        3. Nhận tối thiểu
        4. Phí pool
        5. Trượt giá / price impact
        6. Phí gas
        7. Dung sai trượt (dùng / trần)
        8. requiredTargetBps (cần)
        9. plannedTargetBps (kế hoạch)
        10. Tổng chi phí vòng lệnh
    - Right Column (1fr):
      - Top Card `Giá từng nguồn`: Table with `Nguồn` (OKX, Kraken) | `Giá` | `Tuổi` | `Đo lúc (UTC)` + pills: `Lệch 2 nguồn ... bps` + `Đồng thuận`.
      - Bottom Card `Ứng viên theo fee tier`: Table with `Fee` | `Bps` | `Pool` (with `Đã chọn` pill) + ranking note: `Xếp hạng theo giá trị RÒNG sau gas (netOutRaw), bằng nhau thì fee thấp hơn.`

### 1.5 Current Discrepancy & Deficiency
In `bot_ban_moi/07_dashboard/src/App.tsx`:
- The top half partially mirrors `tongquan.html`.
- However, below the top 3-column grid, instead of implementing `chi_tiet_swap.html`, `App.tsx` renders 11 disconnected, uncoordinated sections in `.dash` (`StatusSection`, `LatencySection`, `PoolSection`, `PricesSection`, `VolumeSection`, `LiquiditySection`, `ChartSection`, `SwapSection`, `LedgerSection`, `AlertsSection`, `NotesSection`).
- As a result:
  - The clean, dedicated swap cost model view from `chi_tiet_swap.html` (1.5fr : 1fr) is completely absent.
  - Swap cost model, price feeds, and pool fee tier candidates are fragmented across 3 separate sections (`#swap`, `#prices`, `#pool`).
  - Candlestick chart was forcibly inserted directly into the middle column of `tongquan.html`, pushing down the KPI cards and disturbing the clean visual balance shown in `anh/mock_tongquan_1440x900.png`.

---

## 2. Logic Chain

1. **Premise 1**: The client requested redesigning the React dashboard in `bot_ban_moi/07_dashboard/src/` to strictly follow the style and clean layout of both design templates in `bot_ban_moi/07_dashboard/mau_thiet_ke/` (`tongquan.html` and `chi_tiet_swap.html`).
2. **Premise 2**: A non-negotiable core constraint is that **no data or logic can be lost** during redesign. All live connections to `http://127.0.0.1:8787` (system status, auth token, market decisions, swap cost model details, price sources, fee tiers, trades, candles, ledger, host diagnostics, kill switch) must remain fully wired and operational.
3. **Premise 3**: Comparing `tongquan.html` and `chi_tiet_swap.html` demonstrates that they serve two complementary analytical views:
   - `tongquan.html` provides high-level system state, real-time decision intents, 6 macro KPIs, and recent trades.
   - `chi_tiet_swap.html` provides a focused, deep-dive evaluation of a single swap execution (Cost Model table on the left, Price Sources and Fee Tier Candidate tables on the right).
4. **Premise 4**: In the existing React codebase:
   - Data for `tongquan.html` is already fed by `/api/status`, `/api/market`, and `/api/ledger`.
   - Data for `chi_tiet_swap.html` is **already 100% available** in the active payloads: `market.data.swap` (cost model), `market.data.prices` (per-source prices and deviation), and `market.data.pool` (fee tier candidates).
   - However, they are currently split across 3 disparate components (`SwapSection.tsx`, `PricesSection.tsx`, `PoolSection.tsx`) and displayed with legacy tabular formatting.
5. **Deduction & Refactoring Strategy**:
   - Create a dedicated, elegant navigation/view switcher in `App.tsx`:
     - **View 1: "Tổng quan"**: Matches `tongquan.html` faithfully. Includes middle column decision card and 6 KPI cards, with candlestick chart integration placed cleanly (or collapsible) without breaking the 3-column balance.
     - **View 2: "Chi tiết Swap"**: Directly implements the layout of `chi_tiet_swap.html`. Combines the Cost Model table (`market.data.swap`), Price Sources table (`market.data.prices`), and Fee Tier Candidates table (`market.data.pool`) into the exact 1.5fr : 1fr grid.
     - **View 3: "Hệ thống & Sổ lệnh" (or Deep-Dive Drawer/Tabs)**: Retains all remaining critical system inspection modules (`StatusSection` with Host L1-L9, `LatencySection`, `LiquiditySection`, `VolumeSection`, `ChartSection`, `LedgerSection` with virtualized MetaMask table, `AlertsSection`, and `NotesSection`).
   - This ensures 100% aesthetic compliance with `mau_thiet_ke/` while guaranteeing zero data or diagnostic capability is lost.

---

## 3. Caveats

1. **Chart Placement in Overview**:
   - In `mau_thiet_ke/tongquan.html` and `anh/mock_tongquan_1440x900.png`, the mock does not include a candlestick chart in the middle column (it only displays the Decision Card and 6 KPI cards).
   - However, in `App.tsx`, a candlestick chart (`TradingViewWrapper`) is embedded.
   - *Recommendation*: Keep the chart accessible in Overview (e.g. neatly below KPIs or with a quick toggle "Hiển thị biểu đồ"), ensuring it does not distort the 3-column height harmony.
2. **ESLint 9 Flat Config Warning**:
   - Running `npm run lint` reported an issue finding `eslint.config.js` because the project uses ESLint 9 while `.eslintrc` was deprecated. However, `npm run typecheck` (`tsc --noEmit`) and `npm run build` (`vite build`) execute with zero errors (100% clean).
3. **Static Release Copying Target**:
   - Requirement R3 states copying `dist/` into `release/ATH-Bot/dashboard/`. Inspection shows `release/ATH-Bot/dashboard/dist/` is the directory read by `ATH-Bot.exe` (`DIST_SUBDIR: &str = "dashboard/dist"` in `api/src/main.rs`). The implementer should ensure files are synced to `release/ATH-Bot/dashboard/dist/` (and root `dashboard/` if needed for backward compatibility).

---

## 4. Conclusion & Actionable Refactoring Plan

### 4.1 Component Mapping & Architecture Plan

| Target View / Section | Source Component(s) | Data Source | Proposed Refactoring |
|---|---|---|---|
| **Header** | `Header.tsx` | `/health`, auth state | Maintain brand `ATH Bot`, health/loopback/uptime pills, token input, 2-step clear, 2-step kill switch (`/api/halt`). Add tab navigation buttons (`[ Tổng quan ]`, `[ Chi tiết Swap ]`, `[ Hệ thống ]`). |
| **Tổng quan — Cột Trái** | `StatusPanel.tsx` | `/api/status`, `/health` | Strict adherence to `tongquan.html`: 5 cards (`MODE`, `GAS`, `RISK`, `EQUITY`, `TIER`). Retain "Đọc lại" button and status link. |
| **Tổng quan — Cột Giữa** | `DecisionCard.tsx` | `/api/market`, `/api/status` | Large 56px mono intent (`ENTRY`/`EXIT`/`NO_TRADE`), reason, gate pills for 8 gates, gate note alerts, and 6 KPI cards in 3x2 grid. |
| **Tổng quan — Biểu đồ nến** | `TradingViewWrapper.tsx` | `/api/candles` | Keep TradingView widget + local Lightweight Charts fallback. Ensure clean compact height (280px) positioned under KPIs. |
| **Tổng quan — Cột Phải** | `TradesTable.tsx` | `/api/ledger` | Filter buttons ("Hôm nay", "7 ngày", "Tất cả"), empty dashed box state, virtualized trade rows when data exists, large Total PnL card, and red alert card on failure. |
| **Chi tiết Swap (MỚI)** | `SwapDetailView.tsx` (or refactored `SwapSection.tsx`) | `/api/market` (`swap`, `prices`, `pool`) | **Faithfully implement `chi_tiet_swap.html`**: Header with simulation badge pill; Left Column (1.5fr) with 10-item Cost Model table; Right Column (1fr) with Price Sources table + consensus pills and Fee Tier Candidates table + chosen pill. |
| **Chi tiết Hệ thống** | `StatusSection.tsx`, `LatencySection.tsx`, `LiquiditySection.tsx`, `VolumeSection.tsx`, `LedgerSection.tsx`, `AlertsSection.tsx`, `NotesSection.tsx` | `/api/status`, `/api/market`, `/api/ledger`, `/api/alerts` | Preserve all detailed host indicators (L1–L9), 4-channel latencies, TVL/liquidity depth, 24h volume, full 11-column SQLite ledger table, and deduplicated notes explaining any `—`. |

### 4.2 Data Binding Checklist (Zero Data Loss)
- [x] **System Status**: `mode`, `local`, `tier`, `equityUsd`, `deployableUsd`, `gasReady`, `gasReason`, `gasReserveUsd`, `microMode`, `ethUsd`, `broadcasts`, `riskState`, `circuitBreaker`, `routing`, `approvalState`, `pendingTx`.
- [x] **Host Diagnostics**: `serviceRunning`, `uptimeMs`, `lastExitCode`, `heartbeatAgeMs`, `diskFreePct`, `dbSizeBytes`, `walSizeBytes`, `clockSkewMs`, `watchdog`, `backup`, `rpc`, `egressViolations`.
- [x] **Market Decisions**: 8 gates (`mode`, `gas`, `pendingTx`, `alerts`, `quoteAge`, `feedAgreed`, `pool`, `swap`), intent resolution (`ENTRY`/`EXIT`/`NO_TRADE`), blocking reasons.
- [x] **Swap Cost Model**: `side`, `amountIn`, `amountOut`, `amountOutMinimum`, `decimalsIn/Out`, `poolFeeBps`, `priceImpactBps`, `gasUsd`, `gasBps`, `slippageBps`, `maxSlippageBps`, `requiredTargetBps`, `plannedTargetBps`, `totalCostBps`, `totalCostUsd`, `expectedNetPnlUsd`, `simulation`.
- [x] **Price Sources**: Reference mid price, OKX price & age, Kraken price & age, `deviationBps`, `capBps`, `agreed`, pool execution price & `diffBps`.
- [x] **Fee Tiers**: Selected fee tier, pool address, candidate tiers (100, 500, 3000), `liquidity`, `execPrice`, `gasEstimate`, `netOutRaw`, `chosen` status, rejected tiers.
- [x] **Trades & Ledger**: Range filtering ('today', '7d', 'all'), virtualized list, `txHash` with explorer link, `amountIn/Out`, `fillPrice`, `valueUsd`, `realizedPnlUsd`, `missing` tracking, `totals` (total PnL, cycles, txs, pending).
- [x] **Candles**: Dual-engine TradingView + local Lightweight Charts, timeframe switching ('1H', '4H', '1D'), 400 bars, consensus comparison deviation.
- [x] **Alerts & Notes**: Alert codes and totals, deduplicated notes across `/api/status`, `/api/market`, and `/api/ledger`.

---

## 5. Verification Method

To independently verify this analysis:
1. **Typecheck Verification**:
   ```powershell
   npm --prefix "c:\Users\Admin\Documents\local bot trade\bot_ban_moi\07_dashboard" run typecheck
   ```
   *Expected result*: `tsc --noEmit` exits with code 0.
2. **Build Verification**:
   ```powershell
   npm --prefix "c:\Users\Admin\Documents\local bot trade\bot_ban_moi\07_dashboard" run build
   ```
   *Expected result*: Vite transforms modules and outputs `dist/index.html`, `dist/assets/*.css`, and `dist/assets/*.js` in under 15 seconds.
3. **Mockup Comparison**:
   Inspect `bot_ban_moi/07_dashboard/mau_thiet_ke/tongquan.html` and `chi_tiet_swap.html`. Verify that every element and style rule has a corresponding mapped component in the proposed refactoring plan.
4. **Invalidation Condition**:
   This plan is invalidated if any data field currently rendered in `bot_ban_moi/07_dashboard/src/` becomes inaccessible to the user, or if any HTTP API call to `http://127.0.0.1:8787` deviates from its specification.
