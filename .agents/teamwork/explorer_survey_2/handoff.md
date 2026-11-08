# HANDOFF REPORT — Survey Explorer 2 (`bot_ban_moi` Inspection & `MANIFEST.sha256` Audit)

**Agent**: teamwork_explorer (Survey Explorer 2)  
**Parent Orchestrator**: 3abf46e6-81b4-4ec4-a156-4247ea9b1675  
**Working Directory**: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_survey_2\`  
**Timestamp**: 2026-11-07T04:16:00Z  
**Type**: Hard Handoff (Investigation & Survey Complete)

---

## 1. Observation

1. **`MANIFEST.sha256` in `bot_ban_moi` vs Original Zip**:
   - Location: `c:\Users\Admin\Documents\local bot trade\bot_ban_moi\MANIFEST.sha256`
   - Original zip: `C:\Users\Admin\.gemini\antigravity\brain\4f24257c-f50e-4e3f-bfc3-1a1df5c0cf13\.user_uploaded\media_1794021040675_a0f15dcf.zip`
   - File length: Exactly 28,258 bytes. Byte-for-byte identical (`b1 == b2` is True).
   - Content: Declares exactly 249 files across 7 numbered directories (`01_bao_cao` to `07_dashboard`) and root files. The zip file contains 250 files (the 249 declared files + `MANIFEST.sha256` itself).

2. **Top-level Directories in `bot_ban_moi`**:
   - Command: `Get-ChildItem -Path "bot_ban_moi" | Select-Object Mode, Name`
   - Result:
     - Folders present: `api`, `argx`, `build`, `dashboard`, `data`, `docs`, `engine`, `shell`, `target`, `tests_and_probes`.
     - Zero numbered folders: None of `01_bao_cao`, `02_so_lieu`, `03_ma_de_soi`, `04_du_lieu`, `05_spec`, `06_ma_van_hanh`, `07_dashboard` exist.

3. **Integrity Matching against `MANIFEST.sha256`**:
   - Command: Python script scanning all files and computing SHA-256 hashes against the manifest.
   - Exact path matches: 7 files
     `argx/.env`, `build/p9/fixtures/candles_p9_5.json`, `build/p9/fixtures/candles_year_1d.json`, `Cargo.lock`, `README_AGENT.md`, `RUNBOOK_CHAY_THAT.md`, `verify_from_csv.py`.
   - Relocated files (matching SHA-256 100%): 237 files
     - `01_bao_cao/` (12 files) $\rightarrow$ `docs/reports/` (12 files)
     - `02_so_lieu/` (5 files) $\rightarrow$ `data/sweeps/` (5 files)
     - `03_ma_de_soi/` (4 files) $\rightarrow$ `tests_and_probes/` (4 files)
     - `04_du_lieu/` (4 files) $\rightarrow$ `data/candles/` (4 files)
     - `05_spec/` (6 files) $\rightarrow$ `docs/spec/` (6 files)
     - `06_ma_van_hanh/` (159 files) $\rightarrow$ flattened to root: `api/` (11), `argx/src/` (56), `engine/` (45), `shell/` (45), root `Cargo.lock` (1), root `Cargo.toml` (1).
     - `07_dashboard/` (47 files) $\rightarrow$ `dashboard/` (47 files)
   - Completely missing files: 5 files
     - Root `Cargo.toml` (expected sha256 `3a1adf984550171ab60d44be65f4c7740d1e288a16d598b4ba8758882df46951`, size 3,010 bytes; was overwritten by `06_ma_van_hanh/workspace.Cargo.toml`).
     - `PROMPT_ARGON.md` (sha256 `fb49368fb4c1ffdcea9794df631f34a4bd40120ccb8a0a5eb422b90b2351543b`)
     - `PROMPT_THEM_4_VAI_tuy_chon.md` (sha256 `d6a3272efb2bfb482c2001c26b1d843d6eb8d68449594f963f950e188089326a`)
     - `SWEEP_GRID_1D.json` (sha256 `bafdc57a2b708d0edbb957e065f8a16ba6d15256940a0b683a6fbb71e524041a`)
     - `SWEEP_GRID_1H.json` (sha256 `1ac032dd07a6c340c973884dec469716be2f33a1b21d476927df676b52c780a3`)

4. **Extraneous and Polluted Folders**:
   - `argx/node_modules/`: 16,699 files.
   - `target/`: 583 files (Rust cargo build cache).
   - `argx/.git/`: 161 files (standalone Git repository metadata).
   - `argx/dist/`: 114 files (TypeScript build output).
   - `argx/tests/`: 48 files (extra test files).
   - `argx/vendor/`: 17 files (vendor libraries/fonts).
   - `argx/data/`: 5 files (sqlite databases `argx.db`, `kanban.db`, runtime logs).
   - `argx/` extra configs/reports: 15 files (`package.json`, `package-lock.json`, `PHASE_REPORT_P*.md`, `.env.bak.*`, etc.).
   - `build/p9/fixtures/`: 15 extra files (`_raw_*.json`, `_fetch_*.py`, duplicate candle files).

5. **Tooling Failures Caused by Dispersal**:
   - `verify_from_csv.py`: Line 14 defines `DIR = ... os.path.join(..., "02_so_lieu")`. Running `python -X utf8 bot_ban_moi\verify_from_csv.py` returns `### 1. KIỂM KÊ — 0 tệp CSV trong ...\02_so_lieu`.
   - `RUNBOOK_CHAY_THAT.md`: Directly instructs execution with paths `04_du_lieu/candles_year_1h.json`, `01_bao_cao/backtest_year_1d.md`, etc., which are broken under current structure.

