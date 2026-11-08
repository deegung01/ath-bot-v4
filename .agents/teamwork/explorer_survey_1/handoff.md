# Handoff Report — Survey Explorer 1

- **Role**: Survey Explorer 1 (`teamwork_explorer`)
- **Working Directory**: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_survey_1`
- **Parent Conversation ID**: `3abf46e6-81b4-4ec4-a156-4247ea9b1675`
- **Date**: 2026-11-07T04:18:00Z
- **Reference Artifact**: `.agents/teamwork/explorer_survey_1/survey_pack_structure.md`

---

## 1. Observation

1. **Original Zip Archive Inspection**:
   - Path: `C:\Users\Admin\.gemini\antigravity\brain\4f24257c-f50e-4e3f-bfc3-1a1df5c0cf13\.user_uploaded\media_1794021040675_a0f15dcf.zip`.
   - File size on disk: `3,403,813` bytes.
   - Total entries inside zip: `250` items (`1` manifest + `249` files).
   - Total uncompressed size: `10,306,402` bytes.
   - Root prefix: None (Flat root, no wrapping folder like `agent-pack/`).
   - Top-level folders in zip:
     - `01_bao_cao` (12 files, 826,222 bytes)
     - `02_so_lieu` (5 files, 39,142 bytes)
     - `03_ma_de_soi` (4 files, 198,523 bytes)
     - `04_du_lieu` (4 files, 4,061,107 bytes)
     - `05_spec` (6 files, 356,797 bytes)
     - `06_ma_van_hanh` (159 files, 2,918,357 bytes): contains `api/` (11), `argx_src/` (56), `engine/` (45), `shell/` (45), `Cargo.lock` (1), `workspace.Cargo.toml` (1).
     - `07_dashboard` (47 files, 1,468,981 bytes)
     - `argx` (1 file: `argx/.env`, 4,416 bytes)
     - `build` (2 files: `build/p9/fixtures/candles_p9_5.json`, `build/p9/fixtures/candles_year_1d.json`, 240,916 bytes)
   - Root files in zip: 10 files (`Cargo.lock`, `Cargo.toml`, `MANIFEST.sha256`, `PROMPT_ARGON.md`, `PROMPT_THEM_4_VAI_tuy_chon.md`, `README_AGENT.md`, `RUNBOOK_CHAY_THAT.md`, `SWEEP_GRID_1D.json`, `SWEEP_GRID_1H.json`, `verify_from_csv.py`).

2. **MANIFEST.sha256 Verification**:
   - `MANIFEST.sha256` header:
     ```
     # MANIFEST.sha256 — ARG-X agent-pack; tao 2026-11-03 00:19:04; 249 tep; 10278144 bytes (9.80 MiB)
     # dinh dang cac dong du lieu: sha256<TAB>kich_thuoc_byte<TAB>so_dong_n<TAB>duong_dan_tuong_doi
     ```
   - Total entries listed in `MANIFEST.sha256`: Exactly 249 files.
   - Cross-check of all 249 files from zip against `MANIFEST.sha256`: Verified 249/249 files matched 100% in both byte size and SHA-256 hash.
   - `MANIFEST.sha256` on disk in `bot_ban_moi` is identical to the one in the zip (SHA-256: `489653981ebe985197986812da8b31f2afc1dfa447d326cf9b9aea3e6f31dd23`, length 28,258 bytes).

3. **Current State of `bot_ban_moi`**:
   - Out of 250 files in the zip, only 9 files were present at their exact original path on disk.
   - All numbered folders (`01_bao_cao` to `07_dashboard`) are missing from the root of `bot_ban_moi`.
   - Abnormal top-level folders on disk:
     - `api/` (11 files)
     - `argx/` (17,116 files; bloated with `.git/`, `node_modules/`, `package.json`, `src/`)
     - `build/` (17 files; bloated with 15 extra scripts and raw files)
     - `dashboard/` (47 files)
     - `data/` (9 files; contains `sweeps/` and `candles/`)
     - `docs/` (18 files; contains `reports/` and `spec/`)
     - `engine/` (45 files)
     - `shell/` (45 files)
     - `target/` (583 files; Cargo compilation target folder, 128 MB)
     - `tests_and_probes/` (4 files)
   - 4 root files are completely missing from disk: `PROMPT_ARGON.md`, `PROMPT_THEM_4_VAI_tuy_chon.md`, `SWEEP_GRID_1D.json`, `SWEEP_GRID_1H.json`.
   - `Cargo.toml` on disk was modified: stripped top comments and changed `members = ["06_ma_van_hanh/engine", "06_ma_van_hanh/api"]` to `members = ["engine", "api"]`.
   - Tool execution `python -X utf8 verify_from_csv.py` output:
     `### 1. KIỂM KÊ — 0 tệp CSV trong c:\Users\Admin\Documents\local bot trade\bot_ban_moi\02_so_lieu` because `02_so_lieu` does not exist at the root.

