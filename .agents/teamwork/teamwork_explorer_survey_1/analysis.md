# Comprehensive Workspace Survey & Architecture Analysis of ARG-X Trading Bot

- **Date**: 2026-11-06T14:22:00Z
- **Investigator**: teamwork_explorer (teamwork_explorer_survey_1)
- **Target Root**: `C:\Users\Admin\Documents\local bot trade`
- **Objective**: Survey the active ARG-X trading bot, identify architecture, entry points, active codebases, active configurations, databases, backups, dependencies, and construct a definitive PRESERVE WHITELIST.

---

## 1. Executive Summary

The project `C:\Users\Admin\Documents\local bot trade` contains the complete **ARG-X Trading Bot (v5.1-R3 Local Edition)**.
ARG-X is an Arbitrum One / Uniswap spot trading bot designed to run strictly on the operator's local Windows machine (loopback `127.0.0.1`, zero cloud dependency, non-custodial, zero external CDNs).
The bot operates in two distinct operational tiers:
1. **Standalone Binary Release** (`dist-release/`, `dist-release-clean/`): A zero-dependency Windows distribution featuring `argx.exe` (Rust single binary bundling engine, Axum API, bundled SQLite, and static dashboard assets) launched via `argx-shell.exe` (Go Win32 GUI launcher).
2. **Multi-Component Development & Backtest Workspace**:
   - **Rust Engine** (`engine/` & `06_ma_van_hanh/engine`): Mathematical decision engine, economics, grid, gates, regime filter, capital tiering, and backtest test harness.
   - **Rust API Server** (`api/` & `06_ma_van_hanh/api`): Axum 0.8.9 HTTP server binding `127.0.0.1:8787` for dashboard state and telemetry.
   - **React/Vite Dashboard Frontend** (`dashboard/` & `07_dashboard/`): TypeScript/Tailwind trading dashboard.
   - **Go Win32 Shell Launcher** (`shell/` & `06_ma_van_hanh/shell`): Native desktop launcher GUI.
   - **Node.js/TypeScript Bot Core** (`argx/` & `06_ma_van_hanh/argx_src`): Paper execution engine, config validation, Viem Arbitrum client, active SQLite databases (`argx/data/argx.db`).
   - **Operational Verbatim Mirror** (`06_ma_van_hanh/`): Verbatim snapshot of code required by review packs and validation scripts.
   - **Data Fixtures & Backtest Artifacts** (`04_du_lieu/`, `02_so_lieu/`, `01_bao_cao/`, `03_ma_de_soi/`, `05_spec/`, `build/p9/fixtures/`).
   - **System Backups**: `_backup_old_bot_20261106_202616/` (complete snapshot created on 2026-11-06), `.zip` archive packages, and `.env.bak.*` files.

---

## 2. System Architecture & Entry Points