6. **Preservation of `bot_ban_cu`**:
   - Inspected `c:\Users\Admin\Documents\local bot trade\bot_ban_cu` in read-only mode. No operations performed on it.

---

## 2. Logic Chain

1. **Premise**: `agent-pack.zip` and `MANIFEST.sha256` represent the canonical ground truth for `bot_ban_moi/`.
2. **Step 1 (Manifest Verification)**: Observation 1 confirms that `MANIFEST.sha256` inside `bot_ban_moi` is byte-for-byte identical to the one in `agent-pack.zip` (249 files listed).
3. **Step 2 (Top-Level Structure Assessment)**: Observation 2 reveals that none of the 7 numbered folders exist at the root of `bot_ban_moi/`. Instead, new folders (`docs/`, `data/`, `tests_and_probes/`, `engine/`, `api/`, `shell/`, `dashboard/`) were introduced.
4. **Step 3 (Content Tracing)**: Observation 3 proves that the files from the 7 numbered folders were not lost or corrupted; they were systematically relocated into the modern folders, retaining 100% SHA-256 match across all 237 relocated files.
5. **Step 4 (Missing Files Identification)**: Observation 3 identifies exactly 5 files missing from `bot_ban_moi/`: 4 JSON/MD prompt/sweep files deleted from root, and root `Cargo.toml` which was overwritten by `06_ma_van_hanh/workspace.Cargo.toml`.
6. **Step 5 (Pollution & Artifacts Catalog)**: Observation 4 demonstrates massive extraneous clutter (17,892 files), originating from running `npm install`, `tsc`, `cargo build`, and creating backup files in `argx/` and `target/`.
7. **Step 6 (Operational Failure Validation)**: Observation 5 confirms that the structural dispersal broke the project's internal runbook and test validation script (`verify_from_csv.py`).

---

## 3. Caveats

- **No modifications performed**: Per our role as read-only explorer, zero modifications, moves, or deletions were executed in `bot_ban_moi/` or `bot_ban_cu/`.
- **Runtime artifacts in `argx/data`**: `argx.db` and `kanban.db` contain runtime data from previous test runs. They are not part of `MANIFEST.sha256` and must be deleted or archived during cleanup.
- **Git status**: `bot_ban_moi` is not a git repository root (`bot_ban_moi/.git` does not exist), but `argx/.git` does exist as an independent nested repo.

---

## 4. Conclusion

`bot_ban_moi/` suffers from a 100% structural breakdown of its numbered folder hierarchy (`01_bao_cao` through `07_dashboard`), coupled with heavy build-artifact pollution (over 17,800 extraneous files in `node_modules`, `target`, `dist`, `.git`). However, **the underlying source code and data files are intact** (237/249 files match their SHA-256 hash perfectly).

To achieve 1:1 synchronization with `agent-pack.zip` and fulfill R1, R2, and R3:
1. The 5 missing files (`Cargo.toml` root version, `PROMPT_ARGON.md`, `PROMPT_THEM_4_VAI_tuy_chon.md`, `SWEEP_GRID_1D.json`, `SWEEP_GRID_1H.json`) must be extracted from `agent-pack.zip`.
2. The 7 numbered directories (`01_bao_cao/`, `02_so_lieu/`, `03_ma_de_soi/`, `04_du_lieu/`, `05_spec/`, `06_ma_van_hanh/`, `07_dashboard/`) must be re-established.
3. All abnormal folders (`docs/`, `data/`, `tests_and_probes/`, `target/`, `api/`, `engine/`, `shell/`, `dashboard/`) and extraneous files in `argx/` and `build/` must be purged.
4. `bot_ban_cu/` must remain untouched.

Detailed discrepancy tables and remediation lists are documented in:
`c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_survey_2\survey_discrepancy.md`.

---

## 5. Verification Method

To independently verify the observations and conclusions:

1. **Verify Manifest Hash Identity**:
   ```powershell
   python -c "import zipfile, hashlib; z=zipfile.ZipFile(r'C:\Users\Admin\.gemini\antigravity\brain\4f24257c-f50e-4e3f-bfc3-1a1df5c0cf13\.user_uploaded\media_1794021040675_a0f15dcf.zip'); b1=z.read('MANIFEST.sha256'); b2=open(r'bot_ban_moi\MANIFEST.sha256','rb').read(); print('Match:', b1==b2)"
   ```
   *Expected Output*: `Match: True`

2. **Verify Missing Numbered Directories**:
   ```powershell
   Get-ChildItem -Path "bot_ban_moi" -Directory | Select-Object Name
   ```
   *Expected Output*: Lists `api, argx, build, dashboard, data, docs, engine, shell, target, tests_and_probes` (zero numbered folders).

3. **Verify the 5 Missing Files**:
   ```powershell
   python -c "import os; targets=['PROMPT_ARGON.md','PROMPT_THEM_4_VAI_tuy_chon.md','SWEEP_GRID_1D.json','SWEEP_GRID_1H.json']; print([f for f in targets if os.path.exists(os.path.join('bot_ban_moi', f))])"
   ```
   *Expected Output*: `[]` (empty list, none exist).

4. **Verify `verify_from_csv.py` Failure**:
   ```powershell
   python -X utf8 "bot_ban_moi\verify_from_csv.py"
   ```
   *Expected Output*: `### 1. KIỂM KÊ — 0 tệp CSV trong ...\bot_ban_moi\02_so_lieu`

5. **Invalidation Conditions**:
   - If any of the numbered directories are found to already exist in `bot_ban_moi`, this finding is invalidated.
   - If any of the 237 relocated files are found to have corrupted SHA-256 hashes compared to `MANIFEST.sha256`, this finding is invalidated.
