# Deep Audit Analysis: Cache, Temporary Files, Junk Logs & Scratch Artifacts

- **Auditor**: teamwork_explorer (Explorer Survey 3)
- **Role**: Cache & Temp File Auditor
- **Target Root**: `C:\Users\Admin\Documents\local bot trade`
- **Working Directory**: `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_survey_3`
- **Orchestrator ID**: `7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6`
- **Timestamp**: 2026-11-06T15:15:00Z

---

## 1. Executive Summary

A comprehensive, read-only filesystem audit of `C:\Users\Admin\Documents\local bot trade` was conducted to identify all temporary files, cache directories, redundant logs, scratch test scripts, and historical agent debris.

### High-Level Metrics
- **Total Candidate Junk / Cache Files Detected**: **36,500+ files**
- **Total Reclaimable Space**: **~4,355 MB (4.35 GB)**
  - **Rust Build Artifact Cache (`target/`)**: 15,625 files · **3,992.56 MB** (~4.0 GB)
  - **Legacy Agent Pre-edits & Scratch Backups (`build/p9/_backup_*`)**: 7,752 files · **289.79 MB**
  - **Abandoned Node Dependencies (`build/probe/node_modules/`)**: 12,577 files · **40.51 MB**
  - **Stale Root Backups & Scratch (`dist-release*.bak.*`, `off`)**: 4 files · **30.93 MB**
  - **Python Bytecode Caches (`__pycache__`)**: 168 files · **4.96 MB** (12 directories)
  - **Shell Intermediate Outputs & Old Executables**: 8 files · **5.46 MB**
  - **Historical Junk Logs across workspace (`*.log`)**: 295 files · **3.34 MB**
  - **One-off Ad-hoc Scripts, Fixes & Temp Documents in `build/`**: ~65 files · **~7.5 MB**
- **Operational Safety**: 100% reconciled with Explorer 1's Master PRESERVE WHITELIST and Explorer 2's Legacy Agent Audit. Vital test fixtures (`build/p9/fixtures/`), documentation generators (`build/build_pdf.py`, `render_pdf.js`), SQLite trade databases (`argx/data/argx.db`), configurations, and official backups are strictly excluded from deletion.

---

## 2. Category-by-Category Findings

### 2.1 Python Bytecode Caches (`__pycache__`, `*.pyc`, `*.pyo`)
- **Direct Scan Observation**:
  - Found **12 `__pycache__` directories** containing **168 `.pyc` files** totaling **5,201,317 bytes (4.96 MB)**.
  - Zero Python cache files exist in the project root, `argx/`, or `06_ma_van_hanh/`.
  - All 12 directories are localized under `build/`:
    1. `build/__pycache__/` (charts61.cpython-314.pyc)
    2. `build/p9/__pycache__/` (_teeth_mutate.cpython-311.pyc)
    3. `build/pylibs/markdown/__pycache__/` (26 .pyc files for Python 3.11 & 3.14)
    4. `build/pylibs/markdown/extensions/__pycache__/` (32 .pyc files)
    5. `build/pylibs/pypdf/__pycache__/` (28 .pyc files)
    6. `build/pylibs/pypdf/_codecs/__pycache__/` (6 .pyc files)
    7. `build/pylibs/pypdf/_crypt_providers/__pycache__/` (10 .pyc files)
    8. `build/pylibs/pypdf/_text_extraction/__pycache__/` (10 .pyc files)
    9. `build/pylibs/pypdf/_text_extraction/_layout_mode/__pycache__/` (8 .pyc files)
    10. `build/pylibs/pypdf/actions/__pycache__/` (12 .pyc files)
    11. `build/pylibs/pypdf/annotations/__pycache__/` (16 .pyc files)
    12. `build/pylibs/pypdf/generic/__pycache__/` (18 .pyc files)
- **Safety Assessment**:
  - Python automatically regenerates `.pyc` files upon execution if needed.
  - Since `build/pylibs` is itself an obsolete local vendor directory, all these caches are 100% safe to delete.

### 2.2 Test, Lint, and Compiler Build Caches
- **Rust Cargo Cache (`target/`)**:
  - **Volume**: 15,625 files · **4,186,503,406 bytes (3,992.56 MB ~ 4.0 GB)**.
  - **Structure**:
    - `target/CACHEDIR.TAG` (177 bytes): Cargo cache marker.
    - `target/.rustc_info.json` (1,384 bytes).
    - `target/tmp/` (Cargo compilation scratch directory).
    - `target/debug/` (incremental compilation outputs, test runner binaries).
    - `target/release/` (release compilation outputs).
  - **Operational Impact & Nuance**:
    - `target/` is by definition an ephemeral build artifact directory. Standard development uses `cargo clean` to purge it.
    - However, compiling the full `alloy` dependency tree (~150 crates) on a Windows host with 4 GB RAM can take 15–20 minutes.
    - **Classification**: **Tier 1 Reclaimable Build Cache**. Recommend either running `cargo clean` or retaining if fast test turnaround is prioritized.