### 2.1 Component Architecture Map

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                             ARG-X TRADING BOT                                │
├───────────────────────────────────────┬─────────────────────────────────────┤
│      OPERATOR STANDALONE RUNTIME      │        SOURCE / DEV WORKSPACE       │
│                                       │                                     │
│  dist-release/                        │  engine/ (Rust crate)               │
│  ├── argx.exe (Engine+API+Dashboard)  │  api/ (Rust Axum crate)             │
│  ├── argx-shell.exe (Go Win32 GUI)    │  dashboard/ (React/Vite UI)         │
│  ├── .env (Config & loopback tokens)  │  shell/ (Go Win32 launcher source)  │
│  ├── config/allowlist.arbitrum.json   │  argx/ (Node/TypeScript bot & DB)   │
│  └── data/ & backups/                 │  06_ma_van_hanh/ (Verbatim mirror)  │
└───────────────────────────────────────┴─────────────────────────────────────┘
```

### 2.2 Entry Points

| Component | Entry Point File | Invocation Method / Role |
|---|---|---|
| **Standalone Bot Executable** | `dist-release/argx.exe` | Compiled executable bundling engine + Axum API + bundled SQLite + static dashboard. |
| **Standalone Desktop GUI** | `dist-release/argx-shell.exe` | Double-click launcher for operator. |
| **Rust Engine Backtest Harness** | `engine/tests/backtest_year_1d.rs` | `cargo test -p engine --test backtest_year_1d` |
| **Rust API Server Binary** | `api/src/main.rs` | `cargo run -p api` (starts Axum server on `127.0.0.1:8787`) |
| **TypeScript Paper CLI** | `argx/src/cli/paper.ts` | `npm run paper` (in `argx/`) |
| **TypeScript Dashboard Backend** | `argx/src/dashboard/main.ts` | `npm run dashboard` (in `argx/`) |
| **TypeScript Allowlist Check** | `argx/scripts/verify-allowlist.ts`| `npm run verify-allowlist` (in `argx/`) |
| **React Dashboard Frontend** | `dashboard/src/main.tsx` | `npm run build` / `npm run dev` (in `dashboard/`) |
| **Go Launcher Shell Source** | `shell/cmd/argx-shell/main.go` | `go build ./cmd/argx-shell` (in `shell/`) |
| **Go Diagnostic Driver** | `shell/cmd/argx-drive/main.go` | `go build ./cmd/argx-drive` (in `shell/`) |
| **CSV Verification Tool** | `verify_from_csv.py` | `python verify_from_csv.py` (audits `02_so_lieu/*.csv`) |
| **Momentum Sweep Runner** | `run_momentum_sweep.sh` | `bash run_momentum_sweep.sh` |
| **PDF Spec Generator** | `build/build_pdf.py` | Python + Chrome CDP headless renderer for design docs |

---

## 3. Detailed Asset Inventory & Categorization

### 3.1 Active Databases & State Files
- `argx/data/argx.db` (73,728 bytes): Active SQLite database tracking trades, cycles, states, and telemetry.
- `argx/data/kanban.db` (0 bytes): Active task tracker SQLite database.
- `argx/data/paper-summary.json`: State summary file.
- `dist-release/data/`: Target directory for SQLite data in standalone runtime.
- `dist-release-clean/data/`: Clean template data directory.
- `_backup_old_bot_20261106_202616/argx/data/argx.db`: Preserved database in today's backup.
- `_backup_old_bot_20261106_202616/argx/data/kanban.db`: Preserved database in today's backup.

### 3.2 Configuration Files
- **Environment files (`.env`)**:
  - `argx/.env` (Active runtime environment variables: RPC URL, trading tier, parameters)
  - `argx/.env.example`
  - `argx/.env.bak.20261014_161143`
  - `argx/.env.bak.20261015_132623`
  - `dist-release/.env` (Standalone distribution config)
  - `dist-release/.env.example`
  - `dist-release/.env.bak.*` (5 backup snapshots from 2026-10-29)
  - `dist-release-clean/.env`
  - `dist-release-clean/.env.example`
  - `05_spec/argx/.env.example`
  - `05_spec/argx.env.example`
  - `_backup_old_bot_20261106_202616/argx/.env*`
- **Network & Routing Configurations**:
  - `argx/config/allowlist.arbitrum.json`: Contract allowlist for Arbitrum One Uniswap routing.
  - `dist-release/config/allowlist.arbitrum.json`
  - `dist-release-clean/config/allowlist.arbitrum.json`
- **Testing & Sweep Parameter Configurations**:
  - `SWEEP_GRID_1D.json`: Grid sweep test parameter variations for 1D timeframe.
  - `SWEEP_GRID_1H.json`: Grid sweep test parameter variations for 1H timeframe.
  - `kanban_list.json`: Task definitions and metadata.
- **Build & Dependency Configurations**:
  - `Cargo.toml`, `Cargo.lock` (Root Cargo workspace configuration)
  - `engine/Cargo.toml`
  - `api/Cargo.toml`
  - `06_ma_van_hanh/workspace.Cargo.toml`, `06_ma_van_hanh/Cargo.lock`
  - `06_ma_van_hanh/engine/Cargo.toml`, `06_ma_van_hanh/api/Cargo.toml`
  - `argx/package.json`, `argx/package-lock.json`, `argx/tsconfig.json`, `argx/tsconfig.build.json`
  - `dashboard/package.json`, `dashboard/package-lock.json`, `dashboard/tsconfig.json`, `dashboard/vite.config.ts`, `dashboard/tailwind.config.js`, `dashboard/postcss.config.cjs`
  - `07_dashboard/package.json`, `07_dashboard/tailwind.config.js`, `07_dashboard/vite.config.ts`
  - `shell/go.mod`
  - `06_ma_van_hanh/shell/go.mod`

### 3.3 Core Source Code Directories
- `engine/src/`: Rust core library (decision algorithms, economics, EVM alloy, SQLite).
- `engine/tests/`: Rust test suites (backtests, fault injection, regime tests).
- `api/src/`: Rust Axum web API server.
- `dashboard/src/`, `dashboard/public/`, `dashboard/index.html`: React/Vite dashboard frontend.
- `dashboard/dist/`: Built frontend static distribution.
- `shell/cmd/`, `shell/internal/`, `shell/scripts/`: Go 1.22 Win32 GUI launcher source.
- `shell/bin/`: Compiled Go launcher binaries (`argx-shell.exe`, `argx-drive.exe`).
- `argx/src/`: Node.js/TypeScript bot engine (cli, execution, feed, market, strategy, db).
- `argx/scripts/`: TypeScript operational scripts.
- `argx/tests/`: Vitest test suites.
- `argx/dist/`: Built TypeScript JS artifacts.
- `06_ma_van_hanh/`: Verbatim operational mirror containing `engine/`, `api/`, `argx_src/`, `shell/`.
- `03_ma_de_soi/`: Inspected code for verification audits (`economics.rs`, `gates.rs`, `probe_fee_tiers_25usd.mjs`, `engine_tests_backtest_year_1d.rs`).
- `verify_from_csv.py`: CSV verification script.
- `run_momentum_sweep.sh`: Shell sweep script.

### 3.4 Data Fixtures & Datasets
- `04_du_lieu/`:
  - `candles_year_1d.json` (799 candles 1D)
  - `candles_year_1h.json` (8,760 candles 1H)
  - `candles_2years_1h.json` (17,520 candles 1H)
  - `candles_p9_5.json` (899 candles 1m)
- `02_so_lieu/`:
  - `sweep_1d.csv`, `sweep_1d_confirm.csv`, `sweep_1h.csv`, `sweep_2y_1h.csv`, `sweep_realcost.csv`
- `build/p9/fixtures/`:
  - Fixtures directly referenced in Rust test suites (`engine/tests/backtest_year_1d.rs`, `p9_5_decisions.rs`, etc.):
    `candles_p9_5.json`, `candles_year_1d.json`, `candles_year_1h.json`, `candles_2years_1h.json`, `candles_2years_4h.json`, raw kraken/okx fixtures.
    **CRITICAL**: These files MUST be preserved or `cargo test` will fail!

### 3.5 Backups & Archives
- `_backup_old_bot_20261106_202616/`: Comprehensive system snapshot made on 2026-11-06 at 20:26:16.
- Release zip packages:
  - `ATH-Bot-Release.zip` (9.38 MB)
  - `ATH-Bot-Agent-Pack.zip` (3.23 MB)
  - `agent-pack-upgraded.zip` (3.26 MB)
  - `dist-release.zip` (9.37 MB)
  - `dist-release-clean.zip` (11.49 MB)
  - `dist-release.zip.bak.20261101_165422` (8.95 MB)
  - `dist-release-clean.zip.bak.20261101_165422` (10.86 MB)
  - `dist-release-final.zip.bak.20261101_165422` (11.11 MB)
- `argx/.env.bak.*`
- `dist-release/.env.bak.*`

### 3.6 Architecture & Specification Documentation
- `ARG-X-v5.1-R3_Local-Design-Plan.pdf` (37-page design plan)
- `ARG-X_v5_1-R3_Local-Edition.md` (Full specification, 5,387 lines)
- `README_ARG-X_Local.md`
- `RUNBOOK_CHAY_THAT.md`
- `README_AGENT.md`
- `R3_HUONG-DAN-REVIEW.md`
- `PROMPT_ARGON.md`
- `PROMPT_THEM_4_VAI_tuy_chon.md`
- `MANIFEST.sha256`
- `dist-release.manifest.txt`
- `01_bao_cao/` (6 markdown backtest reports)
- `05_spec/` (`ARG-X_v5_1-R3-Local-Edition.md`, `spec.md`, `DASHBOARD_SPEC.md`, `DESIGN_RULES.md`)
- `07_dashboard/mau_thiet_ke/`, `07_dashboard/anh/`
- `design-system/arg-x/MASTER.md`
- `dist-release/README-CHAY-NGAY.md`, `dist-release/LICENSE`, `dist-release/licenses/`, `dist-release/SHA256SUMS.txt`
- `dist-release-clean/README-CHAY-NGAY.md`, `dist-release-clean/LICENSE`, `dist-release-clean/licenses/`
- `shell/README.md`
- `build/final/` (locked figures, prose, research)
- `uniswap_swap_arbitrum.png`

### 3.7 Dependencies & Version Control
- `argx/node_modules/`: Required dependencies for TypeScript bot runtime and CLI.
- `dashboard/node_modules/`: Required dependencies for building and running dashboard frontend.
- `argx/vendor/`: Local vendor libraries.
- `argx/.git/`: Git repository tracking history for the TypeScript codebase.

---

## 4. Analysis of Candidate Cleanup Targets vs Preserved Assets

The survey identified significant accumulation of temporary, caching, and intermediate files generated by past agent tasks that are NOT part of the active bot nor the required test fixtures:

| Target Location | Description | File Count / Size | Recommendation |
|---|---|---|---|
| `off` (root) | Temporary CSV run output | 1 file (2.3 KB) | Delete during cleanup |
| `argx/build_gate.log`, `build_tsc.log` | Old build logs | 2 files (10 KB) | Delete during cleanup |
| `shell/g8b.err`, `g8b.out` | Go probe build logs | 2 files (257 B) | Delete during cleanup |
| `shell/bin/run2.*`, `shell/bin/shell.*` | Go shell run logs | 4 files (15 KB) | Delete during cleanup |
| `build/probe/node_modules/` | Abandoned test probe node_modules | 12,577 files (40.5 MB) | Delete during cleanup |
| `build/p9/_backup_shell9_preedit_20261026/` | Old nested agent backup | 6,362 files (90 MB) | Delete during cleanup |
| `build/p9/_backup_*` (except fixtures) | Old intermediate agent phase backups | ~1,000 files (~50 MB) | Delete during cleanup |
| `build/p9/_logs_*`, `_dist_logs_*` | Old agent execution logs | ~20 files | Delete during cleanup |
| `build/p9/_p10_scratch`, `_ui_scratch`, etc. | Scratch work directories | ~30 files | Delete during cleanup |
| `build/p9/agent-pack`, `argon_pack_v2`, `argon_round2` | Unzipped duplicate review packs | 750 files (10 MB) | Delete during cleanup |
| `build/__pycache__`, `build/p9/__pycache__` | Python bytecode cache | 2 files (0.04 MB) | Delete during cleanup |
| `build/out.txt`, `p0_check_output.txt`, `t.html`, `t.pdf`, `test_partial.pdf` | Build scratch outputs | ~10 files (1 MB) | Delete during cleanup |
| `target/` | Cargo compilation cache | 15,625 files (3.99 GB) | **CAUTION**: Rust build cache. Can be cleared with `cargo clean` IF disk space is needed, BUT rebuilding alloy takes 10+ min on low-RAM machine. Retaining or cleaning is an orchestrator choice. |

---

## 5. Summary Conclusion

The ARG-X bot asset perimeter is now completely identified and mapped. The PRESERVE WHITELIST in `handoff.md` provides exact relative and absolute paths across 8 core categories. No critical files will be endangered during cleanup.
