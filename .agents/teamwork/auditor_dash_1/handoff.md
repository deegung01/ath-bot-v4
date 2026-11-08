# Forensic Integrity Audit Report: Dashboard UI Redesign, Build Provenance & Commercial Release Packaging

**Auditor Agent**: `auditor_dash_1` (Forensic Integrity Auditor)  
**Date**: 2026-11-07T18:03:00Z  
**Recipient**: Orchestrator (`556138a6-5ab0-4261-a088-08990b47f83c`)  
**Working Directory**: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\auditor_dash_1\`  
**Target File**: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\auditor_dash_1\handoff.md`  
**Integrity Mode**: `development` (per `ORIGINAL_REQUEST.md`)  
**Audit Profile**: General Project  
**Forensic Verdict**: **CLEAN**

---

## Forensic Audit Summary

| Check # | Forensic Verification Check | Scope / Target | Result | Evidence Ref |
|---|---|---|:---:|---|
| 1 | **Implementation Authenticity** | `SwapDetailView.tsx`, `Header.tsx`, `App.tsx`, `DecisionCard.tsx` | **PASS** | §1.1 |
| 2 | **Build Provenance & Offline Integrity** | `bot_ban_moi/07_dashboard/dist/` (Vite 7, hashes, zero CDNs) | **PASS** | §1.2 |
| 3 | **Packaging Synchronization Audit** | `release/ATH-Bot/dashboard/dist/` & `.zip` archive | **PASS** | §1.3 |
| 4 | **Zero .bat Forensic Scan** | Repository-wide recursive scan (`.bat`, `.cmd`, shell launcher) | **PASS** | §1.4 |
| 5 | **Behavioral & Runtime Probes** | Independent loopback HTTP probes (Port 8787, static assets, REST APIs) | **PASS** | §1.5 |

---

## 1. Observation

### 1.1 Implementation Authenticity (Zero Facade / Anti-Cheating)
- **`bot_ban_moi/07_dashboard/src/views/SwapDetailView.tsx` (Lines 1-383)**:
  - Defines `SwapDetailViewProps` with live TypeScript props (`market: Poll<MarketPayload>`, `explorerBase: string | null`, `nowMs: number`, `onBack: () => void`).
  - Implements authentic React rendering logic with genuine state bindings to `market.data.swap`, `market.data.prices`, `market.data.pool`, and `explorerBase`.
  - Zero hardcoded mock text or canned test outputs: when `s.available = false`, renders verbatim API reason (`s.reason ?? 'chưa dựng được lệnh swap'`) and renders an empty table state without fabricating `0` values.
  - Dynamically computes and renders the 10 core cost items from `mau_thiet_ke/chi_tiet_swap.html:36-47`: `side`, `amountIn` → `amountOut`, `amountOutMinimum`, `poolFeeBps`, `priceImpactBps`, `gasUsd`, `slippageBps / maxSlippageBps`, `requiredTargetBps`, `plannedTargetBps`, `totalCostBps` / `totalCostUsd`.
  - Implements dynamic supplementary rows (`notionalUsd`, `decimalsIn/Out`, `gasBps`, `gasUnits`, `l1FeeUsd`, `feedQuoteDeviationBps`, `expectedNetPnlUsd`, `costModel`).
  - Right column (1fr): Iterates `prices.perSource.map(src => ...)` rendering OKX and Kraken prices, ages in ms, timestamps in UTC, and deviation/consensus pills (`agreed ? 'Đồng thuận' : 'Lệch quá trần'`).
  - Candidate fee tier table: Iterates `candidates.map(c => ...)` rendering candidate fee tiers, fee bps, and explorer links, highlighting the chosen candidate with `<span className="pill ok">Đã chọn</span>`.
- **`bot_ban_moi/07_dashboard/src/Header.tsx` (Lines 19, 33-34, 206-234)**:
  - Exports `DashboardTab = 'overview' | 'swap' | 'telemetry'`.
  - Implements genuine tab switching with `<button role="tab" aria-selected={activeTab === '...'} ...>` toggling active styling (`btn` vs `btn btn2`).
  - Live security controls: in-memory token state, 2-step confirmation dialogs for token clearing and emergency halt (`/api/halt` via `AbortController`), live `/health` indicators.
