# Handoff Report — Core ARG-X Asset Survey & Preserve Whitelist

- **Agent**: teamwork_explorer (teamwork_explorer_survey_1)
- **Role**: Core ARG-X Asset Investigator
- **Target Project Root**: `C:\Users\Admin\Documents\local bot trade`
- **Working Directory**: `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_survey_1`
- **Parent Orchestrator**: `7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6`
- **Handoff Type**: Hard (Task Complete)

---

## 1. Observation

1. **Workspace Root Structure**:
   - Direct listing of `C:\Users\Admin\Documents\local bot trade` reveals 20 subdirectories and 27 files.
   - Core directories: `engine`, `api`, `dashboard`, `shell`, `argx`, `dist-release`, `dist-release-clean`, `_backup_old_bot_20261106_202616`, `build`, `01_bao_cao`, `02_so_lieu`, `03_ma_de_soi`, `04_du_lieu`, `05_spec`, `06_ma_van_hanh`, `07_dashboard`, `design-system`, `target`.
   - Key root files: `Cargo.toml`, `Cargo.lock`, `ARG-X-v5.1-R3_Local-Design-Plan.pdf`, `ARG-X_v5_1-R3_Local-Edition.md`, `README_ARG-X_Local.md`, `RUNBOOK_CHAY_THAT.md`, `README_AGENT.md`, `R3_HUONG-DAN-REVIEW.md`, `PROMPT_ARGON.md`, `PROMPT_THEM_4_VAI_tuy_chon.md`, `SWEEP_GRID_1D.json`, `SWEEP_GRID_1H.json`, `verify_from_csv.py`, `run_momentum_sweep.sh`, `kanban_list.json`, `uniswap_swap_arbitrum.png`, `off`.