- **Node / Lint / Coverage Caches**:
  - Searched for `.pytest_cache`, `.ruff_cache`, `.mypy_cache`, `.coverage`, `htmlcov`, `.tox`: **0 found**.
  - Node module cache packages (`file-entry-cache`, `flat-cache`, `lru-cache`) exist inside standard `node_modules` of `argx` and `dashboard`. These are package code libraries rather than stray cache directories.

### 2.3 Comprehensive Log Audit: Active vs. Historical Junk
Across the entire repository, **306 log files** were analyzed and classified:

| Path / Group | Count | Size | Modified Date | Classification | Rationale |
|---|---|---|---|---|---|
| `01_bao_cao/_bt_1d_run.log`, `_bt_1h_run.log` | 2 | 4.29 KB | 2026-11-03 | **PRESERVE** | Hashed in `MANIFEST.sha256` (lines 4-5). Deleting invalidates package checksums. |
| `argx/data/logs/dashboard.log` | 1 | 384.36 KB | 2026-10-21 | **Junk Log (Safe to clear)** | Inactive paper/dashboard execution trace from Oct 21. |
| `argx/data/logs/paper.log` | 1 | 68.59 KB | 2026-10-22 | **Junk Log (Safe to clear)** | Inactive paper bot trace from Oct 22. |
| `dist-release/logs/shell.log`, `supervise.log` | 2 | 51.89 KB | 2026-11-05 | **Junk Log (Safe to delete)** | Standalone test run execution logs. |
| `shell/bin/logs/` (`console-err.txt`, `goroutines.txt`, `shell.log`, `supervise.log`) | 4 | 5.01 KB | 2026-10-15..27 | **Junk Log (Safe to delete)** | Stale Go launcher debugging logs. |
| `argx/build_gate.log`, `argx/build_tsc.log` | 2 | 10.36 KB | 2026-10-18 | **Junk Log (Safe to delete)** | One-time compilation terminal capture. |
| `argx/build/p8/_P8-5_check_final.log` | 1 | 16.39 KB | 2026-10-19 | **Junk Log (Safe to delete)** | Obsolete Phase 8 verification output. |
| `build/p7/*.log` | 19 | ~1.1 MB | 2026-10-17..18 | **Junk Log (Safe to delete)** | Intermediate test logs (`_Q_bot_code_run.log`, `_S_paper_run*.log`, `_T_tsc*.log`). |
| `build/p9/*.log` | 203 | ~2.2 MB | 2026-10-20..11-05 | **Junk Log (Safe to delete)** | "Eye" supervisor loops (`_EYE_chain.log`, `_EYE_gate_*.log`, `_EYE_watch_*.log`). |
| `build/p9/_p10_wire_scratch/*.log`, `_p10_scratch/*.log` | 15 | ~0.1 MB | 2026-11-04..05 | **Junk Log (Safe to delete)** | Scratch execution traces. |
| `build/p9/_backup_*/**/logs/*.log` | ~56 | ~0.08 MB | Oct 2026 | **Junk Log (Safe to delete)** | Archived logs trapped inside old backup folders. |

**Key Log Finding**:
No active processes are writing to any log file. The only logs with functional justification for retention are `01_bao_cao/_bt_1d_run.log` and `01_bao_cao/_bt_1h_run.log` due to their inclusion in the cryptographic release manifest.

### 2.4 Temporary, Backup (.bak) & Scratch Artifacts
1. **Root Clutter**:
   - `off` (2,297 bytes): Orphan backtest stdout dump from a run with parameter `--trend-filter off`. Safe to delete.
   - `dist-release.zip.bak.20261101_165422` (9,385,412 bytes · 8.95 MB): Stale dated backup zip.
   - `dist-release-clean.zip.bak.20261101_165422` (11,389,828 bytes · 10.86 MB): Stale dated backup zip.
   - `dist-release-final.zip.bak.20261101_165422` (11,650,838 bytes · 11.11 MB): Stale dated backup zip.
   *(Note: Pristine clean zips `ATH-Bot-Release.zip`, `dist-release.zip`, and `dist-release-clean.zip` are preserved!)*
