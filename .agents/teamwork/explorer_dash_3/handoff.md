# Handoff Report: Backend API Contracts, Dashboard Build & Commercial Packaging Pipeline

**Agent**: Explorer 3 (`explorer_dash_3`)  
**Date**: 2026-11-07  
**Working Directory**: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_dash_3\`  
**Scope**: Axum API route handlers, engine JSON contracts, Vite build & asset pipeline, commercial release packaging layout (`release/ATH-Bot/`), and independent verification protocol without `.bat` files.

---

## 1. Observation

### 1.1 Backend Axum Server Routes & Static File Serving
Direct inspection of `bot_ban_moi/06_ma_van_hanh/api/src/app.rs` lines 255–284 confirms the exact router configuration:
```rust
pub fn router(state: AppState) -> Router {
    let dist = state.dist_dir.as_path().to_path_buf();
    let static_service = ServeDir::new(dist).append_index_html_on_directories(true);

    Router::new()
        .route("/health", get(crate::status::health_handler))
        .route("/api/status", get(crate::status::status_handler))
        .route("/api/market", get(crate::market::market_handler))
        .route("/api/candles", get(crate::market::candles_handler))
        .route("/api/ledger", get(crate::ledger::ledger_handler))
        .route("/api/trades", get(crate::ledger::trades_handler))
        .route("/api/cycles", get(crate::ledger::cycles_handler))
        .route("/api/decisions", get(crate::ledger::decisions_handler))
        .route("/api/alerts", get(crate::ledger::alerts_handler))
        .route(
            "/api/halt",
            post(crate::halt::halt_handler).delete(crate::halt::resume_handler),
        )
        .route("/api/resume", post(crate::halt::resume_handler))
        .route("/halt", post(crate::halt::halt_handler))
        .route("/resume", post(crate::halt::resume_handler))
        .fallback(move |request: Request| {
            let service = static_service.clone();
            async move { static_or_404(service, request).await }
        })
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
```

Inspection of `bot_ban_moi/06_ma_van_hanh/api/src/main.rs` lines 337–360 shows how `dist_dir` is resolved:
```rust
fn pick_dist_dir(explicit: Option<&str>, exe_dir: &Path, env_path: &Path, cwd: &Path) -> PathBuf {
    if let Some(raw) = explicit.map(str::trim).filter(|value| !value.is_empty()) {
        return PathBuf::from(raw);
    }
    for sub in &[DIST_SUBDIR, "07_dashboard/dist"] {
        let beside_exe = exe_dir.join(sub);
        if beside_exe.is_dir() {
            return beside_exe;
        }
    }
    for sub in &[DIST_SUBDIR, "07_dashboard/dist"] {
        let repo_dist = parent_or_dot(&parent_or_dot(env_path)).join(sub);
        if repo_dist.is_dir() {
            return repo_dist;
        }
    }
    for sub in &[DIST_SUBDIR, "07_dashboard/dist"] {
        let cwd_dist = cwd.join(sub);
        if cwd_dist.is_dir() {
            return cwd_dist;
        }
    }
    parent_or_dot(&parent_or_dot(env_path)).join(DIST_SUBDIR)
}
```
`DIST_SUBDIR` is defined at line 49 as `"dashboard/dist"`.
In commercial release execution, `exe_dir` contains `dashboard/dist/` directly adjacent to `ath_bot.exe`.

### 1.2 Authentication & Security Policy
- `bot_ban_moi/06_ma_van_hanh/api/src/app.rs` lines 38–40, 306–317:
  - Token is transmitted strictly via HTTP Header: `Authorization: Bearer <DASHBOARD_AUTH_TOKEN>`.
  - Constant-time comparison is used to prevent timing attacks.
  - Query parameters (such as `?token=` or `?auth=`) are strictly rejected and never inspected.
  - HTTP 401 response payload is standard JSON:
    ```json
    {
      "error": "unauthorized",
      "detail": "thiếu/sai token: gửi header `Authorization: Bearer <DASHBOARD_AUTH_TOKEN>` (token KHÔNG bao giờ nằm trong URL)"
    }
    ```
- Loopback binding constraint (`bot_ban_moi/06_ma_van_hanh/api/src/main.rs` lines 98–102):
  - Server binds strictly to loopback (`127.0.0.1` or `[::1]`). Any external bind host is rejected at startup with an exit failure.

### 1.3 Exact API JSON Schemas Provided to Dashboard

#### A. `/health` (GET, No Token Required)
`bot_ban_moi/06_ma_van_hanh/api/src/status.rs` lines 103–109:
```json
{
  "ok": true,
  "local": true,
  "uptimeMs": 123456
}
```

#### B. `/api/status` (GET, Bearer Token Required, Cached 2500ms, Live Killswitch Overwrite)
`bot_ban_moi/06_ma_van_hanh/api/src/status.rs` lines 482–549:
- `generatedAtMs`: integer timestamp (ms)
- `mode`: string (`"PAPER"` | `"LIVE"`)
- `local`: boolean (`true`)
- `tier`: nullable string (`"T1"` | `"T2"` | `"T3"` | `null`)
- `equityUsd`: nullable float (from `paper-summary.json`)
- `deployableUsd`: nullable float (sum of tradable ERC20 balances on chain converted to USD)
- `gasReady`: nullable boolean (`true` if native ETH balance >= reserve)
- `gasReason`: nullable string (`null` or `"GAS_STARVED"`)
- `gasReserveUsd`: nullable float (`GAS_RESERVE_TX_COUNT * swap_cost_usd * GAS_RESERVE_MULTIPLIER`)
- `microMode`: nullable boolean (`deployableUsd < MICRO_MODE_THRESHOLD_USD`)
- `ethUsd`: nullable float (consensus mid price from OKX + Kraken)
- `feedAgeMs`: nullable integer
- `feedSources`: nullable array of strings (`["okx", "kraken"]`)
- `quoteAgeMs`: null (real quote age resides in `/api/market`)
- `degraded`: nullable boolean (deviation > `MAX_FEED_QUOTE_DEVIATION_BPS`)
- `broadcasts`: nullable integer (count of wrote cycles)
- `riskState`: string (`"UNKNOWN"`)
- `circuitBreaker`: string (`"idle"` when recovery gate allows entry & exit, or specific block code §108, or `"UNKNOWN"`)
- `routing`: string (`"CLASSIC"`)
- `approvalState`: string (`"APPROVED"` | `"MISSING"` | `"UNKNOWN"`)
- `pendingTx`: nullable boolean (from SQLite `txs` table)
- `pendingTxCount`: nullable integer
- `alerts`: object `{ "total": int | null, "codes": map | null, "atMs": int | null }`
- `ledger`: object or null `{ "initialEquityUsd": float, "finalEquityUsd": float, "trades": int, "wins": int, "losses": int }`
- `host`: object containing:
  - `serviceRunning`: nullable boolean (derived from heartbeat file age <= `HEARTBEAT_MAX_AGE_MS`)
  - `uptimeMs`: integer
  - `heartbeatAgeMs`: nullable integer
  - `heartbeatFile`: string path
  - `diskFreePct`: nullable float (measured via Win32 `GetDiskFreeSpaceExW`)
  - `dbSizeBytes`: nullable integer
  - `walSizeBytes`: nullable integer
  - `watchdog`: `{ "enabled": bool, "armed": null, "restarts24h": null, "note": string }`
  - `backup`: `{ "lastOkAtMs": int | null, "lastSizeBytes": int | null, "nextDueAtMs": int | null }`
  - `rpc`: `{ "primaryUp": bool | null, "primaryLatencyMs": int | null, "fallbackUp": bool | null, "fallbackLatencyMs": int | null, "lastOkAtMs": int | null, "note": string }`
- `wallet`: `{ "address": string | null, "isEoa": bool | null, "noncePending": int | null, "nonceLatest": int | null, "assets": [...], "approvals": [...] }`
- `killSwitch`: boolean (`KILL_SWITCH` from `.env`)
- `halted`: boolean (Live probe: `killSwitch || HALT file exists`)
- `haltFile`: string path
- `haltFilePresent`: boolean (Live probe: file exists right now)
- `sources`: map of string descriptions
- `notes`: array of descriptive strings explaining any null or fallback values

#### C. `/api/market` (GET, Bearer Token Required, Cached 2500ms)
`bot_ban_moi/06_ma_van_hanh/api/src/market.rs` lines 874–892:
- `generatedAtMs`: integer timestamp
- `latency`: `{ measuredAtMs, rpc, okx, kraken, quoteSim, quoteAgeMs, maxQuoteAgeMs, source, notes }`
- `pool`:
  - `pair`: `{ side, symbolIn, symbolOut, tokenIn, tokenOut }`
  - `selected`: `{ pool, fee, feeBps, liquidity, execPrice, amountOut, gasEstimate, ticksCrossed, decisionBps }`
  - `reasonCode`: string | null (`null` when pool selected, or `"NO_POOL"`, `"QUOTE_ERROR"`)
  - `reason`: string description of net value selection
  - `candidates`: array of candidates across fee tiers `[100, 500, 3000]` with `fee`, `feeBps`, `pool`, `liquidity`, `amountOut`, `gasEstimate`, `execPrice`, `netOutRaw`, `gasCostUsd`, `chosen`
  - `rejected`: array of rejected tiers with `{ fee, reason, detail }`
- `prices`:
  - `reference`: `{ price, atMs, ageMs, degraded, sources, missing }`
  - `capBps`: float
  - `deviationBps`: float | null
  - `agreed`: boolean | null
  - `perSource`: array of `{ source, price, tsMs, ageMs }`
  - `pool`: `{ execPrice, price, diffBps, fee, pool }`
- `volume24h`: `{ timeframe, windowHours, bars, fromMs, toMs, volume, sources, degraded, orders24h, cycles24h, cyclesTotal }`
- `liquidity`: `{ label, pool, fee, liquidityRaw, token0, token1, reserve0, reserve1, reserve0Units, reserve1Units, reserveUsd, depth: { notionalUsd, impactBps, definition }, perpNote }`
- `swap`: (Swap Cost Model - lines 948–1105)
  - `available`: boolean
  - `reason`: string | null
  - `side`: string (`"USDT0/WETH"`)
  - `notionalUsd`: float (`MIN_ORDER_USD`)
  - `notionalSource`: string (`"MIN_ORDER_USD (.env)"`)
  - `amountIn`: string raw integer
  - `amountOut`: string raw integer
  - `amountOutMinimum`: string raw integer (`compute_amount_out_minimum(amount_out, slippage_bps)`)
  - `decimalsIn`: integer (6)
  - `decimalsOut`: integer (18)
  - `poolFeeBps`: float (e.g. 1.0 or 5.0)
  - `priceImpactBps`: float | null
  - `gasUsd`: float (L2 execution gas + L1 base fee overhead)
  - `gasBps`: float
  - `gasUnits`: string integer
  - `l1FeeUsd`: float | null
  - `l1BaseFeeWei`: string | null
  - `slippageBps`: integer
  - `maxSlippageBps`: integer
  - `feedQuoteDeviationBps`: float | null
  - `maxFeedQuoteDeviationBps`: integer
  - `requiredTargetBps`: float (`engine::economics::required_target_bps`)
  - `plannedTargetBps`: float | null
  - `plannedTargetSource`: string
  - `atrPct`: float | null
  - `quoteAgeMs`: integer | null
  - `maxQuoteAgeMs`: integer
  - `totalCostBps`: float (`engine::economics::round_trip_cost_bps`)
  - `totalCostUsd`: float (`totalCostBps / 10000 * notionalUsd`)
  - `expectedNetPnlUsd`: float | null
  - `simulation`: `{ attempted: false, ok: null, code: null }`
  - `costModel`: string description
- `sources`: map of block sources
- `notes`: array of merged descriptive notes

#### D. `/api/candles` (GET, Bearer Token Required, Query `?tf=1H&bars=100`)
`bot_ban_moi/06_ma_van_hanh/api/src/market.rs` lines 363–375:
```json
{
  "timeframe": "1H",
  "requestedBars": 100,
  "sources": ["okx", "kraken"],
  "degraded": false,
  "comparison": { "compared": 100, "unmatched": 0, "maxDeviationBps": 1.2 },
  "count": 100,
  "candles": [
    { "time": 1700000000, "open": 2250.5, "high": 2260.0, "low": 2245.0, "close": 2255.2, "volume": 1234.56 }
  ]
}
```

#### E. `/api/ledger` (GET, Bearer Token Required, Query `?range=today|7d|all&limit=50`)
`bot_ban_moi/06_ma_van_hanh/api/src/ledger.rs` lines 725–740:
```json
{
  "generatedAtMs": 1700000000000,
  "range": "today",
  "rangeFromMs": 1699920000000,
  "rangeToMs": 1700000000000,
  "source": "SQLite chỉ-đọc: `trades` (§4...) + txs + cycles + intents; PnL tổng từ DATA_DIR/paper-summary.json",
  "notes": [...],
  "pnlUsd": 12.34,
  "totalRows": 2,
  "exits": 1,
  "txs": 1,
  "limit": 50,
  "rows": [
    {
      "atMs": 1700000000000,
      "kind": "BUY",
      "intentType": "ENTRY",
      "code": "OK",
      "cycleId": "cycle-1",
      "symbol": "USDT0/WETH",
      "state": "FILLED",
      "stateSource": "SQLite trades",
      "txHash": null,
      "txHashShort": null,
      "explorerUrl": null,
      "amountIn": "3000000 USDT0",
      "amountOut": "1322000000000000 WETH",
      "fillPrice": "2269.288956",
      "valueUsd": 3.0,
      "poolFeeBps": 1.0,
      "gasUsd": 0.006264,
      "realizedPnlUsd": 0.045,
      "missing": [],
      "note": "..."
    }
  ]
}
```

#### F. `/api/halt` (POST/DELETE) and `/api/resume` (POST)
`bot_ban_moi/06_ma_van_hanh/api/src/halt.rs` lines 115–130:
```json
{
  "ok": true,
  "action": "halt",
  "wroteFile": true,
  "removedFile": false,
  "killSwitch": false,
  "halted": true,
  "haltFile": "./data/HALT",
  "haltFilePresent": true,
  "label": "HALTED",
  "stopReason": "HALT_FILE_PRESENT",
  "detail": "đã GHI file HALT: từ chu kỳ kế tiếp MỌI quyết định giao dịch bị chặn (entry + mọi loại exit)"
}
```

### 1.4 Dashboard Build & Packaging Pipeline
- `bot_ban_moi/07_dashboard/package.json`:
  - `"typecheck": "tsc --noEmit"`
  - `"build": "tsc --noEmit && vite build"`
  - Tool verification: Node `v22.23.1`, npm `10.9.8`.
  - Typecheck execution test: `npm run typecheck` passes with exit code 0 (`> tsc --noEmit`).
- `bot_ban_moi/07_dashboard/vite.config.ts`:
  - `base: './'` guarantees relative asset links (`./assets/index-[hash].js`, `./assets/index-[hash].css`) inside `dist/index.html`.
  - `build.outDir = 'dist'`, `build.emptyOutDir = true`.
  - Static vendor asset `public/vendor/lightweight-charts.standalone.production.js` is automatically copied by Vite into `dist/vendor/`.
- Commercial release directory layout (`release/ATH-Bot/`):
  ```
  release/ATH-Bot/
  ├── ATH-Bot.exe              [Go Win32 GUI Launcher]
  ├── ath_bot.exe              [Rust Engine & Axum API]
  ├── .env                     [Local configuration, loopback port 8787]
  ├── allowlist.arbitrum.json
  ├── ath_bot.ico
  ├── config/
  │   └── allowlist.arbitrum.json
  ├── dashboard/
  │   └── dist/
  │       ├── index.html
  │       ├── assets/
  │       │   ├── index-[hash].css
  │       │   └── index-[hash].js
  │       └── vendor/
  │           └── lightweight-charts.standalone.production.js
  ├── data/
  │   └── logs/
  ├── Tao_Shortcut_Desktop.ps1
  ├── Tao_Shortcut_Desktop.vbs
  └── HUONG_DAN_SU_DUNG.txt
  ```
- Release ZIP archive (`release/ATH-Bot-v1.0.0-windows-x64.zip`):
  - Inspection via `tar -tf release/ATH-Bot-v1.0.0-windows-x64.zip` confirmed it contains the root package files (`ATH-Bot.exe`, `ath_bot.exe`, `.env`, `dashboard/dist/...`) at the archive top level.

### 1.5 Execution & Launch Architecture (`ATH-Bot.exe` Zero `.bat` Policy)
Inspection of `bot_ban_moi/06_ma_van_hanh/shell/internal/ui/ui.go`:
- Lines 1572–1640 (`onOpenDashboard`, `openDashboardAsync`, `startDashboardAsync`, `waitDashboardThenOpen`):
  - Clicking "Mở dashboard" triggers an async probe to `http://127.0.0.1:8787/health`.
  - If the core backend is not running, it calls `startCoreErr(false)`.
- Lines 1768–1809 (`startCoreErr`):
  - Resolves `ath_bot.exe` via `paths.FindCoreExe` in the same directory.
  - Spawns `ath_bot.exe` with `CreateProcessW` (`CREATE_NO_WINDOW`) attached to Win32 Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
  - Sets environment variables `ATH_ENV_FILE=.env` and `ATH_DIST_DIR=dashboard/dist`.
- Lines 1690–1715 (`openURL`):
  - Calls native Win32 `ShellExecuteW(0, "open", "http://127.0.0.1:8787", 0, 0, SW_SHOWNORMAL)` in a background goroutine.
  - The default system browser opens directly to loopback `http://127.0.0.1:8787`.
  - **Zero `.bat` or `.cmd` files exist or are executed anywhere in this chain.**

---

## 2. Logic Chain

1. **API Data Fidelity**:
   - The design mockups (`tongquan.html` and `chi_tiet_swap.html`) define specific UI cards: Status, Gas, Risk, Equity, Tier, Current Decision, KPIs (Notional, Price Impact, Pool Fee, Gas USD, Total Cost, Expected Net PnL), Transactions, Cost Model Table, Per-Source Price Table, and Fee Tier Candidates Table.
   - The Axum endpoints `/api/status` and `/api/market` provide exact 1:1 data fields for every single element in those templates.
   - Therefore, the frontend redesign in `bot_ban_moi/07_dashboard/src/` can faithfully bind real data without inventing or discarding any API fields.

2. **Asset Path Resolution**:
   - Axum's router registers `fallback(static_or_404)`.
   - `ServeDir::new(dist_dir).append_index_html_on_directories(true)` serves files directly from the directory returned by `pick_dist_dir`.
   - In `vite.config.ts`, `base: './'` generates relative paths (`./assets/index-*.js`, `./assets/index-*.css`).
   - When requests arrive at `http://127.0.0.1:8787/` or `http://127.0.0.1:8787/assets/...`, Axum successfully maps them directly to `<dist_dir>/index.html` and `<dist_dir>/assets/...` with HTTP 200.

3. **Release Synchronization & ZIP Packaging**:
   - When `npm run build` runs in `bot_ban_moi/07_dashboard/`, Vite produces fresh content in `bot_ban_moi/07_dashboard/dist/`. Because Vite hashes filenames, new chunks (e.g. `index-XYZ.js`) will have different names than older chunks.
   - If `release/ATH-Bot/dashboard/dist/` is not cleaned prior to copying, old chunks will accumulate alongside new chunks.
   - Therefore, the synchronization procedure must clean `release/ATH-Bot/dashboard/dist/assets/` before copying, then copy `index.html`, `assets/`, and `vendor/`.
   - Once synchronized, repacking `release/ATH-Bot-v1.0.0-windows-x64.zip` via PowerShell `Compress-Archive` produces a clean distribution zip matching the canonical structure.

4. **Independent Verification Protocol**:
   - Because `ATH-Bot.exe` uses Win32 `ShellExecuteW` and `CreateProcessW` directly, verification does not need and must not invoke any `.bat` scripts.
   - Verification of loopback HTTP serving can be fully performed using native PowerShell `Invoke-WebRequest` against `http://127.0.0.1:8787/health`, `http://127.0.0.1:8787/`, and static assets.
   - Process supervision verification can be performed by verifying `ath_bot.exe` terminates when `ATH-Bot.exe` exits.

---

## 3. Caveats

1. **RPC Availability During Local Testing**: If local RPC endpoints (`RPC_URL_PRIMARY`) in `.env` are offline or unconfigured, the Rust chain reader enters `OfflineChainReader` mode. The API handles this gracefully by setting chain-dependent metrics to `null` with explicit notes (`chain_note`), while `/health`, `/api/status`, and the static web dashboard continue to serve with HTTP 200.
2. **Browser Window Automation**: In non-interactive test environments, launching `ATH-Bot.exe` or triggering "Mở dashboard" opens the OS default browser via `ShellExecuteW`. Headless verification should prioritize inspecting HTTP response status codes and process trees rather than blocking on browser window handles.
3. **Strict TypeScript in Dashboard**: Any newly introduced React component or property must strictly satisfy TypeScript types (`npm run typecheck`) before `npm run build` will succeed.

---

## 4. Conclusion

1. **Backend API Contracts are Fully Stable and Comprehensive**: Axum backend handlers (`/health`, `/api/status`, `/api/market`, `/api/candles`, `/api/ledger`, `/api/trades`, `/api/cycles`, `/api/decisions`, `/api/alerts`, `/api/halt`, `/api/resume`) satisfy 100% of the UI requirements in `mau_thiet_ke` (`tongquan.html` and `chi_tiet_swap.html`).
2. **Build Configuration is Sound**: `bot_ban_moi/07_dashboard/` uses Vite 7 with `base: './'`, ES2022 target, and local vendor bundles, passing `npm run typecheck` cleanly.
3. **Packaging Workflow is Deterministic**:
   - Step 1: `npm run build` in `bot_ban_moi/07_dashboard/`.
   - Step 2: Clean `release/ATH-Bot/dashboard/dist/assets/`.
   - Step 3: Copy `bot_ban_moi/07_dashboard/dist/*` to `release/ATH-Bot/dashboard/dist/`.
   - Step 4: Re-pack `release/ATH-Bot-v1.0.0-windows-x64.zip` using PowerShell `Compress-Archive`.
4. **Native Execution Integrity**: The system completely eliminates `.bat` files. `ATH-Bot.exe` natively handles process lifetime and browser invocation via Win32 APIs.

---

## 5. Verification Method

To independently verify the backend contracts, build pipeline, packaging, and execution:

### Step 1: Typecheck & Build Dashboard
Execute in PowerShell:
```powershell
Set-Location "c:\Users\Admin\Documents\local bot trade\bot_ban_moi\07_dashboard"
npm run typecheck
npm run build
Test-Path "dist\index.html"
Test-Path "dist\vendor\lightweight-charts.standalone.production.js"
```
*Expected Result*: Both commands exit with code 0; `dist/index.html` and vendor bundle exist.

### Step 2: Synchronize into Release Package
Execute in PowerShell:
```powershell
Set-Location "c:\Users\Admin\Documents\local bot trade"
Remove-Item -Path "release\ATH-Bot\dashboard\dist\assets\*" -Force -Recurse -ErrorAction SilentlyContinue
Copy-Item -Path "bot_ban_moi\07_dashboard\dist\*" -Destination "release\ATH-Bot\dashboard\dist\" -Recurse -Force
Test-Path "release\ATH-Bot\dashboard\dist\index.html"
```
*Expected Result*: `release/ATH-Bot/dashboard/dist/` contains fresh `index.html` and matching assets.

### Step 3: Re-pack Commercial ZIP Archive
Execute in PowerShell:
```powershell
Set-Location "c:\Users\Admin\Documents\local bot trade"
Compress-Archive -Path "release\ATH-Bot\*" -DestinationPath "release\ATH-Bot-v1.0.0-windows-x64.zip" -Force
tar -tf "release\ATH-Bot-v1.0.0-windows-x64.zip" | Select-String "dashboard/dist/index.html"
```
*Expected Result*: Output matches `dashboard/dist/index.html` at the archive root level; zip size ~11–15 MB.

### Step 4: Loopback HTTP & Static Asset Serving Verification
Test that `ath_bot.exe` serves the dashboard bundle and REST APIs without 404/500 errors:
```powershell
# 1. Probe health (no token)
$h = Invoke-WebRequest -Uri "http://127.0.0.1:8787/health" -UseBasicParsing
if ($h.StatusCode -ne 200) { throw "Health failed" }

# 2. Probe static index.html
$idx = Invoke-WebRequest -Uri "http://127.0.0.1:8787/" -UseBasicParsing
if ($idx.StatusCode -ne 200 -or $idx.Content -notmatch '<div id="root">') { throw "Static index failed" }

# 3. Probe static asset bundle (extract JS asset path from index.html)
$jsPath = [regex]::Match($idx.Content, 'src="\./(assets/index-[^"]+\.js)"').Groups[1].Value
if ($jsPath) {
    $js = Invoke-WebRequest -Uri "http://127.0.0.1:8787/$jsPath" -UseBasicParsing
    if ($js.StatusCode -ne 200) { throw "JS asset failed" }
}

# 4. Probe API with token
$headers = @{ "Authorization" = "Bearer ath_prod_token_8787_local" }
$st = Invoke-RestMethod -Uri "http://127.0.0.1:8787/api/status" -Headers $headers -Method Get
if (-not $st.mode) { throw "API status failed" }
```

### Step 5: Zero `.bat` Policy Verification
Verify that no `.bat` files exist in workspace or release packages:
```powershell
Get-ChildItem -Path "c:\Users\Admin\Documents\local bot trade" -Filter "*.bat" -Recurse | Select-Object FullName
```
*Expected Result*: Exactly 0 files returned.