2. **Active Databases Directly Observed**:
   - `C:\Users\Admin\Documents\local bot trade\argx\data\argx.db` (SQLite database, 73,728 bytes).
   - `C:\Users\Admin\Documents\local bot trade\argx\data\kanban.db` (SQLite database, 0 bytes).
   - `C:\Users\Admin\Documents\local bot trade\argx\data\paper-summary.json` (State data).
   - `C:\Users\Admin\Documents\local bot trade\_backup_old_bot_20261106_202616\argx\data\argx.db` (73,728 bytes, verbatim database in today's backup).
   - `C:\Users\Admin\Documents\local bot trade\_backup_old_bot_20261106_202616\argx\data\kanban.db` (0 bytes).
   - `C:\Users\Admin\Documents\local bot trade\dist-release\data` & `dist-release-clean\data` (designated database folders for standalone executable).

3. **Active Configuration Files Directly Observed**:
   - `.env` files:
     - `argx\.env` (4,416 bytes): defines `MODE=PAPER`, `RPC_URL_PRIMARY`, `TIER_MODE`, loopback config.
     - `argx\.env.example` (6,000 bytes).
     - `argx\.env.bak.20261014_161143` (3,552 bytes), `argx\.env.bak.20261015_132623` (3,648 bytes).
     - `dist-release\.env` (5,352 bytes): runtime configuration for `argx.exe`.
     - `dist-release\.env.example` (5,021 bytes).
     - `dist-release\.env.bak.*` (5 files dated 2026-10-29).
     - `dist-release-clean\.env` (4,998 bytes), `dist-release-clean\.env.example` (4,998 bytes).
     - `05_spec\argx\.env.example` (4,466 bytes).
   - Network routing allowlists:
     - `argx\config\allowlist.arbitrum.json` (1,047 bytes).
     - `dist-release\config\allowlist.arbitrum.json` (1,047 bytes).
     - `dist-release-clean\config\allowlist.arbitrum.json` (1,047 bytes).
   - Testing / sweep parameter grids:
     - `SWEEP_GRID_1D.json` (1,673 bytes).
     - `SWEEP_GRID_1H.json` (655 bytes).
   - Cargo configs:
     - `Cargo.toml` (3,010 bytes) and `Cargo.lock` (119,130 bytes).
     - `engine\Cargo.toml` (1,363 bytes), `api\Cargo.toml` (1,634 bytes).
     - `06_ma_van_hanh\workspace.Cargo.toml` (2,382 bytes), `06_ma_van_hanh\Cargo.lock` (119,130 bytes).
   - Package & TypeScript configs:
     - `argx\package.json`, `argx\tsconfig.json`, `argx\tsconfig.build.json`.
     - `dashboard\package.json`, `dashboard\tsconfig.json`, `dashboard\vite.config.ts`, `dashboard\tailwind.config.js`.
     - `shell\go.mod`.

4. **Cross-Dependency Observed in Test Harness**:
   - `engine\tests\backtest_year_1d.rs` line 1: references `build/p9/backtest_year_1d.md` and fixtures.
   - `engine\tests\backtest_report.rs` line 52: `"/../build/p9/fixtures/candles_p9_5.json"`.
   - `engine\tests\p9_5_decisions.rs` line 20: `"/../build/p9/fixtures/candles_p9_5.json"`.
   - `build/p9/fixtures/` contains 17 candle datasets (`candles_year_1d.json`, `candles_year_1h.json`, `candles_2years_1h.json`, `candles_p9_5.json`, etc.) directly consumed by the test suites.

5. **Existing System Backups Directly Observed**:
   - `_backup_old_bot_20261106_202616\` (248.15 MB, 23,640 files): Dated backup of `06_ma_van_hanh`, `api`, `argx`, `Cargo.lock`, `Cargo.toml`, `dashboard`, `engine`, `shell` created on 2026-11-06T20:26:16.
   - Release archive zips: `ATH-Bot-Release.zip` (9.38 MB), `ATH-Bot-Agent-Pack.zip` (3.23 MB), `agent-pack-upgraded.zip` (3.26 MB), `dist-release.zip` (9.37 MB), `dist-release-clean.zip` (11.49 MB), `dist-release*.bak.*`.

6. **Candidate Junk / Cache Directly Observed**:
   - `off` in root (2,297 bytes): orphan CSV run output.
   - `argx/build_gate.log` (10,347 bytes), `argx/build_tsc.log` (11 bytes).
   - `shell/g8b.err`, `shell/g8b.out`, `shell/bin/run2.*`, `shell/bin/shell.*`.
   - `build/probe/node_modules/` (12,577 files, 40.56 MB): abandoned probe dependencies.
   - `build/p9/_backup_shell9_preedit_20261026/` (6,362 files, ~90 MB): old agent pre-edit copy.
   - `build/p9/_backup_*` (dozens of old phase backup folders from P4..P9).
   - `build/p9/agent-pack`, `argon_pack_v2`, `argon_round2` (750 files, duplicate unzipped packs).
   - `build/__pycache__`, `build/p9/__pycache__`.
   - `target/` (15,625 files, 3,992.56 MB): Cargo build cache.

---

## 2. Logic Chain

1. **Premise 1**: The user's primary requirement (R2) mandates absolute preservation of:
   - Configuration files (.env, settings, yaml, json, ini)
   - Core source code (Python, packages, scripts)
   - Databases (.db, SQLite, migrations)
   - Backups (backup folders, snapshots)
   - Required dependencies and documentation
2. **Step 1 (Databases)**: Observations 2.1 through 2.6 prove that active SQLite data resides in `argx/data/argx.db` and is backed up in `_backup_old_bot_20261106_202616/argx/data/argx.db`. Furthermore, `dist-release/data/` is the active database directory for the standalone executable. Therefore, all these paths must be explicitly whitelisted.
3. **Step 2 (Configurations)**: Observations 3.1 through 3.5 demonstrate that configuration is distributed across `.env` files in `argx/`, `dist-release/`, and `dist-release-clean/`, contract allowlists (`allowlist.arbitrum.json`), sweep test parameter files (`SWEEP_GRID_1D.json`, `SWEEP_GRID_1H.json`), Cargo workspace files (`Cargo.toml`, `Cargo.lock`), Node/TS package files, and Go module files. Deleting any of these will break build or runtime execution. Therefore, all configuration files must be whitelisted.
4. **Step 3 (Core Source Code)**: Observations 1.1 and 1.2 demonstrate that the active bot implementation consists of:
   - Rust Engine (`engine/`) and its operational mirror (`06_ma_van_hanh/engine/`).
   - Rust API Server (`api/`) and its operational mirror (`06_ma_van_hanh/api/`).
   - Go Win32 Shell (`shell/`) and its operational mirror (`06_ma_van_hanh/shell/`).
   - Node.js/TypeScript bot (`argx/`) and its operational mirror (`06_ma_van_hanh/argx_src/`).
   - React/Vite dashboard (`dashboard/`, `07_dashboard/`).
   - Verification and analysis scripts (`verify_from_csv.py`, `run_momentum_sweep.sh`, `03_ma_de_soi/`).
   Therefore, all these source code directories and scripts must be whitelisted.
5. **Step 4 (Test Fixtures & Cross-Dependencies)**: Observation 4 proves that `engine/tests/` references `build/p9/fixtures/` directly in code. Deleting `build/p9/fixtures/` would immediately break `cargo test`. Similarly, `04_du_lieu/` and `02_so_lieu/` contain the canonical candle datasets and backtest CSV results. Therefore, `build/p9/fixtures/`, `04_du_lieu/`, and `02_so_lieu/` must be whitelisted.
6. **Step 5 (Standalone Production Release)**: Observation 1.1 and the analysis of `dist-release/` demonstrate that `dist-release/` contains the compiled, zero-dependency production distribution of ARG-X (`argx.exe`, `argx-shell.exe`, static dashboard, licenses). Therefore, `dist-release/` and `dist-release-clean/` must be whitelisted.
7. **Step 6 (Backups)**: Observation 5 confirms that `_backup_old_bot_20261106_202616/` is the pre-operation backup created today, and the zip archives represent release snapshots. Requirement R2 explicitly commands preserving backups. Therefore, they must be whitelisted.
8. **Step 7 (Dependencies & Git History)**: `argx/node_modules/` and `dashboard/node_modules/` are required to execute scripts without requiring re-installation. `argx/.git/` preserves the project's version control history.

---

## 3. Caveats

1. **`target/` Directory (Cargo Build Cache)**:
   - `target/` is 3.99 GB (15,625 files). In standard Rust development, `target/` can be recreated with `cargo build`.
   - However, the `alloy` EVM dependency tree (~150 crates) takes 10–20 minutes to compile from scratch on a machine with 4 GB RAM.
   - *Recommendation*: Preserve `target/` unless the user or orchestrator explicitly commands a full `cargo clean` to reclaim disk space.
2. **`build/` Subdirectory Nuance**:
   - The root `build/` contains both **vital assets** (`build/p9/fixtures/`, `build/final/`, PDF build scripts) AND **heavy junk** (`build/probe/node_modules/` [12k files], `build/p9/_backup_shell9_preedit_*` [6k files], `__pycache__`, old phase logs).
   - *Preservation rule*: Whitelist `build/p9/fixtures/**`, `build/final/**`, `build/build_pdf.py`, `build/render_pdf.js`, `build/make_charts.py` while permitting selective cleanup of the junk subdirectories.
3. **Log Files in `argx/data/logs/` and `shell/bin/logs/`**:
   - `paper.log` and `dashboard.log` in `argx/data/logs/` contain operational trace output. They can be rotated or cleaned if requested, but `argx/data/` itself (especially `argx.db`) must never be deleted.

---

## 4. Conclusion & Definitive Preserve Whitelist

### 4.1 Master PRESERVE WHITELIST Table

| # | Category | Relative Path | Absolute Path | Justification / Role |
|---|---|---|---|---|
| **1** | **Databases & State** | `argx/data/argx.db` | `C:\Users\Admin\Documents\local bot trade\argx\data\argx.db` | Active SQLite trade database (73.7 KB) |
| **2** | **Databases & State** | `argx/data/kanban.db` | `C:\Users\Admin\Documents\local bot trade\argx\data\kanban.db` | Active SQLite task database |
| **3** | **Databases & State** | `argx/data/paper-summary.json` | `C:\Users\Admin\Documents\local bot trade\argx\data\paper-summary.json` | Paper bot state summary |
| **4** | **Databases & State** | `dist-release/data/` | `C:\Users\Admin\Documents\local bot trade\dist-release\data` | Production standalone DB directory |
| **5** | **Databases & State** | `dist-release-clean/data/` | `C:\Users\Admin\Documents\local bot trade\dist-release-clean\data` | Clean distribution DB template |
| **6** | **Configurations** | `argx/.env` | `C:\Users\Admin\Documents\local bot trade\argx\.env` | Active bot environment variables & settings |
| **7** | **Configurations** | `argx/.env.example` | `C:\Users\Admin\Documents\local bot trade\argx\.env.example` | Template environment file |
| **8** | **Configurations** | `argx/.env.bak.*` | `C:\Users\Admin\Documents\local bot trade\argx\.env.bak.*` | Environment backup history |
| **9** | **Configurations** | `dist-release/.env` | `C:\Users\Admin\Documents\local bot trade\dist-release\.env` | Standalone executable environment config |
| **10** | **Configurations** | `dist-release/.env.example` | `C:\Users\Admin\Documents\local bot trade\dist-release\.env.example` | Standalone template environment |
| **11** | **Configurations** | `dist-release/.env.bak.*` | `C:\Users\Admin\Documents\local bot trade\dist-release\.env.bak.*` | Standalone env backup history |
| **12** | **Configurations** | `dist-release-clean/.env*` | `C:\Users\Admin\Documents\local bot trade\dist-release-clean\.env*` | Clean standalone template environment |
| **13** | **Configurations** | `argx/config/allowlist.arbitrum.json` | `C:\Users\Admin\Documents\local bot trade\argx\config\allowlist.arbitrum.json` | Arbitrum Uniswap contract allowlist |
| **14** | **Configurations** | `dist-release/config/allowlist.arbitrum.json` | `C:\Users\Admin\Documents\local bot trade\dist-release\config\allowlist.arbitrum.json` | Standalone allowlist configuration |
| **15** | **Configurations** | `dist-release-clean/config/allowlist.arbitrum.json` | `C:\Users\Admin\Documents\local bot trade\dist-release-clean\config\allowlist.arbitrum.json` | Clean template allowlist |
| **16** | **Configurations** | `SWEEP_GRID_1D.json` | `C:\Users\Admin\Documents\local bot trade\SWEEP_GRID_1D.json` | 1D sweep parameter grid config |
| **17** | **Configurations** | `SWEEP_GRID_1H.json` | `C:\Users\Admin\Documents\local bot trade\SWEEP_GRID_1H.json` | 1H sweep parameter grid config |
| **18** | **Configurations** | `kanban_list.json` | `C:\Users\Admin\Documents\local bot trade\kanban_list.json` | Task specification database |
| **19** | **Cargo Configs** | `Cargo.toml`, `Cargo.lock` | `C:\Users\Admin\Documents\local bot trade\Cargo.toml`, `.lock` | Root Rust workspace definition |
| **20** | **Cargo Configs** | `engine/Cargo.toml` | `C:\Users\Admin\Documents\local bot trade\engine\Cargo.toml` | Engine crate dependency manifest |
| **21** | **Cargo Configs** | `api/Cargo.toml` | `C:\Users\Admin\Documents\local bot trade\api\Cargo.toml` | API crate dependency manifest |
| **22** | **Cargo Configs** | `06_ma_van_hanh/workspace.Cargo.toml`, `.lock` | `C:\Users\Admin\Documents\local bot trade\06_ma_van_hanh\workspace.Cargo.toml` | Operational verbatim Cargo workspace |
| **23** | **Cargo Configs** | `06_ma_van_hanh/engine/Cargo.toml`, `api/Cargo.toml` | `C:\Users\Admin\Documents\local bot trade\06_ma_van_hanh\engine\Cargo.toml` | Operational crate manifests |
| **24** | **Node / TS Configs** | `argx/package.json`, `package-lock.json`, `tsconfig*.json` | `C:\Users\Admin\Documents\local bot trade\argx\package.json`, etc. | TypeScript bot build & runtime manifests |
| **25** | **Node / TS Configs** | `dashboard/package.json`, `package-lock.json`, `tsconfig.json`, `vite.config.ts`, `tailwind.config.js` | `C:\Users\Admin\Documents\local bot trade\dashboard\package.json`, etc. | React dashboard build manifests |
| **26** | **Go Configs** | `shell/go.mod` | `C:\Users\Admin\Documents\local bot trade\shell\go.mod` | Go launcher module manifest |
| **27** | **Go Configs** | `06_ma_van_hanh/shell/go.mod` | `C:\Users\Admin\Documents\local bot trade\06_ma_van_hanh\shell\go.mod` | Operational Go module manifest |
| **28** | **Core Source** | `engine/src/**` | `C:\Users\Admin\Documents\local bot trade\engine\src` | Rust core engine source code (all algorithms) |
| **29** | **Core Source** | `engine/tests/**` | `C:\Users\Admin\Documents\local bot trade\engine\tests` | Rust integration and backtest test suites |
| **30** | **Core Source** | `api/src/**` | `C:\Users\Admin\Documents\local bot trade\api\src` | Axum HTTP API server source code |
| **31** | **Core Source** | `shell/cmd/**`, `shell/internal/**`, `shell/scripts/**` | `C:\Users\Admin\Documents\local bot trade\shell` | Go Win32 launcher GUI source code |
| **32** | **Core Source** | `shell/bin/argx-shell.exe`, `argx-drive.exe` | `C:\Users\Admin\Documents\local bot trade\shell\bin\*.exe` | Compiled Go launcher binaries |
| **33** | **Core Source** | `argx/src/**`, `argx/scripts/**`, `argx/tests/**`, `argx/dist/**` | `C:\Users\Admin\Documents\local bot trade\argx\src`, etc. | TypeScript bot engine source and compiled code |
| **34** | **Core Source** | `dashboard/src/**`, `dashboard/public/**`, `dashboard/index.html`, `dashboard/dist/**` | `C:\Users\Admin\Documents\local bot trade\dashboard` | React dashboard frontend source & assets |
| **35** | **Core Source** | `06_ma_van_hanh/**` | `C:\Users\Admin\Documents\local bot trade\06_ma_van_hanh` | Verbatim operational mirror of all engines/APIs |
| **36** | **Core Source** | `03_ma_de_soi/**` | `C:\Users\Admin\Documents\local bot trade\03_ma_de_soi` | Key mathematical algorithms for audit |
| **37** | **Core Source** | `verify_from_csv.py` | `C:\Users\Admin\Documents\local bot trade\verify_from_csv.py` | Backtest CSV validation script |
| **38** | **Core Source** | `run_momentum_sweep.sh` | `C:\Users\Admin\Documents\local bot trade\run_momentum_sweep.sh` | Sweep execution runner |
| **39** | **Standalone Release** | `dist-release/**` | `C:\Users\Admin\Documents\local bot trade\dist-release` | Active Windows standalone release (`argx.exe`, `argx-shell.exe`, etc.) |
| **40** | **Standalone Release** | `dist-release-clean/**` | `C:\Users\Admin\Documents\local bot trade\dist-release-clean` | Clean standalone release template |
| **41** | **Data Fixtures** | `04_du_lieu/**` | `C:\Users\Admin\Documents\local bot trade\04_du_lieu` | Canonical historical candle fixtures |
| **42** | **Data Fixtures** | `02_so_lieu/**` | `C:\Users\Admin\Documents\local bot trade\02_so_lieu` | Official backtest CSV output datasets |
| **43** | **Data Fixtures** | `build/p9/fixtures/**` | `C:\Users\Admin\Documents\local bot trade\build\p9\fixtures` | Test fixtures referenced by `engine/tests/` |
| **44** | **System Backups** | `_backup_old_bot_20261106_202616/**` | `C:\Users\Admin\Documents\local bot trade\_backup_old_bot_20261106_202616` | Full system snapshot from 2026-11-06 (248 MB) |
| **45** | **System Backups** | `ATH-Bot-Release.zip`, `ATH-Bot-Agent-Pack.zip`, `agent-pack-upgraded.zip`, `dist-release*.zip*` | `C:\Users\Admin\Documents\local bot trade\*.zip*` | Release packages and archive backups |
| **46** | **Documentation** | `ARG-X-v5.1-R3_Local-Design-Plan.pdf` | `C:\Users\Admin\Documents\local bot trade\ARG-X-v5.1-R3_Local-Design-Plan.pdf` | 37-page system design plan |
| **47** | **Documentation** | `ARG-X_v5_1-R3_Local-Edition.md` | `C:\Users\Admin\Documents\local bot trade\ARG-X_v5_1-R3_Local-Edition.md` | Authoritative 5,387-line system specification |
| **48** | **Documentation** | `README_ARG-X_Local.md`, `RUNBOOK_CHAY_THAT.md`, `README_AGENT.md`, `R3_HUONG-DAN-REVIEW.md`, `PROMPT_*.md` | `C:\Users\Admin\Documents\local bot trade\*.md` | Operator manuals and review guides |
| **49** | **Documentation** | `MANIFEST.sha256`, `dist-release.manifest.txt` | `C:\Users\Admin\Documents\local bot trade\MANIFEST.sha256`, etc. | Cryptographic package manifests |
| **50** | **Documentation** | `01_bao_cao/**` | `C:\Users\Admin\Documents\local bot trade\01_bao_cao` | 6 official backtest evaluation reports |
| **51** | **Documentation** | `05_spec/**` | `C:\Users\Admin\Documents\local bot trade\05_spec` | Specification documents |
| **52** | **Documentation** | `07_dashboard/**` | `C:\Users\Admin\Documents\local bot trade\07_dashboard` | Dashboard design specifications & mockups |
| **53** | **Documentation** | `design-system/**` | `C:\Users\Admin\Documents\local bot trade\design-system` | Design system specifications (`MASTER.md`) |
| **54** | **Documentation** | `build/final/**` | `C:\Users\Admin\Documents\local bot trade\build\final` | Locked documentation and diagram sources |
| **55** | **Documentation** | `uniswap_swap_arbitrum.png` | `C:\Users\Admin\Documents\local bot trade\uniswap_swap_arbitrum.png` | Design visual asset |
| **56** | **Dependencies** | `argx/node_modules/**`, `dashboard/node_modules/**`, `argx/vendor/**` | `C:\Users\Admin\Documents\local bot trade\argx\node_modules`, etc. | Required runtime & build npm dependencies |
| **57** | **Version Control** | `argx/.git/**` | `C:\Users\Admin\Documents\local bot trade\argx\.git` | TypeScript bot Git repository |

---

## 5. Verification Method

1. **Verify CSV and Dataset Integrity**:
   ```cmd
   cmd /c "set PYTHONIOENCODING=utf-8 && python verify_from_csv.py"
   ```
   *Expected result*: Reads all 5 CSV files in `02_so_lieu/` and prints `PASS` for sha consistency.

2. **Verify Rust Test Fixtures Dependency**:
   ```cmd
   cmd /c "C:\Users\Admin\.cargo\bin\cargo.exe test -p engine --test backtest_year_1d -- --nocapture"
   ```
   *Expected result*: Successfully locates `build/p9/fixtures/candles_p9_5.json` and `candles_year_1d.json`, compiles, and executes test assertions without missing file errors.

3. **Verify Database Presence**:
   ```powershell
   Test-Path "argx\data\argx.db"
   (Get-Item "argx\data\argx.db").Length
   ```
   *Expected result*: Returns `True` and length equal to `73728` bytes.

4. **Verify Standalone Release Executables**:
   ```powershell
   Test-Path "dist-release\argx.exe"
   Test-Path "dist-release\argx-shell.exe"
   Test-Path "dist-release\.env"
   ```
   *Expected result*: All return `True`.

5. **Verify Full System Backup**:
   ```powershell
   Test-Path "_backup_old_bot_20261106_202616"
   ```
   *Expected result*: Returns `True`.

6. **Invalidation Conditions**:
   - Any modification or deletion of files matching items #1 to #57 in the Master Whitelist.
   - Any disruption to `cargo test -p engine` caused by deleting fixtures in `build/p9/fixtures/`.