- **`bot_ban_moi/07_dashboard/src/components/DecisionCard.tsx` (Lines 44, 119-129, 142-152)**:
  - Defines `onViewSwapDetail?: () => void` prop.
  - Renders genuine action link `Xem chi tiết mô hình swap →` triggering tab switch to Swap Detail.
  - Computes decisions dynamically via `buildDecision(status.data, market.data)` and renders 6 KPI cards from `swapNumbers(market.data)`.
- **`bot_ban_moi/07_dashboard/src/App.tsx` (Lines 74, 78-95, 145-237)**:
  - Manages `activeTab` state (`'overview' | 'swap' | 'telemetry'`).
  - Listens to `hashchange` events: `#swap` or `#cost-model` automatically selects `'swap'` tab; other anchor links (`#chart`, `#status`) automatically select `'telemetry'` and scroll into view.
  - Zero data loss: Tab 3 (`telemetry`) houses all 11 telemetry sections (`StatusSection`, `LatencySection`, `PoolSection`, `PricesSection`, `VolumeSection`, `LiquiditySection`, `ChartSection`, `SwapSection`, `LedgerSection`, `AlertsSection`, `NotesSection`).

### 1.2 Build Provenance & Offline Integrity
- **Typecheck**: Ran `npm run typecheck` (`tsc --noEmit`) in `bot_ban_moi/07_dashboard/`:
  - Result: Exit code 0, 0 TypeScript errors.
- **Production Compilation**: Ran `npm run build` (`tsc --noEmit && vite build`) in `bot_ban_moi/07_dashboard/`:
  - Output verbatim:
    ```
    > ath-bot-dashboard@0.9.4 build
    > tsc --noEmit && vite build
    vite v7.3.7 building client environment for production...
    transforming...
    ✓ 62 modules transformed.
    rendering chunks...
    computing gzip size...
    dist/index.html                   1.06 kB │ gzip:   0.69 kB
    dist/assets/index-B6L71c8u.css   28.99 kB │ gzip:   4.84 kB
    dist/assets/index-BP3ogxuL.js   354.09 kB │ gzip: 108.21 kB
    ✓ built in 22.13s
    ```
  - Reproducibility: Hash strings `index-B6L71c8u.css` and `index-BP3ogxuL.js` generated from fresh compilation match the artifacts delivered in worker handoff.
- **Offline / Zero CDN Verification**: Inspected `dist/index.html`:
  - Line 14: `<script type="module" crossorigin src="./assets/index-BP3ogxuL.js"></script>`
  - Line 15: `<link rel="stylesheet" crossorigin href="./assets/index-B6L71c8u.css">`
  - Zero `<link>` or `<script>` tags referencing external domains, Google Fonts, or CDNs.

### 1.3 Packaging Synchronization & Archive Hygiene
- **SHA256 Hash Matching**: Computed SHA256 hashes comparing `bot_ban_moi/07_dashboard/dist/` against `release/ATH-Bot/dashboard/dist/`:
  ```
  RelativePath                                       SrcSize DstSize SHA256Match
  ------------                                       ------- ------- -----------
  index.html                                            1055    1055        True
  assets\index-B6L71c8u.css                            28993   28993        True
  assets\index-BP3ogxuL.js                            354093  354093        True
  vendor\lightweight-charts.standalone.production.js  197922  197922        True
  ```
- **Dead Chunks Purge**: Inspected `release/ATH-Bot/dashboard/dist/assets/`:
  - Only contains `index-B6L71c8u.css` and `index-BP3ogxuL.js`.
  - Obsolete asset chunks (`index-977eio6E.css`, `index-BIghVHdf.js`) were completely purged.