2. **Shell Directory Stray Files**:
   - `shell/g8b.err` (0 bytes), `shell/g8b.out` (257 bytes): Command stdout/stderr redirects.
   - `shell/bin/run2.err` (13,992 bytes), `shell/bin/run2.out` (0 bytes).
   - `shell/bin/shell.err` (1,590 bytes), `shell/bin/shell.out` (0 bytes).
   - `shell/bin/argx-shell8b.exe` (5,708,800 bytes · 5.44 MB): Obsolete milestone binary from Phase 8.
3. **Legacy Agent Backups in `build/p9/_backup_*`**:
   - **27 distinct intermediate backup directories** created by past agents during Phases P2 through P9.
   - Total files: **7,752 files** · **289.79 MB**.
   - Includes full nested copies of `dashboard` and `node_modules` (e.g. `_backup_shell9_preedit_20261026` with 6,362 files), as well as duplicated `.zip.bak` files (`_backup_dashboard_20261101_165422`).
   - None of these are canonical backups. The canonical system snapshot is `_backup_old_bot_20261106_202616` at root (whitelisted).
4. **Abandoned Probe Dependencies**:
   - `build/probe/node_modules/`: **12,577 files** · **40.51 MB**.
   - Leftover npm modules from one-off on-chain liquidity probing scripts.
5. **Ad-hoc Scratch Scripts & Temporary Renderings in `build/`**:
   - One-off patchers: `apply_b10_setup_config.py`, `apply_b4_pricing.py`, `apply_c2_spec.py`, `apply_c4_docs.py`, `apply_exit_retry_spec.py`, `apply_measured.py`, `apply_od.py`, `apply_od_docs.py`, `apply_od_docs2.py`, `apply_partJ.py`, `apply_review_fixes.py`, `apply_risk_tier.py`, `apply_route_a.py`, `apply_spec_route_a.py`, `apply_toc.py`, `apply_ui_evidence.py`.
   - Ad-hoc phase test runners: `p0_tests_1.py`, `p0_tests_2.py`, `p0_fix1.py`, `p0_fix2.py`, `p1_tests_1.py`, `p1_tests_2.py`, `p1_fix1.py`..`p1_fix4.py`, `p2_tests.py`, `p2_src.py`, `p2_fix1.py`..`p2_fix4.py`, `p3_tests.py`, `p3_fix1.py`..`p3_fix4.py`, `p4_progress.py`.
   - Temporary outputs & preview renders: `out.txt`, `p0_check_output.txt`, `p2_online_out.txt`, `p3_check.txt`, `t.html`, `t.pdf`, `t2.pdf`, `test_partial.pdf`, `only3.html`, `only3.png`, `only6.html`, `only6.png`, `prev_charts.html`, `prev_charts.png`, `prev_figs.html`, `prev_figs.png`, `preview.html`, `preview.png`, `chart7.png`, `chart7_only.html`.
   - Redundant unzipped packages: `build/p9/agent-pack/`, `build/p9/argon_pack_v2/`, `build/p9/argon_round2/`, `build/p9/agent-pack.zip`.
   - Dead phase folders: `build/p4/`, `build/p5/`, `build/p6/`, `build/p6_temp/`, `build/p7/`, `build/p8/`, `build/review_p4/` through `build/review_p9/`.
   - Obsolete vendor library: `build/pylibs/` (7.02 MB).
6. **Argx Build Directory Scratch**:
   - `argx/build/`: Contains `_P8-5_teeth_results.txt`, `p8-5_teeth.sh`, `p8-5_teeth2.sh`, `p8/_P8-5_check_final.log`, `p8/_P8-5_teeth_console.txt`, `p9/evidence_p8-5/`. Pure obsolete scratch from Phase 8.

---

## 3. Comprehensive Candidate Deletion Inventory

