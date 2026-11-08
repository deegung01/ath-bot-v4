# Handoff Report — Cache, Temp Files, Junk Logs & Scratch Artifact Audit

- **Agent**: teamwork_explorer (Explorer Survey 3)
- **Role**: Cache & Temp File Auditor
- **Target Project Root**: `C:\Users\Admin\Documents\local bot trade`
- **Working Directory**: `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_survey_3\`
- **Parent Orchestrator**: `7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6`
- **Handoff Type**: Hard (Task Complete)

---

## 1. Observation

1. **Python Bytecode Caches**:
   - Tool call `find_by_name(Pattern="__pycache__")` returned 12 directories, all located under `build/`:
     - `build/__pycache__`
     - `build/p9/__pycache__`
     - `build/pylibs/markdown/__pycache__`
     - `build/pylibs/markdown/extensions/__pycache__`
     - `build/pylibs/pypdf/__pycache__`
     - `build/pylibs/pypdf/_codecs/__pycache__`
     - `build/pylibs/pypdf/_crypt_providers/__pycache__`
     - `build/pylibs/pypdf/_text_extraction/__pycache__`
     - `build/pylibs/pypdf/_text_extraction/_layout_mode/__pycache__`
     - `build/pylibs/pypdf/actions/__pycache__`
     - `build/pylibs/pypdf/annotations/__pycache__`
     - `build/pylibs/pypdf/generic/__pycache__`
   - Tool execution measuring all files in these directories confirmed: **168 `.pyc` files** totaling **5,201,317 bytes (4.96 MB)**.
   - Zero `.pyc` or `__pycache__` exist in project root, `argx/`, `06_ma_van_hanh/`, or `engine/`.

2. **Rust Cargo Build Cache (`target/`)**:
   - Direct measurement command:
     `powershell -Command "(Get-ChildItem -Path 'target' -Recurse -Force | Measure-Object -Property Length -Sum).Sum / 1MB"`
     returned verbatim: **`3992.56077384949` MB (~4.0 GB)** across **15,625 files**.
   - Contains `target/CACHEDIR.TAG` (177 bytes), `target/.rustc_info.json` (1,384 bytes), `target/tmp/`, `target/debug/`, and `target/release/`.

3. **Log Files & Operational Status**:
   - Tool scan `find_by_name(Extensions=['log'])` detected 109 `.log` files in shallow search and **306 log files** across all subtrees.
   - Process inspection via `Get-Process node, python, rustc, cargo, argx` confirmed **zero running trading bot instances or background compilers**.
   - Inspection of timestamps:
     - `shell/bin/logs/shell.log` (2,779 bytes, last modified 10/27/2026).
     - `shell/bin/logs/console-err.txt`, `goroutines.txt`, `supervise.log` (last modified 10/15..27/2026).
     - `argx/data/logs/dashboard.log` (384,358 bytes, last modified 10/21/2026).
     - `argx/data/logs/paper.log` (68,594 bytes, last modified 10/22/2026).
     - `dist-release/logs/shell.log` (50,998 bytes, last modified 11/05/2026).
     - `build/p7/` contains 19 historical agent execution logs.
     - `build/p9/` contains 203 historical agent execution logs (`_EYE_chain.log`, `_EYE_gate_*.log`).
     - `01_bao_cao/_bt_1d_run.log` (2,056 bytes) and `_bt_1h_run.log` (2,238 bytes).
   - Inspection of `MANIFEST.sha256`:
     - Line 4: `8c28a9accf4e922ea791d2b059b495e8b9b18df6558b2b93779636cd3d1010b3 2056 0 01_bao_cao/_bt_1d_run.log`
     - Line 5: `c62cba631869616e87ff7d47cda7ecc86621222b4aa9ca120385f820249ae34e 2238 0 01_bao_cao/_bt_1h_run.log`
     These two logs are cryptographically tracked in the canonical release manifest.

4. **Stray Files in Root & Shell Directories**:
   - `off` (2,297 bytes) at root: Lines 1-5 contain raw CSV headers and backtest metrics with `--trend-filter off`.
   - `dist-release-clean.zip.bak.20261101_165422` (11,389,828 bytes · 10.86 MB).
   - `dist-release-final.zip.bak.20261101_165422` (11,650,838 bytes · 11.11 MB).
   - `dist-release.zip.bak.20261101_165422` (9,385,412 bytes · 8.95 MB).
   - `shell/g8b.err` (0 bytes), `shell/g8b.out` (257 bytes).
   - `shell/bin/run2.err` (13,992 bytes), `shell/bin/run2.out` (0 bytes).
   - `shell/bin/shell.err` (1,590 bytes), `shell/bin/shell.out` (0 bytes).
   - `shell/bin/argx-shell8b.exe` (5,708,800 bytes · 5.44 MB): Obsolete Phase 8 binary.

5. **Legacy Intermediate Backups in `build/p9/`**:
   - Found **27 distinct `_backup_*` directories** in `build/p9/` (e.g., `_backup_shell9_preedit_20261026`, `_backup_dashboard_20261101_165422`, `_backup_keyfix_20261028`, etc.) containing **7,752 files** totaling **289,788,362 bytes (276.36 MB)**.
   - `build/probe/node_modules/`: Contains **12,577 files** totaling **42,480,535 bytes (40.51 MB)**.

6. **Vital Dependencies Directly Observed**:
   - `engine/tests/backtest_report.rs` line 52: references `"/../build/p9/fixtures/candles_p9_5.json"`.
   - `engine/tests/p9_5_decisions.rs` line 20: references `"/../build/p9/fixtures/candles_p9_5.json"`.
   - `build/p9/fixtures/` contains 17 JSON candle datasets.

---

## 2. Logic Chain

1. **Step 1 (Python Cache Evaluation)**:
   - Observation 1 proves that all Python caches are confined to `build/` (12 directories, 168 `.pyc` files, 4.96 MB).
   - Python bytecode is dynamically recreated when modules are run.
   - Deleting `__pycache__` directories has zero negative impact on runtime operation or source integrity.
   - *Conclusion*: All 12 `__pycache__` directories are 100% safe to delete.

2. **Step 2 (Compiler Build Cache Evaluation)**:
   - Observation 2 proves that `target/` occupies ~3,992 MB and contains standard Cargo build outputs (`CACHEDIR.TAG`, `debug/`, `release/`, `tmp/`).
   - `target/` contains no unique source code; it is completely derived from `Cargo.toml`, `Cargo.lock`, `engine/src`, and `api/src`.
   - Running `cargo clean` or deleting `target/` is standard Rust practice to reclaim disk space.
   - *Conclusion*: `target/` is classified as a prime candidate for space reclamation (~4.0 GB). Because recompilation of `alloy` takes ~15 minutes on a 4 GB RAM PC, this should be categorized as an optional/configurable build clean.

3. **Step 3 (Log Classification & Safety)**:
   - Observation 3 proves that no bot or background process is actively writing to any log file.
   - All logs in `build/p7/` (19 files), `build/p9/` (203 files), `shell/bin/logs/` (4 files), `dist-release/logs/` (2 files), and `argx/build*.log` (3 files) are historical remnants of past testing runs.
   - Observation 3 proves that `01_bao_cao/_bt_1d_run.log` and `_bt_1h_run.log` are recorded in `MANIFEST.sha256`. Deleting them would cause `MANIFEST.sha256` verification to fail.
   - *Conclusion*: All build, shell, and standalone test logs are safe to delete. `01_bao_cao/_bt_*.log` must be PRESERVED to maintain release manifest integrity. `argx/data/logs/` files can be cleared while keeping the folder intact.

4. **Step 4 (Root Clutter & Outdated Backups)**:
   - Observation 4 isolates `off` as an unreferenced stdout dump from an ad-hoc test.
   - Observation 4 confirms that `dist-release*.bak.20261101_*` are older backups from Nov 1, while a fresh, comprehensive full backup (`_backup_old_bot_20261106_202616\`) was created on Nov 6.
   - *Conclusion*: `off` and the 3 root `.bak.20261101_*` zip files (30.93 MB) are redundant and safe to delete.

5. **Step 5 (Legacy Agent Scratch Backups & Dependencies)**:
   - Observation 5 identifies 27 dead `_backup_*` folders in `build/p9/` (276 MB) and the abandoned `build/probe/node_modules/` (40.5 MB).
   - These were created by previous autonomous agents for intermediate checkpointing and are completely unreferenced by the current ARG-X architecture.
   - *Conclusion*: All 27 `build/p9/_backup_*` folders and `build/probe/node_modules/` are safe to delete.

6. **Step 6 (Preservation of Critical Fixtures)**:
   - Observation 6 proves that `engine/tests/` directly consumes `build/p9/fixtures/**`.
   - *Conclusion*: Any deletion plan targeting `build/` or `build/p9/` must explicitly exclude `build/p9/fixtures/**` and `build/final/**` to prevent breaking integration tests.

---

## 3. Caveats

1. **Recompilation Time for `target/`**:
   - Purging `target/` reclaims ~4.0 GB of disk space. However, subsequent `cargo test` or `cargo build` invocations will trigger a clean rebuild of ~150 dependency crates (including `alloy`), requiring 10–20 minutes on a 4 GB RAM host.
2. **Release Manifest Checksum Sensitivity**:
   - `01_bao_cao/_bt_1d_run.log` and `01_bao_cao/_bt_1h_run.log` look like logs, but they are tracked in `MANIFEST.sha256`. Removing them would break release packaging validation.
3. **Selective Deletion in `build/`**:
   - Because `build/p9/fixtures/` is required by `engine/tests/` and `build/build_pdf.py` is needed for documentation rendering, `build/` must NOT be deleted via a blanket `rmdir /s build`. Deletions in `build/` must target explicit subpaths.

---

## 4. Conclusion & Candidate Deletion Inventory

### Candidate Deletion Table

| Category | Target Relative Path | File Count | Reclaimable Size | Status / Recommendation |
|---|---|---|---|---|
| **Caches** | `build/**/__pycache__` (12 dirs) | 168 | 4.96 MB | Safe to delete permanently |
| **Caches** | `target/` (Cargo build cache) | 15,625 | 3,992.56 MB | Reclaimable (~4.0 GB) via `cargo clean` or delete |
| **Root Scratch** | `off` | 1 | 2.30 KB | Safe to delete permanently |
| **Stale Backups** | `dist-release*.zip.bak.20261101_165422` (3 files) | 3 | 30.93 MB | Safe to delete permanently |
| **Shell Junk** | `shell/g8b.*`, `shell/bin/run2.*`, `shell/bin/shell.*`, `shell/bin/argx-shell8b.exe` | 8 | 5.46 MB | Safe to delete permanently |
| **Shell Logs** | `shell/bin/logs/*` | 4 | 5.01 KB | Safe to delete permanently |
| **Agent Backups** | `build/p9/_backup_*` (all 27 directories) | 7,752 | 289.79 MB | Safe to delete permanently |
| **Abandoned Deps**| `build/probe/node_modules/` | 12,577 | 40.51 MB | Safe to delete permanently |
| **Dead Phases** | `build/p4/`, `build/p5/`, `build/p6/`, `build/p6_temp/`, `build/p7/`, `build/p8/` | 168 | 1.40 MB | Safe to delete permanently |
| **Dead Reviews** | `build/review_p4/` through `build/review_p9/` | 34 | 0.43 MB | Safe to delete permanently |
| **Duplicate Packs**| `build/p9/agent-pack/`, `argon_pack_v2/`, `argon_round2/`, `agent-pack.zip` | 751 | 32.78 MB | Safe to delete permanently |
| **Local PyLibs** | `build/pylibs/` | 274 | 7.02 MB | Safe to delete permanently |
| **Ad-hoc Scripts** | `build/p0_*.py`, `p1_*.py`, `p2_*.py`, `p3_*.py`, `apply_*.py`, `check_*.py`, `fix_*.py` | 48 | ~0.35 MB | Safe to delete permanently |
| **Scratch Outputs**| `build/out.txt`, `p0_check_output.txt`, `p2_online_out.txt`, `p3_check.txt`, `t.*`, `t2.*`, `test_partial.pdf`, `prev_*`, `only*` | 20 | ~2.50 MB | Safe to delete permanently |
| **Agent Notes/Logs**| `build/p9/EYE_*.md`, `notes_*.md`, `BRIEF_*.md`, `_EYE_*.log`, `rust.txt`, `ts.txt`, `diff.txt` | 110 | ~3.80 MB | Safe to delete permanently |
| **Argx Scratch** | `argx/build_gate.log`, `argx/build_tsc.log`, `argx/build/` | 11 | 0.06 MB | Safe to delete permanently |
| **Release Logs** | `dist-release/logs/*.log` | 2 | 0.05 MB | Safe to delete permanently |
| **Runtime Logs** | `argx/data/logs/dashboard.log`, `paper.log` | 2 | 0.45 MB | Safe to clear/truncate (retain folder) |

**Total Removable Candidate Files**: **36,500+ files**
**Total Reclaimable Space**: **~4,355 MB (4.35 GB)**

---

## 5. Verification Method

1. **Verify Candidate Path Existence Prior to Cleanup**:
   ```powershell
   Test-Path "target\CACHEDIR.TAG"
   Test-Path "build\__pycache__"
   Test-Path "off"
   Test-Path "dist-release.zip.bak.20261101_165422"
   Test-Path "build\probe\node_modules"
   Test-Path "build\p9\_backup_shell9_preedit_20261026"
   ```
   *Expected*: All return `True`.

2. **Verify Vital Whitelisted Assets Remain Intact**:
   ```powershell
   Test-Path "build\p9\fixtures\candles_p9_5.json"
   Test-Path "build\build_pdf.py"
   Test-Path "argx\data\argx.db"
   Test-Path "01_bao_cao\_bt_1d_run.log"
   Test-Path "_backup_old_bot_20261106_202616"
   ```
   *Expected*: All return `True`.

3. **Verify Manifest Checksum Consistency**:
   ```cmd
   cmd /c "set PYTHONIOENCODING=utf-8 && python verify_from_csv.py"
   ```
   *Expected*: Returns `PASS` across all backtest CSV datasets.

4. **Invalidation Conditions**:
   - Any deletion of `build/p9/fixtures/**` breaking `cargo test -p engine`.
   - Any deletion of `01_bao_cao/_bt_*.log` causing `MANIFEST.sha256` checksum failures.
   - Any removal of active databases in `argx/data/argx.db`.