- **Standalone ZIP Archive**: Inspected `release/ATH-Bot-v1.0.0-windows-x64.zip`:
  - Archive Size: 11,362,788 bytes. Valid, uncorrupted zip archive.
  - Contents verified via `tar -tf`: contains canonical root layout (`ATH-Bot.exe`, `ath_bot.exe`, `.env`, config files) and updated dashboard files (`dashboard/dist/index.html`, `dashboard/dist/assets/index-B6L71c8u.css`, `dashboard/dist/assets/index-BP3ogxuL.js`, `dashboard/dist/vendor/lightweight-charts.standalone.production.js`).

### 1.4 Zero .bat / .cmd Forensic Scan
- **Repository-wide File Scan**:
  - Command: `Get-ChildItem -Path "c:\Users\Admin\Documents\local bot trade" -Include *.bat,*.cmd -Recurse -Force | Where-Object { $_.FullName -notmatch "node_modules" -and $_.FullName -notmatch "target" }`
  - Result: Count is exactly **`0`**. Zero batch or command files exist in the project, release package, or scripts.
- **Native Launcher Audit**:
  - Inspected Go source in `bot_ban_moi/06_ma_van_hanh/shell/internal/ui/ui.go` (Line 1692-1712) and `win32call.go` (Lines 61, 95):
  - Dashboard URL invocation is executed natively via `winapi.ShellExecuteW.Call(0, ...)` without shell execution or batch files.
  - Process spawning is supervised natively via Win32 Job Objects (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`).

### 1.5 Independent Behavioral Verification & Runtime Probes
Executed independent verification script (`verify_forensic.ps1`) against live `ath_bot.exe` instance listening on loopback `127.0.0.1:8787`:
- **Probe 1 (`GET /health`)**: HTTP 200 (`{"local":true,"ok":true,"uptimeMs":69374}`).
- **Probe 2 (`GET /`)**: HTTP 200, length 1,055 bytes, serves valid HTML containing `<div id="root">`.
- **Probe 3 (`GET /assets/index-BP3ogxuL.js`)**: HTTP 200, length 354,093 bytes. Verified bundle contains compiled SwapDetailView logic (`requiredTargetBps`, `netOutRaw`, `plannedTargetBps`, fee tiers table, `activeTab` router).
- **Probe 4 (`GET /assets/index-B6L71c8u.css`)**: HTTP 200, length 28,993 bytes. Verified bundle contains responsive `.grid-swap`, `.btn`, and design token definitions.
- **Probe 5 (`GET /vendor/lightweight-charts.standalone.production.js`)**: HTTP 200, length 197,922 bytes.
- **Probe 6 (Security Enforcement Check - Unauthenticated `GET /api/status`)**: Correctly rejected with HTTP 401 Unauthorized.
- **Probe 7 (Authenticated `GET /api/status`)**: HTTP 200 (`mode: "PAPER"`, `local: true`, `halted: false`).
- **Probe 8 (Authenticated `GET /api/market`)**: HTTP 200 (`swap.available: false` [safely handled], `sources count: 2`).

---

## 2. Logic Chain

1. **Anti-Cheating & Implementation Authenticity**:
   - Observations in §1.1 demonstrate that `SwapDetailView.tsx`, `Header.tsx`, `App.tsx`, and `DecisionCard.tsx` contain genuine TypeScript logic directly wired to backend REST API payloads.
   - Values are never hardcoded or faked with mock constants; nulls and unquoted states safely display `—` with actual API failure reasons.
   - Therefore, the implementation is authentic and free of facade implementations.
2. **Build Provenance & Offline Integrity**:
   - Observations in §1.2 prove that running `npm run build` from `bot_ban_moi/07_dashboard/src/` reliably produces identical chunk names and sizes as those in `dist/`.
   - Inspection of `dist/index.html` demonstrates that all asset paths are relative (`./assets/...`) and 100% self-hosted, adhering strictly to offline loopback security constraints.
3. **Packaging Synchronization**:
   - Observations in §1.3 confirm that every static file in `release/ATH-Bot/dashboard/dist/` has a bit-for-bit identical SHA256 hash to the freshly compiled files in `bot_ban_moi/07_dashboard/dist/`.
   - Legacy chunk files were verified as completely absent.
   - The standalone archive `release/ATH-Bot-v1.0.0-windows-x64.zip` was verified to be structurally intact and up-to-date.
4. **Zero .bat Mandate**:
   - Observations in §1.4 confirm zero non-`node_modules` `.bat` or `.cmd` files exist in the repository.
   - Source code analysis confirms `ATH-Bot.exe` uses native Win32 `ShellExecuteW` and Job Objects.
5. **Runtime Behavioral Compliance**:
   - Observations in §1.5 independently confirm that the backend server serves all static bundle assets with HTTP 200, enforces Bearer token authentication on `/api/**` with HTTP 401, and provides live status and market data without runtime errors.

---

## 3. Caveats

- **Chain Data Availability**: In offline development mode without an external Arbitrum node RPC endpoint, `ath_bot.exe` uses `OfflineChainReader`, causing chain-derived metrics to report `null` with explicit notes (`note=chain_unavailable`). This is intended behavior and properly handled by the UI without fabrication.
- **Node Modules Windows Shims**: The package manager creates standard `.cmd` shims in `bot_ban_moi/07_dashboard/node_modules/.bin` for developer CLI tooling (`tsc.cmd`, `vite.cmd`, etc.). These are development-time dependencies not included in the release distribution and do not violate the zero `.bat` policy.

---

## 4. Conclusion

The work product delivered by `worker_dash_1` satisfies all user requirements and acceptance criteria in `ORIGINAL_REQUEST.md` and `PROJECT.md`:
1. Genuinely implements the redesigned 2-column Swap Detail view and 3-column Overview tab matching `mau_thiet_ke/`.
2. Preserves 100% of telemetry and host metrics with zero data loss.
3. Successfully compiles via Vite 7 with bit-identical reproducible output.
4. Synchronizes cleanly to `release/ATH-Bot/dashboard/dist/` with old chunks purged.
5. Standalone ZIP archive `release/ATH-Bot-v1.0.0-windows-x64.zip` is complete, uncorrupted, and synchronized.
6. Operates natively with zero `.bat` or `.cmd` files.
7. Serves HTTP 200 across all static assets and authenticated endpoints.

**Final Forensic Verdict**: **`CLEAN`**

---

## 5. Verification Method

To independently reproduce this forensic audit:

### Command 1: Verify TypeScript & Build Reproducibility
```powershell
Set-Location "c:\Users\Admin\Documents\local bot trade\bot_ban_moi\07_dashboard"
npm run typecheck
npm run build
```
*Expected*: Exit code 0, generates `index-B6L71c8u.css` (28.99 kB) and `index-BP3ogxuL.js` (354.09 kB).

### Command 2: Verify Release Synchronization & SHA256 Identity
```powershell
$src = "c:\Users\Admin\Documents\local bot trade\bot_ban_moi\07_dashboard\dist"
$dst = "c:\Users\Admin\Documents\local bot trade\release\ATH-Bot\dashboard\dist"
Get-ChildItem -Path $src -Recurse | Where-Object { -not $_.PSIsContainer } | ForEach-Object {
    $rel = $_.FullName.Substring($src.Length + 1)
    $srcHash = (Get-FileHash -Algorithm SHA256 $_.FullName).Hash
    $dstHash = (Get-FileHash -Algorithm SHA256 (Join-Path $dst $rel)).Hash
    [PSCustomObject]@{ File = $rel; Match = ($srcHash -eq $dstHash) }
}
```
*Expected*: All entries return `Match = True`.

### Command 3: Zero .bat File Scan
```powershell
(Get-ChildItem -Path "c:\Users\Admin\Documents\local bot trade" -Include *.bat,*.cmd -Recurse -Force | Where-Object { $_.FullName -notmatch "node_modules" -and $_.FullName -notmatch "target" }).Count
```
*Expected*: Exactly `0`.

### Command 4: Independent Loopback HTTP Probes
```powershell
powershell -ExecutionPolicy Bypass -File "c:\Users\Admin\Documents\local bot trade\.agents\teamwork\auditor_dash_1\verify_forensic.ps1"
```
*Expected*: All probes pass with HTTP 200, static JS and CSS verified, unauthenticated requests rejected with HTTP 401.