| # | Group Name | Exact Relative Path Pattern | File Count | Reclaimable Size | Reason & Safety Justification |
|---|---|---|---|---|---|
| **1** | **Python Bytecode Caches** | `build/**/__pycache__` | 168 | 4.96 MB | Ephemeral `.pyc` compiled bytecode across 12 directories. Regenerable on demand. |
| **2** | **Rust Build Artifact Cache** | `target/` | 15,625 | 3,992.56 MB | Cargo build cache (`CACHEDIR.TAG`, `debug/`, `release/`, `tmp/`). Can be purged via `cargo clean` or direct deletion. Rebuildable from source. |
| **3** | **Root Stray Clutter** | `off` | 1 | 2.30 KB | Orphan test stdout dump with `--trend-filter off`. Unreferenced. |
| **4** | **Root Stale Backup Zips** | `dist-release*.zip.bak.20261101_165422` (3 files) | 3 | 30.93 MB | Dated Nov 1 backups superseded by `_backup_old_bot_20261106_202616` and official release packages. |
| **5** | **Shell Redirects & Old Binary** | `shell/g8b.*`, `shell/bin/run2.*`, `shell/bin/shell.*`, `shell/bin/argx-shell8b.exe` | 8 | 5.46 MB | Stale stdout/stderr redirect logs (0-14 KB) and obsolete P8-b executable binary. |
| **6** | **Shell Historical Logs** | `shell/bin/logs/*` | 4 | 5.01 KB | Dead Go supervisor and goroutine crash logs from October 2026. |
| **7** | **Legacy Agent Backups in p9** | `build/p9/_backup_*` (all 27 directories) | 7,752 | 289.79 MB | Obsolete intermediate pre-edit backups created by past agents. Includes nested node_modules. |
| **8** | **Abandoned Probe Dependencies** | `build/probe/node_modules/` | 12,577 | 40.51 MB | Heavy node_modules tree downloaded for obsolete on-chain probing scripts. |
| **9** | **Legacy Phase Scratch Folders** | `build/p4/`, `build/p5/`, `build/p6/`, `build/p6_temp/`, `build/p7/`, `build/p8/` | 168 | 1.40 MB | Dead agent task notes, temporary directories, and scratch execution artifacts. |
| **10** | **Legacy QA Review Folders** | `build/review_p4/`, `review_p6/`, `review_p7/`, `review_p8/`, `review_p9/` | 34 | 0.43 MB | Obsolete agent QA evidence and review logs. |
| **11** | **Redundant Unzipped Packages** | `build/p9/agent-pack/`, `argon_pack_v2/`, `argon_round2/`, `agent-pack.zip` | 751 | 32.78 MB | Duplicate unzipped agent packs in build directory. |
| **12** | **Obsolete Vendor Python Libs** | `build/pylibs/` | 274 | 7.02 MB | Local unzipped pypdf and markdown libraries with bytecode. |
| **13** | **Build Ad-hoc Fixes & Tests** | `build/p0_*.py`, `p1_*.py`, `p2_*.py`, `p3_*.py`, `p4_*.py`, `apply_*.py`, `check_*.py`, `fix_*.py` | 48 | ~0.35 MB | One-off patch and test scripts from historical development phases. |
| **14** | **Build Scratch Outputs & Previews**| `build/out.txt`, `p0_check_output.txt`, `p2_online_out.txt`, `p3_check.txt`, `t.*`, `t2.*`, `test_partial.pdf`, `prev_*`, `only*`, `chart7*` | 20 | ~2.50 MB | Temporary PDF renders, text run outputs, and image previews. |
| **15** | **Agent Eye & Worker Notes/Logs**| `build/p9/EYE_*.md`, `notes_*.md`, `BRIEF_*.md`, `_EYE_*.log`, `rust.txt`, `ts.txt`, `diff.txt` | 110 | ~3.80 MB | Historical agent communication notes, text dumps, and monitor logs. |
| **16** | **Argx Build Logs & Scratch** | `argx/build_gate.log`, `argx/build_tsc.log`, `argx/build/` | 11 | 0.06 MB | Compilation output capture files and P8-5 scratch scripts/evidence. |
| **17** | **Standalone Release Logs** | `dist-release/logs/*.log` | 2 | 0.05 MB | Obsolete execution logs in standalone folder. |
| **18** | **Paper & Dashboard Historical Logs**| `argx/data/logs/dashboard.log`, `paper.log` | 2 | 0.45 MB | Inactive historical runtime logs from October 2026 (keep empty directory). |

---

## 4. Preservation & Non-Interference Verification

Every candidate item above has been verified against the **57-item Master Preserve Whitelist**:
- **SQLite Trade Data**: `argx/data/argx.db` (73.7 KB) and `argx/data/kanban.db` are **NOT** on the deletion list.
- **Backups**: Canonical system snapshot `_backup_old_bot_20261106_202616` (248 MB) and release zip archives (`ATH-Bot-Release.zip`, `ATH-Bot-Agent-Pack.zip`, `dist-release.zip`, `dist-release-clean.zip`) are **PRESERVED**.
- **Test Fixtures**: `build/p9/fixtures/**` (containing all 17 candle datasets required by `engine/tests/`) is strictly **PRESERVED**.
- **Design Plan Documentation Generator**: `build/build_pdf.py`, `build/render_pdf.js`, `build/make_charts.py`, `build/final/**`, `build/ARG-X_Local_Design_Plan.html` are strictly **PRESERVED**.
- **Manifest Integrity**: `01_bao_cao/_bt_1d_run.log` and `_bt_1h_run.log` are strictly **PRESERVED** to prevent `MANIFEST.sha256` mismatch.
- **Active Agent System**: The entire `.agents/` tree is strictly **DO NOT TOUCH**.