---

## 2. Logic Chain

1. **Premise 1**: The original zip archive `agent-pack.zip` establishes the ground truth standard (1:1 benchmark) with 250 entries (249 files + 1 manifest), which perfectly passes its own `MANIFEST.sha256` check (Observation 1 & 2).
2. **Premise 2**: All standard scripts and documentation in the pack (`verify_from_csv.py`, `RUNBOOK_CHAY_THAT.md`, root `Cargo.toml`) explicitly hardcode relative paths starting with the numbered folders (`01_bao_cao/`, `02_so_lieu/`, `04_du_lieu/`, `06_ma_van_hanh/`) (Observation 3).
3. **Premise 3**: Inspection of `bot_ban_moi` reveals that an earlier reorganization moved the files into functional folders (`docs/`, `data/`, `tests_and_probes/`, `engine/`, `api/`, `shell/`, `dashboard/`) and copied extraneous build artifacts and node dependencies (`target/`, `node_modules/`) (Observation 3).
4. **Premise 4**: Because of this reorganization, `verify_from_csv.py` finds 0 files, tests cannot locate fixtures at `04_du_lieu`, 4 documentation/sweep files are missing, and SHA-256 integrity check against `MANIFEST.sha256` fails for 241/250 files based on file path location (Observation 3).
5. **Deduction**: Restoring `bot_ban_moi` 1:1 strictly requires:
   - Purging all abnormal folders (`docs/`, `data/`, `tests_and_probes/`, `engine/`, `api/`, `shell/`, `dashboard/`, `target/`).
   - Pruning `argx/` down to its single original file `argx/.env` and `build/p9/fixtures/` down to its 2 fixtures.
   - Re-extracting or restoring all numbered directories (`01_` through `07_`) and missing root files directly from `agent-pack.zip`.
   - Restoring root `Cargo.toml` verbatim from `agent-pack.zip`.

---

## 3. Caveats

- **Scope boundary**: This survey did not modify or delete any files in `bot_ban_moi/` or `bot_ban_cu/`. All checks were strictly read-only.
- **Node.js dependencies in `argx`**: The extraneous 17,000+ files in `bot_ban_moi/argx` appear to be an npm-installed workspace copied from `bot_ban_cu/argx` or earlier manual runs. According to `MANIFEST.sha256` and the original zip, the agent-pack package only includes `argx/.env` (and TypeScript source under `06_ma_van_hanh/argx_src/`), NOT `node_modules` or `.git`. The orchestrator/implementer must confirm that wiping `bot_ban_moi/argx/node_modules` is intentional per 1:1 sync requirements.
- **`bot_ban_cu` isolation**: Confirmed `bot_ban_cu` exists separately and was untouched.

---

## 4. Conclusion

The directory structure in `bot_ban_moi` is heavily deviated from the canonical `agent-pack.zip` standard, causing broken verification tooling. The ground truth package structure has been fully documented with exact file counts, sizes, and hashes in `survey_pack_structure.md`. Full 1:1 restoration is straightforward because the original zip file `media_1794021040675_a0f15dcf.zip` is intact and 100% validated against `MANIFEST.sha256`.

---

## 5. Verification Method

To verify the survey findings independently:

1. **Verify zip integrity**:
   ```bash
   python -c "
   import zipfile, hashlib
   zip_path = r'C:\Users\Admin\.gemini\antigravity\brain\4f24257c-f50e-4e3f-bfc3-1a1df5c0cf13\.user_uploaded\media_1794021040675_a0f15dcf.zip'
   with zipfile.ZipFile(zip_path, 'r') as z:
       print('Total entries in zip:', len(z.namelist()))
   "
   ```
   *Expected output*: `250`.

2. **Verify manifest hash consistency**:
   ```bash
   python "c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_survey_1\verify_zip_manifest.py"
   ```
   *Expected output*: `Verified files matching MANIFEST.sha256: 249 / 249`, `Mismatches: []`.

3. **Verify current `bot_ban_moi` broken state**:
   ```bash
   python -X utf8 "c:\Users\Admin\Documents\local bot trade\bot_ban_moi\verify_from_csv.py"
   ```
   *Expected output*: `0 tệp CSV trong ...\02_so_lieu`.
